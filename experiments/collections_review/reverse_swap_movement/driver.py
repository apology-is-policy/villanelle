"""Use the owning-row benchmark for both public sort and isolated reversal."""
from pathlib import Path
import sys

bench = Path(sys.argv[1])
modes = ["ordinary", "distance", "scoped", "copied", "both"]
suffix = "vn2_call_ordering__reverse_run_27e8_row_27e9_"
def prefix(m):
    return "" if m=="ordinary" else m+"_"
source = (bench / "driver.c").read_text()
begin = source.index("#ifdef LAYOUT")
end = source.index("enum { METHODS", begin)
for stage in [False, True]:
    names, funcs = list(modes), [("stage_"+m if stage else prefix(m)+"vn2_call_arrange") for m in modes]
    out = source[:begin]
    if stage:
        for m in modes:
            fn=prefix(m)+suffix
            out += f"extern int32_t {fn}(vn2_vec *, uint64_t, uint64_t);\n"
            out += f"""static int32_t stage_{m}(const vn2_vec *arg, const Direction *rule, vn2_vec *out) {{
    (void)rule;
    *out = *arg;
    return {fn}(out, 0, out->len);
}}
"""
        out += "extern int32_t rust_reverse(const vn2_vec *, const Direction *, vn2_vec *);\n"
        names += ["rust_reverse"]
        funcs += ["rust_reverse"]
        cases = "{{31,1,0},{32,1,0},{63,1,0}}"
        slots = "{0,1,5,2,4,3}"; rounds = 36
    else:
        for m in modes:
            out += f"extern int32_t {prefix(m)}vn2_call_arrange(const vn2_vec *, const Direction *, vn2_vec *);\n"
        names += ["rust_adjacent", "rust_std", "ordinary_duplicate"]
        funcs += ["rust_powersort", "rust_standard", "vn2_call_arrange"]
        cases = "{{31,1,0},{32,1,0},{31,0,0},{4096,4,1}}"
        slots = "{0,1,7,2,6,3,5,4}"; rounds = 40
    out += "static Sort const sorts[] = {" + ", ".join(funcs) + "};\n"
    out += "static const char *names[] = {" + ", ".join('"'+m+'"' for m in names) + "};\n"
    out += source[end:]
    out = out[:out.index("    const size_t ns[]",out.index("int main("))]
    out += f"""
    const unsigned cases[][3]={cases};
    const int slots[]={slots};
    for(size_t c=0;c<sizeof(cases)/sizeof(*cases);++c)
        for(int round=0;round<={rounds};++round)
            for(int slot=0;slot<METHODS;++slot)
                trial(cases[c][0],cases[c][1],cases[c][2],round,(slots[slot]+round)%METHODS);
    return 0;
}}
"""
    Path("stage.c" if stage else "whole.c").write_text(out)

rust = (bench / "rust.rs").read_text()
rust += """
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rust_reverse(source: &Header, _down: &u8, out: *mut Header) -> i32 {
    if source.len != 0 {
        unsafe { std::slice::from_raw_parts_mut(source.data, source.len).reverse() };
    }
    unsafe { ptr::write(out, Header {data:source.data, len:source.len, cap:source.cap}); }
    0
}
"""
Path("rust.rs").write_text(rust)
