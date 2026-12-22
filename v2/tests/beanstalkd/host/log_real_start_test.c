/* Start beneath one lock. Move the wall clock across the exact deadline.
 * A competing filename appears only after every input byte was read. */
#include "expect.h"
#include "history_bytes.h"
#include "module.h"
#include "queue_directory.h"

#include <errno.h>
#include <fcntl.h>
#include <unistd.h>

enum { MAX_JOBS = 68, BYTES = 4 + 92 * MAX_JOBS };
static char scratch[] = "/tmp/vn2-queue-start-XXXXXXXX";
static int64_t now;
static int ticks, clock_error;
static unsigned collision;

static void cleanup(void) {
    char path[128];
    for (unsigned i = 8; i <= 9 + MAX_JOBS; ++i) {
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

int32_t vn2_ext_queue_now(int64_t *out) {
    CHECK(++ticks == 1);
    check_file(9, NULL, 0);
    if (collision)
        create(collision, "X", 1);
    if (clock_error)
        return VN2_QUEUE_NOW_FAILED;
    *out = now;
    return VN2_QUEUE_NOW_AT;
}

static void trial(unsigned jobs, unsigned limit, int due, int version, int fail, unsigned busy) {
    unsigned char input[BYTES] = {0}, header[4096] = {7};
    input[0] = version;
    size_t size = 4;
    for (unsigned i = 0; i < jobs; ++i) {
        size_t used = history_entry(input + size, 0, 0);
        input[size + 8] = i + 1;
        size += used;
    }
    ticks = 0;
    clock_error = fail;
    collision = busy;
    now = 5000000006 + due;
    CHECK(queue_directory_open(scratch) == 0);
    create(8, input, size);
    vn2_vec values, rows;
    __typeof__(rows.len) errors;
    uint8_t reason;
    uint32_t number;
    uint64_t detail;
    int32_t result = vn2_call_inspect(65535, 65536, limit, &values, &rows, &errors,
                                      &reason, &number, &detail);
    CHECK(ticks == (version == 7));
    unsigned capacity = (limit - 4) / 84;
    unsigned next = 9;
    if (version != 7 || fail || (jobs && !capacity) || busy) {
        CHECK(result == VN2_INSPECT_REFUSED);
        CHECK(reason == (version != 7 ? 10 : fail ? 15 : busy ? 18 : 17));
        CHECK(number == (version != 7 ? 8 : busy));
        CHECK(detail == (version != 7 ? (unsigned)version : 0));
        if (busy) {
            for (; next < busy; ++next)
                check_file(next, header, 4096);
            check_file(next++, "X", 1);
        }
    } else {
        CHECK(result == VN2_INSPECT_SEEN && !errors);
        uint64_t expected[] = {jobs ? 8 : 9, 9, limit, jobs ? 2 : 1,
                               due ? jobs : 0, due ? 0 : jobs, 0, jobs + 1};
        CHECK(values.len == 8 && !memcmp(values.data, expected, sizeof expected));
        unsigned files = jobs ? (jobs - 1) / capacity + 1 : 1;
        CHECK(rows.len == 2 + 2 * files);
        const uint32_t *v = rows.data;
        CHECK(v[0] == 9 && v[1] == limit);
        for (unsigned i = 0; i < files; ++i) {
            unsigned count = jobs < capacity ? jobs : capacity;
            CHECK(v[2 + 2 * i] == 4 && v[3 + 2 * i] == count * 84);
            check_file(next++, header, 4);
            jobs -= count;
        }
        CHECK(!jobs);
        free(vn2_vec_storage(&values, sizeof(uint64_t)));
        free(vn2_vec_storage(&rows, sizeof(uint32_t)));
    }
    check_file(next, NULL, 0);
    check_file(8, input, size);
    CHECK(queue_directory_close() == 0);
}

int main(void) {
    CHECK(mkdtemp(scratch) && atexit(cleanup) == 0);
    const unsigned counts[] = {0, 1, 2, 3, 5, 62, 63, 64, 65, 68};
    const unsigned limits[] = {4, 87, 88, 171, 172, 180, 255, 4096};
    for (size_t i = 0; i < sizeof counts / sizeof *counts; ++i)
        for (size_t j = 0; j < sizeof limits / sizeof *limits; ++j)
            for (int due = 0; due <= 1; ++due)
                trial(counts[i], limits[j], due, 7, 0, 0);
    trial(5, 88, 1, 6, 0, 0);
    trial(0, 88, 1, 7, 1, 0);
    trial(5, 88, 1, 7, 1, 0);
    for (unsigned busy = 9; busy <= 13; ++busy)
        trial(5, 88, 1, 7, 0, busy);
    puts("168 locked starts with replay, deadlines, reservations and open failures");
    return 0;
}
