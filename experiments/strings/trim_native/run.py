"""Measure the public Rails trim and Rust str::trim with identical owning output."""
import csv
import os
from pathlib import Path
import statistics
import subprocess as sp
import sys
from collections import defaultdict

src = Path(__file__).resolve().parent
emitted = Path(sys.argv[1]).resolve()
out = Path(sys.argv[2]).resolve()
out.mkdir(parents=True, exist_ok=True)
def run(*cmd, **kwargs):
    return sp.run(list(map(str,cmd)), check=True, **kwargs)
def record(name,*cmd):
    with (out / name).open("w") as stream:
        run(*cmd,stdout=stream)
run("rustc","--edition","2024","-D","warnings","-C","opt-level=3","-C","target-cpu=native",
    "--crate-type=staticlib",src/"reference.rs","-o",out/"reference.a")
run("clang","-O3","-march=native","-Wno-override-module","-c",emitted/"trim.ll","-o",out/"trim.o")
run("clang","-std=c11","-O3","-march=native","-Wall","-Wextra","-Werror","-I",emitted,
    src/"measure.c",out/"trim.o",out/"reference.a","-lm","-ldl","-lpthread",
    "-Wl,--wrap=malloc,--wrap=calloc,--wrap=realloc,--wrap=free","-o",out/"meter")
record("hardware.txt","lscpu")
record("clang.txt","clang","--version")
record("rust.txt","rustc","-Vv")
for symbol in ["vn2_call_stripped","vn2_trim_width","vn2_str_trim","rust_stripped"]:
    record(symbol+".asm","objdump","-d","--disassemble="+symbol,out/"meter")
record("timings.csv","taskset","-c",min(os.sched_getaffinity(0)),out/"meter")
group=defaultdict(dict)
with (out/"timings.csv").open() as stream:
    for row in csv.DictReader(stream):
        key=(row["workload"],int(row["trial"]))
        group[key][row["implementation"]]=row
with (out/"summary.csv").open("w") as stream:
    writer=csv.writer(stream)
    writer.writerow(["workload","rails_ns","rust_ns","median_paired_ratio","in_bytes_per_call",
                     "copy_bytes_per_call","allocs_per_call","requested_per_call","frees_per_call"])
    for workload in dict.fromkeys(name for name,trial in group):
        pairs=[group[workload,i] for i in range(1,15)]
        rails=[];rust=[]
        for pair in pairs:
            a,b=pair["rails"],pair["rust"]
            counters=["input_bytes","copied_bytes","allocations","requested_bytes","frees"]
            assert all(a[k]==b[k] for k in counters) and a["calls"]==b["calls"]
            rails.append(int(a["elapsed_ns"])/int(a["calls"]))
            rust.append(int(b["elapsed_ns"])/int(b["calls"]))
        writer.writerow([workload,f"{statistics.median(rails):.3f}",f"{statistics.median(rust):.3f}",
                         f"{statistics.median(a/b for a,b in zip(rails,rust,strict=True)):.3f}",
                         *[f"{int(a[k])/int(a['calls']):.3f}" for k in counters]])
print((out/"summary.csv").read_text())
