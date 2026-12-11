#include "module.h"
#include <assert.h>
#include <string.h>
/* All other generated controls can be dead-stripped from this consumer. */
int main(void) {
    vn2_string value={0};
    assert(vn2_call_known(&value)==VN2_KNOWN_TEXT);
    assert(value.len==6 && !memcmp(value.data,"a\0\xce\xbbxy",6) && !value.cap);
}
