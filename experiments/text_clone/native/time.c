#define _POSIX_C_SOURCE 200809L
#include "module.h"
#include <assert.h>
#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

int32_t vn2_ext_response(const vn2_string *first,const vn2_string *second,uint8_t other,
                         uint64_t a,uint64_t b,vn2_text_span *out) {
    const vn2_string *s = other ? second:first;
    assert(a<=b && b<=s->len && !s->cap);
    *out=(vn2_text_span){s->data+a,b-a}; return VN2_RESPONSE_RETURNED;
}
static uint64_t now(void) {
    struct timespec t;assert(!clock_gettime(CLOCK_MONOTONIC,&t));
    return (uint64_t)t.tv_sec*1000000000+t.tv_nsec;
}
static int order(const void *a,const void *b) {
    uint64_t x=*(const uint64_t*)a,y=*(const uint64_t*)b;return (x>y)-(x<y);
}
int main(void) {
    vn2_vec catalog={0};assert(vn2_call_catalog(&catalog)==VN2_CATALOG_BUILT && catalog.len);
    vn2_string *items=catalog.data; const size_t length=items[0].len;
    char *copy=malloc(length);assert(copy);memcpy(copy,items[0].data,length);
    vn2_string external={copy,length,0};
    const char *names[]={"literal","foreign","mixed","prefix","suffix","returned"};
    enum { COUNT=16384 };
    for(unsigned mode=0;mode<6;++mode) {
        uint64_t times[11], reference=0;
        for(unsigned round=0;round<13;++round) {
            uint64_t sum=0;uint64_t begin=now();
            for (size_t i=0;i<COUNT;++i) {
                const vn2_string *s=&items[(i*769+19)%catalog.len];
                vn2_string out={0}; int32_t tag;
                if(mode==1 || (mode==2 && (i&1))) s=&external;
                if(mode==3) tag=vn2_call_projected(s,0,length-1,&out);
                else if(mode==4) tag=vn2_call_projected(s,1,length,&out);
                else if(mode==5) tag=vn2_call_returned(s,&external,i&1,0,length,&out);
                else tag=vn2_call_copy_text(s,&out);
                assert(!tag && out.len);sum+=out.len+(uint8_t)out.data[0];
                if(round==0) {
                    const char *p=mode==5 && (i&1) ? external.data : s->data;
                    if(mode==4) ++p;
                    assert(out.len==length-(mode==3||mode==4) && !memcmp(out.data,p,out.len) && !out.data[out.len]);
                    reference+=out.len+(uint8_t)p[0];
                }
                if (out.cap) free((void *)out.data);
            }
            uint64_t elapsed=now()-begin;assert(reference==sum);
            if(round>=2) times[round-2]=elapsed;
        }
        qsort(times,11,sizeof(*times),order);
        printf("%s,%u,%.3f,%.3f,%.3f,%" PRIu64 "\n",names[mode],COUNT,(double)times[5]/COUNT,
               (double)times[1]/COUNT,(double)times[9]/COUNT,reference);
    }
    for(size_t i=0;i<catalog.len;++i) assert(!items[i].cap);
    free(vn2_vec_storage(&catalog,sizeof(vn2_string)));free(copy);
}
