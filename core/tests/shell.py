"""Makes `shell.jsonl`: command lines with here-documents, and the calls bash makes.

`shell.seen` finds the calls that are written in a text. A call that a shell makes and
that it does not find is one that a rule on it lets through. So texts are made at random
of what is easy to read wrongly: here-documents of every spelling, quotes and brackets
among their lines, `$(…)` around them, `<<` as the move of bits, lines that a backslash
joins, `$'…'`, and lines that are gone. bash runs each, with a program `git` that notes
its argument and does nothing else, and with no other program but `bash`, `sh` and
`cat`. The test `every_call_that_a_shell_makes_is_seen` of `src/functions/tests.rs`
reads the file.

    python3 core/tests/shell.py > core/tests/shell.jsonl
"""

import json
import os
import random
import shutil
import subprocess
import tempfile
from concurrent.futures import ThreadPoolExecutor

random.seed(20261224)

TEXTS = 1200
# The ways to write the word of a here-document, each with the line that ends it.
WORDS = [
    ("EOF", "EOF"),
    ("E", "E"),
    ("2", "2"),
    ("'EOF'", "EOF"),
    ('"A"', "A"),
    ("\\E", "E"),
    ("$'EOF'", "EOF"),
    ('E"O"F', "EOF"),
    ("'END-DOC'", "END-DOC"),
    ("EOF.1", "EOF.1"),
    ("'A B'", "A B"),
    ("'A)B'", "A)B"),
    ("$'E\\x4fF'", "EOF"),
    ("\\\nEOF", "EOF"),
    ("EO\\\nF", "EOF"),
    ('"EO\\\nF"', "EOF"),
    ("\\\n'EOF'", "EOF"),
]
# What stands among the lines and is no call.
LINES = [
    "it's",
    'say "hi"',
    "plain text",
    "(open",
    "close)",
    "`",
    "# note",
    "don't 'do' it",
    "$((1<<2))",
    "a && b",
    "EOF ",
    " EOF",
    "\\",
    "goes on \\",
    "stays \\\\",
    "EOF\r",
    "END",
    "A (b)",
    "$'it\\'s'",
    "<<E",
    "${x}",
    "\tA",
]
READERS = ["cat", "cat", "cat", "bash", "cat - |sh", "sh -s", "sh -c 'cat | bash'"]
BITS = [
    "echo $((1<<2))",
    "((x=1<<2))",
    "a[1<<2]=x",
    "x=$((1<<2\n+3))",
    "echo ${a[1<<2]}",
]
QUOTED = [
    'echo "it\'s"',
    "echo 'x \" y'",
    "echo a\\'b",
    "echo # it's",
    "echo $'it\\'s'",
    "echo $'\\\\'",
    "echo $'\\c'",
    "echo $'\\c\\'' \"it's\"",
    "echo # it's \\",
    'echo "$\'x"',
    'echo $"it\'s"',
]

calls = 0


def call(plain=False):
    """Make a call of `git` with a number of its own, which says which one it was."""
    global calls
    calls += 1
    if plain or random.random() < 0.8:
        return f"git {calls}"
    # The same call on two lines, or in quotes of bash.
    form = random.choice(["git \\\n  {}", "gi\\\nt {}", "git $'{}'", 'git $"{}"'])
    return form.format(calls)


def here(depth):
    """Make a program that reads a here-document: its line, and the lines after it."""
    word, end = random.choice(WORDS)
    tabs = random.random() < 0.3
    lines = []
    for _ in range(random.randrange(4)):
        choice = random.random()
        if choice < 0.5:
            line = random.choice(LINES)
        elif choice < 0.75 or depth > 1:
            line = call()
        else:
            opens = random.choice(["$(", "$(", "$(", "$\\\n("])
            line = f"x {opens}{call()}) y"
        lines.append(line)
    # The line that ends it may be written on two, which are one where no part of the
    # word is quoted.
    lines.append(end if random.random() < 0.9 else f"{end[:1]}\\\n{end[1:]}")
    if tabs:
        lines = [("\t" if random.random() < 0.5 else "") + line for line in lines]
    mark = ("<<-" if tabs else "<<") + (" " if random.random() < 0.2 else "")
    if random.random() < 0.1:
        mark = mark.replace("<<", "<\\\n<")
    return f"{random.choice(READERS)} {mark}{word}", lines


def command(depth=0):
    """Make one command: its line, and the lines that stand after it."""
    choice = random.random()
    if choice < 0.3:
        return call(), []
    if choice < 0.55:
        return here(depth)
    if choice < 0.62:
        (first, lines), (second, more) = here(depth), here(depth)
        return f"{first}; {second}", lines + more
    if choice < 0.8 and depth < 3:
        inner, lines = command(depth + 1)
        quote = random.choice(['"', ""])
        if not lines:
            return f"echo {quote}$({inner}){quote} && {call()}", []
        # The bracket may stand directly behind the word that ends the last one.
        if random.random() < 0.3:
            lines[-1] += random.choice([")", ")", " )", "x )", f" {call()} )"])
        else:
            lines.append(")")
        lines[-1] += f"{quote} && {call()}"
        return f"echo {quote}$({inner}", lines
    if choice < 0.86:
        return random.choice(BITS), []
    if choice < 0.92:
        return f"echo 'a\nb'; {call()}", []
    if choice < 0.96:
        return f'bash <<< "{call(plain=True)}"', []
    return random.choice(QUOTED), []


def text():
    """Make a text of a few commands. Of some, one line is gone, as the end of one."""
    lines = []
    for _ in range(random.randrange(1, 5)):
        first, more = command()
        lines += [first, *more]
    lines = "\n".join(lines).split("\n")
    if random.random() < 0.2:
        del lines[random.randrange(len(lines))]
    return "\n".join(lines)


def ran(folder, number, source):
    """Run a text in bash, and give the numbers of the calls of `git` that it made."""
    noted = os.path.join(folder, str(number))
    environment = {"PATH": os.path.join(folder, "bin"), "NOTED": noted}
    subprocess.run(
        [os.path.join(folder, "bin", "bash"), "-c", source],
        cwd=folder,
        env=environment,
        stdin=subprocess.DEVNULL,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
        timeout=20,
        check=False,
    )
    if not os.path.exists(noted):
        return []
    with open(noted, encoding="utf-8") as file:
        return sorted({int(line) for line in file if line.strip().isdigit()})


def main():
    """Make the texts, run each, and write a line of JSON for each that made a call."""
    with tempfile.TemporaryDirectory() as folder:
        programs = os.path.join(folder, "bin")
        os.mkdir(programs)
        for program in ("bash", "sh", "cat"):
            os.symlink(shutil.which(program), os.path.join(programs, program))
        git = os.path.join(programs, "git")
        with open(git, "w", encoding="utf-8") as file:
            file.write('#!/bin/sh\necho "$1" >> "$NOTED"\n')
        os.chmod(git, 0o755)
        texts = [text() for _ in range(TEXTS)]
        with ThreadPoolExecutor(8) as threads:
            made = threads.map(lambda of: ran(folder, *of), enumerate(texts))
            for source, numbers in zip(texts, made, strict=True):
                if numbers:
                    print(json.dumps({"text": source, "ran": numbers}))


main()
