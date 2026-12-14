"""Write the Rust reference whose insertion scans and then rotates one block."""
import sys
from pathlib import Path

source, output = sys.argv[1:]
rust = Path(source).read_text()
swaps = """        let mut i = end;
        while i > first && compare(&rows[i], &rows[i - 1], down).is_lt() {
            rows.swap(i - 1, i);
            written(2);
            i -= 1;
        }
"""
block = """        let mut i = end;
        while i > first && compare(&rows[end], &rows[i - 1], down).is_lt() {
            i -= 1;
        }
        if i < end {
            rows[i..=end].rotate_right(1);
            written(end - i + 1);
        }
"""
assert rust.count(swaps) == 1
Path(output).write_text(rust.replace(swaps, block))
