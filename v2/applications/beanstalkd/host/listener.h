#ifndef BEANSTALKD_LISTENER_H
#define BEANSTALKD_LISTENER_H

/* Valid while the caller borrows the listener. */
struct pollfd;
const struct pollfd *queue_incoming(const void *listener);

#endif
