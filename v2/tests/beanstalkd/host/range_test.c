/* Keep all writers of a measured range open together. Exercise the
 * generated opening control with a real directory and real handles. */
#include "expect.h"
#include "module.h"
#include "queue_directory.h"
#include "segment.h"

#include <errno.h>
#include <fcntl.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

static char scratch[] = "/tmp/vn2-queue-range-XXXXXXXX";
static unsigned active, attempts, closes;
static int no_space, bad_close;

static ssize_t transfer(int fd, const void *bytes, size_t count) {
    if (no_space && count == 4) {
        errno = ENOSPC;
        return -1;
    }
    return write(fd, bytes, count);
}

static int acquire(int root, const char *path, int flags, mode_t mode) {
    attempts++;
    int fd = openat(root, path, flags, mode);
    if (fd >= 0)
        active++;
    return fd;
}

static int retire(int fd) {
    CHECK(active > 0 && close(fd) == 0);
    active--;
    closes++;
    if (bad_close) {
        errno = EIO;
        return -1;
    }
    return 0;
}

#define write transfer
#define openat acquire
#define close retire
#include "writer.c"
#undef close
#undef openat
#undef write

static void cleanup(void) {
    char path[128];
    for (unsigned i = 1; i <= 6; i++) {
        snprintf(path, sizeof path, "%s/binlog.%u", scratch, i);
        unlink(path);
    }
    snprintf(path, sizeof path, "%s/lock", scratch);
    unlink(path);
    rmdir(scratch);
}

static void inspect(unsigned number, size_t size, int marker) {
    char path[QUEUE_SEGMENT_PATH];
    CHECK(queue_segment_name(path, number) == 0);
    int fd = openat(queue_directory_fd(), path, O_RDONLY);
    if (!size) {
        CHECK(fd == -1 && errno == ENOENT);
        return;
    }
    unsigned char data[8192];
    struct stat status;
    CHECK(fd >= 0 && fstat(fd, &status) == 0);
    CHECK(status.st_size == (off_t)size && size <= sizeof data);
    CHECK(read(fd, data, size) == (ssize_t)size && close(fd) == 0);
    CHECK(data[0] == (marker ? 83 : 7));
    for (size_t i = 1; i < size; i++)
        CHECK(!data[i]);
    CHECK(unlinkat(queue_directory_fd(), path, 0) == 0);
}

enum issue { NORMAL, OCCUPIED, HEADER, CLOSE_ERROR };

static void trial(unsigned limit, unsigned jobs, unsigned count, enum issue issue, unsigned at) {
    void *handles[4];
    unsigned ready = 0, per = (limit - 4) / 84;
    CHECK(!active && count <= 4 && at < count);
    attempts = closes = 0;
    if (issue == OCCUPIED) {
        char path[QUEUE_SEGMENT_PATH];
        CHECK(queue_segment_name(path, 2 + at) == 0);
        int fd = openat(queue_directory_fd(), path, O_CREAT | O_EXCL | O_WRONLY, 0400);
        CHECK(fd >= 0 && write(fd, "S", 1) == 1 && close(fd) == 0);
    }
    for (unsigned i = 0; i < count; i++) {
        vn2_struct_log_space__segment area;
        no_space = issue == HEADER && i == at;
        int32_t result = vn2_call_log_open__restore(2, limit, jobs, 2 + i, &handles[i], &area);
        no_space = 0;
        CHECK(attempts == i + 1);
        if (issue == OCCUPIED && i == at) {
            CHECK(result == VN2_LOG_OPEN__RESTORE_EXISTS);
            break;
        }
        if (issue == HEADER && i == at) {
            CHECK(result == VN2_LOG_OPEN__RESTORE_FAILED);
            break;
        }
        CHECK(result == VN2_LOG_OPEN__RESTORE_CREATED);
        unsigned slots = i + 1 < count ? per : jobs - i * per;
        CHECK(area.limit == limit && area.used == 4 && area.reserved == slots * 84);
        struct writer *file = handles[i];
        CHECK(file && file->limit == limit && file->used == 4 && !file->failed);
        int flags = fcntl(file->fd, F_GETFD);
        CHECK(flags >= 0 && (flags & FD_CLOEXEC));
        ready++;
    }
    CHECK(ready == (issue == HEADER || issue == OCCUPIED ? at : count));
    CHECK(active == ready);
    for (unsigned i = 0; i < ready; i++) {
        int fd = ((struct writer *)handles[i])->fd;
        bad_close = issue == CLOSE_ERROR && i == at;
        int32_t status = vn2_call_log_writer__close(handles[i], 0);
        CHECK(status == (bad_close ? VN2_LOG_WRITER__CLOSE_FAILED : VN2_LOG_WRITER__CLOSE_CLOSED));
        bad_close = 0;
        CHECK(fcntl(fd, F_GETFD) == -1 && errno == EBADF);
    }
    CHECK(!active && closes == ready + (issue == HEADER));
    size_t allocated = (limit + 4095) / 4096 * 4096;
    for (unsigned i = 0; i < count; i++) {
        int marker = issue == OCCUPIED && i == at;
        inspect(2 + i, marker ? 1 : i < ready ? allocated : 0, marker);
    }
}

int main(void) {
    CHECK(mkdtemp(scratch) && atexit(cleanup) == 0);
    CHECK(queue_directory_open(scratch) == 0);
    trial(4, 0, 1, NORMAL, 0);
    trial(88, 3, 3, NORMAL, 0);
    trial(4096, 48, 1, NORMAL, 0);
    trial(4096, 49, 2, NORMAL, 0);
    trial(4096, 145, 4, NORMAL, 0);
    trial(4120, 145, 3, NORMAL, 0);
    for (unsigned i = 0; i < 4; i++) {
        trial(4096, 145, 4, OCCUPIED, i);
        trial(4096, 145, 4, HEADER, i);
        trial(4096, 145, 4, CLOSE_ERROR, i);
    }
    void *file;
    vn2_struct_log_space__segment area;
    attempts = 0;
    CHECK(vn2_call_log_open__restore(2, 4096, 145, 1, &file, &area) == VN2_LOG_OPEN__RESTORE_OUTSIDE);
    CHECK(vn2_call_log_open__restore(2, 4096, 145, 6, &file, &area) == VN2_LOG_OPEN__RESTORE_OUTSIDE);
    CHECK(!attempts && queue_directory_close() == 0);
    puts("six writer ranges and twelve failures with every descriptor closed");
}
