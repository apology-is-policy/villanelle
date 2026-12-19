/* Run the compiled scan twice on a changing directory. A failed
 * stream must be closed before another read can start. */
#include "expect.h"
#include "module.h"
#include "queue_directory.h"

#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <string.h>
#include <unistd.h>

static int reads, closes, fail_read, fail_close;

static struct dirent *next_entry(DIR *reader) {
    if (++reads == fail_read) {
        errno = EIO;
        return NULL;
    }
    return readdir(reader);
}

static int finish(DIR *reader) {
    CHECK(closedir(reader) == 0);
    closes++;
    return fail_close ? -1 : 0;
}

#define readdir next_entry
#define closedir finish
#include "scan.c"
#undef closedir
#undef readdir

static char scratch[] = "/tmp/vn2-queue-catalog-XXXXXXXX";
static char paths[96][128];
static size_t created;

static void cleanup(void) {
    while (created)
        unlink(paths[--created]);
    char lock[128];
    snprintf(lock, sizeof lock, "%s/lock", scratch);
    unlink(lock);
    rmdir(scratch);
}

static void create(const char *name) {
    CHECK(created < sizeof paths / sizeof *paths);
    int n = snprintf(paths[created], sizeof *paths, "%s/%s", scratch, name);
    CHECK(n > 0 && (size_t)n < sizeof *paths);
    int fd = open(paths[created], O_WRONLY | O_CREAT | O_EXCL, 0600);
    CHECK(fd >= 0);
    created++;
    CHECK(close(fd) == 0);
}

static void remove_last(void) {
    CHECK(created && unlink(paths[created - 1]) == 0);
    created--;
}

static void catalog(int32_t expected, uint32_t next, size_t count, const uint32_t *numbers) {
    vn2_vec list = {0};
    uint32_t following = 0;
    reads = closes = 0;
    CHECK(vn2_call_read(&list, &following) == expected);
    CHECK(closes == (expected == VN2_READ_OPEN_FAILED ? 0 : 1));
    if (fail_read)
        CHECK(reads == fail_read);
    if (expected == VN2_READ_ORDERED) {
        CHECK(following == next && list.len == count);
        CHECK(!count || !memcmp(numbers, list.data, count * sizeof *numbers));
        free(vn2_vec_storage(&list, sizeof *numbers));
    }
}

int main(void) {
    alarm(12);
    CHECK(mkdtemp(scratch));
    CHECK(atexit(cleanup) == 0);
    catalog(VN2_READ_OPEN_FAILED, 0, 0, NULL);
    CHECK(queue_directory_open(scratch) == 0);
    catalog(VN2_READ_ORDERED, 1, 0, NULL);
    create("binlog.0023");
    create("binlog.+9");
    create("binlog.400.tmp");
    catalog(VN2_READ_ORDERED, 24, 0, NULL);
    create("binlog.10");
    create("binlog.0");
    create("binlog.2");
    const uint32_t three[] = {0, 2, 10};
    catalog(VN2_READ_ORDERED, 24, 3, three);
    create("binlog.2147483648");
    catalog(VN2_READ_UNSUPPORTED, 0, 0, NULL);
    remove_last();
    create("binlog.2147483647");
    catalog(VN2_READ_EXHAUSTED, 0, 0, NULL);
    remove_last();
    catalog(VN2_READ_ORDERED, 24, 3, three);

    /* Cross a sorting run boundary and leave conspicuous gaps. */
    uint32_t sparse[68] = {0, 2, 10};
    for (int i = 0; i < 65; ++i) {
        int position = (i * 23 + 4) % 65;
        uint32_t number = 128 * (1 + position);
        char name[64];
        snprintf(name, sizeof name, "binlog.%u", number);
        create(name);
        sparse[3 + position] = number;
    }
    catalog(VN2_READ_ORDERED, 8321, 68, sparse);
    fail_read = 25;
    catalog(VN2_READ_READ_FAILED, 0, 0, NULL);
    fail_close = 1;
    catalog(VN2_READ_CLOSE_FAILED, 0, 0, NULL);
    fail_read = 0;
    catalog(VN2_READ_CLOSE_FAILED, 0, 0, NULL);
    fail_close = 0;
    catalog(VN2_READ_ORDERED, 8321, 68, sparse);
    CHECK(queue_directory_close() == 0);
    catalog(VN2_READ_OPEN_FAILED, 0, 0, NULL);
    puts("13 catalog reads, up to 68 segments, no stream left open");
}
