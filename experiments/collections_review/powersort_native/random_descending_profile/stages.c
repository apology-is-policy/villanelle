enum { ROWS = 4096, RUNS = 128, MERGES = RUNS - 1, SNAPSHOTS = ROWS * 8 };
typedef int32_t (*Prepare)(vn2_vec *, uint64_t, const Direction *, uint64_t *);
typedef int32_t (*Merge)(vn2_vec *, vn2_vec *, uint64_t, uint64_t, uint64_t, const Direction *);
#define SORT_INTERFACE(name) extern int32_t name(const vn2_vec *, const Direction *, vn2_vec *)
#define PREPARE_INTERFACE(name) extern int32_t name(vn2_vec *, uint64_t, const Direction *, uint64_t *)
#define MERGE_INTERFACE(name) extern int32_t name(vn2_vec *, vn2_vec *, uint64_t, uint64_t, uint64_t, const Direction *)
SORT_INTERFACE(directed_vn2_call_arrange);
SORT_INTERFACE(trace_vn2_call_arrange);
SORT_INTERFACE(scheduler_vn2_call_arrange);
SORT_INTERFACE(block_powersort);
SORT_INTERFACE(rust_schedule);
PREPARE_INTERFACE(directed_vn2_call_ordering__prepare_run_27e8_direction_27e9_);
PREPARE_INTERFACE(rust_prepare);
PREPARE_INTERFACE(block_prepare);
MERGE_INTERFACE(directed_vn2_call_ordering__merge_adjacent_27e8_direction_27e9_);
MERGE_INTERFACE(rust_merge);
MERGE_INTERFACE(block_merge);
static Prepare const preps[] = {
    vn2_call_ordering__prepare_run_27e8_direction_27e9_,
    directed_vn2_call_ordering__prepare_run_27e8_direction_27e9_,
    rust_prepare, block_prepare,
};
static Merge const merges[] = {
    vn2_call_ordering__merge_adjacent_27e8_direction_27e9_,
    directed_vn2_call_ordering__merge_adjacent_27e8_direction_27e9_,
    rust_merge, block_merge,
};

typedef struct { uint64_t first, middle, end; size_t offset; } Interval;
typedef struct { uint32_t rank; char owner[8]; } Mark;
static Interval prepared[RUNS], merged[MERGES];
static Mark snapshots[SNAPSHOTS];
static size_t prep_count, merge_count, mark_count;
static size_t replay_preps, replay_merges, schedule_preps, schedule_merges;
static int checking, check_schedule;

static Interval snapshot(const vn2_vec *v, uint64_t first, uint64_t mid, uint64_t end) {
    assert(v->len == ROWS && first < end && end <= v->len && mark_count + end - first <= SNAPSHOTS);
    Interval span = {first, mid, end, mark_count};
    const Row *rows = v->data;
    for (size_t i = first; i < end; ++i) {
        Mark *mark = &snapshots[mark_count++];
        mark->rank = rows[i].rank;
        assert(rows[i].owner.len == sizeof(mark->owner));
        memcpy(mark->owner, rows[i].owner.data, sizeof(mark->owner));
    }
    return span;
}

void record_prepare(const vn2_vec *v, uint64_t first, const uint64_t *end, int32_t tag) {
    assert(tag == 0 && prep_count < RUNS);
    prepared[prep_count++] = snapshot(v, first, 0, *end);
}
void record_merge(const vn2_vec *v, uint64_t first, uint64_t mid, uint64_t end) {
    assert(merge_count < MERGES && first < mid && mid < end);
    merged[merge_count++] = snapshot(v, first, mid, end);
}
static void compare_rows(const vn2_vec *v, Interval span) {
    const Row *rows = v->data;
    for (size_t i = span.first; i < span.end; ++i) {
        const Mark *mark = &snapshots[span.offset + i - span.first];
        assert(rows[i].rank == mark->rank && rows[i].owner.len == sizeof(mark->owner));
        assert(memcmp(rows[i].owner.data, mark->owner, sizeof(mark->owner)) == 0);
    }
}

// Both instrumented schedulers invoke exactly these opaque callbacks. Return
// the recorded end and consume the emitted ranges, leaving their normal stack
// manipulation, power computation, allocation, and final disposal active.
uint64_t schedule_next(uint64_t first) {
    assert(first < ROWS && prepared[first / 32].first == first);
    if (check_schedule) {
        assert(schedule_preps < RUNS && prepared[schedule_preps].first == first);
        ++schedule_preps;
    }
    return prepared[first / 32].end;
}
void schedule_merge(uint64_t first, uint64_t middle, uint64_t end) {
    if (check_schedule) {
        assert(schedule_merges < MERGES);
        Interval s = merged[schedule_merges++];
        assert(first == s.first && middle == s.middle && end == s.end);
    }
}

static void prepare_all(vn2_vec *v, const Direction *rule, Prepare prepare) {
    for (size_t i = 0; i < prep_count; ++i) {
        Interval span = prepared[i];
        uint64_t end = 0;
        assert(prepare(v, span.first, rule, &end) == 0 && end == span.end);
        if (checking) {
            compare_rows(v, span);
            ++replay_preps;
        }
    }
}

static void merge_all(vn2_vec *v, const Direction *rule, Merge merge) {
    vn2_vec scratch = {0};
    for (size_t i = 0; i < merge_count; ++i) {
        Interval span = merged[i];
        if (checking) {
            compare_rows(v, span);
            ++replay_merges;
        }
        assert(merge(v, &scratch, span.first, span.middle, span.end, rule) == 0);
    }
    assert(scratch.len == 0 && scratch.cap == ROWS / 2);
    free(scratch.data);
}

#define REPLAY(index) \
    static int32_t prep_##index(const vn2_vec *v, const Direction *r, vn2_vec *out) { \
        *out = *v; prepare_all(out, r, preps[index]); return 0; \
    } \
    static int32_t merge_##index(const vn2_vec *v, const Direction *r, vn2_vec *out) { \
        *out = *v; merge_all(out, r, merges[index]); return 0; \
    }
REPLAY(0)
REPLAY(1)
REPLAY(2)
REPLAY(3)

static Sort const sorts[] = {
    vn2_call_arrange, directed_vn2_call_arrange, rust_powersort, block_powersort, rust_standard,
    vn2_call_arrange, prep_0, prep_1, prep_2, prep_3, merge_0, merge_1, merge_2, merge_3,
    scheduler_vn2_call_arrange, rust_schedule, trace_vn2_call_arrange,
};
static const char *names[] = {
    "full_rails", "full_directed", "full_rust_adjacent", "full_rust_block", "full_rust_std",
    "full_rails_duplicate", "prep_rails", "prep_directed", "prep_rust_adjacent", "prep_rust_block",
    "merge_rails", "merge_directed", "merge_rust_adjacent", "merge_rust_block",
    "schedule_rails", "schedule_rust", "trace",
};
static void setup(int method, vn2_vec *v, const Direction *rule) {
    // All fresh 4096-row inputs receive the same untimed preparation before
    // a merge-only sample. Original rank, token and pointer identities are
    // verified by the full driver's independent ownership oracle.
    if (method >= 10 && method < 14) prepare_all(v, rule, preps[0]);
}
static void finish(int method, vn2_vec *v, const Direction *rule) {
    if (method >= 6 && method < 10) merge_all(v, rule, merges[0]);
    if (method == 14 || method == 15) {
        vn2_vec out;
        assert(vn2_call_arrange(v, rule, &out) == 0);
        *v = out;
    }
}
