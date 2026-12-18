/* Included in the temporary copy of testserv.c at the SERVER macro.
 * Keep the original child for the reference run. For the port, read
 * the bound address instead of inheriting a socket across fork. */
static void stop_port(void) {
    int status;
    alarm(10);
    if (kill(srvpid, SIGTERM) < 0 || waitpid(srvpid, &status, 0) != srvpid ||
        !WIFEXITED(status) || WEXITSTATUS(status) != 0) {
        fputs("queue did not stop cleanly\n", stderr);
        _exit(1);
    }
    srvpid = 0;
    alarm(0);
}

static int start_port(const char *exe) {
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
    FILE *stream = fdopen(fds[0], "r");
    char line[64], end;
    unsigned port;
    if (!stream || !fgets(line, sizeof line, stream) ||
        sscanf(line, "127.0.0.1:%u%c", &port, &end) != 2 || end != '\n' ||
        !port || port > UINT16_MAX) {
        fputs("no valid loopback announcement\n", stderr);
        exit(1);
    }
    fclose(stream);
    alarm(0);
    return (int)port;
}
