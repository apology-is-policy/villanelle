#ifndef BEANSTALKD_CONNECTION_H
#define BEANSTALKD_CONNECTION_H

/* Take ownership even on failure. The caller supplies one connected stream
 * socket with no other owner. On success the result is a queue_connection.
 * Pass it to Rails by value or release it through the generated interface. */
void *queue_adopt(int fd);

/* Borrow the descriptor only while the resource is live. */
int queue_fd(const void *connection);

#endif
