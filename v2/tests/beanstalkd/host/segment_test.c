#include "expect.h"
#include "module.h"
#include "queue_directory.h"

#include <errno.h>
#include <fcntl.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

enum {
    OK, STAT, OPEN, INSPECT, DEVICE, INODE, NEGATIVE, ALLOCATE, INTERRUPT, SHORT,
    EARLY, READ, LONGER, END_ERROR, CLOSE
};
static int fault, descriptor = -1, allocations, calls;
static const unsigned char body[] = {7, 0, 0, 0, 10, 0, 255, 13, 10};
static char scratch[] = "/tmp/vn2-queue-segment-XXXXXXXX";
static char lock[128], path[128];

static int identify(int root, const char *name, struct stat *info, int flags) {
    CHECK(root >= 0 && root == queue_directory_fd() && flags == AT_SYMLINK_NOFOLLOW);
    if (fault == STAT) {
        errno = EACCES;
        return -1;
    }
    return fstatat(root, name, info, flags);
}

static int acquire(int root, const char *name, int flags) {
    CHECK(descriptor < 0 && root == queue_directory_fd());
    CHECK((flags & O_ACCMODE) == O_RDONLY && (flags & O_CLOEXEC));
    CHECK((flags & O_NONBLOCK) && (flags & O_NOFOLLOW));
    if (fault == OPEN) {
        errno = ENOENT;
        return -1;
    }
    descriptor = openat(root, name, flags);
    CHECK(descriptor >= 0);
    return descriptor;
}

static int describe(int fd, struct stat *info) {
    CHECK(fd == descriptor && fstat(fd, info) == 0);
    if (fault == DEVICE)
        info->st_dev ^= 1;
    if (fault == INODE)
        info->st_ino ^= 1;
    if (fault == NEGATIVE)
        info->st_size = -1;
    return fault == INSPECT ? -1 : 0;
}

static int retire(int fd) {
    CHECK(fd >= 0 && fd == descriptor && close(fd) == 0);
    descriptor = -1;
    errno = EINTR;
    return fault == CLOSE ? -1 : 0;
}

static void *allocate(size_t size) {
    CHECK(size == sizeof body);
    if (fault == ALLOCATE)
        return NULL;
    void *p = malloc(size);
    CHECK(p && !allocations);
    allocations++;
    return p;
}

static void release(void *p) {
    if (p) {
        CHECK(allocations == 1);
        allocations--;
    }
    free(p);
}

static ssize_t transfer(int fd, void *out, size_t count) {
    CHECK(fd >= 0 && fd == descriptor && count > 0);
    calls++;
    CHECK(calls <= 12);
    if (fault == INTERRUPT && calls % 2 == 1) {
        errno = EINTR;
        return -1;
    }
    if (fault == EARLY)
        return 0;
    if (fault == READ || (fault == END_ERROR && calls == 2)) {
        errno = EIO;
        return -1;
    }
    if (fault == LONGER && calls == 2) {
        memset(out, 1, 1);
        return 1;
    }
    return read(fd, out, fault == SHORT && count > 2 ? 2 : count);
}

#define fstatat identify
#define openat acquire
#define fstat describe
#define close retire
#define read transfer
#define malloc allocate
#define free release
#include "segment.c"
#undef free
#undef malloc
#undef read
#undef close
#undef fstat
#undef openat
#undef fstatat

static void cleanup(void) {
    unlink(path);
    unlink(lock);
    rmdir(scratch);
}

static void fetch(uint32_t number, uint32_t limit, int error, int32_t expected) {
    fault = error;
    calls = 0;
    vn2_vec out = {0};
    CHECK(vn2_call_fetch(number, limit, &out) == expected);
    if (expected == VN2_FETCH_FOUND) {
        if (number == 0) {
            CHECK(!out.len && !out.cap && !allocations);
        } else {
            CHECK(out.len == sizeof body && out.cap == sizeof body);
            CHECK(!memcmp(out.data, body, sizeof body));
        }
        release(vn2_vec_storage(&out, 1));
    }
    CHECK(allocations == 0 && descriptor < 0);
    fault = OK;
}

static void create(const char *file, int empty) {
    snprintf(path, sizeof path, "%s/%s", scratch, file);
    int fd = open(path, O_WRONLY | O_CREAT | O_EXCL, 0600);
    CHECK(fd >= 0);
    if (!empty)
        CHECK(write(fd, body, sizeof body) == sizeof body);
    CHECK(close(fd) == 0);
}

int main(void) {
    alarm(10);
    CHECK(mkdtemp(scratch));
    snprintf(lock, sizeof lock, "%s/lock", scratch);
    CHECK(atexit(cleanup) == 0);
    fetch(0, 1, OK, VN2_FETCH_FAILED);
    CHECK(queue_directory_open(scratch) == 0);
    fetch(0, 0, OK, VN2_FETCH_MISSING);
    fetch(UINT32_MAX, 0, OK, VN2_FETCH_UNSUPPORTED);
    fetch(0, UINT32_MAX, OK, VN2_FETCH_UNSUPPORTED);
    vn2_vec untouched = {0};
    CHECK(vn2_ext_queue_segment(UINT32_MAX, 0, &untouched) == VN2_QUEUE_SEGMENT_FAILED);
    CHECK(vn2_ext_queue_segment(0, UINT32_MAX, &untouched) == VN2_QUEUE_SEGMENT_FAILED);
    create("binlog.0", 1);
    fetch(0, 0, OK, VN2_FETCH_FOUND);
    CHECK(unlink(path) == 0);
    CHECK(link(lock, path) == 0);
    fetch(0, 0, OK, VN2_FETCH_FAILED);
    CHECK(unlink(path) == 0 && symlink(lock, path) == 0);
    fetch(0, 0, OK, VN2_FETCH_FAILED);
    CHECK(unlink(path) == 0 && mkfifo(path, 0600) == 0);
    fetch(0, 0, OK, VN2_FETCH_FAILED);
    CHECK(unlink(path) == 0);
    create("binlog.2147483647", 0);
    fetch(INT32_MAX, sizeof body, OK, VN2_FETCH_FOUND);
    CHECK(unlink(path) == 0);
    create("binlog.17", 0);
    fetch(17, sizeof body - 1, OK, VN2_FETCH_TOO_LARGE);
    CHECK(calls == 0);
    fetch(17, sizeof body, INTERRUPT, VN2_FETCH_FOUND);
    CHECK(calls == 4);
    fetch(17, 4096, SHORT, VN2_FETCH_FOUND);
    CHECK(calls == 6);
    for (int error = STAT; error <= CLOSE; error++)
        if (error != INTERRUPT && error != SHORT)
            fetch(17, sizeof body, error, VN2_FETCH_FAILED);
    fetch(17, INT32_MAX, OK, VN2_FETCH_FOUND);
    CHECK(queue_directory_close() == 0);
    puts("empty, binary, interrupted and short reads, a size limit and failed transfers");
}
