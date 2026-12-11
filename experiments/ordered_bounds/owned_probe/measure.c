#define _POSIX_C_SOURCE 200809L
#include <assert.h>
#include <inttypes.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include "module.h"

typedef vn2_struct_row row;
typedef int32_t (*bounds_fn)(const vn2_slice *, const row *, uint64_t *);
typedef int32_t (*first_fn)(const vn2_slice *, const row *, uint64_t *, const row **, uint64_t *);
extern int32_t rust_lower(const vn2_slice *,const row *,uint64_t *);
extern int32_t rust_upper(const vn2_slice *,const row *,uint64_t *);
extern int32_t rust_first(const vn2_slice *,const row *,uint64_t *,const row **,uint64_t *);
_Static_assert(sizeof(row)==32 && offsetof(row,id)==8,"unexpected record layout");
_Static_assert(VN2_FIRST_FOUND==0 && VN2_FIRST_MISSING==1,"unexpected outcome tags");

#ifdef COUNT
static bool counting;
static uint64_t calls, bytes;
static void record(size_t n) { if (counting) { ++calls;bytes+=n; } }
void *__real_malloc(size_t);
void *__real_calloc(size_t,size_t);
void *__real_realloc(void *,size_t);
void *__real_aligned_alloc(size_t,size_t);
int __real_posix_memalign(void **,size_t,size_t);
void *__wrap_malloc(size_t n){record(n);return __real_malloc(n);}
void *__wrap_calloc(size_t n,size_t size){record(n*size);return __real_calloc(n,size);}
void *__wrap_realloc(void *old,size_t n){record(n);return __real_realloc(old,n);}
void *__wrap_aligned_alloc(size_t a,size_t n){record(n);return __real_aligned_alloc(a,n);}
int __wrap_posix_memalign(void **p,size_t a,size_t n){record(n);return __real_posix_memalign(p,a,n);}
#endif

enum { LOWER, UPPER, FIRST };
static const char *names[]={"lower_bound","upper_bound","first_equal"};
#ifdef COMPARE_LAYOUTS
extern int32_t alt_vn2_call_lower(const vn2_slice *,const row *,uint64_t *);
extern int32_t alt_vn2_call_upper(const vn2_slice *,const row *,uint64_t *);
extern int32_t alt_vn2_call_first(const vn2_slice *,const row *,uint64_t *,const row **,uint64_t *);
extern int32_t c_lower(const vn2_slice *,const row *,uint64_t *);
extern int32_t c_upper(const vn2_slice *,const row *,uint64_t *);
extern int32_t c_first(const vn2_slice *,const row *,uint64_t *,const row **,uint64_t *);
#ifdef COUNTERFACTUAL
extern int32_t plain_lower(const vn2_slice *,const row *,uint64_t *);
extern int32_t plain_upper(const vn2_slice *,const row *,uint64_t *);
extern int32_t plain_first(const vn2_slice *,const row *,uint64_t *,const row **,uint64_t *);
#define PROTOTYPES(x) \
extern int32_t x##_vn2_call_lower(const vn2_slice *,const row *,uint64_t *); \
extern int32_t x##_vn2_call_upper(const vn2_slice *,const row *,uint64_t *); \
extern int32_t x##_vn2_call_first(const vn2_slice *,const row *,uint64_t *,const row **,uint64_t *);
PROTOTYPES(replay)
PROTOTYPES(hint)
PROTOTYPES(no_conversion)
#ifdef PREDICATES
PROTOTYPES(pred)
#define PRED_NAME , "higher_order"
#define PRED_BOUNDS , {pred_vn2_call_lower,pred_vn2_call_upper}
#define PRED_MATCH , pred_vn2_call_first
#else
#define PRED_NAME
#define PRED_BOUNDS
#define PRED_MATCH
#endif
static const char *languages[]={"rails","exit_first","same_clang_c","rust","replay","hint","no_conversion","rust_plain" PRED_NAME};
enum { NLANG=sizeof(languages)/sizeof(languages[0]) };
static const bounds_fn positions[NLANG][2]={{vn2_call_lower,vn2_call_upper},{alt_vn2_call_lower,alt_vn2_call_upper},{c_lower,c_upper},{rust_lower,rust_upper},{replay_vn2_call_lower,replay_vn2_call_upper},{hint_vn2_call_lower,hint_vn2_call_upper},{no_conversion_vn2_call_lower,no_conversion_vn2_call_upper},{plain_lower,plain_upper} PRED_BOUNDS};
static const first_fn matches[NLANG]={vn2_call_first,alt_vn2_call_first,c_first,rust_first,replay_vn2_call_first,hint_vn2_call_first,no_conversion_vn2_call_first,plain_first PRED_MATCH};
#else
enum { NLANG=4 };
static const char *languages[]={"rails","exit_first","same_clang_c","rust"};
static const bounds_fn positions[NLANG][2]={{vn2_call_lower,vn2_call_upper},{alt_vn2_call_lower,alt_vn2_call_upper},{c_lower,c_upper},{rust_lower,rust_upper}};
static const first_fn matches[NLANG]={vn2_call_first,alt_vn2_call_first,c_first,rust_first};
#endif
#else
enum { NLANG=2 };
static const char *languages[]={"rails","rust"};
static const bounds_fn positions[NLANG][2]={{vn2_call_lower,vn2_call_upper},{rust_lower,rust_upper}};
static const first_fn matches[NLANG]={vn2_call_first,rust_first};
#endif
enum{QUERIES=65536,TRIALS=11};
static uint64_t time_ns(void) {
    struct timespec t;
    assert(clock_gettime(CLOCK_MONOTONIC,&t)==0);
    return (uint64_t)t.tv_sec*1000000000+t.tv_nsec;
}
static uint64_t check(const row *base,const vn2_slice *source,const row *needles,size_t count,int op,int lang) {
    uint64_t sum=0;
    for(size_t j=0;j<count;++j) {
        const uint64_t rank=needles[j].rank;
        // rank of item i = 2 + 2 * floor(i/3). A gap exists between each pair of ranks.
        uint64_t groups=rank<2?0:(rank-1)/2;
        uint64_t low=3*groups;
        if(low>source->len)low=source->len;
        uint64_t high=low;
        while(high<source->len && base[high].rank==rank)++high;
        uint64_t got=UINT64_MAX,missing=UINT64_MAX;const row *item=NULL;
        if(op==FIRST) {
            int32_t tag=matches[lang](source,&needles[j],&got,&item,&missing);
            if(low<high) {
                assert(tag==VN2_FIRST_FOUND && got==low && item==&base[low]);
                assert(item->id.data==base[low].id.data && item->id.data!=needles[j].id.data);
                sum+=got+1+(uint64_t)(item-base);
            } else {assert(tag==VN2_FIRST_MISSING && missing==low);sum+=missing;}
        } else {
            assert(positions[lang][op](source,&needles[j],&got)==0);
            assert(got==(op==LOWER?low:high));sum+=got;
        }
    }
    return sum;
}

static uint64_t query(const row *base,const vn2_slice *source,const row *needles,size_t count,int op,int lang) {
    uint64_t sum=0;
    if(op==FIRST) {
        first_fn volatile function=matches[lang];
        for(size_t j=0;j<count;++j) {
            uint64_t got,missing;const row* item;
            if(function(source,&needles[j],&got,&item,&missing)==VN2_FIRST_FOUND)
                sum+=got+1+(uint64_t)(item-base);
            else sum+=missing;
        }
    } else {
        bounds_fn volatile function=positions[lang][op];
        for(size_t j=0;j<count;++j){
            uint64_t got;
            int32_t tag=function(source,&needles[j],&got);
            assert(tag==0);
            sum+=got;
        }
    }
    return sum;
}
static void run(size_t n) {
    row *rows=calloc(n,sizeof(row)),*needles=calloc(QUERIES,sizeof(row));
    assert(rows && needles);
    for(size_t i=0;i<n;++i){
        char text[32];int used=snprintf(text,sizeof(text),"identity-%zu",i);
        assert(used>0 && (size_t)used<sizeof(text));
        char *id=strdup(text);assert(id);
        rows[i]=(row){2+2*(i/3),{id,(size_t)used,(size_t)used+1}};
    }
    vn2_slice source={rows,n};
    for(int fixed=0;fixed<2;++fixed) {
        uint64_t state=UINT64_C(0x54f0a8c);
        for(size_t j=0;j<QUERIES;++j){
            state=state*UINT64_C(6364136223846793005)+UINT64_C(1442695040888963407);
            needles[j].rank=fixed?rows[n/2].rank:(uint32_t)((state>>32)%(rows[n-1].rank+3));
        }
        for(int op=LOWER;op<=FIRST;++op){
            uint64_t want=check(rows,&source,needles,QUERIES,op,0);
            for(int lang=1;lang<NLANG;++lang)assert(check(rows,&source,needles,QUERIES,op,lang)==want);
            for(unsigned trial=0;trial<=TRIALS;++trial)for(unsigned order=0;order<NLANG;++order){
                int lang=(order+trial+op+fixed)%NLANG;
#ifdef COUNT
                if(trial!=1)continue;
                calls=bytes=0;counting=true;
#endif
                uint64_t start=time_ns();uint64_t got=query(rows,&source,needles,QUERIES,op,lang);
                uint64_t elapsed=time_ns()-start;
#ifdef COUNT
                counting=false;
#endif
                assert(got==want);
                if(trial){
                    printf("%zu,%s,%s,%s,%u,%u,%" PRIu64 ",%" PRIu64,n,fixed?"middle":"random",names[op],languages[lang],trial,QUERIES,elapsed,got);
#ifdef COUNT
                    printf(",%" PRIu64 ",%" PRIu64,calls,bytes);
#endif
                    putchar('\n');
                }
            }
        }
    }
    for(size_t i=0;i<n;++i)free((void *)rows[i].id.data);
    free(rows);free(needles);
}
int main(void){
    printf("length,needles,query,implementation,trial,calls,elapsed_ns,checksum");
#ifdef COUNT
    printf(",allocator_calls,requested_bytes");
#endif
    putchar('\n');
    run(128);run(4096);run(65536);
}
