"""Three kernels of phase 4 with their loops where LLVM leaves them (`none`), with every
loop at a multiple of 32 bytes (`all`) and with the innermost ones alone (`inner`), at the
four places of a function. Reads kernels.csv and writes the table of README.md."""
import csv, math
from collections import defaultdict
from pathlib import Path

times = defaultdict(lambda: defaultdict(dict))
for row in csv.DictReader(open(Path(__file__).with_name("kernels.csv"), newline="")):
    times[row["machine"], row["kernel"]][row["case"], row["loops"]][row["place"]] = float(row["ns"])


def mean(values):
    return math.exp(sum(map(math.log, values)) / len(values))


print("| Machine | Kernel | all: mean place | slowest place | inner: mean place | slowest place "
      "| slowest over fastest: none | all | inner |")
print("| --- | --- |" + " ---: |" * 7)
for (machine, kernel), cases in times.items():
    names = sorted({case for case, _ in cases})
    cells = []
    for loops in ("all", "inner"):
        for of in (lambda t: mean(t.values()), lambda t: max(t.values())):
            cells.append(mean([of(cases[c, loops]) / of(cases[c, "none"]) for c in names]))
    for loops in ("none", "all", "inner"):
        spread = [max(cases[c, loops].values()) / min(cases[c, loops].values()) for c in names]
        cells.append(mean(spread))
    print(f"| {machine} | {kernel} | " + " | ".join(f"{cell:.3f}" for cell in cells) + " |")
