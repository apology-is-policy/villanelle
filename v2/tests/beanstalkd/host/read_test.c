#include "connection.h"
#include "expect.h"
#include "module.h"

#include <errno.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <unistd.h>

static int live, refuse, error, calls, filled;
static size_t asked, offered;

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

static ssize_t receive(int fd, void *data, size_t size, int flags) {
    calls++;
    offered = size;
    if (error) {
        errno = error;
        error = 0;
        return -1;
    }
    /* A peer with more to send than any window holds. */
    if (filled) {
        memset(data, 'x', size);
        return (ssize_t)size;
    }
    return recv(fd, data, size, flags);
}

#define recv receive
#define malloc allocate
#define free discard
#include "read.c"
#undef recv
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

/* One read of `size` bytes that asks for a window of `room`. The least
 * window is shared, and its chunk holds no more than the bytes. */
static void window(struct vn2_wait_queue_read *r, size_t room, size_t size) {
    vn2_vec *data = r->out_0_received_0;
    vn2_start_queue_read(r);
    CHECK(vn2_complete_queue_read(r) == VN2_QUEUE_READ_RECEIVED);
    CHECK(offered == room && data->len == size);
    CHECK(asked == (room > QUEUE_WINDOW ? room : size) && data->cap == asked);
    discard(data->data);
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
    /* A large window needs its storage before the bytes are taken. */
    refuse = 1;
    ((struct queue_connection *)handle)->window = 4 * QUEUE_WINDOW;
    r.in_available = 4 * QUEUE_WINDOW;
    rejected(&r, VN2_QUEUE_READ_FAILED, 0);
    r.in_available = 3;
    ((struct queue_connection *)handle)->window = QUEUE_WINDOW;
    refuse = 0;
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

    /* The window grows while the peer fills it, and only as far as the
     * request allows. */
    filled = 1;
    window(&r, 3, 3);
    /* Without storage for the bytes that have come the read has failed. */
    refuse = 1;
    rejected(&r, VN2_QUEUE_READ_FAILED, 1);
    refuse = 0;
    r.in_available = 1073742050;
    window(&r, 16384, 16384);
    window(&r, 65536, 65536);
    r.in_available = 100000;
    window(&r, 100000, 100000);
    r.in_available = 1073742050;
    window(&r, 16384, 16384);
    window(&r, 65536, 65536);
    window(&r, 262144, 262144);
    window(&r, 262144, 262144);
    filled = 0;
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
    struct queue_connection broken = {.window = QUEUE_WINDOW};
    queue_socket_open(&broken.socket, -1);
    link = &broken;
    rejected(&r, VN2_QUEUE_READ_FAILED, 0);
    CHECK(!broken.socket.bytes.waiting);
    CHECK(vn2_ext_queue_close(handle) == VN2_QUEUE_CLOSE_CLOSED);
    CHECK(close(pair[1]) == 0);
    puts("withdrawal, ten reads, EOF and nine refusals");
    return 0;
}
