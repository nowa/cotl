# How many bytes of one typed line a terminal hands over, by how many were typed: all at once,
# as they are pasted, and in pieces, as fast as the terminal takes them.
import os, pty, select, sys, time


def tried(count, piece):
    person, terminal = pty.openpty()
    os.set_blocking(person, False)
    os.set_blocking(terminal, False)
    typed = b"a" * count + b"\n" + b"next\n"
    given, shown, lines, until = 0, 0, [], time.monotonic() + 2
    while time.monotonic() < until and len(lines) < 2:
        if given < len(typed):
            try:
                given += os.write(person, typed[given : given + piece])
            except BlockingIOError:
                pass
        if select.select([person], [], [], 0.005)[0]:
            shown += len(os.read(person, 4096))
        try:
            lines.append(os.read(terminal, 100_000))
        except BlockingIOError:
            pass
    os.close(person)
    os.close(terminal)
    return given, [(len(line), line[-1:] == b"\n") for line in lines]


print(sys.platform, os.uname().release)
for piece in (100_000, 100):
    for count in (100, 1000, 1022, 1023, 1024, 1025, 1100, 2048, 4094, 4095, 4096, 5000):
        print(piece, count, *tried(count, piece))
