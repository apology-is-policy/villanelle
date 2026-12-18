#include "module.h"
#include "queue_clock.h"

int32_t vn2_ext_queue_now(int64_t *out) {
    int64_t now = queue_wall_time();
    if (now < 0)
        return VN2_QUEUE_NOW_FAILED;
    *out = now;
    return VN2_QUEUE_NOW_AT;
}
