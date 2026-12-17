#include "module.h"
#include <assert.h>
#include <stddef.h>

/* The host of `views.rails`: it starts the operations of a form in written
 * order, chooses the operation of `choice`, writes the view of `mark_soon`
 * only where it completes it, and cancels the root at the first turn where
 * `cancel` is set. Where it starts `tick` after it completed `mark_soon`,
 * it writes into its own copy of the view, which the task never reads. It
 * counts the turns that it is told the task takes after each await, one
 * each, as the oracle's step gives the turn to a task that is ready. */
typedef __typeof__(((vn2_struct_fields *)0)->index) index_type;
static unsigned starts, completes, withdrawals, choice, cancel, fetches;
static unsigned mark_state, tick_state, fetch_state, turns;
/* Whether `mark_soon` was started and `tick` not yet, in this form. */
static int marking;
/* The host's copy of the view of the `mark_soon` that it completed. */
static vn2_struct_nested *copy;

void vn2_start_mark_soon(struct vn2_wait_mark_soon *r) {
    assert(!r->host_state && r->in_value->row.index == 7 && r->in_value->other);
    assert(!marking);
    r->host_state = &mark_state;
    marking = 1;
    ++starts;
}
int32_t vn2_complete_mark_soon(struct vn2_wait_mark_soon *r) {
    assert(r->host_state == &mark_state);
    r->in_value->row.index += 30;
    r->in_value->other = 0;
    *r->out_0_result_0 = &r->in_value->row.index;
    copy = r->in_value;
    ++completes;
    return VN2_MARK_SOON_RESULT;
}
void vn2_withdraw_mark_soon(struct vn2_wait_mark_soon *r) {
    assert(r->host_state == &mark_state);
    ++withdrawals;
}
void vn2_start_tick(struct vn2_wait_tick *r) {
    assert(!r->host_state && r->in_n == 5);
    if (copy) {
        /* The await after the form: the task reads its own place. */
        copy->row.index = 99;
        copy = NULL;
    } else {
        /* In written order: `mark_soon` was started first. */
        assert(marking);
        marking = 0;
    }
    r->host_state = &tick_state;
    ++starts;
}
int32_t vn2_complete_tick(struct vn2_wait_tick *r) {
    assert(r->host_state == &tick_state);
    ++completes;
    return VN2_TICK_FIRED;
}
void vn2_withdraw_tick(struct vn2_wait_tick *r) {
    assert(r->host_state == &tick_state);
    ++withdrawals;
}
void vn2_start_fetch(struct vn2_wait_fetch *r) {
    assert(!r->host_state);
    r->host_state = &fetch_state;
}
int32_t vn2_complete_fetch(struct vn2_wait_fetch *r) {
    assert(r->host_state == &fetch_state);
    ++fetches;
    return VN2_FETCH_FETCHED;
}
uint64_t vn2_pick_waiting(void *const *states, uint64_t count) {
    if (count == 1) {
        return 0;
    }
    assert(count == 2 && states[0] == &mark_state && states[1] == &tick_state);
    return choice;
}
uint64_t vn2_pick_turn(uint64_t count) { assert(count == 1); ++turns; return 0; }
uint8_t vn2_should_cancel_root(uint64_t turn) { (void)turn; return cancel; }

int main(void) {
    const vn2_string word = {"abc", 3, 0};
    index_type marked = 0, late = 0;
    uint32_t got = 0;
    choice = 0;
    assert(vn2_call_run_marks(&word, 5, &marked, &late) == VN2_RUN_MARKS_MARKED);
    assert(marked == 37 && starts == 2 && completes == 1 && withdrawals == 1 && turns == 1);
    copy = NULL;
    choice = 1;
    assert(vn2_call_run_marks(&word, 5, &marked, &late) == VN2_RUN_MARKS_LATE);
    assert(late == 7 && starts == 4 && completes == 2 && withdrawals == 2 && turns == 2);
    /* The place that `mark_soon` gives is the task's, not the host's copy. */
    choice = 0;
    marked = 0;
    assert(vn2_call_run_marks_later(&word, 5, &marked) == VN2_RUN_MARKS_LATER_MARKED);
    assert(marked == 37 && starts == 7 && completes == 4 && withdrawals == 3 && turns == 4);
    /* An operand complete as the form is entered: the host starts nothing. */
    assert(vn2_call_run_given_before(5, &got) == VN2_RUN_GIVEN_BEFORE_GOT);
    assert(got == 9 && starts == 7 && completes == 4 && withdrawals == 3 && turns == 5);
    cancel = 1;
    assert(vn2_call_run_marks(&word, 5, &marked, &late) == VN2_RUN_MARKS_STOPPED);
    assert(starts == 9 && completes == 4 && withdrawals == 5 && turns == 6);
    /* The root cancelled before the form is entered: nothing is started. */
    assert(vn2_call_run_cancelled_before(&word, 5) == VN2_RUN_CANCELLED_BEFORE_STOPPED);
    assert(starts == 9 && completes == 4 && withdrawals == 5 && fetches == 1 && turns == 8);
    return 0;
}
