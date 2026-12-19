/* Rebuild the same queue for each snapshot, then drop everything it
 * returned. The mixed log and its directory come from log_start.rs. */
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
    CHECK(requests < 2 && number == (requests == 0 ? 2 : 10) && limit == 4096);
    requests++;
    return original_segment(number, limit, out);
}

static void inspect(uint64_t id, int32_t expected, uint32_t file, uint32_t pri,
                    uint32_t buries, const char *body, size_t len) {
    vn2_string tube = {"default", 7, 0};
    uint64_t next, absent_next;
    Index ready, delayed, buried, absent_ready, absent_delayed, absent_buried;
    uint32_t writer, source, priority, count, absent_writer;
    uint32_t missing, large, request, failed, unsupported, version;
    uint32_t incomplete, invalid, other, big;
    Index short_at, bad_at, other_at, big_at;
    vn2_vec data;
    requests = 0;
    int32_t tag = vn2_call_inspect(
        &tube, 65535, 4096, 0, id, &writer, &next, &ready, &delayed, &buried,
        &source, &priority, &count, &data, &absent_writer, &absent_next, &absent_ready,
        &absent_delayed, &absent_buried, &missing, &large, &request, &failed, &unsupported,
        &version, &incomplete, &short_at, &invalid, &bad_at, &other, &other_at, &big, &big_at);
    if (tag != expected)
        fprintf(stderr, "job %llu expected %d got %d\n", (unsigned long long)id, expected, tag);
    CHECK(tag == expected && requests == 2);
    if (tag == VN2_INSPECT_SEEN) {
        CHECK(writer == 24 && next == 6);
        CHECK(ready == 1 && delayed == 1 && buried == 2);
        CHECK(source == file && priority == pri && count == buries);
        CHECK(data.len == len && (!len || !memcmp(data.data, body, len)));
        free(vn2_vec_storage(&data, 1));
    } else if (tag == VN2_INSPECT_ABSENT) {
        CHECK(absent_writer == 24 && absent_next == 6);
        CHECK(absent_ready == 1 && absent_delayed == 1 && absent_buried == 2);
    } else if (tag == VN2_INSPECT_INVALID) {
        CHECK(invalid == 10 && bad_at == 100);
    } else {
        CHECK(0);
    }
}

int main(int argc, char **argv) {
    CHECK(argc == 3 && queue_directory_open(argv[1]) == 0);
    if (!strcmp(argv[2], "bad")) {
        inspect(1, VN2_INSPECT_INVALID, 0, 0, 0, NULL, 0);
        puts("Rejected file 10 at offset 100.");
    } else {
        CHECK(!strcmp(argv[2], "good"));
        inspect(1, VN2_INSPECT_SEEN, 2, 17, 2, "a\0\xff" "b", 4);
        inspect(2, VN2_INSPECT_SEEN, 2, 12, 0, NULL, 0);
        inspect(3, VN2_INSPECT_SEEN, 2, 19, 2, "end", 3);
        inspect(4, VN2_INSPECT_ABSENT, 0, 0, 0, NULL, 0);
        inspect(5, VN2_INSPECT_SEEN, 10, 13, 0, "end", 3);
        puts("Four live jobs, next ID 6, next writer 24.");
    }
    CHECK(queue_directory_close() == 0);
}
