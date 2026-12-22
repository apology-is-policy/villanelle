/* Run the generated directory on an input also consumed by churn.rs. */
#include <inttypes.h>
#include <stddef.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include "module.h"

/* Only the separately instrumented IR calls these functions. Inputs and
 * the driver use ordinary allocations. Count bytes requested by the IR. */
typedef union {
    max_align_t alignment;
    uint64_t bytes;
} Header;
static uint64_t live, peak, requested, calls;

void *vn2_m_realloc(void *old, uint64_t n) {
    if (n > SIZE_MAX - sizeof(Header)) abort();
    Header *before = old ? (Header *)old - 1 : NULL;
    uint64_t previous = before ? before->bytes : 0;
    Header *p = realloc(before, sizeof(Header) + n);
    if (!p || previous > live) abort();
    p->bytes = n;
    live = live - previous + n;
    if (live > peak) peak = live;
    requested += n;
    calls++;
    return p + 1;
}

void *vn2_m_malloc(uint64_t n) {
    return vn2_m_realloc(NULL, n);
}

void vn2_m_free(void *p) {
    if (p) {
        Header *h = (Header *)p - 1;
        if (h->bytes > live) abort();
        live -= h->bytes;
        free(h);
    }
}

#ifndef TUBE_CLOCK
#define TUBE_CLOCK CLOCK_MONOTONIC
#endif

static uint64_t now(void) {
    struct timespec t;
    if (clock_gettime(TUBE_CLOCK, &t)) abort();
    return (uint64_t)t.tv_sec * 1000000000 + (uint64_t)t.tv_nsec;
}

struct cost {
    uint64_t elapsed, calls, extra, requested, before, after;
};
static struct cost meter;
static unsigned marks;

int32_t vn2_ext_tube_meter(uint8_t phase) {
    if (phase != marks++ || phase > 1) abort();
    if (phase == 0) {
        peak = live;
        calls = requested = 0;
        meter.before = live;
        meter.elapsed = now();
    } else {
        meter.elapsed = now() - meter.elapsed;
        meter.calls = calls;
        meter.extra = peak - meter.before;
        meter.requested = requested;
        meter.after = live;
    }
    return 0;
}

static uint32_t word(FILE *f) {
    unsigned char b[4];
    if (fread(b, 1, 4, f) != 4) abort();
    return (uint32_t)b[0] | (uint32_t)b[1] << 8 |
           (uint32_t)b[2] << 16 | (uint32_t)b[3] << 24;
}

static uint32_t argument(const char *s, uint32_t limit) {
    char *end;
    unsigned long n = strtoul(s, &end, 10);
    if (!*s || *end || n > limit) abort();
    return (uint32_t)n;
}

int main(int argc, char **argv) {
    if (argc != 5) return 2;
    uint8_t layout = (uint8_t)argument(argv[1], 255);
    int full = strcmp(argv[2], "full") == 0;
    if (!full && strcmp(argv[2], "work")) return 2;
    FILE *f = fopen(argv[3], "rb");
    uint32_t repetitions = argument(argv[4], 100000);
    if (!f || !repetitions) return 2;
    uint32_t n = word(f), stride = word(f), nn = word(f), nw = word(f);
    if (nn > 65536 || nw > 65536) abort();
    vn2_string *strings = calloc(nn + 1, sizeof(*strings));
    uint32_t *commands = calloc(nw + 1, sizeof(*commands));
    if (!strings || !commands) abort();
    for (uint32_t i = 0; i < nn; ++i) {
        uint32_t len = word(f);
        if (len > 200) abort();
        char *data = malloc(len + 1);
        if (!data || fread(data, 1, len, f) != len) abort();
        data[len] = 0;
        strings[i] = (vn2_string){data, len, len + 1};
    }
    for (uint32_t i = 0; i < nw; ++i) commands[i] = word(f);
    if (fgetc(f) != EOF || ferror(f) || fclose(f)) abort();

    vn2_slice names = {strings, nn}, words = {commands, nw};
    uint64_t a = 0, b = 0, total_a = 0, total_b = 0, elapsed = 0;
    int failed = 0;
    for (uint32_t r = 0; r < repetitions; ++r) {
        marks = 0;
        if (full) vn2_ext_tube_meter(0);
        int32_t outcome = vn2_call_run_table(layout, n, stride, &names, &words, !full, &a, &b);
        if (full) vn2_ext_tube_meter(1);
        if (live) abort();
        if (outcome == VN2_RUN_TABLE_INVALID) {
            failed = 1;
            break;
        }
        if (outcome != VN2_RUN_TABLE_DONE || marks != 2) abort();
        elapsed += meter.elapsed;
        total_a += a;
        total_b += b;
    }
    for (uint32_t i = 0; i < nn; ++i) free((void *)strings[i].data);
    free(strings);
    free(commands);
    if (failed) {
        fputs("invalid event\n", stderr);
        return 1;
    }
    printf("%.3f,%" PRIu64 ",%" PRIu64 ",%" PRIu64 ",%" PRIu64 ",%" PRIu64
           ",%" PRIu64 ",%" PRIu64 ",%" PRIu64 ",%" PRIu64 "\n",
           (double)elapsed / repetitions, meter.calls, meter.extra, meter.requested,
           a, b, total_a, total_b, meter.before, meter.after);
    return 0;
}
