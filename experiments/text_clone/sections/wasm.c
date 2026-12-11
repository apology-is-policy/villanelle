#include "module.h"
#include <stddef.h>
#include <stdint.h>
/* Small ordinary wasm32-C allocator for checking the compiler's C ABI. */
static char storage[64];
void *malloc(size_t size) { return size<=sizeof(storage)?storage:NULL; }
void free(void *p) { (void)p; }
void *memcpy(void *dest,const void *src,size_t len) {
    for(size_t i=0;i<len;i++) ((char*)dest)[i]=((const char*)src)[i];
    return dest;
}
int probe(void) {
    static char data[3]={'x',0,'y'};
    vn2_string input={data,3,0},out={0};
    if(vn2_call_copy_text(&input,&out)!=VN2_COPY_TEXT_COPIED) return 1;
    return out.len!=3 || out.cap!=4 || out.data==data || out.data[0]!='x' ||
           out.data[1]!=0 || out.data[2]!='y' || out.data[3]!=0;
}
