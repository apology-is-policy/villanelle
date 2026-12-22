"""eq.py PROGRAMS NAME=VN2... : verdict, nodes, theory checks and seconds of each program under each compiler"""
import os,re,subprocess,sys,glob,collections,concurrent.futures as cf
root=sys.argv[1]; vn=dict(a.split("=") for a in sys.argv[2:]); M=list(vn)
port="tube_stats retime waiting_lines buried_pool kick log_settle reserve replay issuing log_repair timeouts buried_kick park schedule store bury group_join wait_heads offer_heads tube_totals enroll global_clock local worker_counts people_totals log_change log_kick".split()
files=[f"{root}/tests/beanstalkd/{p}.rails" for p in port]; files=[f for f in files if os.path.exists(f)]+sorted(glob.glob("v2/diag/eq/shapes/*.rails"))
def go(j):
    f,m=j
    try: r=subprocess.run(["bash","-c",'ulimit -v 6000000; TIMEFORMAT="TIME %U"; time "$0" check --counts "$1"',vn[m],f],capture_output=True,text=True,timeout=90)
    except subprocess.TimeoutExpired: return f,m,("TIME",0,0,90.0)
    o=r.stdout+r.stderr; n=lambda p:int(x[1]) if (x:=re.search(p,o)) else 0
    v=re.search(r"certificates validated, (\d+) failures",o); u=re.search(r"TIME ([\d.]+)",o); c=re.search(r"\[([PJFLOBW]\w+)\]",o)
    if "panicked" in o: print(f,m,o[-600:])
    return f,m,("ok" if v and v[1]=="0" else c[1] if c else "BROKEN",n(r"(\d+) nodes"),n(r"(\d+) theory checks"),float(u[1]) if u else 0)
res={}
with cf.ThreadPoolExecutor(4) as p:
    for f,m,r in p.map(go,[(f,m) for f in files for m in M]): res[f,m]=r
print("each: verdict, nodes, theory checks, seconds"); print(" "*14+"".join(f"{m:>31}" for m in M))
for f in files: print(f"{os.path.basename(f)[:-6]:14}"+"".join(f"{res[f,m][0]:>7}{res[f,m][1]:>10}{res[f,m][2]:>8}{res[f,m][3]:>6.2f}" for m in M))
print(f"{'all':14}"+"".join(f"{sum(res[f,m][0]=='ok' for f in files):>7}{sum(res[f,m][1] for f in files):>10}{sum(res[f,m][2] for f in files):>8}{sum(res[f,m][3] for f in files):>6.1f}" for m in M))
print("failed premises that leave a choice, by kind")
def choices(j):
    f,m=j
    try: r=subprocess.run([vn[m],"check",f],capture_output=True,text=True,env=dict(os.environ,VN2_CHOICE="1"),timeout=90); return f,m,collections.Counter(l[7:] for l in r.stderr.splitlines() if l.startswith("CHOICE "))
    except subprocess.TimeoutExpired: return f,m,{"TIME":1}
some=[f"v2/diag/eq/shapes/{n}.rails" for n in "r7 r10 r12 r14 r16 last16 both8 counter".split()]
with cf.ThreadPoolExecutor(4) as p:
    for f,m,c in p.map(choices,[(f,m) for f in some for m in M]): print(f"{os.path.basename(f)[:-6]:8}{m:12}",", ".join(f"{k} {n}" for k,n in sorted(c.items(),key=lambda x:-x[1])[:9]))
