#include "expect.h"
#include "module.h"
#include "queue_writer.h"

#include <errno.h>
#include <stdint.h>
#include <string.h>
#include <unistd.h>

static int descriptors[2];
static int64_t samples[2];
static unsigned failures, interrupts, reads, calls[2], warnings;

int32_t vn2_ext_queue_now(int64_t *out) {
    CHECK(reads < 2);
    int64_t value = samples[reads++];
    if (value < 0)
        return VN2_QUEUE_NOW_FAILED;
    *out = value;
    return VN2_QUEUE_NOW_AT;
}

static int sync_file(int fd) {
    CHECK(reads == 1 || reads == 2);
    unsigned i = reads - 1;
    CHECK(fd == descriptors[i]);
    CHECK(calls[i] <= interrupts);
    if (calls[i]++ < interrupts) {
        errno = EINTR;
        return -1;
    }
    if (failures & (1u << i)) {
        errno = EIO;
        return -1;
    }
    return fsync(fd);
}

static void warn_sync(const char *text) {
    CHECK(errno == EIO);
    CHECK(strcmp(text, "syncing the log") == 0);
    warnings++;
}

#define fsync sync_file
#define perror warn_sync
#include "sync.c"
#undef perror
#undef fsync

static void pair(int64_t ms, int64_t previous, int64_t a, int64_t b,
                 unsigned due, int64_t after_a, int64_t after_b) {
    const struct writer files[2] = {{.fd = descriptors[0]}, {.fd = descriptors[1]}};
    const void *left = &files[0], *right = &files[1];
    calls[0] = calls[1] = warnings = reads = 0;
    samples[0] = a;
    samples[1] = b;
    int64_t rate, start, middle, finish;
    uint8_t codes[2];
    CHECK(vn2_call_probe(ms, previous, &left, &right, &rate, &start, &middle,
                         &finish, codes, codes + 1) == VN2_PROBE_SEEN);
    CHECK(left == &files[0] && right == &files[1]);
    CHECK(rate == (ms < 0 ? -1 : ms * 1000000) && start == 0);
    CHECK(middle == after_a && finish == after_b);
    CHECK(reads == (ms < 0 ? 0u : 2u));
    unsigned reports = 0;
    for (unsigned i = 0; i < 2; i++) {
        unsigned bit = 1u << i;
        int expected = !(due & bit) ? 0 : (failures & bit) ? 2 : 1;
        CHECK(codes[i] == expected);
        CHECK(calls[i] == (expected ? interrupts + 1 : 0));
        reports += expected == 2;
    }
    CHECK(warnings == reports);
}

int main(void) {
    FILE *a = tmpfile(), *b = tmpfile();
    CHECK(a && b);
    descriptors[0] = fileno(a);
    descriptors[1] = fileno(b);
    for (unsigned i = 0; i < 2; i++)
        CHECK(write(descriptors[i], "record", 6) == 6);
    for (interrupts = 0; interrupts <= 2; interrupts++) {
        for (failures = 0; failures < 4; failures++) {
            pair(-1, 0, 0, 0, 0, 0, 0);
            pair(0, 10, 10, 10, 3, 10, 10);
            pair(0, 10, 9, 10, 2, 10, 10);
            pair(50, 0, 49999999, 50000000, 2, 0, 50000000);
            pair(50, 0, 50000000, 99999999, 1, 50000000, 50000000);
            pair(50, 1, 50000001, 100000001, 3, 50000001, 100000001);
            pair(50, 0, -1, 49999999, 1, 0, 0);
            pair(50, 0, 11, -1, 2, 0, 0);
            pair(50, 0, -1, -1, 3, 0, 0);
            pair(50, INT64_MAX - 100, INT64_MAX, INT64_MAX, 0,
                 INT64_MAX - 100, INT64_MAX - 100);
        }
    }
    CHECK(fclose(a) == 0);
    CHECK(fclose(b) == 0);
    puts("120 pairs of sync decisions across two open files");
    return 0;
}
