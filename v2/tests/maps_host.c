/* A C host of the program `MAPS_TO_A_HOST` of `backend.rs` (oracle section
 * 16.46). It gives `extend` a map string ⇀ pair as a sorted array of N
 * entries, the keys k00000, k00002, ... with the values {i, 1000 + i}, and
 * reads the map that comes back, with k00003 ↦ {7, 77} added, only through
 * the accessor functions of its type, then drops it by them; past one leaf
 * of 64 entries it is a tree (oracle section 16.47). The module's
 * requests go to counting functions, which the host's own requests go
 * through too, so that `live 0` says that the drop released every key, value
 * and block of the map, of a tree as of an array. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "module.h"

static long live;
void *t_malloc(uint64_t n) {
    live++;
    return malloc(n);
}
void *t_realloc(void *old, uint64_t n) {
    if (old == NULL) live++;
    return realloc(old, n);
}
void t_free(void *p) {
    if (p != NULL) {
        live--;
        free(p);
    }
}

static vn2_string text(unsigned i) {
    char buffer[16];
    int n = snprintf(buffer, sizeof buffer, "k%05u", i);
    char *data = t_malloc((uint64_t)n);
    memcpy(data, buffer, (size_t)n);
    return (vn2_string){data, (size_t)n, (size_t)n};
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    unsigned n = (unsigned)strtoul(argv[1], NULL, 10);
    vn2_map_string_pair_entry *entries = n ? t_malloc(n * sizeof *entries) : NULL;
    for (unsigned i = 0; i < n; i++) {
        entries[i] = (vn2_map_string_pair_entry){text(2 * i), {(uint8_t)i, 1000 + i}};
    }
    vn2_map given = {entries, n, n}, out;
    vn2_string key = text(3);
    int32_t tag = vn2_call_extend(&given, &key, 77, &out);
    printf("%u: %d %llu", n, tag, (unsigned long long)out.len);
    /* Each entry in order: keys ascend, and each has the value it was given. */
    int right = 1;
    char last[16] = "";
    for (uint64_t i = 0; i < out.len; i++) {
        const vn2_map_string_pair_entry *e = vn2_map_string_pair_entry_at(&out, i);
        char name[16];
        snprintf(name, sizeof name, "%.*s", (int)e->key.len, e->key.data);
        unsigned k = (unsigned)strtoul(name + 1, NULL, 10);
        if (i > 0 && strcmp(last, name) >= 0) right = 0;
        if (k == 3 ? e->value.a != 7 || e->value.b != 77
                   : k % 2 != 0 || e->value.a != (uint8_t)(k / 2) || e->value.b != 1000 + k / 2) {
            right = 0;
        }
        if (n <= 3) printf(" %s=%u,%llu", name, e->value.a, (unsigned long long)e->value.b);
        strcpy(last, name);
    }
    /* What the map is the test reads from the representation, which a host
     * need not know: an array up to one leaf, a tree past it. */
    const char *kind = out.cap == VN2_VEC_TAIL ? "tree" : "array";
    vn2_map_string_pair_drop(&out);
    printf(" %s %s live %ld\n", kind, right ? "right" : "wrong", live);
    return 0;
}
