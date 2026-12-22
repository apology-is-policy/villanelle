/* Two clients with one journal. Read every file after the owner
 * has joined both clients and consumed the last writer. */
#include "expect.h"
#include "history_bytes.h"
#include "module.h"
#include "queue_directory.h"

#include <errno.h>
#include <fcntl.h>
#include <unistd.h>

static char scratch[] = "/tmp/vn2-queue-clients-XXXXXXXX";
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

static size_t record(unsigned char *dst, unsigned id) {
    if (id == 1) {
        CHECK(history_entry(dst, 0, 0) == 92);
        dst[8] = 1;
        return 92;
    }
    dst[0] = 4;
    memcpy(dst + 4, "blue", 4);
    dst[8] = 2;
    dst[16] = 18;
    int64_t ttr = 3000000000;
    memcpy(dst + 32, &ttr, 8);
    dst[40] = 5;
    dst[48] = 3;
    dst[84] = 1;
    memcpy(dst + 88, "\r\n\x04\r\n", 5);
    return 93;
}

static void trial(unsigned limit, unsigned reverse, unsigned failure) {
    uint8_t tag[2], problem, pending[3];
    uint64_t id[2], writes, next;
    uint32_t file[3];
    __typeof__(((vn2_vec *)0)->len) closes;
    stop = failure;
    attempts = choices = 0;
    CHECK(queue_directory_open(scratch) == 0);
    CHECK(vn2_call_pair(1, limit, 0, reverse, tag, id, tag + 1, id + 1, &problem, &writes,
                        pending + 1, file + 1, pending + 2, file + 2, &next, &closes)
          == VN2_PAIR_SEEN);
    CHECK(choices && next == 3 && !closes && problem == (stop ? 10 : 0));
    unsigned char bytes[3][189] = {{7}, {7}, {7}};
    size_t sizes[] = {4, 4, 4};
    unsigned tries = 0, done = 0, files = 1;
    for (unsigned i = 0; i < 2; ++i) {
        unsigned key = (i ^ reverse ^ last) + 1;
        /* The two charges are 176 and 177. The second body can
         * stay in the same file only when both charges fit. */
        int blocked = stop && tries == stop;
        int fits = limit >= 179 + key;
        if (blocked || !fits) {
            CHECK(tag[i] == (blocked ? 10 : 8) && !id[i] && pending[key] && !file[key]);
            continue;
        }
        unsigned at = done && limit < 357;
        if (at)
            files = limit >= 179 + key + 84 ? 2 : 3;
        CHECK(!pending[key]);
        if (++tries == stop) {
            CHECK(tag[i] == 10 && !id[i] && !file[key]);
            continue;
        }
        CHECK(tag[i] == 0 && id[i] == key && file[key] == 8 + at);
        sizes[at] += record(bytes[at] + sizes[at], key);
        ++done;
    }
    CHECK(tries == attempts && writes == done && (!stop || tries == stop));
    for (unsigned i = 0; i < files; ++i)
        verify(8 + i, bytes[i], sizes[i]);
    verify(8 + files, NULL, 0);
    CHECK(queue_directory_close() == 0);
}

int main(void) {
    CHECK(mkdtemp(scratch) && atexit(cleanup) == 0);
    const unsigned limits[] = {179, 180, 181, 182, 263, 264, 265, 266, 356, 357, 358, 4096};
    for (size_t i = 0; i < sizeof limits / sizeof *limits; ++i)
        for (unsigned order = 0; order < 2; ++order)
            for (last = 0; last < 2; ++last)
                for (unsigned fail = 0; fail <= (limits[i] >= 181 ? 2u : limits[i] - 179); ++fail)
                    trial(limits[i], order, fail);
    puts("132 two-client histories with both task choices and both spawn orders");
    return 0;
}
