#include "connection.h"
#include "expect.h"
#include "module.h"

#include <errno.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/socket.h>
#include <unistd.h>

static int live, refuse, error, calls, queries, scripted, answer, second;
static size_t asked, sent, left;

static void *allocate(size_t size) {
    CHECK(size > 0 && size <= 262144);
    asked = size;
    if (refuse)
        return NULL;
    void *p = malloc(size);
    CHECK(p);
    live++;
    return p;
}

static void discard(void *p) {
    CHECK(p && live > 0);
    live--;
    free(p);
}

static unsigned char sample(size_t at) { return (unsigned char)(at * 31 + at / 251); }

static ssize_t receive(int fd, void *data, size_t size, int flags) {
    calls++;
    if (scripted && calls == 2 && second) {
        errno = second;
        second = 0;
        return -1;
    }
    if (error) {
        errno = error;
        error = 0;
        return -1;
    }
    if (!scripted)
        return recv(fd, data, size, flags);
    /* A peer that has `left` more bytes to give. */
    size_t n = size < left ? size : left;
    for (size_t i = 0; i < n; i++)
        ((unsigned char *)data)[i] = sample(sent + i);
    sent += n;
    left -= n;
    return (ssize_t)n;
}

static int query(int fd, unsigned long request, int *waiting) {
    CHECK(request == FIONREAD);
    queries++;
    if (!scripted)
        return ioctl(fd, request, waiting);
    /* A refused question leaves a number that nobody may use. */
    *waiting = answer < 0 ? 5000 : answer;
    return answer < 0 ? -1 : 0;
}

#define recv receive
#define ioctl query
#define malloc allocate
#define free discard
#include "read.c"
#undef recv
#undef ioctl
#undef malloc
#undef free

static void rejected(struct vn2_wait_queue_read *r, int32_t result, int attempts) {
    vn2_vec before = {NULL, 17, 18};
    *r->out_0_received_0 = before;
    calls = 0;
    vn2_start_queue_read(r);
    CHECK(vn2_complete_queue_read(r) == result);
    CHECK(!r->host_state && !live && calls == attempts);
    CHECK(!r->out_0_received_0->data);
    CHECK(r->out_0_received_0->len == 17 && r->out_0_received_0->cap == 18);
}

/* The peer has `has` bytes, and the system says after a full buffer that
 * `waits` more have come. The chunk holds `size` bytes in storage for
 * `room`, after `reads` reads. */
static void chunk(struct vn2_wait_queue_read *r, size_t has, int waits, size_t size, size_t room,
                  int reads) {
    vn2_vec *data = r->out_0_received_0;
    scripted = 1;
    left = has;
    answer = waits;
    sent = calls = queries = 0;
    vn2_start_queue_read(r);
    CHECK(vn2_complete_queue_read(r) == VN2_QUEUE_READ_RECEIVED);
    CHECK(data->len == size && data->cap == room && asked == room);
    CHECK(calls == reads && live == 1 && sent == size);
    /* Only a full buffer is worth the question. */
    CHECK(queries == (size >= 16384 && r->in_available > 16384));
    for (size_t i = 0; i < size; i++)
        CHECK(((unsigned char *)data->data)[i] == sample(i));
    discard(data->data);
    scripted = 0;
}

int main(void) {
    alarm(10);
    int pair[2];
    CHECK(socketpair(AF_UNIX, SOCK_STREAM, 0, pair) == 0);
    void *handle = queue_adopt(pair[0]);
    CHECK(handle);
    const void *link = handle;
    const unsigned char message[] = {0, 255, 13, 10, 'q'};
    CHECK(write(pair[1], message, sizeof message) == (ssize_t)sizeof message);
    CHECK(shutdown(pair[1], SHUT_WR) == 0);

    vn2_vec data = {0};
    struct vn2_wait_queue_read r = {NULL, &link, 3, &data};
    vn2_start_queue_read(&r);
    const struct queue_event *event = r.host_state;
    CHECK(event && event->socket->fd == pair[0] && event->waiting);
    CHECK(event == &event->socket->bytes && event->socket->input == QUEUE_BYTES);
    vn2_withdraw_queue_read(&r);
    CHECK(!r.host_state && !event->waiting && !calls && !data.data && !live);

    r.in_available = 0;
    rejected(&r, VN2_QUEUE_READ_FAILED, 0);
    r.in_available = 3;
    error = EIO;
    rejected(&r, VN2_QUEUE_READ_FAILED, 1);
    error = EAGAIN;
    rejected(&r, VN2_QUEUE_READ_FAILED, 1);
    error = ENOTCONN;
    rejected(&r, VN2_QUEUE_READ_DISCONNECTED, 1);
    error = ECONNABORTED;
    rejected(&r, VN2_QUEUE_READ_DISCONNECTED, 1);
    error = ECONNRESET;
    rejected(&r, VN2_QUEUE_READ_DISCONNECTED, 1);

    /* Without storage for the bytes that have come the read has failed. */
    scripted = refuse = 1;
    left = 3;
    rejected(&r, VN2_QUEUE_READ_FAILED, 1);
    scripted = refuse = 0;

    /* A chunk is what has come, as far as the request allows, and at most a
     * quarter of a megabyte. */
    const int more = 60022 - 16384;
    chunk(&r, 60022, more, 3, 3, 1);
    r.in_available = 16384;
    chunk(&r, 60022, more, 16384, 16384, 1);
    r.in_available = 1073742050;
    chunk(&r, 16383, 0, 16383, 16383, 1);
    chunk(&r, 16384, 0, 16384, 16384, 1);
    chunk(&r, 60022, more, 60022, 60022, 2);
    chunk(&r, 60022, 100, 16484, 16484, 2);
    chunk(&r, 1048576, 1048576 - 16384, 262144, 262144, 2);
    r.in_available = 20000;
    chunk(&r, 60022, more, 20000, 20000, 2);
    r.in_available = 1073742050;
    /* The system says nothing, or more than the second read then gives. */
    chunk(&r, 60022, -1, 16384, 16384, 1);
    chunk(&r, 17000, more, 17000, 60022, 2);
    chunk(&r, 16384, more, 16384, 60022, 2);
    second = EINTR;
    chunk(&r, 60022, more, 60022, 60022, 3);
    second = ECONNRESET;
    chunk(&r, 60022, more, 16384, 60022, 2);
    r.in_available = 3;

    calls = 0;
    error = EINTR;
    vn2_start_queue_read(&r);
    CHECK(vn2_complete_queue_read(&r) == VN2_QUEUE_READ_RECEIVED);
    CHECK(!r.host_state && calls == 2 && live == 1);
    CHECK(data.len == 3 && data.cap == 3 && !memcmp(data.data, message, 3));
    discard(data.data);

    r.in_available = 1073742050;
    vn2_start_queue_read(&r);
    CHECK(vn2_complete_queue_read(&r) == VN2_QUEUE_READ_RECEIVED);
    CHECK(!r.host_state && calls == 3 && live == 1);
    CHECK(data.len == 2 && data.cap == 2 && !memcmp(data.data, message + 3, 2));
    discard(data.data);
    rejected(&r, VN2_QUEUE_READ_DISCONNECTED, 1);
    /* The system can refuse to watch a socket. */
    struct queue_connection broken = {0};
    queue_socket_open(&broken.socket, -1);
    link = &broken;
    rejected(&r, VN2_QUEUE_READ_FAILED, 0);
    CHECK(!broken.socket.bytes.waiting);
    CHECK(vn2_ext_queue_close(handle) == VN2_QUEUE_CLOSE_CLOSED);
    CHECK(close(pair[1]) == 0);

    /* The same with a socket: one chunk for all that has come. */
    CHECK(socketpair(AF_UNIX, SOCK_STREAM, 0, pair) == 0);
    int most = 131072;
    for (int i = 0; i < 2; i++) {
        CHECK(setsockopt(pair[i], SOL_SOCKET, SO_SNDBUF, &most, sizeof most) == 0);
        CHECK(setsockopt(pair[i], SOL_SOCKET, SO_RCVBUF, &most, sizeof most) == 0);
    }
    static unsigned char body[40000];
    for (size_t i = 0; i < sizeof body; i++)
        body[i] = sample(i);
    CHECK(write(pair[1], body, sizeof body) == (ssize_t)sizeof body);
    link = handle = queue_adopt(pair[0]);
    CHECK(handle);
    r.in_available = 1073742050;
    calls = queries = 0;
    vn2_start_queue_read(&r);
    CHECK(vn2_complete_queue_read(&r) == VN2_QUEUE_READ_RECEIVED);
    CHECK(calls == 2 && queries == 1 && data.len == sizeof body && data.cap == sizeof body);
    CHECK(!memcmp(data.data, body, sizeof body));
    discard(data.data);
    CHECK(vn2_ext_queue_close(handle) == VN2_QUEUE_CLOSE_CLOSED);
    CHECK(close(pair[1]) == 0 && !live);
    puts("withdrawal, sixteen reads, EOF and eight refusals");
    return 0;
}
