"""compare.py VN2 ROOT PART PARTS : check every program of ROOT under each mode of VN2_READS"""
import os,re,resource,subprocess,sys,time,glob,concurrent.futures as cf
vn,root,part,parts=sys.argv[1],sys.argv[2],int(sys.argv[3]),int(sys.argv[4]); MODES=["0","2","0k","3k","2k"]
files=sorted(glob.glob(root+"/**/*.rails",recursive=True)+glob.glob(root+"/**/*.core",recursive=True))
files=[f for i,f in enumerate(files) if i%parts==part]
def go(job):
    f,m=job; env=dict(os.environ,VN2_READS=m[0],VN2_KEEP=str(int("k" in m))); t=time.time()
    try: r=subprocess.run(["bash","-c",'ulimit -v 6000000; TIMEFORMAT="TIME %U"; time "$0" check --counts "$1"',vn,f],capture_output=True,text=True,env=env,timeout=240)
    except subprocess.TimeoutExpired: return f,m,"TIME",0,0,0,240.0,""
    o=r.stdout+r.stderr
    v=re.search(r"(\d+) files checked, (\d+) certificates validated, (\d+) failures",o); n=re.search(r"(\d+) queries, .*? (\d+) nodes of diagrams",o); u=re.search(r"TIME ([\d.]+)",o)
    msg="\n".join(l for l in o.splitlines() if " files checked, " not in l and " queries, " not in l and not l.startswith("TIME"))
    return f,m,(v and "ok" if v and v[3]=="0" else "fails" if v else "BROKEN"),int(v[2]) if v else 0,int(n[1]) if n else 0,int(n[2]) if n else 0,float(u[1]) if u else 0,msg.replace(root,"")
res={}
with cf.ThreadPoolExecutor(4) as p:
    for r in p.map(go,[(f,m) for f in files for m in MODES]): res[r[0],r[1]]=r
short=lambda f:f[len(root)+1:]
for m in MODES:
    rs=[res[f,m] for f in files]
    print(f"MODE {m}: {len(rs)} files, {sum(r[2]=='ok' for r in rs)} ok, {sum(r[2]=='fails' for r in rs)} fail, {sum(r[2] in('TIME','BROKEN') for r in rs)} stopped, {sum(r[3] for r in rs)} certificates, {sum(r[4] for r in rs)} queries, {sum(r[5] for r in rs)} nodes, {sum(r[6] for r in rs):.1f} s")
for f in files:
    b=res[f,"0"]
    for m in MODES[1:]:
        r=res[f,m]
        if r[2]!=b[2]: print(f"VERDICT {short(f)} mode {m}: {b[2]} -> {r[2]}\n   0: {b[7][:300]}\n   {m}: {r[7][:300]}")
        elif r[7]!=b[7] and m!="2": print(f"TEXT {short(f)} mode {m}\n   0: {b[7][:400]}\n   {m}: {r[7][:400]}")
line=lambda f:f"{short(f)[-60:]:60} "+" | ".join(f"{m}: {res[f,m][2]:5} {res[f,m][5]:>10} {res[f,m][6]:7.2f}" for m in MODES)
print("SLOWEST"); [print(line(f)) for f in sorted(files,key=lambda f:-res[f,"0"][6])[:25]]
worse=[f for f in files if res[f,"2k"][6]>1.3*res[f,"0"][6]+0.05 or res[f,"2k"][5]>1.5*res[f,"0"][5]+20000]
print("WORSE IN MODE 2k:",len(worse)); [print(line(f)) for f in sorted(worse,key=lambda f:res[f,"0"][6]-res[f,"2k"][6])[:40]]
