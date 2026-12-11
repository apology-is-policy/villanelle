import csv
import statistics
from collections import defaultdict

groups = defaultdict(lambda: defaultdict(list))
with open("timings.csv") as inp:
    for row in csv.DictReader(inp):
        key = (int(row["length"]), row["needles"], row["query"])
        groups[key][row["implementation"]].append(int(row["elapsed_ns"]) / int(row["calls"]))
print("length,needles,query,rails_ns,rust_ns,rails_over_rust")
for key, data in groups.items():
    rails = statistics.median(data["rails"])
    rust = statistics.median(data["rust"])
    print(*key, f"{rails:.3f}", f"{rust:.3f}", f"{rails/rust:.3f}", sep=",")
