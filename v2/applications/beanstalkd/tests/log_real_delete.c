/* Leave all files after a deletion for an independent restart. */
#include "put_history.h"
#include "queue_directory.h"

#include <fcntl.h>

static unsigned number(const char *arg) {
    char *end;
    unsigned long n = strtoul(arg, &end, 10);
    CHECK(*arg && !*end && n <= 8192);
    return (unsigned)n;
}

int main(int argc, char **argv) {
    CHECK(argc == 6);
    unsigned jobs = number(argv[2]), limit = number(argv[3]);
    unsigned id = number(argv[4]);
    stop = number(argv[5]);
    CHECK(jobs <= 68 && limit >= 88 && id && id <= jobs + 1 && stop <= (id <= jobs));
    unsigned char input[4 + 92 * 68] = {7};
    size_t size = old_jobs(input, jobs);
    CHECK(queue_directory_open(argv[1]) == 0);
    int fd = openat(queue_directory_fd(), "binlog.8", O_CREAT | O_EXCL | O_WRONLY, 0600);
    CHECK(fd >= 0 && write(fd, input, size) == (ssize_t)size && close(fd) == 0);
    vn2_vec values;
    CHECK(vn2_call_first(limit, id, &values) == VN2_FIRST_SEEN);
    CHECK(queue_directory_close() == 0 && attempts == (id <= jobs));
    const uint64_t *v = values.data;
    CHECK(values.len == 7 && v[0] == (attempts ? stop ? 2 : 0 : 1));
    CHECK(v[2] == (attempts && !stop) && v[3] == (unsigned)attempts);
    CHECK(v[4] == jobs - (unsigned)attempts && v[5] == jobs + 1);
    free(vn2_vec_storage(&values, sizeof(uint64_t)));
    return 0;
}
