#include "module.h"
#include "queue_writer.h"

#include <errno.h>
#include <sys/uio.h>
#include <unistd.h>

/* The slices are borrowed only until writev returns. Check the entire
 * record before the first write, even if its body or trailer is empty. */
int32_t vn2_ext_queue_writer_append(const void **handle, const vn2_slice *header,
                                    const vn2_slice *body, const vn2_slice *trailer) {
    struct writer *file = (struct writer *)*handle;
    if (file->failed || !header->len)
        return VN2_QUEUE_WRITER_APPEND_FAILED;
    uint32_t space = file->limit - file->used;
    const vn2_slice *parts[] = {header, body, trailer};
    /* A zero state is a deletion. Without a guard a partially written
     * update can have a real ID and size followed by preallocated zeroes.
     * No valid name length starts with 255 (the maximum is 200). */
    unsigned char pending = 255;
    struct iovec vec[4] = {{&pending, 1}};
    int count = 1;
    for (int i = 0; i < 3; i++) {
        const vn2_slice *part = parts[i];
        if (part->len > space)
            return VN2_QUEUE_WRITER_APPEND_NO_SPACE;
        space -= (uint32_t)part->len;
        size_t skip = i == 0 ? 1 : 0;
        if (part->len > skip)
            vec[count++] = (struct iovec){(unsigned char *)part->data + skip,
                                         (size_t)part->len - skip};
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
    /* Replace the guard only after the entire record has been written.
     * pwrite leaves the next sequential write at the end of the record. */
    ssize_t n;
    do {
        n = pwrite(file->fd, header->data, 1, file->used);
    } while (n < 0 && errno == EINTR);
    if (n != 1) {
        file->failed = 1;
        return VN2_QUEUE_WRITER_APPEND_FAILED;
    }
    file->used = file->limit - space;
    return VN2_QUEUE_WRITER_APPEND_WRITTEN;
}
