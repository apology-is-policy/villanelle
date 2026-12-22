/* Read one original log through the first recovered session. */
#include "module.h"
#include "queue_directory.h"

#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>

#define CHECK(x) do { if (!(x)) { fprintf(stderr, "failed: %s\n", #x); exit(1); } } while (0)
typedef __typeof__(((vn2_vec *)0)->len) Index;

#define vn2_ext_queue_segment original_segment
#include "segment.c"
#undef vn2_ext_queue_segment

static unsigned requests;

int32_t vn2_ext_queue_segment(uint32_t number, uint32_t limit, vn2_vec *out) {
    CHECK(number == 1 && requests == 0 && limit == 65536);
    requests++;
    return original_segment(number, limit, out);
}

int main(int argc, char **argv) {
    CHECK(argc == 3);
    char *end;
    unsigned long limit = strtoul(argv[2], &end, 10);
    CHECK(*end == '\0' && limit >= 88 && limit <= 4121);
    CHECK(queue_directory_open(argv[1]) == 0);
    vn2_string name;
    vn2_vec values, body;
    int32_t tag = vn2_call_inspect((uint32_t)limit, 0, 1, &values, &name, &body);
    CHECK(queue_directory_close() == 0);
    CHECK(tag == VN2_INSPECT_SEEN && requests == 1);
    CHECK(values.len == 11 || values.len == 16);
    const uint64_t *row = values.data;
    for (Index i = 0; i < values.len; i++)
        printf("%" PRIu64 " ", row[i]);
    if (values.len == 16) {
        CHECK(name.len == 7 && body.len == 1);
        CHECK(fwrite(name.data, 1, name.len, stdout) == name.len);
        printf(" %u\n", (unsigned)((const uint8_t *)body.data)[0]);
    } else {
        CHECK(name.len == 0 && body.len == 0);
        puts("missing");
    }
    if (name.cap) free((void *)name.data);
    free(vn2_vec_storage(&values, sizeof(uint64_t)));
    free(vn2_vec_storage(&body, 1));
    return ferror(stdout) ? 1 : 0;
}
