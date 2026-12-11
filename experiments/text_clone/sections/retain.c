#include "module.h"
#include <assert.h>
#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
uint64_t study_section_extent(void);
int main(void) {
    char foreign[] = {'n', 'e', 'w'};
    vn2_string value={foreign,3,0}, copy={0};
    if (KEEP_LITERAL) assert(vn2_call_known(&value)==VN2_KNOWN_TEXT);
    assert(vn2_call_copy_text(&value,&copy)==VN2_COPY_TEXT_COPIED);
    assert(copy.len==value.len && !memcmp(copy.data,value.data,value.len));
    if (KEEP_LITERAL && QUALIFIED) assert(!copy.cap && copy.data==value.data);
    else { assert(copy.cap && copy.data!=value.data); free((void*)copy.data); }
    uint64_t extent=QUALIFIED?study_section_extent():0;
    if (QUALIFIED) assert(extent==(KEEP_LITERAL?7:0));
    printf("%" PRIu64 "\n",extent);
}
