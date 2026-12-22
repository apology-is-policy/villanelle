/* Read a complete layout before the original server restarts on it. */
#include "module.h"
#include "queue_directory.h"

#include <stdio.h>
#include <stdlib.h>

#define CHECK(x) do { if (!(x)) { fprintf(stderr, "failed: %s\n", #x); exit(1); } } while (0)
typedef __typeof__(((vn2_vec *)0)->len) Index;

#define vn2_ext_queue_segment original_segment
#include "segment.c"
#undef vn2_ext_queue_segment

static uint32_t first, requests;

int32_t vn2_ext_queue_segment(uint32_t number, uint32_t limit, vn2_vec *out) {
    if (!requests) first = number;
    CHECK(number == first + requests && limit == 4096);
    requests++;
    return original_segment(number, limit, out);
}

int main(int argc, char **argv) {
    CHECK(argc == 2 && queue_directory_open(argv[1]) == 0);
    uint32_t oldest, current;
    vn2_vec rows;
    int32_t tag = vn2_call_inspect(0, 0, &oldest, &current, &rows);
    CHECK(queue_directory_close() == 0);
    CHECK(tag == VN2_INSPECT_SEEN && rows.len <= 4 && rows.len % 2 == 0);

    const uint32_t *p = rows.data;
    int32_t sources[] = {-1, -1};
    for (Index i = 0; i < rows.len; i += 2) {
        uint32_t id = p[i];
        CHECK(id >= 1 && id <= 2 && sources[id - 1] == -1);
        CHECK(p[i + 1] < current && p[i + 1] <= INT32_MAX);
        sources[id - 1] = (int32_t)p[i + 1];
    }
    free(vn2_vec_storage(&rows, sizeof(uint32_t)));
    printf("%u %u %u %u %d %d\n", first, requests, oldest, current, sources[0], sources[1]);
}
