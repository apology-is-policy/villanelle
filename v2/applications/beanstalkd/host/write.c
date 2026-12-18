#include "../../settings/host/loopback/signals.h"
#include "connection.h"
#include "module.h"

#include <errno.h>
#include <limits.h>
#include <poll.h>
#include <sys/socket.h>
#include <sys/uio.h>

void vn2_start_queue_write(struct vn2_wait_queue_write *r) {
    int any = r->in_header->len || r->in_body->len || r->in_trailer->len;
    r->host_state = any ? (void *)queue_writable(*r->in_connection) : NULL;
}

void vn2_withdraw_queue_write(struct vn2_wait_queue_write *r) {
    r->host_state = NULL;
}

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

int32_t vn2_complete_queue_write(struct vn2_wait_queue_write *r) {
    const struct pollfd *interest = r->host_state;
    r->host_state = NULL;
    if (loopback_signals_cancelled())
        return VN2_QUEUE_WRITE_CANCELLED;
    if (!interest)
        return VN2_QUEUE_WRITE_FAILED;

    struct iovec vec[3];
    struct msghdr msg = {0};
    msg.msg_iov = vec;
    msg.msg_iovlen = gather(r, vec, INT_MAX);
    int flags = 0;
#ifdef MSG_NOSIGNAL
    flags = MSG_NOSIGNAL;
#elif !defined(SO_NOSIGPIPE)
#error "Queue writes require MSG_NOSIGNAL or SO_NOSIGPIPE"
#endif
    ssize_t n;
    for (;;) {
        n = sendmsg(interest->fd, &msg, flags);
        if (n >= 0 || errno != EINTR)
            break;
        if (loopback_signals_cancelled()) {
            return VN2_QUEUE_WRITE_CANCELLED;
        }
    }
    if (n > 0) {
        *r->out_0_wrote_0 = n;
        return VN2_QUEUE_WRITE_WROTE;
    }
    if (!n || errno == EPIPE || errno == ECONNRESET || errno == ENOTCONN || errno == ECONNABORTED)
        return VN2_QUEUE_WRITE_DISCONNECTED;
    return VN2_QUEUE_WRITE_FAILED;
}
