"""Original two-entry C harness against Rust, separate executables for the two LLVM modules."""
import csv,os,statistics,subprocess as sp,sys
from collections import defaultdict
from pathlib import Path
src=Path(__file__).resolve().parent
base=src.parent/'indexed_swap'
ir=Path(sys.argv[1]).resolve();out=Path(sys.argv[2]).resolve()
out.mkdir(parents=True,exist_ok=True)
def run(*cmd,**kwargs):return sp.run(list(map(str,cmd)),check=True,**kwargs)
def write_result(path,*cmd,**kwargs):
    with (out/path).open('w') as stream:run(*cmd,stdout=stream,**kwargs)
write_result('cpu.txt','lscpu')
write_result('clang.txt','clang','--version')
write_result('rust.txt','rustc','-Vv')
run('rustc','--edition','2024','-D','warnings','-C','opt-level=3','-C','target-cpu=native',
    '--crate-type=staticlib',base/'baseline.rs','-o',out/'rust.a')
for mode,llvm in [('old',src/'before-split.ll'),('new',ir/'exchange.ll')]:
    obj=out/(mode+'.o')
    run('clang','-O3','-march=native','-Wno-override-module','-c',llvm,'-o',obj)
    run('clang','-std=c11','-O3','-march=native','-Wall','-Wextra','-Werror','-I',ir,base/'measure.c',obj,
        out/'rust.a','-lm','-ldl','-lpthread','-Wl,--wrap=malloc,--wrap=calloc,--wrap=realloc,--wrap=free','-o',out/mode)
    write_result(mode+'.asm','objdump','-d','--disassemble=vn2_call_exchange',out/mode)
    write_result(mode+'-rust.asm','objdump','-d','--disassemble=rust_checked_swap',out/mode)
groups=defaultdict(lambda:defaultdict(list))
for i,mode in enumerate(('old','new','new','old')):
    raw=f'{i}-{mode}.csv'
    write_result(raw,'taskset','-c',min(os.sched_getaffinity(0)),out/mode)
    for r in csv.DictReader((out/raw).open()):
        assert all(int(r[k])==0 for k in ('allocations','requested_bytes','frees'))
        groups[r['rows'],r['pattern']][mode,r['implementation']].append(int(r['elapsed_ns'])/int(r['calls']))
with (out/'summary.csv').open('w') as f:
    w=csv.writer(f);w.writerow(['rows','pattern','old_ns','old_rust_ns','new_ns','new_rust_ns','old_over_rust','new_over_rust'])
    for key,times in groups.items():
        assert all(len(trials)==22 for trials in times.values())
        a,b,c,d=[statistics.median(times[m,k]) for m in ['old','new'] for k in ['rails','rust']]
        w.writerow([*key,*[f'{n:.3f}' for n in [a,b,c,d,a/b,c/d]]])
print((out/'summary.csv').read_text())
