#ifndef QUEUE_HISTORY_CLIENT_H
#define QUEUE_HISTORY_CLIENT_H

#include "expect.h"
#include "module.h"

#include <string.h>

static void client(int action, int empty, int file, int writer, int next, int64_t now) {
    vn2_string name;
    vn2_vec values, body;
    CHECK(vn2_call_after_restart(now, &values, &name, &body) == VN2_AFTER_RESTART_SEEN);
    int delayed = !empty && (((action == 0 || action == 6) && now < 5000000007) ||
                             (action == 4 && now < 4000000037));
    int buried = !empty && action == 7;
    int ready = !empty && !delayed && !buried;
    uint64_t expected[] = {
        empty ? writer : file, writer, 601, writer, 7, !empty, empty ? 1 : 2, ready, delayed, buried, next,
        2, file, action >= 7 ? 88 : action == 4 ? 72 : 15, buried ? 2 : action == 8,
        ready ? 1 : buried ? 3 : 4
    };
    CHECK(values.len == (empty ? 11 : 16));
    CHECK(!memcmp(values.data, expected, values.len * sizeof(uint64_t)));
    if (empty) {
        CHECK(!name.len && !body.len);
    } else {
        CHECK(name.len == 4 && !memcmp(name.data, "blue", 4));
        CHECK(body.len == 2 && !memcmp(body.data, "\0\xff", 2));
    }
    if (name.cap) free((void *)name.data);
    free(vn2_vec_storage(&values, sizeof(uint64_t)));
    free(vn2_vec_storage(&body, 1));
}

#endif
