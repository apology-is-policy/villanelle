"""Equivalent transfer sequences for distinct valid slots, using LLVM object copies."""
import csv,os,statistics,subprocess as sp,sys
from collections import defaultdict
from pathlib import Path
src=Path(__file__).resolve().parent
base=src.parent/'indexed_swap'
out=Path(sys.argv[1]).resolve();out.mkdir(parents=True,exist_ok=True)
def run(*cmd,**kwargs):return sp.run(list(map(str,cmd)),check=True,**kwargs)
def write_result(path,*cmd,**kwargs):
    with (out/path).open('w') as stream:run(*cmd,stdout=stream,**kwargs)
write_result('cpu.txt','lscpu')
write_result('clang.txt','clang','--version')
write_result('rust.txt','rustc','-Vv')
run('rustc','--edition','2024','-D','warnings','-C','opt-level=3','-C','target-cpu=native',
    '--crate-type=staticlib',base/'baseline.rs','-o',out/'rust.a')
original=(src/'typed.ll').read_text()
a=original.index('  %r13 = load %vn2.struct.0')
b=original.index('  br label',a)
stores=original[a:b]
assert '  store %vn2.struct.0 %r13, ptr %r12' in stores
left,right='%r11','%r12'
ty='%vn2.struct.0'
stride=f'i64 ptrtoint (ptr getelementptr ({ty}, ptr null, i32 1) to i64)'
decl='declare void @llvm.memcpy.p0.p0.i64(ptr, ptr, i64, i1 immarg)'
def copy(dst,src):
    return f'  call void @llvm.memcpy.p0.p0.i64(ptr {dst}, ptr {src}, {stride}, i1 false)\n'
def save(tmp,ty):return f'  {tmp} = alloca {ty}\n'
one=copy('%a',left)+copy(left,right)+copy(right,'%a')
two=copy('%a',left)+copy('%b',right)+copy(left,'%b')+copy(right,'%a')
mixed=f'  %saved = load {ty}, ptr {left}\n'+copy(left,right)+f'  store {ty} %saved, ptr {right}\n'
def inside(head,body,extra=''):
    ir=original.replace('entry:\n','entry:\n'+head,1).replace(stores,body)
    return ir+'\n'+decl+'\n'+extra
helper='define internal fastcc void @swap_distinct(ptr noalias %l, ptr noalias %r) noinline nounwind {\nentry:\n'
helper+=save('%a',ty)+one.replace(left,'%l').replace(right,'%r')+'  ret void\n}\n'
names=['typed','whole','double','double_bytes','mixed','helper']
controls=[original,inside(save('%a',ty),one),inside(save('%a',ty)+save('%b',ty),two),
          inside(save('%a','[32 x i8]')+save('%b','[32 x i8]'),two),inside('',mixed),
          inside('',f'  call fastcc void @swap_distinct(ptr {left}, ptr {right})\n',helper)]
for name,ir in zip(names,controls,strict=True):
    if name == 'mixed':
        predicted=out/'independent.ll';predicted.write_text(ir)
        predicted_obj=out/'independent.o'
        run('clang','-O3','-march=native','-Wno-override-module','-c',predicted,'-o',predicted_obj)
        run('objcopy','--dump-section','.text='+str(out/'expected.text'),predicted_obj)
        ir=Path(sys.argv[2]).read_text()
    path=out/(name+'.ll');obj=out/(name+'.o');path.write_text(ir)
    run('clang','-O3','-march=native','-Wno-override-module','-c',path,'-o',obj)
    if name == 'mixed':
        run('objcopy','--dump-section','.text='+str(out/'actual.text'),obj)
        assert (out/'actual.text').read_bytes()==(out/'expected.text').read_bytes()
        print('exact ordinary public mixed-transfer object matches its control')
    run('clang','-std=c11','-O3','-march=native','-Wall','-Wextra','-Werror','-I',src,base/'measure.c',obj,
        out/'rust.a','-lm','-ldl','-lpthread','-Wl,--wrap=malloc,--wrap=calloc,--wrap=realloc,--wrap=free','-o',out/name)
    write_result(name+'.asm','objdump','-d','--disassemble=vn2_call_exchange',out/name)
groups=defaultdict(list)
for i,name in enumerate(names+list(reversed(names))):
    raw=f'{i:02}-{name}.csv'
    write_result(raw,'taskset','-c',min(os.sched_getaffinity(0)),out/name)
    trials=defaultdict(dict)
    for r in csv.DictReader((out/raw).open()):
        assert all(int(r[k])==0 for k in ('allocations','requested_bytes','frees'))
        trials[r['rows'],r['pattern'],r['trial']][r['implementation']]=int(r['elapsed_ns'])
    for (n,p,t),v in trials.items():groups[n,p,name].append(v['rails']/v['rust'])
with (out/'movement-summary.csv').open('w') as f:
    w=csv.writer(f);w.writerow(['rows','pattern']+names)
    for n in ('128','4096','65536'):
        for p in ('random','adjacent','mixed','self','miss'):
            by=[groups[n,p,nm] for nm in names];assert all(len(s)==22 for s in by)
            w.writerow([n,p,*[f'{statistics.median(s):.3f}' for s in by]])
print((out/'movement-summary.csv').read_text())
