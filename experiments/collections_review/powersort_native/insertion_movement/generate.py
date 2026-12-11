"""Generate one insertion movement control for the pinned row specialization and Rust."""
from hashlib import sha256
from pathlib import Path
import re
import sys

bench = Path(__file__).resolve().parents[1]
source = Path("ordinary.ll").read_bytes()
assert sha256(source).hexdigest() == "01bf59b72adc7b51c4205c7bf68135b5191726f2eba510bce07edb67052d3fa6"
module = source.decode()
pattern = r"^define internal fastcc i32 @vn2_ctrl_11\([^\n]*\) nounwind \{\n[\s\S]*?^\}\n"
original = re.search(pattern, module, re.M)[0]
assert "call fastcc i32 @vn2_ctrl_4(ptr %r10, ptr %r15, ptr %r20)" in original
assert "swap_items_6:" in original
header = original.splitlines()[0]
# The unchanged fallback keeps the C wrapper's behavior for any call outside
# the source control's precondition. arrange only reaches the fast path.
rotation = """
entry:
  %len.ptr = getelementptr %vn2.vec, ptr %p0, i32 0, i32 1
  %len = load i64, ptr %len.ptr
  %bounded = icmp ult i64 %p2, %len
  %ordered = icmp ule i64 %p1, %p2
  %within = and i1 %bounded, %ordered
  br i1 %within, label %begin, label %original
original:
  %fallback = call fastcc i32 @ordinary_insert(ptr %p0, i64 %p1, i64 %p2, ptr %p3)
  ret i32 %fallback
begin:
  %data = load ptr, ptr %p0
  %key = getelementptr %vn2.struct.1, ptr %data, i64 %p2
  br label %scan
scan:
  %position = phi i64 [ %p2, %begin ], [ %previous, %compare ]
  %at.first = icmp eq i64 %position, %p1
  br i1 %at.first, label %selected, label %compare
compare:
  %previous = sub i64 %position, 1
  %other = getelementptr %vn2.struct.1, ptr %data, i64 %previous
  %relation = call fastcc i32 @vn2_ctrl_4(ptr %p3, ptr %key, ptr %other)
  %less = icmp eq i32 %relation, 0
  br i1 %less, label %scan, label %selected
selected:
  %count = sub i64 %p2, %position
  %unchanged = icmp eq i64 %count, 0
  br i1 %unchanged, label %done, label %move.block
move.block:
  %owner = load %vn2.struct.1, ptr %key
  %first = getelementptr %vn2.struct.1, ptr %data, i64 %position
  %next = getelementptr %vn2.struct.1, ptr %first, i64 1
  %extent = getelementptr %vn2.struct.1, ptr null, i64 %count
  %bytes = ptrtoint ptr %extent to i64
  call ptr @memmove(ptr %next, ptr %first, i64 %bytes)
  store %vn2.struct.1 %owner, ptr %first
  br label %done
done:
  ret i32 0
}
"""
candidate = module.replace(original, header + rotation + original.replace("@vn2_ctrl_11(", "@ordinary_insert(", 1))
Path("block.ll").write_text(candidate)

rust = (bench / "rust.rs").read_text()
swaps = """        let mut i = end;
        while i > first && compare(&rows[i], &rows[i - 1], down).is_lt() {
            rows.swap(i - 1, i);
            written(2);
            i -= 1;
        }
"""
block = """        let mut i = end;
        while i > first && compare(&rows[end], &rows[i - 1], down).is_lt() {
            i -= 1;
        }
        if i < end {
            rows[i..=end].rotate_right(1);
            written(end - i + 1);
        }
"""
assert rust.count(swaps) == 1
Path("block.rs").write_text(rust.replace(swaps, block))

if "--template" in sys.argv:
    # Preserve the reviewed pair/slot balance and C ownership oracle. The
    # program and its verifier use the actual six method names in every CSV.
    replay = bench / "placement_balance"
    for filename in ("prepare.py", "check.py"):
        text = (replay / filename).read_text()
        for old, new in (('"early"', '"block"'), ('"late"', '"early_copy"'), ('"rust_split"', '"rust_block"')):
            assert old in text
            text = text.replace(old, new)
        Path(filename).write_text(text)

    def once(source, old, new):
        assert source.count(old) == 1, old
        return source.replace(old, new)

    # Reuse the two fixed address slots, unchanged CPU flags, Rust archive
    # linkage and balanced sequence. Only the bodies assigned to slots differ.
    build = (replay / "build.sh").read_text()
    build = once(build, 'study=$(cd "$(dirname "$0")" && pwd)\nbench=$(dirname "$study")',
                 'study=$1\nbench=$(dirname "$study")')
    build = once(build, 'python3 "$study/prepare.py"', 'python3 prepare.py')
    build = once(build, 'python3 "$bench/natural_controls_rust.py"', 'cp block.rs rust_scan.rs')
    build = once(build, 'clang -O3 -march=native -Wno-override-module -c "$file.ll"',
                 'ir=$file\n    if [[ $file == early ]]; then ir=block; fi\n'
                 '    if [[ $file == limited ]]; then ir=early; fi\n'
                 '    clang -O3 -march=native -Wno-override-module -c "$ir.ll"')
    # Changing insertion also changes layout before preparation in the ordinary
    # .text section. Give the complete prepare body an independent fixed slot,
    # then retain the original absolute-address crossover assertion.
    for stem in ("ordinary", "early", "block"):
        text = Path(stem + ".ll").read_text()
        text, changes = re.subn(r'^(define internal fastcc i32 @vn2_ctrl_6\([^\n]*? nounwind) \{$',
                                r'\1 section ".prepare" {', text, flags=re.M)
        assert changes == 1
        Path(stem + ".placed.ll").write_text(text)
    build = once(build, '"$ir.ll"', '"$ir.placed.ll"')
    build = once(build, 'objcopy --rename-section ".text=.balance_$s"',
                 'objcopy --rename-section ".prepare=.prepare_$s" --rename-section ".text=.balance_$s"')
    linker = "".join(f"  .prepare_{slot} (ALIGN(0x10000) + {offset}) : {{ *(.prepare_{slot}) }}\n"
                     for slot, offset in (("a", "0x100"), ("b", "0x340"), ("c", "0x200")))
    build = once(build, "} INSERT AFTER .text;", linker + "} INSERT AFTER .text;")
    build = once(build, 'python3 "$study/check.py"', 'python3 check.py')
    Path("build.sh").write_text(build)

    # Instrument the actual closed compare callback in both languages.
    # Record both eight-byte owner IDs so we can compare the complete
    # ordered argument trace, including equal-key ties.
    driver = (bench / "driver.c").read_text()
    driver = once(driver, 'void bench_compared(void) { ++stats.comparisons; }', '''
static FILE *trace;
static char trace_buffer[65536];
void bench_pair(const Row *left, const Row *right) {
    ++stats.comparisons;
    if (trace) {
        assert(left->owner.len == 8 && right->owner.len == 8);
        assert(fwrite(left->owner.data, 8, 1, trace) == 1);
        assert(fwrite(right->owner.data, 8, 1, trace) == 1);
    }
}''')
    driver = once(driver, "    active = 1;", '''    if (n == 4096 && ((pattern == 3 && !down) || (pattern == 4 && down)) && method != 2) {
        char name[100];
        snprintf(name, sizeof(name), "trace-%s-%s-%d.bin", names[method], patterns[pattern], down);
        trace = fopen(name, "wb");
        assert(trace && setvbuf(trace, trace_buffer, _IOFBF, sizeof(trace_buffer)) == 0);
    }
    active = 1;''')
    driver = once(driver, "    active = 0;", '''    active = 0;
    if (trace) {
        assert(fclose(trace) == 0);
        trace = NULL;
    }''')
    Path("counts_driver.c").write_text(driver)
    for name, ir, rust_source in (("original", module, rust), ("candidate", candidate, rust.replace(swaps, block))):
        folder = Path(name)
        folder.mkdir(exist_ok=True)
        (folder / "module.ll").write_text(ir)
        count_source = once(rust_source, "fn bench_compared();", "fn bench_pair(left: *const Row, right: *const Row);")
        (folder / "counts.rs").write_text(once(count_source, "bench_compared()", "bench_pair(left, right)"))
        import subprocess
        subprocess.run([sys.executable, bench / "instrument.py"], cwd=folder, check=True)
        counted = (folder / "counts.ll").read_text()
        counted = once(counted, "  call void @bench_compared()", "  call void @bench_pair(ptr %p1, ptr %p2)")
        counted = once(counted, "declare void @bench_compared()", "declare void @bench_pair(ptr, ptr)")
        if name == "candidate":
            counted = once(counted, "move.block:\n", "move.block:\n  %writes = add i64 %count, 1\n  call void @bench_rows(i64 %writes)\n")
        (folder / "counts.ll").write_text(counted)
