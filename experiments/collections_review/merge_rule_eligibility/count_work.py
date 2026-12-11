"""Observe complete owning-row sorts in separate instrumented binaries."""
import csv
import hashlib
from pathlib import Path
import re
import subprocess
import sys


def once(source, old, new):
    assert source.count(old) == 1, old
    return source.replace(old, new)


def instrument(module, split):
    def control(suffix):
        wrappers = re.findall(r"^define i32 @(vn2_call_[^ (]+)\([^\n]*\n([\s\S]*?)^}", module, re.M)
        [body] = [body for name, body in wrappers if name.endswith(suffix)]
        return re.search(r"call fastcc i32 @(vn2_ctrl_\d+)\(", body)[1]
    result = module
    for target, code in [
        (control("compare"), "  call void @bench_pair(ptr %p1, ptr %p2)\n"),
        (control("schedule_step"), "  %counter.depth.at = getelementptr %vn2.vec, ptr %p0, i32 0, i32 1\n  %counter.depth = load i64, ptr %counter.depth.at\n  call void @bench_stack(i64 %counter.depth)\n"),
    ]:
        result, n = re.subn(rf"(^define internal fastcc i32 @{target}\([^\n]*\nentry:\n)", lambda m: m[1]+code, result, flags=re.M)
        assert n == 1
    result, changes = re.subn(r"^(swap_items_\d+:)$", r"\1\n  call void @bench_rows(i64 2)", result, flags=re.M)
    assert changes == 4
    for side, length in [("front", "left"), ("back", "right")]:
        label = f"{side}.start:\n"
        result = once(result, label, label + f"  call void @bench_rows(i64 %{length})\n")
        for loop in ([side + ".false", side + ".true"] if split else [side]):
            label = f"{loop}.move:\n"
            result = once(result, label, label + "  call void @bench_rows(i64 1)\n")
            restore = f"  %{loop}.restore.bytes ="
            result = once(result, restore, f"  call void @bench_rows(i64 %{loop}.held)\n" + restore)
    for label in ["scratch.new:\n", "scratch.grow:\n"]:
        result = once(result, label, label + "  call void @bench_scratch(i64 %half)\n")
    return result + "\ndeclare void @bench_rows(i64)\ndeclare void @bench_pair(ptr, ptr)\ndeclare void @bench_stack(i64)\ndeclare void @bench_scratch(i64)\n"


def main():
    bench = Path(sys.argv[1])
    modes = ["original", "copy", "split"]
    for mode in modes:
        module = Path(f"{mode}-profile-64.ll").read_text()
        Path(f"count-{mode}.ll").write_text(instrument(module, mode == "split"))
    rust = (bench / "rust.rs").read_text()
    rust = once(rust, "fn bench_compared();", "fn bench_pair(left: *const Row, right: *const Row);")
    rust = once(rust, "bench_compared()", "bench_pair(left,right)")
    Path("counted.rs").write_text(rust)
    subprocess.run([sys.executable, Path(__file__).with_name("timing.py"), bench], check=True)
    driver = Path("timing.c").read_text()
    driver = once(driver, "void bench_compared(void) { ++stats.comparisons; }", """
static FILE *trace;
static char pair_buffer[65536];
void bench_pair(const Row *left, const Row *right) {
    ++stats.comparisons;
    assert(left->owner.len == 8 && right->owner.len == 8);
    assert(fwrite(left->owner.data,8,1,trace)==1 && fwrite(right->owner.data,8,1,trace)==1);
}""")
    driver = once(driver, "    active = 1;", """    char filename[160];
    snprintf(filename, sizeof(filename), "pairs-%zu-%s-%d-%s.bin", n, patterns[pattern], down, names[method]);
    trace = fopen(filename, "wb");
    assert(trace && setvbuf(trace, pair_buffer, _IOFBF, sizeof(pair_buffer)) == 0);
    active = 1;""")
    driver = once(driver, "    active = 0;", "    active = 0;\n    assert(fclose(trace)==0);")
    start = driver.index("    const unsigned cases[][3]")
    Path("count_driver.c").write_text(driver[:start] + """
    const unsigned cases[][3] = {{4096,4,1},{4096,4,0},{31,1,0},{257,3,1},{257,3,0}};
    for (size_t c=0; c<sizeof(cases)/sizeof(*cases); ++c)
        for (int method=0; method<5; ++method)
            trial(cases[c][0],cases[c][1],cases[c][2],0,method);
    return 0;
}
""")


def validate():
    groups = {}
    fields = ["comparisons", "rows_written", "scratch_rows", "stack_peak", "pushes", "pops", "allocations", "requested_bytes", "peak_live_bytes", "frees"]
    methods = ["ordinary", "local_copy", "split", "rust_adjacent", "rust_std"]
    with Path("counts.csv").open() as counted:
        rows = list(csv.DictReader(counted))
    assert len(rows) == 25
    for row in rows:
        key = (row["n"], row["pattern"], row["descending"])
        groups.setdefault(key, {})[row["implementation"]] = row
    assert len(groups) == 5
    with Path("pairs.sha256").open("w") as hashes:
        for key, group in groups.items():
            assert set(group) == set(methods)
            stats = [int(group["ordinary"][name]) for name in fields]
            prefix = "pairs-" + "-".join(key) + "-"
            reference = Path(prefix + "ordinary.bin").read_bytes()
            for method in methods:
                path = Path(prefix + method + ".bin")
                stream = path.read_bytes()
                assert len(stream) == int(group[method]["comparisons"]) * 16
                print(hashlib.sha256(stream).hexdigest(), path.name, sep="  ", file=hashes)
                if method != "rust_std":
                    assert stream == reference and [int(group[method][name]) for name in fields] == stats
            if key == ("4096", "random", "1"):
                assert stats == [64769,108145,2048,7,127,127,3,65728,65664,2]
            print(key, dict(zip(fields, stats)))


if __name__ == "__main__":
    if sys.argv[1] == "--validate":
        validate()
    else:
        main()
