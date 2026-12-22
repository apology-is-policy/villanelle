/* Follow each descriptor through the ordinary and split advances.
 * At 180 bytes a writer holds two deletions or one put, never both. */
#include "expect.h"
#include "history_bytes.h"
#include "module.h"
#include "queue_directory.h"

#include <errno.h>
#include <fcntl.h>
#include <unistd.h>

enum { WIDTH = 69 };
static char scratch[] = "/tmp/vn2-queue-advance-XXXXXXXX";
static int fds[WIDTH];
static unsigned charged, opened, closed, trims;
static enum { NONE, OCCUPIED, HEADER, TRIM, CLOSE_ALL } failure;
static unsigned stop, dismissed;
static int partial, fail_cleanup;

static void name(char path[32], unsigned i) {
    CHECK(i < WIDTH);
    snprintf(path, 32, "binlog.%u", 8 + i);
}

static int acquire(int root, const char *path, int flags, mode_t mode) {
    char expected[32];
    name(expected, opened);
    CHECK(root == queue_directory_fd() && !strcmp(path, expected));
    int fd = openat(root, path, flags, mode);
    if (failure == OCCUPIED && opened == stop) {
        CHECK(fd == -1 && errno == EEXIST);
        return fd;
    }
    CHECK(fd >= 0);
    if (failure == HEADER && opened == stop)
        partial = fd;
    else
        fds[opened++] = fd;
    return fd;
}

static ssize_t transfer(int fd, const void *buf, size_t count) {
    if (fd == partial && count == 4) {
        errno = ENOSPC;
        return -1;
    }
    return write(fd, buf, count);
}

static int shrink(int fd, off_t size) {
    CHECK(trims == closed && closed < opened && fd == fds[closed]);
    CHECK(size == (closed == charged ? 96 : 4));
    ++trims;
    if (failure == TRIM && closed == stop) {
        errno = EIO;
        return -1;
    }
    return ftruncate(fd, size);
}

static int retire(int fd) {
    if (fd == partial) {
        CHECK(!dismissed && close(fd) == 0);
        ++dismissed;
        partial = -1;
        return 0;
    }
    /* The next charge must precede the close. A descriptor can
     * be reused at the next open, so check it before returning. */
    CHECK(closed < opened && fd == fds[closed]);
    unsigned expected = closed < charged ? charged + 2 + closed : 2 * charged + 1;
    unsigned final = failure == TRIM || failure == CLOSE_ALL ? charged + stop + 2 : stop;
    if (failure != NONE && expected > final)
        expected = final;
    CHECK(opened == expected);
    CHECK(close(fd) == 0 && fcntl(fd, F_GETFD) == -1 && errno == EBADF);
    ++closed;
    if ((failure == CLOSE_ALL && closed > stop) || (fail_cleanup && closed > trims)) {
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
    for (unsigned i = 0; i < WIDTH; ++i) {
        snprintf(path, sizeof path, "%s/binlog.%u", scratch, 8 + i);
        unlink(path);
    }
    snprintf(path, sizeof path, "%s/lock", scratch);
    unlink(path);
    rmdir(scratch);
}

static void contents(unsigned i) {
    char path[32];
    name(path, i);
    int root = queue_directory_fd();
    int fd = openat(root, path, O_RDONLY);
    unsigned char want[4096] = {7}, got[4097];
    size_t size = i < trims && !(failure == TRIM && i == stop) ? 4 : 4096;
    if (i == charged && failure == NONE)
        size += history_entry(want + 4, 0, 0);
    if (i == opened) {
        if (failure == HEADER) {
            CHECK(fd == -1 && errno == ENOENT);
            return;
        }
        CHECK(failure == OCCUPIED);
        want[0] = 'S';
        size = 1;
    }
    CHECK(fd >= 0 && read(fd, got, sizeof got) == (ssize_t)size && close(fd) == 0);
    CHECK(!memcmp(got, want, size));
    CHECK(unlinkat(root, path, 0) == 0);
}

static void trial(unsigned jobs) {
    charged = (jobs + 1) / 2;
    opened = closed = trims = dismissed = 0;
    partial = -1;
    if (failure == OCCUPIED) {
        char path[32];
        name(path, stop);
        int fd = openat(queue_directory_fd(), path, O_CREAT | O_EXCL | O_WRONLY, 0400);
        CHECK(fd >= 0 && write(fd, "S", 1) == 1 && close(fd) == 0);
    }
    uint8_t tag;
    uint32_t number, file;
    vn2_vec rows;
    __typeof__(rows.len) errors, extra;
    CHECK(vn2_call_advance(jobs, &tag, &number, &errors, &file, &rows, &extra)
          == VN2_ADVANCE_RESULT);
    if (failure != NONE) {
        CHECK(!file && closed == opened && dismissed == (failure == HEADER));
        CHECK(number == 8 + stop);
        unsigned start;
        if (failure == TRIM || failure == CLOSE_ALL) {
            /* The failed close consumes the writer. Errors inside a
             * split and errors at shutdown count separately. */
            CHECK(tag == 5 && opened == charged + stop + 2 && trims == stop + 1);
            start = charged >= 32 ? charged : stop + 1;
            CHECK(errors == (failure == TRIM ? 0 : start - stop - 1));
            CHECK(extra == (failure == TRIM ? 0 : opened - start));
        } else {
            /* A full disk can be tried again only at the first booking.
             * Before it the restart fails, and after it the advance. */
            CHECK(tag == (failure == OCCUPIED ? 3 : stop == charged ? 12 : 4));
            unsigned moved = stop > charged ? stop - charged - 1 : 0;
            CHECK(opened == stop && trims == moved);
            /* The split path abandons the unbooked prefix. The ordinary
             * path leaves it with the caller until the final close. */
            start = charged >= 32 && stop > charged ? charged : moved;
            /* An earlier failure may have consumed the entire group
             * during restore. Count each cleanup error exactly once. */
            unsigned kept = opened < charged ? opened : start;
            CHECK(errors == (fail_cleanup ? kept - moved : 0));
            CHECK(extra == (fail_cleanup ? opened - kept : 0));
        }
        if (opened < charged) {
            CHECK(!rows.len);
        } else {
            const uint32_t *v = rows.data;
            CHECK(rows.len == 2 + 2 * (opened - start) && v[0] == 8 + start && v[1] == 180);
            for (unsigned i = start; i < opened; ++i) {
                unsigned at = 2 + 2 * (i - start);
                CHECK(v[at] == 4 && v[at + 1] == (i == charged ? 176 : 168));
            }
        }
        free(vn2_vec_storage(&rows, sizeof(uint32_t)));
        for (unsigned i = 0; i < opened; ++i)
            contents(i);
        if (failure == HEADER || failure == OCCUPIED)
            contents(opened);
        return;
    }
    CHECK(!tag && !number && !errors && !extra && file == 8 + charged);
    CHECK(opened == 2 * charged + 1 && closed == opened && trims == opened);
    CHECK(rows.len == 4 + 2 * charged);
    const uint32_t *v = rows.data;
    CHECK(v[0] == file && v[1] == 180 && v[2] == 96 && v[3] == 84);
    for (unsigned i = 0; i < charged; ++i) {
        CHECK(v[4 + 2 * i] == 4);
        CHECK(v[5 + 2 * i] == (jobs == 2 * i + 1 ? 84 : 168));
    }
    free(vn2_vec_storage(&rows, sizeof(uint32_t)));
    for (unsigned i = 0; i < opened; ++i)
        contents(i);
}

int main(void) {
    CHECK(mkdtemp(scratch) && atexit(cleanup) == 0);
    CHECK(queue_directory_open(scratch) == 0);
    for (unsigned jobs = 0; jobs <= 68; ++jobs)
        trial(jobs);
    for (unsigned n = 31; n <= 32; ++n) {
        for (stop = 0; stop < n; ++stop) {
            failure = TRIM;
            trial(2 * n);
            failure = CLOSE_ALL;
            trial(2 * n);
        }
        for (stop = 0; stop <= 2 * n; ++stop) {
            failure = OCCUPIED;
            trial(2 * n);
            failure = HEADER;
            trial(2 * n);
        }
        unsigned stops[] = {1, n - 1, n, n + 1, n + 2, 2 * n};
        fail_cleanup = 1;
        for (size_t i = 0; i < sizeof stops / sizeof *stops; ++i) {
            stop = stops[i];
            failure = OCCUPIED;
            trial(2 * n);
            failure = HEADER;
            trial(2 * n);
        }
        fail_cleanup = 0;
    }
    CHECK(queue_directory_close() == 0);
    puts("475 advances including 24 open failures with errors throughout cleanup");
    return 0;
}
