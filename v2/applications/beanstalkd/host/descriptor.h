#ifndef BEANSTALKD_DESCRIPTOR_H
#define BEANSTALKD_DESCRIPTOR_H

#include <errno.h>
#include <fcntl.h>
#include <sys/socket.h>

static inline int queue_prepare_fd(int fd) {
    int descriptor = fcntl(fd, F_GETFD);
    if (descriptor < 0 || fcntl(fd, F_SETFD, descriptor | FD_CLOEXEC) < 0)
        return -1;
    int flags = fcntl(fd, F_GETFL);
    if (flags < 0 || fcntl(fd, F_SETFL, flags | O_NONBLOCK) < 0)
        return -1;
    return 0;
}

/* Darwin raises SIGPIPE at a write to a peer that has left, unless the
 * socket declines it. A socket that is shut in both directions takes no
 * option there, but an accepted one has those of its listener. */
static inline int queue_decline_sigpipe(int fd) {
#ifdef SO_NOSIGPIPE
    int on = 1;
    if (setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &on, sizeof on) == 0)
        return 0;
    if (errno != EINVAL)
        return -1;
    socklen_t len = sizeof on;
    on = 0;
    return getsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &on, &len) == 0 && on ? 0 : -1;
#else
    (void)fd;
    return 0;
#endif
}

#endif
