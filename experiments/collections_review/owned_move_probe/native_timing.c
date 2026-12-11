#define _POSIX_C_SOURCE 200809L
#include "module.h"
#include <assert.h>
#include <inttypes.h>
#include <stdlib.h>
#include <stdio.h>
#include <string.h>
#include <time.h>
typedef vn2_struct_row row;
extern int32_t rust_probe(unsigned,const vn2_vec *,const row *,size_t,vn2_vec *);
enum { REVERSE, INSERT, LEFT, RIGHT };
typedef struct {vn2_vec in,out;row extra;uint8_t keys[128];const char *original[128];} sample;
static uint64_t now(void) { struct timespec t;assert(clock_gettime(CLOCK_MONOTONIC,&t)==0);return (uint64_t)t.tv_sec*1000000000+t.tv_nsec; }
static void prepare(sample *s,int kind,size_t n,size_t mid) {
    size_t count=n-(kind==INSERT);
    row *r=malloc(count*sizeof(*r));assert(r);
    for(size_t i=0;i<n;++i) {
        uint8_t key=kind==REVERSE?n-i:kind==INSERT?(i==n-1?n/8:i/2):(i<mid?i:i-mid)/2;
        char *id=malloc(12);assert(id);
        int size=snprintf(id,12,"%zu",i);assert(size>0 && size<12);
        row v={key,{id,size,12}};s->keys[i]=key;s->original[i]=id;
        if(i==count)s->extra=v;else r[i]=v;
    }
    s->in=(vn2_vec){r,count,count};s->out=(vn2_vec){0};
}
static int invoke(sample *s,int mode,int k,size_t mid) {
    if(k>=0)return rust_probe(k,&s->in,&s->extra,mid,&s->out);
    if(mode==REVERSE)return vn2_call_reverse_rows(&s->in,&s->out);
    if(mode==INSERT)return vn2_call_extend_rows(&s->in,&s->extra,&s->out);
    return vn2_call_merge_rows(&s->in,mid,&s->out);
}
static void check(sample *s,int mode,size_t n) {
    assert(s->out.len==n);row *result=s->out.data;int seen[128]={0};size_t prev=0;
    for(size_t i=0;i<n;++i){
        size_t id=strtoul(result[i].id.data,NULL,10);
        assert(id<n && !seen[id] && result[i].key==s->keys[id] && result[i].id.data==s->original[id]);
        if(mode==REVERSE)assert(id==n-1-i);
        else if(i)assert(s->keys[id]>s->keys[prev] || (s->keys[id]==s->keys[prev] && id>prev));
        prev=id;seen[id]=1;
    }
    for(size_t i=0;i<n;++i)free((void*)result[i].id.data);
    free(vn2_vec_storage(&s->out,sizeof(row)));
}
static int cmp(const void *pa,const void *pb){uint64_t a=*(const uint64_t*)pa,b=*(const uint64_t*)pb;return(a>b)-(a<b);}
int main(void){
    const char *names[]={"reverse","extend","left-short","right-short"};
    const char *which[]={"Rails-existing","Rust-reverse-swap","Rust-linear-shift","Rust-guarded","Rust-buffer-rotate","Rust-swap-rotate","Rust-bit-plan","Rust-linear-swap","Rust-binary-swap","Rust-binary-shift","Rust-slice-reverse","Rust-stable-sort"};
    puts("operation,n,mid,implementation,p25_ns,median_ns,p75_ns,batch");
    for(size_t n=16;n<=128;n*=2)for(int mode=0;mode<4;++mode){
        size_t mid=mode==LEFT?n/4:mode==RIGHT?3*n/4:mode==INSERT?n-1:n;
        int all[6]={-1};size_t nmethod=0;
        if(mode==REVERSE){all[1]=0;all[2]=9;nmethod=3;}
        if(mode==INSERT){all[1]=1;all[2]=6;all[3]=7;all[4]=8;nmethod=5;}
        if(mode>=LEFT){all[1]=2;all[2]=3;all[3]=4;all[4]=5;all[5]=10;nmethod=6;}
        size_t batch=mode==REVERSE && n>=64?4:64;
        uint64_t times[6][12]={{0}};
        for(size_t trial=0;trial<13;++trial)for(size_t j=0;j<nmethod;++j){
            size_t index=(j+trial)%nmethod;sample *ss=calloc(batch,sizeof(sample));assert(ss);
            for(size_t i=0;i<batch;++i)prepare(&ss[i],mode,n,mid);
            uint64_t start=now();for(size_t i=0;i<batch;++i){int ok=invoke(&ss[i],mode,all[index],mid);assert(!ok);}
            uint64_t elapsed=now()-start;
            for(size_t i=0;i<batch;++i)check(&ss[i],mode,n);
            free(ss);if(trial)times[index][trial-1]=elapsed/batch;
        }
        for(size_t j=0;j<nmethod;++j){
            qsort(times[j],12,sizeof(uint64_t),cmp);
            printf("%s,%zu,%zu,%s,%"PRIu64",%"PRIu64",%"PRIu64",%zu\n",names[mode],n,mid,which[all[j]+1],times[j][2],(times[j][5]+times[j][6])/2,times[j][9],batch);
        }
    }
}
