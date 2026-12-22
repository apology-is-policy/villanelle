#ifndef QUEUE_HISTORY_BYTES_H
#define QUEUE_HISTORY_BYTES_H

#include <stdint.h>
#include <string.h>

/* Append the expected record to zeroed storage. Action six
 * removed the ticket before the attempted second write. */
static size_t history_entry(unsigned char *dst, int action, int mode) {
    if (action == 6)
        return 0;
    static const unsigned char states[] = {4, 1, 2, 2, 4, 1, 0, 3, 1};
    static const int64_t deadlines[] = {5000000007, 0, 3000000010, 3000000099,
                                        4000000037, 0, 0, 0, 0};
    unsigned char *r = dst + 4;
    if (!mode) {
        dst[0] = 4;
        memcpy(r, "blue", 4);
        r += 4;
        dst[89] = 255;
        dst[90] = 13;
        dst[91] = 10;
    }
    r[0] = 2;
    r[8] = action >= 7 ? 88 : action == 4 ? 72 : 15;
    int64_t delay = action == 4 ? 4000000000 : 5000000000;
    int64_t ttr = 3000000000;
    memcpy(r + 16, &delay, 8);
    memcpy(r + 24, &ttr, 8);
    r[32] = 4;
    r[40] = 2;
    if (mode != 2)
        memcpy(r + 48, &deadlines[action], 8);
    r[56] = action >= 2;
    r[60] = action == 5;
    r[64] = action == 4;
    r[68] = action >= 7;
    r[72] = action == 1 || action == 8;
    r[76] = mode == 2 ? 0 : states[action];
    return mode ? 84 : 92;
}

#endif
