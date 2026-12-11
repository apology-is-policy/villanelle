#include "module.h"
#include <assert.h>
#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct { void *p; size_t n; } block;
static block blocks[1024];
static size_t live, peak, requested, calls, bulk_copy, bulk_move;
static size_t slot(void *p) {
    for (size_t i = 0; i < 1024; ++i) if (blocks[i].p == p) return i;
    abort();
}
static void save(size_t at, void *p, size_t n) {
    assert(p != NULL);
    blocks[at]=(block){p,n};
    live+=n;
    if (live > peak) peak=live;
    requested+=n;
    ++calls;
}
void *count_malloc(size_t n) { void *p=malloc(n); save(slot(NULL),p,n); return p; }
void count_free(void *p) {
    if (!p) return;
    size_t i=slot(p);
    live-=blocks[i].n;
    blocks[i]=(block){NULL,0};
    free(p);
}
void *count_realloc(void *p,size_t n) {
    if (!p) return count_malloc(n);
    size_t i=slot(p);
    live-=blocks[i].n;
    void *new_p=realloc(p,n);
    save(i,new_p,n);
    return new_p;
}
void *count_copy(void *a,const void *b,size_t n) { bulk_copy+=n; return memcpy(a,b,n); }
void *count_move(void *a,const void *b,size_t n) { bulk_move+=n; return memmove(a,b,n); }

typedef vn2_struct_row row;
static row make(unsigned key,size_t id) {
    char *buf=count_malloc(12);
    int chars=snprintf(buf,12,"%zu",id);
    assert(chars>0 && chars<12);
    return (row){key,{buf,(uint64_t)chars,12}};
}
static void one(const char *mode,size_t n) {
    assert(live==0);
    const int reverse=!strcmp(mode,"reverse"),extend=!strcmp(mode,"extend");
    size_t len=extend?n-1:n;
    size_t at=!strcmp(mode,"left-short")?n/4:3*n/4;
    row *src=count_malloc(len*sizeof(row));
    unsigned keys[256];
    for(size_t i=0;i<len;++i) {
        keys[i]=reverse?n-i:extend?i/2:(i<at?i:i-at)/2;
        src[i]=make(keys[i],i);
    }
    vn2_vec input={src,len,len},out={0};
    row extra={0};
    if(extend) { keys[n-1]=n/8; extra=make(keys[n-1],n-1); }
    size_t initial=live;
    peak=initial;requested=0;calls=0;bulk_copy=0;bulk_move=0;
    int32_t tag=reverse?vn2_call_reverse_rows(&input,&out):
                extend?vn2_call_extend_rows(&input,&extra,&out):
                       vn2_call_merge_rows(&input,at,&out);
    assert(tag==0 && out.len==n);
    row *values=out.data;
    size_t prev=0;
    unsigned char seen[256]={0};
    for(size_t i=0;i<n;++i) {
        size_t id=strtoul(values[i].id.data,NULL,10);
        assert(id<n && !seen[id] && values[i].key==keys[id]);
        seen[id]=1;
        if(reverse) assert(id==n-i-1);
        else if(i) assert(keys[prev]<keys[id] || (keys[prev]==keys[id] && prev<id));
        prev=id;
    }
    printf("%s %zu %zu %zu %zu %zu %zu %zu\n",mode,n,sizeof(row),calls,requested,peak-initial,bulk_copy,bulk_move);
    for(size_t i=0;i<n;++i) count_free((void*)values[i].id.data);
    count_free(vn2_vec_storage(&out,sizeof(row)));
    assert(live==0);
}
int main(void) {
    puts("operation rows stride allocations requested_bytes extra_peak_bytes bulk_memcpy_bytes bulk_memmove_bytes");
    for(size_t n=16;n<=128;n*=2) {
        one("reverse",n);one("extend",n);one("left-short",n);one("right-short",n);
    }
    return 0;
}
