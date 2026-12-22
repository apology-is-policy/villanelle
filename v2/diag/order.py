"""order.py VN2 PROGRAMS : the search under each order of the premises, on the files where it matters"""
import os,re,subprocess,sys,glob,concurrent.futures as cf
vn,root=sys.argv[1:3]; M="012345"
port="tube_stats retime waiting_lines buried_pool kick log_settle reserve replay issuing log_repair timeouts buried_kick park schedule store bury group_join wait_heads offer_heads tube_totals enroll global_clock local worker_counts people_totals log_change log_kick".split()
files=[f"{root}/tests/beanstalkd/{p}.rails" for p in port]; files=[f for f in files if os.path.exists(f)]+sorted(glob.glob("v2/diag/order/*.rails"))
def go(j):
    f,m=j
    try: r=subprocess.run(["bash","-c",'ulimit -v 6000000; TIMEFORMAT="TIME %U"; time "$0" check --counts "$1"',vn,f],capture_output=True,text=True,env=dict(os.environ,VN2_ORDER=m),timeout=120)
    except subprocess.TimeoutExpired: return f,m,("TIME",0,120.0)
    o=r.stdout+r.stderr; v=re.search(r"certificates validated, (\d+) failures",o); n=re.search(r"(\d+) nodes",o); u=re.search(r"TIME ([\d.]+)",o); c=re.search(r"\[(\w+)\]",o)
    return f,m,("ok" if v and v[1]=="0" else c[1] if c else "BROKEN",int(n[1]) if n else 0,float(u[1]) if u else 0)
res={}
with cf.ThreadPoolExecutor(4) as p:
    for f,m,r in p.map(go,[(f,m) for f in files for m in M]): res[f,m]=r
print(" "*16+"".join(f"{'order '+m:>26}" for m in M))
for f in files: print(f"{os.path.basename(f)[:-6]:16}"+"".join(f"{res[f,m][0]:>7}{res[f,m][1]:>12}{res[f,m][2]:>7.2f}" for m in M))
print(f"{'all':16}"+"".join(f"{sum(res[f,m][0]=='ok' for f in files):>7}{sum(res[f,m][1] for f in files):>12}{sum(res[f,m][2] for f in files):>7.1f}" for m in M))
