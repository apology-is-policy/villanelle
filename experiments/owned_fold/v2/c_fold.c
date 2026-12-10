/* The fold of `fold.rs` written in C, under the name and the interface of the
   compiled kernel (`vn2_call_fold` of `vn2 emit-c`), so that `driver.c` calls
   it as it calls the compiled module. `layout.py` compiles it with the driver
   at -O3 -flto, as it compiles the module. */
#include <stdint.h>

#include "module.h"

int32_t vn2_call_fold(const struct vn2_slice *weights, uint32_t target, uint32_t *exhausted,
                      uint32_t *reached, uint32_t *offline, uint32_t *overflow) {
    const uint32_t *readings = weights->data;
    uint32_t state = 0;
    for (uint64_t i = 0; i < weights->len; i++) {
        if (readings[i] == 0) {
            *offline = state;
            return 2;
        }
        uint32_t next;
        if (__builtin_add_overflow(state, readings[i], &next)) {
            *overflow = state;
            return 3;
        }
        state = next;
        if (state >= target) {
            *reached = state;
            return 1;
        }
    }
    *exhausted = state;
    return 0;
}
