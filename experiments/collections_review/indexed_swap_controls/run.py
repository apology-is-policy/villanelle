import csv,os,statistics,subprocess as sp,sys
from collections import defaultdict
from pathlib import Path

this=Path(__file__).resolve().parent
base=this.parent/'indexed_swap'
out=Path(sys.argv[2]).resolve()
out.mkdir(parents=True,exist_ok=True)
compiler=Path(sys.argv[1]).resolve()
def run(*cmd,**kwargs):return sp.run(list(map(str,cmd)),check=True,**kwargs)
def write_result(path,*cmd,**kwargs):
    with (out/path).open('w') as stream:run(*cmd,stdout=stream,**kwargs)
write_result('source.ll',compiler,'emit-llvm',base/'exchange.rails','--usize','64')
write_result('exchange.h',compiler,'emit-c',base/'exchange.rails','--usize','64')
kinds=['original','split','bytes','split_bytes','ordered','ordered_bytes']
objects=[]
for kind in kinds:
    run('python3',this/'controls.py',out/'source.ll',kind,out/(kind+'.ll'))
    obj=out/(kind+'.o')
    run('clang','-O3','-march=native','-Wno-override-module','-c',out/(kind+'.ll'),'-o',obj)
    run('objcopy','--keep-global-symbol=swap_'+kind,obj)
    objects.append(obj)
run('rustc','--edition','2024','-D','warnings','-C','opt-level=3','-C','target-cpu=native',
    '--crate-type=staticlib',base/'baseline.rs','-o',out/'rust.a')
original=(base/'measure.c').read_text()
decls='\n'.join('extern int32_t swap_'+kind+'(vn2_vec *, uint64_t, uint64_t);' for kind in kinds)
names=kinds+['rust']
decls+='\nstatic const char *implementations_names[] = {'+', '.join('"'+n+'"' for n in names)+'};'
decls+='\nstatic Swap volatile implementations[] = {'+', '.join(['swap_'+k for k in kinds]+['rust_checked_swap'])+'};'
original=original.replace('static Swap volatile implementations[] = {vn2_call_exchange, rust_checked_swap};',decls)
original=original.replace('TRIALS = 11','TRIALS = 28')
original=original.replace('half < 2','half < 7').replace('(trial + half) % 2','(trial + half) % 7')
original=original.replace('language ? "rust" : "rails"','implementations_names[language]')
(out/'measure.c').write_text(original)
run('clang','-std=c11','-O3','-march=native','-Wall','-Wextra','-Werror','-I',out,out/'measure.c',*objects,
    out/'rust.a','-lm','-ldl','-lpthread','-Wl,--wrap=malloc,--wrap=calloc,--wrap=realloc,--wrap=free','-o',out/'meter')
write_result('cpu.txt','lscpu')
write_result('rust.txt','rustc','-Vv')
write_result('clang.txt','clang','--version')
for kind in names:
    write_result(kind+'.asm','objdump','-d','--disassemble='+('rust_checked_swap' if kind=='rust' else 'swap_'+kind),out/'meter')
write_result('timings.csv','taskset','-c',min(os.sched_getaffinity(0)),out/'meter')
groups=defaultdict(lambda:defaultdict(list))
for r in csv.DictReader((out/'timings.csv').open()):
    assert all(int(r[k])==0 for k in ('allocations','requested_bytes','frees'))
    groups[(r['rows'],r['pattern'])][r['implementation']].append(int(r['elapsed_ns'])/int(r['calls']))
with (out/'summary.csv').open('w') as f:
    w=csv.writer(f)
    w.writerow(['rows','pattern','rust_ns']+[k+'_over_rust' for k in kinds])
    for key,times in groups.items():
        assert all(len(times[n])==28 for n in names)
        rust=statistics.median(times['rust'])
        w.writerow([*key,f'{rust:.3f}',*[f'{statistics.median(times[k])/rust:.3f}' for k in kinds]])
print((out/'summary.csv').read_text())
