# What a terminal hands over of what is typed: a line that is too long and then mended, one
# that is ended with Ctrl+D or taken back with Ctrl+C, and a pasted text of many short lines,
# read at once and read late.
import os, pty, select, sys, time


def tried(typed, late=0.0, whole=100_000, until=2.0):
    person, terminal = pty.openpty()
    os.set_blocking(person, False)
    os.set_blocking(terminal, False)
    given, lines, shown, began = 0, [], b"", time.monotonic()
    while time.monotonic() - began < until:
        if given < len(typed):
            try:
                given += os.write(person, typed[given : given + whole])
            except BlockingIOError:
                pass
        if select.select([person], [], [], 0.002)[0]:
            shown += os.read(person, 65536)
        if time.monotonic() - began >= late:
            try:
                lines.append(os.read(terminal, 100_000))
            except BlockingIOError:
                pass
    os.close(person)
    os.close(terminal)
    return given, lines, shown.count(b"\a")


def told(name, typed, **how):
    given, lines, bells = tried(typed, **how)
    got = b"".join(lines)
    print(name, "| typed", len(typed), "taken", given, "read", len(got), "in", len(lines),
          "| first", [len(line) for line in lines[:4]], "| as typed", got == typed, "| bells", bells)


print(sys.platform, os.uname().release)
long = b"a" * 1500
told("long, enter", long + b"\n")
told("long, 600 deleted, enter", long + b"\x7f" * 600 + b"\n")
told("long, the line deleted, then another", long + b"\x15" + b"short\n")
told("long, ctrl+d twice", long + b"\x04\x04")
told("full, ctrl+d twice", b"a" * 1023 + b"\x04\x04")
many = b"".join(b"%04d " % n + b"b" * 74 + b"\n" for n in range(250))
for late in (0.0, 0.5):
    for whole in (100_000, 512):
        told(f"250 lines, read after {late}s, by {whole}", many, late=late, whole=whole, until=4.0)
some = b"".join(b"%04d " % n + b"b" * 74 + b"\n" for n in range(5)) + b"c" * 1500 + b"\n" + b"end\n"
told("five lines, a long one, and the end", some)
