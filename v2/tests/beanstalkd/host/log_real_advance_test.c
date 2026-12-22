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

static void name(char path[32], unsigned i) {
    CHECK(i < WIDTH);
    snprintf(path, 32, "binlog.%u", 8 + i);
}

static int acquire(int root, const char *path, int flags, mode_t mode) {
    char expected[32];
    name(expected, opened);
    CHECK(root == queue_directory_fd() && !strcmp(path, expected));
    int fd = openat(root, path, flags, mode);
    CHECK(fd >= 0);
    fds[opened++] = fd;
    return fd;
}

static int shrink(int fd, off_t size) {
    CHECK(trims == closed && closed < opened && fd == fds[closed]);
    CHECK(size == (closed == charged ? 96 : 4));
    ++trims;
    return ftruncate(fd, size);
}

static int retire(int fd) {
    /* The next charge must precede the close. A descriptor can
     * be reused at the next open, so check it before returning. */
    CHECK(closed < opened && fd == fds[closed]);
    unsigned expected = closed < charged ? charged + 2 + closed : 2 * charged + 1;
    CHECK(opened == expected);
    CHECK(close(fd) == 0 && fcntl(fd, F_GETFD) == -1 && errno == EBADF);
    ++closed;
    return 0;
}

#define openat acquire
#define ftruncate shrink
#define close retire
#include "writer.c"
#undef close
#undef ftruncate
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
    unsigned char want[96] = {7}, got[97];
    size_t size = 4;
    if (i == charged)
        size += history_entry(want + 4, 0, 0);
    CHECK(fd >= 0 && read(fd, got, sizeof got) == (ssize_t)size && close(fd) == 0);
    CHECK(!memcmp(got, want, size));
    CHECK(unlinkat(root, path, 0) == 0);
}

static void trial(unsigned jobs) {
    charged = (jobs + 1) / 2;
    opened = closed = trims = 0;
    uint8_t tag;
    uint32_t number, file;
    vn2_vec rows;
    __typeof__(rows.len) errors, extra;
    CHECK(vn2_call_advance(jobs, &tag, &number, &errors, &file, &rows, &extra)
          == VN2_ADVANCE_RESULT);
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
    CHECK(queue_directory_close() == 0);
    puts("69 advances with all reservations, files and descriptor closes checked");
    return 0;
}
