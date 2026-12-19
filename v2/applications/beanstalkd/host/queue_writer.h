#ifndef BEANSTALKD_QUEUE_WRITER_H
#define BEANSTALKD_QUEUE_WRITER_H

#include <stdint.h>

struct writer {
    int fd;
    uint32_t limit;
    uint32_t used;  /* end of the last complete record */
    int failed;
};

#endif
