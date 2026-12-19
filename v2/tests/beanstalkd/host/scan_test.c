#include "expect.h"
#include "module.h"
#include "queue_directory.h"

#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

enum { OK, OPEN, STREAM, READ, ALLOCATE, CLOSE };
static int fault, live, opens, closes;
static struct dirent current;

static int open_stream(int root, const char *path, int flags) {
    CHECK(root == queue_directory_fd() && root >= 0);
    CHECK(!strcmp(path, ".") && (flags & O_DIRECTORY) && (flags & O_CLOEXEC));
    if (fault == OPEN)
        return -1;
    int fd = openat(root, path, flags);
    CHECK(fd >= 0 && fd != root);
    opens++;
    live++;
    return fd;
}

static int retire(int fd) {
    CHECK(live > 0 && close(fd) == 0);
    live--;
    closes++;
    return 0;
}

static int finish(DIR *reader) {
    CHECK(live > 0 && closedir(reader) == 0);
    live--;
    closes++;
    return fault == CLOSE ? -1 : 0;
}

static struct dirent *read_entry(DIR *reader) {
    CHECK(errno == 0);
    if (fault == READ) {
        errno = EIO;
        return NULL;
    }
    memset(&current, 0, sizeof current);
    struct dirent *e = readdir(reader);
    if (!e)
        return NULL;
    CHECK(strlen(e->d_name) < sizeof current.d_name);
    strcpy(current.d_name, e->d_name);
    return &current;
}

#define openat open_stream
#define fdopendir(fd) (fault == STREAM ? NULL : fdopendir(fd))
#define readdir read_entry
#define malloc(n) (fault == ALLOCATE ? NULL : malloc(n))
#define close retire
#define closedir finish
#include "scan.c"
#undef closedir
#undef close
#undef malloc
#undef readdir
#undef fdopendir
#undef openat

static char scratch[] = "/tmp/vn2-queue-scan-XXXXXXXX";
static char lock[128], path[128];

static void cleanup(void) {
    unlink(path);
    unlink(lock);
    rmdir(scratch);
}

static void first(int error, int32_t expected, uint32_t number) {
    fault = error;
    uint32_t file = 123, hint = 456;
    errno = EIO;
    CHECK(vn2_call_first(&file, &hint) == expected);
    if (expected == VN2_FIRST_FILE)
        CHECK(file == number);
    if (expected == VN2_FIRST_HINT)
        CHECK(hint == number);
    CHECK(live == 0 && opens == closes);
    fault = OK;
}

static void create(const char *name) {
    snprintf(path, sizeof path, "%s/%s", scratch, name);
    int fd = open(path, O_WRONLY | O_CREAT | O_EXCL, 0600);
    CHECK(fd >= 0 && close(fd) == 0);
}

static void independent(void) {
    void *a, *b;
    CHECK(vn2_call_log_scan__open(&a) == VN2_LOG_SCAN__OPEN_OPENED);
    CHECK(vn2_call_log_scan__open(&b) == VN2_LOG_SCAN__OPEN_OPENED);
    CHECK(live == 2 && a != b);
    const void *left = a, *right = b;
    uint32_t file, hint;
    CHECK(vn2_call_log_scan__next(&left, &file, &hint) == VN2_LOG_SCAN__NEXT_SEGMENT);
    CHECK(file == 9);
    errno = EIO;
    CHECK(vn2_call_log_scan__next(&left, &file, &hint) == VN2_LOG_SCAN__NEXT_END);
    file = 0;
    CHECK(vn2_call_log_scan__next(&right, &file, &hint) == VN2_LOG_SCAN__NEXT_SEGMENT);
    CHECK(file == 9);
    vn2_release_queue_scan(a);
    CHECK(live == 1 && vn2_call_log_scan__close(b) == VN2_LOG_SCAN__CLOSE_CLOSED);
    CHECK(live == 0);
}

static void owned_names(void) {
    void *stream;
    CHECK(vn2_ext_queue_scan_open(&stream) == VN2_QUEUE_SCAN_OPEN_OPENED);
    const void *reader = stream;
    vn2_vec first, second;
    CHECK(vn2_ext_queue_scan_read(&reader, &first) == VN2_QUEUE_SCAN_READ_ENTRY);
    CHECK(first.len == strlen(current.d_name) && first.cap == first.len);
    CHECK(first.data != current.d_name && !memcmp(first.data, current.d_name, first.len));
    char saved[sizeof current.d_name];
    strcpy(saved, current.d_name);
    CHECK(vn2_ext_queue_scan_read(&reader, &second) == VN2_QUEUE_SCAN_READ_ENTRY);
    CHECK(strcmp(saved, current.d_name));
    CHECK(second.len == strlen(current.d_name) && second.cap == second.len);
    CHECK(!memcmp(second.data, current.d_name, second.len));
    CHECK(vn2_ext_queue_scan_close(stream) == VN2_QUEUE_SCAN_CLOSE_CLOSED);
    CHECK(!memcmp(first.data, saved, first.len));
    free(vn2_vec_storage(&first, 1));
    free(vn2_vec_storage(&second, 1));
}

int main(void) {
    alarm(10);
    CHECK(mkdtemp(scratch));
    snprintf(lock, sizeof lock, "%s/lock", scratch);
    CHECK(atexit(cleanup) == 0);
    first(OK, VN2_FIRST_OPEN_FAILED, 0);
    CHECK(queue_directory_open(scratch) == 0);
    first(OK, VN2_FIRST_EMPTY, 0);
    first(OPEN, VN2_FIRST_OPEN_FAILED, 0);
    first(STREAM, VN2_FIRST_OPEN_FAILED, 0);
    first(READ, VN2_FIRST_READ_FAILED, 0);
    first(ALLOCATE, VN2_FIRST_READ_FAILED, 0);
    first(CLOSE, VN2_FIRST_CLOSE_FAILED, 0);
    create("binlog.9.tmp");
    first(OK, VN2_FIRST_EMPTY, 0);
    CHECK(unlink(path) == 0);
    create("binlog.009");
    first(OK, VN2_FIRST_HINT, 9);
    CHECK(unlink(path) == 0);
    create("binlog.2147483648");
    first(OK, VN2_FIRST_UNSUPPORTED, 0);
    CHECK(unlink(path) == 0);
    create("binlog.9");
    first(OK, VN2_FIRST_FILE, 9);
    independent();
    owned_names();
    CHECK(live == 0 && opens == closes);
    CHECK(queue_directory_close() == 0);
    first(OK, VN2_FIRST_OPEN_FAILED, 0);
    puts("two independent scans, four file spellings, fault release and five injected failures");
}
