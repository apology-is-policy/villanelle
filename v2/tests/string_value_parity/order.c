#include "strings.h"
#include <assert.h>
#include <stdlib.h>
#include <string.h>

/* The keys in order. The first two are both empty: one has no address, the other
   the address past an allocation. */
static const struct { const char *data; size_t len; } samples[] = { {0, 0}, KEY_BYTES };
enum { COUNT = sizeof samples / sizeof samples[0] };

static size_t rank(size_t i) { return i ? i : 1; }

int main(void) {
    /* Each text ends where its allocation ends, so the sanitizer sees a read past it. */
    static vn2_string texts[COUNT];
    static char *storage[COUNT];
    for (size_t i = 1; i < COUNT; ++i) {
        size_t n = samples[i].len;
        storage[i] = malloc(n + 1);
        assert(storage[i]);
        memcpy(storage[i] + 1, samples[i].data, n);
        texts[i] = (vn2_string){storage[i] + 1, n, 0};
    }
    assert(!texts[0].data && !texts[0].len && texts[1].data && !texts[1].len);
    for (size_t i = 0; i < COUNT; ++i)
        for (size_t j = 0; j < COUNT; ++j) {
            vn2_map map = {0};
            assert(vn2_call_pair(&texts[i], &texts[j], &map) == VN2_PAIR_BUILT);
            size_t a = rank(i), b = rank(j);
            assert(map.len == (a == b ? 1 : 2));
            for (size_t at = 0; at < map.len; ++at) {
                const vn2_map_string_u32_entry *p = vn2_map_string_u32_entry_at(&map, at);
                size_t want = (at == 0) == (a < b) ? a : b;
                assert(p && p->key.len == texts[want].len);
                assert(p->value == (want == b ? 2 : 1));
                if (p->key.len) assert(!memcmp(p->key.data, texts[want].data, p->key.len));
            }
            for (size_t k = 0; k < COUNT; ++k) {
                uint32_t value = 0;
                int32_t tag = vn2_call_find(&map, &texts[k], &value);
                if (rank(k) == b) assert(tag == VN2_FIND_FOUND && value == 2);
                else if (rank(k) == a) assert(tag == VN2_FIND_FOUND && value == 1);
                else assert(tag == VN2_FIND_MISSING);
            }
            vn2_map_string_u32_drop(&map);
        }
    for (size_t i = 1; i < COUNT; ++i) free(storage[i]);
}
