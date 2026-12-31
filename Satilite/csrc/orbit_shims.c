#define _GNU_SOURCE
#include "orbit_shims.h"
#include <errno.h>
#include <stdint.h>
#include <unistd.h>
#include <sys/syscall.h>
#include <sys/prctl.h>
#include <sys/resource.h>
#include <grp.h>
#include <signal.h>

#ifndef PR_CAPBSET_READ
#define PR_CAPBSET_READ 23
#endif
#ifndef PR_CAPBSET_DROP
#define PR_CAPBSET_DROP 24
#endif
#ifndef PR_SET_NO_NEW_PRIVS
#define PR_SET_NO_NEW_PRIVS 38
#endif
#ifndef PR_CAP_AMBIENT
#define PR_CAP_AMBIENT 47
#define PR_CAP_AMBIENT_CLEAR_ALL 4
#endif

int orbit_pivot_root(const char *new_root, const char *put_old) {
    return (int)syscall(SYS_pivot_root, new_root, put_old);
}

int orbit_set_no_new_privs(void) {
    return prctl(PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0);
}

int orbit_drop_all_caps(void) {
    if (prctl(PR_CAP_AMBIENT, PR_CAP_AMBIENT_CLEAR_ALL, 0, 0, 0) < 0 && errno != EINVAL) return -1;
    // 1. Bounding set: drop every capability the kernel knows about.
    for (int cap = 0; cap < 64; cap++) {
        if (prctl(PR_CAPBSET_READ, cap, 0, 0, 0) < 0) {
            if (errno == EINVAL) break;       // past the last valid capability
            return -1;
        }
        if (prctl(PR_CAPBSET_DROP, cap, 0, 0, 0) < 0) return -1;
    }

    // 2. Current sets: clear effective, permitted and inheritable.
    struct { uint32_t version; int pid; } hdr = { 0x20080522, 0 };  // capability version 3
    struct { uint32_t effective, permitted, inheritable; } data[2] = {{0,0,0},{0,0,0}};
    return (int)syscall(SYS_capset, &hdr, data);
}

int orbit_close_extra_fds(void) {
#ifdef SYS_close_range
    if (syscall(SYS_close_range, 3u, ~0u, 0u) == 0) return 0;
    if (errno != ENOSYS && errno != EINVAL) return -1;
#endif
    struct rlimit limit;
    if (getrlimit(RLIMIT_NOFILE, &limit) != 0) return -1;
    rlim_t end = limit.rlim_cur;
    if (end == RLIM_INFINITY || end > 1048576) end = 1048576;
    for (int fd = 3; (rlim_t)fd < end; fd++) {
        if (close(fd) != 0 && errno != EBADF) return -1;
    }
    return 0;
}

int orbit_clear_supplementary_groups(void) {
    return setgroups(0, NULL);
}

int orbit_lock_process(void) {
    sigset_t empty;
    if (sigemptyset(&empty) != 0 || sigprocmask(SIG_SETMASK, &empty, NULL) != 0) return -1;
    struct sigaction action = {0};
    action.sa_handler = SIG_DFL;
    if (sigemptyset(&action.sa_mask) != 0) return -1;
    for (int sig = 1; sig < NSIG; sig++) {
        if (sig == SIGKILL || sig == SIGSTOP) continue;
        if (sigaction(sig, &action, NULL) != 0 && errno != EINVAL) return -1;
    }
    return prctl(PR_SET_DUMPABLE, 0, 0, 0, 0);
}
