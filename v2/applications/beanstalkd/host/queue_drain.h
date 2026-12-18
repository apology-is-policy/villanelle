#ifndef BEANSTALKD_QUEUE_DRAIN_H
#define BEANSTALKD_QUEUE_DRAIN_H

/* Bracket one invocation of the single-threaded server. A second
 * install leaves the current mode and the saved action intact. */
int queue_drain_install(void);
int queue_drain_restore(void);

#endif
