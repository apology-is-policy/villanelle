/* A short record reaches the file before a waiting worker
 * can see a job. Fail either final byte and check both workers. */
#include "expect.h"
#include "module.h"
#include "queue_directory.h"

#include <errno.h>
#include <fcntl.h>
#include <string.h>
#include <unistd.h>

static char scratch[] = "/tmp/vn2-queue-kick-XXXXXXXX";
static unsigned stop, attempts;
typedef __typeof__(((vn2_vec *)0)->len) word;

uint64_t vn2_pick_turn(uint64_t count) {
    CHECK(count == 1);
    return 0;
}

uint8_t vn2_should_cancel_root(uint64_t turn) {
    (void)turn;
    return 0;
}

/* The trial supplies its own time and has no timed wait. */
int32_t vn2_ext_queue_now(int64_t *out) {
    (void)out;
    abort();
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

/* A kick retains the original delay. A ready job has no
 * deadline. The worker's new claim follows this record. */
static void record(unsigned char *dst, unsigned id, int buried) {
    dst[4] = id;
    dst[12] = (id == 1) != buried ? 9 : 1;
    int64_t delay = id * INT64_C(12000000000), ttr = INT64_C(5000000000);
    memcpy(dst + 20, &delay, 8);
    memcpy(dst + 28, &ttr, 8);
    dst[36] = 3;
    dst[60] = buried;
    dst[72] = buried;
    dst[76] = 1;
    dst[80] = 1;
}

static void same(vn2_vec *v, const void *expected, size_t count, size_t size) {
    CHECK(v->len == count && !memcmp(v->data, expected, count * size));
    free(vn2_vec_storage(v, size));
}

static void trial(unsigned limit, unsigned mode, unsigned start, unsigned target,
                  unsigned bound, unsigned pause, unsigned steps, unsigned fail) {
    uint8_t code, retry, problem;
    uint32_t count, number, current;
    word errors, buried, closes;
    vn2_vec kicks, state, ids, times;
    uint64_t writes;
    stop = fail;
    attempts = 0;
    CHECK(queue_directory_open(scratch) == 0);
    CHECK(vn2_call_trial(1, mode, start, target, bound, pause, limit,
                         &code, &count, &number, &errors, &retry, &problem, &buried,
                         &kicks, &state, &ids, &times, &current, &writes, &closes)
          == VN2_TRIAL_SEEN);
    CHECK(!number && !errors && !closes);
    CHECK(code == (fail ? 10 : target == 3 ? 6 : 0));
    CHECK(retry == (fail ? 10 : 6) && problem == (fail ? 10 : 0));
    CHECK(count == (fail ? 0 : steps) && attempts == (fail ? fail : steps));
    unsigned capacity = (limit - 4) / 84;
    unsigned files = (2 + attempts + capacity - 1) / capacity;
    CHECK(writes == attempts - !!fail);
    CHECK(current == (writes ? 8 + (writes - 1) / capacity : 8));

    uint64_t worker[2] = {0};
    int64_t due[2] = {0};
    uint32_t changed[2] = {0};
    unsigned hidden = mode == 1 ? 2 : mode == 2 ? 1 : 0;
    word counts[] = {2, 0, 2 - hidden, start};
    unsigned char bytes[4][172] = {{7}, {7}, {7}, {7}};
    size_t sizes[] = {4, 4, 4, 4};
    for (unsigned i = 0; i < attempts; ++i) {
        unsigned id = target ? target : mode ? 2 - i : 1 + i;
        int from_buried = mode == 1 || (mode == 2 && id == 2);
        if (from_buried) --hidden;
        else --counts[2];
        changed[id - 1] = 1;
        if (pause || i >= writes) ++counts[1];
        else {
            worker[start ^ i] = id;
            due[start ^ i] = INT64_C(5000000007);
            --counts[0];
            counts[3] = i ? 1 : start + 1;
        }
        if (i < writes) {
            unsigned file = i / capacity;
            record(bytes[file] + sizes[file], id, from_buried);
            sizes[file] += 84;
        }
    }
    CHECK(buried == hidden && files <= 4);
    same(&kicks, changed, 2, sizeof(uint32_t));
    same(&state, counts, 4, sizeof(word));
    same(&ids, worker, 2, sizeof(uint64_t));
    same(&times, due, 2, sizeof(int64_t));
    for (unsigned i = 0; i < files; ++i)
        verify(8 + i, bytes[i], sizes[i]);
    verify(8 + files, NULL, 0);
    CHECK(queue_directory_close() == 0);
}

int main(void) {
    CHECK(mkdtemp(scratch) && atexit(cleanup) == 0);
    const unsigned limits[] = {88, 171, 172, 256, 340};
    unsigned runs = 0;
    for (size_t i = 0; i < sizeof limits / sizeof *limits; ++i)
        for (unsigned mode = 0; mode < 3; ++mode)
            for (unsigned start = 0; start < 2; ++start)
                for (unsigned op = 0; op < 6; ++op) {
                    unsigned target = op > 2 ? op - 2 : 0;
                    unsigned steps = target ? target != 3 : mode == 2 && op ? 1 : op;
                    for (unsigned pause = 0; pause <= (op == 2); ++pause)
                        for (unsigned fail = 0; fail <= steps; ++fail) {
                            trial(limits[i], mode, start, target, op, pause, steps, fail);
                            ++runs;
                        }
                }
    CHECK(runs == 400);
    puts("400 kicks with two waiting clients and a guard on each record");
    return 0;
}
