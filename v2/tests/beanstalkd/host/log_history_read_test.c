/* Write from the live job, close both files and release the lock.
 * The first client reads a new queue built from those files alone. */
#include "expect.h"
#include "history_bytes.h"
#include "history_client.h"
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
    size_t size = 4 + history_entry(want + 4, action, mode);
    int fd = open(path, O_RDONLY);
    CHECK(fd >= 0 && read(fd, got, sizeof got) == (ssize_t)size && close(fd) == 0);
    CHECK(!memcmp(got, want, size));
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
    /* A stale ticket leaves just a version in file 11. */
    int empty = mode == 2 && action != 6;
    int body = !mode && action != 6 ? 11 : 8;
    client(action, empty, body, 12, 3, 12);
    client(action, empty, body, 12, 3, 4000000037);
    client(action, empty, body, 12, 3, 5000000007);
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
