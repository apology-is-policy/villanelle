#include "../../settings/host/loopback/signals.h"
#include "connection.h"
#include "module.h"

#include <errno.h>
#include <poll.h>
#include <stdlib.h>
#include <sys/socket.h>

/* Register interest only. Even a ready read can lose an await first. */
void vn2_start_queue_read(struct vn2_wait_queue_read *r) {
    r->host_state = r->in_available ? queue_readable((void *)*r->in_connection) : NULL;
}

void vn2_withdraw_queue_read(struct vn2_wait_queue_read *r) {
    r->host_state = NULL;
}

int32_t vn2_complete_queue_read(struct vn2_wait_queue_read *r) {
    const struct pollfd *interest = r->host_state;
    r->host_state = NULL;
    if (loopback_signals_cancelled())
        return VN2_QUEUE_READ_CANCELLED;
    if (!interest)
        return VN2_QUEUE_READ_FAILED;

    /* The configured job limit can exceed a gigabyte. Make room only as
     * the bytes arrive: four times as much after a read that filled the
     * window, up to a quarter of a megabyte, and the least after any other. */
    size_t *window = queue_window((void *)*r->in_connection);
    size_t room = r->in_available < *window ? r->in_available : *window;
    void *data = malloc(room);
    if (!data)
        return VN2_QUEUE_READ_FAILED;
    ssize_t n;
    for (;;) {
        n = recv(interest->fd, data, room, 0);
        if (n >= 0 || errno != EINTR)
            break;
        if (loopback_signals_cancelled()) {
            free(data);
            return VN2_QUEUE_READ_CANCELLED;
        }
    }
    if (n > 0) {
        if ((size_t)n < *window)
            *window = QUEUE_WINDOW;
        else if (*window < 16 * QUEUE_WINDOW)
            *window *= 4;
        *r->out_0_received_0 = (vn2_vec){data, n, room};
        return VN2_QUEUE_READ_RECEIVED;
    }
    int error = errno;
    free(data);
    if (!n || error == ECONNRESET || error == ENOTCONN || error == ECONNABORTED)
        return VN2_QUEUE_READ_DISCONNECTED;
    return VN2_QUEUE_READ_FAILED;
}
