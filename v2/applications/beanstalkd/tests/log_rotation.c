/* Leave one or two consecutive files for the pinned server. */
#include "expect.h"
#include "module.h"
#include "queue_directory.h"

int main(int argc, char **argv) {
    CHECK(argc == 5);
    CHECK(argv[2][0] >= '0' && argv[2][0] <= '8' && !argv[2][1]);
    CHECK(argv[3][0] >= '0' && argv[3][0] <= '4' && !argv[3][1]);
    uint8_t action = argv[2][0] - '0', mode = argv[3][0] - '0';
    char *end;
    unsigned long limit = strtoul(argv[4], &end, 10);
    CHECK(!*end && limit >= 180 && limit <= 272);
    CHECK(queue_directory_open(argv[1]) == 0);
    uint8_t tag;
    uint32_t file, first, held, future;
    int32_t result = vn2_call_pair(action, mode, (uint32_t)limit, &tag, &file, &first, &held, &future);
    CHECK(queue_directory_close() == 0);
    CHECK(result == VN2_PAIR_SEEN && tag == (action == 6 ? 6 : 0));
    return 0;
}
