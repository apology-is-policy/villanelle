/* Test host only. Record each attempt and fail one named unlink.
 * The ordinary directory, name and type checks run in retire.c. */
#include <errno.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

static int test_unlink(int dir, const char *path, int flags) {
    const char *denied = getenv("QUEUE_TEST_DENY");
    fprintf(stderr, "retire %s\n", path);
    if (denied && strcmp(denied, path) == 0) {
        errno = EACCES;
        return -1;
    }
    return unlinkat(dir, path, flags);
}

#define unlinkat test_unlink
#include "../host/retire.c"
#undef unlinkat
