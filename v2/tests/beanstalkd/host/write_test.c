#include "connection.h"
#include "expect.h"
#include "module.h"

#include <errno.h>
#include <signal.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/uio.h>
#include <unistd.h>

static int calls, error, zero;

static ssize_t transmit(int fd, const struct msghdr *msg, int flags) {
    calls++;
    CHECK(msg->msg_iovlen > 0 && msg->msg_iovlen <= 3);
    for (size_t i = 0; i < (size_t)msg->msg_iovlen; i++)
        CHECK(msg->msg_iov[i].iov_len > 0);
    if (error) {
        errno = error;
        error = 0;
        return -1;
    }
    if (zero) {
        /* No errno is defined on a zero return. A stale disconnect error
         * must not supply the reason for this result. */
        errno = EIO;
        return 0;
    }
    return sendmsg(fd, msg, flags);
}

#define sendmsg transmit
#include "write.c"
#undef sendmsg

static void reject(struct vn2_wait_queue_write *r, int failure, int32_t result, int attempts) {
    calls = 0;
    error = failure;
    *r->out_0_wrote_0 = 471;
    vn2_start_queue_write(r);
    CHECK(vn2_complete_queue_write(r) == result);
    CHECK(!r->host_state && calls == attempts && *r->out_0_wrote_0 == 471);
}

static void drain(int fd, const void *expected, size_t count) {
    unsigned char *data = malloc(count);
    CHECK(data && recv(fd, data, count, MSG_WAITALL) == (ssize_t)count);
    CHECK(!memcmp(data, expected, count));
    free(data);
}

int main(void) {
    alarm(10);
    CHECK(signal(SIGPIPE, SIG_DFL) != SIG_ERR);
    int pair[2], small = 4096;
    CHECK(socketpair(AF_UNIX, SOCK_STREAM, 0, pair) == 0);
    CHECK(setsockopt(pair[0], SOL_SOCKET, SO_SNDBUF, &small, sizeof small) == 0);
    void *handle = queue_adopt(pair[0]);
    CHECK(handle);
    const void *link = handle;
    const unsigned char message[] = {'H', 13, 10, 0, 255, 13, 10};
    vn2_slice head = {message, 3}, body = {message + 3, 2}, tail = {message + 1, 2};
    __typeof__(head.len) count = 0;
    struct vn2_wait_queue_write r = {NULL, &link, &head, &body, &tail, &count};
    for (size_t budget = 0; budget <= sizeof message + 1; budget++) {
        struct iovec vec[3];
        int n = gather(&r, vec, budget);
        size_t used = 0;
        CHECK(n >= 0 && n <= 3);
        for (int i = 0; i < n; i++) {
            size_t len = vec[i].iov_len;
            CHECK(len && len <= sizeof message - used);
            CHECK(!memcmp(vec[i].iov_base, message + used, len));
            used += len;
        }
        CHECK(used == (budget < sizeof message ? budget : sizeof message));
    }
    vn2_start_queue_write(&r);
    struct queue_event *event = r.host_state;
    CHECK(event && event->socket->fd == pair[0] && event->waiting && queue_ready(NULL) == event);
    vn2_withdraw_queue_write(&r);
    CHECK(!r.host_state && !event->waiting && !queue_ready(NULL) && !calls && !count);
    char byte;
    CHECK(recv(pair[1], &byte, 1, MSG_DONTWAIT) < 0 && errno == EAGAIN);

    error = EINTR;
    vn2_start_queue_write(&r);
    CHECK(vn2_complete_queue_write(&r) == VN2_QUEUE_WRITE_WROTE);
    CHECK(count == sizeof message && calls == 2 && !r.host_state);
    drain(pair[1], message, count);
    head = body = (vn2_slice){NULL, 0};
    vn2_start_queue_write(&r);
    CHECK(vn2_complete_queue_write(&r) == VN2_QUEUE_WRITE_WROTE && count == 2);
    drain(pair[1], "\r\n", count);

    /* A selection sends the bytes. The completion reports them and sends
     * no more. */
    calls = 0;
    count = 0;
    vn2_start_queue_write(&r);
    CHECK(event->attempt(event) && calls == 1 && !count);
    CHECK(vn2_complete_queue_write(&r) == VN2_QUEUE_WRITE_WROTE && count == 2 && calls == 1);
    drain(pair[1], "\r\n", count);
    /* Without room the write waits on, and the socket is watched. */
    vn2_start_queue_write(&r);
    error = EAGAIN;
    CHECK(!event->socket->output && !event->attempt(event) && event->socket->output);
    CHECK(event->waiting && event->attempt(event));
    CHECK(vn2_complete_queue_write(&r) == VN2_QUEUE_WRITE_WROTE && count == 2 && calls == 3);
    drain(pair[1], "\r\n", count);
    /* An error of the attempt is the result of the write. */
    vn2_start_queue_write(&r);
    error = EPIPE;
    CHECK(event->attempt(event));
    CHECK(vn2_complete_queue_write(&r) == VN2_QUEUE_WRITE_DISCONNECTED && calls == 4);
    tail = (vn2_slice){NULL, 0};
    reject(&r, 0, VN2_QUEUE_WRITE_FAILED, 0);

    /* A nonblocking write that cannot fit in the kernel send buffer. */
    static unsigned char large[1 << 20];
    for (size_t i = 0; i < sizeof large; i++)
        large[i] = (unsigned char)i;
    body = (vn2_slice){large, sizeof large};
    vn2_start_queue_write(&r);
    CHECK(vn2_complete_queue_write(&r) == VN2_QUEUE_WRITE_WROTE);
    CHECK(count > 0 && count < sizeof large);
    drain(pair[1], large, count);
    CHECK(recv(pair[1], &byte, 1, MSG_DONTWAIT) < 0 && errno == EAGAIN);

    head = (vn2_slice){message, 3};
    body = (vn2_slice){NULL, 0};
    reject(&r, EIO, VN2_QUEUE_WRITE_FAILED, 1);
    reject(&r, EAGAIN, VN2_QUEUE_WRITE_FAILED, 1);
    reject(&r, EPIPE, VN2_QUEUE_WRITE_DISCONNECTED, 1);
    reject(&r, ENOTCONN, VN2_QUEUE_WRITE_DISCONNECTED, 1);
    reject(&r, ECONNRESET, VN2_QUEUE_WRITE_DISCONNECTED, 1);
    reject(&r, ECONNABORTED, VN2_QUEUE_WRITE_DISCONNECTED, 1);
    zero = 1;
    reject(&r, 0, VN2_QUEUE_WRITE_DISCONNECTED, 1);
    zero = 0;
    CHECK(close(pair[1]) == 0);
    reject(&r, 0, VN2_QUEUE_WRITE_DISCONNECTED, 1);
    CHECK(vn2_ext_queue_close(handle) == VN2_QUEUE_CLOSE_CLOSED);
    puts("withdrawal, five writes, one wait for room and ten refusals");
    return 0;
}
