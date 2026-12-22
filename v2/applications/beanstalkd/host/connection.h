#ifndef BEANSTALKD_CONNECTION_H
#define BEANSTALKD_CONNECTION_H

/* Take ownership even on failure. The caller supplies one connected stream
 * socket with no other owner. On success the result is a queue_connection.
 * Pass it to Rails by value or release it through the generated interface. */
void *queue_adopt(int fd);

/* The same for a socket that accept(2) has just given. Its peer can have
 * left since, and what it sent before is still to be read. */
void *queue_admit(int fd);

/* Borrow the descriptor only while the resource is live. */
int queue_fd(const void *connection);

/* The host copies this interest before polling. The pointer remains
 * valid for the duration of a shared borrow of the connection. */
struct pollfd;
const struct pollfd *queue_readable(const void *connection);
const struct pollfd *queue_writable(const void *connection);

#endif
