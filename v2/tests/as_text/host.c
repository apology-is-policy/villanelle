/* A C host of `as_text/to_a_host.rails`: a caller that lends bytes and is
   given the text they are, which is those bytes where they lie, or the
   number of the bytes before the first that is no text; and a host control
   that is given the text. */
/* `MAP_ANON` is no name of ISO C, which the suite compiles this file as:
   glibc 2.35 declares it only where this is defined before the first
   header. */
#define _DEFAULT_SOURCE
#include "module.h"
#include <assert.h>
#include <stddef.h>
#include <stdint.h>
#include <string.h>
#include <sys/mman.h>
#include <unistd.h>

typedef __typeof__(((vn2_slice *)0)->len) word;

static const char *heard_data;
static word heard_len;
static unsigned calls;

int32_t vn2_ext_shout(const struct vn2_string *text, word *out) {
    ++calls;
    heard_data = text->data;
    heard_len = text->len;
    *out = text->len;
    return VN2_SHOUT_HEARD;
}

/* Lends `len` bytes at `data`: text where `at` is `len`, and otherwise
   `invalid` with `at`. */
static void expect(const uint8_t *data, size_t len, size_t at) {
    const vn2_slice line = {data, len};
    vn2_text_span text = {NULL, 99};
    word where = 99;
    int32_t tag = vn2_call_read(&line, &text, &where);
    if (at == len) {
        assert(tag == VN2_READ_TEXT);
        assert(text.data == (const char *)data && text.len == len);
    } else {
        assert(tag == VN2_READ_INVALID);
        assert(where == at);
    }
}

/* Lends bytes that end where a page that may not be read begins, so that
   a byte read past them ends the process: letters alone, of every number
   to a hundred, which compiled code tests sixteen at a time, thirty-two
   at a time and one at a time, and after them a sequence of two, three
   and four bytes cut short, which is `invalid` where it begins. */
static void at_the_end_of_a_page(void) {
    static const uint8_t cut[][3] = {{0xC3}, {0xE2, 0x82}, {0xF0, 0x9F, 0xA6}};
    const size_t page = (size_t)sysconf(_SC_PAGESIZE);
    uint8_t *pages = mmap(NULL, 2 * page, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANON, -1, 0);
    assert(pages != MAP_FAILED);
    assert(mprotect(pages + page, page, PROT_NONE) == 0);
    for (size_t letters = 0; letters <= 100; ++letters) {
        memset(pages + page - letters, 'x', letters);
        expect(pages + page - letters, letters, letters);
        for (size_t k = 0; k < 3; ++k) {
            const size_t len = letters + k + 1;
            memset(pages + page - len, 'x', letters);
            memcpy(pages + page - (k + 1), cut[k], k + 1);
            expect(pages + page - len, len, letters);
        }
    }
    assert(munmap(pages, 2 * page) == 0);
}

int main(void) {
    /* `a`, a fox of four bytes, `e` with an acute accent of two, a zero
       byte, which is a scalar like any other, and `z`. */
    static const uint8_t good[] = {'a', 0xF0, 0x9F, 0xA6, 0x8A, 0xC3, 0xA9, 0, 'z'};
    /* Thirty-three letters and then three bytes: the letters are tested
       sixteen at a time. */
    uint8_t late[36];
    const vn2_slice line = {good, sizeof good};
    word n = 0, at = 99;

    expect(good, sizeof good, sizeof good);
    expect(good, 0, 0);
    expect(NULL, 0, 0);
    /* Cut inside the fox, and inside the accent. */
    expect(good, 3, 1);
    expect(good, 6, 5);
    /* From inside the fox on: the first byte is one that follows. */
    expect(good + 2, sizeof good - 2, 0);

    memset(late, 'x', sizeof late);
    /* U+D800, which no text has. */
    late[33] = 0xED;
    late[34] = 0xA0;
    late[35] = 0x80;
    expect(late, sizeof late, 33);
    expect(late, 33, 33);
    /* U+D7FF, the scalar before it. */
    late[34] = 0x9F;
    late[35] = 0xBF;
    expect(late, sizeof late, sizeof late);
    expect(late, 35, 33);
    at_the_end_of_a_page();

    /* The host is given the text of the bytes from a position on. */
    assert(vn2_call_say(&line, 5, &n, &at) == VN2_SAY_SAID);
    assert(calls == 1 && n == sizeof good - 5);
    assert(heard_data == (const char *)good + 5 && heard_len == sizeof good - 5);
    assert(vn2_call_say(&line, 6, &n, &at) == VN2_SAY_INVALID);
    assert(calls == 1 && at == 0);
    assert(vn2_call_say(&line, sizeof good, &n, &at) == VN2_SAY_SAID);
    assert(calls == 2 && n == 0 && heard_len == 0);
    return 0;
}
