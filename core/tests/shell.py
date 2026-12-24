"""Makes `shell.jsonl`: command lines that are easy to misread, and the calls bash makes.

`shell.seen` finds the calls that are written in a text. A call that a shell makes and
that it does not find is one that a rule on it lets through. So texts are made at random
of what is easy to read wrongly: here-documents of every spelling, quotes and brackets
among their lines, `$(…)` around them, `<<` as the move of bits, lines that a backslash
joins, `$'…'`, quotes and brackets in `${…}`, the words of the shell and its brackets
where they are its own and where they are arguments, lines that are gone, backticks in
backticks, and commands that `echo` and `printf` hand to a shell. bash runs
each twice, as itself and with `--posix`, since the two read a `'` in `"${x:-…}"` in two
ways. A program `git` notes its arguments and does nothing else, `sudo` runs its words,
and there is no other program but `bash`, `sh` and `cat`. Behind them stand the texts of `shell-texts.jsonl`, which were
written by hand. The test `every_call_that_a_shell_makes_is_seen` of
`src/functions/tests.rs` reads the file.

    python3 core/tests/shell.py > core/tests/shell.jsonl
"""

import json
import os
import random
import shlex
import shutil
import subprocess
import tempfile
from concurrent.futures import ThreadPoolExecutor

random.seed(20261224)

TEXTS = 1200
# How many more hold commands that stand in one another, as `whole` makes them.
NESTED = 700
# How many more hold a command that another one writes, or that is run later.
HANDED = 700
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
# What stands behind the name in `${…}`, and what stands in it.
MARKS = [":-", "-", ":+", "+", ":=", "=", "%", "%%", "#", "##", "/", "//", "^^", ","]
PARTS = [
    "'\"'",
    '"it\'s"',
    "it's",
    "'}'",
    '"}"',
    "\\}",
    "\\'",
    '\\"',
    "$'\\''",
    "a b",
    ")",
    "(",
    "<<E",
    "# a",
    "{a",
    "/",
    "$((1<<2))",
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

# Arguments that are the shell's own words and brackets where a command may begin.
ARGUMENTS = [
    "{",
    "}",
    "}'\"'",
    "{'\"'",
    "case",
    "esac",
    "in",
    "do",
    "if",
    "time",
    "[[",
    "!",
    "a}",
    "{a",
    "{a,b}",
    "{}",
    "\\}",
    '"}"',
    "'}'",
    "'\"'",
    '"\'"',
    '\\"',
    '${x:-"}"}',
    "${x%'\"'}",
    "a#b",
    "\\\n}",
]
# Commands that take them, and that no word of the shell's own ends. They write nothing: one
# that writes to a pipe that nobody reads any more is ended by it, sooner or later.
SIMPLE = [
    "true {}",
    "true {}",
    "true {}",
    ": {}",
    "-p {}",
    ">f true {}",
    "true >f {}",
    "true {} >&2",
    "true {} 2>&1 }}",
    "true >& f }}",
    "true >|f }}",
    "x=1 true {}",
    "a=({})",
    "a=(1) true {}",
    "a=(\n{}\n)",
    "tr\\\nue {}",
    "true {} # }} ' \" {{ case )\n:",
]
# What stands between two arguments of a call and is one itself, or leads a stream.
BETWEEN = ["}", "{", "}", "{", "]]", "then", "if", "!", "esac", ">f", ">f }", "2>&1 {"]
TESTS = [
    "[[ a == } || a == a ]]",
    "[[ a && } ]]",
    "[[ case == case ]]",
    "[[ ( a ) && { ]]",
    "[[ a =~ (a|}) ]]",
    "((1))",
    "(( (1<<2) > 1 ))",
    "[[ ( a || b ) ]]",
    "[[ a == a\n]]",
    "[[ a &&\nb ]]",
    "case a in esac",
    "case a\nin\nesac",
]
PATTERNS = ["a", "a", "a|b", "b|a", "*", "'a'", '"a"', "[ab]", "$x|a", "}|a", "{|a"]

calls = 0
functions = 0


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


def value(depth=0):
    """Make a `${…}` of a few parts, some of which run a call."""
    if random.random() < 0.12:
        return random.choice(["${ %s; }", "${ %s\n}", "${| %s; }"]) % call()
    parts = []
    for _ in range(random.randrange(1, 4)):
        choice = random.random()
        if choice < 0.7 or depth > 1:
            parts.append(random.choice(PARTS))
        elif choice < 0.8:
            parts.append(value(depth + 1))
        else:
            form = random.choice(["$(%s)", "`%s`", '"$(%s)"', "<(%s)"])
            parts.append(form % call(plain=True))
    name = random.choice(["x", "x", "x", "a[0]", "1", "?", "!x"])
    return f"${{{name}{random.choice(MARKS)}{''.join(parts)}}}"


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
    if choice < 0.84:
        return random.choice(BITS), []
    if choice < 0.89:
        quote = random.choice(['"', '"', ""])
        return f"echo {quote}{value()}{quote}; {call()}", []
    if choice < 0.92:
        return f"echo 'a\nb'; {call()}", []
    if choice < 0.96:
        return f'bash <<< "{call(plain=True)}"', []
    return random.choice(QUOTED), []


def argued():
    """Make a call of two numbers, with words of the shell between them."""
    before = random.choice(["", "", "", "x=1 ", ">f ", "! ", "time -p "])
    between = " ".join(random.choice(BETWEEN) for _ in range(random.randrange(1, 3)))
    return f"{before}{call(plain=True)} {between} {call(plain=True)[4:]}"


def simple():
    """Make a command with a few arguments."""
    given = []
    for _ in range(random.randrange(1, 4)):
        if random.random() < 0.85:
            given.append(random.choice(ARGUMENTS))
        else:
            form = random.choice(["$({})", "`{}`", '"$({})"', "$({})}}", "$({})}}'\"'"])
            given.append(form.format(call(plain=True)))
    return random.choice(SIMPLE).format(" ".join(given))


def case(depth):
    """Make a `case`, whose patterns may begin with a bracket."""
    parts = []
    for _ in range(random.randrange(1, 4)):
        pattern = random.choice(["", "", "("]) + random.choice(PATTERNS)
        steps = f" {several(depth + 1)}" if random.random() < 0.9 else " "
        parts.append(f"{pattern}){steps}{random.choice([';;', ';;', ';&', ';;&'])}")
    word = random.choice(["case", "case", "case", "ca\\\nse"])
    of = random.choice(["a", "a", '"a"', "$(echo a)", "in"])
    gap = random.choice([" ", "\n"])
    return gap.join([f"{word} {of} in", *parts, "esac"])


def whole(depth):
    """Make a command that ends with a word of the shell, behind which a `}` may stand."""
    if depth > 3:
        return f"({call(plain=True)})"
    choice = random.randrange(12)
    if choice < 5:
        return case(depth)
    if choice == 5:
        return random.choice(TESTS)
    if choice == 6:
        first, second, third = (several(depth + 1) for _ in range(3))
        return f"if {first}then {second}else {third}fi"
    if choice == 7:
        head = random.choice(
            ["for x in } { case; do", "set -- a; for x do", "for x\ndo"]
        )
        return f"{head} {several(depth + 1)}done"
    if choice == 8:
        # Each has a name of its own, since one that calls itself never ends.
        global functions
        functions += 1
        name = f"f{functions}"
        head = random.choice(["{}() ", "{} () ", "{}()\n", "function {} "]).format(name)
        form = random.choice(["{{ {}}}", "if {}then :; fi", "while {}do break; done"])
        return f"{head}{form.format(several(depth + 1))}; {name} a"
    before = random.choice(["", "", "", "! ", "time ", "time -p ", "time -- "])
    form = random.choice(["{{ {}}}", "{{\n{}}}", "({})"])
    return before + form.format(several(depth + 1))


def several(depth):
    """Make a few commands, and what a `}` or a word of the shell needs before it."""
    made = ""
    left = random.randrange(1, 4)
    while left:
        left -= 1
        choice = random.random()
        ends = [";", "; ", "; ", "\n"]
        if choice < 0.45:
            made += simple()
        elif choice < 0.6:
            made += random.choice([call(plain=True), argued()])
        else:
            made += whole(depth)
            ends += [] if left else [" "] * 4
        made += random.choice([*ends, " && ", " || ", " | "] if left else ends)
    return made


def nested():
    """Make a text of commands, most in one bracket, and a call behind them."""
    if random.random() < 0.25:
        return several(0) + argued()
    quote = random.choice(['"', '"', ""])
    form = random.choice(
        ["${{ {}}}"] * 5 + ["${{\n{}}}"] + ["$({})"] * 4 + ["${{x:-$({})}}"]
    )
    return f"echo {quote}{form.format(several(0))}{quote}; {call(plain=True)}"


def ticked(source):
    """Put a text in backticks, which keep a backslash before each of its marks."""
    for mark in "\\`$":
        source = source.replace(mark, "\\" + mark)
    return f"`{source}`"


def coded(source, kept):
    """Write a few characters of a text as a backslash and what stands for them."""
    made = ""
    for character in source:
        if character not in kept and random.random() < 0.15:
            forms = [f"\\x{ord(character):02x}", f"\\0{ord(character):03o}"]
            made += random.choice(forms[:1] if "0" in kept else forms)
        else:
            made += character
    return made


def printed(inner):
    """Make a `printf` that writes a text."""
    choice = random.random()
    quoted = shlex.quote(inner)
    parts = [shlex.quote(part) for part in inner.split(" ")]
    if choice < 0.2:
        return "printf " + random.choice(["", "-- "]) + f"'%s\\n' {quoted}"
    if choice < 0.35:
        return f"printf '{random.choice(['%s ', '%4s ', '%-9s ', ' %s'])}' " + " ".join(
            parts
        )
    if choice < 0.5:
        return f"printf '%b' {shlex.quote(coded(inner.replace(chr(92), chr(92) * 2), chr(92)))}"
    if choice < 0.6:
        return f"form='%s\\n'; printf \"$form\" {quoted}"
    if choice < 0.7:
        return f"printf {random.choice(['%s;', '%s&&:;', '%.9s;'])!r} : {quoted}"
    if choice < 0.8:
        number = random.choice(["%d", "%i", "%03u", "%x", "%#o", "%+d", "%.4d", "%c%s"])
        return f"printf 'git {number}\\n' {random.choice(['7', '0x1f', '017', '99'])} 5"
    form = inner.replace("\\", "\\\\").replace("%", "%%")
    return f"printf {shlex.quote(coded(form, chr(92) + '%0') + chr(92) + 'n')}"


def handed(depth=0):
    """Make a command that hands a text to a shell, or runs it later."""
    inner = random.choice(
        [
            call(plain=True),
            call(plain=True),
            f'echo "\\\\"; {call(plain=True)}',
            f"echo it\\'s; {call(plain=True)}",
            f"{call(plain=True)} 'a  b' \\\\ \"x\"",
            f"{call(plain=True)} && {call(plain=True)}",
        ]
    )
    if depth < 2 and random.random() < 0.3:
        inner = handed(depth + 1)
    choice = random.random()
    if choice < 0.15:
        when = random.choice(["EXIT", "0", "exit", "EXIT TERM", "DEBUG"])
        return f"trap {random.choice(['', '-- '])}{shlex.quote(inner)} {when}"
    if choice < 0.35:
        inner = f"echo {ticked(inner)}"
        inner = (
            ticked(inner) if random.random() < 0.6 else ticked(f"echo {ticked(inner)}")
        )
        quote = random.choice(["", '"'])
        return f"echo {quote}{inner}{quote}"
    if choice < 0.6:
        write = random.choice(
            ["echo ", "echo -n ", "echo -E -n ", "echo ", "command echo "]
        )
        write += random.choice([shlex.quote(inner), "''" + shlex.quote(inner)])
    elif choice < 0.7:
        read = coded(inner.replace("\\", "\\\\"), "\\")
        write = f"echo {random.choice(['-e', '-ne', '-e -n'])} {shlex.quote(read)}"
    else:
        write = printed(inner)
    form = random.choice(
        [
            "{} | bash",
            "{} | sh",
            "{} | cat | sudo sh",
            'bash -c "$({})"',
            'eval "$({})"',
            ". <({})",
            "bash <({})",
            "{} >f; bash f",
        ]
    )
    return form.format(write)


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
    """Run a text in bash, and give the numbers that it gave to `git`.

    A call counts that one of its two ways of reading made. Each text has a folder of
    its own, and a run is over when the last program of it is, which has its errors open.
    """
    own = os.path.join(folder, str(number))
    os.mkdir(own)
    noted = os.path.join(own, "noted")
    environment = {"PATH": os.path.join(folder, "bin"), "NOTED": noted}
    for options in ([], ["--posix"]):
        subprocess.run(
            [os.path.join(folder, "bin", "bash"), *options, "-c", source],
            cwd=own,
            env=environment,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.PIPE,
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
        sudo = os.path.join(programs, "sudo")
        with open(sudo, "w", encoding="utf-8") as file:
            file.write('#!/bin/sh\nexec "$@"\n')
        os.chmod(sudo, 0o755)
        git = os.path.join(programs, "git")
        with open(git, "w", encoding="utf-8") as file:
            file.write('#!/bin/sh\nprintf "%s\\n" "$@" >> "$NOTED"\n')
        os.chmod(git, 0o755)
        texts = [text() for _ in range(TEXTS)] + [nested() for _ in range(NESTED)]
        texts += [
            f"{handed()}{random.choice(['; ', chr(10)])}{call(plain=True)}"
            for _ in range(HANDED)
        ]
        by_hand = os.path.join(os.path.dirname(__file__), "shell-texts.jsonl")
        with open(by_hand, encoding="utf-8") as file:
            texts += [json.loads(line) for line in file]
        with ThreadPoolExecutor(8) as threads:
            made = threads.map(lambda of: ran(folder, *of), enumerate(texts))
            for source, numbers in zip(texts, made, strict=True):
                if numbers:
                    print(json.dumps({"text": source, "ran": numbers}))


main()
