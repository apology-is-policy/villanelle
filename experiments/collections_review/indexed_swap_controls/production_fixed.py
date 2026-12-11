"""One executable and fixed Rust entry for every two-entry timing comparison."""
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
names=['original','production','bytes','split_bytes','phi','phi_bytes']
objects=[]
for m in names:
    path=out/(m+'.ll')
    if m=='production':
        ir=(src/'after-split.ll').read_text().replace('@vn2_call_exchange(', '@swap_production(')
    else:
        plain={'phi':'split','phi_bytes':'split_bytes'}.get(m,m)
        run('python3',src/'controls.py',src/'before-split.ll',plain,path)
        ir=path.read_text().replace('@swap_'+plain+'(', '@swap_'+m+'(')
        if m.startswith('phi'):
            ir=ir.replace('  %r8 = select i1 %r7, i32 0, i32 1\n','')
            ir=ir.replace('br i1 %r7, label %swap.within, label %swap_done_1',
                          'br i1 %r7, label %swap.within, label %swap.missed\nswap.missed:\n  br label %swap_done_1')
            ir=ir.replace('swap_done_1:\n','swap_done_1:\n  %r8 = phi i32 [1, %swap.missed], [0, %swap_items_0], [0, %swap.within]\n')
    if m == 'phi':
        predicted=out/'control-phi.ll'
        predicted.write_text(ir)
        predicted_obj=out/'control-phi.o'
        # Same target options as the production object below. Entry alignment
        # affects placement, and we compare the complete function's bytes here.
        run('clang','-O3','-march=native','-Wno-override-module','-c',predicted,'-o',predicted_obj)
        run('objcopy','--dump-section','.text='+str(out/'expected-phi.text'),predicted_obj)
        ir=Path(sys.argv[2]).read_text().replace('@vn2_call_exchange(', '@swap_phi(')
    symbol='swap_'+m
    ir=ir.replace('i64 %p2) nounwind {\nentry:\n  %tag = call','i64 %p2) nounwind align 128 {\nentry:\n  %tag = call')
    assert 'nounwind align 128' in ir
    path.write_text(ir)
    obj=out/(m+'.o')
    run('clang','-O3','-march=native','-Wno-override-module','-c',path,'-o',obj)
    if m == 'phi':
        run('objcopy','--dump-section','.text='+str(out/'actual-phi.text'),obj)
        assert (out/'actual-phi.text').read_bytes() == (out/'expected-phi.text').read_bytes()
        print('Actual and independent phi code match byte for byte')
    run('objcopy','--keep-global-symbol='+symbol,obj);objects.append(obj)
source=(base/'measure.c').read_text()
decls='\n'.join('extern int32_t swap_'+kind+'(vn2_vec *, uint64_t, uint64_t);' for kind in names)
decls+='\nstatic Swap const options[] = {'+', '.join('swap_'+k for k in names)+'};'
source=source.replace('static Swap volatile implementations[] = {vn2_call_exchange, rust_checked_swap};',decls+'\nstatic Swap volatile implementations[] = {NULL, rust_checked_swap};')
source=source.replace('int main(void) {','int main(int argc, char **argv) {\n    assert(argc == 2);\n    unsigned mode = (unsigned)strtoul(argv[1], NULL, 10);\n    assert(mode < sizeof(options) / sizeof(*options));\n    implementations[0] = options[mode];')
source=source.replace('TRIALS = 11','TRIALS = 12')
(out/'measure.c').write_text(source)
run('clang','-std=c11','-O3','-march=native','-Wall','-Wextra','-Werror','-I',src,out/'measure.c',*objects,
    out/'rust.a','-lm','-ldl','-lpthread','-Wl,--wrap=malloc,--wrap=calloc,--wrap=realloc,--wrap=free','-o',out/'meter')
for name in names+['rust']:
    symbol='rust_checked_swap' if name=='rust' else 'swap_'+name
    write_result(name+'.asm','objdump','-d','--disassemble='+symbol,out/'meter')
groups=defaultdict(list)
for i,md in enumerate(list(range(len(names)))+list(reversed(range(len(names))))):
    mode=names[md]
    raw=f'{i:02}-{mode}.csv'
    write_result(raw,'taskset','-c',min(os.sched_getaffinity(0)),out/'meter',md)
    trials=defaultdict(dict)
    for r in csv.DictReader((out/raw).open()):
        assert all(int(r[k])==0 for k in ('allocations','requested_bytes','frees'))
        trials[r['rows'],r['pattern'],r['trial']][r['implementation']]=int(r['elapsed_ns'])
    for (n,p,t),times in trials.items():groups[n,p,mode].append(times['rails']/times['rust'])
with (out/'fixed-summary.csv').open('w') as f:
    w=csv.writer(f);w.writerow(['rows','pattern']+names)
    for n in ('128','4096','65536'):
        for p in ('random','adjacent','mixed','self','miss'):
            by=[groups[n,p,m] for m in names]
            assert all(len(s)==24 for s in by)
            w.writerow([n,p,*[f'{statistics.median(s):.3f}' for s in by]])
print((out/'fixed-summary.csv').read_text())
