/* For test/verify_nextest_test.sh, as LD_PRELOAD. It makes the time long from a
 * fork to the moment when bash takes the gate's traps from the child: a child of
 * the gate's own group waits there once the file $GAP is there. */
#define _GNU_SOURCE
#include <dlfcn.h>
#include <fcntl.h>
#include <stdlib.h>
#include <time.h>
#include <unistd.h>

pid_t fork(void) {
  pid_t (*real)(void) = (pid_t (*)(void))dlsym(RTLD_NEXT, "fork");
  const char *gap = getenv("GAP"), *hit = getenv("GAP_HIT");
  pid_t p = real();
  if (p == 0 && gap && hit && access(gap, F_OK) == 0 && getpgrp() == getsid(0)) {
    struct timespec t = {0, 700000000L};
    close(open(hit, O_CREAT | O_WRONLY, 0600));
    while (nanosleep(&t, &t)) {}
  }
  return p;
}
