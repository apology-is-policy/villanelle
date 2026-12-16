/* A C host of a program with a promise (`promises/c_host.core`, oracle
 * section 16.231). No link crosses the interface: the host gives numbers,
 * answers `note`, chooses the turns and is asked in each turn whether the
 * root is to cancel. It prints the events and the end of each run as the
 * oracle writes them. With no argument it runs the scenarios that end;
 * with one, that scenario alone, which may come to rest and stop the
 * process ([E-Rest], [R7]). */
#include "module.h"
#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>

/* The directives of the file, in their order: the entry, the turns that
 * the host chooses (0 after them) and the turn from which it cancels the
 * root (0: never). */
struct scenario {
    int rests;
    unsigned turn_count;
    uint64_t turns[1];
    uint64_t cancel_at;
    int ends;
};
static const struct scenario scenarios[] = {
    {0, 0, {0}, 0, 1}, {0, 1, {1}, 0, 1}, {0, 0, {0}, 1, 1}, {0, 0, {0}, 2, 1},
    {0, 0, {0}, 3, 1}, {1, 0, {0}, 0, 0}, {1, 0, {0}, 1, 1}, {1, 0, {0}, 2, 1},
    {1, 0, {0}, 3, 0},
};
static const unsigned count = sizeof scenarios / sizeof scenarios[0];
static const struct scenario *now;
static unsigned picks;
static uint64_t last_turn;

static void require(int valid, const char *what) {
    if (!valid) {
        fprintf(stderr, "scenario %u: %s\n", (unsigned)(now - scenarios), what);
        exit(1);
    }
}

int32_t vn2_ext_note(uint32_t n) {
    printf("note(%" PRIu32 ") -> ok {}\n", n);
    return VN2_NOTE_OK;
}

uint64_t vn2_pick_turn(uint64_t ready_count) {
    require(ready_count > 0, "a turn among no task");
    uint64_t choice = picks < now->turn_count ? now->turns[picks] : 0;
    ++picks;
    return choice;
}

uint8_t vn2_should_cancel_root(uint64_t turn) {
    /* Each entry counts its turns from one, and a root that is cancelled is
     * not asked again. */
    require(turn > last_turn, "turns asked out of order");
    last_turn = turn;
    return now->cancel_at != 0 && turn >= now->cancel_at;
}

static void run(unsigned index) {
    now = &scenarios[index];
    picks = 0;
    last_turn = 0;
    if (now->rests) {
        uint32_t v = 0;
        int32_t tag = vn2_call_rests(7, &v);
        if (tag == VN2_RESTS_GOT) printf("done got {%" PRIu32 "}\n", v);
        else if (tag == VN2_RESTS_NONE) puts("done none {}");
        else {
            require(tag == VN2_RESTS_STOPPED, "an alternative of `rests`");
            puts("done stopped {}");
        }
    } else {
        uint32_t v = 0, w = 0, back = 0;
        int32_t tag = vn2_call_relay(7, &v, &w, &back);
        if (tag == VN2_RELAY_BOTH) printf("done both {%" PRIu32 ", %" PRIu32 "}\n", v, w);
        else if (tag == VN2_RELAY_BACK) printf("done back {%" PRIu32 "}\n", back);
        else if (tag == VN2_RELAY_NONE) puts("done none {}");
        else {
            require(tag == VN2_RELAY_STOPPED, "an alternative of `relay`");
            puts("done stopped {}");
        }
    }
}

int main(int argc, char **argv) {
    /* What was printed before a run comes to rest is seen after the trap. */
    setvbuf(stdout, NULL, _IONBF, 0);
    if (argc == 2) {
        unsigned index = (unsigned)strtoul(argv[1], NULL, 10);
        require(index < count, "no such scenario");
        run(index);
        return 0;
    }
    for (unsigned index = 0; index < count; ++index)
        if (scenarios[index].ends) run(index);
    return 0;
}
