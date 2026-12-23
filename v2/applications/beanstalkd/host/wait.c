#include "../../settings/host/loopback/signals.h"
#include "alarm.h"
#include "events.h"
#include "module.h"
#include "queue_clock.h"

/* The deadline is strictly in the future. Round up a fraction of a
 * millisecond and revisit even distant deadlines at least once an
 * hour, the cap used by the original server. */
static int timeout_ms(int64_t remaining) {
    if (remaining >= INT64_C(3600000000000))
        return 3600000;
    return (int)((remaining + 999999) / 1000000);
}

/* The place of a state among those offered, or their count. */
static uint64_t place(void *const *states, uint64_t count, const void *state) {
    uint64_t i = 0;
    while (i < count && states[i] != state)
        i++;
    return i;
}

/* The first timer of this run. The first of all belongs to another one
 * where a control has started a run of its own while others wait. */
static struct queue_alarm *first_timer(void *const *states, uint64_t count) {
    struct queue_alarm *first = queue_alarm_first();
    if (!first || place(states, count, first) < count)
        return first;
    first = NULL;
    for (uint64_t i = 0; i < count; i++) {
        const struct queue_event *event = states[i];
        struct queue_alarm *timer = states[i];
        if (!event->socket && (!first || timer->deadline < first->deadline))
            first = timer;
    }
    return first;
}

/* The first ready operation of this run that need not wait after all. */
static uint64_t take_ready(void *const *states, uint64_t count) {
    for (struct queue_event *e = queue_ready(NULL), *next; e; e = next) {
        next = queue_ready(e);
        uint64_t at = place(states, count, e);
        if (at == count)
            continue;
        queue_unready(e);
        if (!e->attempt || e->attempt(e))
            return at;
    }
    return count;
}

/* The scheduler offers a nonempty array. A null state has failed before
 * it could wait, and goes first. A stop completes the first operation as
 * cancelled. Then come a timer that is due and the sockets in the order
 * of their reports. If the system cannot wait, the first operation is
 * completed without blocking. */
uint64_t vn2_pick_waiting(void *const *states, uint64_t count) {
    uint64_t selected = place(states, count, NULL);
    if (selected < count)
        return selected;
    struct queue_alarm *timer = first_timer(states, count);
    while (!loopback_signals_cancelled()) {
        int timeout = -1;
        if (timer) {
            /* The wall time can move backwards. */
            int64_t now = queue_wall_time();
            if (now < 0 || now >= timer->deadline) {
                timer->observed = now;
                return place(states, count, timer);
            }
            timeout = timeout_ms(timer->deadline - now);
        }
        selected = take_ready(states, count);
        if (selected < count)
            return selected;
        if (queue_collect(timeout) < 0)
            break;
    }
    return 0;
}
