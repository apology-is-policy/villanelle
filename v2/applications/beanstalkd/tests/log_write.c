/* Write the workload of log_replay.rs through the generated C interface.
 * Both jobs buried later have their full record in the first file. */
#include "module.h"
#include "queue_directory.h"

#include <stdio.h>
#include <stdlib.h>

#define REQUIRE(x) do { if (!(x)) { fprintf(stderr, "failed: %s\n", #x); exit(1); } } while (0)

typedef vn2_struct_log_record__record record;
static const vn2_string tube = {"default", 7, 0};

static record put(const void *file, uint64_t id, uint32_t priority, int seconds,
                  int delayed, const void *payload, uint32_t length) {
    record job = {
        .id = id, .priority = priority, .ttr = seconds * INT64_C(1000000000),
        .size = length + 2, .created = INT64_C(1700000000000000000), .state = 1
    };
    if (delayed) {
        job.state = 4;
        job.delay = INT64_C(2400000000000000000);
        job.deadline = job.created + job.delay;
    }
    vn2_slice body = {payload, length};
    REQUIRE(vn2_call_log_append__full(&file, &job, &tube, &body) == VN2_LOG_APPEND__FULL_WRITTEN);
    return job;
}

static void change(const void *file, record job, uint8_t state, uint32_t priority) {
    job.state = state;
    job.priority = priority;
    if (state == 3)
        job.reserves = job.buries = 1;
    REQUIRE(vn2_call_log_append__update(&file, &job) == VN2_LOG_APPEND__UPDATE_WRITTEN);
}

int main(int argc, char **argv) {
    REQUIRE(argc == 2 && queue_directory_open(argv[1]) == 0);
    void *first = NULL, *second = NULL;
    REQUIRE(vn2_call_log_writer__create(1, 4096, &first) == VN2_LOG_WRITER__CREATE_CREATED);
    record one = put(first, 1, 11, 45, 0, "a\0\xff" "b", 4);
    put(first, 2, 12, 60, 1, NULL, 0);
    record three = put(first, 3, 13, 1, 0, "end", 3);
    REQUIRE(vn2_call_log_writer__create(2, 4096, &second) == VN2_LOG_WRITER__CREATE_CREATED);
    REQUIRE(vn2_call_log_writer__close(first, 1) == VN2_LOG_WRITER__CLOSE_CLOSED);
    change(second, three, 3, 17);
    change(second, one, 3, 13);
    put(second, 4, 900, 1, 0, "hi", 2);
    record five = put(second, 5, 9, 4, 0, "x", 1);
    change(second, five, 0, 9);
    REQUIRE(vn2_call_log_writer__close(second, 0) == VN2_LOG_WRITER__CLOSE_CLOSED);
    REQUIRE(queue_directory_close() == 0);
    puts("Five jobs and three updates.");
}
