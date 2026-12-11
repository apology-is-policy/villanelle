"""Experimental LLVM layouts of the indexed swaps that reject impossible bounds."""
from pathlib import Path
import re,sys
source=Path(sys.argv[1]).read_text()
control=sys.argv[2]
assert control in ("split","alias","bytes","bytes_split")
p=re.compile(r"(?P<tag>%r\d+) = select i1 (?P<valid>%r\d+), i32 0, i32 1\n"
    r"  (?P<distinct>%r\d+) = icmp ne i64 [^\n]+\n"
    r"  (?P<exchange>%r\d+) = and i1 (?P=valid), (?P=distinct)\n"
    r"  br i1 (?P=exchange), label %(?P<move>swap_items_\d+), label %(?P<done>swap_done_\d+)\n"
    r"(?P=move):\n(?P<addresses>  %r\d+ = load ptr, ptr %r\d+\n  (?P<left>%r\d+) = getelementptr (?P<element>%vn2.struct.\d+), [^\n]+\n"
    r"  (?P<right>%r\d+) = getelementptr (?P=element), [^\n]+\n)"
    r"(?P<stores>  %r\d+ = load (?P=element), ptr (?P=left)\n  %r\d+ = load (?P=element), ptr (?P=right)\n"
    r"  store (?P=element) %r\d+, ptr (?P=left)\n  store (?P=element) %r\d+, ptr (?P=right)\n)"
    r"  br label %(?P=done)\n(?P=done):\n"
    r"  switch i32 (?P=tag), label %(?P<invalid>\w+) \[ i32 0, label %(?P<success>\w+) i32 1, label %(?P=invalid) \]\n"
    r"(?P=invalid):\n  unreachable")
made=0
def replace(m):
    global made
    made+=1
    v=m.groupdict();tmp=f"%bench.spare.{made}"
    out=m[0]
    split=control in ('split','alias','bytes_split')
    if split:
        branch=f"br i1 {v['exchange']}, label %{v['move']}, label %{v['done']}"
        valid=f"br i1 {v['valid']}, label %bench.valid.{made}, label %{v['invalid']}\nbench.valid.{made}:\n"
        if control=='split': valid+=f"  br i1 {v['distinct']}, label %{v['move']}, label %{v['done']}"
        else:valid+=f"  br label %{v['move']}"
        out=out.replace(branch,valid)
    if control in ('bytes','bytes_split'):
        # The middle operation tolerates identical indices. The other
        # operands are disjoint from the temporary. Row layout is checked by C.
        stores=(f"  call void @llvm.memcpy.p0.p0.i64(ptr {tmp}, ptr {v['left']}, i64 32, i1 false)\n"
                f"  call void @llvm.memmove.p0.p0.i64(ptr {v['left']}, ptr {v['right']}, i64 32, i1 false)\n"
                f"  call void @llvm.memcpy.p0.p0.i64(ptr {v['right']}, ptr {tmp}, i64 32, i1 false)\n")
        out=out.replace(v['stores'],stores)
    return out

out=[]
for block in re.split(r"(?=^define )",source,flags=re.M):
    before=made;block=p.sub(replace,block)
    if made!=before and control in ('bytes','bytes_split'):
        temps="".join(f"  %bench.spare.{i} = alloca [32 x i8], align 8\n" for i in range(before+1,made+1))
        block=block.replace('entry:\n','entry:\n'+temps,1)
    out.append(block)
assert made==int(sys.argv[4]),made
out="".join(out)
if control in ('bytes','bytes_split') and 'declare void @llvm.memmove.p0.p0.i64(' not in out:
    out+='\ndeclare void @llvm.memmove.p0.p0.i64(ptr, ptr, i64, i1 immarg)\n'
Path(sys.argv[3]).write_text(out)
