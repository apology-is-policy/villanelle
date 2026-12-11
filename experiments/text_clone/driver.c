#define _DARWIN_C_SOURCE 1
#define _GNU_SOURCE 1
#include "study.h"
#include <assert.h>
#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <time.h>
#include <unistd.h>

static size_t made, requested;
void *study_malloc(uint64_t bytes) {
    ++made;
    requested += (size_t)bytes;
    return malloc((size_t)bytes);
}
static void dispose(vn2_string v) { if (v.cap) free((void *)v.data); }

static void check(loan input, bool shared) {
    size_t before = made, old_bytes = requested;
    vn2_string out = study_clone(input);
    assert(out.len == input.len);
    if (!input.len) {
        assert(!out.data && !out.cap);
    } else {
        assert(memcmp(out.data, input.data, input.len) == 0 && out.data[out.len] == 0);
        assert(shared ? out.data == input.data && !out.cap : out.data != input.data && out.cap == input.len + 1);
    }
    if (COUNTING) {
        bool copied = input.len && !shared;
        assert(made == before + copied);
        assert(requested == old_bytes + (copied ? input.len + 1 : 0));
    }
    dispose(out);
}

static void verify(void) {
    word length = (word)study_literal_length;
    loan lit = study_known(0);
    assert(lit.data[4] == 0 && lit.data[3] != 0 && lit.data[length] == 0);
    check(lit, STRATEGY != SAFE_COPY);
    check(study_slice(lit, 1, length), STRATEGY != SAFE_COPY);
    check(study_slice(lit, 1, 4), STRATEGY != SAFE_COPY);
    check(study_slice(lit, 1, 3), false);
    check(study_slice(lit, length, length), false);
    check(study_foreign(&(vn2_string){0}), false);
    for (size_t i = 0; i < study_literal_count; ++i) {
        loan value = study_known(i);
        assert(value.len == length);
        check(value, STRATEGY != SAFE_COPY);
    }
    long page = sysconf(_SC_PAGESIZE);
    assert(page > 0);
    size_t pages = ((size_t)length + page - 1) / page;
    size_t total = (pages + 1) * (size_t)page;
    char *storage = mmap(NULL, total, PROT_READ|PROT_WRITE, MAP_PRIVATE|MAP_ANON, -1, 0);
    assert(storage != MAP_FAILED && !mprotect(storage + pages * page, page, PROT_NONE));
    char *source = storage + pages * page - length;
    memcpy(source, lit.data, length);
    const vn2_string foreign = {source, length, 0}, positive_cap = {source, length, length};
    loan external = study_foreign(&foreign);
    check(external, false);
    check(study_foreign(&positive_cap), false);
    check(study_return(lit, external, false, 1, length), STRATEGY != SAFE_COPY);
    check(study_return(lit, external, true, 1, length), false);
    check(study_return(lit, external, false, 1, 3), false);
    vn2_string survivor = study_clone(external);
    source[0] ^= 1;
    assert(!munmap(storage, total));
    assert(survivor.cap && survivor.len == length && !memcmp(survivor.data, lit.data, length));
    dispose(survivor);
    /* A foreign API may give the same immortal address back, without private evidence. */
    check(study_foreign(&(vn2_string){lit.data, length, 0}), STRATEGY == LITERAL_REGION);
    assert(!memcmp(study_duplicate, lit.data, length + 1));
    bool merged = study_duplicate == lit.data;
    check(study_foreign(&(vn2_string){study_duplicate, length, 0}), STRATEGY == LITERAL_REGION && merged);
    printf("verified,%zu,%zu,%d,%zu,%zu\n", sizeof(loan), sizeof(vn2_text_span), merged, made, requested);
}

static uint64_t nanos(void) {
    struct timespec now;
    assert(!clock_gettime(CLOCK_MONOTONIC, &now));
    return (uint64_t)now.tv_sec * 1000000000 + (uint64_t)now.tv_nsec;
}
static int order(const void *a, const void *b) {
    uint64_t x = *(const uint64_t *)a, y = *(const uint64_t *)b;
    return (x > y) - (x < y);
}

static void timing(void) {
    enum { KNOWN, FOREIGN, MIXED, SUFFIX, PREFIX, RETURNED, SCAN, CASE_COUNT };
    const char *names[] = {"known", "foreign", "mixed", "suffix", "prefix", "returned", "scan"};
    const size_t count = 16384, scans = 16;
    size_t length = (size_t)study_literal_length;
    char *external_bytes = malloc(length);
    loan *inputs = malloc(count * sizeof(*inputs));
    assert(external_bytes && inputs);
    memcpy(external_bytes, study_literals[0], length);
    const vn2_string caller = {external_bytes, (word)length, 0};
    loan foreign = study_foreign(&caller);
    for (int kind = 0; kind < CASE_COUNT; ++kind) {
        uint64_t reference = 0;
        for (size_t i = 0; i < count; ++i) {
            size_t index = (i * 769 + 19) % study_literal_count;
            loan literal = study_known(index), input = literal;
            if (kind == FOREIGN || ((kind == MIXED || kind == SCAN) && (i & 1))) input = foreign;
            if (kind == PREFIX) input = study_slice(input, 0, (word)(length - 1));
            if (kind == SUFFIX) input = study_slice(input, 1, (word)length);
            inputs[i] = input;
            if (kind == RETURNED && (i & 1)) input = foreign;
            reference += input.len + (uint8_t)input.data[0];
        }
        uint64_t times[9];
        for (int trial = -2; trial < 9; ++trial) {
            uint64_t sum = 0, started = nanos();
            if (kind == SCAN) {
                for (size_t repeat = 0; repeat < scans; ++repeat) sum += study_read(inputs, count);
            } else {
                for (size_t i = 0; i < count; ++i) {
                    loan input = inputs[i];
                    if (kind == RETURNED) input = study_return(input, foreign, (i & 1) != 0, 0, (word)length);
                    vn2_string out = study_clone(input);
                    sum += out.len + (uint8_t)out.data[0];
                    dispose(out);
                }
            }
            uint64_t elapsed = nanos() - started;
            size_t repeats = kind == SCAN ? scans : 1;
            assert(sum == reference * repeats);
            if (trial >= 0) times[trial] = elapsed;
        }
        qsort(times, 9, sizeof(*times), order);
        size_t ops = count * (kind == SCAN ? scans : 1);
        printf("time,%s,%zu,%.4f,%.4f,%.4f,%" PRIu64 "\n", names[kind], ops,
               (double)times[4]/ops, (double)times[1]/ops, (double)times[7]/ops, reference);
    }
    free(inputs);
    free(external_bytes);
}

int main(void) {
    verify();
    if (!COUNTING) timing();
    return 0;
}
