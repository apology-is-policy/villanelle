"""Generate independent library candidates for the complete public-sort experiment."""
import itertools
import sys
from pathlib import Path

here = Path(__file__).parent.resolve()
repo = here.parents[2]
library = repo / "v2/library"
variants = ("fast", "scan", "stop", "fast_scan", "fast_stop", "scan_stop", "all")
baseline = (library / "ordering.rails").read_text()
pins = []

def change(text, axis):
    if axis == "fast":
        anchor = "│ Δ prepare_run(~values, 0, rule): prepared {initial} │ finished → ⊥\n"
        assert text.count(anchor) == 1
        buffers = "│ ~scratch: [order.item] := []\n│ ~stack: [schedule.pending_run] := []\n"
        assert text.count(buffers + anchor) == 1
        return text.replace(buffers + anchor, anchor + "│ ? initial = n → ■ sorted {values}\n" + buffers)
    if axis == "scan":
        a = text.index("│ ↻ scan(")
        b = text.index("╵", a)
        return text[:a] + """│ ? down →
│ ┆ ↻ descending(i: usize := second + 1)
│ ┆ ║ ⊢ first < i ∧ i ≤ len(values)
│ ┆ ║ ? i = len(values) → ■ found {i, true}
│ ┆ ║ Δ rule.compare(values[i], values[i - 1])
│ ┆ ║ ├ before → ↑ descending(i + 1)
│ ┆ ║ ├ equal  → ■ found {i, true}
│ ┆ ║ └ after  → ■ found {i, true}
│ ↻ ascending(i: usize := second + 1)
│ ║ ⊢ first < i ∧ i ≤ len(values)
│ ║ ? i = len(values) → ■ found {i, false}
│ ║ Δ rule.compare(values[i], values[i - 1]): before → ■ found {i, false} │ equal │ after
│ ║ ↑ ascending(i + 1)
""" + text[b:]
    if axis == "stop":
        anchor = "│ ↻ extend(i: usize := end)"
        assert text.count(anchor) == 1
        return text.replace(anchor, "│ limit: usize := ? n - first ≤ 32 → n │ first + 32\n" + anchor).replace("│ ║ ? i = n ∨ i - first ≥ 32 → ■ prepared {i}", "│ ║ ? i ≥ limit → ■ prepared {i}")
    raise ValueError(axis)

for variant in variants:
    source = baseline
    for axis in (("fast", "scan", "stop") if variant == "all" else variant.split("_")):
        source = change(source, axis)
    name = "natural_controls_" + variant + ".rails"
    (library / name).write_text(source)
    hash = 0xcbf29ce484222325
    for byte in source.encode():
        hash = ((hash ^ byte) * 0x100000001b3) & ((1 << 64) - 1)
    pins.append((name, hash))
if sys.argv[1:] == ["--embed"]:
    # Personal diagnostic compiler only. Each alternative must match one complete
    # embedded, separately hashed module; typed body and comparator checks still run.
    anchor = "REVIEWED && source == STANDARD"
    path = repo / "v2/src/surface/modules.rs"
    std = path.read_text()
    assert std.count(anchor) == 1
    terms = [f"(checksum(include_bytes!(\"../../library/{name}\")) == {h:#018x} && source == include_str!(\"../../library/{name}\"))" for name,h in pins]
    path.write_text(std.replace(anchor, "(" + anchor + ") || " + " || ".join(terms)))
