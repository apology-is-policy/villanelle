"""Measure equivalent bounds dispatch and move shapes on the public swap ABI."""
import re
import sys
from pathlib import Path

source, kind, output = sys.argv[1:]
ir = Path(source).read_text()
assert kind in ("original", "split", "bytes", "split_bytes", "ordered", "ordered_bytes")
# The generator already proves both slots exist and are distinct in the move block.
shape = re.compile(
    r"(?P<left_ok>%r\d+) = icmp ult i64 (?P<left>%r\d+), (?P<len>%r\d+)\n"
    r"  (?P<right_ok>%r\d+) = icmp ult i64 (?P<right>%r\d+), (?P=len)\n"
    r"  (?P<valid>%r\d+) = and i1 (?P=left_ok), (?P=right_ok)\n"
    r"  (?P<tag>%r\d+) = select i1 (?P=valid), i32 0, i32 1\n"
    r"  (?P<distinct>%r\d+) = icmp ne i64 (?P=left), (?P=right)\n"
    r"  (?P<move>%r\d+) = and i1 (?P=valid), (?P=distinct)\n"
    r"  br i1 (?P=move), label %(?P<items>swap_items_\d+), label %(?P<done>swap_done_\d+)")
match, = shape.finditer(ir)
v=match.groupdict()
end = ir.index(v["done"] + ":\n", match.end())
body = ir[match.end():end]
loads = re.compile(r"  %r\d+ = load (?P<ty>%vn2.struct.\d+), ptr (?P<a>%r\d+)\n"
                   r"  %r\d+ = load (?P=ty), ptr (?P<b>%r\d+)\n"
                   r"  store (?P=ty) %r\d+, ptr (?P=a)\n  store (?P=ty) %r\d+, ptr (?P=b)\n")
access,=loads.finditer(body)
if 'bytes' in kind:
    a,b,ty = (access[k] for k in ('a','b','ty'))
    # The LLVM target computes the whole stride including padding.
    size = f"i64 ptrtoint (ptr getelementptr ({ty}, ptr null, i32 1) to i64)"
    def copy(dst,src):
        return f"  call void @llvm.memcpy.p0.p0.i64(ptr {dst}, ptr {src}, {size}, i1 false)\n"
    body=body.replace(access[0],copy('%swap.spare',a)+copy(a,b)+copy(b,'%swap.spare'))
head=match[0]
if kind.startswith(('split','ordered')):
    # The public failure and equal-index outcomes remain observable.
    begin=head.index(v['move']+' = and')
    if kind.startswith('split'):
        head=head[:begin]+f"br i1 {v['valid']}, label %swap.within, label %{v['done']}\n"
    else:
        head=head[:begin]+f"br i1 {v['left_ok']}, label %swap.check.right, label %{v['done']}\nswap.check.right:\n  br i1 {v['right_ok']}, label %swap.within, label %{v['done']}\n"
    head+=f"swap.within:\n  br i1 {v['distinct']}, label %{v['items']}, label %{v['done']}"
ir=ir[:match.start()]+head+body+ir[end:]
if 'bytes' in kind:
    inside=ir.rindex('entry:\n',0,match.start())+len('entry:\n')
    ir=ir[:inside]+f"  %swap.spare = alloca {ty}\n"+ir[inside:]
    if 'declare void @llvm.memcpy.p0.p0.i64(' not in ir:
        ir+='\ndeclare void @llvm.memcpy.p0.p0.i64(ptr, ptr, i64, i1 immarg)\n'
Path(output).write_text(ir.replace('@vn2_call_exchange(', '@swap_'+kind+'('))
