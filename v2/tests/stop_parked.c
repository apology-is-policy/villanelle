#include "module.h"

#include <assert.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

enum { STOP_PENDING, NORMAL, FAULT_AFTER_HOLD, WAKE_OWNER, WAKE_CHILD };
static unsigned scenario, live, selected, withdrawn, hold_done, fetch_done, release_count;
static unsigned cancelled, child_selected, marked;
static int hold_token, fetch_token;
static struct vn2_wait_hold *hold;
static struct vn2_wait_fetch *fetch;

static unsigned lease_id(void *l) { return (unsigned)(uintptr_t)l; }

static void consume(unsigned id) {
    assert(id >= 1 && id <= 4 && (live & (1u << id)));
    live &= ~(1u << id);
}

int32_t vn2_ext_acquire(uint32_t id, void **out) {
    assert(id >= 1 && id <= 4 && !(live & (1u << id)));
    live |= 1u << id;
    *out = (void *)(uintptr_t)id;
    printf("acquire(%u) -> ok {lease#%u}\n", (unsigned)id, (unsigned)id);
    return VN2_ACQUIRE_OK;
}

int32_t vn2_ext_close(void *l) {
    unsigned id = lease_id(l);
    consume(id);
    printf("close(lease#%u) -> ok {}\n", id);
    return VN2_CLOSE_OK;
}

void vn2_start_hold(struct vn2_wait_hold *r) {
    assert(!hold && !r->host_state && fetch && lease_id(r->in_l) == 2);
    assert(r->in_xs->len == 1 && *(uint32_t *)r->in_xs->data == 7);
    hold = r;
    r->host_state = &hold_token;
}

void vn2_withdraw_hold(struct vn2_wait_hold *r) {
    assert(hold == r && r->host_state == &hold_token && !withdrawn && !hold_done);
    if (scenario == STOP_PENDING) assert(selected);
    else assert(cancelled && !selected && !release_count);
    assert(live == 14 && r->in_xs->len == 1 && *(uint32_t *)r->in_xs->data == 7);
    withdrawn = 1;
    hold = NULL;
}

int32_t vn2_complete_hold(struct vn2_wait_hold *r) {
    assert(scenario == NORMAL || scenario == FAULT_AFTER_HOLD);
    assert(r == hold && !withdrawn && !hold_done);
    consume(lease_id(r->in_l));
    free(r->in_xs->data);
    hold = NULL;
    hold_done = 1;
    puts("hold(lease#2, [7]) -> ok {}");
    return VN2_HOLD_OK;
}

void vn2_start_fetch(struct vn2_wait_fetch *r) {
    assert(!fetch && !r->host_state && !hold);
    r->host_state = &fetch_token;
    fetch = r;
}

int32_t vn2_complete_fetch(struct vn2_wait_fetch *r) {
    assert(fetch == r && !fetch_done && !release_count && !selected);
    fetch_done = 1;
    fetch = NULL;
    if (scenario == NORMAL) {
        puts("fetch() -> ok {}");
        return VN2_FETCH_OK;
    }
    *r->out_fault = (vn2_string){ .data = "lost", .len = 4 };
    puts("fetch() -> fault \"lost\"");
    return VN2_FAULT;
}

uint64_t vn2_pick_waiting(void *const *states, uint64_t count) {
    assert(count == (unsigned)(!!hold + !!fetch));
    if (fetch && hold) {
        assert(count == 2 && states[0] == &fetch_token && states[1] == &hold_token);
        return scenario == FAULT_AFTER_HOLD;
    }
    assert(count == 1 && states[0] == (hold ? &hold_token : &fetch_token));
    return 0;
}

uint64_t vn2_pick_turn(uint64_t count) {
    if (cancelled) {
        assert(fetch_done && !selected && withdrawn && release_count == 1 && !hold);
        assert(count == (child_selected ? 1u : 2u));
        if (scenario == WAKE_CHILD && !child_selected) {
            child_selected = 1;
            return 1;
        }
        assert(marked == (scenario == WAKE_CHILD));
        selected = 1;
        return 0;
    }
    assert(!release_count && !withdrawn);
    if (fetch_done && !selected) {
        assert(count == 1);
        selected = 1;
    }
    return 0;
}

#ifdef STOP_CANCEL_TURN
uint8_t vn2_should_cancel_root(uint64_t turn) {
    if (scenario < WAKE_OWNER || turn != STOP_CANCEL_TURN) return 0;
    assert(fetch_done && hold && !hold_done && !selected && !cancelled);
    cancelled = 1;
    return 1;
}

int32_t vn2_ext_mark(void) {
    assert(scenario == WAKE_CHILD && child_selected && !selected && !marked);
    assert(withdrawn && release_count == 1 && live == ((1u << 1) | (1u << 3)));
    marked = 1;
    puts("mark() -> ok {}");
    return VN2_MARK_OK;
}
#endif

void vn2_release_lease(void *l) {
    const unsigned pending_order[] = {2, 1, 3}, completed_order[] = {1, 3};
    unsigned id = lease_id(l);
    assert(!hold && scenario != NORMAL);
    if (cancelled && !release_count) assert(!selected);
    else assert(selected);
    if (scenario == STOP_PENDING || cancelled) {
        assert(withdrawn && release_count < 3 && id == pending_order[release_count]);
    } else {
        assert(hold_done && release_count < 2 && id == completed_order[release_count]);
    }
    consume(id);
    ++release_count;
    printf("lease.release(lease#%u) -> released {}\n", id);
}

int main(void) {
#ifdef STOP_CANCEL_TURN
    const unsigned last = WAKE_CHILD;
#else
    const unsigned last = FAULT_AFTER_HOLD;
#endif
    for (scenario = 0; scenario <= last; ++scenario) {
        live = selected = withdrawn = hold_done = fetch_done = release_count = 0;
        cancelled = child_selected = marked = 0;
        vn2_string message = {0};
        int32_t tag = vn2_call_owner(&message);
        assert(!live && !hold && !fetch && selected && fetch_done);
        assert(cancelled == (scenario >= WAKE_OWNER) && marked == (scenario == WAKE_CHILD));
        if (scenario == NORMAL) {
            assert(tag == VN2_OWNER_OK && hold_done && !withdrawn);
            puts("done ok {}");
        } else {
            assert(tag == VN2_FAULT && message.len == 4 && !memcmp(message.data, "lost", 4));
            puts("faulted \"lost\"");
        }
    }
    return 0;
}
