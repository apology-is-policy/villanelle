"""usage: affected.py V2-DIR SHARD SHARDS MODULE...   Run the fixtures that import one of the modules, one after the other; print failures and a total."""
import os,re,subprocess,sys,time
os.chdir(sys.argv[1]); k,n=int(sys.argv[2]),int(sys.argv[3]); ch={"applications/beanstalkd/"+m+".rails" for m in sys.argv[4:]}; ch|={"tests/beanstalkd/"+m+".rails" for m in sys.argv[4:]}
def imp(p,m={}):
    p=os.path.normpath(p)
    if p in m: return m[p]
    m[p]={p}
    for x in re.findall(r'^import "([^"]+)"',open(p).read(),re.M): m[p]=m[p]|imp(os.path.join(os.path.dirname(p),x))
    return m[p]
fs=["tests/beanstalkd/"+f for f in sorted(os.listdir("tests/beanstalkd")) if f.endswith(".rails")]
use=[f for f in fs if not ch or imp(f)&ch]; use.sort(key=os.path.getsize,reverse=True); mine=use[k::n]; runs=bad=0; t=time.time()
for f in mine:
    r=subprocess.run([os.environ["VN"],"test",f],capture_output=True,text=True); o=(r.stdout+r.stderr).strip().splitlines()
    m=re.search(r"(\d+) runs, (\d+) of them compared.* (\d+) failures",o[-1] if o else "")
    if m and r.returncode==0: runs+=int(m[1])
    else: bad+=1; print("\n".join(l[:260] for l in o[:6]),flush=True)
print(f"part {k+1} of {n}: {len(mine)} of {len(use)} affected fixtures, {runs} runs, {bad} fixtures fail, {time.time()-t:.0f}s")
sys.exit(1 if bad or not mine else 0)
