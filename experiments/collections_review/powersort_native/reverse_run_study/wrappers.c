/* Included in the frozen driver after its public type aliases. These study
 * adapters return the original owning header to the driver's byte oracle. */
extern int32_t candidate_vn2_call_arrange(const vn2_vec *, const Direction *, vn2_vec *);
extern int32_t scan_powersort(const vn2_vec *, const Direction *, vn2_vec *);
extern int32_t rust_natural(const vn2_slice *, uint64_t, const Direction *, uint64_t *, uint8_t *);
extern int32_t rust_reverse(vn2_vec *, uint64_t, uint64_t);
extern int32_t rust_prepare(vn2_vec *, uint64_t, const Direction *, uint64_t *);
static uint8_t expected_down;
typedef int32_t (*Natural)(const vn2_slice *, uint64_t, const Direction *, uint64_t *, uint8_t *);
typedef int32_t (*Reverse)(vn2_vec *, uint64_t, uint64_t);
typedef int32_t (*Prepare)(vn2_vec *, uint64_t, const Direction *, uint64_t *);
static inline int32_t scan_with(Natural call, const vn2_vec *v, const Direction *rule, vn2_vec *out) {
    vn2_slice rows = {v->data, v->len};
    uint64_t end = 0;
    uint8_t down = 0;
    int32_t tag = call(&rows, 0, rule, &end, &down);
    *out = *v;
    return tag || end != v->len || down != expected_down;
}
static inline int32_t reverse_with(Reverse call, const vn2_vec *v, vn2_vec *out) {
    *out = *v;
    return call(out, 0, v->len);
}
static inline int32_t prepare_with(Prepare call, const vn2_vec *v, const Direction *rule, vn2_vec *out) {
    uint64_t end = 0;
    *out = *v;
    int32_t tag = call(out, 0, rule, &end);
    return tag || end != v->len;
}
static int32_t vn_scan(const vn2_vec *v, const Direction *r, vn2_vec *out) {
    return scan_with(vn2_call_ordering__natural_run_27e8_direction_27e9_, v, r, out);
}
static int32_t rs_scan(const vn2_vec *v, const Direction *r, vn2_vec *out) {
    return scan_with(rust_natural, v, r, out);
}
static int32_t vn_reverse(const vn2_vec *v, const Direction *r, vn2_vec *out) {
    (void)r;
    return reverse_with(vn2_call_ordering__reverse_run_27e8_row_27e9_, v, out);
}
static int32_t rs_reverse(const vn2_vec *v, const Direction *r, vn2_vec *out) {
    (void)r;
    return reverse_with(rust_reverse, v, out);
}
static int32_t vn_prepare(const vn2_vec *v, const Direction *r, vn2_vec *out) {
    return prepare_with(vn2_call_ordering__prepare_run_27e8_direction_27e9_, v, r, out);
}
static int32_t rs_prepare(const vn2_vec *v, const Direction *r, vn2_vec *out) {
    return prepare_with(rust_prepare, v, r, out);
}
static int32_t return_header(const vn2_vec *v, const Direction *r, vn2_vec *out) {
    (void)r;
    *out = *v;
    return 0;
}
static Sort const sorts[] = {vn2_call_arrange, candidate_vn2_call_arrange, scan_powersort,
                             rust_powersort, rust_standard, return_header,
                             vn_scan, rs_scan, vn_reverse, rs_reverse, vn_prepare, rs_prepare};
static const char *names[] = {"normal", "initial_exit", "rust_matched", "rust_original",
                              "rust_std", "header", "vn_scan", "rs_scan", "vn_reverse",
                              "rs_reverse", "vn_prepare", "rs_prepare"};
