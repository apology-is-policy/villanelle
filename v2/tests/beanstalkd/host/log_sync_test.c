#include "expect.h"
#include "module.h"
#include "queue_directory.h"
#include "queue_writer.h"

#include <errno.h>
#include <fcntl.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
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

/* A closed file is synced through a descriptor of its own. */
static const char *closed;
static ino_t inode;
static unsigned closed_calls, closed_warnings;

static int sync_closed(int fd) {
    struct stat status;
    CHECK(fstat(fd, &status) == 0 && status.st_ino == inode);
    CHECK(S_ISDIR(status.st_mode) || (fcntl(fd, F_GETFL) & O_ACCMODE) == O_RDONLY);
    CHECK(fcntl(fd, F_GETFD) & FD_CLOEXEC);
    if (closed_calls++ < interrupts) {
        errno = EINTR;
        return -1;
    }
    if (failures) {
        errno = EIO;
        return -1;
    }
    return fsync(fd);
}

static int sync_file(int fd) {
    if (closed)
        return sync_closed(fd);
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
    if (closed) {
        CHECK(strcmp(text, closed) == 0);
        closed_warnings++;
        return;
    }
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

static void directory(int synced, unsigned expected) {
    closed = "syncing the log directory";
    closed_calls = closed_warnings = 0;
    CHECK(vn2_ext_queue_directory_sync() ==
          (synced ? VN2_QUEUE_DIRECTORY_SYNC_SYNCED : VN2_QUEUE_DIRECTORY_SYNC_FAILED));
    CHECK(closed_calls == expected);
    CHECK(closed_warnings == (expected && !synced ? 1u : 0u));
    closed = NULL;
}

/* The number names the file, and the calls leave no descriptor open. */
static void segment(uint32_t number, const char *text, int synced, unsigned expected) {
    int next = dup(0);
    CHECK(next >= 0 && close(next) == 0);
    closed = text;
    closed_calls = closed_warnings = 0;
    CHECK(vn2_ext_queue_segment_sync(number) ==
          (synced ? VN2_QUEUE_SEGMENT_SYNC_SYNCED : VN2_QUEUE_SEGMENT_SYNC_FAILED));
    CHECK(closed_calls == expected);
    CHECK(closed_warnings == (synced || !*text ? 0u : 1u));
    closed = NULL;
    int after = dup(0);
    CHECK(after == next && close(after) == 0);
}

static void segments(void) {
    char root[] = "/tmp/vn2-queue-closed-XXXXXXXX", path[64];
    interrupts = failures = 0;
    segment(7, "", 0, 0);  /* no log is open */
    directory(0, 0);
    CHECK(mkdtemp(root) && queue_directory_open(root) == 0);
    int log = queue_directory_fd();
    int fd = openat(log, "binlog.7", O_WRONLY | O_CREAT | O_EXCL, 0400);
    CHECK(fd >= 0 && write(fd, "record", 6) == 6);
    struct stat status;
    CHECK(fstat(fd, &status) == 0 && close(fd) == 0);
    inode = status.st_ino;
    CHECK(symlinkat("binlog.7", log, "binlog.8") == 0);
    for (interrupts = 0; interrupts <= 2; interrupts++)
        for (failures = 0; failures < 2; failures++)
            segment(7, "syncing binlog.7", !failures, interrupts + 1);
    CHECK(fstat(log, &status) == 0);
    inode = status.st_ino;
    for (interrupts = 0; interrupts <= 2; interrupts++)
        for (failures = 0; failures < 2; failures++)
            directory(!failures, interrupts + 1);
    interrupts = failures = 0;
    segment(6, "syncing binlog.6", 0, 0);
    segment(8, "syncing binlog.8", 0, 0);
    /* An open of a pipe waits for a writer unless it is told not to. */
    snprintf(path, sizeof path, "%s/binlog.9", root);
    CHECK(mkfifo(path, 0600) == 0 && stat(path, &status) == 0);
    inode = status.st_ino;
    alarm(10);
    segment(9, "syncing binlog.9", 0, 1);
    alarm(0);
    CHECK(unlink(path) == 0);
    segment(2147483647, "syncing binlog.2147483647", 0, 0);
    segment(2147483648u, "", 0, 0);
    CHECK(unlinkat(log, "binlog.7", 0) == 0 && unlinkat(log, "binlog.8", 0) == 0);
    CHECK(queue_directory_close() == 0);
    snprintf(path, sizeof path, "%s/lock", root);
    unlink(path);
    CHECK(rmdir(root) == 0);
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
    segments();
    puts("120 pairs of sync decisions across two open files");
    return 0;
}
