/* Write from the live job, close both files and release the lock.
 * The first client reads a new queue built from those files alone. */
#include "expect.h"
#include "module.h"
#include "queue_directory.h"

#include <fcntl.h>
#include <string.h>
#include <unistd.h>

static char scratch[] = "/tmp/vn2-queue-history-XXXXXXXX";
static char first[128], last[128], lock[128];

static void cleanup(void) {
    unlink(first);
    unlink(last);
    unlink(lock);
    rmdir(scratch);
}

static void contents(const char *path, int action, int mode) {
    unsigned char want[96] = {7}, got[97];
    size_t size = 4;
    if (action != 6) {
        /* Version, name length, name, 80 fixed bytes and the body. */
        static const unsigned char states[] = {4, 1, 2, 2, 4, 1, 0, 3, 1};
        static const int64_t deadlines[] = {5000000007, 0, 3000000010, 3000000099,
                                            4000000037, 0, 0, 0, 0};
        unsigned char *r = want + 8;
        if (!mode) {
            want[4] = 4;
            memcpy(r, "blue", 4);
            r += 4;
            want[93] = 255;
            want[94] = 13;
            want[95] = 10;
        }
        size += mode ? 84 : 92;
        r[0] = 2;
        r[8] = action >= 7 ? 88 : action == 4 ? 72 : 15;
        int64_t delay = action == 4 ? 4000000000 : 5000000000;
        int64_t ttr = 3000000000;
        memcpy(r + 16, &delay, 8);
        memcpy(r + 24, &ttr, 8);
        r[32] = 4;
        r[40] = 2;
        if (mode != 2)
            memcpy(r + 48, &deadlines[action], 8);
        r[56] = action >= 2;
        r[60] = action == 5;
        r[64] = action == 4;
        r[68] = action >= 7;
        r[72] = action == 1 || action == 8;
        r[76] = mode == 2 ? 0 : states[action];
    }
    int fd = open(path, O_RDONLY);
    CHECK(fd >= 0 && read(fd, got, sizeof got) == (ssize_t)size && close(fd) == 0);
    CHECK(!memcmp(got, want, size));
}

static void client(int action, int mode, int64_t now) {
    vn2_string name;
    vn2_vec values, body;
    CHECK(vn2_call_after_restart(now, &values, &name, &body) == VN2_AFTER_RESTART_SEEN);
    /* Action six removed the ticket before the second call. The
     * second file has only a version, leaving the first job intact. */
    int empty = mode == 2 && action != 6;
    int file = !mode && action != 6 ? 11 : 8;
    int delayed = !empty && (((action == 0 || action == 6) && now < 5000000007) ||
                             (action == 4 && now < 4000000037));
    int buried = !empty && action == 7;
    int ready = !empty && !delayed && !buried;
    uint64_t expected[] = {
        empty ? 12 : file, 12, 601, 12, 7, !empty, empty ? 1 : 2, ready, delayed, buried, 3,
        2, file, action >= 7 ? 88 : action == 4 ? 72 : 15, buried ? 2 : action == 8,
        ready ? 1 : buried ? 3 : 4
    };
    CHECK(values.len == (empty ? 11 : 16));
    CHECK(!memcmp(values.data, expected, values.len * sizeof(uint64_t)));
    if (empty) {
        CHECK(!name.len && !body.len);
    } else {
        CHECK(name.len == 4 && !memcmp(name.data, "blue", 4));
        CHECK(body.len == 2 && !memcmp(body.data, "\0\xff", 2));
    }
    if (name.cap) free((void *)name.data);
    free(vn2_vec_storage(&values, sizeof(uint64_t)));
    free(vn2_vec_storage(&body, 1));
}

static void trial(int action, int mode) {
    uint32_t file = 0, size = 0, left = 0;
    CHECK(queue_directory_open(scratch) == 0);
    int status = vn2_call_write_pair(action, mode, &file, &size, &left);
    if (action == 6) {
        CHECK(status == VN2_WRITE_PAIR_FAILED);
    } else {
        CHECK(status == VN2_WRITE_PAIR_SAVED && file == (mode ? 8 : 11));
        CHECK(size == (mode ? 88 : 96) && left == (mode == 2 ? 0 : 84));
    }
    CHECK(queue_directory_close() == 0);
    contents(first, 0, 0);
    contents(last, action, mode);
    CHECK(queue_directory_open(scratch) == 0);
    client(action, mode, 12);
    client(action, mode, 4000000037);
    client(action, mode, 5000000007);
    CHECK(queue_directory_close() == 0);
    CHECK(unlink(first) == 0 && unlink(last) == 0);
}

int main(void) {
    CHECK(mkdtemp(scratch) && atexit(cleanup) == 0);
    snprintf(first, sizeof first, "%s/binlog.8", scratch);
    snprintf(last, sizeof last, "%s/binlog.11", scratch);
    snprintf(lock, sizeof lock, "%s/lock", scratch);
    for (int action = 0; action <= 8; ++action)
        for (int mode = 0; mode <= 2; ++mode)
            trial(action, mode);
    puts("27 two-file histories and 81 recovered clients under a fresh lock");
    return 0;
}
