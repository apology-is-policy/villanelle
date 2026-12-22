#ifndef QUEUE_PUT_HISTORY_H
#define QUEUE_PUT_HISTORY_H

#include "expect.h"
#include "history_bytes.h"
#include "module.h"

#include <errno.h>
#include <unistd.h>

static int stop, attempts;

static ssize_t replace_guard(int fd, const void *buf, size_t count, off_t at) {
    CHECK(count == 1);
    ++attempts;
    if (stop) {
        errno = EIO;
        return -1;
    }
    return pwrite(fd, buf, count, at);
}

#define pwrite replace_guard
#include "append.c"
#undef pwrite

/* ID one through jobs in the same tube. All become ready at once. */
static size_t old_jobs(unsigned char *data, unsigned jobs) {
    size_t size = 4;
    for (unsigned i = 0; i < jobs; ++i) {
        size_t used = history_entry(data + size, 0, 0);
        data[size + 8] = i + 1;
        size += used;
    }
    return size;
}

#endif
