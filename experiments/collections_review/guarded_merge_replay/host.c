#include "module.h"
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
static unsigned state,kind,next;
static char *owners[132];
static unsigned id(const vn2_struct_row *r) {
    unsigned n;
    memcpy(&n,r->id.data,sizeof(n));
    assert(n<132 && r->id.data==owners[n]);
    return n;
}
int32_t vn2_ext_read_pair(const vn2_struct_row *a,const vn2_struct_row *b) {
    unsigned l=id(a),r=id(b);
    state=state*1664525u+1013904223u;
    unsigned reply=kind==0?(l%5==r%5?1:l%5<r%5?0:2):
                   kind==1?(next++%3):kind==2?((state>>15)%3):1;
    printf("%u,%u=%u\n",l,r,reply);
    return (int32_t)reply;
}
int main(void) {
    const unsigned lens[]={0,1,2,31,32,33,63,64,65,96,129};
    unsigned cases=0;
    for(unsigned t=0;t<sizeof lens/sizeof *lens;++t)for(kind=0;kind<4;++kind){
        unsigned n=lens[t];state=7;next=0;++cases;
        vn2_struct_row *rows=n?malloc(n*sizeof(*rows)):NULL;
        for(unsigned i=0;i<n;++i){
            char *p=malloc(sizeof i);memcpy(p,&i,sizeof i);owners[i]=p;
            rows[i]=(vn2_struct_row){{p,sizeof i,sizeof i}};
        }
        vn2_vec v={rows,n,n},out={0};
        printf("case %u %u\n",n,kind);
        assert(vn2_call_arrange(&v,&out)==0);
        unsigned seen[132]={0};vn2_struct_row *sorted=out.data;
        for(unsigned i=0;i<n;++i){
            unsigned k=id(&sorted[i]);assert(!seen[k]++);printf("final %u\n",k);
        }
        for(unsigned i=0;i<n;++i){assert(seen[i]==1);free(owners[i]);}
        free(vn2_vec_storage(&out,sizeof(*rows)));
    }
    fprintf(stderr,"%u public sorts\n",cases);
}
