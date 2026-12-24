#include "queue_heap.h"

#include <stdlib.h>

/* The GNU C library hands the end of its heap back to the system as soon as
 * 128 KiB of it are free. A job of 60,000 bytes passes through several blocks
 * of its size, so a server that is otherwise idle gave them all back after
 * each job, and the next one had the system clear every page again: half as
 * much time for each job as without. The library keeps more for a program
 * that uses large blocks: when one that it had mapped on its own is freed,
 * blocks up to that size come from the heap from then on, and twice as much
 * may stay free at its end. So use one such block before the first job. */
enum { LARGE = 1 << 20 };

void queue_heap_start(void) {
    void *volatile block = malloc(LARGE);
    free(block);
}
