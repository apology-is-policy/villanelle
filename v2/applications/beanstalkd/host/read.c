#include "../../settings/host/loopback/signals.h"
#include "connection.h"
#include "module.h"

#include <errno.h>
#include <stdlib.h>
#include <string.h>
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
static unsigned char shared[QUEUE_WINDOW];

int32_t vn2_complete_queue_read(struct vn2_wait_queue_read *r) {
    int started = r->host_state != NULL;
    vn2_withdraw_queue_read(r);
    if (loopback_signals_cancelled())
        return VN2_QUEUE_READ_CANCELLED;
    if (!started)
        return VN2_QUEUE_READ_FAILED;

    /* The configured job limit can exceed a gigabyte. Make room only as
     * the bytes arrive: four times as much after a read that filled the
     * window, up to a quarter of a megabyte, and the least after any other. */
    struct queue_connection *link = (void *)*r->in_connection;
    size_t *window = &link->window;
    size_t room = r->in_available < *window ? r->in_available : *window;
    int large = room > sizeof shared;
    void *data = large ? malloc(room) : shared;
    if (!data)
        return VN2_QUEUE_READ_FAILED;
    ssize_t n;
    for (;;) {
        n = recv(link->socket.fd, data, room, 0);
        if (n >= 0 || errno != EINTR)
            break;
        if (loopback_signals_cancelled()) {
            if (large)
                free(data);
            return VN2_QUEUE_READ_CANCELLED;
        }
    }
    if (n > 0) {
        if ((size_t)n < *window)
            *window = QUEUE_WINDOW;
        else if (*window < 16 * QUEUE_WINDOW)
            *window *= 4;
        if (!large) {
            room = (size_t)n;
            data = malloc(room);
            if (!data)
                return VN2_QUEUE_READ_FAILED;
            memcpy(data, shared, room);
        }
        *r->out_0_received_0 = (vn2_vec){data, n, room};
        return VN2_QUEUE_READ_RECEIVED;
    }
    int error = errno;
    if (large)
        free(data);
    if (!n || error == ECONNRESET || error == ENOTCONN || error == ECONNABORTED)
        return VN2_QUEUE_READ_DISCONNECTED;
    return VN2_QUEUE_READ_FAILED;
}
