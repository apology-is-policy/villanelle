// Plain C four-operand partition_point progression, built by the same Clang
// invocation as the Villanelle LLVM module. Count shrinks identically both ways.
#include <stddef.h>
#include "module.h"

typedef vn2_struct_row row;
static size_t partition(const row *rows, size_t count, uint32_t rank, int upper) {
    if (count==0) return 0;
    size_t base=0;
    while(count>1) {
        size_t half=count/2;
        size_t middle=base+half;
        int advance=upper ? rows[middle].rank<=rank : rows[middle].rank<rank;
        base=advance?middle:base;
        count-=half;
    }
    return base+(upper?rows[base].rank<=rank:rows[base].rank<rank);
}

int32_t c_lower(const vn2_slice *s,const row *n,uint64_t *out) {
    *out=partition(s->data,s->len,n->rank,0);return 0;
}
int32_t c_upper(const vn2_slice *s,const row *n,uint64_t *out) {
    *out=partition(s->data,s->len,n->rank,1);return 0;
}
int32_t c_first(const vn2_slice *s,const row *n,uint64_t *out,const row **item,uint64_t *missing) {
    size_t index=partition(s->data,s->len,n->rank,0);const row *rows=s->data;
    if(index<s->len && rows[index].rank==n->rank){*out=index;*item=&rows[index];return 0;}
    *missing=index;return 1;
}
