#include "module.h"

#include <assert.h>
#include <stdio.h>
#include <string.h>

static int fault, lease, token, live, marked, waited, completed, resumed;
static unsigned turn;
static uint32_t *cell;
static struct vn2_wait_fetch *pending;

int32_t vn2_ext_acquire(void **out) {
    assert(!live && !turn);
    live = 1;
    *out = &lease;
    puts("acquire() -> ok {lease#1}");
    return VN2_ACQUIRE_OK;
}

int32_t vn2_ext_mark(uint32_t id) {
    assert(live && pending && !waited && marked < 2);
    unsigned expected = fault ? 1u + marked : 2u - marked;
    assert(id == expected);
    ++marked;
    printf("mark(%u) -> ok {}\n", (unsigned)id);
    return VN2_MARK_OK;
}

void vn2_start_fetch(struct vn2_wait_fetch *request) {
    assert(live && turn == 2 && !marked && !request->host_state);
    pending = request;
    pending->host_state = &token;
    cell = request->in_cell;
    assert(*cell == 1);
}

uint64_t vn2_pick_waiting(void *const *states, uint64_t count) {
    assert(live && pending && marked == 2 && count == 1 && states[0] == &token);
    assert(!waited);
    waited = 1;
    return 0;
}

int32_t vn2_complete_fetch(struct vn2_wait_fetch *request) {
    assert(live && waited && pending == request && !completed && !resumed);
    completed = 1;
    *cell = 8;
    pending = NULL;
    if (fault) {
        *request->out_fault = (vn2_string){ .data = "lost", .len = 4 };
        puts("fetch(1) -> fault \"lost\"");
        return VN2_FAULT;
    }
    puts("fetch(1) -> ok {}");
    return VN2_FETCH_OK;
}

uint64_t vn2_pick_turn(uint64_t count) {
    const unsigned counts[] = {3, 3, 2, 1, 1, 1, 1, 1};
    assert(live && turn < (fault ? 5u : 8u) && count == counts[turn]);
    if (turn == 4) {
        assert(completed && !pending && *cell == 8);
        resumed = 1;
    }
    // On the fault run, choose the younger child first.
    return turn++ == 2 && fault ? 1 : 0;
}

void vn2_release_lease(void *handle) {
    assert(handle == &lease && live && fault && resumed && turn == 5);
    live = 0;
    puts("lease.release(lease#1) -> released {}");
}

int32_t vn2_ext_close(void *handle) {
    assert(handle == &lease && live && !fault && resumed && turn == 8);
    live = 0;
    puts("close(lease#1) -> ok {}");
    return VN2_CLOSE_OK;
}

int main(void) {
    for (fault = 0; fault <= 1; ++fault) {
        live = marked = waited = completed = resumed = 0;
        turn = 0;
        cell = NULL;
        pending = NULL;
        uint32_t value = 0;
        vn2_string message = {0};
        int32_t tag = vn2_call_example(&value, &message);
        assert(!live && !pending && resumed);
        if (fault) {
            assert(tag == VN2_FAULT && message.len == 4 && !memcmp(message.data, "lost", 4));
            puts("faulted \"lost\"");
        } else {
            assert(tag == VN2_EXAMPLE_OK && value == 8);
            puts("done ok {8}");
        }
    }
    return 0;
}
