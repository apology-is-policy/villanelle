/* Test host for one slow reader. Keep the actual socket and scheduler.
 * Offer only the first 17 body bytes to sendmsg. Hold the next write
 * through its withdrawal and retry, until the producer replaces the job.
 * No pointer into a retired request survives a withdrawal. */
#include "module.h"

#define vn2_start_queue_write start_write
#define vn2_withdraw_queue_write withdraw_write
#define vn2_complete_queue_write complete_write
#include "../../../applications/beanstalkd/host/write.c"
#undef vn2_start_queue_write
#undef vn2_withdraw_queue_write
#undef vn2_complete_queue_write

#include <assert.h>
#include <stdio.h>
#include <string.h>

enum { SIZE = 8 * 1024 * 1024, LEFT = SIZE - 17 };
static enum { PREFIX, STOPPED, EXPIRED, RETRIED, RESUMED } phase;
static struct pollfd paused;

void vn2_start_queue_write(struct vn2_wait_queue_write *r) {
    start_write(r);
    const vn2_slice *head = r->in_header;
    const char notice[] = "INSERTED 2\r\n";
    if (head->len == sizeof notice - 1 && !memcmp(head->data, notice, sizeof notice - 1)) {
        assert(phase == RETRIED);
        paused.events = POLLOUT;
        phase = RESUMED;
        fputs("replacement released the write\n", stderr);
    }
    if (phase != RESUMED && r->in_body->len == LEFT) {
        assert(!head->len && r->in_trailer->len == 2);
        assert(phase == PREFIX || phase == EXPIRED);
        phase = phase == PREFIX ? STOPPED : RETRIED;
        paused = *(const struct pollfd *)r->host_state;
        /* A negative descriptor denotes a timer in the real host.
         * Leave the descriptor in place and withhold POLLOUT. */
        paused.events = 0;
        r->host_state = &paused;
    }
}

void vn2_withdraw_queue_write(struct vn2_wait_queue_write *r) {
    if (r->host_state == &paused) {
        assert(phase == STOPPED && r->in_body->len == LEFT);
        phase = EXPIRED;
        fprintf(stderr, "withdrew %zu body bytes\n", (size_t)r->in_body->len);
    }
    withdraw_write(r);
}

int32_t vn2_complete_queue_write(struct vn2_wait_queue_write *r) {
    if (r->host_state == &paused)
        assert(phase == RESUMED);
    if (phase != PREFIX || r->in_body->len <= LEFT)
        return complete_write(r);

    /* A short write can split even the header. Limit each attempt
     * to the bytes remaining before the stop. */
    vn2_slice body = *r->in_body;
    body.len -= LEFT;
    vn2_slice empty = {0};
    struct vn2_wait_queue_write part = *r;
    part.in_body = &body;
    part.in_trailer = &empty;
    int32_t result = complete_write(&part);
    r->host_state = part.host_state;
    return result;
}
