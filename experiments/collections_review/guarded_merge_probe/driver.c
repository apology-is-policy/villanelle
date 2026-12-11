#define _POSIX_C_SOURCE 200809L
#include "module.h"
#include "selected.h"
#include <assert.h>
#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

typedef vn2_struct_row row;
typedef int32_t (*merge_fn)(vn2_vec *, vn2_vec *, uint64_t, uint64_t, uint64_t, const vn2_struct_direction *);
extern int32_t rust_merge(vn2_vec *, vn2_vec *, uint64_t, uint64_t, uint64_t, const vn2_struct_direction *);
static size_t allocs, bytes, frees, compared_count, moved;
static int tracking;
void compared(void) { ++compared_count; }
void rows_moved(size_t n) { moved += n; }
extern void *__real_malloc(size_t);
extern void *__real_realloc(void *,size_t);
extern void __real_free(void *);
void *__wrap_malloc(size_t n) { if(tracking) {++allocs; bytes+=n;} return __real_malloc(n); }
void *__wrap_realloc(void *old,size_t n) { if(tracking) {++allocs; bytes+=n;} return __real_realloc(old,n); }
void __wrap_free(void *p) { if(tracking && p) ++frees; __real_free(p); }
static uint64_t now(void) { struct timespec t;assert(clock_gettime(CLOCK_MONOTONIC,&t)==0);return (uint64_t)t.tv_sec*1000000000+t.tv_nsec; }
typedef struct { uint32_t key,id; } rankid;
static int compare_ids(const void *av,const void *bv) {
    const rankid *a=av,*b=bv;return a->key!=b->key?(a->key>b->key)-(a->key<b->key):(a->id>b->id)-(a->id<b->id);
}
typedef struct {row *data;vn2_vec values,scratch;char **original;} sample;
static void trial(size_t n, size_t middle,int pattern,int warm,int down,int round) {
    const unsigned offset=2; const size_t total=n+2*offset,mid=offset+middle,end=offset+n;
    rankid *expected=calloc(total,sizeof(*expected));
    const char *names[]={"interleaved","opposite-blocks","ties","irregular"};
    uint32_t state=15731, running=0;
    for (size_t i=0;i<total;++i) {
        size_t local=i<offset||i>=end?0:i<mid?i-offset:i-mid;
        uint32_t key=pattern==0?2*local+(i<mid):pattern==1?local+(i<mid?n:0):local/3;
        if (pattern==3) {
            if (i==offset || i==mid) running=0;
            state=state*1664525u+1013904223u;
            running+=(state>>28); key=running;
        }
        expected[i]=(rankid){key,(uint32_t)i};
    }
    const size_t batch=
#ifdef COUNT_TRAFFIC
    1;
#else
    n<1000?96:8;
#endif
    for(int k=0;k<2;++k) {
        int method=(k+round)%2;
        merge_fn volatile merge=method?rust_merge:RAILS_MERGE;
        sample *samples=calloc(batch,sizeof(sample));
        for(size_t j=0;j<batch;++j) {
            sample *s=samples+j;
            s->data=calloc(total,sizeof(row));s->original=calloc(total,sizeof(char*));
            s->values=(vn2_vec){s->data,total,total};
            s->scratch=(vn2_vec){warm?malloc((total/2)*sizeof(row)):NULL,0,warm?total/2:0};
            for(size_t i=0;i<total;++i) {
                char *owner=malloc(8);memcpy(owner,&i,sizeof(i));
                uint32_t rank=down?UINT32_MAX-expected[i].key:expected[i].key;
                s->data[i]=(row){rank,{owner,8,8}};s->original[i]=owner;
            }
        }
        vn2_struct_direction rule={(uint8_t)down};
        allocs=bytes=frees=moved=compared_count=0;uint64_t start=now();tracking=1;
        for(size_t j=0;j<batch;++j) {
            sample *s=samples+j;
            assert(merge(&s->values,&s->scratch,offset,mid,end,&rule)==0);
        }
        tracking=0;uint64_t elapsed=now()-start;
        rankid *sorted=malloc(total*sizeof(rankid));memcpy(sorted,expected,total*sizeof(rankid));
        qsort(sorted+offset,n,sizeof(rankid),compare_ids);
        for(size_t j=0;j<batch;++j) {
            sample *s=samples+j;assert(s->scratch.len==0 && s->scratch.cap==total/2);
            for(size_t i=0;i<total;++i) {
                assert(s->data[i].owner.data==s->original[sorted[i].id]);
                assert(s->data[i].rank==(down?UINT32_MAX-sorted[i].key:sorted[i].key));
                free((void*)s->data[i].owner.data);
            }
            free(s->data);free(s->original);free(s->scratch.data);
        }
        free(sorted);free(samples);
#ifdef COUNT_TRAFFIC
        assert(allocs==(warm?0:batch) && frees==0 && bytes==(warm?0:total/2*sizeof(row)));
        assert(compared_count>0 && moved>0);
#endif
        printf("%zu,%zu,%s,%d,%d,%s,%d,%zu,%" PRIu64 ",%zu,%zu,%zu,%zu,%zu\n",n,middle,names[pattern],down,warm,method?"rust":"rails",round,batch,elapsed,compared_count,moved,allocs,bytes,frees);
    }
    free(expected);
}
int main(void) {
    puts("n,left,pattern,descending,reused,implementation,round,batch,ns,comparisons,rows_written,allocations,requested_bytes,frees");
#ifdef COUNT_TRAFFIC
    const int rounds=1;
#else
    const int rounds=10;
#endif
    for(int r=0;r<rounds;++r) for(size_t n=64;n<=4096;n*=64)
        for(int p=0;p<4;++p) for(int d=0;d<2;++d)
            for(int w=0;w<2;++w) for(int split=0;split<4;++split) {
                size_t cuts[]={n/8,n/2,n*3/4,n-1};
                trial(n,cuts[split],p,w,d,r);
            }
}
