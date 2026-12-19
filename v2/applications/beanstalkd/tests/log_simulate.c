/* Run the same commands as log_account.c. The test model keeps closed
 * files for inspection. Only open writers appear in the comparison. */
#include "module.h"

#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>

#define CHECK(x) do { if (!(x)) { fprintf(stderr, "failed: %s\n", #x); exit(1); } } while (0)
typedef __typeof__(((vn2_vec *)0)->len) Index;
typedef vn2_struct_log_space__segment Segment;
enum { MaxJobs = 128, MaxPayload = 4096 };

static void snapshot(const vn2_vec *files, Index current, char phase, uint64_t alive) {
    CHECK(current < files->len);
    const Segment *file = files->data;
    uint64_t held = 0;
    for (Index i = current; i < files->len; ++i)
        held += file[i].reserved;
    printf("%c %" PRIu64 " %" PRIu64 " %" PRIu64, phase, (uint64_t)current + 1, held, alive);
    for (Index i = current; i < files->len; ++i) {
        uint32_t room;
        CHECK(vn2_call_log_space__free(&file[i], &room) == VN2_LOG_SPACE__FREE_ROOM);
        printf(" %" PRIu32 " %" PRIu32 " %" PRIu32, file[i].used, file[i].reserved, room);
    }
    putchar('\n');
}

int main(int argc, char **argv) {
    CHECK(argc == 3);
    int size = atoi(argv[2]);
    CHECK(size >= 181 && size <= 65536);
    Segment *first = malloc(sizeof *first);
    CHECK(first && vn2_call_log_space__start(size, first) == VN2_LOG_SPACE__START_OPENED);
    vn2_vec files = {first, 1, 1};
    Index active = 0;
    uint64_t alive = 0, records[MaxJobs + 1] = {0};
    snapshot(&files, active, 'I', alive);
    int id, bytes, fields;
    char op;
    while ((fields = scanf(" %c %d %d", &op, &id, &bytes)) == 3) {
        CHECK(id >= 1 && id <= MaxJobs);
        if (op == 'p') {
            CHECK(!records[id] && bytes >= 0 && bytes <= MaxPayload && 177 + bytes <= size - 4);
        } else {
            CHECK((op == 'u' || op == 'd') && records[id] && bytes == 0);
        }
        int32_t step = op == 'p' ? bytes : op == 'u' ? -1 : -2;
        uint32_t charge;
        Index writer;
        CHECK(vn2_call_book(&files, active, step, &writer, &charge) == VN2_BOOK_BOOKED);
        snapshot(&files, writer, 'R', alive);
        CHECK(vn2_call_write(&files, writer, charge, &active) == VN2_WRITE_WRITTEN);
        if (op == 'd') {
            alive -= records[id];
            records[id] = 0;
        } else {
            alive += charge;
            records[id] += charge;
        }
        snapshot(&files, active, 'W', alive);
    }
    CHECK(fields == EOF && !ferror(stdin));
    CHECK(!ferror(stdout) && fflush(stdout) == 0);
    free(vn2_vec_storage(&files, sizeof(Segment)));
    return 0;
}
