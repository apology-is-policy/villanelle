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

def helper(control):
    wrapper = re.search(r'define i32 @vn2_call_ordering__'+control+r'[^\n]*\n([\s\S]*?)^}', source, re.M)[1]
    matches = re.findall(r'call fastcc i32 @(vn2_ctrl_\d+)\(', wrapper)
    name, = matches
    definition, = re.findall(r'^define internal fastcc i32 @'+name+r'\([^\n]*?\) nounwind \{\n[\s\S]*?^}', source, re.M)
    return name, definition

def with_first_read(fast, mode):
    natural, scan = helper('natural_run')
    insertion, insert = helper('insert_at')
    comparator, compare = helper('comparator')
    assert scan.count('@'+comparator+'(') == 2 and insert.count('@'+comparator+'(') == 1
    assert fast.count('@'+natural+'(') == 1 and fast.count('@'+insertion+'(') == 1
    compare = compare.replace('@'+comparator+'(', '@study.observe(', 1)
    target = re.search(r'  (%r\d+) = load ptr, ptr %slot_0\n  (%r\d+) = getelementptr (%vn2.struct.\d+), ptr \1, i32 0, i32 0\n  (%r\d+) = load i1, ptr \2\n', compare)
    assert target and '%p0, ptr %slot_0' in compare
    assert re.search(r'^'+re.escape(target[3])+r' = type \{ i1 \}', source, re.M)
    # The specialized compare receiver is an internal pair of its real pointer
    # and a byte. 2 means that no source read has occurred in this preparation.
    before = '''  %state.value = getelementptr { ptr, i8 }, ptr %p0, i32 0, i32 1
'''
    read = '''  %rule = load ptr, ptr %p0
  %observed = load i1, ptr %rule
  %byte = zext i1 %observed to i8
  store i8 %byte, ptr %state.value
'''
    if mode=='lazy':
        at_load = before + '''  %previous = load i8, ptr %state.value
  %unseen = icmp eq i8 %previous, 2
  br i1 %unseen, label %first.read, label %cached
first.read:
''' + read + '''  br label %value.ready
cached:
  %prior = trunc i8 %previous to i1
  br label %value.ready
value.ready:
  ''' + target[4] + ''' = phi i1 [ %observed, %first.read ], [ %prior, %cached ]
'''
    else:
        at_load = before + read.replace('%observed',target[4])
    compare=compare[:target.start()]+at_load+compare[target.end():]
    scan=scan.replace('@'+natural+'(', '@study.scan(').replace('@'+comparator+'(', '@study.observe(')
    fast=fast.replace('@'+natural+'(', '@study.scan(')
    fast=fast.replace('  store ptr %p2, ptr %slot_2', '''  %state = alloca { ptr, i8 }
  %field = getelementptr { ptr, i8 }, ptr %state, i32 0, i32 1
  store ptr %p2, ptr %state
  store i8 2, ptr %field
  store ptr %state, ptr %slot_2''',1)
    helpers=scan+'\n\n'+compare
    if mode=='lazy':
        insert=insert.replace('@'+insertion+'(', '@study.insert(').replace('@'+comparator+'(', '@study.observe(')
        fast=fast.replace('@'+insertion+'(', '@study.insert(')
        helpers+='\n\n'+insert
    else:
        arm, = re.finditer(r'^b0_s3_arm0_1:\n',fast,re.M)
        # Once the read-only run scan has completed, continue with the local
        # snapshot if the source comparator observed it, or use its live input.
        suffix=fast[arm.end():-1]
        decision='''  %seen.byte = load i8, ptr %field
  %seen = icmp ne i8 %seen.byte, 2
'''
        if mode=='captured':
            decision+='''  %selected = select i1 %seen, ptr %field, ptr %p2
  store ptr %selected, ptr %slot_2
'''
        else:
            assert mode=='split'
            decision+='''  br i1 %seen, label %use.cached, label %use.live
use.live:
  store ptr %p2, ptr %slot_2
'''
            # Duplicate just the continuation so the cached source is a local
            # address throughout its insertion loop. The other branch remains live.
            labels=re.findall(r'^(\w+):$',suffix,re.M)
            rename={m:m+'.cached' for m in set(labels+re.findall(r'(?<=%)(r\d+)(?= =)',suffix))}
            def scoped(match):
                return rename.get(match[0],match[0])
            cloned=re.sub(r'\b[a-zA-Z_]\w*\b',scoped,suffix)
            suffix=suffix+'use.cached:\n  store ptr %field, ptr %slot_2\n'+cloned
        fast=fast[:arm.end()]+decision+suffix+'}'
    return fast+'\n\n'+helpers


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
    slow=original.replace('@'+control+'(', '@study.prepare.ordinary(',1)
    fast=original.replace('@'+control+'(', '@study.prepare.fast(',1)
    if mode=='attribute':
        fast=fast.replace('ptr %p2, ptr %out_0_0)', 'ptr noalias readonly %p2, ptr %out_0_0)',1)
    elif mode=='copy':
        fast=copy_before_run(fast)
    elif mode in ('lazy','captured','split'):
        fast=with_first_read(fast, mode)
    return source.replace(original,dispatch+'\n\n'+slow+'\n\n'+fast)

for name,ir in [('normal',source),('lazy',guarded('lazy')),('captured',guarded('captured')),('split',guarded('split'))]:
    (directory/(name+'.ll')).write_text(ir)

if Path("driver.c").exists():
    variants = ["lazy", "captured", "split"]
    decls = "\n".join(f"extern int32_t {v}_vn2_call_arrange(const vn2_vec *, const Direction *, vn2_vec *);" for v in variants)
    fns = ["vn2_call_arrange", *(v+"_vn2_call_arrange" for v in variants), "rust_powersort", "rust_standard"]
    names = ["normal", *variants, "rust_powersort", "rust_std"]
    setup = "#ifdef RULE_READ\n" + decls + "\nstatic Sort const sorts[] = {" + ", ".join(fns) + "};\nstatic const char *names[] = {" + ", ".join('"'+n+'"' for n in names) + "};\n#elif defined(LAYOUT)"
    text = Path("driver.c").read_text()
    assert text.count("#ifdef LAYOUT")==1
    Path("controlled.c").write_text(text.replace("#ifdef LAYOUT", setup))
