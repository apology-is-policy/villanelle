/* Fail before each byte of a put or deletion, or at the final guard.
 * Check both owners of the byte position and the actual file after close. */
#include "expect.h"
#include "module.h"
#include "queue_directory.h"
#include "queue_writer.h"

#include <errno.h>
#include <fcntl.h>
#include <string.h>
#include <sys/uio.h>
#include <unistd.h>

static char scratch[] = "/tmp/vn2-queue-spend-XXXXXXXX";
static char lock[128], path[128];
static const unsigned char payload[] = {'a', 0, 255, 'b'};
static const vn2_slice body = {payload, 4};
static const vn2_string tube = {"default", 7, 0};

enum { PUT = 97, DELETE_SIZE = 84, LIMIT = 4 + PUT + DELETE_SIZE };
static int remaining, calls, commits;

static ssize_t transfer(int fd, const struct iovec *vec, int count) {
    CHECK(count > 0 && count <= 4 && ++calls <= 4);
    if (remaining < 0)
        return writev(fd, vec, count);
    if (!remaining) {
        errno = EIO;
        return -1;
    }
    struct iovec parts[4];
    int n = 0;
    for (; n < count && remaining; ++n) {
        parts[n] = vec[n];
        if (parts[n].iov_len > (size_t)remaining)
            parts[n].iov_len = (size_t)remaining;
        remaining -= (int)parts[n].iov_len;
    }
    return writev(fd, parts, n);
}

static ssize_t commit(int fd, const void *byte, size_t count, off_t offset) {
    CHECK(++commits <= 2 && count == 1 && (offset == 4 || offset == 4 + PUT));
    if (remaining == 0) {
        errno = EIO;
        return -1;
    }
    CHECK(remaining < 0);
    return pwrite(fd, byte, count, offset);
}

#define writev transfer
#define pwrite commit
#include "append.c"
#undef pwrite
#undef writev

static void cleanup(void) {
    unlink(path);
    unlink(lock);
    rmdir(scratch);
}

static void expected(unsigned char *want, size_t used) {
    want[0] = 7;
    if (used >= 4 + PUT) {
        want[4] = 7;
        memcpy(want + 8, "default", 7);
        want[15] = 9;
        want[15 + 32] = 6;
        want[15 + 76] = 1;
        memcpy(want + 95, payload, 4);
        memcpy(want + 99, "\r\n", 2);
    }
    if (used == LIMIT) {
        want[105] = 9;
        want[105 + 32] = 6;
    }
}

static void contents(size_t used) {
    unsigned char want[LIMIT] = {0};
    expected(want, used);
    unsigned char bytes[LIMIT + 1];
    int fd = open(path, O_RDONLY);
    CHECK(fd >= 0 && read(fd, bytes, sizeof bytes) == (ssize_t)used && close(fd) == 0);
    CHECK(!memcmp(bytes, want, used) && unlink(path) == 0);
}

/* Read before close too. A cut before the first byte leaves padding.
 * After any other cut the guard must still cover the incomplete record. */
static void pending(unsigned used, int at) {
    unsigned char bytes[LIMIT], want[LIMIT] = {0};
    CHECK(at >= 0 && (unsigned)at <= LIMIT - used);
    expected(want, LIMIT);
    if (at)
        want[used] = 255;
    memset(want + used + at, 0, LIMIT - used - (unsigned)at);
    int fd = open(path, O_RDONLY);
    CHECK(fd >= 0 && read(fd, bytes, LIMIT) == LIMIT && close(fd) == 0);
    CHECK(!memcmp(bytes, want, LIMIT));
}

static void check(const vn2_struct_log_slot__slot *s, unsigned used, int failed) {
    const struct writer *file = s->file;
    CHECK(file && file->limit == LIMIT && file->used == used && file->failed == failed);
    CHECK(s->used == used && s->reserved == LIMIT - used);
    vn2_struct_log_space__segment got;
    CHECK(vn2_call_log_slot__read(s, LIMIT, &got) == VN2_LOG_SLOT__READ_FOUND);
    CHECK(got.limit == LIMIT && got.used == used && got.reserved == LIMIT - used);
}

enum operation { PUT_FAIL, DELETE_FAIL, SUCCESS };

static void trial(enum operation op, int at) {
    vn2_struct_log_slot__slot s;
    CHECK(vn2_call_log_slot__restore(1, LIMIT, 0, 1, &s) == VN2_LOG_SLOT__RESTORE_CREATED);
    int fd = ((struct writer *)s.file)->fd;
    CHECK(s.used == 4 && !s.reserved && fcntl(fd, F_GETFD) >= 0);
    vn2_struct_log_record__record r = {.id = 9, .size = 6, .state = 1};
    vn2_vec header = {0};
    vn2_struct_log_space__segment area = {LIMIT, 4, PUT + DELETE_SIZE - 1};
    calls = commits = 0;
    CHECK(vn2_call_log_slot__adjust(&s, LIMIT, &area) == VN2_LOG_SLOT__ADJUST_STORED);
    CHECK(vn2_call_log_spend__full(&s, LIMIT, &r, &tube, &body, &header)
          == VN2_LOG_SPEND__FULL_INCONSISTENT);
    CHECK(!calls && !commits && s.used == 4 && s.reserved == area.reserved);
    area.reserved++;
    CHECK(vn2_call_log_slot__adjust(&s, LIMIT, &area) == VN2_LOG_SLOT__ADJUST_STORED);
    check(&s, 4, 0);
    remaining = op == PUT_FAIL ? at : -1;
    int32_t result = vn2_call_log_spend__full(&s, LIMIT, &r, &tube, &body, &header);
    unsigned used = 4;
    if (op == PUT_FAIL) {
        CHECK(result == VN2_LOG_SPEND__FULL_FAILED && commits == (at == PUT));
    } else {
        CHECK(result == VN2_LOG_SPEND__FULL_WRITTEN && commits == 1);
        used += PUT;
        check(&s, used, 0);
        r.state = 0;
        remaining = op == DELETE_FAIL ? at : -1;
        result = vn2_call_log_spend__update(&s, LIMIT, &r, &header);
        if (op == DELETE_FAIL) {
            CHECK(result == VN2_LOG_SPEND__UPDATE_FAILED && commits == 1 + (at == DELETE_SIZE));
        } else {
            CHECK(result == VN2_LOG_SPEND__UPDATE_WRITTEN && commits == 2);
            used += DELETE_SIZE;
        }
    }
    check(&s, used, op != SUCCESS);
    if (op != SUCCESS) {
        CHECK(!remaining);
        pending(used, at);
        int before = calls;
        remaining = -1;
        if (op == PUT_FAIL)
            CHECK(vn2_call_log_spend__full(&s, LIMIT, &r, &tube, &body, &header)
                  == VN2_LOG_SPEND__FULL_FAILED);
        else
            CHECK(vn2_call_log_spend__update(&s, LIMIT, &r, &header)
                  == VN2_LOG_SPEND__UPDATE_FAILED);
        CHECK(calls == before);
        pending(used, at);
        check(&s, used, 1);
    }
    free(vn2_vec_storage(&header, 1));
    CHECK(vn2_call_log_slot__close(&s, op == SUCCESS) == VN2_LOG_SLOT__CLOSE_CLOSED);
    CHECK(fcntl(fd, F_GETFD) == -1 && errno == EBADF);
    contents(used);
}

int main(void) {
    CHECK(mkdtemp(scratch) && atexit(cleanup) == 0);
    snprintf(path, sizeof path, "%s/binlog.1", scratch);
    snprintf(lock, sizeof lock, "%s/lock", scratch);
    CHECK(queue_directory_open(scratch) == 0);
    trial(SUCCESS, 0);
    for (int i = 0; i <= PUT; i++)
        trial(PUT_FAIL, i);
    for (int i = 0; i <= DELETE_SIZE; i++)
        trial(DELETE_FAIL, i);
    CHECK(queue_directory_close() == 0);
    puts("one put and deletion, 183 interrupted writes and every last complete prefix");
    return 0;
}
