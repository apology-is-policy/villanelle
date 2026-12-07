# Prints the tables of README.md from results/sorts.csv, maps.csv and maps-bplus.csv.
# Usage: python3 -B tables.py [RESULTS_DIRECTORY]
import sys, os
here = sys.argv[1] if len(sys.argv) > 1 else os.path.join(os.path.dirname(__file__), "results")
import csv,collections,sys
S=list(csv.DictReader(open(os.path.join(here, 'sorts.csv'))))
t=collections.defaultdict(dict)
for r in S: t[(r['record'],r['n'],r['input'])][r['sort']]=r
sorts=["corpus","natural","powersort","bisecting","branchless"]
inputs=["random","few","sorted","reversed","equal","mixed","runs","tail"]
def time_table(rec,n):
    print(f"\n**{rec} records, {int(n):,} values** (time as a multiple of `std`; `std` in µs)\n")
    print("| Input | "+" | ".join(f"`{s}`" for s in sorts)+" | `std` µs |")
    print("| --- |"+" ---: |"*(len(sorts)+1))
    for i in inputs:
        row=t[(rec,n,i)]; b=float(row['std']['ns_per_sort'])
        print(f"| {i} | "+" | ".join(f"{float(row[s]['ns_per_sort'])/b:.2f}" for s in sorts)+f" | {b/1000:,.1f} |")
for rec,n in [("small","65536"),("small","4096"),("small","256"),("text","65536"),("wide","65536")]:
    time_table(rec,n)
print("\n**Comparisons, 65,536 values** (any record type; `std`'s for small records)\n")
print("| Input | "+" | ".join(f"`{s}`" for s in sorts+['std'])+" |")
print("| --- |"+" ---: |"*(len(sorts)+1))
for i in inputs:
    row=t[("small","65536",i)]
    print(f"| {i} | "+" | ".join(f"{int(row[s]['comparisons']):,}" for s in sorts+['std'])+" |")
print("\n**Extra memory, 65,536 small records, random**\n")
for s in sorts+['std']:
    r=t[("small","65536","random")][s]; r2=t[("small","65536","sorted")][s]
    print(f"| `{s}` | {int(r['peak_extra_bytes']):,} | {r['allocations']} | {int(r2['peak_extra_bytes']):,} | {r2['allocations']} |")
# The first map run: the sorted array against BTreeMap.
rows=list(csv.DictReader(open(os.path.join(here, 'maps.csv'))))
t=collections.defaultdict(dict); mem={}
for r in rows:
    t[(r['key'],r['operation'])][(r['map'],int(r['n']))]=float(r['ns_per_entry'])
    mem[(r['key'],r['map'],int(r['n']))]=(float(r['bytes_per_entry']),int(r['allocations_to_build']))
ns=[8,64,512,4096,32768]
ops=["insert_random","insert_ascending","get","scan","pop_first","remove_random","entry_at","churn"]
for key in ["u32","string"]:
    print(f"\n**{key} keys** (ns per operation, sorted array / B-tree, and their ratio)\n")
    print("| Operation | "+" | ".join(f"{n:,}" for n in ns)+" |")
    print("| --- |"+" ---: |"*len(ns))
    for op in ops:
        v=t[(key,op)]
        def cell(n):
            a,b=v[('flat',n)],v[('btree',n)]
            fa=f"{a:,.1f}"; fb=f"{b:,.0f}" if b>=1000 else f"{b:,.1f}"
            r=a/b
            rs=f"{r:.2f}" if r>=0.01 else "<0.01"
            return f"{fa} / {fb} ({rs})"
        print(f"| `{op}` | "+" | ".join(cell(n) for n in ns)+" |")
    print("| bytes per entry | "+" | ".join(f"{mem[(key,'flat',n)][0]:.0f} / {mem[(key,'btree',n)][0]:.0f}" for n in ns)+" |")
    print("| allocations to build | "+" | ".join(f"{mem[(key,'flat',n)][1]:,} / {mem[(key,'btree',n)][1]:,}" for n in ns)+" |")

# The second: with the counted B+tree, both searches.
rows=list(csv.DictReader(open(os.path.join(here, 'maps-bplus.csv'))))
t=collections.defaultdict(dict); mem={}
for r in rows:
    t[(r['key'],r['operation'],int(r['n']))][r['map']]=float(r['ns_per_entry'])
    mem[(r['key'],r['map'],int(r['n']))]=(float(r['bytes_per_entry']),int(r['allocations_to_build']))
maps=["flat","btree","bplus","bplus_linear"]
ops=["insert_random","insert_ascending","get","scan","pop_first","remove_random","entry_at","churn"]
def num(x):
    return f"{x:,.0f}" if x>=1000 else (f"{x:,.1f}" if x>=1 else f"{x:.2f}")
for key in ["u32","string"]:
    print(f"\n**{key} keys** (ns per operation; bytes per entry and allocations of a random build)\n")
    print("| Operation | Entries | "+" | ".join(f"`{m}`" for m in maps)+" |")
    print("| --- | ---: |"+" ---: |"*len(maps))
    for op in ops:
        for n in [64,4096,32768]:
            v=t[(key,op,n)]
            best=min(v[m] for m in maps)
            print(f"| `{op}` | {n:,} | "+" | ".join((f"**{num(v[m])}**" if v[m]==best else num(v[m])) for m in maps)+" |")
    for n in [64,4096,32768]:
        print(f"| bytes per entry | {n:,} | "+" | ".join(f"{mem[(key,m,n)][0]:.0f}" for m in maps)+" |")
    for n in [64,4096,32768]:
        print(f"| allocations to build | {n:,} | "+" | ".join(f"{mem[(key,m,n)][1]:,}" for m in maps)+" |")
