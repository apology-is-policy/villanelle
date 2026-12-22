/* Drive a group of live writers through the Villanelle close loop.
 * Return errors from trim and close independently and together. */
#include "expect.h"
#include "module.h"
#include "queue_directory.h"
#include "segment.h"

#include <errno.h>
#include <fcntl.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

enum { WIDTH = 33 };
enum failure { NONE, OCCUPIED, HEADER };
static char scratch[] = "/tmp/vn2-queue-shutdown-XXXXXXXX";
static enum failure failure;
static int fds[WIDTH];
static unsigned ready, attempts, closes, trims, discarded;
static uint64_t trim_errors, close_errors;
static int trim;

static int bad(uint64_t errors, unsigned i) {
    return (errors >> i) & 1;
}

static int acquire(int root, const char *path, int flags, mode_t mode) {
    char expected[QUEUE_SEGMENT_PATH];
    CHECK(root == queue_directory_fd() && attempts < WIDTH && !closes);
    CHECK(queue_segment_name(expected, attempts + 1) == 0 && !strcmp(path, expected));
    int fd = openat(root, path, flags, mode);
    if (failure == OCCUPIED && attempts == ready) {
        CHECK(fd == -1 && errno == EEXIST);
    } else {
        CHECK(fd >= 0);
        fds[attempts] = fd;
    }
    attempts++;
    return fd;
}

static ssize_t transfer(int fd, const void *data, size_t count) {
    CHECK(attempts && fd == fds[attempts - 1]);
    if (failure == HEADER && attempts == ready + 1 && count == 4) {
        errno = ENOSPC;
        return -1;
    }
    return write(fd, data, count);
}

static int shrink(int fd, off_t size) {
    CHECK(trim && trims == closes && trims < ready && fd == fds[trims] && size == 4);
    if (bad(trim_errors, trims++)) {
        errno = EIO;
        return -1;
    }
    return ftruncate(fd, size);
}

static int retire(int fd) {
    if (failure == HEADER && !discarded) {
        CHECK(!closes && fd == fds[ready] && close(fd) == 0);
        discarded++;
        return 0;
    }
    CHECK(closes < ready && fds[closes] == fd && close(fd) == 0);
    if (bad(close_errors, closes++)) {
        errno = EIO;
        return -1;
    }
    return 0;
}

#define openat acquire
#define write transfer
#define ftruncate shrink
#define close retire
#include "writer.c"
#undef close
#undef ftruncate
#undef write
#undef openat

static void cleanup(void) {
    char path[128];
    for (unsigned i = 1; i <= WIDTH; ++i) {
        snprintf(path, sizeof path, "%s/binlog.%u", scratch, i);
        unlink(path);
    }
    snprintf(path, sizeof path, "%s/lock", scratch);
    unlink(path);
    rmdir(scratch);
}

static void contents(unsigned i) {
    char path[QUEUE_SEGMENT_PATH];
    CHECK(queue_segment_name(path, i + 1) == 0);
    int root = queue_directory_fd();
    int fd = openat(root, path, O_RDONLY);
    int marker = failure == OCCUPIED && i == ready;
    if (i >= ready && !marker) {
        CHECK(fd == -1 && errno == ENOENT);
        return;
    }
    ssize_t size = marker ? 1 : trim && !bad(trim_errors, i) ? 4 : 4096;
    unsigned char data[4097];
    CHECK(fd >= 0 && read(fd, data, sizeof data) == size && close(fd) == 0);
    CHECK(data[0] == (marker ? 83 : 7));
    for (ssize_t j = 1; j < size; ++j)
        CHECK(!data[j]);
    CHECK(unlinkat(root, path, 0) == 0);
}

static void trial(unsigned n, enum failure issue, unsigned prefix, int request,
                  uint64_t bad_trim, uint64_t bad_close) {
    CHECK(n <= WIDTH && (issue == NONE ? prefix == n : prefix < n));
    failure = issue;
    ready = prefix;
    trim = request;
    trim_errors = bad_trim;
    close_errors = bad_close;
    attempts = closes = trims = discarded = 0;
    if (issue == OCCUPIED) {
        char path[QUEUE_SEGMENT_PATH];
        CHECK(queue_segment_name(path, ready + 1) == 0);
        int fd = openat(queue_directory_fd(), path, O_CREAT | O_EXCL | O_WRONLY, 0400);
        CHECK(fd >= 0 && write(fd, "S", 1) == 1 && close(fd) == 0);
    }
    unsigned errors = 0;
    for (unsigned i = 0; i < ready; ++i)
        errors += bad(bad_close, i) || (trim && bad(bad_trim, i));
    __typeof__(((vn2_vec *)0)->len) count = 0, opened = 0, failed = 0;
    int32_t result = vn2_call_finish(n, trim, &count, &opened, &failed);
    if (errors)
        CHECK(result == VN2_FINISH_FAILED && opened == ready && failed == errors);
    else
        CHECK(result == VN2_FINISH_CLOSED && count == ready);
    CHECK(attempts == ready + (issue != NONE) && discarded == (issue == HEADER));
    CHECK(closes == ready && trims == (trim ? ready : 0));
    for (unsigned i = 0; i < ready + discarded; ++i)
        CHECK(fcntl(fds[i], F_GETFD) == -1 && errno == EBADF);
    for (unsigned i = 0; i < n; ++i)
        contents(i);
}

int main(void) {
    CHECK(mkdtemp(scratch) && atexit(cleanup) == 0);
    CHECK(queue_directory_open(scratch) == 0);
    for (int request = 0; request <= 1; ++request) {
        trial(0, NONE, 0, request, 0, 0);
        trial(WIDTH, NONE, WIDTH, request, 0, 0);
        trial(WIDTH, NONE, WIDTH, request, UINT64_MAX, UINT64_MAX);
        for (unsigned i = 0; i < 9; ++i) {
            uint64_t bit = UINT64_C(1) << i;
            trial(9, NONE, 9, request, bit, 0);
            trial(9, NONE, 9, request, 0, bit);
            trial(9, OCCUPIED, i, request, 5, 3);
            trial(9, HEADER, i, request, 5, 3);
        }
    }
    CHECK(queue_directory_close() == 0);
    puts("78 shutdowns with every writer closed, counted and checked on disk");
    return 0;
}
