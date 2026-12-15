/* Compares one validator, linked as `prefix`, with the table of well-formed
   UTF-8 (Unicode, table 3-7) read byte by byte, on two families of bytes:
   letters around every first and second byte with sixteen chosen third and
   fourth bytes, cut after one to six bytes; and letters of every number to
   150 at eight alignments with a byte that is no letter at every position,
   and a scalar of two or four bytes at every position with such a byte at
   every later one. Prints the number of cases and of those that differ.
   README.md has the commands. */
#include <stdint.h>
#include <stdio.h>
#include <string.h>

uint64_t prefix(const uint8_t *, uint64_t);

static unsigned long long cases, wrong;

static uint64_t reference(const uint8_t *s, uint64_t n) {
    uint64_t i = 0;
    while (i < n) {
        uint8_t a = s[i];
        uint64_t left = n - i;
        if (a < 0x80) {
            i += 1;
        } else if (a >= 0xC2 && a <= 0xDF) {
            if (left < 2 || s[i + 1] < 0x80 || s[i + 1] > 0xBF) {
                return i;
            }
            i += 2;
        } else if (a >= 0xE0 && a <= 0xEF) {
            uint8_t low = a == 0xE0 ? 0xA0 : 0x80, high = a == 0xED ? 0x9F : 0xBF;
            if (left < 3 || s[i + 1] < low || s[i + 1] > high || s[i + 2] < 0x80 || s[i + 2] > 0xBF) {
                return i;
            }
            i += 3;
        } else if (a >= 0xF0 && a <= 0xF4) {
            uint8_t low = a == 0xF0 ? 0x90 : 0x80, high = a == 0xF4 ? 0x8F : 0xBF;
            if (left < 4 || s[i + 1] < low || s[i + 1] > high || s[i + 2] < 0x80 || s[i + 2] > 0xBF
                || s[i + 3] < 0x80 || s[i + 3] > 0xBF) {
                return i;
            }
            i += 4;
        } else {
            return i;
        }
    }
    return n;
}

static void expect(const uint8_t *s, uint64_t n, const char *family) {
    uint64_t want = reference(s, n), got = prefix(s, n);
    cases++;
    if (got != want && wrong++ < 10) {
        printf("%s, %llu bytes: %llu, expected %llu\n", family, (unsigned long long)n,
               (unsigned long long)got, (unsigned long long)want);
    }
}

static void sequences(void) {
    static const uint8_t pick[] = {0x00, 0x3F, 0x41, 0x7F, 0x80, 0x8F, 0x90, 0x9F,
                                   0xA0, 0xBF, 0xC0, 0xC2, 0xE0, 0xED, 0xF4, 0xFF};
    static const int before[] = {0, 1, 15, 16, 17, 33, 47, 48, 49, 63, 64, 65, 80, 81, 97};
    uint8_t buffer[128];
    for (unsigned at = 0; at < sizeof before / sizeof *before; at++) {
        int lead = before[at];
        memset(buffer, 'a', sizeof buffer);
        for (int b0 = 0; b0 < 256; b0++) {
            for (int b1 = 0; b1 < 256; b1++) {
                for (unsigned i2 = 0; i2 < sizeof pick; i2++) {
                    for (unsigned i3 = 0; i3 < sizeof pick; i3++) {
                        buffer[lead] = (uint8_t)b0;
                        buffer[lead + 1] = (uint8_t)b1;
                        buffer[lead + 2] = pick[i2];
                        buffer[lead + 3] = pick[i3];
                        for (int tail = 1; tail <= 6; tail++) {
                            expect(buffer, (uint64_t)(lead + tail), "a sequence after letters");
                        }
                    }
                }
            }
        }
    }
}

static void letters(void) {
    static uint8_t space[8 + 150 + 8];
    static const uint8_t two[] = {0xC3, 0xA9}, four[] = {0xF0, 0x9F, 0xA6, 0x8A};
    for (unsigned off = 0; off < 8; off++) {
        uint8_t *s = space + off;
        for (unsigned n = 0; n <= 150; n++) {
            memset(space, 0xFF, sizeof space);
            memset(s, 'a', n);
            expect(s, n, "letters");
            for (unsigned p = 0; p < n; p++) {
                s[p] = 0x80;
                expect(s, n, "letters and a byte");
                s[p] = 'a';
                for (unsigned width = 2; width <= 4; width += 2) {
                    const uint8_t *scalar = width == 2 ? two : four;
                    if (p + width > n) {
                        memcpy(s + p, scalar, n - p);
                        expect(s, n, "letters and a scalar cut short");
                        memset(s + p, 'a', n - p);
                        continue;
                    }
                    memcpy(s + p, scalar, width);
                    expect(s, n, "letters and a scalar");
                    for (unsigned r = p + width; r < n; r++) {
                        s[r] = 0xFF;
                        expect(s, n, "letters, a scalar and a byte");
                        s[r] = 'a';
                    }
                    memset(s + p, 'a', width);
                }
            }
        }
    }
}

int main(void) {
    sequences();
    letters();
    printf("%llu cases, %llu wrong\n", cases, wrong);
    return wrong != 0;
}
