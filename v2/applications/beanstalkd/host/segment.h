#ifndef BEANSTALKD_SEGMENT_H
#define BEANSTALKD_SEGMENT_H

#include <inttypes.h>
#include <stdio.h>

/* "binlog." plus at most ten decimal digits and the terminator. */
enum { QUEUE_SEGMENT_PATH = 18 };

static inline int queue_segment_name(char path[QUEUE_SEGMENT_PATH], uint32_t number) {
    if (number > INT32_MAX)
        return -1;
    int n = snprintf(path, QUEUE_SEGMENT_PATH, "binlog.%" PRIu32, number);
    return n > 0 && n < QUEUE_SEGMENT_PATH ? 0 : -1;
}

#endif
