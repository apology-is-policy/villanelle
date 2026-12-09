/* A C host of the program of `a_capacity_never_passes_isize_max_rb17`
 * (`backend_slice2.rs`) that gives compiled code vectors and a map longer
 * than any storage it has: their lengths and capacities say so, and only
 * what the module reads is there (review finding RB17). A capacity grows to
 * `isize.max` at most, since its top bit marks a tail, and the execution
 * ends `exhausted` past it or where a size in bytes would wrap
 * ([E-Exhaust]): the module traps, and the host takes the trap, says so and
 * exits with 86. The allocator prints each request and refuses those of
 * more than 256 MiB, which ends the module by a trap too. The first argument
 * names the case. */
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <unistd.h>
#include "capacity.h"

#define LIMIT ((uint64_t)1 << 28)
/* The capacity whose double takes the bit of a tail, and `isize.max`. */
#define HALF (VN2_VEC_TAIL >> 1)
#define MAX (VN2_VEC_TAIL - 1)

void *t_malloc(uint64_t n) {
    printf("malloc %llu\n", (unsigned long long)n);
    return n > LIMIT ? NULL : malloc(n);
}
void *t_realloc(void *old, uint64_t n) {
    printf("realloc %llu\n", (unsigned long long)n);
    return n > LIMIT ? NULL : realloc(old, n);
}
void t_free(void *p) { free(p); }

static void trapped(int sig) {
    (void)sig;
    static const char said[] = "trapped\n";
    write(1, said, sizeof said - 1);
    _exit(86);
}

int main(int argc, char **argv) {
    setvbuf(stdout, NULL, _IONBF, 0);
    signal(SIGTRAP, trapped);
    signal(SIGILL, trapped);
    if (argc < 2) return 2;
    const char *c = argv[1];
    uint32_t *buffer = malloc(4 * sizeof(uint32_t)), *other_buffer = malloc(4 * sizeof(uint32_t));
    vn2_vec more = {0};
    if (strcmp(c, "push-half") == 0) {
        /* Twice the capacity takes the bit of a tail: the capacity grows to
         * `isize.max`, whose size wraps at 64 bits. */
        vn2_vec v = {buffer, HALF, HALF};
        vn2_call_grow(&v, 9, &more);
    } else if (strcmp(c, "push-full") == 0) {
        /* A vector of `isize.max` elements has no room to grow. */
        vn2_vec v = {buffer, MAX, MAX};
        vn2_call_grow(&v, 9, &more);
    } else if (strcmp(c, "append-past") == 0) {
        /* The two lengths add up to more than `isize.max`. */
        vn2_vec v = {buffer, HALF, HALF}, other = {other_buffer, HALF + 1, HALF + 1};
        vn2_call_extend(&v, &other, &more);
    } else if (strcmp(c, "push-static-half") == 0) {
        /* A static vector (capacity 0) moves into a buffer of twice its
         * length, which takes the bit of a tail. */
        vn2_vec v = {buffer, HALF, 0};
        vn2_call_grow(&v, 9, &more);
    } else if (strncmp(c, "insert-", 7) == 0) {
        /* A map whose keys are all 0, in pages that are read and never
         * written: key 1 goes after them. Longer than a leaf, of HALF or
         * `isize.max` entries, with a buffer of its own or static, it does
         * not grow as an array but becomes a tree, whose level of leaves is
         * the first request (oracle section 16.47); the allocator refuses
         * it. */
        uint64_t len = strcmp(c, "insert-full") == 0 ? MAX : HALF;
        uint64_t cap = strcmp(c, "insert-static-half") == 0 ? 0 : len;
        size_t bytes = (size_t)len * 2 * sizeof(uint32_t);
        void *zeros = mmap(NULL, bytes, PROT_READ, MAP_PRIVATE | MAP_ANON | MAP_NORESERVE, -1, 0);
        if (zeros == MAP_FAILED) return 3;
        vn2_map m = {zeros, len, cap}, grown = {0};
        uint32_t previous = 0;
        vn2_call_put(&m, 1, &grown, &previous);
    } else {
        return 2;
    }
    printf("returned\n");
    return 0;
}
