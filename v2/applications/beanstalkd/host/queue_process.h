#ifndef BEANSTALKD_QUEUE_PROCESS_H
#define BEANSTALKD_QUEUE_PROCESS_H

/* Call before starting the listener. Subsequent calls keep the same identity. */
int queue_process_start(void);

#endif
