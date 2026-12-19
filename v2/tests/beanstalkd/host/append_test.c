#include "expect.h"
#include "module.h"
#include "queue_directory.h"

#include <errno.h>
#include <fcntl.h>
#include <string.h>
#include <sys/uio.h>
#include <unistd.h>

static char scratch[] = "/tmp/vn2-queue-append-XXXXXXXX";
static char lock[128], path[128];
static const unsigned char payload[] = {'a', 0, 255, 'b'};
static const vn2_slice body = {payload, 4};
static const vn2_string tube = {"default", 7, 0};
static int fault, calls, commits;
static size_t cut;

enum { OK, INTERRUPT, SHORT, ZERO, FAIL, RETRY_LAST, EMPTY_LAST, FAIL_LAST };

static ssize_t transfer(int fd, const struct iovec *vec, int count) {
    CHECK(fd >= 0 && count >= 1 && count <= 4 && ++calls <= 110);
    for (int i = 0; i < count; i++)
        CHECK(vec[i].iov_len > 0 && vec[i].iov_len <= 97);
    if (count >= 3 && vec[count - 2].iov_len == 4)
        CHECK(vec[count - 2].iov_base == payload);
    if (count == 4 || (count == 2 && vec[1].iov_len == 83)) {
        CHECK(vec[0].iov_len == 1 && *(unsigned char *)vec[0].iov_base == 255);
    }
    if (fault == INTERRUPT && calls == 1) {
        errno = EINTR;
        return -1;
    }
    if (fault == ZERO)
        return 0;
    if (fault == FAIL && !cut) {
        errno = EIO;
        return -1;
    }
    if (cut) {
        struct iovec parts[4];
        size_t left = cut;
        int n = 0;
        for (; n < count && left; n++) {
            parts[n] = vec[n];
            if (parts[n].iov_len > left)
                parts[n].iov_len = left;
            left -= parts[n].iov_len;
        }
        if (fault != SHORT)
            cut = 0;
        return writev(fd, parts, n);
    }
    return writev(fd, vec, count);
}

static ssize_t finish(int fd, const void *byte, size_t count, off_t offset) {
    CHECK(++commits <= 3 && fd >= 0 && byte && count == 1);
    CHECK(offset == 4 || offset == 101);
    CHECK(*(const unsigned char *)byte == 7 || *(const unsigned char *)byte == 0);
    if (fault == RETRY_LAST && commits == 1) {
        errno = EINTR;
        return -1;
    }
    if (fault == EMPTY_LAST)
        return 0;
    if (fault == FAIL_LAST) {
        errno = EIO;
        return -1;
    }
    return pwrite(fd, byte, count, offset);
}

#define writev transfer
#define pwrite finish
#include "append.c"
#undef pwrite
#undef writev

static void cleanup(void) {
    unlink(path);
    unlink(lock);
    rmdir(scratch);
}

/* Independent bytes for the one record in the script. */
static size_t frame(unsigned char *out, int short_form, unsigned size, unsigned state) {
    unsigned char *r = out + (short_form ? 4 : 11);
    if (!short_form) {
        out[0] = 7;
        memcpy(out + 4, "default", 7);
    }
    r[0] = 1;
    r[8] = 42;
    r[25] = 202;
    r[26] = 154;
    r[27] = 59;
    r[32] = size;
    r[40] = 1;
    r[76] = state;
    if (short_form)
        return 84;
    memcpy(r + 80, payload, size - 2);
    memcpy(r + 80 + size - 2, "\r\n", 2);
    return 91 + size;
}

enum { EMPTY, FULL, NO_BODY, UPDATE, BOTH };

static void contents(int expected) {
    unsigned char want[185] = {7};
    size_t size = 4;
    if (expected == FULL || expected == BOTH)
        size += frame(want + size, 0, 6, 1);
    if (expected == NO_BODY)
        size += frame(want + size, 0, 2, 1);
    if (expected == UPDATE || expected == BOTH)
        size += frame(want + size, 1, 6, 0);
    int fd = open(path, O_RDONLY);
    unsigned char bytes[186];
    CHECK(fd >= 0 && read(fd, bytes, sizeof bytes) == (ssize_t)size && close(fd) == 0);
    CHECK(!memcmp(bytes, want, size));
    CHECK(unlink(path) == 0);
}

static void single(uint32_t limit, int form, int error, size_t step, int32_t result, int writes) {
    calls = commits = 0;
    fault = error;
    cut = step;
    int short_form = form == UPDATE;
    vn2_slice data = form == NO_BODY ? (vn2_slice){NULL, 0} : body;
    CHECK(vn2_call_store(limit, 1, data.len + 2, short_form ? 0 : 1,
                         short_form, &tube, &data) == result);
    CHECK(writes == calls);
    CHECK(commits == (error == RETRY_LAST ? 2 : writes && error != ZERO));
    contents(result == VN2_STORE_WRITTEN ? form : EMPTY);
}

static void sequence(uint32_t limit, int error, size_t step, int release) {
    void *handle = NULL;
    CHECK(vn2_call_log_writer__create(1, limit, &handle) == VN2_LOG_WRITER__CREATE_CREATED);
    const void *file = handle;
    vn2_struct_log_record__record r = {
        .id = 1, .priority = 42, .ttr = 1000000000, .size = 6, .created = 1, .state = 1
    };
    calls = commits = cut = 0;
    fault = OK;
    vn2_slice empty = {NULL, 0};
    CHECK(vn2_ext_queue_writer_append(&file, &empty, &body, &empty) ==
          VN2_QUEUE_WRITER_APPEND_FAILED);
    CHECK(!calls);
    CHECK(vn2_call_log_append__full(&file, &r, &tube, &body) == VN2_LOG_APPEND__FULL_WRITTEN);
    CHECK(calls == 1);
    fault = error;
    cut = step;
    if (error == FAIL || error == FAIL_LAST || error == EMPTY_LAST) {
        CHECK(vn2_call_log_append__full(&file, &r, &tube, &body) == VN2_LOG_APPEND__FULL_FAILED);
        CHECK(calls == (step ? 3 : 2));
        CHECK(commits == (error == FAIL ? 1 : 2));
        int before = calls;
        fault = OK;
        CHECK(vn2_call_log_append__update(&file, &r) == VN2_LOG_APPEND__UPDATE_FAILED);
        CHECK(calls == before);
    } else {
        /* The second full record cannot fit. A short update still can. */
        CHECK(vn2_call_log_append__full(&file, &r, &tube, &body) == VN2_LOG_APPEND__FULL_NO_SPACE);
        CHECK(calls == 1);
        r.state = 0;
        CHECK(vn2_call_log_append__update(&file, &r) == VN2_LOG_APPEND__UPDATE_WRITTEN);
        CHECK(vn2_call_log_append__update(&file, &r) == VN2_LOG_APPEND__UPDATE_NO_SPACE);
        CHECK(calls == 2);
    }
    if (release)
        vn2_release_queue_writer(handle);
    else
        CHECK(vn2_call_log_writer__close(handle, error == OK) == VN2_LOG_WRITER__CLOSE_CLOSED);
    contents(error == OK ? BOTH : FULL);
}

int main(void) {
    alarm(10);
    CHECK(mkdtemp(scratch));
    snprintf(lock, sizeof lock, "%s/lock", scratch);
    snprintf(path, sizeof path, "%s/binlog.1", scratch);
    CHECK(atexit(cleanup) == 0);
    CHECK(queue_directory_open(scratch) == 0);
    single(101, FULL, OK, 0, VN2_STORE_WRITTEN, 1);
    single(97, NO_BODY, OK, 0, VN2_STORE_WRITTEN, 1);
    single(88, UPDATE, OK, 0, VN2_STORE_WRITTEN, 1);
    single(87, UPDATE, OK, 0, VN2_STORE_NO_SPACE, 0);
    single(94, FULL, OK, 0, VN2_STORE_NO_SPACE, 0);
    single(98, FULL, OK, 0, VN2_STORE_NO_SPACE, 0);
    single(100, FULL, OK, 0, VN2_STORE_NO_SPACE, 0);
    single(4096, FULL, INTERRUPT, 0, VN2_STORE_WRITTEN, 2);
    single(4096, FULL, ZERO, 0, VN2_STORE_FAILED, 1);
    single(4096, FULL, SHORT, 1, VN2_STORE_WRITTEN, 97);
    single(4096, FULL, SHORT, 91, VN2_STORE_WRITTEN, 2);
    single(4096, FULL, SHORT, 93, VN2_STORE_WRITTEN, 2);
    single(4096, FULL, SHORT, 95, VN2_STORE_WRITTEN, 2);
    single(4096, FULL, SHORT, 96, VN2_STORE_WRITTEN, 2);
    single(4096, FULL, RETRY_LAST, 0, VN2_STORE_WRITTEN, 1);
    single(4096, UPDATE, EMPTY_LAST, 0, VN2_STORE_FAILED, 1);
    single(4096, FULL, FAIL_LAST, 0, VN2_STORE_FAILED, 1);
    sequence(185, OK, 0, 0);
    sequence(4096, FAIL_LAST, 0, 0);
    sequence(4096, EMPTY_LAST, 0, 1);
    for (size_t n = 0; n < 97; n++)
        sequence(4096, FAIL, n, n % 2);
    CHECK(queue_directory_close() == 0);
    puts("full and short appends, capacity checks and 97 cuts before a failed write");
}
