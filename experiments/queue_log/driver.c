/* The same typed calls, host writer, preallocation and clock drive both encoders. */
#include "module.h"
#include "queue_directory.h"

#include <stdio.h>
#include <stdlib.h>
#include <sys/uio.h>
#include <time.h>
#include <unistd.h>

#define REQUIRE(x) do { if (!(x)) { fprintf(stderr, "failed: %s\n", #x); exit(1); } } while (0)
typedef vn2_struct_log_record__record record;

int32_t rust_update(const void **, const record *);
int32_t rust_full(const void **, const record *, const vn2_string *, const vn2_slice *);

static unsigned char payload[65535];
static uint64_t writes, commits, transferred, borrowed;

/* Only the instrumented build redirects the two system calls here. */
ssize_t measured_writev(int fd, const struct iovec *vec, int count) {
    ssize_t n = writev(fd, vec, count);
    writes++;
    if (n > 0) {
        transferred += (uint64_t)n;
        size_t left = (size_t)n;
        for (int i = 0; i < count && left; i++) {
            size_t k = left < vec[i].iov_len ? left : vec[i].iov_len;
            if (vec[i].iov_base == payload)
                borrowed += k;
            left -= k;
        }
    }
    return n;
}

ssize_t measured_pwrite(int fd, const void *buf, size_t count, off_t offset) {
    ssize_t n = pwrite(fd, buf, count, offset);
    commits++;
    if (n > 0)
        transferred += (uint64_t)n;
    return n;
}

/* These wrappers run only in the separate counted binary. */
typedef union {
    max_align_t alignment;
    uint64_t size;
} Header;
static uint64_t live, peak, requested, calls;

static uint64_t copied, moved;
void observe_cpy(uint64_t n) { copied += n; }
void observe_move(uint64_t n) { moved += n; }

void *vn2_m_realloc(void *old, uint64_t n) {
    if (n > SIZE_MAX - sizeof(Header)) {
        abort();
    }
    Header *before = old ? (Header *)old - 1 : NULL;
    uint64_t gone = before ? before->size : 0;
    Header *p = realloc(before, sizeof(Header) + n);
    if (!p) {
        abort();
    }
    p->size = n;
    live = live - gone + n;
    if (live > peak) {
        peak = live;
    }
    requested += n;
    calls++;
    return p + 1;
}

void *vn2_m_malloc(uint64_t n) {
    return vn2_m_realloc(NULL, n);
}

void vn2_m_free(void *ptr) {
    if (ptr) {
        Header *p = (Header *)ptr - 1;
        live -= p->size;
        free(p);
    }
}

/* Each process runs one workload on one thread. Keep this vector only
 * across that workload, including its initial allocation and final free. */
static vn2_vec scratch;

static int32_t reuse_update(const void **file, const record *job) {
    return vn2_call_log_append__update_using(file, job, &scratch);
}

static int32_t reuse_full(const void **file, const record *job,
                          const vn2_string *name, const vn2_slice *body) {
    return vn2_call_log_append__full_using(file, job, name, body, &scratch);
}

static void release_header(int counted) {
    void *base = vn2_vec_storage(&scratch, sizeof(unsigned char));
    if (counted)
        vn2_m_free(base);
    else
        free(base);
    scratch = (vn2_vec){0};
}

static uint64_t now(void) {
    struct timespec t;
    REQUIRE(clock_gettime(CLOCK_MONOTONIC, &t) == 0);
    return (uint64_t)t.tv_sec * 1000000000 + (uint64_t)t.tv_nsec;
}

void run_appends(const char *dir, int mode, int counted, int updates, uint32_t length, uint32_t count,
                 uint64_t out[10]) {
    REQUIRE(length <= sizeof payload && count && count <= 16384);
    uint32_t limit = 4 + (updates ? 93 + length + count * 84 : (93 + length) * count);
    void *handle = NULL;
    REQUIRE(queue_directory_open(dir) == 0);
    REQUIRE(vn2_call_log_writer__create(1, limit, &handle) == VN2_LOG_WRITER__CREATE_CREATED);
    const void *file = handle;
    for (uint32_t i = 0; i < length; i++)
        payload[i] = (unsigned char)(i * 197 + 255);
    vn2_slice body = {payload, length};
    vn2_string name = {"default", 7, 0};
    record job = {
        .id = 1, .priority = 17, .ttr = INT64_C(45000000000),
        .size = length + 2, .created = INT64_C(1700000000000000000), .state = 1
    };
    int32_t (*full)(const void **, const record *, const vn2_string *, const vn2_slice *) =
        mode == 2 ? reuse_full : mode == 1 ? rust_full : vn2_call_log_append__full;
    int32_t (*update)(const void **, const record *) =
        mode == 2 ? reuse_update : mode == 1 ? rust_update : vn2_call_log_append__update;

    /* Invalid records must fail before using any part of the file. */
    record bad = job;
    bad.id = 0;
    REQUIRE(update(&file, &bad) == VN2_LOG_APPEND__UPDATE_INVALID);
    REQUIRE(full(&file, &bad, &name, &body) == VN2_LOG_APPEND__FULL_INVALID);
    bad = job;
    bad.state = 5;
    REQUIRE(update(&file, &bad) == VN2_LOG_APPEND__UPDATE_INVALID);
    REQUIRE(full(&file, &bad, &name, &body) == VN2_LOG_APPEND__FULL_INVALID);
    bad.state = 0;
    REQUIRE(full(&file, &bad, &name, &body) == VN2_LOG_APPEND__FULL_INVALID);
    bad = job;
    bad.size = 1;
    REQUIRE(update(&file, &bad) == VN2_LOG_APPEND__UPDATE_INVALID);
    REQUIRE(full(&file, &bad, &name, &body) == VN2_LOG_APPEND__FULL_INVALID);
    bad.size = UINT32_C(2147483648);
    REQUIRE(update(&file, &bad) == VN2_LOG_APPEND__UPDATE_INVALID);
    bad.size = job.size + 1;
    REQUIRE(full(&file, &bad, &name, &body) == VN2_LOG_APPEND__FULL_INVALID);
    const char long_name[201] = {[0 ... 200] = 'a'};
    const vn2_string invalid[] = {{"", 0, 0}, {"-a", 2, 0}, {"a ", 2, 0}, {long_name, 201, 0}};
    for (size_t i = 0; i < sizeof invalid / sizeof *invalid; i++)
        REQUIRE(full(&file, &job, &invalid[i], &body) == VN2_LOG_APPEND__FULL_INVALID);

    REQUIRE(!scratch.len);
    release_header(counted);
    if (updates)
        REQUIRE(vn2_call_log_append__full(&file, &job, &name, &body) == VN2_LOG_APPEND__FULL_WRITTEN);
    REQUIRE(!live);
    peak = requested = calls = copied = moved = 0;
    writes = commits = transferred = borrowed = 0;

    uint64_t start = now();
    if (updates) {
        job.state = 3;
        for (uint32_t i = 0; i < count; i++) {
            job.priority = 91 + i;
            job.buries = job.reserves = 1 + i;
            REQUIRE(update(&file, &job) == VN2_LOG_APPEND__UPDATE_WRITTEN);
        }
    } else {
        for (uint32_t i = 0; i < count; i++) {
            job.id = 1 + i;
            job.priority = 17 + i;
            REQUIRE(full(&file, &job, &name, &body) == VN2_LOG_APPEND__FULL_WRITTEN);
        }
    }
    if (mode == 2)
        release_header(counted);
    out[0] = now() - start;
    REQUIRE(!live);
    out[1] = calls;
    out[2] = peak;
    out[3] = requested;
    out[4] = copied;
    out[5] = moved;
    out[6] = writes;
    out[7] = commits;
    out[8] = transferred;
    out[9] = borrowed;
    REQUIRE(update(&file, &job) == VN2_LOG_APPEND__UPDATE_NO_SPACE);
    REQUIRE(full(&file, &job, &name, &body) == VN2_LOG_APPEND__FULL_NO_SPACE);
    release_header(counted);
    REQUIRE(!live);
    REQUIRE(vn2_call_log_writer__close(handle, 1) == VN2_LOG_WRITER__CLOSE_CLOSED);
    REQUIRE(queue_directory_close() == 0);
}
