#include "module.h"
#include <assert.h>
#include <string.h>

/* The host of `stop.rails`. Where `complete` is set it completes
 * `mark_soon`, writes into its copy of the view, and cancels the root at
 * the next turn, at which the owner, chosen first, fails and stops the
 * member, which is ready; otherwise it completes `wait_owner`, the owner
 * fails, and the member is stopped where it waits. */
static unsigned mark_state, owner_state, complete, cancel;
static unsigned starts, completes, withdrawals, turns;

void vn2_start_mark_soon(struct vn2_wait_mark_soon *r) {
    assert(!r->host_state && r->in_value->row.index == 7 && r->in_value->other);
    r->host_state = &mark_state;
    ++starts;
}
int32_t vn2_complete_mark_soon(struct vn2_wait_mark_soon *r) {
    assert(r->host_state == &mark_state && complete);
    r->in_value->row.index += 30;
    r->in_value->other = 0;
    *r->out_0_result_0 = &r->in_value->row.index;
    cancel = 1;
    ++completes;
    return VN2_MARK_SOON_RESULT;
}
void vn2_withdraw_mark_soon(struct vn2_wait_mark_soon *r) {
    assert(r->host_state == &mark_state && !complete);
    ++withdrawals;
}
void vn2_start_wait_owner(struct vn2_wait_wait_owner *r) {
    assert(!r->host_state && r->in_n == 5);
    r->host_state = &owner_state;
    ++starts;
}
int32_t vn2_complete_wait_owner(struct vn2_wait_wait_owner *r) {
    assert(r->host_state == &owner_state && !complete);
    ++completes;
    return VN2_WAIT_OWNER_FIRED;
}
void vn2_withdraw_wait_owner(struct vn2_wait_wait_owner *r) {
    assert(r->host_state == &owner_state && complete);
    ++withdrawals;
}
uint64_t vn2_pick_waiting(void *const *states, uint64_t count) {
    /* The owner's operation, then the member's. */
    assert(count == 2 && states[0] == &owner_state && states[1] == &mark_state);
    return complete ? 1 : 0;
}
uint64_t vn2_pick_turn(uint64_t count) {
    /* The owner, cancelled, and its member, ready: the owner goes first. */
    assert(count == 1 || (cancel && count == 2));
    ++turns;
    return 0;
}
uint8_t vn2_should_cancel_root(uint64_t turn) { (void)turn; return cancel; }

int main(void) {
    const vn2_string word = {"abc", 3, 0};
    for (complete = 0; complete <= 1; ++complete) {
        vn2_struct_nested record = {{&word, 7}, 1};
        vn2_string message = {0};
        cancel = 0;
        starts = completes = withdrawals = turns = 0;
        assert(vn2_call_run_stops_a_marker(&record, 5, &message) == VN2_FAULT);
        assert(message.len == 15 && !memcmp(message.data, "the owner fails", 15));
        if (complete) {
            /* Written back where the member is stopped, ready. */
            assert(record.row.index == 37 && !record.other);
        } else {
            assert(record.row.index == 7 && record.other);
        }
        assert(starts == 2 && completes == 1 && withdrawals == 1 && turns == 2);
    }
    return 0;
}
