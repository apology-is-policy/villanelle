"""Recompute within-layout complete-sort and reversal medians from raw trials."""
from collections import Counter, defaultdict
import csv
import hashlib
from pathlib import Path
import statistics
import sys

def summarize(directory):
    system = (directory/"environment.txt").read_text()
    model = next((s.split(":",1)[1].strip() for s in system.splitlines() if s.startswith("Model name:")),None)
    assert model, system
    hashes = {s.split()[1]:s.split()[0] for s in (directory/"hashes.txt").read_text().splitlines()}
    for mode in ["whole","stage"]:
        cols = ["ordinary","distance","scoped","copied","both"]
        if mode == "whole":
            cols += ["rust_adjacent","rust_std","ordinary_duplicate"]
            cases, rounds = [(31,"reverse",0),(32,"reverse",0),(31,"sorted",0),(4096,"random",1)],40
        else:
            cols += ["rust_reverse"]
            cases, rounds = [(31,"reverse",0),(32,"reverse",0),(63,"reverse",0)],36
        for layout in ("a","b"):
            path = directory/f"{mode}-{layout}.csv"
            assert hashlib.sha256(path.read_bytes()).hexdigest()==hashes[path.name]
            addresses={r.split()[-1]:int(r.split()[0],16) for r in (directory/f"{mode}-{layout}.addresses").read_text().splitlines()}
            places=[addresses[p+"vn2_call_arrange"] for p in ("","distance_","scoped_","copied_","both_")]
            assert sorted(places,reverse=layout=="b")==places and len(set(places))==5
            with path.open() as f:
                rows=list(csv.DictReader(f))
            assert len(rows)==len(cases)*(rounds+1)*len(cols)
            for index,(n,shape,down) in enumerate(cases):
                per_method=defaultdict(list)
                positions,previous=Counter(),Counter()
                for r in range(rounds+1):
                    at=(index*(rounds+1)+r)*len(cols)
                    methods=[]
                    for slot,row in enumerate(rows[at:at+len(cols)]):
                        method=row["implementation"]
                        assert (int(row["n"]),row["pattern"],int(row["descending"]),int(row["round"]))==(n,shape,down,r)
                        sample=int(row["ns"]);batch=int(row["batch"])
                        assert batch==(4 if n==4096 else 256) and sample>0
                        methods.append(method)
                        if r:
                            positions[slot,method]+=1
                            per_method[method].append(sample/batch)
                    assert sorted(cols)==sorted(methods)
                    if r:
                        previous.update(zip(methods,methods[1:]))
                assert len(positions)==len(cols)**2 and set(positions.values())=={rounds//len(cols)}
                assert len(previous)==len(cols)*(len(cols)-1) and set(previous.values())=={rounds//len(cols)}
                times={k:statistics.median(v) for k,v in per_method.items()}
                rust=times["rust_adjacent" if mode=="whole" else "rust_reverse"]
                for method in cols:
                    t=times[method]
                    yield [directory.name,model,mode,layout,n,shape,down,method,f"{t:.5f}",f"{t/times['ordinary']:.6f}",f"{t/rust:.6f}",f"{t/times['rust_std']:.6f}" if mode=="whole" else ""]

if __name__=="__main__":
    writer=csv.writer(sys.stdout)
    writer.writerow("worker,cpu,mode,layout,n,pattern,descending,method,ns,vs_ordinary,vs_rust,vs_std".split(","))
    for d in sys.argv[1:]:
        writer.writerows(summarize(Path(d)))
