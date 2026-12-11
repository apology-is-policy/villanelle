#include "module.h"
#include <assert.h>
#include <stdlib.h>
#include <string.h>

enum test_case { VALUE, FAULT, PENDING, DELIVERED };
static enum test_case scenario;
static int incoming, outgoing, watch;
static unsigned starts, completed, withdrawn, returned_input, released_output;
static unsigned watch_started, watch_withdrawn, closed, choices;

uint64_t vn2_pick_turn(uint64_t count) {
    assert(count > 0);
    return scenario == DELIVERED && ++choices == 2 ? 1 : 0;
}
uint8_t vn2_should_cancel_root(uint64_t turn) {
    return turn >= (scenario == PENDING ? 2u : 3u);
}
uint64_t vn2_pick_waiting(void *const *states, uint64_t count) {
    assert(count == 2 && states[0] == &watch && states[1] == &incoming);
    return 1;
}
void vn2_start_swap_lease(struct vn2_wait_swap_lease *r) {
    assert(r->in_input == &incoming && !starts++);
    r->host_state = &incoming;
}
int32_t vn2_complete_swap_lease(struct vn2_wait_swap_lease *r) {
    assert(r->host_state == &incoming && !completed++ && !withdrawn);
    if (scenario == FAULT) {
        const char message[] = "superseded host fault";
        size_t len = sizeof message - 1;
        char *data = malloc(len);
        assert(data);
        memcpy(data, message, len);
        *r->out_fault = (vn2_string){data, len, len};
        return VN2_FAULT;
    }
    *r->out_0_ok_0 = &outgoing;
    return VN2_SWAP_LEASE_OK;
}
void vn2_withdraw_swap_lease(struct vn2_wait_swap_lease *r) {
    assert(r->host_state == &incoming && !withdrawn++ && !completed);
}
void vn2_start_cancel_me(struct vn2_wait_cancel_me *r) {
    assert(!watch_started++);
    r->host_state = &watch;
}
void vn2_withdraw_cancel_me(struct vn2_wait_cancel_me *r) {
    assert(r->host_state == &watch && !watch_withdrawn++);
}
int32_t vn2_complete_cancel_me(struct vn2_wait_cancel_me *r) {
    (void)r;
    abort();
}
void vn2_release_lease(void *handle) {
    if (handle == &incoming) {
        assert(!completed && withdrawn && !returned_input++);
    } else {
        assert(handle == &outgoing && completed && !released_output++ && !closed);
    }
}
int32_t vn2_ext_close(void *handle) {
    assert(handle == &outgoing && completed && !closed++ && !released_output);
    return VN2_CLOSE_OK;
}
int main(void) {
    for (scenario = VALUE; scenario <= DELIVERED; ++scenario) {
        starts = completed = withdrawn = returned_input = released_output = 0;
        watch_started = watch_withdrawn = closed = choices = 0;
        vn2_string fault = {0};
        assert(vn2_call_example(&incoming, &fault) == VN2_FAULT);
        assert(fault.len == 4 && !memcmp(fault.data, "stop", 4));
        if (fault.cap)
            free((void *)fault.data);
        assert(starts == 1 && watch_started == 1 && watch_withdrawn == 1);
        assert(completed == (scenario != PENDING));
        assert(withdrawn == (scenario == PENDING));
        assert(returned_input == (scenario == PENDING));
        assert(released_output == (scenario == VALUE));
        assert(closed == (scenario == DELIVERED));
    }
    return 0;
}
