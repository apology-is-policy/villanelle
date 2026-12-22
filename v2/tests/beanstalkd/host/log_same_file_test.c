/* Book and publish twice on one file. Fail either final byte. */
#include "expect.h"
#include "history_bytes.h"
#include "module.h"
#include "queue_directory.h"

#include <errno.h>
#include <fcntl.h>
#include <unistd.h>

static int stop, attempts;

static ssize_t replace_guard(int fd, const void *buf, size_t count, off_t at) {
    CHECK(count == 1 && at == (attempts ? 96 : 4));
    if (++attempts == stop) {
        errno = EIO;
        return -1;
    }
    return pwrite(fd, buf, count, at);
}

#define pwrite replace_guard
#include "append.c"
#undef pwrite

static char scratch[] = "/tmp/vn2-queue-same-XXXXXXXX";
static char path[128], lock[128];

static void cleanup(void) {
    unlink(path);
    unlink(lock);
    rmdir(scratch);
}

static void trial(int action, int mode, uint32_t limit, int fail) {
    unsigned char want[188] = {7}, got[189];
    uint32_t size = 4, reserved = 0;
    int expected, writes = 0;
    if (limit < 180) {
        expected = 4;
    } else if (fail == 1) {
        writes = 1;
        expected = 5;
    } else {
        writes = 1;
        size += history_entry(want + size, 0, 0);
        reserved = 84;
        if (action == 6) {
            expected = 3;
        } else if (mode != 2 && limit < (mode ? 264u : 272u)) {
            expected = 2;
        } else {
            writes = 2;
            expected = fail == 2 ? 5 : 1;
            if (expected == 1) {
                size += history_entry(want + size, action, mode);
                if (mode == 2)
                    reserved = 0;
            }
        }
    }

    stop = fail;
    attempts = 0;
    uint8_t status;
    uint32_t used, left;
    CHECK(vn2_call_save(action, mode, limit, &status, &used, &left) == VN2_SAVE_SEEN);
    CHECK(status == expected && attempts == writes);
    CHECK(used == size && left == reserved);
    int fd = open(path, O_RDONLY);
    CHECK(fd >= 0 && read(fd, got, sizeof got) == (ssize_t)size && close(fd) == 0);
    CHECK(!memcmp(got, want, size));
    CHECK(unlink(path) == 0);
}

int main(void) {
    CHECK(mkdtemp(scratch) && atexit(cleanup) == 0);
    snprintf(path, sizeof path, "%s/binlog.8", scratch);
    snprintf(lock, sizeof lock, "%s/lock", scratch);
    CHECK(queue_directory_open(scratch) == 0);
    const uint32_t limits[] = {179, 180, 263, 264, 271, 272, 601};
    int trials = 0;
    for (int action = 0; action <= 8; ++action)
        for (int mode = 0; mode <= 2; ++mode)
            for (size_t i = 0; i < sizeof limits / sizeof *limits; ++i)
                for (int fail = 0; fail <= 2; ++fail) {
                    trial(action, mode, limits[i], fail);
                    trials++;
                }
    CHECK(queue_directory_close() == 0 && trials == 567);
    puts("567 histories checked at seven file limits with either final byte refused");
    return 0;
}
