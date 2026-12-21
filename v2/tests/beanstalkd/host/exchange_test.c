#include "connection.h"
#include "expect.h"
#include "module.h"

#include <errno.h>
#include <fcntl.h>
#include <string.h>
#include <sys/socket.h>
#include <unistd.h>

/* Discriminants of exchange.rails' payload-free finish variant. */
enum { QUIT, DISCONNECTED, FAILED, CANCELLED, INVALID_COUNT, BROKEN };
typedef __typeof__(((vn2_vec *)0)->len) word_size;
static int cancel_first, live;

uint8_t vn2_should_cancel_root(uint64_t turn) {
    return cancel_first && turn == 1;
}

uint64_t vn2_pick_turn(uint64_t ready_count) {
    CHECK(ready_count == 1);
    return 0;
}

static void exchange(const char *input, size_t size, const char *reply, size_t bytes,
                     int32_t why, word_size jobs) {
    int pair[2];
    CHECK(socketpair(AF_UNIX, SOCK_STREAM, 0, pair) == 0);
    void *link = queue_adopt(pair[0]);
    CHECK(link);
    if (size)
        CHECK(write(pair[1], input, size) == (ssize_t)size);
    CHECK(shutdown(pair[1], SHUT_WR) == 0);

    int32_t end = -1, close_error = -1;
    word_size stored = 99, unused = 99;
    cancel_first = why == CANCELLED;
    int32_t tag = live ? vn2_call_live(link, &end, &stored, &close_error, &unused)
                       : vn2_call_serve(link, &end, &stored, &close_error, &unused);
    CHECK(tag == (live ? VN2_LIVE_CLOSED : VN2_SERVE_CLOSED));
    CHECK(end == why && stored == jobs);
    CHECK(fcntl(pair[0], F_GETFD) == -1 && errno == EBADF);
    char got[256];
    CHECK(bytes < sizeof got);
    size_t off = 0;
    for (;;) {
        CHECK(off < sizeof got);
        ssize_t n = read(pair[1], got + off, sizeof got - off);
        if (!n)
            break;
        CHECK(n > 0);
        off += n;
    }
    CHECK(off == bytes && !memcmp(got, reply, bytes));
    CHECK(close(pair[1]) == 0);
}

#define RUN(input, reply, why, jobs) \
    exchange(input, sizeof(input) - 1, reply, sizeof(reply) - 1, why, jobs)
#define BINARY "put 8 0 2 4\r\n\x00\xff\r\n\r\n"
#define PUT "put 1 0 1 2\r\nxy\r\n"
#define LATE "put 3 2 7 0\r\n\r\n"
#define EARLY "put 8 1 4 2\r\nab\r\n"
#define QUIT_LINE "quit\r\n"
#define TEN "0123\r\n6789"
#define FIFTY TEN TEN TEN TEN TEN
#define TWO_HUNDRED FIFTY FIFTY FIFTY FIFTY
#define FORTY "0123456789012345678901234567890123456789"
#define TWO_HUNDRED_LETTERS FORTY FORTY FORTY FORTY FORTY

int main(void) {
    alarm(15);
    RUN(QUIT_LINE PUT, "", QUIT, 0);
    RUN(BINARY PUT "peek-ready\r\npeek 1\r\n" QUIT_LINE,
        "INSERTED 1\r\nINSERTED 2\r\nFOUND 2 2\r\nxy\r\nFOUND 1 4\r\n\x00\xff\r\n\r\n",
        QUIT, 2);
    RUN("put 3 2 7 0\r\n\r\npeek-ready\r\npeek-delayed\r\npeek-buried\r\npeek 23\r\n" QUIT_LINE,
        "INSERTED 1\r\nNOT_FOUND\r\nFOUND 1 0\r\n\r\nNOT_FOUND\r\nNOT_FOUND\r\n", QUIT, 1);
    RUN("unknown\r\npeek -1\r\n" PUT "peek-ready\r\n" QUIT_LINE,
        "UNKNOWN_COMMAND\r\nBAD_FORMAT\r\nINSERTED 1\r\nFOUND 1 2\r\nxy\r\n", QUIT, 1);
    RUN("put 1 2 3 240\r\n" TWO_HUNDRED TEN TEN TEN TEN "!!" PUT "peek 1\r\n" QUIT_LINE,
        "JOB_TOO_BIG\r\nINSERTED 1\r\nFOUND 1 2\r\nxy\r\n", QUIT, 1);
    RUN(TWO_HUNDRED_LETTERS TWO_HUNDRED_LETTERS "\r\n" PUT QUIT_LINE,
        "BAD_FORMAT\r\nINSERTED 1\r\n", QUIT, 1);
    RUN("put 1 2 3 1\r\naXYpeek-ready\r\n" QUIT_LINE, "EXPECTED_CRLF\r\nNOT_FOUND\r\n", QUIT, 0);
    RUN(PUT "put 3 4 5 2\r\nQ", "INSERTED 1\r\n", DISCONNECTED, 1);
    RUN("use other\r\n" PUT, "USING other\r\nINSERTED 1\r\n", DISCONNECTED, 1);
    RUN("", "", DISCONNECTED, 0);
    RUN("", "", CANCELLED, 0);
    RUN(PUT "delete 1\r\npeek 1\r\ndelete 1\r\n" QUIT_LINE,
        "INSERTED 1\r\nDELETED\r\nNOT_FOUND\r\nNOT_FOUND\r\n", QUIT, 0);
    RUN("put 3 2 7 0\r\n\r\ndelete 1\r\n" PUT "peek-ready\r\n" QUIT_LINE,
        "INSERTED 1\r\nDELETED\r\nINSERTED 2\r\nFOUND 2 2\r\nxy\r\n", QUIT, 1);
    RUN("delete 3\r\n" PUT "delete 2\r\npeek 1\r\n" QUIT_LINE,
        "NOT_FOUND\r\nINSERTED 1\r\nNOT_FOUND\r\nFOUND 1 2\r\nxy\r\n", QUIT, 1);
    RUN("kick-job 27\r\nkick 1\r\n" QUIT_LINE, "NOT_FOUND\r\nKICKED 0\r\n", QUIT, 0);
    RUN(PUT "kick-job 1\r\nkick 0\r\npeek-ready\r\n" QUIT_LINE,
        "INSERTED 1\r\nNOT_FOUND\r\nKICKED 0\r\nFOUND 1 2\r\nxy\r\n", QUIT, 1);
    RUN(LATE "kick-job 1\r\nkick-job 1\r\npeek-delayed\r\npeek-ready\r\n" QUIT_LINE,
        "INSERTED 1\r\nKICKED\r\nNOT_FOUND\r\nNOT_FOUND\r\nFOUND 1 0\r\n\r\n", QUIT, 1);
    RUN(LATE EARLY "kick 1\r\npeek-ready\r\npeek-delayed\r\nkick 4294967295\r\npeek-ready\r\n"
        QUIT_LINE, "INSERTED 1\r\nINSERTED 2\r\nKICKED 1\r\nFOUND 2 2\r\nab\r\n"
        "FOUND 1 0\r\n\r\nKICKED 1\r\nFOUND 1 0\r\n\r\n", QUIT, 2);
    RUN(LATE EARLY "kick 0\r\nkick-job 2\r\npeek-ready\r\nkick 3\r\npeek-delayed\r\n" QUIT_LINE,
        "INSERTED 1\r\nINSERTED 2\r\nKICKED 0\r\nKICKED\r\nFOUND 2 2\r\nab\r\n"
        "KICKED 1\r\nNOT_FOUND\r\n", QUIT, 2);
    RUN("kick x\r\nkick-job -1\r\nkick 42\r\n" QUIT_LINE,
        "BAD_FORMAT\r\nBAD_FORMAT\r\nKICKED 0\r\n", QUIT, 0);
    live = 1;
    RUN(PUT "peek-ready\r\n" QUIT_LINE, "INSERTED 1\r\nFOUND 1 2\r\nxy\r\n", QUIT, 1);
    RUN("put 3 86400 2 0\r\n\r\npeek-delayed\r\nkick-job 1\r\npeek-ready\r\n" QUIT_LINE,
        "INSERTED 1\r\nFOUND 1 0\r\n\r\nKICKED\r\nFOUND 1 0\r\n\r\n", QUIT, 1);
    RUN("reserve\r\n" PUT, "TIMED_OUT\r\nINSERTED 1\r\n", DISCONNECTED, 1);
    RUN(BINARY "reserve\r\ndelete 1\r\n" QUIT_LINE,
        "INSERTED 1\r\nRESERVED 1 4\r\n\x00\xff\r\n\r\nDELETED\r\n", QUIT, 0);
    RUN("reserve-with-timeout 0\r\n" PUT "reserve-with-timeout 0\r\n" QUIT_LINE,
        "TIMED_OUT\r\nINSERTED 1\r\nRESERVED 1 2\r\nxy\r\n", QUIT, 1);
    RUN(PUT "reserve\r\nreserve\r\n" QUIT_LINE,
        "INSERTED 1\r\nRESERVED 1 2\r\nxy\r\nDEADLINE_SOON\r\n", QUIT, 1);
    RUN(PUT "reserve\r\nrelease 1 2 0\r\nreserve-with-timeout 3\r\n" QUIT_LINE,
        "INSERTED 1\r\nRESERVED 1 2\r\nxy\r\nRELEASED\r\nRESERVED 1 2\r\nxy\r\n",
        QUIT, 1);
    puts("twenty-seven socket exchanges");
    return 0;
}
