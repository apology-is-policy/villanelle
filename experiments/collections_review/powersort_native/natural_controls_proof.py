"""Thread only a known payload-free miss to its existing switch successor in the frozen IR."""
import re
import sys
from pathlib import Path

source, dest = map(Path, sys.argv[1:])
pieces = re.split(r"(?=^define )", source.read_text(), flags=re.MULTILINE)
count = 0
for i, function in enumerate(pieces):
    for match in list(re.finditer(r"(?m)^(swap_out_of_bounds_\d+):\n  br label %(swap_done_\d+)$", function)):
        miss, join = match.groups()
        joined = re.search(
            rf"(?m)^{join}:\n  (%r\d+) = phi i32 \[ 1, %{miss} \], (.+)\n  switch i32 \1, label %([\w.]+) \[ i32 0, label %[\w.]+ i32 1, label %([\w.]+) \]",
            function,
        )
        assert joined, (miss, join)
        tag, incoming, default, miss_successor = joined.groups()
        assert default == miss_successor
        assert re.search(rf"(?m)^{miss_successor}:\n  unreachable$", function)
        function = function.replace(match[0], f"{miss}:\n  br label %{miss_successor}", 1)
        function = function.replace(f"{tag} = phi i32 [ 1, %{miss} ], ", f"{tag} = phi i32 ", 1)
        count += 1
    pieces[i] = function
assert count == 4, count
dest.write_text("".join(pieces))
