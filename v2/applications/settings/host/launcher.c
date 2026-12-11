/* Native launcher for the settings CLI entries supplied by main.rails. */
#include "settings.h"
#ifdef VN2_STATUS_SERVE_COMPLETED
#include "loopback/signals.h"
#endif
#include <signal.h>
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

extern bool settings_valid_utf8(const char *, size_t);
extern bool settings_quote(const char *, size_t, void *);

typedef struct { const char *data; size_t len; } bytes;
extern void settings_begin_report(void);
extern bool settings_report_emit(const char *, size_t);
extern bool settings_end_report(bytes, bool, bytes, void *);

static bool json_output;
static bool invalid_emit;

enum message { NONE, UNCERTAIN, INVALID_FILE, FAILURE_MESSAGE };
typedef struct { const char *name; int status; enum message field; } outcome;

static const outcome main_ends[] = {
    [VN2_MAIN_DONE] = {"done", VN2_STATUS_MAIN_DONE, NONE},
    [VN2_MAIN_FAILED] = {"failed", VN2_STATUS_MAIN_FAILED, NONE},
};
static const outcome get_ends[] = {
    [VN2_MAIN__GET_DONE] = {"done", VN2_STATUS_MAIN__GET_DONE, NONE},
    [VN2_MAIN__GET_FAILED] = {"failed", VN2_STATUS_MAIN__GET_FAILED, NONE},
    [VN2_MAIN__GET_MISSING] = {"missing", VN2_STATUS_MAIN__GET_MISSING, NONE},
    [VN2_MAIN__GET_INVALID_KEY] = {"invalid_key", VN2_STATUS_MAIN__GET_INVALID_KEY, NONE},
};
static const outcome set_ends[] = {
    [VN2_SET_SAVED] = {"saved", 0, NONE}, [VN2_SET_INVALID_KEY] = {"invalid_key", 2, NONE},
    [VN2_SET_COMMIT_UNCERTAIN] = {"commit_uncertain", 4, UNCERTAIN},
    [VN2_SET_INVALID_FILE] = {"invalid_file", 1, INVALID_FILE},
    [VN2_SET_STORAGE_FAILED] = {"storage_failed", 1, FAILURE_MESSAGE},
    [VN2_SET_TOO_LARGE] = {"too_large", 1, NONE},
};
static const outcome remove_ends[] = {
    [VN2_MAIN__REMOVE_REMOVED] = {"removed", 0, NONE}, [VN2_MAIN__REMOVE_MISSING] = {"missing", 3, NONE},
    [VN2_MAIN__REMOVE_INVALID_KEY] = {"invalid_key", 2, NONE},
    [VN2_MAIN__REMOVE_COMMIT_UNCERTAIN] = {"commit_uncertain", 4, UNCERTAIN},
    [VN2_MAIN__REMOVE_INVALID_FILE] = {"invalid_file", 1, INVALID_FILE},
    [VN2_MAIN__REMOVE_STORAGE_FAILED] = {"storage_failed", 1, FAILURE_MESSAGE},
    [VN2_MAIN__REMOVE_TOO_LARGE] = {"too_large", 1, NONE},
};

#ifdef VN2_STATUS_SERVE_COMPLETED
static const outcome serve_ends[] = {
    [VN2_SERVE_COMPLETED] = {"completed", VN2_STATUS_SERVE_COMPLETED, NONE},
    [VN2_SERVE_IDLE] = {"idle", VN2_STATUS_SERVE_IDLE, NONE},
    [VN2_SERVE_STOPPED] = {"stopped", VN2_STATUS_SERVE_STOPPED, NONE},
    [VN2_SERVE_FAILED] = {"failed", VN2_STATUS_SERVE_FAILED, FAILURE_MESSAGE},
    [VN2_SERVE_INVALID_CONFIGURATION] = {
        "invalid_configuration", VN2_STATUS_SERVE_INVALID_CONFIGURATION, NONE
    },
};

uint8_t vn2_should_cancel_root(uint64_t turn) {
    (void)turn;
    return loopback_signals_cancelled();
}

uint64_t vn2_pick_turn(uint64_t count) {
    if (!count) abort();
    return 0;
}

/* The frozen launcher uses Rust's FromStr for u32. It accepts a leading
   plus and leading zeros, and rejects whitespace, a minus or overflow. */
static bool unsigned_argument(vn2_string arg, uint32_t *value) {
    size_t i = arg.len && arg.data[0] == '+' ? 1 : 0;
    uint32_t n = 0;
    if (i == arg.len) return false;
    for (; i < arg.len; ++i) {
        char ch = arg.data[i];
        if (ch < '0' || ch > '9') return false;
        uint32_t digit = (uint32_t)(ch - '0');
        if (n > (UINT32_MAX - digit) / 10) return false;
        n = n * 10 + digit;
    }
    *value = n;
    return true;
}
#endif

enum entry { MAIN, GET, SET, REMOVE, SERVE };
typedef struct { const char *name; int args; const outcome *ends; size_t count; } entry_info;
#define COUNT(array) (sizeof(array) / sizeof((array)[0]))
static const entry_info entries[] = {
    [MAIN] = {"main", 1, main_ends, COUNT(main_ends)}, [GET] = {"get", 2, get_ends, COUNT(get_ends)},
    [SET] = {"set", 3, set_ends, COUNT(set_ends)}, [REMOVE] = {"remove", 2, remove_ends, COUNT(remove_ends)},
#ifdef VN2_STATUS_SERVE_COMPLETED
    [SERVE] = {"serve", 4, serve_ends, COUNT(serve_ends)},
#endif
};

void vn2_builtin_emit(const vn2_string *s) {
    if (json_output) {
        if (!settings_report_emit(s->data, s->len)) invalid_emit = true;
        return;
    }
    if (s->len) fwrite(s->data, 1, s->len, stdout);
    fputc('\n', stdout);
    fflush(stdout); /* finish checks the stream for write errors. */
}

static int finish(outcome end, vn2_string field) {
    if (json_output) {
        vn2_string report;
        bool ok = !invalid_emit && settings_end_report((bytes){end.name, strlen(end.name)},
            end.field != NONE, (bytes){field.data, field.len}, &report);
        if (field.cap) free((void *)field.data);
        if (!ok) {
            fputs("settings: could not encode the execution report\n", stderr);
            return 1;
        }
        fwrite(report.data, 1, report.len, stdout);
        free((void *)report.data);
    } else {
        fputs(end.name, stdout);
        if (end.field != NONE) {
            vn2_string quoted;
            bool ok = settings_quote(field.data, field.len, &quoted);
            if (field.cap) free((void *)field.data);
            if (!ok) {
                fputs("settings: invalid string in an outcome field\n", stderr);
                return 1;
            }
            fputs(" [{\"kind\":\"string\",\"value\":", stdout);
            fwrite(quoted.data, 1, quoted.len, stdout);
            fputs("}]", stdout);
            free((void *)quoted.data);
        }
    }
    fputc('\n', stdout);
    if (fflush(stdout) != 0 || ferror(stdout)) {
        perror("settings: standard output");
        return 1;
    }
    return end.status;
}

static int invoke(enum entry entry, vn2_string *args) {
    vn2_string fields[FAILURE_MESSAGE + 1] = {0};
    int32_t tag;
    switch (entry) {
    case MAIN: tag = vn2_call_main(&args[0]); break;
    case GET: tag = vn2_call_main__get(&args[0], &args[1]); break;
    case SET:
        tag = vn2_call_set(&args[0], &args[1], &args[2], &fields[UNCERTAIN],
                           &fields[INVALID_FILE], &fields[FAILURE_MESSAGE]);
        break;
    case REMOVE:
        tag = vn2_call_main__remove(&args[0], &args[1], &fields[UNCERTAIN],
                                    &fields[INVALID_FILE], &fields[FAILURE_MESSAGE]);
        break;
#ifdef VN2_STATUS_SERVE_COMPLETED
    case SERVE: {
        uint32_t port, limit, idle;
        if (!unsigned_argument(args[1], &port) || !unsigned_argument(args[2], &limit) ||
            !unsigned_argument(args[3], &idle)) {
            fputs("settings: invalid U32 argument\n", stderr);
            return 1;
        }
        if (loopback_signals_install() != 0) {
            perror("settings: install signal handlers");
            return 1;
        }
        tag = vn2_call_serve(&args[0], port, limit, idle, &fields[FAILURE_MESSAGE]);
        if (loopback_signals_restore() != 0) {
            perror("settings: restore signal handlers");
            if (fields[FAILURE_MESSAGE].cap) free((void *)fields[FAILURE_MESSAGE].data);
            return 1;
        }
        break;
    }
#endif
    default: return 1;
    }
    if (tag < 0 || (size_t)tag >= entries[entry].count || !entries[entry].ends[tag].name) {
        fprintf(stderr, "settings: unexpected completion %d for %s\n", (int)tag, entries[entry].name);
        return 1;
    }
    outcome end = entries[entry].ends[tag];
    return finish(end, fields[end.field]);
}

int main(int argc, char **argv) {
    const char *entry_name = "main";
    bool options = true;
    vn2_string args[4];
    int nargs = 0;
    signal(SIGPIPE, SIG_IGN);
    for (int i = 1; i < argc; ++i) {
        const char *arg = argv[i];
        if (options && !strcmp(arg, "--")) {
            options = false;
        } else if (options && !strcmp(arg, "--json")) {
            json_output = true;
        } else if (options && !strcmp(arg, "--entry")) {
            if (++i == argc) {
                fputs("settings: --entry requires a name\n", stderr);
                return 1;
            }
            entry_name = argv[i];
        } else if (options && !strcmp(arg, "--help")) {
            puts("usage: settings [--json] [--entry main|get|set|remove] [--] PATH [KEY [VALUE]]");
#ifdef VN2_STATUS_SERVE_COMPLETED
            puts("       settings [--json] --entry serve [--] PATH PORT MAX_CONNECTIONS IDLE_MS");
#endif
            return 0;
        } else if (options && !strncmp(arg, "--", 2)) {
            fprintf(stderr, "settings: unknown option %s; use -- for literal arguments\n", arg);
            return 1;
        } else {
            size_t len = strlen(arg);
            if (!settings_valid_utf8(arg, len)) {
                fprintf(stderr, "settings: argument %d is not valid UTF-8\n", i);
                return 1;
            }
            if ((size_t)nargs < COUNT(args)) args[nargs] = (vn2_string){arg, len, 0};
            ++nargs;
        }
    }
    for (size_t entry = 0; entry < COUNT(entries); ++entry) {
        if (strcmp(entry_name, entries[entry].name)) continue;
        if (nargs != entries[entry].args) {
            fprintf(stderr, "settings: %s expects %d arguments, received %d\n",
                    entry_name, entries[entry].args, nargs);
            return 1;
        }
        if (json_output) settings_begin_report();
        return invoke((enum entry)entry, args);
    }
    fputs("settings: unknown entry; use --help\n", stderr);
    return 1;
}
