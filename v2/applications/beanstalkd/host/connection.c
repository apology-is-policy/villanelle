#include "connection.h"
#include "descriptor.h"
#include "module.h"

#include <stdlib.h>
#include <sys/socket.h>
#include <unistd.h>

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
        struct queue_connection *link = malloc(sizeof *link);
        if (link) {
            *link = (struct queue_connection){.window = QUEUE_WINDOW};
            queue_socket_open(&link->socket, fd);
            return link;
        }
    }
    close(fd);
    return NULL;
}

int queue_fd(const void *connection) {
    const struct queue_connection *link = connection;
    return link->socket.fd;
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
