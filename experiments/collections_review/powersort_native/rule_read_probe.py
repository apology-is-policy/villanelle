"""Diagnostic on the pinned concrete pure comparator with a disjoint, live Boolean rule."""
from pathlib import Path
import hashlib
import re

source = Path("limited.ll").read_text()
assert hashlib.sha256(source.encode()).hexdigest() == "01bf59b72adc7b51c4205c7bf68135b5191726f2eba510bce07edb67052d3fa6"

def edit_body(ir, number, change):
    name = f"@vn2_ctrl_{number}("
    start = ir.index(name, ir.index("define internal fastcc i32 " + name))
    end = ir.index("\n}", start)
    return ir[:start] + change(ir[start:end]) + ir[end:]

def merge(body):
    assert body.count("merge.buffer:\n") == 1
    assert body.count("@vn2_ctrl_4(ptr %rule,") == 2
    body = body.replace("merge.buffer:\n", """merge.buffer:
  %study.snapshot = alloca i1
  %study.down = load i1, ptr %rule
  store i1 %study.down, ptr %study.snapshot
""")
    return body.replace("@vn2_ctrl_4(ptr %rule,", "@vn2_ctrl_4(ptr %study.snapshot,")

def prepare(body):
    call = re.compile(r"(^  %r\d+ = call fastcc i32 @vn2_ctrl_9\(%vn2.slice %r\d+, i64 %r\d+, ptr )(%r\d+)(, ptr )", re.M)
    m, = list(call.finditer(body))
    snapshot = """  %study.snapshot = alloca i1
  %study.down = load i1, ptr %p2
  store i1 %study.down, ptr %study.snapshot
  store ptr %study.snapshot, ptr %slot_2
"""
    return body[:m.start()] + snapshot + m[1] + "%study.snapshot" + m[3] + body[m.end():]

for name, m, p in (("normal",False,False),("merge",True,False),("prepare",False,True),("both",True,True)):
    result = edit_body(source, 12, merge) if m else source
    result = edit_body(result, 6, prepare) if p else result
    Path(f"{name}.ll").write_text(result)

driver = Path("driver.c").read_text()
needle = "#ifdef LAYOUT"
assert driver.count(needle) == 1
variants = ["prepare", "merge", "both"]
decls = "\n".join(f"extern int32_t {v}_vn2_call_arrange(const vn2_vec *, const Direction *, vn2_vec *);" for v in variants)
entrypoints = ["vn2_call_arrange", *(v+"_vn2_call_arrange" for v in variants), "rust_powersort", "rust_standard"]
labels = ["normal", *variants, "rust_powersort", "rust_std"]
driver = driver.replace(needle, "#ifdef RULE_READ\n" + decls + "\nstatic Sort const sorts[] = {" + ", ".join(entrypoints) + "};\nstatic const char *names[] = {" + ", ".join('"'+v+'"' for v in labels) + "};\n#elif defined(LAYOUT)")
Path("controlled.c").write_text(driver)
