// How often macOS says that a pipe with a name was closed, and to whom.
#include <errno.h>
#include <fcntl.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/select.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <unistd.h>
static int sel(int fd) { fd_set s; FD_ZERO(&s); FD_SET(fd, &s); struct timeval t = {0, 0}; return select(fd + 1, &s, 0, 0, &t); }
int main(void) {
  setvbuf(stdout, 0, _IONBF, 0);
  char b[8];
  unlink("fifo3"); mkfifo("fifo3", 0600);
  pid_t p[2];
  for (int i = 0; i < 2; i++) if ((p[i] = fork()) == 0) {
    int fd = open("fifo3", O_RDONLY); alarm(3);
    ssize_t n = read(fd, b, 8); printf("two readers that block: %d was given %zd\n", i, n); _exit(0);
  }
  int w = open("fifo3", O_WRONLY); usleep(500000); close(w);
  for (int i = 0; i < 2; i++) { int s; waitpid(p[i], &s, 0); printf("  %d ended, by the signal %d\n", i, WIFSIGNALED(s) ? WTERMSIG(s) : 0); }
  // One reader that asks again after the end.
  unlink("fifo4"); mkfifo("fifo4", 0600);
  int r = open("fifo4", O_RDONLY | O_NONBLOCK); w = open("fifo4", O_WRONLY); close(w);
  printf("closed: select %d\n", sel(r)); ssize_t n = read(r, b, 8);
  printf("read %zd, then select %d\n", n, sel(r)); errno = 0; n = read(r, b, 8);
  printf("read again %zd, errno %d (EAGAIN is %d)\n", n, errno, EAGAIN);
  // The same with a second opening of the pipe.
  int r1 = open("fifo4", O_RDONLY | O_NONBLOCK), r2 = open("fifo4", O_RDONLY | O_NONBLOCK);
  w = open("fifo4", O_WRONLY); close(w);
  printf("two: select %d %d", sel(r1), sel(r2)); n = read(r1, b, 8);
  printf(", the first read %zd, select %d %d", n, sel(r1), sel(r2)); errno = 0; n = read(r2, b, 8);
  printf(", the second read %zd, errno %d\n", n, errno);
  return 0;
}
