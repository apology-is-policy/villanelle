#ifndef BEANSTALKD_EVENTS_H
#define BEANSTALKD_EVENTS_H

#include <stddef.h>
#include <stdint.h>

/* One pending operation of the scheduler, which holds its address as the
 * host state (wait.c). The ready ones form a ring in the order in which
 * they became ready. A timer has no socket. */
struct queue_socket;
struct queue_event {
    struct queue_event *before, *after;
    struct queue_socket *socket;
    int waiting;
    /* Where set, a ready operation is tried before it is selected. Zero
     * says that it has to wait for the socket after all. */
    int (*attempt)(struct queue_event *);
};

/* How much of its input a socket is watched for: its end alone, or the
 * bytes too. */
enum { QUEUE_NOTHING, QUEUE_END, QUEUE_BYTES };

/* A descriptor and the three operations that can wait for it. What the
 * system reports of it is changed only where an operation needs more, or
 * after a report that no operation waited for. */
struct queue_socket {
    int fd;
    int known, input, output, ended;
    struct queue_event bytes, end, room;
};

static inline void queue_socket_open(struct queue_socket *s, int fd) {
    *s = (struct queue_socket){.fd = fd};
    s->bytes.socket = s->end.socket = s->room.socket = s;
}

/* Begin to wait: for a byte or the end of the input, for the end alone,
 * or for room to write. Null if the system refuses to watch the socket.
 * A write is ready at once, and queue_await_room makes it wait. */
struct queue_event *queue_expect_bytes(struct queue_socket *socket);
struct queue_event *queue_expect_end(struct queue_socket *socket);
struct queue_event *queue_expect_room(struct queue_socket *socket,
                                      int (*attempt)(struct queue_event *));
int queue_await_room(struct queue_socket *socket);

/* The operation is complete or withdrawn. */
void queue_settle(struct queue_event *event);

/* The first ready operation, and the one after another. Null at the end. */
struct queue_event *queue_ready(const struct queue_event *after);
void queue_unready(struct queue_event *event);

/* A timer that an operation waits for. `observed` is the time that ended
 * it, or negative. */
struct queue_alarm {
    struct queue_event event;
    int64_t deadline;
    int64_t observed;
    size_t slot;
};

/* The set timers are in one heap, the first deadline on top. Setting one
 * fails without memory. */
int queue_alarm_set(struct queue_alarm *timer);
void queue_alarm_drop(struct queue_alarm *timer);
struct queue_alarm *queue_alarm_first(void);

/* Wait for reports, no longer than the given time in milliseconds unless
 * it is negative. An interruption is not a failure. */
int queue_collect(int timeout);

#endif
