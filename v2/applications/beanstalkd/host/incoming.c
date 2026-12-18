#include "connection.h"
#include "listener.h"
#include "module.h"

#include <errno.h>
#include <poll.h>
#include <sys/socket.h>

void vn2_start_queue_accept(struct vn2_wait_queue_accept *r) {
    r->host_state = (void *)queue_incoming(*r->in_socket);
}

void vn2_withdraw_queue_accept(struct vn2_wait_queue_accept *r) {
    r->host_state = NULL;
}

int32_t vn2_complete_queue_accept(struct vn2_wait_queue_accept *r) {
    const struct pollfd *interest = r->host_state;
    r->host_state = NULL;
    int fd = accept(interest->fd, NULL, NULL);
    if (fd < 0) {
        if (errno == EAGAIN || errno == EWOULDBLOCK || errno == ECONNABORTED || errno == EINTR)
            return VN2_QUEUE_ACCEPT_RETRY;
        return VN2_QUEUE_ACCEPT_FAILED;
    }
    void *connection = queue_adopt(fd);
    if (!connection)
        return VN2_QUEUE_ACCEPT_FAILED;
    *r->out_0_accepted_0 = connection;
    return VN2_QUEUE_ACCEPT_ACCEPTED;
}
