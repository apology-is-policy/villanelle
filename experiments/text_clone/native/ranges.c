#define _DARWIN_C_SOURCE 1
#define _GNU_SOURCE 1
#include "module.h"
#include <assert.h>
#include <stdbool.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <unistd.h>
#if STUDY_BITS == 32
typedef uint32_t word;
#else
typedef uint64_t word;
#endif
static size_t made, bytes;
void *study_malloc(uint64_t n) { ++made; bytes += (size_t)n; return malloc((size_t)n); }

int32_t vn2_ext_response(const vn2_string *first, const vn2_string *second,
                         uint8_t from_second, word a, word b, vn2_text_span *out) {
    assert(!first->cap && !second->cap);
    const vn2_string *chosen = from_second ? second : first;
    assert(a <= b && b <= chosen->len);
    *out = (vn2_text_span){chosen->data + a, b-a};
    return VN2_RESPONSE_RETURNED;
}

static void result(vn2_string out, const char *source, word len, bool shares,
                   size_t before, size_t old_bytes) {
    assert(out.len == len);
    if (!len) {
        assert(!out.data && !out.cap);
    } else {
        assert(!memcmp(out.data, source, len));
        assert(out.data[len] == 0);
        assert(shares ? !out.cap && out.data == source : out.cap == len+1 && out.data != source);
    }
    bool allocates = len && !shares;
    assert(made == before + allocates);
    assert(bytes == old_bytes + (allocates ? len + 1 : 0));
    if (out.cap) free((void *)out.data);
}

int main(void) {
    const char original[] = {'a',0,(char)0xce,(char)0xbb,'x','y'};
    vn2_string literal = {0};
    assert(vn2_call_known(&literal) == VN2_KNOWN_TEXT);
    assert(literal.len==6 && !literal.cap && !memcmp(original,literal.data,6) && !literal.data[6]);
    long page=sysconf(_SC_PAGESIZE); assert(page>6);
    char *m=mmap(NULL,(size_t)page*2,PROT_READ|PROT_WRITE,MAP_PRIVATE|MAP_ANON,-1,0);
    assert(m!=MAP_FAILED && !mprotect(m+page,(size_t)page,PROT_NONE));
    char *external = m+page-6; memcpy(external,original,6);
    vn2_string foreign={external,6,0}, heap_header={external,6,6};
    /* An ordinary foreign lend ends at a guard page, including its whole length.
       Exercise it before shorter ranges that can visibly expose an incorrect share. */
    vn2_string whole={0};
    size_t before_whole=made, bytes_before_whole=bytes;
    assert(vn2_call_copy_text(&foreign,&whole)==VN2_COPY_TEXT_COPIED);
    result(whole,external,6,false,before_whole,bytes_before_whole);
    const vn2_string *inputs[]={&literal,&foreign,&heap_header};
    const bool boundary[]={true,true,true,false,true,true,true};
    for (unsigned i=0;i<3;++i) {
        for (word a=0;a<=7;++a) for(word b=0;b<=7;++b) {
            size_t before=made, old_bytes=bytes; vn2_string out={0};
            int32_t tag=vn2_call_projected(inputs[i],a,b,&out);
            if (a>b || b>6 || !boundary[a] || !boundary[b]) {
                assert(tag==VN2_PROJECTED_INVALID && !out.data && made==before);
                continue;
            }
            assert(tag==VN2_PROJECTED_COPIED);
            bool shares=CANDIDATE && i==0 && (b==6 || b==1);
            result(out,inputs[i]->data+a,b-a,shares,before,old_bytes);
        }
        size_t before=made, old_bytes=bytes; vn2_string out={0};
        assert(vn2_call_copy_text(inputs[i],&out)==VN2_COPY_TEXT_COPIED);
        result(out,inputs[i]->data,6,CANDIDATE && i==0,before,old_bytes);
    }
    for(unsigned other=0;other<2;++other) for (word b=1;b<=6;++b) {
        if (!boundary[b]) continue;
        size_t before=made, old_bytes=bytes; vn2_string out={0};
        assert(vn2_call_through_host(&foreign,other,0,b,&out)==VN2_THROUGH_HOST_COPIED);
        result(out,other?external:literal.data,b,CANDIDATE&&!other&&(b==1||b==6),before,old_bytes);
    }
    vn2_string survivor={0};
    assert(vn2_call_through_host(&foreign,1,1,6,&survivor)==VN2_THROUGH_HOST_COPIED);
    assert(survivor.cap && survivor.data!=external+1);
    external[1]='z'; assert(!munmap(m,(size_t)page*2));
    assert(!memcmp(survivor.data,original+1,5) && !survivor.data[5]);
    free((void *)survivor.data);
}
