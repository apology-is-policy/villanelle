#include "exchange.h"
#include <assert.h>
#include <inttypes.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

#ifdef BITS32
typedef uint32_t Index;
#else
typedef uint64_t Index;
#endif

static unsigned moves;
void observed_move(void) { ++moves; }

int main(void) {
    typedef struct vn2_struct_row Row;
    unsigned cases = 0, misses = 0, equal = 0;
    for (unsigned n = 0; n <= 16; ++n) {
        Row *rows = n ? malloc(n * sizeof(*rows)) : NULL;
        char *owners[16];
        assert(!n || rows);
        for (unsigned id = 0; id < n; ++id) {
            owners[id] = malloc(1);
            assert(owners[id]);
            *owners[id] = (char)(65 + id);
        }
        struct vn2_vec vector = {rows, n, n};
        for (unsigned a = 0; a <= n + 2; ++a) {
            for (unsigned b = 0; b <= n + 2; ++b) {
                for (unsigned id = 0; id < n; ++id)
                    rows[id] = (Row){id % 3, {owners[id], 1, 1}};
                const Index left = a == n + 2 ? (Index)-1 : a;
                const Index right = b == n + 2 ? (Index)-1 : b;
                const int valid = left < n && right < n;
                moves = 0;
                int32_t result = vn2_call_exchange(&vector, left, right);
                assert(result == !valid && moves == (unsigned)(valid && left != right));
                assert(vector.data == rows && vector.len == n && vector.cap == n);
                for (unsigned id = 0; id < n; ++id) {
                    unsigned expected = valid && id == left ? (unsigned)right :
                                        valid && id == right ? (unsigned)left : id;
                    assert(rows[id].rank == expected % 3);
                    assert(rows[id].owner.data == owners[expected] && *owners[expected] == (char)(65 + expected));
                    assert(rows[id].owner.len == 1 && rows[id].owner.cap == 1);
                }
                ++cases;
                misses += !valid;
                equal += valid && left == right;
            }
        }
        for (unsigned id = 0; id < n; ++id) free(owners[id]);
        free(rows);
    }
    printf("%u calls with %u bounds misses and %u valid equal-index no-ops; every returned owner checked\n",
           cases, misses, equal);
}
