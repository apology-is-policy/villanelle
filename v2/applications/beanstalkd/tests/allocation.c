/* Test-only replacement for the writer translation unit. Apply
 * testserv.c's allocation pattern at the first preallocation write
 * on each new file. Leave all other host work to the real writer. */
#include <errno.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

static ssize_t allocate_block(int fd, const void *data, size_t count) {
    static size_t attempt;
    if (count != 4096 || lseek(fd, 0, SEEK_CUR) != 0)
        return write(fd, data, count);
    const char *pattern = getenv("QUEUE_TEST_ALLOCATIONS");
    if (!pattern || strlen(pattern) != 3 || strspn(pattern, "01") != 3)
        abort();
    if (attempt >= 3 || pattern[attempt] == '0') {
        if (attempt < 3)
            attempt++;
        errno = ENOSPC;
        return -1;
    }
    ssize_t n = write(fd, data, count);
    if (n > 0)
        attempt++;
    return n;
}

#define write allocate_block
#include "../host/writer.c"
#undef write
