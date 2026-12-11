#define _GNU_SOURCE
#include "module.h"
#include <assert.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

#if defined(__linux__) && UINTPTR_MAX > UINT32_MAX
#include <sys/mman.h>
#include <unistd.h>

static char *source;
static size_t source_size;

#ifdef SPARSE_COPY
static int backing;
/* The checked public functions still request normal readable, writable memory
 * and make their generated copies. The large source is a frozen sparse file.
 * Map its whole pages privately to give the destination the same bytes with
 * independent writes. Copy the last partial page with the system memcpy. */
extern void *__real_malloc(size_t);
extern void *__real_memcpy(void *, const void *, size_t);
extern void __real_free(void *);
static void *output;
static size_t output_size;
static unsigned large_copies;
void *__wrap_malloc(size_t bytes) {
    if (bytes < UINT32_C(0x80000000)) return __real_malloc(bytes);
    assert(!output && bytes <= source_size + 3);
    output_size = bytes;
    output = mmap(NULL, bytes, PROT_READ | PROT_WRITE, MAP_ANONYMOUS | MAP_PRIVATE, -1, 0);
    assert(output != MAP_FAILED);
    return output;
}
void *__wrap_memcpy(void *to, const void *from, size_t count) {
    if (count < UINT32_C(0x80000000)) return __real_memcpy(to, from, count);
    assert(to == output && from == source && count <= source_size && count < output_size);
    size_t page = (size_t)sysconf(_SC_PAGESIZE);
    size_t whole = count / page * page;
    assert(mmap(to, whole, PROT_READ | PROT_WRITE, MAP_FIXED | MAP_PRIVATE, backing, 0) == to);
    __real_memcpy((char *)to + whole, (const char *)from + whole, count - whole);
    ++large_copies;
    return to;
}
void __wrap_free(void *ptr) {
    if (!output || ptr != output) { __real_free(ptr); return; }
    assert(munmap(output, output_size) == 0);
    output = NULL;
}
#endif

static void upper_half(void) {
    const uint32_t high = UINT32_C(0x80000000);
    source_size = (size_t)high + 4;
    const char first = 'A', tail[] = {'!', 0, ' ', '\t'};
#ifdef SPARSE_COPY
    backing = memfd_create("text", 0);
    assert(backing >= 0 && !ftruncate(backing, (off_t)source_size));
    assert(pwrite(backing, &first, 1, 0) == 1);
    assert(pwrite(backing, tail, sizeof tail, high) == sizeof tail);
    source = mmap(NULL, source_size, PROT_READ | PROT_WRITE, MAP_PRIVATE, backing, 0);
#else
    source = mmap(NULL, source_size, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
#endif
    assert(source != MAP_FAILED);
#ifndef SPARSE_COPY
    source[0] = first;
    memcpy(source + high, tail, sizeof tail);
#endif
    const vn2_string input = {source, source_size, 0}, suffix = {"QZ", 2, 0};
    vn2_string result = {0};
    assert(vn2_call_trim_text(&input, &result) == VN2_TRIM_TEXT_RESULT);
    assert(result.len == high + 2 && result.cap >= result.len + 1);
    assert(result.data != source && result.data[0] == first && result.data[high - 1] == 0);
    assert(!memcmp(result.data + high, "!\0", 2) && !result.data[result.len]);
    ((char *)result.data)[0] = 'B';
    assert(source[0] == first);
    free((void *)result.data);
    assert(vn2_call_join_text(&input, &suffix, &result) == VN2_JOIN_TEXT_RESULT);
    assert(result.len == high + 6 && result.cap >= result.len + 1);
    assert(result.data != source && result.data[0] == first && result.data[high - 1] == 0);
    assert(!memcmp(result.data + high, tail, sizeof tail));
    assert(!memcmp(result.data + source_size, "QZ", 2) && !result.data[result.len]);
    source[0] = 'C';
    assert(result.data[0] == first);
    free((void *)result.data);
    assert(!munmap(source, source_size));
#ifdef SPARSE_COPY
    assert(large_copies == 2 && !output);
    assert(!close(backing));
#endif
}
#endif

int main(void) {
    const vn2_string small = {" x ", 3, 0};
    vn2_string out = {0};
    assert(vn2_call_trim_text(&small, &out) == VN2_TRIM_TEXT_RESULT);
    assert(out.len == 1 && out.data[0] == 'x');
    free((void *)out.data);
    assert(vn2_call_selected(&small, 0, &out) == VN2_SELECTED_RESULT);
    assert(out.len == 3 && !memcmp(out.data, small.data, 3));
    free((void *)out.data);
    assert(vn2_call_selected(&small, 1, &out) == VN2_SELECTED_MISSING);
#if defined(__linux__) && UINTPTR_MAX > UINT32_MAX
    upper_half();
#endif
}
