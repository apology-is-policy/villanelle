/* Race a deletion against a producer or another deletion. Verify the
 * state before close and all the bytes after both clients have joined. */
#include "expect.h"
#include "module.h"
#include "queue_directory.h"

#include <errno.h>
#include <fcntl.h>
#include <string.h>
#include <unistd.h>

static char scratch[] = "/tmp/vn2-queue-delete-pair-XXXXXXXX";
static unsigned stop, attempts, last, choices;

uint64_t vn2_pick_turn(uint64_t count) {
    CHECK(count > 0 && count <= 2);
    if (count == 2) ++choices;
    return last ? count - 1 : 0;
}

static void cleanup(void) {
    char path[128];
    for (unsigned i = 8; i <= 11; ++i) {
        snprintf(path, sizeof path, "%s/binlog.%u", scratch, i);
        unlink(path);
    }
    snprintf(path, sizeof path, "%s/lock", scratch);
    unlink(path);
    rmdir(scratch);
}

static ssize_t guard(int fd, const void *buf, size_t count, off_t at) {
    CHECK(count == 1);
    if (++attempts == stop) {
        errno = EIO;
        return -1;
    }
    return pwrite(fd, buf, count, at);
}

#define pwrite guard
#include "append.c"
#undef pwrite

static void verify(unsigned number, const unsigned char *wanted, size_t size) {
    char name[32];
    snprintf(name, sizeof name, "binlog.%u", number);
    int fd = openat(queue_directory_fd(), name, O_RDONLY);
    if (!size) {
        CHECK(fd == -1 && errno == ENOENT);
        return;
    }
    unsigned char got[190];
    CHECK(fd >= 0 && read(fd, got, sizeof got) == (ssize_t)size && close(fd) == 0);
    CHECK(!memcmp(got, wanted, size));
    CHECK(unlinkat(queue_directory_fd(), name, 0) == 0);
}

/* A job for blue and its deletion. Only a claim made before
 * deletion contributes a reservation to the second record. */
static void records(unsigned char *dst, int claimed) {
    dst[0] = 4;
    memcpy(dst + 4, "blue", 4);
    dst[8] = 1;
    dst[16] = 15;
    int64_t ttr = 3000000000;
    memcpy(dst + 32, &ttr, 8);
    dst[40] = 5;
    dst[48] = 2;
    dst[84] = 1;
    memcpy(dst + 88, "\0\xff\x07\r\n", 5);
    unsigned char *del = dst + 93;
    memcpy(del + 4, dst + 8, 56);
    del[60] = claimed;
}

static void trial(unsigned limit, unsigned mode, unsigned reverse, unsigned failure) {
    uint8_t who[2], tag[2], problem, live, pending;
    uint64_t writes, deleted;
    uint32_t current;
    __typeof__(((vn2_vec *)0)->len) claims, tubes, closes;
    stop = failure;
    attempts = choices = 0;
    CHECK(queue_directory_open(scratch) == 0);
    CHECK(vn2_call_pair(1, mode, limit, 0, reverse, who, tag, who + 1, tag + 1, &claims,
                        &problem, &writes, &deleted, &live, &pending, &tubes, &current, &closes)
          == VN2_PAIR_SEEN);
    CHECK(choices && !closes && !claims && current == 8);
    unsigned tries = mode ? 1 : 0;
    int ready = mode != 0, blocked = 0;
    for (unsigned i = 0; i < 2; ++i) {
        unsigned role = (i ^ reverse ^ last) ? 1 : mode ? 2 : 0;
        CHECK(who[i] == role);
        if (blocked) {
            CHECK(tag[i] == 10);
        } else if (role == 0 && limit < 181) {
            CHECK(tag[i] == 8);
        } else if (role != 0 && (!ready || (mode == 2 && role != 1))) {
            CHECK(tag[i] == 6);
        } else {
            ready = role == 0;
            blocked = ++tries == stop;
            CHECK(tag[i] == (blocked ? 10 : 0));
        }
    }
    CHECK(tries == attempts && (!stop || tries == stop));
    CHECK(writes == tries - blocked && problem == (blocked ? 10 : 0));
    CHECK(live == ready && pending == (limit < 181));
    CHECK(deleted == (tries == 2) && tubes == 2 - deleted);
    unsigned char bytes[181] = {7};
    records(bytes + 4, mode == 2);
    verify(8, bytes, writes == 2 ? 181 : writes ? 97 : 4);
    verify(9, NULL, 0);
    CHECK(queue_directory_close() == 0);
}

int main(void) {
    CHECK(mkdtemp(scratch) && atexit(cleanup) == 0);
    const unsigned limits[] = {180, 181, 182, 264, 265, 350, 4096};
    unsigned runs = 0;
    for (size_t i = 0; i < sizeof limits / sizeof *limits; ++i)
        for (unsigned order = 0; order < 2; ++order)
            for (last = 0; last < 2; ++last)
                for (unsigned mode = 0; mode <= (i ? 2u : 0u); ++mode)
                    for (unsigned fail = 0; fail <= 2; ++fail) {
                        if (fail && !i) continue;
                        if (fail == 1 && mode) continue;
                        if (fail == 2 && !mode && (order ^ last)) continue;
                        trial(limits[i], mode, order, fail);
                        ++runs;
                    }
    CHECK(runs == 160);
    puts("160 deletion races with both task choices and both spawn orders");
    return 0;
}
