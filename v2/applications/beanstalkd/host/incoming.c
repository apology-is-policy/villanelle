#include "../../settings/host/loopback/signals.h"
#include "connection.h"
#include "listener.h"
#include "module.h"

#include <errno.h>
#include <sys/socket.h>
#include <unistd.h>

void vn2_start_queue_accept(struct vn2_wait_queue_accept *r) {
    r->host_state = queue_admission((void *)*r->in_socket);
}

void vn2_withdraw_queue_accept(struct vn2_wait_queue_accept *r) {
    if (r->host_state)
        queue_dismiss(r->host_state);
    r->host_state = NULL;
}

/* The process has no room for another peer. The pending one waits. */
static int exhausted(int error) {
    return error == EMFILE || error == ENFILE || error == ENOBUFS || error == ENOMEM;
}

/* Nothing is pending, or the error is of the pending peer alone and
 * removes it from the backlog. Linux gives the network errors of the
 * new socket as errors of the accept (accept(2)). */
static int passing(int error) {
    switch (error) {
    case EAGAIN:
#if EWOULDBLOCK != EAGAIN
    case EWOULDBLOCK:
#endif
    case EINTR:
    case ECONNABORTED:
    case ENETDOWN:
    case EPROTO:
    case ENOPROTOOPT:
    case EHOSTDOWN:
#ifdef ENONET
    case ENONET:
#endif
    case EHOSTUNREACH:
    case EOPNOTSUPP:
    case ENETUNREACH:
    case EPERM:
        return 1;
    }
    return 0;
}

/* Darwin closes the pending peer where its accept finds no descriptor,
 * and Linux leaves it in the backlog. Ask for a descriptor first, so
 * that a peer waits on both until the process has room for it. */
static int take_peer(int socket) {
    int room = dup(socket);
    if (room < 0)
        return -1;
    close(room);
    return accept(socket, NULL, NULL);
}

/* Only an error of the listener itself is a failure. A peer that
 * cannot be adopted is closed, and the accept waits for the next. */
int32_t vn2_complete_queue_accept(struct vn2_wait_queue_accept *r) {
    void *listener = (void *)*r->in_socket;
    int started = r->host_state != NULL;
    vn2_withdraw_queue_accept(r);
    if (loopback_signals_cancelled())
        return VN2_QUEUE_ACCEPT_CANCELLED;
    if (!started)
        return VN2_QUEUE_ACCEPT_FAILED;
    int fd = take_peer(queue_incoming(listener));
    int error = errno;
    queue_rouse(listener, fd >= 0);
    if (fd < 0) {
        if (error == EINTR && loopback_signals_cancelled())
            return VN2_QUEUE_ACCEPT_CANCELLED;
        if (exhausted(error))
            return queue_rest(listener, error) ? VN2_QUEUE_ACCEPT_RETRY : VN2_QUEUE_ACCEPT_FAILED;
        return passing(error) ? VN2_QUEUE_ACCEPT_RETRY : VN2_QUEUE_ACCEPT_FAILED;
    }
    void *connection = queue_admit(fd);
    if (!connection)
        return VN2_QUEUE_ACCEPT_RETRY;
    *r->out_0_accepted_0 = connection;
    return VN2_QUEUE_ACCEPT_ACCEPTED;
}
