#include "module.h"
#include "queue_directory.h"
#include "segment.h"

#include <errno.h>
#include <fcntl.h>
#include <stdlib.h>
#include <sys/stat.h>
#include <unistd.h>

static ssize_t read_some(int fd, void *out, size_t count) {
    ssize_t n;
    do {
        n = read(fd, out, count);
    } while (n < 0 && errno == EINTR);
    return n;
}

int32_t vn2_ext_queue_segment(uint32_t number, uint32_t limit, vn2_vec *out) {
    int root = queue_directory_fd();
    char path[QUEUE_SEGMENT_PATH];
    if (root < 0 || limit > INT32_MAX || queue_segment_name(path, number) < 0)
        return VN2_QUEUE_SEGMENT_FAILED;
    struct stat status;
    /* Do not open a second name for the process's lock file. */
    if (fstatat(root, path, &status, AT_SYMLINK_NOFOLLOW) < 0)
        return errno == ENOENT ? VN2_QUEUE_SEGMENT_MISSING : VN2_QUEUE_SEGMENT_FAILED;
    if (!S_ISREG(status.st_mode) || status.st_nlink != 1)
        return VN2_QUEUE_SEGMENT_FAILED;
    int fd = openat(root, path, O_RDONLY | O_CLOEXEC | O_NOFOLLOW | O_NONBLOCK);
    if (fd < 0)
        return VN2_QUEUE_SEGMENT_FAILED;

    int32_t result = VN2_QUEUE_SEGMENT_FAILED;
    unsigned char *data = NULL;
    size_t size = 0;
    struct stat opened;
    if (fstat(fd, &opened) < 0 || opened.st_dev != status.st_dev ||
        opened.st_ino != status.st_ino || opened.st_size < 0)
        goto done;
    if ((uint64_t)opened.st_size > limit) {
        result = VN2_QUEUE_SEGMENT_TOO_LARGE;
        goto done;
    }
    size = (size_t)opened.st_size;
    if (size) {
        data = malloc(size);
        if (!data)
            goto done;
    }
    for (size_t offset = 0; offset < size;) {
        ssize_t n = read_some(fd, data + offset, size - offset);
        if (n <= 0)
            goto done;
        offset += (size_t)n;
    }
    unsigned char extra;
    if (read_some(fd, &extra, 1) == 0)
        result = VN2_QUEUE_SEGMENT_READ;

done:
    if (close(fd) < 0)
        result = VN2_QUEUE_SEGMENT_FAILED;
    if (result == VN2_QUEUE_SEGMENT_READ)
        *out = (vn2_vec){data, size, size};
    else
        free(data);
    return result;
}
