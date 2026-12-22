/* Drop the lock and build the queue from the prefix left by the writer. */
#include "history_client.h"
#include "queue_directory.h"

#include <errno.h>
#include <unistd.h>

static int stop, attempts;

static ssize_t replace_guard(int fd, const void *buf, size_t count, off_t at) {
    CHECK(count == 1);
    if (++attempts == stop) {
        errno = EIO;
        return -1;
    }
    return pwrite(fd, buf, count, at);
}

#define pwrite replace_guard
#include "append.c"
#undef pwrite

static char scratch[] = "/tmp/vn2-queue-restart-XXXXXXXX";
static char first[128], last[128], lock[128];

static void cleanup(void) {
    unlink(first);
    unlink(last);
    unlink(lock);
    rmdir(scratch);
}

static void trial(int action, int mode, int limit, int fail) {
    CHECK(queue_directory_open(scratch) == 0);
    stop = fail;
    attempts = 0;
    uint8_t tag;
    uint32_t file, current, held, future;
    CHECK(vn2_call_write_pair(action, mode, limit, &tag, &file, &current, &held, &future)
          == VN2_WRITE_PAIR_SEEN);
    CHECK(queue_directory_close() == 0);
    int stale = action == 6 && fail != 1;
    CHECK(tag == (stale ? 6 : fail ? 11 : 0));
    CHECK(attempts == (stale ? 1 : fail ? fail : mode < 3 ? 2 : 3));

    /* An attempted edit may already have opened file 9. A failed
     * guard keeps the previous state and body, including on delete. */
    int second = fail != 1 && !stale;
    int migrate = second && (mode == 0 || mode == 3) && limit < 272;
    int transfer = second && (mode == 1 || mode == 4) && limit < 264;
    int writer = migrate || transfer ? 10 : 9;
    int body = migrate && fail != 2 ? 9 : 8;
    int empty = fail == 1 || (second && mode >= 2 && !fail);
    int next = fail == 1 ? 1 : 3;
    int edit = second && fail != 2 ? action : 0;
    CHECK(queue_directory_open(scratch) == 0);
    client(edit, empty, body, writer, next, 12);
    client(edit, empty, body, writer, next, 4000000037);
    client(edit, empty, body, writer, next, 5000000007);
    CHECK(queue_directory_close() == 0);
    CHECK(unlink(first) == 0);
    if (writer == 10)
        CHECK(unlink(last) == 0);
    else
        CHECK(unlink(last) == -1 && errno == ENOENT);
}

int main(void) {
    CHECK(mkdtemp(scratch) && atexit(cleanup) == 0);
    snprintf(first, sizeof first, "%s/binlog.8", scratch);
    snprintf(last, sizeof last, "%s/binlog.9", scratch);
    snprintf(lock, sizeof lock, "%s/lock", scratch);
    const int limits[] = {180, 263, 264, 271, 272};
    int trials = 0;
    for (size_t i = 0; i < sizeof limits / sizeof *limits; ++i)
        for (int action = 0; action <= 8; ++action)
            for (int mode = 0; mode <= 4; ++mode)
                for (int fail = 0; fail <= (mode < 3 ? 2 : 3); ++fail) {
                    trial(action, mode, limits[i], fail);
                    trials++;
                }
    CHECK(trials == 765);
    puts("765 restarts after real bookings, 2295 clients under a fresh lock");
    return 0;
}
