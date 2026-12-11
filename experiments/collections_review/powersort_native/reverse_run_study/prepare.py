"""Generate diagnostics from the frozen public sort and matched Rust sources."""
from hashlib import sha256
from pathlib import Path
import sys

here = Path(__file__).resolve().parent
directory = Path(sys.argv[1])
ordinary = (directory / "ordinary.ll").read_bytes()
assert sha256(ordinary).hexdigest() == "01bf59b72adc7b51c4205c7bf68135b5191726f2eba510bce07edb67052d3fa6"

def once(source, before, after):
    assert source.count(before) == 1, before
    return source.replace(before, after)

# The first preparation can only borrow the source rows and the direction.
# Both local vectors are still empty. Return the actual prepared owning header.
old = """  store i64 %r12, ptr %slot_6
  br label %b0_s8"""
new = """  store i64 %r12, ptr %slot_6
  %initial.len = load i64, ptr %slot_3
  %initial.done = icmp eq i64 %r12, %initial.len
  br i1 %initial.done, label %initial.return, label %b0_s8
initial.return:
  %initial.rows = load %vn2.vec, ptr %slot_2
  store %vn2.vec %initial.rows, ptr %out_0_0
  ret i32 0"""
(directory / "initial.ll").write_text(once(ordinary.decode(), old, new))

driver = (directory / "driver.c").read_text()
driver = once(driver, "#ifdef LAYOUT", "#ifdef SECTION_PROFILE\n" + (here / "wrappers.c").read_text() + "\n#elif defined(LAYOUT)")
old_id = "            size_t id = order[i].id;"
new_id = """            size_t id = order[i].id;
#ifdef SECTION_PROFILE
            if (method == 5 || method == 6 || method == 7) id = i;
            if (method == 8 || method == 9) id = n - i - 1;
#endif"""
driver = once(driver, old_id, new_id)
start = driver.index("    const size_t ns[]", driver.index("int main("))
(directory / "profile_driver.c").write_text(driver[:start] + (here / "run_cases.c").read_text())

# Append separate C adapters. The full powersort, prepare and reverse used in
# the timing remain those of the matched Rust source. The direct scan export
# uses the exact scan prefix of prepare, including direction and tie handling.
rust = (directory / "block.rs").read_text()
scan = rust.split("fn prepare(rows: &mut [Row], first: usize, down: bool) -> usize {\n")[1]
scan = scan.split("    if descending {\n")[0]
scan = once(scan, "        return second;", "        return (second, false);")
rust += """
#[repr(C)]
pub struct View { data: *const Row, len: usize }
fn scan_only(rows: &[Row], first: usize, down: bool) -> (usize, bool) {
""" + scan + """    (end, descending)
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rust_natural(v: &View, first: usize, down: &u8,
                                      end: &mut usize, falling: &mut u8) -> i32 {
    let rows = unsafe { std::slice::from_raw_parts(v.data, v.len) };
    let (found, flag) = scan_only(rows, first, *down != 0);
    *end = found;
    *falling = flag as u8;
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rust_reverse(v: &mut Header, first: usize, end: usize) -> i32 {
    let rows = unsafe { std::slice::from_raw_parts_mut(v.data, v.len) };
    rows[first..end].reverse();
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rust_prepare(v: &mut Header, first: usize, down: &u8, end: &mut usize) -> i32 {
    let rows = unsafe { std::slice::from_raw_parts_mut(v.data, v.len) };
    *end = prepare(rows, first, *down != 0);
    0
}
"""
(directory / "sections.rs").write_text(rust)
