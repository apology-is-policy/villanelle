#ifndef BEANSTALKD_LISTENER_H
#define BEANSTALKD_LISTENER_H

/* The descriptor, valid while the caller borrows the listener. */
int queue_incoming(const void *listener);

/* What an accept that starts now waits for: the socket, or the end of a
 * rest, which is a timer (alarm.h). Null if neither can be waited for.
 * Dismiss it when the accept is complete or withdrawn. */
struct queue_event;
struct queue_event *queue_admission(void *listener);
void queue_dismiss(struct queue_event *admission);

/* The process has no descriptor or memory for the pending peer. The
 * peer stays in the backlog and keeps the socket readable, so rest
 * for a tenth of a second instead of polling it. The first rest
 * after an admitted peer is reported on the standard error stream.
 * Returns zero if the clock gives no deadline. */
int queue_rest(void *listener, int error);

/* An accept is about to be tried again. An admitted peer also ends
 * the episode that was reported. */
void queue_rouse(void *listener, int admitted);

#endif
