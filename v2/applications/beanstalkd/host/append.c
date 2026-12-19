#include "module.h"
#include "queue_writer.h"

#include <errno.h>
#include <sys/uio.h>

/* The slices are borrowed only until writev returns. Check the entire
 * record before the first write, even if its body or trailer is empty. */
int32_t vn2_ext_queue_writer_append(const void **handle, const vn2_slice *header,
                                    const vn2_slice *body, const vn2_slice *trailer) {
    struct writer *file = (struct writer *)*handle;
    if (file->failed || !header->len)
        return VN2_QUEUE_WRITER_APPEND_FAILED;
    uint32_t space = file->limit - file->used;
    const vn2_slice *parts[] = {header, body, trailer};
    struct iovec vec[3];
    int count = 0;
    for (int i = 0; i < 3; i++) {
        const vn2_slice *part = parts[i];
        if (part->len > space)
            return VN2_QUEUE_WRITER_APPEND_NO_SPACE;
        if (part->len) {
            space -= (uint32_t)part->len;
            vec[count++] = (struct iovec){(void *)part->data, (size_t)part->len};
        }
    }

    int first = 0;
    while (first < count) {
        ssize_t n = writev(file->fd, vec + first, count - first);
        if (n < 0 && errno == EINTR)
            continue;
        if (n <= 0) {
            /* No later record may follow a torn one. Close or fault
             * release will trim back to the last complete record. */
            file->failed = 1;
            return VN2_QUEUE_WRITER_APPEND_FAILED;
        }
        size_t used = (size_t)n;
        while (first < count && used >= vec[first].iov_len) {
            used -= vec[first].iov_len;
            first++;
        }
        if (used) {
            vec[first].iov_base = (unsigned char *)vec[first].iov_base + used;
            vec[first].iov_len -= used;
        }
    }
    file->used = file->limit - space;
    return VN2_QUEUE_WRITER_APPEND_WRITTEN;
}
