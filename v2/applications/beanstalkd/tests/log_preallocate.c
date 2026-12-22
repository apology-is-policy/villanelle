// Stream the measured startup requests through a single native build.
#include "module.h"

#include <inttypes.h>
#include <stdio.h>

int main(void)
{
    uint32_t first, limit, last, capacity, tail;
    uint64_t jobs;
    for (;;) {
        int count = scanf("%" SCNu32 " %" SCNu32 " %" SCNu64, &first, &limit, &jobs);
        if (count == EOF)
            return ferror(stdin) ? 1 : 0;
        if (count != 3)
            return 1;
        int32_t result = vn2_call_inspect(first, limit, jobs, &last, &capacity, &tail);
        if (result != VN2_INSPECT_PLANNED)
            return 1;
        if (printf("%" PRIu32 " %" PRIu32 " %" PRIu32 "\n", last, capacity, tail) < 0)
            return 1;
    }
}
