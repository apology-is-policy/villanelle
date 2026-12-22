/* Link this driver to the pinned server's unmodified object files.
 * Run one sequence in a new directory. No maintenance or compaction. */
#include "dat.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

#define CHECK(test) do { if (!(test)) { fprintf(stderr, "failed: %s\n", #test); exit(1); } } while (0)
#ifndef LOG_ACCOUNT_MAX_JOBS
#define LOG_ACCOUNT_MAX_JOBS 128
#endif
enum { MaxJobs = LOG_ACCOUNT_MAX_JOBS, MaxPayload = 4096 };
static Job jobs[MaxJobs + 1];
static char payload[MaxJobs + 1][MaxPayload + 2];
static Tube tube = {.name = "default"};

static void files(Wal *wal, char phase, int due, int live) {
    long long total = 0;
    int number = wal->cur->seq;
    printf("%c %d %lld %lld", phase, number, (long long)wal->resv, (long long)wal->alive);
    for (File *f = wal->cur; f; f = f->next) {
        CHECK(f->seq == number++ && f->iswopen);
        off_t used = lseek(f->fd, 0, SEEK_CUR);
        CHECK(used >= 4 && f->free >= 0 && f->resv >= 0);
        CHECK(used + f->resv + f->free == wal->filesize);
        int charge = f == wal->cur ? due : 0;
        CHECK(f->resv >= charge && (f->resv - charge) % 84 == 0);
        total += f->resv;
        printf(" %lld %d %d", (long long)used, f->resv, f->free);
    }
    CHECK(number == wal->next);
    CHECK(total == wal->resv && total == (long long)live * 84 + due);
    putchar('\n');
}

int main(int argc, char **argv) {
    CHECK(sizeof(Jobrec) == 80 && sizeof(int) == 4);
    CHECK(argc == 3 && mkdir(argv[1], 0700) == 0);
    int size = atoi(argv[2]);
    CHECK(size >= 181 && size <= 65536);
    Wal wal = {.filesize = size, .use = 1, .dir = argv[1]};
    Job list = {0};
    job_list_reset(&list);
    walinit(&wal, &list);
    int live = 0;
    files(&wal, 'I', 0, live);
    int id, bytes, fields;
    char op;
    while ((fields = scanf(" %c %d %d", &op, &id, &bytes)) == 3) {
        CHECK(id >= 1 && id <= MaxJobs);
        Job *job = &jobs[id];
        int request = 0;
        if (op == 'p') {
            CHECK(!job->r.id && bytes >= 0 && bytes <= MaxPayload && 177 + bytes <= size - 4);
            job->tube = &tube;
            job->r.id = id;
            job->r.state = Ready;
            job->r.ttr = 1000000000;
            job->r.body_size = bytes + 2;
            job->body = payload[id];
            memset(job->body, id, bytes);
            memcpy(job->body + bytes, "\r\n", 2);
            request = walresvput(&wal, job);
            CHECK(request == 177 + bytes);
        } else {
            CHECK(job->file && bytes == 0);
            if (op == 'u') {
                job->r.state = Buried;
                job->r.bury_ct++;
                request = walresvupdate(&wal);
                CHECK(request == 84);
            } else {
                CHECK(op == 'd' && job->walresv == 84);
                job->r.state = Invalid;
            }
        }
        job->walresv += request;
        files(&wal, 'R', request, live);
        CHECK(walwrite(&wal, job));
        live += (op == 'p') - (op == 'd');
        CHECK(job->walresv == (op == 'd' ? 0 : 84));
        files(&wal, 'W', 0, live);
    }
    CHECK(fields == EOF && !ferror(stdin));
    CHECK(!ferror(stdout) && fflush(stdout) == 0);
    return 0;
}
