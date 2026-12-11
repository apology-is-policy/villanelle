"""Use the same owning-row input and oracle as the public Powersort measurements."""
from pathlib import Path
import sys

bench = Path(sys.argv[1])
driver = (bench / "driver.c").read_text()
methods = """
extern int32_t copy_vn2_call_arrange(const vn2_vec *, const Direction *, vn2_vec *);
extern int32_t split_vn2_call_arrange(const vn2_vec *, const Direction *, vn2_vec *);
static Sort const sorts[] = {vn2_call_arrange, copy_vn2_call_arrange, split_vn2_call_arrange,
                             rust_powersort, rust_standard, vn2_call_arrange};
static const char *names[] = {"ordinary", "local_copy", "split", "rust_adjacent", "rust_std", "ordinary_duplicate"};
"""
start = driver.index("#ifdef LAYOUT")
end = driver.index("enum { METHODS", start)
driver = driver[:start] + methods + driver[end:]
start = driver.index("    const size_t ns[]", driver.index("int main("))
driver = driver[:start] + """
    const unsigned cases[][3] = {{4096,4,1}, {4096,4,0}, {31,1,0}};
    const int slots[] = {0,1,5,2,4,3};
    for (size_t c = 0; c < sizeof(cases)/sizeof(*cases); ++c) {
        for (int round = 0; round < 37; ++round) {
            for (int slot = 0; slot < 6; ++slot) {
                trial(cases[c][0], cases[c][1], cases[c][2], round, (round + slots[slot]) % 6);
            }
        }
    }
    return 0;
}
"""
Path("timing.c").write_text(driver)
