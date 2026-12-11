#define _POSIX_C_SOURCE 200809L
#include "module.h"
#include <assert.h>
#include <stdio.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
typedef vn2_struct_benchrow row;
typedef int32_t (*prepare)(vn2_vec *,uint64_t,uint8_t,uint64_t *);
extern int32_t rust_prepare(vn2_vec *,uint64_t,uint8_t,uint64_t *);
void *unexpected_malloc(size_t n) {(void)n;abort();}
void *unexpected_realloc(void *p,size_t n) {(void)p;(void)n;abort();}
void unexpected_free(void *p) {(void)p;abort();}
static uint64_t now(void){struct timespec t;assert(clock_gettime(CLOCK_MONOTONIC,&t)==0);return (uint64_t)t.tv_sec*1000000000+t.tv_nsec;}
static int timecmp(const void *av,const void *bv){uint64_t a=*(const uint64_t *)av,b=*(const uint64_t *)bv;return (a>b)-(a<b);}
typedef struct {uint32_t key,id;} rankid;
static int tiecmp(const void *av,const void *bv){
    const rankid *a=av,*b=bv;return a->key!=b->key?(a->key>b->key)-(a->key<b->key):(a->id>b->id)-(a->id<b->id);
}
enum { UP,DOWN,FEW,IRREGULAR };
static const char*names[]={"ascending","strict-descending","few-keys","irregular"};
typedef struct{row *data;char **original;vn2_vec vector;int32_t tag;uint64_t end;} sample;
static void trial(size_t n,size_t first,int pattern,int desc){
    uint32_t *keys=calloc(n+1,sizeof(*keys));rankid *expected=calloc(n+1,sizeof(*expected));
    uint32_t state=124531;
    for(size_t i=0;i<n;++i){
        state=state*1664525u+1013904223u;
        uint32_t rank=pattern==UP?i/2:pattern==DOWN?n-i:pattern==FEW?(state>>20)%5:state>>8;
        keys[i]=desc?UINT32_MAX-rank:rank;expected[i]=(rankid){rank,i};
    }
    size_t end=first;if(first<n){
        ++end;
        int down=end<n && expected[end].key<expected[end-1].key;
        while(end<n && (down?expected[end].key<expected[end-1].key:expected[end].key>=expected[end-1].key))++end;
        size_t min_end=first+32<n?first+32:n;
        if(end<min_end)end=min_end;
        qsort(expected+first,end-first,sizeof(*expected),tiecmp);
    }
    size_t batches=n>1000?16:128;
    uint64_t times[2][12]={{0}};
    for(size_t t=0;t<13;++t)for(size_t k=0;k<2;++k){
        size_t method=(k+t)%2;prepare volatile operation=method?rust_prepare:vn2_call_bench_prepare;
        sample *samples=calloc(batches,sizeof(*samples));assert(samples);
        for(size_t j=0;j<batches;++j){
            sample *s=samples+j;s->data=calloc(n+1,sizeof(row));s->original=calloc(n+1,sizeof(char*));
            assert(s->data && s->original);s->vector=(vn2_vec){s->data,n,n};
            for(size_t i=0;i<n;++i){char *id=malloc(24);assert(id);int len=snprintf(id,24,"%zu",i);assert(len>0 && len<24);
                s->original[i]=id;s->data[i]=(row){keys[i],{id,(uint64_t)len,24}};
            }
        }
        uint64_t start=now();
        for(size_t j=0;j<batches;++j){sample *s=samples+j;s->tag=operation(&s->vector,first,desc,&s->end);}
        uint64_t elapsed=now()-start;
        if(t)times[method][t-1]=elapsed*1000/batches;
        for(size_t j=0;j<batches;++j){sample *s=samples+j;assert(s->tag==(first==n?1:0));
            if(first<n)assert(s->end==end);assert(s->vector.data==s->data && s->vector.len==n && s->vector.cap==n);
            for(size_t i=0;i<n;++i){uint32_t id=expected[i].id;assert(s->data[i].rank==keys[id] && s->data[i].identity.data==s->original[id]);free((void*)s->data[i].identity.data);}
            free(s->data);free(s->original);
        }free(samples);
    }
    for(size_t k=0;k<2;++k){qsort(times[k],12,sizeof(uint64_t),timecmp);printf("%s,%zu,%zu,%d,%zu,%s,%.3f,%.3f,%.3f,%zu\n",names[pattern],n,first,desc,end,k?"rust":"rails",times[k][2]/1000.,(times[k][5]+times[k][6])/2000.,times[k][9]/1000.,batches);}
    free(keys);free(expected);
}
int main(void){
    puts("pattern,n,start,comparator_descending,end,implementation,p25_ns,median_ns,p75_ns,batch");
    for(int desc=0;desc<2;++desc){
        trial(0,0,UP,desc);trial(17,17,UP,desc);
        for(int p=0;p<4;++p){trial(17,3,p,desc);trial(32,0,p,desc);trial(64,5,p,desc);trial(4096,9,p,desc);}
    }
}
