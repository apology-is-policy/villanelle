#include "module.h"
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#if USIZE == 32
typedef uint32_t Index;
#else
typedef uint64_t Index;
#endif

static const char ids[] = "0123";

static void exercise(int alias, const char *expected) {
    vn2_struct_row rows[4];
    for (unsigned i = 0; i < 4; ++i) {
        rows[i].rank = i == 3;
        rows[i].hint.down = i == 3;
        rows[i].owner = (vn2_string){ids + i, 1, 0};
    }
    vn2_vec vector = {rows, 4, 0};
    Index end = 0;
    const vn2_struct_direction disjoint = {1};
    const vn2_struct_direction *rule = alias ? &rows[3].hint : &disjoint;
    int32_t result = vn2_call_ordering__prepare_run_27e8_direction_27e9_(&vector, 0, rule, &end);
    assert(result == 0 && end == 4 && vector.data == rows && vector.len == 4);
    char actual[5] = {0};
    for (unsigned i = 0; i < 4; ++i) {
        assert(rows[i].owner.data >= ids && rows[i].owner.data < ids + 4);
        actual[i] = rows[i].owner.data[0];
    }
    printf("%s %s\n", alias ? "aliased" : "disjoint", actual);
    assert(strcmp(actual, expected) == 0);
}

int main(int argc, char **argv) {
    assert(argc == 2);
    exercise(0, "3012");
    exercise(1, argv[1]);
    vn2_vec empty = {NULL, 0, 0};
    Index end = 0;
    assert(vn2_call_ordering__prepare_run_27e8_direction_27e9_(&empty, 0, NULL, &end) == 1);
}
