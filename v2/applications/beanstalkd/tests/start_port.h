/* Included in the temporary copy of testserv.c at the SERVER macros.
 * Keep the original child for the reference run. For the port, read
 * the bound address instead of inheriting a socket across fork. */
static void stop_port(void) {
    int status;
    /* The restart test stops its first child itself. Never signal
     * the process group from a second exit callback. */
    if (srvpid <= 0)
        return;
    alarm(10);
    if (kill(srvpid, SIGTERM) < 0 || waitpid(srvpid, &status, 0) != srvpid ||
        !WIFEXITED(status) || WEXITSTATUS(status) != 0) {
        fputs("queue did not stop cleanly\n", stderr);
        _exit(1);
    }
    srvpid = 0;
    alarm(0);
}

/* The upstream child inherits a mode set before SERVER(). The port
 * runs after exec, so save that request and deliver it after startup. */
static int start_draining;

static void remember_drain(int number) {
    enter_drain_mode(number);
    start_draining = 1;
}
#define enter_drain_mode(number) remember_drain(number)

static void drain_port(int port) {
    if (kill(srvpid, SIGUSR1) < 0) {
        perror("signaling queue");
        exit(1);
    }
    /* Wait for the mode to take effect on a separate setup connection.
     * The caller's alarm bounds these reads. */
    int peer = mustdiallocal(port);
    FILE *stream = fdopen(peer, "r");
    char header[64], body[16384], cr, lf;
    size_t size;
    while (stream && write(peer, "stats\r\n", 7) == 7 &&
           fgets(header, sizeof header, stream) &&
           sscanf(header, "OK %zu%c%c", &size, &cr, &lf) == 3 &&
           cr == '\r' && lf == '\n' && size < sizeof body &&
           fread(body, 1, size, stream) == size &&
           fgetc(stream) == '\r' && fgetc(stream) == '\n') {
        body[size] = '\0';
        if (strstr(body, "\ndraining: true\n")) {
            fclose(stream);
            return;
        }
        if (!strstr(body, "\ndraining: false\n"))
            break;
    }
    fputs("could not confirm drain mode\n", stderr);
    exit(1);
}

static FILE *spawn_port(const char *exe, const char *address) {
    int fds[2];
    char limit[32];
    snprintf(limit, sizeof limit, "%zu", job_data_size_limit);
    if (pipe(fds) < 0 || (srvpid = fork()) < 0) {
        perror("starting queue");
        exit(1);
    }
    if (!srvpid) {
        close(fds[0]);
        if (dup2(fds[1], STDOUT_FILENO) < 0)
            _exit(1);
        close(fds[1]);
        if (srv.wal.use) {
            char bytes[32], sync[32] = "-F";
            snprintf(bytes, sizeof bytes, "%d", srv.wal.filesize);
            if (srv.wal.wantsync) {
                if (srv.wal.syncrate < 0 || srv.wal.syncrate % 1000000)
                    _exit(1);
                snprintf(sync, sizeof sync, "-f%lld", (long long)(srv.wal.syncrate / 1000000));
            }
            if (address || !srv.wal.dir || srv.wal.filesize < 4) {
                fputs("unsupported log test setup\n", stderr);
                _exit(1);
            }
            if (falloc == wrapfalloc) {
                /* The reference child inherits this array on fork. Send
                 * the same three attempts to the instrumented build. */
                char pattern[sizeof fallocpat + 1] = {0};
                for (size_t i = 0; i < sizeof fallocpat; i++)
                    pattern[i] = fallocpat[i] ? '1' : '0';
                if (setenv("QUEUE_TEST_ALLOCATIONS", pattern, 1) < 0)
                    _exit(1);
            }
            execl(exe, exe, "-p", "0", "-z", limit, "-b", srv.wal.dir,
                  "-s", bytes, sync, (char *)NULL);
        } else if (address)
            execl(exe, exe, "-l", address, "-z", limit, (char *)NULL);
        else
            execl(exe, exe, "-p", "0", "-z", limit, (char *)NULL);
        perror("running queue");
        _exit(1);
    }
    close(fds[1]);
    if (atexit(stop_port) != 0) {
        stop_port();
        exit(1);
    }
    alarm(10);
    return fdopen(fds[0], "r");
}

static char *start_local(const char *exe) {
    static char path[90];
    char address[95], line[64];
    int n = snprintf(path, sizeof path, "%s/socket", ctdir());
    if (n < 0 || (size_t)n >= sizeof path) {
        fputs("local test path too long\n", stderr);
        exit(1);
    }
    snprintf(address, sizeof address, "unix:%s", path);
    FILE *stream = spawn_port(exe, address);
    if (!stream || !fgets(line, sizeof line, stream) ||
        strcmp(line, "unix\n") || !exist(path)) {
        fputs("no local listener\n", stderr);
        exit(1);
    }
    fclose(stream);
    alarm(0);
    return path;
}

static int start_port(const char *exe) {
    FILE *stream = spawn_port(exe, NULL);
    char line[64], end;
    unsigned port;
    if (!stream || !fgets(line, sizeof line, stream) ||
        sscanf(line, "127.0.0.1:%u%c", &port, &end) != 2 || end != '\n' ||
        !port || port > UINT16_MAX) {
        fputs("no valid loopback announcement\n", stderr);
        exit(1);
    }
    fclose(stream);
    if (start_draining)
        drain_port((int)port);
    alarm(0);
    return (int)port;
}
