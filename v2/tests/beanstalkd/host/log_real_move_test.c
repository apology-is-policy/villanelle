/* One live job in the oldest segment. Exercise the copy, the final
 * byte of the append and every interruption of prefix removal. */
#include "put_history.h"
#include "queue_directory.h"

#include <fcntl.h>
#include <unistd.h>

static unsigned removals, interrupt;
static const unsigned *sequence;
static unsigned count;

static int remove_segment(int dir, const char *path, int flags) {
    CHECK(dir == queue_directory_fd() && flags == 0 && removals < count);
    char wanted[32];
    snprintf(wanted, sizeof wanted, "binlog.%u", sequence[removals]);
    CHECK(!strcmp(path, wanted));
    if (++removals == interrupt) {
        errno = EIO;
        return -1;
    }
    return unlinkat(dir, path, flags);
}

#define unlinkat remove_segment
#include "retire.c"
#undef unlinkat

static char scratch[] = "/tmp/vn2-queue-move-XXXXXXXX";

static void cleanup(void) {
    char path[128];
    for (unsigned i = 0; i <= 10; ++i) {
        snprintf(path, sizeof path, "%s/binlog.%u", scratch, i);
        unlink(path);
    }
    snprintf(path, sizeof path, "%s/lock", scratch);
    unlink(path);
    rmdir(scratch);
}

static void create(unsigned n, const unsigned char *data, size_t size) {
    char name[32];
    snprintf(name, sizeof name, "binlog.%u", n);
    int fd = openat(queue_directory_fd(), name, O_CREAT | O_EXCL | O_WRONLY, 0400);
    CHECK(fd >= 0 && write(fd, data, size) == (ssize_t)size && close(fd) == 0);
}

static void check_file(unsigned n, const unsigned char *data, size_t size) {
    unsigned char got[97];
    char name[32];
    snprintf(name, sizeof name, "binlog.%u", n);
    int fd = openat(queue_directory_fd(), name, O_RDONLY);
    if (!size) {
        CHECK(fd == -1 && errno == ENOENT);
        return;
    }
    CHECK(fd >= 0 && read(fd, got, sizeof got) == (ssize_t)size && close(fd) == 0);
    CHECK(!memcmp(got, data, size));
    CHECK(unlinkat(queue_directory_fd(), name, 0) == 0);
}

static void verify(unsigned source, unsigned due) {
    vn2_string name;
    vn2_vec values, body;
    CHECK(vn2_call_after(5000000006 + due, &values, &name, &body) == VN2_AFTER_SEEN);
    uint64_t expected[] = {source, 10, 601, 10, 7, 1, 2, due, !due, 0, 2,
                           1, source, 15, 0, due ? 1 : 4};
    CHECK(values.len == 16 && !memcmp(values.data, expected, sizeof expected));
    CHECK(name.len == 4 && !memcmp(name.data, "blue", 4));
    CHECK(body.len == 2 && !memcmp(body.data, "\0\xff", 2));
    if (name.cap) free((void *)name.data);
    free(vn2_vec_storage(&values, sizeof(uint64_t)));
    free(vn2_vec_storage(&body, 1));
}

static void trial(unsigned limit, unsigned fail, unsigned skip) {
    stop = (int)fail;
    attempts = 0;
    interrupt = skip;
    removals = 0;
    unsigned char record[96] = {7};
    CHECK(old_jobs(record, 1) == sizeof record);
    CHECK(queue_directory_open(scratch) == 0);
    uint32_t *ids = malloc(count * sizeof *ids);
    CHECK(ids);
    for (unsigned i = 0; i < count; ++i) {
        ids[i] = sequence[i];
        create(ids[i], record, i ? 4 : sizeof record);
    }
    vn2_vec numbers = {ids, count, count}, values;
    CHECK(vn2_call_first(limit, &numbers, &values) == VN2_FIRST_SEEN);
    CHECK(queue_directory_close() == 0);

    unsigned eligible = count >= 2 && limit >= 180;
    unsigned moved = eligible && !fail;
    unsigned removed = !moved ? 0 : skip ? skip - 1 : count;
    unsigned head = removed == count ? 9 : sequence[removed];
    unsigned source = moved ? 9 : sequence[0];
    unsigned tag = count < 2 ? 1 : limit < 180 ? 2 : fail ? 3 : skip ? 4 : 0;
    CHECK(attempts == (int)eligible && removals == removed + !!skip);
    uint64_t expected[] = {tag, sequence[0], count, removed, skip ? head : 0,
                           head, count - removed, source, 9, moved ? 96 : 4, 84};
    CHECK(values.len == 11 && !memcmp(values.data, expected, sizeof expected));
    free(vn2_vec_storage(&values, sizeof(uint64_t)));

    CHECK(queue_directory_open(scratch) == 0);
    verify(source, 0);
    verify(source, 1);
    for (unsigned n = 0; n <= 10; ++n) {
        unsigned length = n == 9 ? (moved ? 96 : 4) : 0;
        for (unsigned i = removed; i < count; ++i)
            if (sequence[i] == n) length = i ? 4 : 96;
        check_file(n, record, length);
    }
    CHECK(queue_directory_close() == 0);
}

int main(void) {
    CHECK(mkdtemp(scratch) && atexit(cleanup) == 0);
    const unsigned files[][5] = {
        {1, 8}, {2, 0, 8}, {2, 7, 8}, {3, 0, 6, 8}, {4, 1, 2, 7, 8}
    };
    const unsigned limits[] = {95, 180, 181, 601};
    unsigned trials = 0;
    for (unsigned i = 0; i < 5; ++i) {
        count = files[i][0];
        sequence = &files[i][1];
        for (unsigned j = 0; j < 4; ++j) {
            trial(limits[j], 0, 0);
            ++trials;
            if (count < 2 || limits[j] < 180) continue;
            trial(limits[j], 1, 0);
            ++trials;
            for (unsigned k = 1; k <= count; ++k) {
                trial(limits[j], 0, k);
                ++trials;
            }
        }
    }
    CHECK(trials == 65);
    puts("65 migration attempts and 130 fresh views after closing the writers");
}
