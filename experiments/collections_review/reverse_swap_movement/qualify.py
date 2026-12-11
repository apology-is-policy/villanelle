"""Preserve checked exchange outcomes and regenerate the matched-work observations."""
import hashlib
from pathlib import Path
import re
import shutil
import subprocess
import sys
import generate

def run(*args, **kw):
    subprocess.run(args, check=True, **kw)

def exchange(cli, study, destination):
    for width in [32,64]:
        here=destination/f"exchange-{width}"
        here.mkdir()
        src=study/"exchange.rails"
        for cmd, name in [("emit-c","exchange.h"),("emit-llvm","ordinary.ll")]:
            with (here/name).open("w") as out:
                run(cli,cmd,src,"--usize",str(width),stdout=out)
        ordinary=(here/"ordinary.ll").read_text()
        expr=r"(swap_items_\d+:\n)"
        for kind in ["ordinary","typed","copied"]:
            candidate=ordinary if kind=="ordinary" else generate.swap_body(ordinary,kind,"%vn2.struct.0",1)
            if "@llvm.memcpy.p0.p0.i64(" in candidate and "declare void @llvm.memcpy.p0.p0.i64(" not in candidate:
                candidate+="\ndeclare void @llvm.memcpy.p0.p0.i64(ptr,ptr,i64,i1 immarg)\n"
            observed,n=re.subn(expr, r"\1  call void @observed_move()\n",candidate)
            assert n==1
            (here/(kind+"-counted.ll")).write_text(observed+"\ndeclare void @observed_move()\n")
            for opt in [0,2]:
                flags=["-DBITS32"] if width==32 else []
                name=f"{kind}-O{opt}"
                run("clang",f"-O{opt}","-Wno-override-module","-std=c11","-Wall","-Wextra","-Werror",
                    *flags,"-I.",kind+"-counted.ll",study/"exchange.c","-o",name,cwd=here)
                print(width,kind,opt,flush=True)
                run(here/name,cwd=here)

def counted(prior, archived, here):
    run(sys.executable,Path(__file__).with_name("generate.py"),archived/"qualification",cwd=here)
    mapping=[("distance","copied"),("scoped","both")]
    baseline=(archived/"counts/pairs.sha256").read_text()
    references={line.split()[1]:line.split()[0] for line in baseline.splitlines()}
    for second,third in mapping:
        d=here/(second+"-"+third)
        d.mkdir()
        tools=d/"tools"; tools.mkdir()
        for name in ["timing.py","count_work.sh"]:
            shutil.copyfile(prior/name,tools/name)
        s=(prior/"count_work.py").read_text()
        old='instrument(module, mode == "split")'
        assert s.count(old)==1
        (tools/"count_work.py").write_text(s.replace(old,"instrument(module, False)"))
        for mode, source in [('original','ordinary'),('copy',second),('split',third)]:
            shutil.copyfile(here/(source+".ll"),d/(mode+"-profile-64.ll"))
        shutil.copyfile(archived/"qualification/profile-64.h",d/"profile-64.h")
        run("bash",tools/"count_work.sh",archived/"source",cwd=d)
        for line in (d/"pairs.sha256").read_text().splitlines():
            sha,name=line.split()
            assert sha==references[name] and hashlib.sha256((d/name).read_bytes()).hexdigest()==sha
        assert (d/"counted-summary.txt").read_bytes()==(archived/"counts/counted-summary.txt").read_bytes()
        print(second,third,"all five counted workloads and every original owner pair matched",flush=True)

if __name__=="__main__":
    cli,prior,archived,here=map(lambda s:Path(s).resolve(),sys.argv[1:])
    exchange(cli,Path(__file__).resolve().parent,here)
    counted(prior,archived,here)
