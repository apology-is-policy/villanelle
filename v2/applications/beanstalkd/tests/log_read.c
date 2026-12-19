/* Run the compiled replay control on files supplied by log_read.rs.
 * Keep the lock across successful and unsuccessful reads. */
#include "module.h"
#include "queue_directory.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef __typeof__(((vn2_vec){0}).len) index_size;

static int check(uint32_t number, const char *name, uint32_t limit, uint32_t bytes,
                 int32_t expected, index_size detail) {
    vn2_string tube = {name, strlen(name), 0};
    index_size used, count, incomplete, invalid, other, large;
    uint64_t next;
    uint32_t source, version;
    vn2_vec body;
    int32_t tag = vn2_call_play(&tube, limit, number, bytes, &used, &count, &next, &source,
                                &body, &version, &incomplete, &invalid, &other, &large);
    if (tag != expected) {
        fprintf(stderr, "file %u expected %d got %d\n", number, expected, tag);
        return 0;
    }
    switch (tag) {
    case VN2_PLAY_READ: {
        int ok = used == detail && count == 1 && next == 2 && source == number &&
                 body.len == 4 && !memcmp(body.data, "a\0\xff" "b", 4);
        free(vn2_vec_storage(&body, 1));
        return ok;
    }
    case VN2_PLAY_MISSING:
    case VN2_PLAY_FILE_TOO_LARGE: return 1;
    case VN2_PLAY_UNSUPPORTED: return version == detail;
    case VN2_PLAY_INCOMPLETE: return incomplete == detail;
    case VN2_PLAY_INVALID: return invalid == detail;
    case VN2_PLAY_OTHER_TUBE: return other == detail;
    case VN2_PLAY_TOO_BIG: return large == detail;
    default: return 0;
    }
}

int main(int argc, char **argv) {
    if (argc != 2 || queue_directory_open(argv[1]) < 0)
        return 2;
    int ok = check(1, "default", 4, 4096, VN2_PLAY_READ, 102) &&
             check(2, "default", 4, 4096, VN2_PLAY_MISSING, 0) &&
             check(3, "default", 4, 4096, VN2_PLAY_READ, 101) &&
             check(3, "default", 4, 4095, VN2_PLAY_FILE_TOO_LARGE, 0) &&
             check(1, "default", 3, 4096, VN2_PLAY_TOO_BIG, 4) &&
             check(3, "other", 4, 4096, VN2_PLAY_OTHER_TUBE, 4) &&
             check(4, "default", 4, 4096, VN2_PLAY_INCOMPLETE, 0) &&
             check(5, "default", 4, 4096, VN2_PLAY_INCOMPLETE, 4) &&
             check(6, "default", 4, 4096, VN2_PLAY_INVALID, 4) &&
             check(7, "default", 4, 4096, VN2_PLAY_UNSUPPORTED, 6) &&
             check(8, "default", 4, 4096, VN2_PLAY_INCOMPLETE, 101) &&
             check(1, "default", 4, 4096, VN2_PLAY_READ, 102);
    if (queue_directory_close() < 0 || !ok)
        return 1;
    puts("12 reads. Files 1 and 3 supplied the same four body bytes.");
}
