/* Rebuild all tubes for each lookup in the log written by log_tubes.rs. */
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

static unsigned requests, expected_reads = 1;
static int mixed;

int32_t vn2_ext_queue_segment(uint32_t number, uint32_t limit, vn2_vec *out) {
    CHECK(requests < expected_reads && number == requests + 1 && limit == 4096);
    requests++;
    return original_segment(number, limit, out);
}

/* Tube count, listing position, live jobs, then three counts and three
 * first job IDs in ready, delayed and buried order. */
static const uint64_t expected[][9] = {
    {5, 0, 7, 1, 0, 0, 6, 0, 0},
    {5, 1, 7, 1, 0, 2, 1, 0, 4},
    {5, 2, 7, 0, 1, 0, 0, 5, 0},
    {5, 3, 7, 0, 0, 1, 0, 0, 3},
    {5, 4, 7, 1, 0, 0, 8, 0, 0},
};

static const char *names[] = {"default", "red", "green", "blue", "gold", "gone"};

static void summary(size_t at, uint32_t writer, uint64_t next, vn2_vec *v) {
    CHECK(writer == (mixed ? 3u : 2u) && next == 10);
    CHECK(at < sizeof expected / sizeof *expected);
    CHECK(v->len == 9 && !memcmp(v->data, expected[at], sizeof expected[at]));
    free(vn2_vec_storage(v, sizeof(uint64_t)));
}

static void inspect(size_t at, uint64_t id, int32_t want) {
    vn2_string tube = {names[at], (Index)strlen(names[at]), 0};
    uint64_t next, absent_next;
    uint32_t writer, source, priority, count, absent_writer;
    uint32_t missing, large, request, failed, unsupported, version, incomplete, invalid, big;
    Index short_at, bad_at, big_at;
    vn2_vec data, counts, absent_counts;
    requests = 0;
    int32_t tag = vn2_call_inspect(
        &tube, 65535, 4096, 0, id, &writer, &next, &counts, &source, &priority, &count, &data,
        &absent_writer, &absent_next, &absent_counts, &missing, &large, &request, &failed,
        &unsupported, &version, &incomplete, &short_at, &invalid, &bad_at, &big, &big_at);
    if (tag != want)
        fprintf(stderr, "%s job %llu expected %d got %d\n", names[at], (unsigned long long)id,
                want, tag);
    CHECK(tag == want && requests == expected_reads);
    if (tag == VN2_INSPECT_SEEN) {
        summary(at, writer, next, &counts);
        int buried = id == 3 || id == 4 || id == 7;
        CHECK(source == (mixed && id >= 7 ? 2u : 1u) && priority == id + (buried ? 20 : 100));
        CHECK(count == (buried ? 2u : 0u));
        unsigned char body[] = {0, (unsigned char)('0' + id)};
        CHECK(data.len == sizeof body && !memcmp(data.data, body, sizeof body));
        free(vn2_vec_storage(&data, 1));
    } else if (tag == VN2_INSPECT_ABSENT) {
        summary(at, absent_writer, absent_next, &absent_counts);
    } else if (tag == VN2_INSPECT_INVALID) {
        CHECK(invalid == expected_reads);
        CHECK(bad_at == (expected_reads == 2 ? 362u : mixed ? 189u : 187u));
    } else {
        CHECK(tag == VN2_INSPECT_NO_TUBE || tag == VN2_INSPECT_ELSEWHERE);
    }
}

int main(int argc, char **argv) {
    CHECK(argc == 3 && queue_directory_open(argv[1]) == 0);
    mixed = !strcmp(argv[2], "mixed") || !strcmp(argv[2], "early") || !strcmp(argv[2], "late");
    if (mixed && strcmp(argv[2], "early")) expected_reads = 2;
    if (!strcmp(argv[2], "early")) {
        inspect(1, 1, VN2_INSPECT_INVALID);
        puts("Rejected file 1 at offset 189.");
    } else if (!strcmp(argv[2], "late")) {
        inspect(1, 1, VN2_INSPECT_INVALID);
        puts("Rejected file 2 at offset 362.");
    } else if (!strcmp(argv[2], "bad")) {
        inspect(1, 1, VN2_INSPECT_INVALID);
        puts("Rejected file 1 at offset 187.");
    } else {
        CHECK(!strcmp(argv[2], "good") || !strcmp(argv[2], "mixed"));
        inspect(0, 6, VN2_INSPECT_SEEN);
        inspect(1, 1, VN2_INSPECT_SEEN);
        inspect(1, 4, VN2_INSPECT_SEEN);
        inspect(1, 7, VN2_INSPECT_SEEN);
        inspect(2, 5, VN2_INSPECT_SEEN);
        inspect(3, 3, VN2_INSPECT_SEEN);
        inspect(4, 8, VN2_INSPECT_SEEN);
        inspect(0, 2, VN2_INSPECT_ABSENT);
        inspect(1, 9, VN2_INSPECT_ABSENT);
        inspect(5, 2, VN2_INSPECT_NO_TUBE);
        inspect(3, 7, VN2_INSPECT_ELSEWHERE);
        printf("Five tubes, seven jobs, next ID 10, next writer %u.\n", mixed ? 3u : 2u);
    }
    CHECK(queue_directory_close() == 0);
}
