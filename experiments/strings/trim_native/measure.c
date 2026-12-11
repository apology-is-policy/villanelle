#define _POSIX_C_SOURCE 200809L
#include "trim.h"
#include <assert.h>
#include <inttypes.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

extern int32_t rust_stripped(const vn2_string *, vn2_string *);
typedef int32_t (*Strip)(const vn2_string *, vn2_string *);
static Strip volatile functions[] = {vn2_call_stripped, rust_stripped};
enum { SAMPLES = 32, TRIALS = 14 };
enum Edge { ASCII, UNICODE };
struct Work { const char *name; size_t body, lead, tail; enum Edge edge; int rich; };
static const struct Work jobs[] = {
    {"empty", 0, 0, 0, ASCII, 0},
    {"ascii_plain_16", 16, 0, 0, ASCII, 0},
    {"ascii_plain_256", 256, 0, 0, ASCII, 0},
    {"ascii_plain_4096", 4096, 0, 0, ASCII, 0},
    {"ascii_leading_16", 32, 16, 0, ASCII, 0},
    {"ascii_trailing_16", 32, 0, 16, ASCII, 0},
    {"ascii_both_16", 32, 16, 16, ASCII, 0},
    {"ascii_only_256", 0, 128, 128, ASCII, 0},
    {"unicode_plain", 32, 0, 0, UNICODE, 1},
    {"unicode_leading_8", 32, 8, 0, UNICODE, 1},
    {"unicode_trailing_8", 32, 0, 8, UNICODE, 1},
    {"unicode_both_8", 32, 8, 8, UNICODE, 1},
    {"unicode_only_256", 0, 128, 128, UNICODE, 1},
    {"mixed_interior_4096", 4096, 3, 5, UNICODE, 1},
};

struct Sample { vn2_string input; unsigned char *original; size_t start, kept; };
static int watch;
static uint64_t calls_alloc, bytes_alloc, calls_free;
extern void *__real_malloc(size_t);
extern void *__real_calloc(size_t,size_t);
extern void *__real_realloc(void *,size_t);
extern void __real_free(void *);
void *__wrap_malloc(size_t n) {
    if (watch) { ++calls_alloc; bytes_alloc += n; }
    return __real_malloc(n);
}
void *__wrap_calloc(size_t n, size_t width) {
    if (watch) { ++calls_alloc; bytes_alloc += n * width; }
    return __real_calloc(n, width);
}
void *__wrap_realloc(void *old, size_t n) {
    if (watch) { ++calls_alloc; bytes_alloc += n; }
    return __real_realloc(old, n);
}
void __wrap_free(void *p) {
    if (watch && p) ++calls_free;
    __real_free(p);
}
static uint64_t now(void) {
    struct timespec t;
    assert(clock_gettime(CLOCK_MONOTONIC, &t) == 0);
    return (uint64_t)t.tv_sec * UINT64_C(1000000000) + (uint64_t)t.tv_nsec;
}
static size_t append_edge(unsigned char *dst, size_t count, enum Edge edge, size_t salt) {
    static const char *const unicode[] = {"\xc2\xa0", "\xe2\x80\x83", "\xe3\x80\x80",
        "\xc2\x85", "\xe2\x80\xaf", "\xe1\x9a\x80", "\t"};
    static const char ascii[] = {' ', '\t', '\r', '\n', '\f', '\v'};
    size_t at=0;
    for (size_t i=0; i<count; ++i) {
        if (edge == ASCII) dst[at++] = ascii[(i+salt) % sizeof ascii];
        else {
            const char *piece = unicode[(i+salt) % (sizeof unicode / sizeof *unicode)];
            size_t len = strlen(piece); memcpy(dst+at,piece,len); at+=len;
        }
    }
    return at;
}
static struct Sample make_sample(const struct Work *w, size_t salt) {
    static const unsigned char interior[] = {'e',0xcc,0x81,0xf0,0x9f,0x98,0x80,0,0xc2,0xa0};
    unsigned char *data = malloc(1+w->body+3*(w->lead+w->tail)); assert(data);
    size_t start=append_edge(data,w->lead,w->edge,salt);
    for (size_t j=0; j<w->body; ++j) data[start+j]=(unsigned char)('A'+(j+salt)%26);
    if (w->rich && w->body>=16) memcpy(data+start+3,interior,sizeof interior);
    size_t end=start+w->body;
    size_t len=end+append_edge(data+end,w->tail,w->edge,salt+2);
    data[len]=0;
    unsigned char *snapshot = malloc(len+1); assert(snapshot);
    memcpy(snapshot,data,len+1);
    return (struct Sample){{(const char *)data,len,0},snapshot,start,w->body};
}
static uint64_t digest(const unsigned char *data,size_t len) {
    if (!len) return 7;
    return len*UINT64_C(513)+data[0]*UINT64_C(257)+data[len/2]*UINT64_C(17)+data[len-1];
}
static void measure(const struct Work *w) {
    struct Sample samples[SAMPLES];
    const size_t calls = w->lead+w->tail>=128 ? 8192 : 32768;
    uint64_t checksum=0, input_bytes=0, expected_allocs=0, expected_bytes=0, copy_bytes=0;
    for (size_t k=0;k<SAMPLES;++k) samples[k]=make_sample(w,k);
    for (size_t i=0;i<calls;++i) {
        struct Sample *s=&samples[i%SAMPLES];
        checksum+=digest(s->original+s->start,s->kept)*(i+1);
        input_bytes+=s->input.len;
        copy_bytes+=s->kept;
        if (s->kept) { ++expected_allocs; expected_bytes+=s->kept+1; }
    }
    for (size_t lang=0;lang<2;++lang) for (size_t k=0;k<SAMPLES;++k) {
        const struct Sample *s=&samples[k];
        vn2_string got={0};
        assert(functions[lang](&s->input,&got)==0 && got.len==s->kept);
        if (got.len) {
            assert(got.data!=s->input.data && got.cap>=got.len+1);
            assert(!memcmp(got.data,s->original+s->start,got.len) && got.data[got.len]==0);
        }
        if (got.cap) free((void *)got.data);
    }
    for (size_t trial=0;trial<=TRIALS;++trial) for (size_t slot=0;slot<2;++slot) {
        size_t lang=(trial+slot)%2;
        Strip strip=functions[lang];
        calls_alloc=bytes_alloc=calls_free=0; uint64_t sum=0;
        watch=1;
        uint64_t start=now();
        for(size_t i=0;i<calls;++i) {
            const struct Sample *s=&samples[i%SAMPLES]; vn2_string out={0};
            int32_t tag=strip(&s->input,&out);
            sum+=(digest((const unsigned char *)out.data,out.len)+(uint32_t)tag)*(i+1);
            if (out.cap) free((void *)out.data);
        }
        uint64_t duration=now()-start;
        watch=0;
        assert(sum==checksum && calls_alloc==expected_allocs && bytes_alloc==expected_bytes && calls_free==expected_allocs);
        if(trial) printf("%s,%s,%zu,%zu,%"PRIu64",%"PRIu64",%"PRIu64",%"PRIu64",%"PRIu64",%"PRIu64"\n",
            w->name,lang?"rust":"rails",trial,calls,duration,input_bytes,copy_bytes,calls_alloc,bytes_alloc,calls_free);
    }
    for(size_t k=0;k<SAMPLES;++k) {
        struct Sample *s=&samples[k];
        assert(!memcmp(s->input.data,s->original,s->input.len+1));
        free((void *)s->input.data); free(s->original);
    }
}
int main(void) {
    puts("workload,implementation,trial,calls,elapsed_ns,input_bytes,copied_bytes,allocations,requested_bytes,frees");
    for(size_t i=0;i<sizeof jobs/sizeof *jobs;++i) measure(&jobs[i]);
}
