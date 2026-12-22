/* What the drivers of the kernels take from their host: a clock in
 * nanoseconds and the size of an allocation, on macOS and on Linux.
 * `v2_measure.py` compiles every driver with this directory as `-I`. */
#ifndef VN2_EXPERIMENTS_HOST_H
#define VN2_EXPERIMENTS_HOST_H
#if defined(__linux__) && !defined(_GNU_SOURCE)
#define _GNU_SOURCE
#endif
#include <stdint.h>
#include <time.h>

#ifdef __APPLE__
#include <malloc/malloc.h>
static inline uint64_t nanoseconds(void) {
    return clock_gettime_nsec_np(CLOCK_UPTIME_RAW);
}
#else
#include <malloc.h>
#define malloc_size malloc_usable_size
static inline uint64_t nanoseconds(void) {
    struct timespec now;
    clock_gettime(CLOCK_MONOTONIC_RAW, &now);
    return (uint64_t)now.tv_sec * 1000000000u + (uint64_t)now.tv_nsec;
}
#endif
#endif
