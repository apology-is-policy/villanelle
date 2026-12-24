#include "expect.h"
#include "queue_heap.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/resource.h>

enum { BLOCKS = 4, BODY = 60000, JOBS = 1000 };

/* What passes through the heap for one large job, all of it freed. */
static void job(int n) {
    char *blocks[BLOCKS];
    for (int i = 0; i < BLOCKS; i++) {
        blocks[i] = malloc(BODY);
        CHECK(blocks[i]);
        memset(blocks[i], n + i, BODY);
    }
    for (int i = 0; i < BLOCKS; i++) {
        CHECK(blocks[i][BODY - 1] == (char)(n + i));
        free(blocks[i]);
    }
}

static long faults(void) {
    struct rusage used;
    CHECK(getrusage(RUSAGE_SELF, &used) == 0);
    return used.ru_minflt;
}

int main(void) {
    queue_heap_start();
    job(0);
    long before = faults();
    for (int n = 0; n < JOBS; n++)
        job(n);
    long after = faults();
#ifdef __GLIBC__
    /* One page in each job would already be the heap given back. */
    if (after - before >= JOBS) {
        fprintf(stderr, "%ld faults for %d jobs\n", after - before, JOBS);
        return 1;
    }
#else
    (void)before;
    (void)after;
#endif
    puts("the storage of a large job stays for the next one");
}
