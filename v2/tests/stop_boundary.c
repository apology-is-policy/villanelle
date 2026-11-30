#include "module.h"
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#ifndef CAPTURE_ORDER
#define CAPTURE_ORDER 4
#endif
static const unsigned capture_order[] = {CAPTURE_ORDER};
enum { CAPTURE_COUNT = sizeof(capture_order) / sizeof(capture_order[0]) };

enum { STOP_PENDING, NORMAL, FAULT_AFTER_RECOVERY, WAKE_OWNER, WAKE_CHILD };
static unsigned scenario, live, cancelled, owner_selected, child_selected;
static unsigned withdrawn, completed, fetch_done, reported, retired, released;

static struct vn2_wait_hold *hold;
static struct vn2_wait_fetch *fetch;
static int hold_token, fetch_token;

static unsigned capture_mask(void) {
    unsigned mask = 0;
    for (unsigned i = 0; i < CAPTURE_COUNT; ++i) mask |= 1u << capture_order[i];
    return mask;
}

static void consume(unsigned id) {
    assert(id >= 1 && id <= 5 && (live & (1u << id)));
    live &= ~(1u << id);
}

int32_t vn2_ext_acquire(uint32_t id, void **out) {
    assert(id >= 1 && id <= 5 && (id < 4 || (capture_mask() & (1u << id))));
    assert(!(live & (1u << id)));
    live |= 1u << id;
    *out = (void *)(uintptr_t)id;
    printf("acquire(%u) -> ok {lease#%u}\n", (unsigned)id, (unsigned)id);
    return VN2_ACQUIRE_OK;
}

void vn2_start_fetch(struct vn2_wait_fetch *r) {
    assert(!fetch && !r->host_state);
    r->host_state = &fetch_token;
    fetch = r;
}

int32_t vn2_complete_fetch(struct vn2_wait_fetch *r) {
    assert(r == fetch && !fetch_done && !owner_selected);
    fetch = NULL;
    fetch_done = 1;
    if (scenario == NORMAL) {
        puts("fetch() -> ok {}");
        return VN2_FETCH_OK;
    }
    const char *reason = scenario == FAULT_AFTER_RECOVERY ? "late" : "lost";
    if (scenario == FAULT_AFTER_RECOVERY) assert(reported && retired == CAPTURE_COUNT);
    *r->out_fault = (vn2_string){.data = reason, .len = 4};
    printf("fetch() -> fault \"%s\"\n", reason);
    return VN2_FAULT;
}

void vn2_start_hold(struct vn2_wait_hold *r) {
    assert(!hold && !r->host_state && fetch);
    assert((uintptr_t)r->in_l == 3 && r->in_xs->len == 1);
    r->host_state = &hold_token;
    hold = r;
}

void vn2_withdraw_hold(struct vn2_wait_hold *r) {
    assert(r == hold && r->host_state == &hold_token && !withdrawn && !completed);
    // The request, work local, captures and member input are all live.
    const unsigned member_local_and_inputs = (1u << 1) | (1u << 2) | (1u << 3);
    assert(live == (member_local_and_inputs | capture_mask()) && (uintptr_t)r->in_l == 3);
    assert(r->in_xs->len == 1 && *(uint32_t *)r->in_xs->data == 7);
    assert(fetch_done && !reported && !retired);
    if (scenario == STOP_PENDING) assert(owner_selected);
    else assert(cancelled && !owner_selected);
    hold = NULL;
    withdrawn = 1;
}

int32_t vn2_complete_hold(struct vn2_wait_hold *r) {
    assert(r == hold && !withdrawn && !completed);
    consume((unsigned)(uintptr_t)r->in_l);
    free(r->in_xs->data);
    hold = NULL;
    completed = 1;
    puts("hold(lease#3, [7]) -> ok {}");
    return VN2_HOLD_OK;
}

uint64_t vn2_pick_waiting(void *const *states, uint64_t count) {
    assert(count == (unsigned)(!!fetch + !!hold));
    if (fetch && hold) {
        assert(states[0] == &fetch_token && states[1] == &hold_token);
        return scenario == FAULT_AFTER_RECOVERY;
    }
    assert(count == 1 && states[0] == (hold ? &hold_token : &fetch_token));
    return 0;
}

uint8_t vn2_should_cancel_root(uint64_t turn) {
    if (scenario < WAKE_OWNER || turn != 4) return 0;
    assert(fetch_done && hold && !owner_selected && !cancelled);
    cancelled = 1;
    return 1;
}

uint64_t vn2_pick_turn(uint64_t count) {
    if (fetch_done && !owner_selected) {
        if (cancelled && !child_selected) {
            assert(count == 2 && withdrawn && !(live & (1u << 3)));
            if (scenario == WAKE_CHILD) {
                child_selected = 1;
                return 1;
            }
        } else {
            assert(count == 1);
        }
        if (child_selected) assert(reported && retired == CAPTURE_COUNT);
        owner_selected = 1;
    }
    return 0;
}

void vn2_release_lease(void *handle) {
    unsigned id = (unsigned)(uintptr_t)handle;
    assert(!hold);
    if (id == 3) assert(withdrawn && !completed);
    if (id >= 4) {
        assert(owner_selected && !reported && !(live & (1u << 2)));
        assert(released < CAPTURE_COUNT && id == capture_order[released]);
        ++released;
    }
    if (id == 1) assert(owner_selected && live == (1u << 1));
    consume(id);
    printf("lease.release(lease#%u) -> released {}\n", id);
}

int32_t vn2_ext_report(const vn2_string *m) {
    assert(!reported && !retired && live == ((1u << 1) | capture_mask()));
    assert(completed || (child_selected && !owner_selected));
    assert(m->len == 5 && !memcmp(m->data, "inner", 5));
    reported = 1;
    puts("report(\"inner\") -> ok {}");
    return VN2_REPORT_OK;
}

int32_t vn2_ext_retire(void *l) {
    unsigned id = (unsigned)(uintptr_t)l;
    // The contingency always retires in binding order, even when stop would
    // visit the same handles in the opposite order.
    assert(reported && !released && retired < CAPTURE_COUNT && id == 4 + retired);
    consume(id);
    ++retired;
    printf("retire(lease#%u) -> ok {}\n", id);
    return VN2_RETIRE_OK;
}

int32_t vn2_ext_close(void *l) {
    assert(scenario == NORMAL && retired == CAPTURE_COUNT && (uintptr_t)l == 1);
    consume(1);
    puts("close(lease#1) -> ok {}");
    return VN2_CLOSE_OK;
}

int main(void) {
    for (scenario = STOP_PENDING; scenario <= WAKE_CHILD; ++scenario) {
        live = cancelled = owner_selected = child_selected = 0;
        withdrawn = completed = fetch_done = reported = retired = released = 0;
        vn2_string m = {0};
        int32_t tag = vn2_call_owner(&m);
        assert(!live && !hold && !fetch && owner_selected && fetch_done);
        assert(withdrawn + completed == 1);
        if (scenario == STOP_PENDING || scenario == WAKE_OWNER) {
            assert(released == CAPTURE_COUNT && !reported && !retired);
        } else {
            assert(!released && reported && retired == CAPTURE_COUNT);
        }
        if (scenario == NORMAL) {
            assert(tag == VN2_OWNER_OK && retired == CAPTURE_COUNT);
            puts("done ok {}");
        } else {
            const char *reason = scenario == FAULT_AFTER_RECOVERY ? "late" : "lost";
            assert(tag == VN2_FAULT && m.len == 4 && !memcmp(m.data, reason, 4));
            printf("faulted \"%s\"\n", reason);
        }
    }
    return 0;
}
