// Test the compiled codec on a single 4 KiB segment. Emit only the
// used prefix, after the whole input has been checked.
#include "module.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

enum { limit = 4096 };
typedef __typeof__(((vn2_slice){0}).len) index_size;

static int put_header(unsigned char *dst, size_t count, vn2_vec header) {
    int fits = header.len == count;
    if (fits) {
        memcpy(dst, header.data, count);
    }
    free(vn2_vec_storage(&header, 1));
    return fits;
}

int main(void) {
    unsigned char input[limit + 1], output[limit];
    size_t n = fread(input, 1, sizeof input, stdin);
    if (ferror(stdin) || n > limit) return 1;

    vn2_slice file = {input, n};
    uint32_t version;
    vn2_vec header;
    if (vn2_call_version(&file, &version) != VN2_VERSION_CURRENT ||
        vn2_call_start(&header) != VN2_START_HEADER ||
        !put_header(output, 4, header)) return 1;

    size_t pos = 4;
    while (pos < n) {
        const unsigned char *src = input + pos;
        vn2_slice tail = {src, n - pos};
        vn2_struct_log_record__record change, job;
        index_size short_len, full_len;
        vn2_text_span name;
        vn2_slice body, payload;
        int tag = vn2_call_read(&tail, &change, &short_len, &job, &name, &body, &full_len);
        if (tag == VN2_READ_END) {
            for (size_t i = pos; i < n; i++) {
                if (input[i] != 0) return 1;
            }
            break;
        }
        if (tag == VN2_READ_CHANGED) {
            if (short_len != 84 || short_len > tail.len ||
                vn2_call_update(&change, &header) != VN2_UPDATE_FRAMED ||
                !put_header(output + pos, short_len, header)) return 1;
            pos += short_len;
            continue;
        }
        if (tag != VN2_READ_JOB || full_len > tail.len ||
            name.len == 0 || name.len > 200 || body.len > tail.len ||
            full_len != 84 + name.len + body.len + 2 ||
            name.data != (const char *)(src + 4) ||
            body.data != src + 84 + name.len) return 1;
        vn2_string tube = {name.data, name.len, name.len};
        if (vn2_call_full(&job, &tube, &body, &header, &payload) != VN2_FULL_FRAMED ||
            !put_header(output + pos, 84 + name.len, header) ||
            payload.data != body.data || payload.len != body.len) return 1;
        memcpy(output + pos + 84 + name.len, payload.data, payload.len);
        pos += full_len;
        output[pos - 2] = '\r';
        output[pos - 1] = '\n';
    }
    return fwrite(output, 1, pos, stdout) == pos && fflush(stdout) == 0 ? 0 : 1;
}
