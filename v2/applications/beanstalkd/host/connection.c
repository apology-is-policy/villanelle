#include "connection.h"
#include "descriptor.h"
#include "module.h"

#include <poll.h>
#include <stdlib.h>
#include <sys/socket.h>
#include <unistd.h>

struct connection {
    struct pollfd readable, writable;
    size_t window;
};

static int prepare(int fd) {
    int kind;
    socklen_t len = sizeof kind;
    if (getsockopt(fd, SOL_SOCKET, SO_TYPE, &kind, &len) < 0 || kind != SOCK_STREAM)
        return -1;
    return queue_prepare_fd(fd) < 0 || queue_decline_sigpipe(fd) < 0 ? -1 : 0;
}

void *queue_adopt(int fd) {
    struct sockaddr_storage peer;
    socklen_t len = sizeof peer;
    if (fd >= 0 && getpeername(fd, (struct sockaddr *)&peer, &len) < 0) {
        close(fd);
        return NULL;
    }
    return queue_admit(fd);
}

void *queue_admit(int fd) {
    if (fd < 0)
        return NULL;
    if (prepare(fd) == 0) {
        struct connection *link = malloc(sizeof *link);
        if (link) {
            link->readable = (struct pollfd){fd, POLLIN, 0};
            link->writable = (struct pollfd){fd, POLLOUT, 0};
            link->window = QUEUE_WINDOW;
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

struct pollfd *queue_readable(void *connection) {
    struct connection *link = connection;
    link->readable.revents = 0;
    return &link->readable;
}

struct pollfd *queue_writable(void *connection) {
    struct connection *link = connection;
    link->writable.revents = 0;
    return &link->writable;
}

size_t *queue_window(void *connection) {
    struct connection *link = connection;
    return &link->window;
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
