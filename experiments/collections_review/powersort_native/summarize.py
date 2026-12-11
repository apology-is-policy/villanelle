import csv,statistics
from collections import defaultdict
from pathlib import Path

def read(path):
    with open(path) as f:return list(csv.DictReader(f))

groups=defaultdict(dict)
for row in read("counts.csv"):
    key=(int(row["n"]),row["pattern"],int(row["descending"]))
    groups[key][row["implementation"]]=row
assert len(groups)==11*6*2
for key, group in groups.items():
    a,b=group["rails"],group["rust_powersort"]
    for field in ("comparisons","rows_written","scratch_rows","stack_peak","pushes","pops"):
        assert a[field]==b[field],(key,field,a[field],b[field])
    assert (int(a["scratch_rows"])==int(a["n"])//2 if int(a["pushes"]) else int(a["scratch_rows"])==0),key
counts=Path("metrics.csv")
cols=("n","pattern","descending","implementation","comparisons","rows_written","scratch_rows","stack_peak","pushes","pops","allocations","requested_bytes","peak_live_bytes","frees")
with counts.open("w") as file:
    writer=csv.DictWriter(file,cols,extrasaction="ignore");writer.writeheader()
    for group in groups.values():
        for name,row in group.items():
            if name=="rust_std":
                for field in ("rows_written","scratch_rows","stack_peak","pushes","pops"):row[field]="NA"
            writer.writerow(row)

timings=defaultdict(lambda:defaultdict(list))
for row in read("time.csv"):
    if row["round"]=="0":continue
    key=(int(row["n"]),row["pattern"],int(row["descending"]))
    timings[key][row["implementation"]].append(int(row["ns"])/int(row["batch"]))
assert len(timings)==9*6*2
with open("medians.csv","w") as f:
    writer=csv.writer(f);writer.writerow(("n","pattern","descending","rails_ns","powersort_ns","std_ns","rails_to_powersort","rails_to_std"))
    for key, group in timings.items():
        assert all(len(trials)==11 for trials in group.values())
        a,b,c=(statistics.median(group[name]) for name in ("rails","rust_powersort","rust_std"))
        writer.writerow((*key,a,b,c,a/b,a/c))
