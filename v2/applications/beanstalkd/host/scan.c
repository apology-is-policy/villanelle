#include "module.h"
#include "queue_directory.h"

#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

int32_t vn2_ext_queue_scan_open(void **out) {
    int root = queue_directory_fd();
    if (root < 0)
        return VN2_QUEUE_SCAN_OPEN_FAILED;
    /* dup would share the directory offset with the next scan. */
    int fd = openat(root, ".", O_DIRECTORY | O_RDONLY | O_CLOEXEC);
    if (fd < 0)
        return VN2_QUEUE_SCAN_OPEN_FAILED;
    DIR *stream = fdopendir(fd);
    if (!stream) {
        close(fd);
        return VN2_QUEUE_SCAN_OPEN_FAILED;
    }
    *out = stream;
    return VN2_QUEUE_SCAN_OPEN_OPENED;
}

int32_t vn2_ext_queue_scan_read(const void **reader, vn2_vec *out) {
    DIR *stream = (DIR *)*reader;
    errno = 0;
    struct dirent *entry = readdir(stream);
    if (!entry)
        return errno ? VN2_QUEUE_SCAN_READ_FAILED : VN2_QUEUE_SCAN_READ_END;
    /* readdir may reuse its storage on the next call. */
    size_t n = strlen(entry->d_name);
    if (n > UINT32_MAX)
        return VN2_QUEUE_SCAN_READ_FAILED;
    void *copy = malloc(n);
    if (!copy)
        return VN2_QUEUE_SCAN_READ_FAILED;
    memcpy(copy, entry->d_name, n);
    *out = (vn2_vec){copy, n, n};
    return VN2_QUEUE_SCAN_READ_ENTRY;
}

int32_t vn2_ext_queue_scan_close(void *reader) {
    return closedir(reader) == 0 ? VN2_QUEUE_SCAN_CLOSE_CLOSED : VN2_QUEUE_SCAN_CLOSE_FAILED;
}

void vn2_release_queue_scan(void *reader) {
    (void)vn2_ext_queue_scan_close(reader);
}
