/* Let the booking decide when to open and then spend a second file. Compare the full
 * records, real file lengths and remaining deletion reservations. */
#include "expect.h"
#include "history_bytes.h"
#include "module.h"
#include "queue_directory.h"

#include <errno.h>
#include <fcntl.h>
#include <unistd.h>

static int stop, attempts;
static off_t second, third;

static ssize_t replace_guard(int fd, const void *buf, size_t count, off_t at) {
    CHECK(count == 1 && at == (attempts == 0 ? 4 : attempts == 1 ? second : third));
    if (++attempts == stop) {
        errno = EIO;
        return -1;
    }
    return pwrite(fd, buf, count, at);
}

#define pwrite replace_guard
#include "append.c"
#undef pwrite

static char scratch[] = "/tmp/vn2-queue-rotate-XXXXXXXX";
static char path[2][128], lock[128];

static void cleanup(void) {
    unlink(path[0]);
    unlink(path[1]);
    unlink(lock);
    rmdir(scratch);
}

static void contents(int index, const unsigned char *want, size_t size) {
    int fd = open(path[index], O_RDONLY);
    if (!size) {
        CHECK(fd == -1 && errno == ENOENT);
        return;
    }
    unsigned char got[273];
    CHECK(fd >= 0 && read(fd, got, sizeof got) == (ssize_t)size && close(fd) == 0);
    CHECK(!memcmp(got, want, size));
    CHECK(unlink(path[index]) == 0);
}

static void trial(int action, int mode, uint32_t limit, int fail) {
    unsigned char want[2][272] = {{7}, {7}};
    size_t size[] = {4, 0};
    uint32_t source = 0, first = 8, held = 0, later = 0;
    int expected = 0, writes = 0;
    int edit = mode < 3 ? mode : mode - 3;
    second = 96;
    third = -1;
    if (limit < 180) {
        expected = 8;
    } else if (fail == 1) {
        writes = 1;
        expected = 11;
    } else {
        writes = 1;
        source = 8;
        size[0] += history_entry(want[0] + size[0], 0, 0);
        held = 84;
        if (action == 6) {
            expected = 6;
            source = 0;
        } else {
            writes = 2;
            int rotate = edit == 0 && limit < 272;
            int transfer = edit == 1 && limit < 264;
            if (rotate || transfer)
                size[1] = 4;
            if (rotate) {
                /* Migration needs 92 bytes. The old file holds 84. */
                first = 9;
                second = 4;
                held = 176;
            } else if (transfer) {
                /* The update fits here by moving a deletion to file 9. */
                later = 84;
            }
            if (fail == 2) {
                expected = 11;
            } else {
                size[rotate] += history_entry(want[rotate] + size[rotate], action, edit);
                held = transfer || edit == 2 ? 0 : 84;
                if (rotate)
                    source = 9;
                if (mode >= 3) {
                    int next = rotate || transfer;
                    writes = 3;
                    third = (off_t)size[next];
                    if (transfer) {
                        /* The update used up file 8. Spending moves to 9.
                         * The only body is still in file 8. */
                        first = 9;
                        held = later;
                        later = 0;
                    }
                    if (fail == 3) {
                        expected = 11;
                    } else {
                        size[next] += history_entry(want[next] + size[next], action, 2);
                        held = 0;
                    }
                }
            }
        }
    }

    stop = fail;
    attempts = 0;
    uint8_t tag;
    uint32_t file, current, left, future;
    CHECK(vn2_call_pair(action, mode, limit, &tag, &file, &current, &left, &future) == VN2_PAIR_SEEN);
    CHECK(tag == expected && attempts == writes);
    CHECK(file == source && current == first);
    CHECK(left == held && future == later);
    contents(0, want[0], size[0]);
    contents(1, want[1], size[1]);
}

int main(void) {
    CHECK(mkdtemp(scratch) && atexit(cleanup) == 0);
    for (int i = 0; i < 2; ++i)
        snprintf(path[i], sizeof path[i], "%s/binlog.%d", scratch, 8 + i);
    snprintf(lock, sizeof lock, "%s/lock", scratch);
    CHECK(queue_directory_open(scratch) == 0);
    const uint32_t limits[] = {179, 180, 263, 264, 271, 272, 601};
    int trials = 0;
    for (int action = 0; action <= 8; ++action)
        for (int mode = 0; mode <= 4; ++mode)
            for (size_t i = 0; i < sizeof limits / sizeof *limits; ++i)
                for (int fail = 0; fail <= (mode < 3 ? 2 : 3); ++fail) {
                    trial(action, mode, limits[i], fail);
                    trials++;
                }
    CHECK(queue_directory_close() == 0 && trials == 1071);
    puts("1071 histories checked on disk with rotation, transfer and deletion after either");
    return 0;
}
