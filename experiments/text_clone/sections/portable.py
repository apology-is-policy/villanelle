"""Generate ordinary target-independent copy fallback and test the wasm32 C ABI."""
import argparse
from pathlib import Path
import shutil
import subprocess
import sys
from retarget import adapt

here=Path(__file__).resolve().parent
def run(args,**kw):
    return subprocess.run([str(x) for x in args],check=True,text=True,**kw)

def emit(vn2,source,target,fmt,bits):
    target.write_text(run([vn2,fmt,source,'--usize',bits],capture_output=True).stdout)

def generate(args):
    out=args.out.resolve();out.mkdir(parents=True,exist_ok=True)
    src=out/'source.rails';src.write_text((here.parent/'native'/'ranges.rails.in').read_text().replace('<NUL>','\0'))
    for bits in (32,64):
        for kind,vn2 in [('cp100',args.baseline),('fallback',args.candidate)]:
            d=out/kind/str(bits);d.mkdir(parents=True)
            emit(vn2,src,d/'module.h','emit-c',bits)
            for name,source in [('module',src),('other',here/'other.rails')]:
                path=d/(name+'.ll')
                emit(vn2,source,path,'emit-llvm',bits)
                ir=path.read_text()
                if kind=='fallback':ir=adapt(ir,None)
                assert '@vn2_literal_region' not in ir and '.vn2lit.' not in ir
                path.write_text(ir)
    for name in ('windows.c','origins.c','wasm.c'):shutil.copyfile(here/name,out/name)

def wasm(args):
    out=args.out.resolve()
    for opt in (0,2):
        observations=[]
        for kind in ('cp100','fallback'):
            d=out/kind/'32'
            common=['clang','--target=wasm32-unknown-unknown',f'-O{opt}','-ffreestanding','-fno-builtin']
            run([*common,'-Wno-override-module','-c',d/'module.ll','-o',d/'module.o'])
            run([*common,'-I',d,'-c',out/'wasm.c','-o',d/'host.o'])
            # Require type agreement with the actual wasm32 C size_t ABI.
            result=subprocess.run([args.linker,'--fatal-warnings','--no-entry','--export=probe',
                                   d/'module.o',d/'host.o','-o',d/'study.wasm'],capture_output=True,text=True)
            if result.returncode:
                assert 'signature mismatch: malloc' in result.stderr,result.stderr
                print(kind,'-O'+str(opt),result.stderr,flush=True)
                observations.append('allocator ABI mismatch')
            else:
                run(['node','-e',"WebAssembly.instantiate(require('fs').readFileSync(process.argv[1])).then(x=>process.exit(x.instance.exports.probe()))",d/'study.wasm'])
                observations.append('executed')
        assert observations[0]==observations[1],observations
        print('wasm32',opt,observations,flush=True)

if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    subs=parser.add_subparsers(dest='mode',required=True)
    g=subs.add_parser('generate');g.add_argument('baseline');g.add_argument('candidate');g.add_argument('out',type=Path)
    g=subs.add_parser('wasm');g.add_argument('out',type=Path);g.add_argument('linker')
    args=parser.parse_args()
    (generate if args.mode=='generate' else wasm)(args)
