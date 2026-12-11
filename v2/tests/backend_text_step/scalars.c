#define _DEFAULT_SOURCE
#define _DARWIN_C_SOURCE
#include "module.h"
#include <assert.h>
#include <fcntl.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <unistd.h>

#if VN_BITS == 32
typedef uint32_t index_t;
#else
typedef uint64_t index_t;
#endif

/* Any allocation or ownership transfer made by the generated program is observable. */
void *unexpected_malloc(size_t size) { (void)size; abort(); }
void *unexpected_realloc(void *ptr, size_t size) { (void)ptr; (void)size; abort(); }
void unexpected_free(void *ptr) { (void)ptr; abort(); }

static void found(const vn2_string *s, index_t at, uint32_t expected, index_t next) {
    uint32_t v = UINT32_MAX;
    index_t n = 0;
    assert(vn2_call_step(s, at, &v, &n) == VN2_STEP_FOUND);
    assert(v == expected && n == next);
}
static void finished(const vn2_string *s, index_t at) {
    uint32_t v = UINT32_MAX;
    index_t n = 0;
    assert(vn2_call_step(s, at, &v, &n) == VN2_STEP_FINISHED);
}
static void every_scalar(void) {
    int fd = open("scalars.utf8", O_RDONLY);
    struct stat statbuf;
    assert(fd >= 0 && fstat(fd, &statbuf) == 0);
    size_t size = (size_t)statbuf.st_size;
    char *data = mmap(NULL, size, PROT_READ, MAP_PRIVATE, fd, 0);
    assert(data != MAP_FAILED && close(fd) == 0);
    vn2_string all = {data, (index_t)size, 0};
    index_t at = 0;
    unsigned count = 0;
    for (uint32_t scalar = 0; scalar <= 0x10ffff; ++scalar) {
        if (scalar >= 0xd800 && scalar <= 0xdfff) continue;
        unsigned width = scalar < 0x80 ? 1 : scalar < 0x800 ? 2 : scalar < 0x10000 ? 3 : 4;
        found(&all, at, scalar, at + width);
        for (unsigned j = 1; j < width; ++j) finished(&all, at+j);
        at += width;
        ++count;
    }
    assert(count == 1112064 && at == size);
    finished(&all, at);
    finished(&all, (index_t)-1);
    assert(munmap(data, size) == 0);
}

static void page_end(void) {
    size_t page = (size_t)sysconf(_SC_PAGESIZE);
    char *data = mmap(NULL, 2*page, PROT_READ|PROT_WRITE, MAP_PRIVATE|MAP_ANONYMOUS, -1, 0);
    assert(data != MAP_FAILED && mprotect(data+page, page, PROT_NONE) == 0);
    const unsigned char encoded[][4] = {{0}, {0xc2,0x80}, {0xed,0x9f,0xbf}, {0xf4,0x8f,0xbf,0xbf}};
    const uint32_t values[] = {0, 0x80, 0xd7ff, 0x10ffff};
    for (unsigned width = 1; width <= 4; ++width) {
        char *start = data+page-width;
        memcpy(start, encoded[width-1], width);
        const vn2_string exact = {start, width, 0};
        found(&exact, 0, values[width-1], width);
        for (unsigned at = 1; at <= width; ++at) finished(&exact, at);
    }
    const vn2_string empty = {NULL, 0, 0};
    finished(&empty, 0);
    finished(&empty, (index_t)-1);
    assert(munmap(data, 2*page) == 0);
}

/* A native 64-bit host can lend static text covering the upper half of the
   32-bit language position range. Only the final page needs physical memory. */
static void wide_offset(void) {
    if (sizeof(void *) < 8) return;
    size_t size = UINT32_MAX;
    char *data = mmap(NULL, size, PROT_READ|PROT_WRITE, MAP_PRIVATE|MAP_ANONYMOUS, -1, 0);
    assert(data != MAP_FAILED);
    memcpy(data+size-4, "\xf4\x8f\xbf\xbf", 4);
    const vn2_string all = {data, (index_t)size, 0};
    found(&all, 0x80000000u, 0, 0x80000001u);
    found(&all, (index_t)size-4, 0x10ffff, (index_t)size);
    finished(&all, (index_t)size-1);
    finished(&all, (index_t)size);
    assert(munmap(data, size) == 0);
}

static void inside_view(void) {
    const char bytes[] = "x\xf0\x9f\xa6\x8a" "e\xcc\x81\0z";
    const vn2_string owner = {bytes, sizeof(bytes)-1, 0};
    uint32_t v;
    index_t n;
    assert(vn2_call_window(&owner, 1, 9, 0, &v, &n) == VN2_WINDOW_FOUND && v == 0x1f98a && n == 4);
    assert(vn2_call_window(&owner, 1, 9, 4, &v, &n) == VN2_WINDOW_FOUND && v == 'e' && n == 5);
    assert(vn2_call_window(&owner, 1, 9, 5, &v, &n) == VN2_WINDOW_FOUND && v == 0x301 && n == 7);
    assert(vn2_call_window(&owner, 1, 9, 7, &v, &n) == VN2_WINDOW_FOUND && v == 0 && n == 8);
    assert(vn2_call_window(&owner, 1, 9, 8, &v, &n) == VN2_WINDOW_FINISHED);
    assert(vn2_call_window(&owner, 1, 9, 1, &v, &n) == VN2_WINDOW_FINISHED);
    assert(vn2_call_window(&owner, 5, 5, 0, &v, &n) == VN2_WINDOW_FINISHED);
}
int main(void) {
    every_scalar();
    page_end();
    wide_offset();
    inside_view();
    return 0;
}
