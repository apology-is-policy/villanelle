#include "alarm.h"
#include "descriptor.h"
#include "listener.h"
#include "module.h"
#include "queue_clock.h"

#include <netinet/in.h>
#include <poll.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <unistd.h>

#define QUEUE_REST INT64_C(100000000)

/* The deadline is zero unless the listener rests. */
struct listener {
    struct pollfd incoming;
    struct queue_alarm rest;
    int reported;
};

int32_t vn2_ext_queue_listen(uint16_t port, void **out, uint16_t *bound) {
    int fd = socket(AF_INET, SOCK_STREAM, 0);
    if (fd < 0)
        return VN2_QUEUE_LISTEN_FAILED;
    struct sockaddr_in addr = {0};
    addr.sin_family = AF_INET;
    addr.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
    addr.sin_port = htons(port);
    socklen_t len = sizeof addr;
    int reuse = 1;
    if (queue_prepare_fd(fd) < 0 ||
        setsockopt(fd, SOL_SOCKET, SO_REUSEADDR, &reuse, sizeof reuse) < 0 ||
        bind(fd, (struct sockaddr *)&addr, sizeof addr) < 0 ||
        listen(fd, SOMAXCONN) < 0 ||
        getsockname(fd, (struct sockaddr *)&addr, &len) < 0)
        goto failed;
    struct listener *link = malloc(sizeof *link);
    if (!link)
        goto failed;
    *link = (struct listener){{fd, POLLIN, 0}, {{-1, 0, 0}, 0, -1}, 0};
    *out = link;
    *bound = ntohs(addr.sin_port);
    return VN2_QUEUE_LISTEN_LISTENING;
failed:
    close(fd);
    return VN2_QUEUE_LISTEN_FAILED;
}

const struct pollfd *queue_incoming(const void *listener) {
    const struct listener *link = listener;
    return &link->incoming;
}

const struct pollfd *queue_admission(void *listener) {
    struct listener *link = listener;
    if (!link->rest.deadline)
        return &link->incoming;
    /* The wall clock can be set back. Never rest longer than intended. */
    int64_t now = queue_wall_time();
    if (now >= 0 && link->rest.deadline - now > QUEUE_REST)
        link->rest.deadline = now + QUEUE_REST;
    return &link->rest.interest;
}

int queue_rest(void *listener, int error) {
    struct listener *link = listener;
    int64_t now = queue_wall_time();
    if (now < 0 || now > INT64_MAX - QUEUE_REST)
        return 0;
    link->rest.deadline = now + QUEUE_REST;
    if (!link->reported) {
        fprintf(stderr, "accept paused: %s\n", strerror(error));
        link->reported = 1;
    }
    return 1;
}

void queue_rouse(void *listener, int admitted) {
    struct listener *link = listener;
    link->rest.deadline = 0;
    if (admitted)
        link->reported = 0;
}

int32_t vn2_ext_queue_unlisten(void *listener) {
    int fd = queue_incoming(listener)->fd;
    free(listener);
    return close(fd) == 0 ? VN2_QUEUE_UNLISTEN_CLOSED : VN2_QUEUE_UNLISTEN_FAILED;
}

void vn2_release_queue_listener(void *listener) {
    (void)vn2_ext_queue_unlisten(listener);
}
