// Expose the two file-local selectors without copying them.
#include "prot.c"

static void
require(int ok, const char *what)
{
    if (!ok) {
        fprintf(stderr, "failed %s\n", what);
        exit(1);
    }
}

static Tube *
add(const char *name)
{
    Tube *t = tube_find_or_make(name);
    require(t != NULL, name);
    tube_iref(t);
    return t;
}

static void
pick(const char *step, Job *actual, Job *expected)
{
    uint64_t id = actual ? actual->r.id : 0;
    printf("%s %" PRIu64 "\n", step, id);
    require(actual == expected, step);
}

int
main(void)
{
    ms_init(&tubes, NULL, NULL);
    Tube *d = add("default"), *gap = add("gap");
    Tube *a = add("left"), *b = add("right");
    Conn ca = {0}, cb = {0};
    Job ar = {.tube = a, .r = {.id = 12, .pri = 4}};
    Job br = {.tube = b, .r = {.id = 6, .pri = 4}};
    Job fast = {.tube = a, .r = {.id = 15, .pri = 3}};
    Job lonely = {.tube = d, .r = {.id = 1, .pri = 1}};
    Job al = {.tube = a, .r = {.id = 101, .deadline_at = 20}};
    Job bl = {.tube = b, .r = {.id = 9, .deadline_at = 20}};
    Job tie = {.tube = b, .r = {.id = 7, .deadline_at = 20}};
    Job early = {.tube = a, .r = {.id = 109, .deadline_at = 19}};

    pick("empty-wait", next_awaited_job(0), NULL);
    pick("empty-delay", soonest_delayed_job(), NULL);
    require(heapinsert(&d->ready, &lonely), "lonely");
    require(heapinsert(&a->ready, &ar), "ar");
    require(heapinsert(&b->ready, &br), "br");
    pick("no-waiter", next_awaited_job(0), NULL);
    require(ms_append(&a->waiting_conns, &ca), "first waiter");
    pick("one-waiter", next_awaited_job(0), &ar);
    require(ms_append(&b->waiting_conns, &cb), "second waiter");
    pick("lower-id", next_awaited_job(0), &br);
    require(heapinsert(&a->ready, &fast), "fast");
    pick("lower-priority", next_awaited_job(0), &fast);
    require(heapremove(&a->ready, 0) == &fast, "remove fast");

    b->pause = 10;
    b->unpause_at = 10;
    pick("paused", next_awaited_job(9), &ar);
    require(b->pause == 10, "future pause");
    require(heapinsert(&b->delay, &bl), "bl");
    pick("delayed-on-pause", soonest_delayed_job(), &bl);
    require(heapinsert(&b->delay, &tie), "tie");
    pick("local-tie", soonest_delayed_job(), &tie);
    require(heapinsert(&a->delay, &al), "al");
    pick("listing-tie", soonest_delayed_job(), &al);

    d->pause = 9;
    d->unpause_at = 9;
    gap->pause = 10;
    gap->unpause_at = 10;
    pick("at-expiry", next_awaited_job(10), &br);
    require(!d->pause && !b->pause && !gap->pause, "clear all");
    tube_dref(gap);
    require(tubes.len == 3 && tubes.items[1] == b && tubes.items[2] == a, "fill gap");
    pick("moved-tie", soonest_delayed_job(), &tie);
    pick("still-lower-id", next_awaited_job(10), &br);
    require(heapinsert(&a->delay, &early), "early");
    pick("earlier-time", soonest_delayed_job(), &early);
    require(heapremove(&a->delay, 0) == &early, "remove early");
    pick("after-removal", soonest_delayed_job(), &tie);
    require(ms_remove(&a->waiting_conns, &ca), "remove first waiter");
    require(ms_remove(&b->waiting_conns, &cb), "remove second waiter");
    a->pause = b->pause = 1;
    a->unpause_at = b->unpause_at = 11;
    pick("expired-without-waiters", next_awaited_job(12), NULL);
    require(!a->pause && !b->pause, "clear idle");
    tube_dref(a);
    tube_dref(b);
    tube_dref(d);
    require(!tubes.len, "release tubes");
    ms_clear(&tubes);
    return 0;
}
