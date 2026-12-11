"""Add address/time observations to the archived driver without changing its hot call."""
from pathlib import Path
import sys

source = Path(sys.argv[1]).read_text()
start = source.index("#ifdef LAYOUT")
end = source.index("#elif defined(SWAP_CONTROLS)", start)
new = """#if defined(PLACEMENT)
extern int32_t early_vn2_call_arrange(const vn2_vec *, const Direction *, vn2_vec *);
extern int32_t late_vn2_call_arrange(const vn2_vec *, const Direction *, vn2_vec *);
extern int32_t scan_powersort(const vn2_vec *, const Direction *, vn2_vec *);
static Sort const sorts[] = {vn2_call_arrange, early_vn2_call_arrange, late_vn2_call_arrange,
                             rust_powersort, scan_powersort, rust_standard};
static const char *names[] = {"ordinary", "early", "late", "rust_original", "rust_split", "rust_std"};
"""
source = source[:start] + new + source[end:]
timed = "    uint64_t elapsed = now() - start;"
assert source.count(timed) == 1
source = source.replace(timed, timed + """
    assert(batch == 1 || batch == 4);
    /* Observe the public output only after the measured consuming call. */
    balance_clock(elapsed, batch);
    for (size_t sample = 0; sample < batch; ++sample)
        balance_capture(sample, samples[sample].result.data, samples[sample].owners[0]);
    (void)round;
""")
first = source.index('    printf("%zu,%s,%d,%d,%s,%zu,%" PRIu64')
last = source.index('\n}', first)
source = source[:first] + source[last:]
source = source[:source.index("int main(int argc, char **argv)")]
Path(sys.argv[2]).write_text(source)
