#include "descriptor.h"
#include "listener.h"
#include "module.h"

#include <netinet/in.h>
#include <poll.h>
#include <stdlib.h>
#include <sys/socket.h>
#include <unistd.h>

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
    struct pollfd *interest = malloc(sizeof *interest);
    if (!interest)
        goto failed;
    *interest = (struct pollfd){fd, POLLIN, 0};
    *out = interest;
    *bound = ntohs(addr.sin_port);
    return VN2_QUEUE_LISTEN_LISTENING;
failed:
    close(fd);
    return VN2_QUEUE_LISTEN_FAILED;
}

const struct pollfd *queue_incoming(const void *listener) {
    return listener;
}

int32_t vn2_ext_queue_unlisten(void *listener) {
    int fd = queue_incoming(listener)->fd;
    free(listener);
    return close(fd) == 0 ? VN2_QUEUE_UNLISTEN_CLOSED : VN2_QUEUE_UNLISTEN_FAILED;
}

void vn2_release_queue_listener(void *listener) {
    (void)vn2_ext_queue_unlisten(listener);
}
