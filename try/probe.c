// What poll, select and kqueue say of a pipe with a name: before anything is written, once something
// lies there, after it was read, and once the last writer has closed.
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <stdio.h>
#include <string.h>
#include <sys/event.h>
#include <sys/select.h>
#include <sys/stat.h>
#include <sys/time.h>
#include <unistd.h>

static double now(void) { struct timeval t; gettimeofday(&t, 0); return t.tv_sec + t.tv_usec / 1e6; }

static void look(const char *when, int fd, int ms) {
  double a = now();
  struct pollfd p = {fd, POLLIN, 0};
  int n = poll(&p, 1, ms);
  printf("  %-28s poll   %d revents=%#x after %.2fs\n", when, n, p.revents, now() - a);
  a = now();
  fd_set s; FD_ZERO(&s); FD_SET(fd, &s);
  struct timeval t = {ms / 1000, (ms % 1000) * 1000};
  n = select(fd + 1, &s, 0, 0, &t);
  printf("  %-28s select %d set=%d after %.2fs\n", when, n, n > 0 && FD_ISSET(fd, &s), now() - a);
  a = now();
  int q = kqueue();
  struct kevent in, out;
  EV_SET(&in, fd, EVFILT_READ, EV_ADD, 0, 0, 0);
  struct timespec ts = {ms / 1000, (ms % 1000) * 1000000L};
  n = kevent(q, &in, 1, &out, 1, &ts);
  printf("  %-28s kqueue %d flags=%#x data=%ld after %.2fs\n", when, n, n > 0 ? out.flags : 0, n > 0 ? (long)out.data : 0, now() - a);
  close(q);
}

static void reads(const char *when, int fd) {
  char b[16]; errno = 0;
  ssize_t n = read(fd, b, sizeof b);
  printf("  %-28s read   %zd %s\n", when, n, n < 0 ? strerror(errno) : "");
}

// The writer closes while the wait goes on: does it wake?
static void wakes(int how, const char *name) {
  unlink("fifo2"); mkfifo("fifo2", 0600);
  if (fork() == 0) { int w = open("fifo2", O_WRONLY); usleep(500000); close(w); _exit(0); }
  int fd = open("fifo2", O_RDONLY); fcntl(fd, F_SETFL, fcntl(fd, F_GETFL) | O_NONBLOCK);
  double a = now(); int n = 0;
  if (how == 0) { struct pollfd p = {fd, POLLIN, 0}; n = poll(&p, 1, 3000); }
  if (how == 1) { fd_set s; FD_ZERO(&s); FD_SET(fd, &s); struct timeval t = {3, 0}; n = select(fd + 1, &s, 0, 0, &t); }
  if (how == 2) { int q = kqueue(); struct kevent in, out; EV_SET(&in, fd, EVFILT_READ, EV_ADD, 0, 0, 0); struct timespec ts = {3, 0}; n = kevent(q, &in, 1, &out, 1, &ts); }
  printf("closed in the midst of %s: %d after %.2fs\n", name, n, now() - a);
  close(fd);
}

int main(void) {
  setvbuf(stdout, 0, _IONBF, 0);
  for (int held = 0; held < 2; held++) {
    printf(held ? "a pipe without a name\n" : "a pipe with a name\n");
    int fd, w, p[2];
    if (held) { pipe(p); fd = p[0]; w = p[1]; }
    else { unlink("fifo"); mkfifo("fifo", 0600); w = open("fifo", O_RDWR); fd = open("fifo", O_RDONLY); }
    fcntl(fd, F_SETFL, fcntl(fd, F_GETFL) | O_NONBLOCK);
    look("nothing written", fd, 200);
    write(w, "a\n", 2);
    look("two bytes lie there", fd, 200);
    reads("two bytes lie there", fd);
    look("they were read", fd, 200);
    close(w);
    look("the writer has closed", fd, 200);
    reads("the writer has closed", fd);
    close(fd);
  }
  wakes(0, "poll"); wakes(1, "select"); wakes(2, "kqueue");
  return 0;
}
