#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include "module.h"
static double now(void) { struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t); return t.tv_sec * 1e9 + t.tv_nsec; }
int main(int argc, char **argv) {
    const char *k = argv[1];
    uint64_t sum = 0, v = 0;
    double start, ns;
    if (strcmp(k, "down") == 0) {
        vn2_call_down(10, &v);
        start = now();
        for (int i = 0; i < 2000; i++) { vn2_call_down(10000, &v); sum += v; }
        ns = (now() - start) / (2000.0 * 10001.0);
    } else {
        vn2_call_fib(10, &v);
        start = now();
        for (int i = 0; i < 50; i++) { vn2_call_fib(27, &v); sum += v; }
        ns = (now() - start) / (50.0 * 635621.0);
    }
    printf("%.4f %llu\n", ns, (unsigned long long)sum);
    return 0;
}
