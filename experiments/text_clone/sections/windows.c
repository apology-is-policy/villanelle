#include "module.h"
#include <assert.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <windows.h>
#if STUDY_BITS == 32
typedef uint32_t word;
#else
typedef uint64_t word;
#endif
int32_t vn2_ext_response(const vn2_string *first, const vn2_string *second,
                         uint8_t other, word a, word b, vn2_text_span *out) {
    const vn2_string *origin = other ? second : first;
    assert(a <= b && b <= origin->len);
    *out = (vn2_text_span){origin->data+a,b-a};
    return VN2_RESPONSE_RETURNED;
}
int main(void) {
    SYSTEM_INFO sys;
    GetSystemInfo(&sys);
    size_t page = sys.dwPageSize;
    char *data = VirtualAlloc(NULL,2*page,MEM_COMMIT | MEM_RESERVE,PAGE_READWRITE);
    assert(data);
    DWORD previous;
    assert(VirtualProtect(data+page,page,PAGE_NOACCESS,&previous));
    char *end = data+page-4;
    memcpy(end,"a\0bc",4);
    vn2_string external={end,4,0}, saved={0}, part={0};
    assert(vn2_call_copy_text(&external,&saved)==VN2_COPY_TEXT_COPIED);
    assert(saved.len==4 && saved.cap==5 && saved.data!=end && !saved.data[4]);
    assert(vn2_call_through_host(&external,1,1,4,&part)==VN2_THROUGH_HOST_COPIED);
    assert(part.len==3 && part.cap==4 && part.data!=end+1 && !part.data[3]);
    memset(end,'x',4);
    assert(VirtualFree(data,0,MEM_RELEASE));
    assert(!memcmp(saved.data,"a\0bc",4) && !memcmp(part.data,"\0bc",3));
    free((void*)saved.data);free((void*)part.data);
}
