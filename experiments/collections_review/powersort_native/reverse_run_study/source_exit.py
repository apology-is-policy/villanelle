"""Insert one first-run return and reseal a disposable compiler checkout."""
from hashlib import sha256
from pathlib import Path
import sys

repo = Path(sys.argv[1])
mod = repo / "v2/library/ordering.rails"
guard = repo / "v2/src/surface/modules.rs"
original = mod.read_bytes()
assert sha256(original).hexdigest() == "8544ac6adbc1d250c2be7bf6fe1d98ae8149235b29dc2e56a2ef68d0a17be3ad"
line = "│ Δ prepare_run(~values, 0, rule): prepared {initial} │ finished → ⊥\n".encode()
workspace = ("│ ~scratch: [order.item] := []\n"
             "│ ~stack: [schedule.pending_run] := []\n").encode()
assert original.count(workspace + line) == 1
variant = sys.argv[2] if len(sys.argv) > 2 else "fast"
if variant == "peeled":
    early = """│ ? initial = n →
│ ┆ Δ merge_pending(~values, ~scratch, ~stack, 0, initial, 0, rule)
│ ┆ ├ finished →
│ ┆ │ ┆ values.append(scratch)
│ ┆ │ ┆ ■ sorted {values}
│ ┆ ├ held    → ⊥
│ ┆ └ invalid →
│ ┆   ┆ Δ repair_order(~values, rule): repaired
│ ┆   ┆ values.append(scratch)
│ ┆   ┆ ■ sorted {values}
""".encode()
    patched = original.replace(line, line + early)
elif variant == "preserve":
    early = ("│ ? initial = n →\n"
             "│ ┆ values.append(scratch)\n"
             "│ ┆ ■ sorted {values}\n").encode()
    patched = original.replace(line, line + early)
else:
    patched = original.replace(workspace + line, line + "│ ? initial = n → ■ sorted {values}\n".encode() + workspace)
checksum = 0xcbf29ce484222325
for byte in patched:
    checksum = ((checksum ^ byte) * 0x100000001b3) % (1 << 64)
seal = guard.read_text()
old = "const EXPECTED: u64 = 0x39b4c10e6419ea9a;"
assert seal.count(old) == 1
mod.write_bytes(patched)
guard.write_text(seal.replace(old, f"const EXPECTED: u64 = 0x{checksum:016x};"))
print(sha256(patched).hexdigest(), f"{checksum:016x}", "source candidate")
