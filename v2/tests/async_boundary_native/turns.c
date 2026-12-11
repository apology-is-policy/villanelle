#include "module.h"
#include <assert.h>

static unsigned turns;
static unsigned observed[3][5];

uint64_t vn2_pick_turn(uint64_t count) {
    ++turns;
    return count == 2 && observed[1][1] && !observed[2][1];
}

int32_t vn2_ext_mark(uint32_t id, uint32_t phase) {
    assert(id > 0 && id <= 2 && phase < 5);
    assert(!observed[id][phase]);
    observed[id][phase] = turns;
    return VN2_MARK_OK;
}

int main(void) {
    assert(vn2_call_example() == VN2_EXAMPLE_DONE);
    for (unsigned id = 1; id <= 2; ++id) {
        assert(observed[id][0] && observed[id][0] == observed[id][1]);
        assert(observed[id][2] > observed[id][1]);
        assert(observed[id][3] == observed[id][2]);
        assert(observed[id][4] == observed[id][3]);
    }
    assert(observed[2][1] < observed[1][2]);
    return 0;
}
