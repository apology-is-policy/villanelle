#include "../../settings/host/loopback/signals.h"
#include "connection.h"
#include "module.h"

#include <errno.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/socket.h>

/* Register interest only. Even a ready read can lose an await first. */
void vn2_start_queue_read(struct vn2_wait_queue_read *r) {
    struct queue_connection *link = (void *)*r->in_connection;
    r->host_state = r->in_available ? queue_expect_bytes(&link->socket) : NULL;
}

void vn2_withdraw_queue_read(struct vn2_wait_queue_read *r) {
    if (r->host_state)
        queue_settle(r->host_state);
    r->host_state = NULL;
}

/* A connection keeps the chunk of its last command until the next one
 * comes. Read into this buffer first, and give it only what has come. */
static unsigned char shared[16384];
/* The most that one read gives. The configured job limit can exceed a
 * gigabyte, so room is made only for bytes that have arrived. */
enum { MOST = 262144 };

static ssize_t take(int fd, void *data, size_t room) {
    ssize_t n;
    do
        n = recv(fd, data, room, 0);
    while (n < 0 && errno == EINTR && !loopback_signals_cancelled());
    return n;
}

int32_t vn2_complete_queue_read(struct vn2_wait_queue_read *r) {
    int started = r->host_state != NULL;
    vn2_withdraw_queue_read(r);
    if (loopback_signals_cancelled())
        return VN2_QUEUE_READ_CANCELLED;
    if (!started)
        return VN2_QUEUE_READ_FAILED;

    struct queue_connection *link = (void *)*r->in_connection;
    int fd = link->socket.fd;
    size_t most = r->in_available < MOST ? r->in_available : MOST;
    ssize_t n = take(fd, shared, most < sizeof shared ? most : sizeof shared);
    if (n <= 0) {
        int error = errno;
        if (n < 0 && error == EINTR)
            return VN2_QUEUE_READ_CANCELLED;
        if (!n || error == ECONNRESET || error == ENOTCONN || error == ECONNABORTED)
            return VN2_QUEUE_READ_DISCONNECTED;
        return VN2_QUEUE_READ_FAILED;
    }

    /* A full buffer leaves more to read. The rest goes where the chunk
     * keeps it, so a long body is one chunk and is copied no further. */
    size_t size = (size_t)n, rest = 0;
    int waiting;
    if (size == sizeof shared && size < most && !ioctl(fd, FIONREAD, &waiting) && waiting > 0)
        rest = (size_t)waiting < most - size ? (size_t)waiting : most - size;
    size_t room = size + rest;
    unsigned char *data = malloc(room);
    if (!data)
        return VN2_QUEUE_READ_FAILED;
    memcpy(data, shared, size);
    /* What came first is given whatever this read says. The next one
     * reports the end of the input or an error. */
    if (rest && (n = take(fd, data + size, rest)) > 0)
        size += (size_t)n;
    *r->out_0_received_0 = (vn2_vec){data, size, room};
    return VN2_QUEUE_READ_RECEIVED;
}
