#ifndef BEANSTALKD_DESCRIPTOR_H
#define BEANSTALKD_DESCRIPTOR_H

#include <fcntl.h>

static inline int queue_prepare_fd(int fd) {
    int descriptor = fcntl(fd, F_GETFD);
    if (descriptor < 0 || fcntl(fd, F_SETFD, descriptor | FD_CLOEXEC) < 0)
        return -1;
    int flags = fcntl(fd, F_GETFL);
    if (flags < 0 || fcntl(fd, F_SETFL, flags | O_NONBLOCK) < 0)
        return -1;
    return 0;
}

#endif
