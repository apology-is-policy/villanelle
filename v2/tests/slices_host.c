/* A C host of `slices/to_a_host.core` (review RB23): it gives compiled code
   slices, `struct vn2_slice` with the data and the length of what each
   borrows, at their addresses, takes a slice back in a payload, gives a
   view that holds one, and lends an element of the slice that a host
   control is given. It prints what it finds, and whether the slice it took
   back points into the elements it gave. */
#include <stdint.h>
#include <stdio.h>

#include "module.h"

/* The host lends the last element of the slice it is given. */
int32_t vn2_ext_pick(const struct vn2_slice *xs, const uint32_t **out_0_one_0) {
    if (xs->len == 0) {
        return 1;
    }
    *out_0_one_0 = (const uint32_t *)xs->data + (xs->len - 1);
    return 0;
}

int main(void) {
    uint32_t values[6] = {4, 5, 6, 7, 8, 9};
    vn2_slice whole = {values, 6};

    vn2_slice part = {NULL, 0};
    __typeof__(whole.len) n = 0;
    int32_t tag = vn2_call_middle(&whole, &part, &n);
    const uint32_t *p = part.data;
    printf("middle %d %u %u %u %u %s\n", (int)tag, (unsigned)part.len, (unsigned)n, (unsigned)p[0],
           (unsigned)p[part.len - 1], p == values + 1 ? "within" : "elsewhere");

    vn2_struct_window w = {{values + 2, 3}, 1};
    uint32_t v = 0;
    tag = vn2_call_at(&w, &v);
    printf("at %d %u\n", (int)tag, (unsigned)v);

    uint32_t got = 0;
    tag = vn2_call_picked(&whole, &got);
    printf("picked %d %u\n", (int)tag, (unsigned)got);
    vn2_slice tail = {values + 1, 3};
    tag = vn2_call_picked(&tail, &got);
    printf("picked %d %u\n", (int)tag, (unsigned)got);
    return 0;
}
