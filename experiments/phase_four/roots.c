/* Scans one map of `maps_u32.rails` with its root node at every eighth byte of a page.
 *
 * Usage: roots ENTRIES PAGE
 * Nothing but the map's value points to the root, so a copy of the root at another address makes
 * the same map. For each position the program prints the position and the least of five scans, in
 * nanoseconds an entry. `roots.py` builds it and reads what it prints.
 */
#include "host.h"

#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "module.h"

void *vn2_m_malloc(uint64_t n) { return malloc(n); }
void *vn2_m_realloc(void *p, uint64_t n) { return realloc(p, n); }
void vn2_m_free(void *p) { free(p); }

typedef int32_t (*scan_call)(const vn2_map *, uint64_t *, uint32_t *, uint64_t *);

int main(int argc, char **argv) {
    if (argc != 3) {
        fprintf(stderr, "usage: roots ENTRIES PAGE\n");
        return 2;
    }
    uint64_t n = strtoull(argv[1], NULL, 10), page = strtoull(argv[2], NULL, 10);
    uint32_t *keys = malloc(n * sizeof(uint32_t));
    uint32_t seed = 1729;
    for (uint64_t i = 0; i < n; i++) {
        keys[i] = (uint32_t)i * 2654435769u;
    }
    for (uint64_t i = n; i-- > 1;) {
        seed = seed * 1664525u + 1013904223u;
        uint64_t j = seed % (i + 1);
        uint32_t swap = keys[i];
        keys[i] = keys[j];
        keys[j] = swap;
    }
    vn2_slice slice = {keys, n};
    vn2_map map;
    if (vn2_call_insert_all(&slice, &map) != 0) {
        abort();
    }
    size_t size = malloc_size(map.data);
    char *room = aligned_alloc(page, page * (2 + size / page));
    scan_call volatile scan = vn2_call_scan;
    uint64_t want = 0;
    for (uint64_t at = 0; at < page; at += 8) {
        vn2_map moved = map;
        moved.data = memcpy(room + at, map.data, size);
        uint64_t least = UINT64_MAX;
        for (int round = 0; round < 5; round++) {
            uint64_t count, sum;
            uint32_t total;
            uint64_t start = nanoseconds();
            int32_t tag = scan(&moved, &count, &total, &sum);
            uint64_t took = nanoseconds() - start;
            least = took < least ? took : least;
            want = at == 0 && round == 0 ? sum : want;
            if (tag != 0 || count != n || sum != want) {
                abort();
            }
        }
        printf("%llu,%.3f\n", (unsigned long long)at, (double)least / (double)n);
    }
    return 0;
}
