"""The counts of the policies of links, seed by seed, and eight seeds with little work that have the least numbers of the test together."""
import re,subprocess,time,json,itertools,sys,concurrent.futures as cf
import os
VN2=os.environ.get('VN2','/Users/northkillpd/Documents/Codex/2026-10-24/we/work/v2-build-claude/target/release/vn2')
def one(a):
    s,n=a; t=time.time(); o=subprocess.run(['nice',VN2,'fuzz','--policies','--slice',str(s),'--seed',str(n),'--count','1'],capture_output=True,text=True).stdout; t=time.time()-t
    at=o[o.index('programs about links')-3:]
    I=lambda p: int(re.search(p,at)[1]) if re.search(p,at) else None
    c=dict(broken=I(r'(\d+) broken by a run and refused'),acc=I(r'\((\d+) of them forbid something'),tasks=I(r'tasks run beside (\d+)\)'),ref=I(r'(\d+) refused that no first run breaks'),stored=I(r'(\d+) for what a control stores'),last=I(r'weakened until every first run keeps them, (\d+) accepted'),
      entered=I(r'have (\d+) beginnings'),loops=I(r'(\d+) loops'),bound=I(r'(\d+) lexical boundaries'),stores=I(r'(\d+) states of stores'),stops=I(r'(\d+) of stops'),kept=I(r'(\d+) that a boundary keeps'),behind=I(r'(\d+) exits with the resource behind'),pay=I(r'and (\d+) with it in the payload'),runs=I(r'for one, (\d+) runs under it'))
    return [s,n,round(t,2),c,o.split('\n')[-2]]
if __name__=='__main__':
    first,count=int(sys.argv[1]),int(sys.argv[2])
    with cf.ThreadPoolExecutor(4) as ex: rs=list(ex.map(one,[(s,n) for s in (2,4) for n in range(first,first+count)]))
    print('findings lines',{r[4] for r in rs}); print('sums',{k:sum((r[3][k] or 0) for r in rs) for k in rs[0][3]}); print('SEEDS',json.dumps([r[:4] for r in rs]))
