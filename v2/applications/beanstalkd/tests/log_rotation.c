/* Leave one or two consecutive files for the pinned server. */
#include "expect.h"
#include "module.h"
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

int main(int argc, char **argv) {
    CHECK(argc == 6);
    CHECK(argv[2][0] >= '0' && argv[2][0] <= '8' && !argv[2][1]);
    CHECK(argv[3][0] >= '0' && argv[3][0] <= '4' && !argv[3][1]);
    uint8_t action = argv[2][0] - '0', mode = argv[3][0] - '0';
    char *end;
    unsigned long limit = strtoul(argv[4], &end, 10);
    CHECK(!*end && limit >= 180 && limit <= 272);
    CHECK(argv[5][0] >= '0' && argv[5][0] <= (mode < 3 ? '2' : '3') && !argv[5][1]);
    stop = argv[5][0] - '0';
    CHECK(queue_directory_open(argv[1]) == 0);
    uint8_t tag;
    uint32_t file, first, held, future;
    int32_t result = vn2_call_pair(action, mode, (uint32_t)limit, &tag, &file, &first, &held, &future);
    CHECK(queue_directory_close() == 0);
    int stale = action == 6 && stop != 1;
    CHECK(result == VN2_PAIR_SEEN && tag == (stale ? 6 : stop ? 11 : 0));
    CHECK(attempts == (stale ? 1 : stop ? stop : mode < 3 ? 2 : 3));
    return 0;
}
