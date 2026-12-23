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
static struct queue_connection *held;

/* The socket has no room for the rest of the body. */
static int refuse(struct queue_event *event) {
    assert(event == &held->socket.room && phase != RESUMED);
    return 0;
}

void vn2_start_queue_write(struct vn2_wait_queue_write *r) {
    static vn2_slice part;
    static const vn2_slice empty;
    static struct vn2_wait_queue_write first;
    struct queue_connection *link = (void *)*r->in_connection;
    start_write(r);
    const vn2_slice *head = r->in_header;
    const char notice[] = "INSERTED 2\r\n";
    if (head->len == sizeof notice - 1 && !memcmp(head->data, notice, sizeof notice - 1)) {
        assert(phase == RETRIED);
        phase = RESUMED;
        queue_expect_room(&held->socket, attempt);
        fputs("replacement released the write\n", stderr);
    }
    if (phase == PREFIX && r->in_body->len > LEFT) {
        /* A short write can split even the header. Limit each attempt
         * to the bytes remaining before the stop. */
        part = *r->in_body;
        part.len -= LEFT;
        first = *r;
        first.in_body = &part;
        first.in_trailer = &empty;
        link->writing = &first;
    }
    if (phase != RESUMED && r->in_body->len == LEFT) {
        assert(!head->len && r->in_trailer->len == 2);
        assert(phase == PREFIX || phase == EXPIRED);
        phase = phase == PREFIX ? STOPPED : RETRIED;
        held = link;
        link->socket.room.attempt = refuse;
    }
}

void vn2_withdraw_queue_write(struct vn2_wait_queue_write *r) {
    if (held && r->host_state == &held->socket.room) {
        assert(phase == STOPPED && r->in_body->len == LEFT);
        phase = EXPIRED;
        fprintf(stderr, "withdrew %zu body bytes\n", (size_t)r->in_body->len);
    }
    withdraw_write(r);
}

int32_t vn2_complete_queue_write(struct vn2_wait_queue_write *r) {
    if (held && r->host_state == &held->socket.room)
        assert(phase == RESUMED);
    return complete_write(r);
}
