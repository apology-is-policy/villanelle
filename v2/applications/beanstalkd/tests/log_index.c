/* Return a single inventory to log_index.rs on the same host. */
#include "module.h"
#include "queue_directory.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define CHECK(x) do { if (!(x)) { fprintf(stderr, "failed: %s\n", #x); exit(1); } } while (0)
typedef __typeof__(((vn2_vec *)0)->len) Index;

#define vn2_ext_queue_segment original_segment
#include "segment.c"
#undef vn2_ext_queue_segment

static unsigned requests;

int32_t vn2_ext_queue_segment(uint32_t number, uint32_t limit, vn2_vec *out) {
    CHECK(requests == 0 && number == 1 && limit == 65536);
    requests++;
    return original_segment(number, limit, out);
}

static void write_vector(vn2_vec *v, size_t width) {
    if (v->len)
        CHECK(fwrite(v->data, width, v->len, stdout) == v->len);
    free(vn2_vec_storage(v, width));
}

int main(int argc, char **argv) {
    CHECK(argc == 2 && queue_directory_open(argv[1]) == 0);
    uint32_t writer;
    uint64_t next;
    Index slots, indexed;
    vn2_vec names, rows, bodies;
    int32_t tag = vn2_call_inspect(&writer, &next, &slots, &indexed, &names, &rows, &bodies);
    CHECK(queue_directory_close() == 0);
    CHECK(tag == VN2_INSPECT_SEEN && requests == 1);

    /* Each number occupies eight bytes at both index widths. */
    uint64_t header[] = {writer, next, slots, indexed, names.len, rows.len, bodies.len};
    CHECK(fwrite(header, sizeof header, 1, stdout) == 1);
    write_vector(&names, 1);
    write_vector(&rows, sizeof(uint64_t));
    write_vector(&bodies, 1);
    CHECK(fflush(stdout) == 0);
}
