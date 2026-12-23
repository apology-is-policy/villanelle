#ifndef BEANSTALKD_CONNECTION_H
#define BEANSTALKD_CONNECTION_H

#include "events.h"

#include <stddef.h>
#include <sys/types.h>

/* Take ownership even on failure. The caller supplies one connected stream
 * socket with no other owner. On success the result is a queue_connection.
 * Pass it to Rails by value or release it through the generated interface. */
void *queue_adopt(int fd);

/* The same for a socket that accept(2) has just given. Its peer can have
 * left since, and what it sent before is still to be read. */
void *queue_admit(int fd);

/* Borrow the descriptor only while the resource is live. */
int queue_fd(const void *connection);

/* The part that the hosts of its operations keep. It stays in place for
 * the duration of a shared borrow of the connection. */
struct vn2_wait_queue_write;
struct queue_connection {
    struct queue_socket socket;
    /* How many bytes the next read makes room for (read.c). */
    size_t window;
    /* The pending write, and what the system said to it (write.c). */
    const struct vn2_wait_queue_write *writing;
    int tried, error;
    ssize_t sent;
};
enum { QUEUE_WINDOW = 16384 };

#endif
