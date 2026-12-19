#ifndef BEANSTALKD_QUEUE_DIRECTORY_H
#define BEANSTALKD_QUEUE_DIRECTORY_H

/* One log per process. Open before starting the server and close after
 * all its tasks have stopped. The returned descriptor is borrowed. */
int queue_directory_open(const char *path);
int queue_directory_fd(void);
int queue_directory_close(void);

#endif
