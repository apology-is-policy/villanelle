#ifndef BEANSTALKD_CONNECTION_H
#define BEANSTALKD_CONNECTION_H

#include <stddef.h>

/* Take ownership even on failure. The caller supplies one connected stream
 * socket with no other owner. On success the result is a queue_connection.
 * Pass it to Rails by value or release it through the generated interface. */
void *queue_adopt(int fd);

/* The same for a socket that accept(2) has just given. Its peer can have
 * left since, and what it sent before is still to be read. */
void *queue_admit(int fd);

/* Borrow the descriptor only while the resource is live. */
int queue_fd(const void *connection);

/* What a read or a write that starts now waits for. The pointer remains
 * valid for the duration of a shared borrow of the connection. The wait
 * keeps the last answer of poll there (wait.c), and both functions forget
 * the one that an earlier operation left. */
struct pollfd;
struct pollfd *queue_readable(void *connection);
struct pollfd *queue_writable(void *connection);

/* How many bytes the next read makes room for (read.c). */
enum { QUEUE_WINDOW = 16384 };
size_t *queue_window(void *connection);

#endif
