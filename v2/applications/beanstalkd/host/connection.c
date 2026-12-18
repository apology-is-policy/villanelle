#include "connection.h"
#include "module.h"

#include <fcntl.h>
#include <poll.h>
#include <stdlib.h>
#include <sys/socket.h>
#include <unistd.h>

struct connection {
    struct pollfd readable, writable;
};

static int prepare(int fd) {
    int kind;
    socklen_t len = sizeof kind;
    if (getsockopt(fd, SOL_SOCKET, SO_TYPE, &kind, &len) < 0 || kind != SOCK_STREAM)
        return -1;
    struct sockaddr_storage peer;
    len = sizeof peer;
    if (getpeername(fd, (struct sockaddr *)&peer, &len) < 0)
        return -1;

    int descriptor = fcntl(fd, F_GETFD);
    if (descriptor < 0 || fcntl(fd, F_SETFD, descriptor | FD_CLOEXEC) < 0)
        return -1;
    int flags = fcntl(fd, F_GETFL);
    if (flags < 0 || fcntl(fd, F_SETFL, flags | O_NONBLOCK) < 0)
        return -1;
#ifdef SO_NOSIGPIPE
    int on = 1;
    if (setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &on, sizeof on) < 0)
        return -1;
#endif
    return 0;
}

void *queue_adopt(int fd) {
    if (fd < 0)
        return NULL;
    if (prepare(fd) == 0) {
        struct connection *link = malloc(sizeof *link);
        if (link) {
            link->readable = (struct pollfd){fd, POLLIN, 0};
            link->writable = (struct pollfd){fd, POLLOUT, 0};
            return link;
        }
    }
    close(fd);
    return NULL;
}

int queue_fd(const void *connection) {
    const struct connection *link = connection;
    return link->readable.fd;
}

const struct pollfd *queue_readable(const void *connection) {
    const struct connection *link = connection;
    return &link->readable;
}

const struct pollfd *queue_writable(const void *connection) {
    const struct connection *link = connection;
    return &link->writable;
}

int32_t vn2_ext_queue_close(void *connection) {
    int fd = queue_fd(connection);
    free(connection);
    /* A failed close can have released the descriptor number already. */
    return close(fd) == 0 ? VN2_QUEUE_CLOSE_CLOSED : VN2_QUEUE_CLOSE_FAILED;
}

void vn2_release_queue_connection(void *connection) {
    (void)vn2_ext_queue_close(connection);
}
