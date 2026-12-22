#include "expect.h"
#include "module.h"
#include "queue_directory.h"

#include <errno.h>
#include <fcntl.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

static int fault, descriptor = -1, allocations, calls, header, trims, removes;
static char scratch[] = "/tmp/vn2-queue-writer-XXXXXXXX";
static char lock[128], path[128];
static const unsigned char version[] = {7, 0, 0, 0};

enum {
    OK, ALLOCATE, OPEN, NO_SPACE, ZERO, SEEK, NO_HEADER, PARTIAL_HEADER,
    INTERRUPT, SHORT, TRIM, CLOSE, CLEANUP, FULL_OPEN, FULL_CLOSE, WRITE_ERROR, STALE
};

static void *allocate(size_t size) {
    CHECK(!allocations);
    if (fault == ALLOCATE)
        return NULL;
    void *p = malloc(size);
    CHECK(p);
    allocations++;
    return p;
}

static void release(void *p) {
    CHECK(p && allocations == 1);
    allocations--;
    free(p);
}

static int acquire(int dir, const char *name, int flags, mode_t mode) {
    CHECK(dir >= 0 && dir == queue_directory_fd() && descriptor < 0);
    CHECK((flags & O_ACCMODE) == O_WRONLY && (flags & O_CREAT) && (flags & O_EXCL));
    CHECK((flags & O_CLOEXEC) && (flags & O_NOFOLLOW) && mode == 0400);
    if (fault == OPEN || fault == FULL_OPEN) {
        errno = fault == OPEN ? EACCES : ENOSPC;
        return -1;
    }
    descriptor = openat(dir, name, flags, mode);
    return descriptor;
}

static int retire(int fd) {
    CHECK(fd >= 0 && fd == descriptor && close(fd) == 0);
    descriptor = -1;
    errno = EIO;
    return fault == CLOSE || fault == FULL_CLOSE ? -1 : 0;
}

static int discard(int dir, const char *name, int flags) {
    CHECK(descriptor < 0 && dir == queue_directory_fd() && flags == 0);
    removes++;
    if (fault == CLEANUP) {
        errno = EACCES;
        return -1;
    }
    return unlinkat(dir, name, flags);
}

static off_t rewind_file(int fd, off_t offset, int whence) {
    CHECK(fd == descriptor && !offset && whence == SEEK_SET);
    if (fault == SEEK) {
        errno = EIO;
        return -1;
    }
    header = 1;
    return lseek(fd, offset, whence);
}

static ssize_t transfer(int fd, const void *data, size_t count) {
    CHECK(fd >= 0 && fd == descriptor && count && count <= 4096);
    CHECK(++calls < 64);
    if (fault == INTERRUPT && calls % 2 == 1) {
        errno = EINTR;
        return -1;
    }
    if (!header && (fault == ZERO || fault == STALE)) {
        if (fault == STALE)
            errno = ENOSPC;
        return 0;
    }
    if (fault == WRITE_ERROR) {
        errno = EIO;
        return -1;
    }
    if ((fault == NO_SPACE && calls == 2) || fault == CLEANUP || fault == FULL_CLOSE ||
        (header && (fault == NO_HEADER || (fault == PARTIAL_HEADER && count < 4)))) {
        errno = ENOSPC;
        return -1;
    }
    if (header) {
        CHECK(count <= 4 && !memcmp(data, version + 4 - count, count));
        if ((fault == PARTIAL_HEADER || fault == SHORT) && count > 1)
            count = 1;
    } else {
        const unsigned char *block = data;
        for (size_t i = 0; i < count; i++)
            CHECK(!block[i]);
        if (fault == SHORT && count > 1000)
            count = 1000;
    }
    return write(fd, data, count);
}

static int shorten(int fd, off_t size) {
    CHECK(fd == descriptor && size == 4);
    trims++;
    if (fault == TRIM) {
        errno = EIO;
        return -1;
    }
    return ftruncate(fd, size);
}

#define openat acquire
#define close retire
#define write transfer
#define lseek rewind_file
#define ftruncate shorten
#define unlinkat discard
#define malloc allocate
#define free release
#include "writer.c"
#undef free
#undef malloc
#undef unlinkat
#undef ftruncate
#undef lseek
#undef write
#undef close
#undef openat

static void cleanup(void) {
    unlink(path);
    unlink(lock);
    rmdir(scratch);
}

static void contents(off_t length) {
    struct stat status;
    CHECK(stat(path, &status) == 0 && status.st_size == length);
    int fd = open(path, O_RDONLY);
    unsigned char bytes[12289];
    CHECK(fd >= 0 && read(fd, bytes, sizeof bytes) == length && close(fd) == 0);
    CHECK(!memcmp(bytes, version, 4));
    for (off_t i = 4; i < length; i++)
        CHECK(!bytes[i]);
}

static void start(uint32_t number, uint32_t limit, int trim, int error, int32_t expected) {
    snprintf(path, sizeof path, "%s/binlog.%u", scratch, number);
    fault = error;
    header = calls = removes = trims = 0;
    CHECK(vn2_call_start(number, limit, trim) == expected);
    CHECK(!allocations && descriptor < 0);
    CHECK(trims == (trim && (expected == VN2_START_READY || expected == VN2_START_CLOSE_FAILED)));
    fault = OK;
}

static void reject(uint32_t number, uint32_t limit, size_t size) {
    vn2_slice data = {version, size};
    void *file = NULL;
    CHECK(vn2_ext_queue_writer_create(number, limit, &data, &file) ==
          VN2_QUEUE_WRITER_CREATE_FAILED);
    CHECK(!file && !allocations && descriptor < 0);
}

/* Reporting no space allows another request to try this number.
 * Require that the first attempt left no file or writer behind. */
static void refusal(int error, int32_t expected) {
    vn2_slice data = {version, 4};
    void *file = NULL;
    snprintf(path, sizeof path, "%s/binlog.9", scratch);
    fault = error;
    header = calls = removes = trims = 0;
    CHECK(vn2_ext_queue_writer_create(9, 4097, &data, &file) == expected);
    CHECK(!file && !allocations && descriptor < 0 && !trims);
    CHECK(removes == (error != FULL_OPEN && error != OPEN));
    if (error == CLEANUP)
        CHECK(unlink(path) == 0);
    CHECK(access(path, F_OK) < 0 && errno == ENOENT);
    fault = OK;
}

int main(void) {
    alarm(10);
    CHECK(mkdtemp(scratch));
    snprintf(lock, sizeof lock, "%s/lock", scratch);
    CHECK(atexit(cleanup) == 0);
    start(1, 4096, 0, OK, VN2_START_CREATE_FAILED);
    CHECK(queue_directory_open(scratch) == 0);
    reject(0, 4, 4);
    reject(UINT32_MAX, 4, 4);
    reject(1, 3, 4);
    reject(1, 2147479553, 4);
    reject(1, 4096, 3);
    start(1, 4096, 0, OK, VN2_START_READY);
    CHECK(calls == 2 && !removes);
    contents(4096);
    start(1, 8192, 1, OK, VN2_START_EXISTS);
    CHECK(!calls && !removes);
    contents(4096);
    CHECK(unlink(path) == 0);
    start(INT32_MAX, 4, 1, OK, VN2_START_READY);
    contents(4);
    CHECK(unlink(path) == 0);
    for (int error = ALLOCATE; error <= PARTIAL_HEADER; error++) {
        start(9, 4097, 1, error, VN2_START_CREATE_FAILED);
        CHECK(removes == (error != ALLOCATE && error != OPEN));
        CHECK(access(path, F_OK) < 0 && errno == ENOENT);
    }
    start(9, 4097, 0, CLEANUP, VN2_START_CREATE_FAILED);
    CHECK(removes == 1 && unlink(path) == 0);
    refusal(FULL_OPEN, VN2_QUEUE_WRITER_CREATE_NO_SPACE);
    refusal(NO_SPACE, VN2_QUEUE_WRITER_CREATE_NO_SPACE);
    refusal(NO_HEADER, VN2_QUEUE_WRITER_CREATE_NO_SPACE);
    refusal(PARTIAL_HEADER, VN2_QUEUE_WRITER_CREATE_NO_SPACE);
    refusal(OPEN, VN2_QUEUE_WRITER_CREATE_FAILED);
    refusal(STALE, VN2_QUEUE_WRITER_CREATE_FAILED);
    refusal(WRITE_ERROR, VN2_QUEUE_WRITER_CREATE_FAILED);
    refusal(FULL_CLOSE, VN2_QUEUE_WRITER_CREATE_FAILED);
    refusal(CLEANUP, VN2_QUEUE_WRITER_CREATE_FAILED);
    start(9, 4097, 0, INTERRUPT, VN2_START_READY);
    CHECK(calls == 6);
    contents(8192);
    CHECK(unlink(path) == 0);
    start(9, 4097, 0, SHORT, VN2_START_READY);
    CHECK(calls == 14);
    contents(8192);
    CHECK(unlink(path) == 0);
    start(9, 8193, 1, TRIM, VN2_START_CLOSE_FAILED);
    contents(12288);
    CHECK(unlink(path) == 0);
    start(9, 4095, 1, CLOSE, VN2_START_CLOSE_FAILED);
    contents(4);
    CHECK(unlink(path) == 0);
    vn2_slice data = {version, 4};
    void *file = NULL;
    header = calls = trims = 0;
    CHECK(vn2_ext_queue_writer_create(9, 4095, &data, &file) == VN2_QUEUE_WRITER_CREATE_CREATED);
    CHECK(file && allocations == 1 && descriptor >= 0);
    struct writer *pending = file;
    CHECK(pending->fd == descriptor && pending->limit == 4095 && pending->used == 4);
    vn2_release_queue_writer(file);
    CHECK(!allocations && descriptor < 0 && !trims);
    contents(4096);
    CHECK(queue_directory_close() == 0);
    puts("exclusive creation, block rounding, trimming, release and failed writes");
}
