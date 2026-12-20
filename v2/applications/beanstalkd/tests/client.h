/* One local exchange, kept separate from upstream's test count.
 * Both servers use the same client executable and the same job limit. */
void cttest_local_client(void) {
#ifdef LARGE_QUEUE_TEST
    job_data_size_limit = 8 * 1024 * 1024;
#endif
    int port = SERVER();
    char address[32];
    snprintf(address, sizeof address, "127.0.0.1:%d", port);
    const char *client = getenv("QUEUE_TEST_CLIENT");
    pid_t pid = fork();
    if (pid < 0) {
        perror("forking client");
        exit(1);
    }
    if (!pid) {
        execl(client, client, address, (char *)NULL);
        perror("running client");
        _exit(1);
    }
    int status;
    alarm(60);
    if (waitpid(pid, &status, 0) != pid || !WIFEXITED(status) || WEXITSTATUS(status) != 0) {
        fputs("client failed\n", stderr);
        exit(1);
    }
    alarm(0);
}
