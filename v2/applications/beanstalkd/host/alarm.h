#ifndef BEANSTALKD_ALARM_H
#define BEANSTALKD_ALARM_H

#include "events.h"

#include <stddef.h>
#include <stdint.h>

/* A timer that an operation waits for. It has no socket, and `observed`
 * is the time that ended it, or negative. */
struct queue_alarm {
    struct queue_event event;
    int64_t deadline;
    int64_t observed;
    size_t slot;
};

/* Every set timer is in one heap, the first deadline on top. Setting one
 * fails without memory. */
int queue_alarm_set(struct queue_alarm *timer);
void queue_alarm_drop(struct queue_alarm *timer);
struct queue_alarm *queue_alarm_first(void);

#endif
