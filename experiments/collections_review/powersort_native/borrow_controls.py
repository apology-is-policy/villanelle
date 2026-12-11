"""Measurement controls for the registered comparator of the pinned whole-sort fixture."""
import re
import sys
from pathlib import Path

source, variant, dest = sys.argv[1:]
indices = {"3": 1, "4": 0, "5": 1, "6": 2, "7": 6, "8": 1, "9": 2, "11": 3, "12": "rule"}
wrappers = {"arrange": 1, "comparator": 0, "sort_": 1, "prepare_run": 2, "merge_pending": 6, "repair_order": 1, "natural_run": 2, "insert_at": 3, "merge_adjacent": 5}
found = set()

def change(match):
    prefix, name, args = match.groups()
    internal = name.startswith("vn2_ctrl_")
    if internal:
        pos = indices.get(name.removeprefix("vn2_ctrl_"))
    else:
        pos = next((v for k, v in wrappers.items() if name == "vn2_call_" + k or name.startswith("vn2_call_ordering__" + k)), None)
    if pos is None:
        return match[0]
    found.add(name)
    if variant in ("internal", "split_internal") and not internal or variant == "wrapper" and internal:
        return match[0]
    param = "p" + str(pos) if isinstance(pos, int) else pos
    attrs = {"alias": "noalias", "dereference": "align 1 dereferenceable(1)"}.get(variant, "noalias readonly align 1 dereferenceable(1)")
    args, count = re.subn(r"ptr %" + param + r"\b", "ptr " + attrs + " %" + param, args)
    assert count == 1, (name, args, param)
    if variant == "row_alias" and (name == "vn2_ctrl_4" or "__comparator" in name):
        args, count = re.subn(r"ptr %(p[12])\b", r"ptr noalias readonly align 8 dereferenceable(32) %\1", args)
        assert count == 2
    return prefix + name + args

ir = Path(source).read_text()
if variant != "split":
    ir = re.sub(r"^(define [^@]+@)(\w+)(\(.*)$", change, ir, flags=re.MULTILINE)
    assert len(found) == len(indices) + len(wrappers), sorted(found)
Path(dest).write_text(ir)
