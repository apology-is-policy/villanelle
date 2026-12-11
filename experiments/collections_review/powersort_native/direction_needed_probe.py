"""Private study of a runtime range guard for the fixed, pure, one-Boolean Powersort rule."""
import re
import sys
from pathlib import Path

source = Path(sys.argv[1]).read_text()
directory = Path(sys.argv[2])
directory.mkdir(exist_ok=True, parents=True)
wrapper_name = re.search(r'define i32 @vn2_call_ordering__prepare_run_[^(]+\([^\n]*\n([\s\S]*?)^}', source, re.M)[1]
control, = re.findall(r'call fastcc i32 @(vn2_ctrl_\d+)\(', wrapper_name)
pattern = re.compile(r'^define internal fastcc i32 @'+control+r'\([^\n]*?\) nounwind \{\n[\s\S]*?^}',re.M)
original, = pattern.findall(source)
signature, body = original.split('\n',1)
assert 'ptr %p2, ptr %out_0_0)' in signature
width = re.search(r'dereferenceable\(\d+\) %p0, (i32|i64) %p1', signature)[1]
stride, = re.findall(r'%stride = ptrtoint ptr getelementptr \((%vn2.struct.\d+), ptr null, i32 1\) to (?:i32|i64)', source)

def copy_before_run(ir):
    m, = re.finditer(r'(^  %r\d+ = call fastcc i32 @vn2_ctrl_\d+\(%vn2.slice %r\d+, i(?:32|64) %r\d+, ptr )(%r\d+)(, ptr )',ir,re.M)
    return ir[:m.start()] + """  %study.snapshot = alloca i1
  %study.down = load i1, ptr %p2
  store i1 %study.down, ptr %study.snapshot
  store ptr %study.snapshot, ptr %slot_2
""" + m[1] + "%study.snapshot" + m[3] + ir[m.end():]

def guarded(mode):
    args=f'ptr %p0, {width} %p1, ptr %p2, ptr %out_0_0'
    dispatch=signature+"""
entry:
  %length.ptr = getelementptr %vn2.vec, ptr %p0, i32 0, i32 1
  %n = load WORD, ptr %length.ptr
  %nonempty = icmp ult WORD %p1, %n
  %present = icmp ne ptr %p2, null
  %inspect = and i1 %nonempty, %present
  br i1 %inspect, label %ranges, label %ordinary
ranges:
  %array = load ptr, ptr %p0
  %begin = ptrtoint ptr %array to i64
  %rule = ptrtoint ptr %p2 to i64
  %wide = zext WORD %n to i128
  %stride = ptrtoint ptr getelementptr (ITEM, ptr null, i32 1) to i128
  %bytes.wide = mul i128 %wide, %stride
  %fits = icmp ule i128 %bytes.wide, 18446744073709551615
  %bytes = trunc i128 %bytes.wide to i64
  %end = add i64 %begin, %bytes
  %nowrap = icmp uge i64 %end, %begin
  %below = icmp ult i64 %rule, %begin
  %above = icmp uge i64 %rule, %end
  %outside.array = or i1 %below, %above
  %header = ptrtoint ptr %p0 to i64
  %header.offset = sub i64 %rule, %header
  %header.size = ptrtoint ptr getelementptr (%vn2.vec, ptr null, i32 1) to i64
  %outside.header = icmp uge i64 %header.offset, %header.size
  %out = ptrtoint ptr %out_0_0 to i64
  %out.offset = sub i64 %rule, %out
  %outside.out = icmp uge i64 %out.offset, OUT_BYTES
  %bounds.ok = and i1 %fits, %nowrap
  %outside.arguments = and i1 %outside.header, %outside.out
  %outside = and i1 %outside.arguments, %outside.array
  %disjoint = and i1 %bounds.ok, %outside
  br i1 %disjoint, label %specialized, label %ordinary
ordinary:
  %slow.result = call fastcc i32 @study.prepare.ordinary(ARGS)
  ret i32 %slow.result
specialized:
  %fast.result = call fastcc i32 @study.prepare.fast(ARGS)
  ret i32 %fast.result
}""".replace('ITEM',stride).replace('ARGS',args).replace('WORD',width).replace('OUT_BYTES',str(int(width[1:])//8))
    if mode.startswith('needed'):
        # The canonical natural_run starts by comparing these two rows. The
        # closed comparator consults the direction only when their ranks differ.
        pair = """
  %second = add WORD %p1, 1
  %has.pair = icmp ult WORD %second, %n
  br i1 %has.pair, label %first.keys, label %ordinary
first.keys:
  %first.ptr = getelementptr ITEM, ptr %array, WORD %p1, i32 0
  %second.ptr = getelementptr ITEM, ptr %array, WORD %second, i32 0
  %first.key = load i32, ptr %first.ptr
  %second.key = load i32, ptr %second.ptr
  %uses.rule = icmp ne i32 %first.key, %second.key
  br i1 %uses.rule, label %specialized, label %ordinary
""".replace('WORD',width).replace('ITEM',stride)
        dispatch=dispatch.replace('br i1 %disjoint, label %specialized, label %ordinary',
            'br i1 %disjoint, label %has.first, label %ordinary\nhas.first:'+pair)
    slow=original.replace('@'+control+'(', '@study.prepare.ordinary(',1)
    fast=original.replace('@'+control+'(', '@study.prepare.fast(',1)
    if mode=='attribute':
        fast=fast.replace('ptr %p2, ptr %out_0_0)', 'ptr noalias readonly %p2, ptr %out_0_0)',1)
    elif mode in ('copy','needed_copy'):
        fast=copy_before_run(fast)
    return source.replace(original,dispatch+'\n\n'+slow+'\n\n'+fast)

for name,ir in [('normal',source),('guard_copy',guarded('copy')),('needed_copy',guarded('needed_copy'))]:
    (directory/(name+'.ll')).write_text(ir)

if Path("driver.c").exists():
    variants = ["guard_copy", "needed_copy"]
    decls = "\n".join(f"extern int32_t {v}_vn2_call_arrange(const vn2_vec *, const Direction *, vn2_vec *);" for v in variants)
    fns = ["vn2_call_arrange", *(v+"_vn2_call_arrange" for v in variants), "rust_powersort", "rust_standard"]
    names = ["normal", *variants, "rust_powersort", "rust_std"]
    setup = "#ifdef RULE_READ\n" + decls + "\nstatic Sort const sorts[] = {" + ", ".join(fns) + "};\nstatic const char *names[] = {" + ", ".join('"'+n+'"' for n in names) + "};\n#elif defined(LAYOUT)"
    text = Path("driver.c").read_text()
    assert text.count("#ifdef LAYOUT")==1
    Path("controlled.c").write_text(text.replace("#ifdef LAYOUT", setup))
