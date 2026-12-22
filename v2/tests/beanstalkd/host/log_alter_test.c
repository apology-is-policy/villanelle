/* Book an update while the job is held. An existing successor
 * rejects the charge. A failed guard rejects just the later bytes. */
#include "held_history.h"

static char scratch[] = "/tmp/vn2-queue-alter-XXXXXXXX";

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

static void verify(unsigned number, const unsigned char *wanted, size_t size) {
    char name[32];
    snprintf(name, sizeof name, "binlog.%u", number);
    int fd = openat(queue_directory_fd(), name, O_RDONLY);
    if (!size) {
        CHECK(fd == -1 && errno == ENOENT);
        return;
    }
    unsigned char got[266];
    CHECK(fd >= 0 && read(fd, got, sizeof got) == (ssize_t)size && close(fd) == 0);
    CHECK(!memcmp(got, wanted, size));
    CHECK(unlinkat(queue_directory_fd(), name, 0) == 0);
}

/* Layout of a version 7 full record and two possible short records. */
static void records(unsigned char *dst, unsigned action) {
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

    unsigned char *edit = dst + 93;
    memcpy(edit + 4, dst + 8, 56);
    edit[60] = 1;
    if (action == 1) {
        edit[12] = 23;
        edit[72] = 1;
        edit[80] = 3;
    } else if (action == 2 || action == 3 || action == 6) {
        edit[12] = action == 6 ? 27 : 22 + action;
        edit[68] = 1;
        if (action != 2) {
            int64_t delay = action == 3 ? 4000000000 : 1000000000;
            int64_t due = action == 3 ? delay + 45 : INT64_MAX;
            memcpy(edit + 20, &delay, 8);
            memcpy(edit + 52, &due, 8);
            edit[80] = 4;
        }
    }
    unsigned char *del = edit + 84;
    memcpy(del, edit, 80);
    memset(del + 52, 0, 8);
}

static void trial(unsigned limit, unsigned action, unsigned failure, int occupied) {
    CHECK(queue_directory_open(scratch) == 0);
    change_job(limit, action, failure, occupied);
    int update = logged(action), split = update && limit < 265;
    int complete = !failure && !occupied;

    unsigned char bytes[265] = {7}, second[88] = {7};
    records(bytes + 4, action);
    if (!update) memmove(bytes + 97, bytes + 181, 84);
    if (split) memcpy(second + 4, bytes + 181, 84);
    /* A deletion in the next file leaves the first without a job. */
    if (complete && split)
        verify(8, NULL, 0);
    else
        verify(8, bytes, occupied || failure == 2 ? 97 : complete && update ? 265 : 181);
    if (occupied)
        verify(9, old, sizeof old);
    else
        verify(9, second, !split ? 0 : stop ? 4 : 88);
    verify(10, NULL, 0);
    CHECK(queue_directory_close() == 0);
}

int main(void) {
    CHECK(mkdtemp(scratch) && atexit(cleanup) == 0);
    const unsigned limits[] = {181, 182, 263, 264, 265, 266, 601, 4096};
    unsigned runs = 0;
    for (size_t i = 0; i < sizeof limits / sizeof *limits; ++i) {
        for (unsigned action = 0; action < 7; ++action) {
            trial(limits[i], action, 0, 0);
            trial(limits[i], action, 2, 0);
            runs += 2;
            if (logged(action)) {
                trial(limits[i], action, 3, 0);
                ++runs;
                if (limits[i] < 265) {
                    trial(limits[i], action, 0, 1);
                    ++runs;
                }
            }
        }
    }
    CHECK(runs == 148);
    puts("148 changes of a held job with booking and append failures");
    return 0;
}
