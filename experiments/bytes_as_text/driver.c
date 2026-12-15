/* Times `validate` of validate.rails, compiled.
 *
 * Usage: driver PATTERN SIZE REPETITIONS
 * SIZE bytes are made by a 64-bit linear congruential generator, scalar
 * after scalar: with the PATTERN `ascii` each of one byte; with `latin`
 * one in eight of two bytes; with `cjk` each of three; with `emoji` each of
 * four; with `mixed` of one to four bytes in equal shares; and with `late`
 * of one byte, the last byte being FF, which is part of no text. A scalar
 * that the bytes left do not hold is a letter instead.
 *
 * Prints nanoseconds per call, then the allocation calls, the peak of live
 * bytes and the bytes requested by one counted call, which are zero, since
 * the kernel asks for no storage and the module calls none of the counting
 * functions of experiments/v2_measure.py; then the alternative and the
 * number of one call, and the wrapping total of both over the timed calls.
 */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#include "module.h"

void *vn2_m_malloc(uint64_t n) { return malloc(n); }
void *vn2_m_realloc(void *old, uint64_t n) { return realloc(old, n); }
void vn2_m_free(void *p) { free(p); }

typedef int32_t (*validate_call)(const vn2_slice *, uint64_t *, uint64_t *);

static uint64_t now(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return (uint64_t)t.tv_sec * 1000000000ull + (uint64_t)t.tv_nsec;
}

enum pattern { ASCII, LATIN, CJK, EMOJI, MIXED, LATE, UNKNOWN };

static enum pattern pattern_of(const char *name) {
    static const char *names[] = {"ascii", "latin", "cjk", "emoji", "mixed", "late"};
    for (int i = 0; i < UNKNOWN; i++) {
        if (strcmp(name, names[i]) == 0) {
            return (enum pattern)i;
        }
    }
    return UNKNOWN;
}

static void fill(uint8_t *out, uint64_t size, enum pattern pattern) {
    uint64_t state = 1729;
    uint64_t n = 0;
    while (n < size) {
        state = state * 6364136223846793005ull + 1442695040888963407ull;
        uint64_t r = state >> 33;
        uint64_t width = 1;
        switch (pattern) {
        case LATIN: width = r % 8 == 0 ? 2 : 1; break;
        case CJK: width = 3; break;
        case EMOJI: width = 4; break;
        case MIXED: width = 1 + r % 4; break;
        default: break;
        }
        if (width > size - n) {
            width = 1;
        }
        switch (width) {
        case 1:
            out[n] = (uint8_t)(0x20 + (r >> 8) % 95);
            break;
        case 2:
            out[n] = 0xC3;
            out[n + 1] = (uint8_t)(0x80 + (r >> 8) % 64);
            break;
        case 3:
            out[n] = (uint8_t)(0xE4 + (r >> 8) % 5);
            out[n + 1] = (uint8_t)(0x80 + (r >> 16) % 64);
            out[n + 2] = (uint8_t)(0x80 + (r >> 24) % 64);
            break;
        default:
            out[n] = 0xF0;
            out[n + 1] = 0x9F;
            out[n + 2] = (uint8_t)(0x98 + (r >> 8) % 4);
            out[n + 3] = (uint8_t)(0x80 + (r >> 16) % 64);
            break;
        }
        n += width;
    }
    if (pattern == LATE && size > 0) {
        out[size - 1] = 0xFF;
    }
}

int main(int argc, char **argv) {
    if (argc != 4) {
        fprintf(stderr, "usage: driver PATTERN SIZE REPETITIONS\n");
        return 2;
    }
    enum pattern pattern = pattern_of(argv[1]);
    uint64_t size = strtoull(argv[2], NULL, 10);
    uint64_t repetitions = strtoull(argv[3], NULL, 10);
    if (pattern == UNKNOWN || repetitions == 0) {
        return 2;
    }
    uint8_t *bytes = malloc(size ? size : 1);
    fill(bytes, size, pattern);
    vn2_slice slice = {bytes, size};
    validate_call volatile hidden = vn2_call_validate;

    uint64_t n = 0, at = 0;
    int32_t counted_tag = hidden(&slice, &n, &at);
    uint64_t counted_number = counted_tag == VN2_VALIDATE_TEXT ? n : at;

    uint64_t total = 0;
    uint64_t start = now();
    for (uint64_t r = 0; r < repetitions; r++) {
        uint64_t text = 0, invalid = 0;
        int32_t tag = hidden(&slice, &text, &invalid);
        total += (uint64_t)tag + (tag == VN2_VALIDATE_TEXT ? text : invalid);
    }
    uint64_t elapsed = now() - start;
    printf("%.3f,0,0,0,%d,%llu,%llu\n", (double)elapsed / (double)repetitions, counted_tag,
           (unsigned long long)counted_number, (unsigned long long)total);
    free(bytes);
    return 0;
}
