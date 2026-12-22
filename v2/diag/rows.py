"""rows.py VN2 PROGRAMS : the search under each setting (components defined, premises without a choice as rows)"""
import os,re,subprocess,sys,glob,concurrent.futures as cf
vn,root=sys.argv[1:3]; M=["00","02","10","11","12","13"]
port="tube_stats retime waiting_lines buried_pool kick log_settle reserve replay issuing log_repair timeouts buried_kick park schedule store bury group_join wait_heads offer_heads tube_totals enroll global_clock local worker_counts people_totals log_change log_kick".split()
files=[f"{root}/tests/beanstalkd/{p}.rails" for p in port]; files=[f for f in files if os.path.exists(f)]+sorted(glob.glob("v2/diag/order/*.rails"))
def go(j):
    f,m=j; env=dict(os.environ,VN2_DEFINE=m[0],VN2_UNITS=m[1],VN2_PROFILE="1")
    try: r=subprocess.run(["bash","-c",'ulimit -v 6000000; TIMEFORMAT="TIME %U"; time "$0" check --counts "$1"',vn,f],capture_output=True,text=True,env=env,timeout=90)
    except subprocess.TimeoutExpired: return f,m,("TIME",0,0,90.0)
    o=r.stdout+r.stderr; n=lambda p:int(x[1]) if (x:=re.search(p,o)) else 0
    v=re.search(r"certificates validated, (\d+) failures",o); u=re.search(r"TIME ([\d.]+)",o); c=re.search(r"\[([PJFLOBW]\w+)\]",o)
    if "panicked" in o: print(f,m,o[-600:])
    prof[f,m]=sorted((l for l in o.splitlines() if l.startswith("PROFILE")),key=lambda l:-int(l.split()[1]))[:2]
    return f,m,("ok" if v and v[1]=="0" else c[1] if c else "BROKEN",n(r"(\d+) nodes"),n(r"(\d+) theory checks"),float(u[1]) if u else 0)
res={}; prof={}
with cf.ThreadPoolExecutor(4) as p:
    for f,m,r in p.map(go,[(f,m) for f in files for m in M]): res[f,m]=r
print("each: verdict, nodes, theory checks, seconds"); print(" "*14+"".join(f"{'define '+m[0]+' units '+m[1]:>31}" for m in M))
for f in files: print(f"{os.path.basename(f)[:-6]:14}"+"".join(f"{res[f,m][0]:>7}{res[f,m][1]:>10}{res[f,m][2]:>8}{res[f,m][3]:>6.2f}" for m in M))
print(f"{'all':14}"+"".join(f"{sum(res[f,m][0]=='ok' for f in files):>7}{sum(res[f,m][1] for f in files):>10}{sum(res[f,m][2] for f in files):>8}{sum(res[f,m][3] for f in files):>6.0f}" for m in M))
print("the largest questions")
for f in files:
    for m in M:
        for l in prof.get((f,m),[]): print(os.path.basename(f)[:-6],m,l[8:300])
