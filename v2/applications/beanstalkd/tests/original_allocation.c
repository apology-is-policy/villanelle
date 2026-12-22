/* Select the allocation failures in the same slot used by testserv.c. */
#include "dat.h"
#include <errno.h>
#include <stdlib.h>
#include <string.h>

static int allocate_or_fail(int fd, int bytes) {
    static size_t attempt;
    const char *pattern = getenv("QUEUE_TEST_ALLOCATIONS");
    if (!pattern || strlen(pattern) != 3 || strspn(pattern, "01") != 3)
        abort();
    if (attempt >= 3 || pattern[attempt++] == '0')
        return ENOSPC;
    return rawfalloc(fd, bytes);
}

__attribute__((constructor))
static void select_allocator(void) {
    falloc = allocate_or_fail;
}
