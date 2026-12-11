import csv,os,statistics,subprocess as sp,sys
from collections import defaultdict
from pathlib import Path
emit=Path(sys.argv[1]).resolve();out=Path(sys.argv[2]).resolve();out.mkdir(parents=True,exist_ok=True)
def run(*cmd,**kwargs):return sp.run(list(map(str,cmd)),check=True,**kwargs)
def write_result(path,*cmd,**kwargs):
    with (out/path).open('w') as stream:run(*cmd,stdout=stream,**kwargs)
write_result('cpu.txt','lscpu');write_result('clang.txt','clang','--version');write_result('rust.txt','rustc','-Vv')
w=csv.writer((out/'layouts-summary.csv').open('w'));w.writerow(['shape','rows','pattern','old_over_rust','new_over_rust'])
for d in sorted(emit.iterdir()):
    shape=d.name
    for mode in ['old','new']:
        obj=out/(mode+'.o');run('clang','-O3','-march=native','-Wno-override-module','-c',d/(mode+'.ll'),'-o',obj)
        run('objcopy','--dump-section','.text='+str(out/(mode+'.text')),obj)
    if not (d/'baseline.rs').is_file():
        same=(out/'old.text').read_bytes()==(out/'new.text').read_bytes()
        print(shape,'scalar target bytes identical',same)
        if not same:
            for mode in ['old','new']:write_result(shape+'-'+mode+'.asm','objdump','-d',out/(mode+'.o'))
        continue
    run('rustc','--edition','2024','-D','warnings','-C','opt-level=3','-C','target-cpu=native',
          '--crate-type=staticlib',d/'baseline.rs','-o',out/'rust.a')
    for mode in ['old','new']:
        run('clang','-std=c11','-O3','-march=native','-Wall','-Wextra','-Werror','-I',d,d/'measure.c',out/(mode+'.o'),
            out/'rust.a','-lm','-ldl','-lpthread','-Wl,--wrap=malloc,--wrap=calloc,--wrap=realloc,--wrap=free','-o',out/mode)
        write_result(shape+'-'+mode+'.asm','objdump','-d','--disassemble=vn2_call_exchange',out/mode)
    groups=defaultdict(list)
    for i,mode in enumerate(('old','new','new','old')):
        raw=shape+'-'+str(i)+'-'+mode+'.csv';write_result(raw,'taskset','-c',min(os.sched_getaffinity(0)),out/mode)
        trials=defaultdict(dict)
        for r in csv.DictReader((out/raw).open()):
            assert all(int(r[k])==0 for k in ('allocations','requested_bytes','frees'))
            trials[r['rows'],r['pattern'],r['trial']][r['implementation']]=int(r['elapsed_ns'])
        for (n,p,t),v in trials.items():groups[n,p,mode].append(v['rails']/v['rust'])
    for n in ('128','4096','65536'):
        for p in ('random','adjacent','mixed','self','miss'):
            by=[groups[n,p,m] for m in ['old','new']];assert all(len(s)==22 for s in by)
            w.writerow([shape,n,p,*[f'{statistics.median(s):.3f}' for s in by]])
