#include "module.h"
#include <assert.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#if STUDY_BITS == 32
typedef uint32_t word;
#else
typedef uint64_t word;
#endif
void *study_malloc(uint64_t size) { return malloc(size); }
extern int32_t vn2_call_other(vn2_string *);
int32_t vn2_ext_response(const vn2_string *first,const vn2_string *second,uint8_t other,word a,word b,vn2_text_span *out) {
    const vn2_string *parent=other?second:first;
    assert(!first->cap && !second->cap && a<=b && b<=parent->len);
    *out=(vn2_text_span){parent->data+a,b-a};return VN2_RESPONSE_RETURNED;
}
int main(void) {
    vn2_string known={0}, part={0};assert(vn2_call_other(&known)==0 && !known.cap && known.len==19);
    assert(vn2_call_through_host(&known,1,5,known.len,&part)==VN2_THROUGH_HOST_COPIED);
    assert(part.len==14 && !memcmp(part.data,"another object",14) && !part.data[14]);
    if (QUALIFIED) assert(!part.cap && part.data==known.data+5);
    else { assert(part.cap && part.data!=known.data+5); free((void *)part.data); }
    /* A C borrower can include the real generated zero in its UTF-8 data.
       Read exactly that many bytes and still give the returned owner a sentinel. */
    vn2_string first={0};
    assert(vn2_call_known(&first)==VN2_KNOWN_TEXT);
    vn2_string atoms[]={first,known};
    for (unsigned index=0;index<2;index++) {
        vn2_string data=atoms[index], copied={0};
        assert(data.data[data.len]==0);
        data.len++;
        assert(vn2_call_copy_text(&data,&copied)==VN2_COPY_TEXT_COPIED);
        assert(copied.len==data.len && !memcmp(copied.data,data.data,data.len));
        assert(copied.data[copied.len]==0);
        if(copied.cap) free((void *)copied.data);
        else assert(QUALIFIED && copied.data==data.data);
    }
}
