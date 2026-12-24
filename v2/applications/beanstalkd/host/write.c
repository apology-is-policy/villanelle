#include "../../settings/host/loopback/signals.h"
#include "connection.h"
#include "module.h"

#include <errno.h>
#include <limits.h>
#include <stddef.h>
#include <sys/socket.h>
#include <sys/uio.h>

static int gather(const struct vn2_wait_queue_write *r, struct iovec vec[3], size_t room) {
    /* Take a prefix whose length fits the system call and either usize.
     * The whole offer need not fit. The slices can overlap for reading. */
    const vn2_slice *parts[] = {r->in_header, r->in_body, r->in_trailer};
    int count = 0;
    for (int i = 0; i < 3 && room; i++) {
        const vn2_slice *part = parts[i];
        if (!part->len)
            continue;
        size_t n = part->len < room ? part->len : room;
        vec[count++] = (struct iovec){(void *)part->data, n};
        room -= n;
    }
    return count;
}

/* Give the system what it takes at once. */
static void transfer(struct queue_connection *link) {
    struct iovec vec[3];
    struct msghdr msg = {0};
    msg.msg_iov = vec;
    msg.msg_iovlen = gather(link->writing, vec, INT_MAX);
    int flags = 0;
#ifdef MSG_NOSIGNAL
    flags = MSG_NOSIGNAL;
#elif !defined(SO_NOSIGPIPE)
#error "Queue writes require MSG_NOSIGNAL or SO_NOSIGPIPE"
#endif
    do {
        link->sent = sendmsg(link->socket.fd, &msg, flags);
    } while (link->sent < 0 && errno == EINTR && !loopback_signals_cancelled());
    link->error = link->sent < 0 ? errno : 0;
    link->tried = 1;
}

/* Most replies fit. Ask the system to watch for room only after it has
 * refused one. Without that watch the refusal is the result. */
static int attempt(struct queue_event *event) {
    struct queue_connection *link =
        (void *)((char *)event->socket - offsetof(struct queue_connection, socket));
    transfer(link);
    if ((link->error != EAGAIN && link->error != EWOULDBLOCK) || queue_await_room(&link->socket) < 0)
        return 1;
    link->tried = 0;
    return 0;
}

/* The write is tried where the scheduler asks for a completed operation
 * and has no other. So it can still lose an await first, unsent. */
void vn2_start_queue_write(struct vn2_wait_queue_write *r) {
    struct queue_connection *link = (void *)*r->in_connection;
    int any = r->in_header->len || r->in_body->len || r->in_trailer->len;
    link->writing = r;
    link->tried = 0;
    r->host_state = any ? queue_expect_room(&link->socket, attempt) : NULL;
}

void vn2_withdraw_queue_write(struct vn2_wait_queue_write *r) {
    if (r->host_state)
        queue_settle(r->host_state);
    r->host_state = NULL;
}

int32_t vn2_complete_queue_write(struct vn2_wait_queue_write *r) {
    struct queue_connection *link = (void *)*r->in_connection;
    int started = r->host_state != NULL;
    vn2_withdraw_queue_write(r);
    /* The bytes of a write that was tried are gone, stop or not. */
    if (!link->tried) {
        if (loopback_signals_cancelled())
            return VN2_QUEUE_WRITE_CANCELLED;
        if (!started)
            return VN2_QUEUE_WRITE_FAILED;
        transfer(link);
    }
    link->writing = NULL;
    if (link->sent > 0) {
        *r->out_0_wrote_0 = link->sent;
        return VN2_QUEUE_WRITE_WROTE;
    }
    switch (link->error) {
    case EINTR:
        return VN2_QUEUE_WRITE_CANCELLED;
    case 0:
    case EPIPE:
    case ECONNRESET:
    case ENOTCONN:
    case ECONNABORTED:
        return VN2_QUEUE_WRITE_DISCONNECTED;
    }
    return VN2_QUEUE_WRITE_FAILED;
}
