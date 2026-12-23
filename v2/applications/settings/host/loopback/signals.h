#ifndef SETTINGS_LOOPBACK_SIGNALS_H
#define SETTINGS_LOOPBACK_SIGNALS_H

/* The single-threaded serving executable brackets one invocation with these calls.
   Install and restore return zero on success, or -1 with errno on failure. */
int loopback_signals_install(void);
int loopback_signals_restore(void);
int loopback_signals_cancelled(void);

/* Read end of the wake pipe while installed, or -1. Owned by this module. */
int loopback_signals_fd(void);

/* How many installations there have been. Each has a new pipe, which can have the number of an
   earlier one. */
unsigned loopback_signals_installs(void);

#endif
