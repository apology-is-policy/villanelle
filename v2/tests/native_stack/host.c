/* RB30: deep recursion in compiled code ends `exhausted`, on the trap of
 * @vn2_exhaust, on the main thread and on a thread with a small stack. */
#include <pthread.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "module.h"

static uint64_t depth;

static void *descend(void *unused) {
    (void)unused;
    uint64_t value = 0;
    int32_t tag = vn2_call_down(depth, &value);
    if (tag != VN2_DOWN_COUNTED || value != 7) {
        fprintf(stderr, "tag %d value %llu\n", tag, (unsigned long long)value);
        exit(2);
    }
    return NULL;
}

static void on_thread(uint64_t n) {
    pthread_attr_t attr;
    pthread_t thread;
    depth = n;
    if (pthread_attr_init(&attr) != 0 || pthread_attr_setstacksize(&attr, 512 * 1024) != 0 ||
        pthread_create(&thread, &attr, descend, NULL) != 0 || pthread_join(thread, NULL) != 0) {
        fprintf(stderr, "no thread\n");
        exit(3);
    }
}

int main(int argc, char **argv) {
    const char *mode = argc > 1 ? argv[1] : "";
    /* The main thread enters first, so its limit is recorded before a thread
     * with another stack enters. */
    depth = 1000;
    descend(NULL);
    if (strcmp(mode, "shallow") == 0) {
        on_thread(1000);
        puts("shallow");
        return 0;
    }
    if (strcmp(mode, "deep-main") == 0) {
        depth = 1000000000;
        descend(NULL);
    }
    if (strcmp(mode, "deep-thread") == 0) {
        on_thread(1000000000);
    }
    puts("returned");
    return 0;
}
