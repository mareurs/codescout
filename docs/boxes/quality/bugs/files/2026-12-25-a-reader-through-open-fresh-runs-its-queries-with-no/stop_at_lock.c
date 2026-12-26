// LD_PRELOAD: stop this process (SIGSTOP) after its STOP_AT-th lock call on a `derived.db-shm` file, or, with
// STOP_ON=read, after its STOP_AT-th pread of `derived.db` or its WAL.
// With LOCK_COUNT=<file>, write the number of such calls there at exit.
#define _GNU_SOURCE
#include <dlfcn.h>
#include <fcntl.h>
#include <signal.h>
#include <stdarg.h>
#include <stdatomic.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
static atomic_int n;
static int on_read(void) { const char *s = getenv("STOP_ON"); return s && !strcmp(s, "read"); }
static void hit(int fd, int read) {
    char link[64], path[4096]; snprintf(link, sizeof link, "/proc/self/fd/%d", fd);
    ssize_t l = readlink(link, path, sizeof path - 1);
    if (l <= 0) return;
    path[l] = 0;
    if (read ? !(strstr(path, "/derived.db") && !strstr(path, "-shm")) : !strstr(path, "derived.db-shm")) return;
    int k = ++n; const char *at = getenv("STOP_AT");
    if (at && k == atoi(at)) kill(getpid(), SIGSTOP);
}
static int run(const char *name, int fd, int cmd, void *arg) {
    int (*real)(int, int, ...) = dlsym(RTLD_NEXT, name);
    int r = real(fd, cmd, arg);
    if ((cmd == F_SETLK || cmd == F_SETLKW) && !on_read()) hit(fd, 0);
    return r;
}
int fcntl(int fd, int cmd, ...) { va_list a; va_start(a, cmd); void *p = va_arg(a, void *); va_end(a); return run("fcntl", fd, cmd, p); }
int fcntl64(int fd, int cmd, ...) { va_list a; va_start(a, cmd); void *p = va_arg(a, void *); va_end(a); return run("fcntl64", fd, cmd, p); }
ssize_t pread64(int fd, void *b, size_t s, off64_t o) {
    ssize_t (*real)(int, void *, size_t, off64_t) = dlsym(RTLD_NEXT, "pread64");
    ssize_t r = real(fd, b, s, o); if (on_read()) hit(fd, 1); return r;
}
__attribute__((destructor)) static void done(void) { const char *f = getenv("LOCK_COUNT"); if (f) { FILE *o = fopen(f, "w"); if (o) { fprintf(o, "%d", (int)n); fclose(o); } } }
