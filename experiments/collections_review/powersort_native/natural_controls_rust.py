"""Matched variants of the ordinary Rust Powersort, with identical comparator calls."""
from pathlib import Path
base = Path("rust.rs").read_text()
a=base.index("    while end < rows.len() && compare(")
b=base.index("    if descending {",a)
scan = """    if descending {
        while end < rows.len() && compare(&rows[end], &rows[end - 1], down).is_lt() {
            end += 1;
        }
    } else {
        while end < rows.len() && !compare(&rows[end], &rows[end - 1], down).is_lt() {
            end += 1;
        }
    }
"""
scan = base[:a] + scan + base[b:]
Path("rust_scan.rs").write_text(scan)
old = "    let mut end = prepare(rows, first, down);"
assert scan.count(old) == 1
Path("rust_fastscan.rs").write_text(scan.replace(old, old + "\n    if end == rows.len() { return; }"))
