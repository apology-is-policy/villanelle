/* Append after a locked restart. Reopen the result under a fresh lock,
 * check both generations, then compare every byte of every file. */
#include "expect.h"
#include "history_bytes.h"
#include "module.h"
#include "queue_directory.h"

#include <errno.h>
#include <fcntl.h>
#include <unistd.h>

enum { MAX_JOBS = 68, BYTES = 4 + 92 * MAX_JOBS };
static char scratch[] = "/tmp/vn2-queue-first-put-XXXXXXXX";

static void cleanup(void) {
    char path[128];
    for (unsigned i = 8; i <= 10 + MAX_JOBS; ++i) {
        snprintf(path, sizeof path, "%s/binlog.%u", scratch, i);
        unlink(path);
    }
    snprintf(path, sizeof path, "%s/lock", scratch);
    unlink(path);
    rmdir(scratch);
}

static int file(unsigned number, int flags) {
    char name[32];
    snprintf(name, sizeof name, "binlog.%u", number);
    return openat(queue_directory_fd(), name, flags, 0400);
}

static void create(unsigned number, const void *buf, size_t count) {
    int fd = file(number, O_CREAT | O_EXCL | O_WRONLY);
    CHECK(fd >= 0 && write(fd, buf, count) == (ssize_t)count && close(fd) == 0);
}

static void check_file(unsigned number, const void *buf, size_t count) {
    unsigned char got[BYTES + 1];
    int fd = file(number, O_RDONLY);
    if (!count) {
        CHECK(fd == -1 && errno == ENOENT);
        return;
    }
    CHECK(fd >= 0 && read(fd, got, sizeof got) == (ssize_t)count && close(fd) == 0);
    CHECK(!memcmp(got, buf, count));
    char name[32];
    snprintf(name, sizeof name, "binlog.%u", number);
    CHECK(unlinkat(queue_directory_fd(), name, 0) == 0);
}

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

static void verify(unsigned total, unsigned oldest, unsigned writer, unsigned id,
                   unsigned file_id, unsigned due) {
    vn2_string name;
    vn2_vec values, body;
    CHECK(vn2_call_after(5000000006 + due, id, &values, &name, &body) == VN2_AFTER_SEEN);
    unsigned offset = total ? (total - 1) / 7 : 0;
    uint64_t expected[] = {
        oldest, writer, 601, writer + offset, 7, total - 7 * offset,
        total ? 2 : 1, due ? total : 0, due ? 0 : total, 0, total + 1,
        id, file_id, 15, 0, due ? 1 : 4
    };
    CHECK(values.len == (file_id ? 16 : 11));
    CHECK(!memcmp(values.data, expected, values.len * sizeof(uint64_t)));
    if (file_id) {
        CHECK(name.len == 4 && !memcmp(name.data, "blue", 4));
        CHECK(body.len == 2 && !memcmp(body.data, "\0\xff", 2));
    } else {
        CHECK(!name.len && !body.len);
    }
    if (name.cap) free((void *)name.data);
    free(vn2_vec_storage(&values, sizeof(uint64_t)));
    free(vn2_vec_storage(&body, 1));
}

static void trial(unsigned jobs, unsigned limit, int fail) {
    stop = fail;
    attempts = 0;
    unsigned char input[BYTES] = {7}, record[96] = {7};
    size_t size = 4;
    for (unsigned i = 0; i < jobs; ++i) {
        size_t used = history_entry(input + size, 0, 0);
        input[size + 8] = i + 1;
        size += used;
    }
    CHECK(history_entry(record + 4, 0, 0) == 92);
    record[12] = jobs + 1;
    CHECK(queue_directory_open(scratch) == 0);
    create(8, input, size);
    vn2_vec values;
    CHECK(vn2_call_first(limit, &values) == VN2_FIRST_SEEN);
    CHECK(queue_directory_close() == 0);

    /* At 179 the charge cannot fit. At 180 and 181 each old pair
     * needs its own writer after the full entry. At 8192 all fit. */
    unsigned pairs = (jobs + 1) / 2;
    unsigned fits = limit >= 180;
    CHECK(attempts == (int)fits);
    unsigned ok = fits && !fail;
    unsigned file_id = !ok ? 0 : limit == 8192 ? 9 : 9 + pairs;
    unsigned total = jobs + ok;
    unsigned next = !fits ? 9 + (pairs ? pairs : 1) : limit == 8192 ? 10 : 10 + 2 * pairs;
    uint64_t expected[] = {ok ? jobs + 1 : 0, file_id, ok ? file_id : 9,
                           ok, fits, jobs + fits, jobs + 2, fail};
    CHECK(values.len == 8 && !memcmp(values.data, expected, sizeof expected));
    free(vn2_vec_storage(&values, sizeof(uint64_t)));

    CHECK(queue_directory_open(scratch) == 0);
    unsigned oldest = jobs ? 8 : ok ? file_id : next;
    for (unsigned due = 0; due <= 1; ++due) {
        verify(total, oldest, next, jobs + 1, file_id, due);
        if (jobs)
            verify(total, oldest, next, jobs, 8, due);
    }
    check_file(8, input, size);
    for (unsigned i = 9; i < next; ++i)
        check_file(i, record, i == file_id ? 96 : 4);
    check_file(next, NULL, 0);
    CHECK(queue_directory_close() == 0);
}

int main(void) {
    CHECK(mkdtemp(scratch) && atexit(cleanup) == 0);
    const unsigned counts[] = {0, 1, 2, 3, 5, 62, 63, 64, 65, 68};
    const unsigned limits[] = {179, 180, 181, 8192};
    for (size_t i = 0; i < sizeof counts / sizeof *counts; ++i)
        for (size_t j = 0; j < sizeof limits / sizeof *limits; ++j)
            for (int fail = 0; fail <= (limits[j] >= 180); ++fail)
                trial(counts[i], limits[j], fail);
    puts("70 first puts after replay and 266 fresh views of the files");
    return 0;
}
