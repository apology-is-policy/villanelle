/* Keep the exact files checked in the native fixture for a restart. */
#include "held_history.h"

static unsigned number(const char *arg) {
    char *end;
    unsigned long n = strtoul(arg, &end, 10);
    CHECK(*arg && !*end && n <= 8192);
    return (unsigned)n;
}

int main(int argc, char **argv) {
    CHECK(argc == 5);
    unsigned limit = number(argv[2]), action = number(argv[3]), failure = number(argv[4]);
    CHECK(limit >= 181 && action < 7);
    CHECK(!failure || failure == 2 || (failure == 3 && logged(action)));
    CHECK(queue_directory_open(argv[1]) == 0);
    change_job(limit, action, failure, 0);
    CHECK(queue_directory_close() == 0);
    return 0;
}
