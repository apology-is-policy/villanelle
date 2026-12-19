/* Stop in the second append without running close or fault release.
 * This simulates a process exit after a known prefix reached the file.
 * It says nothing about write ordering after power loss. */
#include "module.h"
#include "queue_directory.h"

#include <stdio.h>
#include <stdlib.h>
#include <sys/uio.h>
#include <unistd.h>

static int stop = -1;

static ssize_t transfer(int fd, const struct iovec *vec, int count) {
    if (stop < 0)
        return writev(fd, vec, count);
    if (count != 2 || vec[0].iov_len != 1 || vec[1].iov_len != 83 || stop > 84)
        _exit(2);
    if (stop > 0) {
        struct iovec parts[] = {vec[0], vec[1]};
        parts[1].iov_len = (size_t)stop - 1;
        if (writev(fd, parts, 2) != stop)
            _exit(3);
    }
    _exit(17);
}

#define writev transfer
#include "append.c"
#undef writev

int main(int argc, char **argv) {
    if (argc != 3 || queue_directory_open(argv[1]) < 0)
        return 2;
    void *handle = NULL;
    if (vn2_call_log_writer__create(1, 4096, &handle) != VN2_LOG_WRITER__CREATE_CREATED)
        return 3;
    const void *file = handle;
    vn2_struct_log_record__record r = {
        .id = 1, .priority = 11, .ttr = INT64_C(45000000000),
        .size = 6, .created = 1, .state = 1
    };
    vn2_string tube = {"default", 7, 0};
    vn2_slice body = {"a\0\xff" "b", 4};
    if (vn2_call_log_append__full(&file, &r, &tube, &body) != VN2_LOG_APPEND__FULL_WRITTEN)
        return 4;
    r.priority = 91;
    r.reserves = r.buries = 1;
    r.state = 3;
    stop = atoi(argv[2]);
    if (vn2_call_log_append__update(&file, &r) != VN2_LOG_APPEND__UPDATE_WRITTEN)
        return 5;
    if (vn2_call_log_writer__close(handle, 0) != VN2_LOG_WRITER__CLOSE_CLOSED)
        return 6;
    return queue_directory_close() == 0 ? 0 : 7;
}
