"""Generate the private paired specialization control and its separately counted comparator."""
from pathlib import Path
import re
from merge_rule import transform

here = Path(__file__).resolve().parent


def once(source, old, new):
    assert source.count(old) == 1, old
    return source.replace(old, new)


for name in ("ordinary", "directed"):
    original = Path(name + ".ll").read_text()
    Path(name + "rule.ll").write_text(transform(original))
    # Hooks run only in the untimed comparison process. Record both owner IDs
    # at every entry to the actual closed comparator, including equal-key pairs.
    pattern = r"(^define internal fastcc i32 @vn2_ctrl_4\(ptr %p0, ptr %p1, ptr %p2\) nounwind \{\nentry:\n)"
    audit, count = re.subn(pattern, r"\1  call void @audit_pair(ptr %p1, ptr %p2)\n", original, flags=re.M)
    assert count == 1
    audit += "\ndeclare void @audit_pair(ptr, ptr)\n"
    if name == "directed":
        audit = transform(audit)
    Path("audit" + name + ".ll").write_text(audit)

driver = Path("driver.c").read_text()
additions = """
SORT_INTERFACE(ordinaryrule_vn2_call_arrange);
SORT_INTERFACE(directedrule_vn2_call_arrange);
SORT_INTERFACE(auditordinary_vn2_call_arrange);
SORT_INTERFACE(auditdirected_vn2_call_arrange);
MERGE_INTERFACE(ordinaryrule_vn2_call_ordering__merge_adjacent_27e8_direction_27e9_);
MERGE_INTERFACE(directedrule_vn2_call_ordering__merge_adjacent_27e8_direction_27e9_);
static int32_t merge_rule_ordinary(const vn2_vec *v, const Direction *r, vn2_vec *out) {
    *out = *v; merge_all(out, r, ordinaryrule_vn2_call_ordering__merge_adjacent_27e8_direction_27e9_); return 0;
}
static int32_t merge_rule_directed(const vn2_vec *v, const Direction *r, vn2_vec *out) {
    *out = *v; merge_all(out, r, directedrule_vn2_call_ordering__merge_adjacent_27e8_direction_27e9_); return 0;
}
static unsigned char expected_pairs[100000][16];
static size_t pair_count, pair_pos;
static int pair_replay;
void audit_pair(const Row *left, const Row *right) {
    assert(left->owner.len == 8 && right->owner.len == 8);
    if (pair_replay) {
        assert(pair_pos < pair_count);
        assert(memcmp(expected_pairs[pair_pos], left->owner.data, 8) == 0);
        assert(memcmp(expected_pairs[pair_pos]+8, right->owner.data, 8) == 0);
        ++pair_pos;
    } else {
        assert(pair_count < sizeof(expected_pairs)/sizeof(expected_pairs[0]));
        memcpy(expected_pairs[pair_count], left->owner.data, 8);
        memcpy(expected_pairs[pair_count]+8, right->owner.data, 8);
        ++pair_count;
    }
}
"""
driver = once(driver, "REPLAY(3)\n", "REPLAY(3)\n" + additions)
driver = once(driver, "rust_schedule, trace_vn2_call_arrange,\n};", """rust_schedule, trace_vn2_call_arrange,
    ordinaryrule_vn2_call_arrange, directedrule_vn2_call_arrange, merge_rule_ordinary,
    merge_rule_directed, auditordinary_vn2_call_arrange, auditdirected_vn2_call_arrange,
};""")
driver = once(driver, '"schedule_rust", "trace",\n};', '''"schedule_rust", "trace",
    "full_ordinary_rule", "full_directed_rule", "merge_ordinary_rule", "merge_directed_rule",
    "audit_original", "audit_both",
};''')
driver = once(driver, "if (method >= 10 && method < 14) prepare_all", "if ((method >= 10 && method < 14) || method == 19 || method == 20) prepare_all")
driver = once(driver, "if (method == 16 || check_schedule)", "if (method == 16 || method >= 21 || check_schedule)")
marker = "    const int groups[][2] = {{0,6}, {6,4}, {10,4}, {14,2}};"
driver = driver[:driver.index(marker)] + (here / "rule_cases.c").read_text()
Path("driver.c").write_text(driver)
