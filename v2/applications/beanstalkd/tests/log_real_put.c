/* Leave all files of a first put for an independent restart. */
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
    CHECK(argc == 5);
    unsigned jobs = number(argv[2]), limit = number(argv[3]);
    stop = number(argv[4]);
    CHECK(jobs <= 68 && limit >= 179 && stop <= (limit >= 180));
    unsigned char input[4 + 92 * 68] = {7};
    size_t size = old_jobs(input, jobs);
    CHECK(queue_directory_open(argv[1]) == 0);
    int fd = openat(queue_directory_fd(), "binlog.8", O_CREAT | O_EXCL | O_WRONLY, 0600);
    CHECK(fd >= 0 && write(fd, input, size) == (ssize_t)size && close(fd) == 0);
    vn2_vec values;
    CHECK(vn2_call_first(limit, &values) == VN2_FIRST_SEEN);
    CHECK(queue_directory_close() == 0 && attempts == (limit >= 180));
    const uint64_t *v = values.data;
    CHECK(values.len == 8 && v[0] == (attempts && !stop ? jobs + 1 : 0));
    CHECK(v[7] == (unsigned)stop);
    free(vn2_vec_storage(&values, sizeof(uint64_t)));
    return 0;
}
