#define _DEFAULT_SOURCE
#define _DARWIN_C_SOURCE
#include <assert.h>
#include <inttypes.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <sys/mman.h>
#include <unistd.h>

#if VN_BITS == 32
typedef uint32_t index_t;
#else
typedef uint64_t index_t;
#endif
struct text { const char *data; index_t len, cap; };
extern int32_t vn2_call_digest(const struct text *, uint64_t *);

int main(void) {
    size_t page = (size_t)sysconf(_SC_PAGESIZE);
    char *bytes = mmap(NULL, 2 * page, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    assert(bytes != MAP_FAILED && mprotect(bytes + page, page, PROT_NONE) == 0);
    const unsigned char encoded[][4] = {{0}, {0xc2,0x80}, {0xed,0x9f,0xbf}, {0xf4,0x8f,0xbf,0xbf}};
    const uint32_t values[] = {0, 0x80, 0xd7ff, 0x10ffff};
    uint64_t hash = UINT64_MAX;
    struct text empty = {NULL, 0, 0};
    assert(vn2_call_digest(&empty, &hash) == 0 && hash == 0);
    for (unsigned width = 1; width <= 4; ++width) {
        char *start = bytes + page - width;
        memcpy(start, encoded[width - 1], width);
        for (unsigned prefix = 0; prefix <= 1; ++prefix) {
            start[-1] = 'A';
            struct text t = {start - prefix, width + prefix, 0};
            uint64_t expected = (values[width-1] + (uint64_t)'A' * prefix) * 65537 + prefix;
            assert(vn2_call_digest(&t, &hash) == 0);
            if (hash != expected) {
                fprintf(stderr, "mismatch at width %u prefix %u expected %" PRIu64 " got %" PRIu64 "\n", width, prefix, expected, hash);
                return 7;
            }
        }
    }
    assert(munmap(bytes, 2 * page) == 0);
    puts("9 exact guarded public digests");
    return 0;
}
