#include "module.h"
#include <assert.h>
#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>
typedef vn2_struct_row Row;
extern int32_t pairs_vn2_call_ordering__reverse_run_27e8_row_27e9_(vn2_vec *, uint64_t, uint64_t);
int main(void) {
    for (size_t n = 0; n <= 64; ++n) {
        Row *rows = n ? malloc(n * sizeof(*rows)) : NULL;
        char *owners[64];
        for (size_t i = 0; i < n; ++i) {
            owners[i] = malloc(1);
            assert(owners[i]);
            *owners[i] = (char)i;
        }
        vn2_vec values = {rows, n, n};
        for (size_t first = 0; first <= n; ++first) {
            for (size_t end = first; end <= n; ++end) {
                for (size_t i = 0; i < n; ++i)
                    rows[i] = (Row){(uint32_t)(i%3), {owners[i],1,1}};
                assert(!pairs_vn2_call_ordering__reverse_run_27e8_row_27e9_(&values, first, end));
                assert(values.data == rows && values.len == n && values.cap == n);
                for (size_t i = 0; i < n; ++i) {
                    size_t id = i < first || i >= end ? i : first+(end-1-i);
                    assert(rows[i].rank == id%3 && rows[i].owner.data == owners[id]);
                    assert(rows[i].owner.len == 1 && rows[i].owner.cap == 1 && *rows[i].owner.data == (char)id);
                }
            }
        }
        for (size_t i = 0; i < n; ++i) free(owners[i]);
        free(rows);
    }
}
