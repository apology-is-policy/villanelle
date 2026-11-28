#include "module.h"
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

// Both fixtures use this operation. Only an await offers its root a ready turn.
#ifndef TEST_HOST_AWAIT
#define TEST_HOST_AWAIT 0
#endif

enum {
    NORMAL, CAUGHT, ESCAPED, WITHDRAWN, HOST_CANCELLED,
    CANCEL_AFTER_FAULT, CANCEL_BEFORE_ISSUE
};
static unsigned entered, resumed;
static uint32_t *borrowed_cell;
static unsigned scenario, live, polls, choices, starts, withdrawals, completions;
static struct vn2_wait_send *pending;
static int token;

static void require(int ok, const char *why) {
    if (!ok) {
        fprintf(stderr, "host fault case %u: %s\n", scenario, why);
        exit(1);
    }
}

static void consume(unsigned id) {
    require(id >= 1 && id <= 2 && (live & (1u << id)), "duplicate consumption");
    live &= ~(1u << id);
}

int32_t vn2_ext_acquire(uint32_t id, void **out) {
    require(id >= 1 && id <= 2 && !(live & (1u << id)), "duplicate acquire");
    live |= 1u << id;
    *out = (void *)(uintptr_t)id;
    printf("acquire(%u) -> ok {lease#%u}\n", (unsigned)id, (unsigned)id);
    return VN2_ACQUIRE_OK;
}

int32_t vn2_ext_close(void *lease) {
    require((uintptr_t)lease == 1 && !pending && resumed == TEST_HOST_AWAIT, "normal continuation at wrong time");
    consume(1);
    puts("close(lease#1) -> ok {}");
    return VN2_CLOSE_OK;
}

void vn2_release_lease(void *lease) {
    unsigned id = (unsigned)(uintptr_t)lease;
    if (id == 2) {
        require(!pending && !resumed && (withdrawals == 1 || scenario == CANCEL_BEFORE_ISSUE),
                "withdrawal must release the input before the ready choice");
    } else {
        require(!pending && completions == 1 && resumed == TEST_HOST_AWAIT,
                "the caller must release its own lease on resumption");
    }
    consume(id);
    printf("lease.release(lease#%u) -> released {}\n", id);
}

void vn2_start_send(struct vn2_wait_send *r) {
    require(!pending && !r->host_state && (uintptr_t)r->in_l == 2 && live == 6,
            "bad bound request");
    const uint32_t *xs = r->in_xs->data;
    require(r->in_xs->len == 2 && xs[0] == 3 && xs[1] == 5 && *r->in_cell == 7, "bad inputs");
    borrowed_cell = r->in_cell;
    r->host_state = &token;
    pending = r;
    ++starts;
}

uint8_t vn2_should_cancel_root(uint64_t turn) {
    ++polls;
    require(turn == polls, "wrong cancellation turn");
    if (!TEST_HOST_AWAIT) {
        require(turn == 1 && pending, "direct run polled outside the wait");
        return scenario == WITHDRAWN;
    }
    // catch_fault first awaits the defined callee. escape runs it directly.
    unsigned issue_turn = scenario == ESCAPED ? 1 : 2;
    if (turn < issue_turn) {
        require(!entered && !live && !starts, "initial ready turn");
        return scenario == CANCEL_BEFORE_ISSUE;
    }
    if (turn == issue_turn) {
        require(pending && !completions, "wait turn without a pending request");
        return scenario == WITHDRAWN;
    }
    require(turn == issue_turn + 1 && completions == 1 && !resumed,
            "post-completion poll must precede selection");
    return scenario == CANCEL_AFTER_FAULT;
}

uint64_t vn2_pick_turn(uint64_t count) {
    require(TEST_HOST_AWAIT && count == 1 && !pending, "wrong ready list");
    if (live == 0) {
        require(scenario != ESCAPED && polls == 1 && !starts && !entered, "wrong entry turn");
        ++entered;
    } else {
        unsigned expected_polls = scenario == CANCEL_BEFORE_ISSUE ? 1 : entered + 1 + completions;
        require(polls == expected_polls, "missing cancellation poll before resumption");
        require(live == (1u << 1) && !resumed, "callee unwound before ready selection");
        if (scenario == CANCEL_BEFORE_ISSUE) {
            require(!starts && !choices, "cancelled operation was issued");
        } else {
            uint32_t expected = scenario == HOST_CANCELLED ? 13 :
                                (scenario == ESCAPED || scenario == WITHDRAWN ? 7 : 12);
            require(borrowed_cell && *borrowed_cell == expected, "write missing at ready choice");
        }
        ++resumed;
    }
    return 0;
}

uint64_t vn2_pick_waiting(void *const *states, uint64_t count) {
    require(pending && count == 1 && states[0] == &token && !choices++, "wrong host choice");
    return 0;
}

void vn2_withdraw_send(struct vn2_wait_send *r) {
    require(scenario == WITHDRAWN && r == pending && r->host_state == &token && !choices, "wrong withdrawal");
    pending = NULL;
    ++withdrawals;
}

int32_t vn2_complete_send(struct vn2_wait_send *r) {
    require(r == pending && r->host_state == &token && choices == 1 && !completions, "wrong completion");
    pending = NULL;
    ++completions;
    consume(2);
    free(r->in_xs->data);
    printf("send(lease#2, [3, 5], %u) -> ", (unsigned)*r->in_cell);
    if (scenario == NORMAL) {
        *r->in_cell = 12;
        *r->out_0_ok_0 = 37;
        puts("ok {37}");
        return VN2_SEND_OK;
    }
    if (scenario == HOST_CANCELLED) {
        *r->in_cell = 13;
        puts("cancelled {}");
        return VN2_SEND_CANCELLED;
    }
    int caught = scenario == CAUGHT || scenario == CANCEL_AFTER_FAULT;
    const char *message = caught ? "lost" : "peer \"gone\"";
    size_t n = strlen(message);
    char *owned = malloc(n);
    require(owned != NULL, "allocation");
    memcpy(owned, message, n);
    *r->out_fault = (vn2_string){ .data = owned, .len = n, .cap = n };
    if (caught) *r->in_cell = 12;
    puts(caught ? "fault \"lost\"" : "fault \"peer \\\"gone\\\"\"");
    return VN2_FAULT;
}

int32_t vn2_ext_note(const vn2_string *m) {
    require((scenario == CAUGHT || scenario == CANCEL_AFTER_FAULT) && !live && m->len == 4 && !memcmp(m->data, "lost", 4),
            "wrong contingency message or cleanup order");
    puts("note(\"lost\") -> ok {}");
    return VN2_NOTE_OK;
}

int main(void) {
    unsigned cases = TEST_HOST_AWAIT ? 7 : 5;
    for (scenario = 0; scenario < cases; ++scenario) {
        entered = resumed = 0;
        borrowed_cell = NULL;
        starts = polls = choices = completions = withdrawals = 0;
        uint32_t result = 99;
        if (scenario == ESCAPED) {
            vn2_string fault;
            require(vn2_call_escape(&result, &fault) == VN2_FAULT && result == 99, "fault selected an alternative");
            require(fault.len == 11 && !memcmp(fault.data, "peer \"gone\"", 11), "escaped fault message");
            free((void *)fault.data);
            puts("faulted \"peer \\\"gone\\\"\"");
        } else {
            require(vn2_call_catch_fault(&result) == VN2_CATCH_FAULT_DONE, "missing result");
            printf("done done {%u}\n", (unsigned)result);
        }
        unsigned issued = scenario != CANCEL_BEFORE_ISSUE;
        if (!TEST_HOST_AWAIT) require(polls == 1, "direct run must poll exactly once");
        require(!pending && !live && starts == issued && resumed == TEST_HOST_AWAIT &&
                entered == (TEST_HOST_AWAIT && scenario != ESCAPED) &&
                withdrawals == (scenario == WITHDRAWN) && choices == completions &&
                choices + withdrawals == issued, "unfinished call");
    }
    return 0;
}
