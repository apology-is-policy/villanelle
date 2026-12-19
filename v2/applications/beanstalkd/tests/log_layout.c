/* Compile with the pinned upstream tree on the include path. Version 7
 * writes the native Jobrec directly, including gaps between fields. */
#include "dat.h"

#include <limits.h>
#include <stddef.h>
#include <stdio.h>
#include <string.h>

#define FIELD(name, position, width) do { \
    size_t off = offsetof(Jobrec, name), bytes = sizeof record.name; \
    printf("%s %zu %zu\n", #name, off, bytes); \
    if (off != (position) || bytes != (width)) return 1; \
} while (0)

int main(void) {
    int ver = Walver;
    Jobrec record = {0};
    printf("version %d, int %zu, Jobrec %zu\n", ver, sizeof ver, sizeof record);
    if (CHAR_BIT != 8 || sizeof ver != 4 || memcmp(&ver, "\7\0\0\0", 4) ||
        sizeof record != 80)
        return 1;
    if (Invalid != 0 || Ready != 1 || Reserved != 2 || Buried != 3 || Delayed != 4)
        return 1;
    FIELD(id, 0, 8);
    FIELD(pri, 8, 4);
    FIELD(delay, 16, 8);
    FIELD(ttr, 24, 8);
    FIELD(body_size, 32, 4);
    FIELD(created_at, 40, 8);
    FIELD(deadline_at, 48, 8);
    FIELD(reserve_ct, 56, 4);
    FIELD(timeout_ct, 60, 4);
    FIELD(release_ct, 64, 4);
    FIELD(bury_ct, 68, 4);
    FIELD(kick_ct, 72, 4);
    FIELD(state, 76, 1);

    record.id = UINT64_C(0xffeeddccbbaa9988);
    record.deadline_at = -2;
    if (memcmp(&record.id, "\x88\x99\xaa\xbb\xcc\xdd\xee\xff", 8) ||
        memcmp(&record.deadline_at, "\xfe\xff\xff\xff\xff\xff\xff\xff", 8))
        return 1;
    puts("little endian, five states, 84 bytes per short record");
    return 0;
}
