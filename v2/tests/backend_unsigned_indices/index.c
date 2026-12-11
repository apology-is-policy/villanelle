#define _DEFAULT_SOURCE
#include "module.h"
#include <assert.h>
#include <stdint.h>
#if defined(__linux__) && UINTPTR_MAX > UINT32_MAX
#include <sys/mman.h>
#endif

static void verify(const unsigned char *data, uint32_t length, uint32_t at, uint8_t expected) {
    const vn2_slice input = {data, length};
    const uint8_t *selected = NULL;
    uint8_t value, observed;
    assert(vn2_call_locate(&input, at, &selected) == VN2_LOCATE_FOUND);
    assert(selected == data + at);
    assert(vn2_call_inspect(&input, at, &value, &observed) == VN2_INSPECT_FOUND);
    assert(value == expected && observed == expected);
    assert(vn2_call_locate(&input, length, &selected) == VN2_LOCATE_MISSING);
    assert(vn2_call_inspect(&input, length, &value, &observed) == VN2_INSPECT_MISSING);
}

int main(void) {
    const unsigned char small[] = {13, 177};
    verify(small, sizeof small, 1, 177);
#if defined(__linux__) && UINTPTR_MAX > UINT32_MAX
    /* The vector is a valid borrowed contiguous byte array. Only this page
     * is physically written. Check the returned address before reading it. */
    const uint32_t index = UINT32_C(0x80000004);
    const uint32_t length = index + 8;
    unsigned char *mapping = mmap(NULL, (size_t)length, PROT_READ | PROT_WRITE,
                                  MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    assert(mapping != MAP_FAILED);
    mapping[index] = 231;
    verify(mapping, length, index, 231);
    assert(munmap(mapping, length) == 0);
#endif
}
