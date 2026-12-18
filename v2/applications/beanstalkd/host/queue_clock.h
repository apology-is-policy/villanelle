#ifndef BEANSTALKD_QUEUE_CLOCK_H
#define BEANSTALKD_QUEUE_CLOCK_H

#include <stddef.h>
#include <stdint.h>
#include <sys/time.h>

/* Deadlines in the job log must survive restarts. Keep the epoch and
 * precision of upstream nanoseconds(). A negative result means failure. */
static inline int64_t queue_wall_time(void) {
    struct timeval t;
    if (gettimeofday(&t, NULL) != 0 || t.tv_usec < 0 || t.tv_usec >= 1000000)
        return -1;
    int64_t ns = (int64_t)t.tv_usec * 1000;
    /* Casting also rules out seconds before the epoch. */
    if ((uint64_t)t.tv_sec > (uint64_t)(INT64_MAX - ns) / 1000000000)
        return -1;
    return (int64_t)t.tv_sec * 1000000000 + ns;
}

#endif
