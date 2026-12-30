# What each shell hands to a program for the forms that `shell.calls` refuses.
for s in "zsh -f" /bin/sh /bin/bash /bin/dash /bin/ksh; do
  echo "== $s"
  printf 'two inputs:        '; $s -c 'cat <<A <<B
a
A
b
B' | od -An -c | tr -s ' '
  printf 'two words:         '; $s -c 'cat <<< a <<< b' 2>&1 | od -An -c | tr -s ' '
  printf 'behind a pipe:     '; $s -c 'echo piped | cat <<A
a
A' | od -An -c | tr -s ' '
  printf 'joined, then tab:  '; $s -c "$(printf 'cat <<-A\n\tx\\\n\ty\nA')" | od -An -c | tr -s ' '
  printf 'joined at the head:'; $s -c "$(printf 'cat <<-A\n\\\n\ty\nA')" | od -An -c | tr -s ' '
  printf 'a word of dollar:  '; $s -c "$(printf 'cat <<$'"'E'"'\nx\nE')" 2>&1 | od -An -c | tr -s ' '
done
