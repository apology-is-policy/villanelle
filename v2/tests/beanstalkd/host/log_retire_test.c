#include "expect.h"
#include "module.h"
#include "queue_directory.h"

#include <errno.h>
#include <fcntl.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

static char scratch[] = "/tmp/vn2-retire.XXXXXX";
static const char *names[] = {
    "binlog.0", "binlog.2", "binlog.8", "binlog.10",
    "binlog.11", "binlog.12", "binlog.13"
};
static unsigned calls, due, skipped, checks;
static int reject_stat;

static int describe(int dir, const char *name, struct stat *info, int flags) {
    CHECK(dir >= 0 && dir == queue_directory_fd() && flags == AT_SYMLINK_NOFOLLOW);
    ++checks;
    int result = fstatat(dir, name, info, flags);
    if (reject_stat) {
        errno = EIO;
        return -1;
    }
    return result;
}

/* Compare every name, including the first after a failed unlink. */
static int remove_segment(int dir, const char *name, int flags) {
    CHECK(dir >= 0 && dir == queue_directory_fd() && flags == 0);
    CHECK(due < 7 && !strcmp(name, names[due]));
    ++calls;
    if (calls == skipped) {
        errno = EIO;
        return -1;
    }
    ++due;
    return unlinkat(dir, name, flags);
}

#define fstatat describe
#define unlinkat remove_segment
#include "retire.c"
#undef unlinkat
#undef fstatat

static void cleanup(void) {
    queue_directory_close();
    int dir = open(scratch, O_RDONLY | O_DIRECTORY);
    if (dir < 0) return;
    for (unsigned i = 0; i < 7; ++i) unlinkat(dir, names[i], 0);
    unlinkat(dir, "binlog.00", 0);
    unlinkat(dir, "binlog.2147483646", 0);
    unlinkat(dir, "binlog.0", AT_REMOVEDIR);
    unlinkat(dir, "lock", 0);
    close(dir);
    rmdir(scratch);
}

static void create(const char *name, unsigned char byte) {
    int fd = openat(queue_directory_fd(), name, O_CREAT | O_EXCL | O_WRONLY, 0400);
    CHECK(fd >= 0 && write(fd, &byte, 1) == 1 && close(fd) == 0);
}

static void remains(const char *name, unsigned char expected) {
    unsigned char byte = 0;
    int fd = openat(queue_directory_fd(), name, O_RDONLY | O_NOFOLLOW);
    CHECK(fd >= 0 && read(fd, &byte, 1) == 1 && byte == expected);
    CHECK(read(fd, &byte, 1) == 0 && close(fd) == 0);
}

static void rejected(void) {
    CHECK(vn2_ext_queue_retire(0, 1) == VN2_QUEUE_RETIRE_FAILED);
    CHECK(calls == 0);
}

static void refused_names(void) {
    int dir = queue_directory_fd();
    rejected();
    CHECK(linkat(dir, "lock", dir, names[0], 0) == 0);
    rejected();
    CHECK(unlinkat(dir, names[0], 0) == 0);
    CHECK(symlinkat("lock", dir, names[0]) == 0);
    rejected();
    CHECK(unlinkat(dir, names[0], 0) == 0);
    CHECK(mkfifoat(dir, names[0], 0600) == 0);
    rejected();
    CHECK(unlinkat(dir, names[0], 0) == 0);
    CHECK(mkdirat(dir, names[0], 0700) == 0);
    rejected();
    CHECK(unlinkat(dir, names[0], AT_REMOVEDIR) == 0);
    create(names[0], 55);
    reject_stat = 1;
    rejected();
    reject_stat = 0;
    CHECK(checks == 6);
    CHECK(vn2_ext_queue_retire(0, 0) == VN2_QUEUE_RETIRE_FAILED);
    CHECK(vn2_ext_queue_retire(2, 1) == VN2_QUEUE_RETIRE_FAILED);
    CHECK(vn2_ext_queue_retire(0, UINT32_MAX) == VN2_QUEUE_RETIRE_FAILED);
    CHECK(checks == 6 && calls == 0);
    remains(names[0], 55);
    CHECK(unlinkat(dir, names[0], 0) == 0);
    create("binlog.2147483646", 135);
    const char *saved = names[0];
    names[0] = "binlog.2147483646";
    CHECK(vn2_ext_queue_retire(INT32_MAX - 1, INT32_MAX) == VN2_QUEUE_RETIRE_REMOVED);
    CHECK(calls == 1 && due == 1 && checks == 7);
    struct stat status;
    CHECK(fstatat(dir, names[0], &status, AT_SYMLINK_NOFOLLOW) < 0 && errno == ENOENT);
    names[0] = saved;
}

static void resume_at(unsigned keep, unsigned stop) {
    const uint32_t ids[] = {0, 2, 8, 10, 11, 12, 13};
    for (unsigned i = 0; i < 7; ++i) create(names[i], 5 + i);
    uint32_t *data = malloc(3 * sizeof *data);
    CHECK(data);
    memcpy(data, ids, 3 * sizeof *data);
    vn2_vec numbers = {data, 3, 3};
    uint32_t first, number, pending, before, next, left;
    uint8_t failed;
    __typeof__(numbers.len) originals;
    calls = due = checks = 0;
    skipped = stop;
    int tag = vn2_call_resume(&numbers, 10, 12, keep < 6 ? ids[keep] : 7,
                              &first, &failed, &number, &pending, &before,
                              &next, &left, &originals);
    unsigned removed = keep < 6 ? keep : 0;
    if (keep == 6) {
        CHECK(tag == VN2_RESUME_INCONSISTENT);
    } else {
        unsigned past = stop ? stop - 1 : keep;
        CHECK(tag == VN2_RESUME_SEEN && first == past && failed == !!stop);
        CHECK(number == (stop ? ids[past] : 0) && pending == ids[past]);
        CHECK(before == 5 - past && next == keep - past && left == 5 - keep);
        CHECK(originals == (keep < 3 ? 3 : 0));
    }
    CHECK(calls == removed + !!stop && due == removed && checks == calls);
    int dir = queue_directory_fd();
    for (unsigned i = 0; i < 7; ++i) {
        if (i < removed) {
            struct stat status;
            CHECK(fstatat(dir, names[i], &status, AT_SYMLINK_NOFOLLOW) < 0 && errno == ENOENT);
        } else {
            remains(names[i], 5 + i);
            CHECK(unlinkat(dir, names[i], 0) == 0);
        }
    }
    remains("binlog.00", 99);
}

int main(void) {
    CHECK(mkdtemp(scratch) && atexit(cleanup) == 0);
    rejected();
    CHECK(queue_directory_open(scratch) == 0);
    create("binlog.00", 99);
    refused_names();
    unsigned trials = 0;
    for (unsigned keep = 0; keep < 6; ++keep)
        for (unsigned stop = 0; stop <= keep; ++stop) {
            resume_at(keep, stop);
            ++trials;
        }
    resume_at(6, 0);
    CHECK(trials == 21 && queue_directory_close() == 0);
    rejected();
    puts("22 file histories, 15 retries, one gap and rejected names");
}
