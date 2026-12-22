/* Leave a pair of files for an independent reader. */
#include "expect.h"
#include "module.h"
#include "queue_directory.h"

int main(int argc, char **argv) {
    CHECK(argc == 4);
    CHECK(argv[2][0] >= '0' && argv[2][0] <= '8' && !argv[2][1]);
    CHECK(argv[3][0] >= '0' && argv[3][0] <= '2' && !argv[3][1]);
    uint8_t action = argv[2][0] - '0', mode = argv[3][0] - '0';
    CHECK(queue_directory_open(argv[1]) == 0);
    uint32_t file, used, left;
    int32_t result = vn2_call_pair(action, mode, &file, &used, &left);
    CHECK(queue_directory_close() == 0);
    if (action == 6) {
        CHECK(result == VN2_PAIR_FAILED);
    } else {
        CHECK(result == VN2_PAIR_SAVED);
        CHECK(file == (mode ? 8 : 11));
        CHECK(used == (mode ? 88 : 96) && left == (mode == 2 ? 0 : 84));
    }
    return 0;
}
