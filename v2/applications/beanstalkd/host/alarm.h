#ifndef BEANSTALKD_ALARM_H
#define BEANSTALKD_ALARM_H

#include <poll.h>
#include <stdint.h>

/* Every non-null state begins with a poll interest. Only a timer
 * has a negative descriptor. poll ignores these entries, so the
 * indices it returns still refer to the caller's original array. */
struct queue_alarm {
    struct pollfd interest;
    int64_t deadline;
    int64_t observed;
};

#endif
