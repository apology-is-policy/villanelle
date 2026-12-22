#ifndef QUEUE_HELD_HISTORY_H
#define QUEUE_HELD_HISTORY_H

#include "expect.h"
#include "module.h"
#include "queue_directory.h"

#include <errno.h>
#include <fcntl.h>
#include <string.h>
#include <unistd.h>

static const unsigned char old[] = {7, 0, 0, 0, 99};
static unsigned stop, attempts;

static ssize_t guard(int fd, const void *buf, size_t count, off_t at) {
    CHECK(count == 1);
    if (++attempts == stop) {
        errno = EIO;
        return -1;
    }
    return pwrite(fd, buf, count, at);
}

#define pwrite guard
#include "append.c"
#undef pwrite

static int logged(unsigned action) {
    return action == 1 || action == 3 || action == 6;
}

static void change_job(unsigned limit, unsigned action, unsigned failure, int occupied) {
    uint8_t stranger, answer, retry, remove_tag, problem, live;
    uint64_t writes, deletes;
    int64_t first, next;
    uint32_t current, number;
    __typeof__(((vn2_vec *)0)->len) claims, errors, closes;
    stop = failure;
    attempts = 0;
    if (occupied) {
        int fd = openat(queue_directory_fd(), "binlog.9", O_WRONLY | O_CREAT | O_EXCL, 0600);
        CHECK(fd >= 0 && write(fd, old, sizeof old) == (ssize_t)sizeof old && close(fd) == 0);
    }
    CHECK(vn2_call_sequence(1, action, limit, 0, &stranger, &answer, &first, &retry, &next,
                            &remove_tag, &problem, &number, &errors, &live, &claims, &deletes,
                            &writes, &current, &closes) == VN2_SEQUENCE_SEEN);
    int update = logged(action), split = update && limit < 265;
    int interrupted = occupied || (update && stop == 2);
    int held = !action || action == 4 || action == 5;
    unsigned expected = occupied ? 3 : stop ? 10 : 0;
    CHECK(stranger == 6 && !errors && !closes && number == (occupied ? 9 : 0));
    CHECK(problem == expected && remove_tag == expected);
    CHECK(live == interrupted && deletes == !interrupted && claims == (unsigned)occupied);
    CHECK(answer == (interrupted ? expected : !action ? 0u : held ? 7u : action == 1 ? 12u : 13u));
    CHECK(retry == (interrupted ? expected : held ? 0u : 6u));
    CHECK(first == (!action ? 3000000042 : 0) && next == (held ? 3000000047 : 0));
    CHECK(attempts == (occupied ? 1u : stop ? stop : 2u + update));
    CHECK(writes == attempts - !!stop && current == (split && !expected ? 9u : 8u));
}

#endif
