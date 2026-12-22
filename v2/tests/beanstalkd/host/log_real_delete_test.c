/* Delete after a locked restart. Reopen the result under a fresh lock,
 * check both generations, then compare every byte of every file. */
#include "put_history.h"
#include "queue_directory.h"

#include <errno.h>
#include <fcntl.h>
#include <unistd.h>

enum { MAX_JOBS = 68, BYTES = 4 + 92 * MAX_JOBS };
static char scratch[] = "/tmp/vn2-queue-first-delete-XXXXXXXX";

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

static void verify(unsigned initial, unsigned total, unsigned writer, unsigned id,
                   unsigned file_id, unsigned due) {
    vn2_string name;
    vn2_vec values, body;
    CHECK(vn2_call_after(5000000006 + due, id, &values, &name, &body) == VN2_AFTER_SEEN);
    unsigned offset = total ? (total - 1) / 7 : 0;
    uint64_t expected[] = {
        total ? 8 : writer, writer, 601, writer + offset, 7, total - 7 * offset,
        total ? 2 : 1, due ? total : 0, due ? 0 : total, 0, initial + 1,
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

static unsigned views, trials;

static void trial(unsigned jobs, unsigned limit, unsigned id, int fail) {
    stop = fail;
    attempts = 0;
    unsigned char input[BYTES] = {7}, record[88] = {7};
    size_t size = old_jobs(input, jobs);
    CHECK(history_entry(record + 4, 0, 2) == 84);
    record[8] = id;
    CHECK(queue_directory_open(scratch) == 0);
    create(8, input, size);
    vn2_vec values;
    CHECK(vn2_call_first(limit, id, &values) == VN2_FIRST_SEEN);
    CHECK(queue_directory_close() == 0);

    unsigned live = id <= jobs;
    unsigned capacity = (limit - 4) / 84;
    unsigned files = jobs ? (jobs - 1) / capacity + 1 : 1;
    unsigned written = live && !fail;
    unsigned total = jobs - written;
    unsigned next = 9 + files;
    CHECK(attempts == (int)live);
    uint64_t expected[] = {live ? fail ? 2 : 0 : 1, 9, written, live,
                           jobs - live, jobs + 1, jobs > live ? 2 : 1};
    CHECK(values.len == 7 && !memcmp(values.data, expected, sizeof expected));
    free(vn2_vec_storage(&values, sizeof(uint64_t)));

    CHECK(queue_directory_open(scratch) == 0);
    for (unsigned due = 0; due <= 1; ++due) {
        verify(jobs, total, next, id, live && !written ? 8 : 0, due);
        ++views;
        if (jobs > live) {
            unsigned other = id == 1 ? jobs : 1;
            verify(jobs, total, next, other, 8, due);
            ++views;
        }
    }
    check_file(8, input, size);
    for (unsigned i = 9; i < next; ++i)
        check_file(i, record, written && i == 9 ? 88 : 4);
    check_file(next, NULL, 0);
    CHECK(queue_directory_close() == 0);
    ++trials;
}

int main(void) {
    CHECK(mkdtemp(scratch) && atexit(cleanup) == 0);
    const unsigned counts[] = {0, 1, 2, 3, 7, 8, 32, 63, 64, 65};
    const unsigned limits[] = {88, 171, 172, 181, 8192};
    for (size_t i = 0; i < sizeof counts / sizeof *counts; ++i) {
        unsigned n = counts[i];
        for (size_t j = 0; j < sizeof limits / sizeof *limits; ++j) {
            trial(n, limits[j], n + 1, 0);
            for (int fail = 0; fail <= 1; ++fail) {
                if (n) trial(n, limits[j], 1, fail);
                if (n > 1) trial(n, limits[j], n, fail);
                if (n > 2) trial(n, limits[j], 1 + n / 2, fail);
            }
        }
    }
    printf("%u deletions after replay and %u fresh views of the files\n", trials, views);
    return 0;
}
