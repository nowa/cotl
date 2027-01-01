"""Holds the grammars for editors to the reader of the language.

It holds what each editor is given to what it is made from as well.

    python3 editors/check.py [--vim PROGRAM] [--emacs PROGRAM] [--code PROGRAM]
        [FOLDER ...]

The reader is the example `marks` of the crate cotl-core: it says of a text whether
it is of the grammar, and what each of its parts is. The check asks it of every text
it has: the files `*.cotl` of the repository, the blocks of the guide, of the RFCs
and of the README that are fenced as `cotl` or `text`, the texts of the tests of the
grammar for tree-sitter, each of those once more with a carriage return before each
line feed, each text of those tests once more for each place between two tokens of
a line with the end of a line there, the files that the example `files` of the crate
cotl-made makes from the grammar, and every file of the folders named after it, as
the corpus that the fuzzer keeps of its target `cotl-text` is.

For the grammar of tree-sitter it then says whether

- `src/parser.c` is what `tree-sitter generate` makes of `grammar.js`;
- the tests of `test/corpus` pass, and each of their texts is of the grammar;
- the tree of each test names the fields of its nodes, as `tree-sitter test
  --update` writes them;
- every text that is of the grammar is parsed with no error, and every other with one:
  but for a text of the tests that the end of a line was put into, where the reader
  ends a line and tree-sitter goes on, and for what `BEYOND` names; the texts of
  `DOTS` are refused in any case. Of a text of a folder that is named it is printed
  and no failure, since such a folder may hold anything, as what a fuzzer kept;
- a query may ask for an item of a file, for a step of a block and for a
  whole value by one name each, and finds such nodes in those texts;
- in each of those texts, the words that `queries/highlights.scm` takes as words of
  the language are the ones that the reader marks so, and likewise the types, the
  comments and the patterns.

A text that holds the character U+0000 is not asked of tree-sitter: its lexer takes
that character for the end of what it reads, in a comment and in a text as well.

For the grammar of TextMate it says whether, in each text that is of the grammar,
the same four are the reader's. That grammar is read as an editor reads it, by
`textmate.py` beside this file. What it cannot tell is named in `APART` below, and
a text named there has to differ. It reads a line at a time, and the reader goes on
to the next line where an item, a step or a value is not yet complete: in a file of
a folder that is named, and in a text of the tests with an end of a line put into
it, it may differ where the end of a line means nothing, and `lines_apart` below
tells that. Such texts are counted.

For the syntax of Vim it says the same, of the same texts and with the same `APART`.
The syntax is read by the engine that reads it in an editor: Neovim loads the file
and says, through `vim.lua` beside this file, what it takes each byte for. Where a
Vim is named, it is asked the same through `vim.vim`, and what it does with a file of
cotl beside its colours: the type that it takes the file for, by its name and by its
first line, how it writes and breaks a comment, and what its command for comments
makes of a line.

Of what the other editors are given it says whether

- the copies of the queries for Zed, and the list of patterns in the mode of Emacs,
  are the ones that `queries.cotl` makes of `highlights.scm` and `injections.scm`, and
  capture the nodes that `highlights.scm` captures;
- tree-sitter reads each query of the extension of Zed with the grammar, and the two
  files of TOML of the extension name the language as the grammar does;
- the brackets of the mode of Emacs balance, which is all that is said of it where
  no Emacs is named;
- where an Emacs is named, the mode in it, through `emacs.el` beside this file: the
  faces that it gives the words, the types, the comments and the patterns of each
  text are the reader's; it opens a file of cotl in the mode, by its name and by
  its first line; it finds the items of a file; a value in a text has not the face
  of the text; it writes a comment; it indents each file `*.cotl` of the repository
  as the file is, after every line of it has lost its indentation, but for a line
  that begins inside a text, whose spaces are of the text; and Eglot starts the
  server of the tool, shows its findings, has its hover and its completions, and
  puts in a fix, after which no finding is left;
- the test of the client of VS Code passes: the client under Node, with a stand-in
  for the editor, speaking with the server of the tool;
- where a VS Code is named, the extension in it, through `vscode/inside.js`: the
  editor finds the extension in the folder that it was copied into; it takes a file
  for cotl by its name and by its first line; the findings of the server are shown
  when a file is opened, and those of another process when the server is started
  anew; its hover, its completions and its marks are the editor's; a fix is put in,
  after which no finding is left; the editor writes a comment, and closes a bracket
  and a quote that are typed; and the grammar of TextMate, read by the editor
  itself, says the reader's words, types, comments and patterns in each text, with
  the same `APART`.

VS Code is started with the platform `headless` of Chromium, which needs no display,
in a network namespace of its own, which has no network, and with folders of its own
for its settings and its extensions. The folder `vscode/` is copied into the second,
as the README says a person does it.

It needs the `tree-sitter` program, the library Oniguruma, Neovim and Node, a C
compiler where an Emacs is named, and the tool and the two examples built:

    cargo build -p cotl --bin cotl -p cotl-core --example marks -p cotl-made --example files

The programs are looked for where the shell looks, by `PATH`, and what is built
under `target/` of the workspace, or where `CARGO_TARGET_DIR` says. A program that
is not found is named before anything runs.

They run with a scratch folder as their home, and nothing is left behind. Each has
a quarter of an hour to end in, and Neovim with the server two minutes: one that
has not ended then is stopped with what it started, its part of the check fails,
and the parts after it are run. A check that is asked to end, by a key or by a
signal, stops the program that runs and leaves nothing behind either. The status
is 0 when everything holds.
"""

import argparse
import contextlib
import json
import os
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import tomllib
from typing import NamedTuple

import textmate

HERE = os.path.dirname(os.path.abspath(__file__))


def workspace():
    """Return the root of the workspace: the nearest folder above with the lock file.

    This folder may lie any number of folders under it. The programs that are built are
    there, and the paths of the pages are from there.
    """
    folder = HERE
    while not os.path.isfile(os.path.join(folder, "Cargo.lock")):
        above = os.path.dirname(folder)
        if above == folder:
            sys.exit("check.py: no folder above this one has a Cargo.lock")
        folder = above
    return folder


REPO = workspace()
GRAMMAR = os.path.join(HERE, "tree-sitter-cotl")
QUERIES = os.path.join(HERE, "queries.cotl")
EMACS = os.path.join(HERE, "emacs", "cotl-ts-mode.el")
VSCODE = os.path.join(HERE, "vscode")
ZED = os.path.join(HERE, "zed")
VIM = os.path.join(HERE, "vim")
# What cargo built: under `target/` of the workspace, or where CARGO_TARGET_DIR
# says, from the folder that the check is started in.
BUILT = os.path.join(
    os.path.abspath(os.environ.get("CARGO_TARGET_DIR") or os.path.join(REPO, "target")),
    "debug",
)
READER = os.path.join(BUILT, "examples/marks")
MAKER = os.path.join(BUILT, "examples/files")
TOOL = os.path.join(BUILT, "cotl")
# Where the programs of editors are looked for: where the caller's shell looks.
SEARCH = os.environ.get("PATH", os.defpath)

# How many files of each kind are made from the grammar.
MADE = 500

# How many seconds a program that the check starts has to end in. The longest of
# them, an editor that reads every text, ends in a small part of that where the
# machine does nothing else: the limit is for a program that would never end, as
# an editor that waits for a key.
LIMIT = 900

# The pages whose fenced blocks are texts of the language, or may be.
PAGES = [
    "README.md",
    "cli/guide/language.md",
    "cli/guide/run.md",
    "cli/guide/serve.md",
    "cli/guide/moving.md",
    "docs/en/rfcs/0017-a-language-for-rules-and-steps.md",
    "docs/en/rfcs/0018-cotl-run-a-host-for-everyday-scripts.md",
    "docs/en/rfcs/0019-cotl-serve-a-host-for-rules.md",
]

# How a text of the tests of the grammar for tree-sitter is named.
TEST = "test/corpus/"

# How a text is named that is here for the grammars to refuse.
WRONG = "a wrong text: "

# The end of a line at a dot of a name outside brackets, which is an error, and white
# space before the dot of a name that begins as a step does. Tree-sitter takes the end
# of a line for white space, so each place where the grammar has a dot is here. It
# takes two that the reader refuses: a dot at the end of a line in what an `if` asks,
# where a line cannot end, as in brackets (`dot_after` in `src/scanner.c`).
DOTS = {
    "a dot at the end of a line": "let a = event.\nlet b = 2\n",
    "a dot before a comment": "let a = event. # which\nnow\n",
    "a dot at the head of a line": "let a = event\n.now\n",
    "a dot after an element": "let a = [1][0].\nsize\n",
    "a dot of an event": "on desk.\nknock => open()\n",
    "a dot before an event": "on desk\n.knock => open()\n",
    "a dot of the events of lines": "place serve lines agent.\nsaid\n",
    "a dot of an action": 'action a() {\n  desk.\n  say "m"\n}\n',
    "a dot before an action": 'action a() {\n  desk\n  .say "m"\n}\n',
    "a dot of a set": "action a() {\n  let n = {}\n  set n.\n  size = 2\n}\n",
    "a dot in a set": "action a() {\n  let n = {}\n  set n\n  .size = 2\n}\n",
    "a dot after a step's word": "action a() {\n  wait.\n  all\n}\n",
    "a dot apart from a step's word": "action a() {\n  wait .all\n}\n",
    "a dot below a step's word": "action a() {\n  wait\n  .all\n}\n",
}

# A word that touches a quote, other than `f` and `re`. The reader refuses it and says so
# as `BEYOND` has it, and tree-sitter takes these two texts.
TOUCHES = {
    "an action that touches a quote": 'action a() {\n  b"hello"\n}\n',
    "a word of the language that touches a quote": "let a = if b then'c' else\"d\"\n",
}

# What the reader says of a text that tree-sitter takes: it is written as the grammar has
# it and is wrong for where it stands or for what it means, or it needs what a parser at
# version 14 of the ABI has not.
BEYOND = [
    re.compile(pattern)
    for pattern in [
        r"^`wait` lets time pass, and a function waits for nothing$",
        r"^`\w+` begins a step that uses an action, and a function uses none$",
        r"^`\w+` inside a `defer`$",
        r"^`use` stands at the head of a file, before its other items$",
        r"^`place` is the first line of a file, before its other items, and stands once$",
        r"^`place` begins its line, ends on it, and has the line to itself$",
        r"^--lines \S+: `\S+` is no name of an event: ",
        r"^the file `.*` cannot be used: ",
        r"^this number is past the range of an int$",
        # One before a bracket that closes on its line: tree-sitter takes it on any line.
        r"^a comma with no \w+ after it$",
        # A step that begins as one of another language does, as `print "x"`.
        r"^writing is an action of the host: its page names it$",
        # For tree-sitter it is white space, as every carriage return is.
        r"^a carriage return without a line feed ends no line$",
        # Two tokens that touch are two tokens to tree-sitter, whichever they are.
        r"^`\w+` stands directly before a quote$",
        r"^`\w+` directly before a quote begins no text of this language$",
        r"^a text with values is written in double quotes$",
        # A word that is never a name. At version 14 a parser cannot be told of such.
        r"^`\w+` is a word of the language, and cannot be ",
        r"^`(and|else|for|if|in|let|not|or|then|where)` where a value was expected$",
    ]
]

# What is held to the reader, and the marks of the reader that say each.
KINDS = {"Word": "words", "Type": "types", "Comment": "comments", "Pattern": "patterns"}

HELD = "the words, the types, the comments and the patterns"

# The captures of highlights.scm that say each.
CAPTURES = [
    (re.compile(r"^(keyword(\..*)?|boolean|constant\.builtin)$"), "words"),
    (re.compile(r"^type(\.builtin|\.definition)?$"), "types"),
    (re.compile(r"^comment$"), "comments"),
    (re.compile(r"^string\.regexp$"), "patterns"),
]

# The kinds of node that a query may ask for by one name.
BY_NAME = ["_item", "_step", "_value"]

CAPTURE = re.compile(
    r"^\s+pattern:\s*\d+, capture: \d+ - (\S+), start: \((\d+), (\d+)\), end: \((\d+), (\d+)\)"
)

# The names of the grammar of TextMate that say each. The marks of operations are
# `keyword.operator.cotl`, and are no words.
SCOPES = [
    (
        re.compile(
            r"^(keyword\.(control|other|operator\.word)|constant\.language"
            r"|storage\.type)\."
        ),
        "words",
    ),
    (re.compile(r"^(support|entity\.name)\.type\."), "types"),
    (re.compile(r"^comment\."), "comments"),
    (re.compile(r"^string\.regexp\."), "patterns"),
]

# The groups of the syntax of Vim that say each. `cotlOperator` is the marks of
# operations, and is no word.
GROUPS = [
    (
        re.compile(
            r"^cotl(Keyword|Control|OperatorWord|Constant|ItemWord|PlaceWord|Step"
            r"|WaitUntil|Until|RetryWait|UpTo|To|ElsePass|Pass|Each|EachLine|Take|Given|Fails|Mode"
            r"|ModeWord|Time|Match|CasePass)$"
        ),
        "words",
    ),
    (re.compile(r"^cotl(Type|Declared|RecordName|SeveralName|ListName|ListType|OneOf|Case)$"), "types"),
    (re.compile(r"^cotlComment$"), "comments"),
    (re.compile(r"^cotlPattern$"), "patterns"),
]

# The faces of Emacs that say each. The three words that are values have the face of
# a constant, which names have as well: they are told by what they say.
FACES = {
    "font-lock-keyword-face": "words",
    "font-lock-type-face": "types",
    "font-lock-comment-face": "comments",
    "font-lock-regexp-face": "patterns",
}
VALUES = (b"true", b"false", b"none")

# The files that an editor is shown, to say what it does with them.
SHOWN = {
    "items.cotl": (
        '# What the file has.\nlet greeting = "files"\n'
        'fn label(count) = f"{count} {greeting}"\n\n'
        "action main(folder) {\n  out.print label(3)\n}\n\n"
        'on push, clock.tick {\n  out.print "x"\n}\n'
    ),
    "script": '#!/usr/bin/env -S cotl run\nout.print "x"\n',
    "other": "#!/bin/sh\necho x\n",
    "long.cotl": "# one two three four five six seven eight nine ten eleven twelve\nlet a = 1\n",
    "wrong.cotl": 'action main(a) {\n  if a && true { out.print "x" }\n}\n',
    "lib.cotl": "let size = 1\nfn double(n) = n * 2\n",
    "user.cotl": 'use "lib.cotl" as lib\nlet a = lib.double(lib.size)\n',
    "loose.cotl": "let a = 1\nlet   b = [\n1,\n\t2]\nlet c = 3\n",
}

# What an editor says of the name `double`, which one of them gives and the other
# uses: where it is given, where it is used, why it is not written as a name that
# the file has, and the two lines once it is written as another.
NAMES = [
    "refused: `size` cannot be the name: lib.cotl:2:4: the name `size` is given twice in this file",
    "renamed: fn twice(n) = n * 2 | let a = lib.twice(lib.size)",
]

# What an editor says of the file that is not in the layout, once it had the server
# lay it out: its lines, whatever the editor is set to for tabs.
LAID_OUT = "laid out: let a = 1 | let b = [ |   1, |   2] | let c = 3"

# A file that uses the name as well, and that Neovim is not shown: the server finds
# it in the folder that the editor has open.
FAR = ("far.cotl", 'use "lib.cotl" as l\nlet c = l.double(3)\n')

# What Neovim says of them, with the server.
IN_NVIM = [
    "server: ready, for the folder of the file",
    "diagnostic: 1:7, cotl [syntax]: `&&` is `and`",
    "given: lib.cotl 2:3",
    "uses: far.cotl 2:11, lib.cotl 2:4, user.cotl 2:13",
    "refused: cotl: -32803: " + NAMES[0].removeprefix("refused: "),
    NAMES[1] + " | let c = l.twice(3)",
    LAID_OUT,
]

# What Vim says of them.
IN_VIM = [
    "items.cotl: filetype=cotl syntax=cotl",
    "script: filetype=cotl syntax=cotl",
    "other: filetype=sh syntax=sh",
    "comments=:# commentstring=# %s",
    "gq: # one two three four five six seven",
    "gq: # eight nine ten eleven twelve",
    "gq: let a = 1",
    "o: # a",
    "o: # b",
    'gcc: # let greeting = "files"',
    'gcc again: let greeting = "files"',
    "level: expandtab shiftwidth=2 softtabstop=2",
    "level of another type: noexpandtab shiftwidth=8 softtabstop=0",
    "level left alone: noexpandtab shiftwidth=8 softtabstop=0",
    "level left alone for every type: noexpandtab shiftwidth=8 softtabstop=0",
    "level of cotl all the same: expandtab shiftwidth=2 softtabstop=2",
]

# What VS Code says of them.
IN_CODE = [
    "extension: nowazhu.cotl",
    "items.cotl: cotl",
    "script: cotl",
    "other: shellscript",
    "diagnostic: Error at 1:7, cotl [syntax]: `&&` is `and`",
    "restart: 1 server before, another one after, and its findings",
    "hover: action out.print text [end=]",
    "completion: error print write",
    (
        "semantic tokens: action=keyword main=method a=parameter if=keyword "
        'a=parameter &&=operator true=keyword out.print=method "x"=string'
    ),
    "actions: fix: and",
    'fixed:   if a and true { out.print "x" }',
    "diagnostics after the fix: 0",
    "given: lib.cotl 1:3",
    "uses: lib.cotl 1:3, user.cotl 1:12",
    *NAMES,
    LAID_OUT,
    'comment: # let greeting = "files"',
    'comment taken off: let greeting = "files"',
    'typed: ("")',
    "the grammar of TextMate: said",
]

# What Emacs says of them, but for the line of the indentation.
IN_EMACS = [
    "tree-sitter: ready",
    "items.cotl: cotl-ts-mode",
    "script: cotl-ts-mode",
    "other: sh-mode",
    "items: Function label; Action main; Rule push, clock.tick",
    "the item around a step: main",
    "a text with values: font-lock-string-face, and a value in it: nil",
    'comment: # let greeting = "files"',
    'comment taken off: let greeting = "files"',
    "the name before a mark: b",
    "a pattern in single quotes with a quote in it: ends",
    "a text in single quotes that ends with a backslash: ends",
    "eglot: cotl lsp",
    "eglot: connected",
    "diagnostic: eglot-error at 24: cotl [syntax]: `&&` is `and`",
    "hover: action out.print text [end=]",
    "completion: error print write",
    "actions: fix: and",
    'fixed:   if a and true { out.print "x" }',
    "actions after the fix: 0",
    "diagnostics after the fix: 0",
    "given: lib.cotl 2",
    "uses: lib.cotl 2, user.cotl 2",
    *NAMES,
    LAID_OUT,
]

# The texts in which the grammar of TextMate and the syntax of Vim are known to
# differ from the reader, each with what they cannot tell there.
APART = {
    # A line that begins with `take`, `concurrent` or `parallel` and a value goes on
    # the `each` above it, and where no `each` is above it the line is a call of an
    # action of that name. Both read a line at a time, and take the first.
    TEST
    + "lines.txt: A line that begins with take is a step where no each is above it",
    # `given`, `fails` and `keeps` are words from the `example` at the beginning of a
    # line to the end of that line, and names on every other line: at the beginning of
    # one they may as well be the name of an action.
    TEST + "lines.txt: A line that begins with keeps goes on with the example above it",
    # `fails` in the place of the value of a field is a word where a text or a record
    # stands behind it, which may be on a line below.
    TEST + "words.txt: A failure stands on the line below its word",
}

# How many times over a text is read once more with ends of lines taken out of it.
ROUNDS = 8

# What a text of the tests is cut into, for an end of a line between two pieces of
# one of its lines: a text in quotes, a comment, a dot that a name follows, with the
# name or the number before it, any other word with its dots, white space, the end
# of a line, and any other character. The word after a dot is a name whatever it is,
# and inside brackets also on the next line: so a line is broken after such a dot too,
# and the text is of the grammar where a bracket is open there.
PIECE = re.compile(
    r"""(?:re|f)?"(?:\\.|[^"\\\n])*"?|(?:re)?'[^'\n]*'?|\#[^\n]*"""
    r"""|[A-Za-z0-9_]*\.(?=[A-Za-z_])|[A-Za-z0-9_.]+|[ \t]+|\n|.""",
    re.DOTALL,
)

# What is put between two pieces: the end of a line alone, after a space, after a
# comment, two of them, and with a carriage return.
ENDS = ("\n", " \n", " # c\n", "\n\n", "\r\n")

# How such a text is named after the text that it is made of.
BROKEN = ", with the end of a line after "

# Where a line ends with `match given {`, the next one says whether the brackets hold the
# record of an example, as `} gives 4` does, or the parts of a `match`. Both take the parts.
APART |= {
    f"{TEST}match.txt: A name called match before a record in an example"
    f"{BROKEN}24 of its pieces: {end!r}"
    for end in ENDS
}


class Text(NamedTuple):
    """A text of the check.

    It has where it is from, the file that it was written into, and its bytes.
    """

    origin: str
    path: str
    data: bytes


class Marked(NamedTuple):
    """What the reader says of a text, with its marks.

    It says whether the text is of the grammar, and has each of its marks in the order
    of the text, as (start, end, what) in bytes.
    """

    of_grammar: bool
    marks: list[tuple[int, int, str]]


class Said(NamedTuple):
    """What the reader says of a text, with its parts by their kinds.

    It says whether the text is of the grammar, and has the bytes of each part that is
    held to the reader, as (start, end), by its kind.
    """

    of_grammar: bool
    parts: dict[str, set[tuple[int, int]]]


def broken(text):
    """Yield a text once more for each place where one of its lines can be broken.

    Such a place lies between two pieces of a line. For each place and for each of
    `ENDS`, the text has that end of a line there in place of the white space, as (the
    place, the end, the new text).
    """
    pieces = PIECE.findall(text)
    for at in range(1, len(pieces)):
        before, here = pieces[at - 1], pieces[at]
        if before.strip(" \t\n") == "" or here == "\n" or before.startswith("#"):
            continue
        rest = pieces[at + 1 :] if here.strip(" \t") == "" else pieces[at:]
        if rest and rest[0] == "\n":
            continue
        for end in ENDS:
            yield at, end, "".join(pieces[:at]) + end + "".join(rest)


def is_loose(origin):
    """Tell whether a grammar that reads by lines may differ from the reader in a text.

    It may where the end of a line means nothing, in two kinds of text: a file of a
    folder that the command line names, which is told by its whole path, and a text of
    the tests with an end of a line put into it.
    """
    return os.path.isabs(origin) or BROKEN in origin


class NotEnded(Exception):
    """A program that the check started did not end in its time, and was stopped."""


def within(home, **more):
    """Return the environment of a program that the check starts.

    It has the folder that is given as its home, the caller's places to look for
    programs, and what is named besides.
    """
    return {"HOME": home, "PATH": SEARCH, **more}


def run(words, *, given=None, text=True, cwd=None, env=None, limit=LIMIT):
    """Run a program to its end, and say how it ended and what it wrote.

    This is what `subprocess.run` does. The program reads `given` and nothing else, and
    it has `limit` seconds: a program that has not ended after them is stopped, and
    `NotEnded` says so. It gets a session of its own, so that what it started is stopped
    with it, and so it is where the check itself is stopped: a key at the terminal of
    the check, and a signal to its group, reach no other session.
    """
    with subprocess.Popen(
        words,
        stdin=subprocess.DEVNULL if given is None else subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=text,
        cwd=cwd,
        env=env,
        start_new_session=True,
    ) as child:
        try:
            out, error = child.communicate(given, timeout=limit)
        except subprocess.TimeoutExpired:
            name = os.path.basename(words[0])
            raise NotEnded(f"{name} did not end within {limit} seconds") from None
        finally:
            # Not waited for yet, so its number still names it and its group.
            if child.returncode is None:
                os.killpg(child.pid, signal.SIGKILL)
                child.wait()
    return subprocess.CompletedProcess(words, child.returncode, out, error)


@contextlib.contextmanager
def part(name, failures):
    """Run a part of the check, and go on where a program of it did not end.

    Where a program of the part does not end in its time, the part is left there with a
    failure, and the parts after it are run all the same.
    """
    try:
        yield
    except NotEnded as not_ended:
        failures.append(f"{name}: {not_ended}")


def files_of_cotl():
    """Yield each file `*.cotl` of the repository, as (its path, its bytes).

    They are the files that git tracks and those that it would track.
    """
    listed = run(["git", "-C", REPO, "ls-files", "-co", "--exclude-standard", "*.cotl"])
    if listed.returncode != 0:
        raise SystemExit(f"check: git did not list the files:\n{listed.stderr[-2000:]}")
    for path in filter(None, listed.stdout.split("\n")):
        with open(os.path.join(REPO, path), "rb") as file:
            yield path, file.read()


def blocks_of_pages():
    """Yield each block of the pages that is fenced as `cotl` or `text`.

    Each comes as (the page and the number of the block in it, its bytes).
    """
    for page in PAGES:
        block, number = None, 0
        with open(os.path.join(REPO, page), encoding="utf-8") as file:
            for line in file:
                if block is None:
                    if re.match(r"^```(cotl|text)\b", line):
                        block = []
                elif line.rstrip("\n") == "```":
                    number += 1
                    yield f"{page} block {number}", "".join(block).encode()
                    block = None
                else:
                    block.append(line)


def texts_of_tests():
    """Yield the text of each test of the grammar, as (its file and title, its bytes)."""
    corpus = os.path.join(GRAMMAR, "test/corpus")
    for name in sorted(os.listdir(corpus)):
        with open(os.path.join(corpus, name), "rb") as file:
            parts = re.split(rb"(?m)^=+\r?\n(.*)\r?\n=+\r?\n", file.read())
        for title, rest in zip(parts[1::2], parts[2::2], strict=True):
            text = rest[: rest.rindex(b"\n---\n") + 1].strip(b"\n") + b"\n"
            yield f"{TEST}{name}: {title.decode()}", text


def with_carriage_returns(found):
    """Yield each text once more as an editor of another system writes it.

    Such a text has a carriage return before each line feed.
    """
    for origin, text in found:
        if origin not in APART and b"\n" in text:
            both = text.replace(b"\r\n", b"\n").replace(b"\n", b"\r\n")
            yield f"{origin}, with a carriage return before each line feed", both


def with_lines_ended(found):
    """Yield each text of the tests once more for each place where a line could go on.

    The end of a line is put there: the reader goes on to the next line where an item,
    a step or a value is not yet complete, and the grammars are held to it there.
    """
    for origin, text in found:
        if not origin.startswith(TEST) or origin in APART or BROKEN in origin:
            continue
        if origin.endswith("before each line feed"):
            continue
        for at, end, new in broken(text.decode()):
            yield f"{origin}{BROKEN}{at} of its pieces: {end!r}", new.encode()


def files_of(made, folders):
    """Yield the files that are made from the grammar, and those of the folders.

    The first are written into `made`, and come under their names; a file of a folder
    comes under its path.
    """
    os.mkdir(made)
    ran = run([MAKER, str(MADE), made], env={"PATH": SEARCH})
    if ran.returncode != 0:
        raise SystemExit(f"check: no files were made:\n{ran.stderr[-2000:]}")
    for folder in [made, *folders]:
        for name in sorted(os.listdir(folder)):
            path = os.path.join(folder, name)
            if os.path.isfile(path):
                with open(path, "rb") as file:
                    origin = (
                        f"made from the grammar: {name}"
                        if folder == made
                        else os.path.abspath(path)
                    )
                    yield origin, file.read()


def texts_of(folders, made):
    """Gather every text that the check has, each once.

    A text is (where it is from, its bytes). `made` is the folder that the files made
    from the grammar are written into. A text that is no UTF-8 is left out.
    """
    found = [*files_of_cotl(), *blocks_of_pages(), *texts_of_tests()]
    found += [(WRONG + title, text.encode()) for title, text in DOTS.items()]
    found += [(title, text.encode()) for title, text in TOUCHES.items()]
    found += list(with_carriage_returns(found))
    found += list(with_lines_ended(found))
    found += files_of(made, folders)
    seen, texts = set(), []
    for origin, text in found:
        try:
            text.decode("utf-8")
        except UnicodeDecodeError:
            continue
        if text not in seen:
            seen.add(text)
            texts.append((origin, text))
    return texts


def nothing():
    """Return an empty set of parts for each kind."""
    return {kind: set() for kind in KINDS.values()}


def by_kind(marks):
    """Sort the marks of a text that are held to the reader by their kinds."""
    parts = nothing()
    for start, end, what in marks:
        if what in KINDS:
            parts[KINDS[what]].add((start, end))
    return parts


def read(home, paths):
    """Ask the reader of each file, and return its parts by their kinds.

    Of each file it says whether the file is of the grammar, and it gives the bytes of
    each part that is held to the reader, by its kind.
    """
    return {
        path: Said(said.of_grammar, by_kind(said.marks))
        for path, said in marked(home, paths).items()
    }


def marked(home, paths):
    """Ask the reader of each file, and return its marks in their order.

    Of each file it says whether the file is of the grammar, and it gives each of its
    marks in the order of the text, as (start, end, what) in bytes.
    """
    ran = run(
        [READER],
        given="".join(path + "\n" for path in paths),
        env=within(home),
        cwd=home,
    )
    if ran.returncode != 0:
        raise SystemExit(f"check: the reader failed:\n{ran.stderr[-2000:]}")
    said, path = {}, None
    for line in ran.stdout.split("\n"):
        if line.startswith("  "):
            start, end, what = line.split()
            said[path].marks.append((int(start), int(end), what))
        elif line:
            path, _, verdict = line.rpartition(": ")
            said[path] = Marked(verdict == "of the grammar", [])
    return said


def kind_of(name, names):
    """Return the kind of the first pattern that a name matches, or None."""
    for pattern, kind in names:
        if pattern.match(name):
            return kind
    return None


def differing(texts, said, found):
    """Find the texts whose parts are not the reader's.

    Each comes with a line for every kind of part that differs. `found` gives the parts
    of a text by its path.
    """
    differ = []
    for origin, path, text in texts:
        lines = []
        for kind, ours in said[path].parts.items():
            theirs = found(path)[kind]
            if ours != theirs:
                only = sorted(ours - theirs)[:3], sorted(theirs - ours)[:3]
                shown = [
                    [f"{text[a:b].decode(errors='replace')}@{a}" for a, b in side]
                    for side in only
                ]
                lines.append(
                    f"{origin}: the {kind} differ: only the reader has {shown[0]}, "
                    f"only the grammar has {shown[1]}"
                )
        if lines:
            differ.append((origin, lines))
    return differ


def tell(differ, failures):
    """Add the lines of the first twenty texts that differ to the failures.

    One more line says how many texts are left out.
    """
    for _, lines in differ[:20]:
        failures.extend(lines)
    if len(differ) > 20:
        failures.append(f"… and {len(differ) - 20} more texts in which they differ")


def gaps(text, marks):
    """Find the ends of lines of a text, each with what stands around it.

    What stands around one and says nothing is the white space and the comments between
    the last character of a line and the first one after it. Each is given as (start,
    end) in bytes.
    """
    says_nothing = bytearray(byte in b" \t\r\n" for byte in text)
    for start, end, what in marks:
        if what == "Comment":
            says_nothing[start:end] = b"\x01" * (end - start)
    found, at = [], 0
    while at < len(text):
        end = at
        while end < len(text) and says_nothing[end]:
            end += 1
        if b"\n" in text[at:end]:
            found.append((at, end))
        at = end + 1
    return found


def sequence(text, marks, *without):
    """List the marks of a text in their order, each as what it is and its bytes.

    The comments that stand in one of the gaps `without` are left out.
    """
    return [
        (what, text[start:end])
        for start, end, what in marks
        if not (
            what == "Comment"
            and any(first <= start and end <= last for first, last in without)
        )
    ]


def lines_apart(home, name, texts, found, parts_of):
    """Find the texts that differ only where the end of a line means nothing.

    They are sought among the texts in which a grammar that reads a line at a time
    differs from the reader, and are given by the places they are from.

    Such a grammar tells a word that is read by its place where the line of the word
    shows what the word is, and the reader goes on to the next line where an item, a
    step or a value is not yet complete. So each text is read once more with an end
    of a line taken out, the one after the line of a part that differs or the one
    before it, where that end means nothing: with a space in its place the text is of
    the grammar and the reader marks the same parts in it, and with a semicolon in
    its place the text is not of the grammar. Where the grammar then says what the
    reader says, the text is one of those; where it still differs, the same is done
    with the new text, `ROUNDS` times at most.

    `found` gives the parts of a text as the grammar tells them, by its path, and
    `parts_of` the parts of each of some files that are written here, as (path,
    text).
    """
    folder = os.path.join(home, f"joined-{name}")
    os.mkdir(folder)
    count = 0

    def written(text):
        nonlocal count
        count += 1
        path = os.path.join(folder, f"{count:06}.cotl")
        with open(path, "wb") as file:
            file.write(text)
        return path

    def without(text, gap, between=b" "):
        return text[: gap[0]] + between + text[gap[1] :]

    first = marked(home, [path for _, path, _ in texts])
    # The texts that still differ, each with its marks and the grammar's parts.
    pending = {
        origin: (text, first[path].marks, found(path)) for origin, path, text in texts
    }
    apart = set()
    for _ in range(ROUNDS):
        if not pending:
            break
        tried = {}
        for origin, (text, marks, theirs) in pending.items():
            ours, every, near = by_kind(marks), gaps(text, marks), set()
            for kind, parts in ours.items():
                for start, end in parts ^ theirs[kind]:
                    near.update([gap for gap in every if gap[0] >= end][:1])
                    near.update([gap for gap in every if gap[1] <= start][-1:])
            tried[origin] = [
                (gap, written(without(text, gap)), written(without(text, gap, b";")))
                for gap in sorted(near)
            ]
        answers = marked(
            home,
            [path for tries in tried.values() for _, *both in tries for path in both],
        )
        joined = {}
        for origin, tries in tried.items():
            text, marks, _ = pending[origin]
            nothing_there = [
                gap
                for gap, spaced, ended in tries
                if answers[spaced].of_grammar
                and not answers[ended].of_grammar
                and sequence(without(text, gap), answers[spaced].marks)
                == sequence(text, marks, gap)
            ]
            if nothing_there:
                new = text
                for gap in reversed(nothing_there):
                    new = without(new, gap)
                joined[origin] = (
                    written(new),
                    new,
                    sequence(text, marks, *nothing_there),
                )
        answers = marked(home, [path for path, _, _ in joined.values()])
        theirs = parts_of([(path, new) for path, new, _ in joined.values()])
        pending = {}
        for origin, (path, new, left) in joined.items():
            of_grammar, marks = answers[path]
            if not of_grammar or sequence(new, marks) != left or path not in theirs:
                continue
            if by_kind(marks) == theirs[path]:
                apart.add(origin)
            else:
                pending[origin] = (new, marks, theirs[path])
    return apart


def known_to(differ, origins, loose, failures, by=""):
    """Tell the texts that differ unexpectedly, and those that `APART` names wrongly.

    A failure names each text that differs and that neither `APART` names nor `loose`
    holds, and each that `APART` names and that does not differ. What is returned is the
    words for how many of the texts that differ are known to.
    """
    known = [origin for origin, _ in differ if origin in APART]
    tell(
        [
            (origin, lines)
            for origin, lines in differ
            if origin not in APART and origin not in loose
        ],
        failures,
    )
    for origin in sorted(APART & origins - set(known)):
        failures.append(f"{origin}: is named in APART, and does not differ{by}")
    return (
        f"APART names {len(known)}, and {len(loose)} differ only where the end of a "
        f"line means nothing"
    )


def tree_sitter(home, *words, at=GRAMMAR):
    """Run tree-sitter with some words, in the folder of the grammar by default."""
    return run(
        ["tree-sitter", *words],
        cwd=at,
        env=within(home),
    )


def trees_made_anew(home):
    """Have tree-sitter write the trees of `test/corpus` anew, with their fields.

    The files are returned by their names, with how many tests they hold; or the words
    of the tool where it wrote none.

    The tool holds the fields of a test to its tree only where the tree names a
    field, and writes them into such a tree alone. So a copy of the grammar has,
    in the place of the tree of each test, one that names a field and is no tree
    of the grammar: the tool then writes every tree anew, with its fields.
    """
    copy = os.path.join(home, "trees")
    shutil.copytree(GRAMMAR, copy)
    corpus = os.path.join(copy, "test/corpus")
    tests = 0
    for name in sorted(os.listdir(corpus)):
        with open(os.path.join(corpus, name), "rb") as file:
            parts = re.split(rb"(?m)^(=+\r?\n.*\r?\n=+\r?\n)", file.read())
        for at in range(2, len(parts), 2):
            text = parts[at][: parts[at].rindex(b"\n---\n") + 5]
            parts[at] = text + b"\n(a b: (c))\n\n"
            tests += 1
        with open(os.path.join(corpus, name), "wb") as file:
            file.write(b"".join(parts))
    ran = tree_sitter(home, "test", "--update", at=copy)
    if ran.returncode != 0:
        return None, ran.stderr[-2000:]
    made = {}
    for name in sorted(os.listdir(corpus)):
        with open(os.path.join(corpus, name), "rb") as file:
            made[name] = file.read()
    return made, tests


def found_by_name(home, paths):
    """Count the nodes that a query finds by each name of `BY_NAME`.

    The texts are those of `paths`. Where tree-sitter does not read the query, its words
    are returned in place of the counts.

    A name with an underscore before it is no node of a tree. A query may ask
    for it only where the grammar names it among its `supertypes`: one that
    is taken out of them is refused here, as no type of a node.
    """
    query = os.path.join(home, "kinds.scm")
    with open(query, "w", encoding="utf-8") as file:
        file.write("".join(f"({name}) @{name[1:]}\n" for name in BY_NAME))
    ran = tree_sitter(home, "query", "--captures", query, "--paths", paths)
    if ran.returncode != 0:
        return None, ran.stderr[-600:]
    found = dict.fromkeys(BY_NAME, 0)
    for line in ran.stdout.split("\n"):
        if match := CAPTURE.match(line):
            found["_" + match.group(1)] += 1
    return found, None


def parser_made_anew(home, failures):
    """Check that the parser under `src/` is what `tree-sitter generate` makes now."""
    made = os.path.join(home, "parser")
    ran = tree_sitter(
        home, "generate", "--abi", "14", "--js-runtime", "native", "-o", made
    )
    if ran.returncode != 0:
        raise SystemExit(f"check: tree-sitter generate failed:\n{ran.stderr}")
    for name in ["parser.c", "grammar.json", "node-types.json"]:
        with (
            open(os.path.join(made, name), "rb") as new,
            open(os.path.join(GRAMMAR, "src", name), "rb") as kept,
        ):
            if new.read() != kept.read():
                failures.append(
                    f"src/{name} is not what `tree-sitter generate` makes now"
                )


def tests_pass(home, failures):
    """Check that the tests of `test/corpus` pass."""
    ran = tree_sitter(home, "test")
    if ran.returncode != 0:
        failures.append("the tests of test/corpus fail:\n" + ran.stdout[-2000:])
        print("tree-sitter test: FAILED")
    else:
        print(f"tree-sitter test: {len(re.findall('✓', ran.stdout))} tests pass")


def trees_name_fields(home, failures):
    """Check that the tree of each test names its fields as tree-sitter writes them."""
    made, tests = trees_made_anew(home)
    if made is None:
        failures.append(f"`tree-sitter test --update` failed:\n{tests}")
    else:
        other = []
        for name, new in made.items():
            with open(os.path.join(GRAMMAR, "test/corpus", name), "rb") as kept:
                if new != kept.read():
                    other.append(name)
        for name in other:
            failures.append(
                f"{TEST}{name} is not what `tree-sitter test --update` writes where "
                "each tree names its fields: the tool holds no field to a tree "
                "that names none"
            )
        print(
            f"{TEST}: the trees of {tests} tests name their fields as tree-sitter "
            f"writes them, in {len(made) - len(other)} of {len(made)} files"
        )


def not_beyond(path):
    """Return what the tool says of a file that is not of the grammar, but for `BEYOND`.

    Nothing is returned where each error of its syntax is one of those, and a word where
    the tool finds no error that says why.
    """
    ran = run([TOOL, "check", "--json", path], env={"PATH": SEARCH})
    lines = [json.loads(line) for line in ran.stdout.split("\n") if line]
    errors = [line for line in lines if line.get("level") == "error"]
    beyond = [
        error
        for error in errors
        if any(rule.match(error["message"]) for rule in BEYOND)
    ]
    left = [
        error["message"]
        for error in errors
        if error["code"] == "syntax" and error not in beyond
    ]
    return left if left or beyond else ["the tool finds no error of the syntax"]


def parsed(home, folder, texts, said, failures):
    """Check that tree-sitter parses each text of the grammar with no error.

    Every other text has one: but for those with the end of a line put into them, and
    those of `BEYOND`.

    It gives back the texts that it parsed so, and the file that lists their paths.
    A text that holds U+0000 is not asked of it.
    """
    good = [entry for entry in texts if said[entry.path].of_grammar]
    zero = sum(1 for _, _, text in good if b"\0" in text)
    if zero:
        print(
            f"{zero} of the texts of the grammar hold U+0000 and are not asked of tree-sitter"
        )
    good = [entry for entry in good if b"\0" not in entry.data]

    # Each text of the grammar is parsed with no error.
    paths = os.path.join(home, "paths")
    with open(paths, "w", encoding="utf-8") as file:
        file.write("".join(path + "\n" for _, path, _ in texts))
    ran = tree_sitter(home, "parse", "--quiet", "--paths", paths)
    wrong = {
        line.split("\t")[0]: line.split("\t")[-1]
        for line in ran.stdout.split("\n")
        if line.startswith(folder)
    }
    refused = [(origin, wrong[path]) for origin, path, _ in good if path in wrong]
    for origin, error in refused[:20]:
        failures.append(f"{origin}: of the grammar, and tree-sitter says {error}")
    if len(refused) > 20:
        failures.append(f"… and {len(refused) - 20} more texts")
    others = [entry for entry in texts if not said[entry.path].of_grammar]
    taken = [entry for entry in others if entry.path not in wrong]
    whole = [entry for entry in taken if BROKEN not in entry.origin]
    print(
        f"tree-sitter parse: {len(good) - len(refused)} of {len(good)} without an error; "
        f"of the {len(others)} texts that are not of the grammar it takes "
        f"{len(taken) - len(whole)} where the end of a line was put in, and {len(whole)} "
        "others"
    )
    for entry in whole:
        if left := not_beyond(entry.path):
            told = (
                f"{entry.origin}: not of the grammar, and tree-sitter takes it: "
                f"{'; '.join(left[:3])}"
            )
            if os.path.isabs(entry.origin):
                print(told)
            else:
                failures.append(told)
    good = [entry for entry in good if entry.path not in wrong]
    with open(paths, "w", encoding="utf-8") as file:
        file.write("".join(path + "\n" for _, path, _ in good))
    return good, paths


def highlighted(good, said, ours, failures):
    """Check that what `highlights.scm` captures in each text is what the reader marks."""
    captured = {}
    for path, found in ours.items():
        captured[path] = nothing()
        for name, span in found:
            kind = kind_of(name, CAPTURES)
            if kind:
                captured[path][kind].add(span)
    differ = differing(good, said, lambda path: captured[path])
    tell(differ, failures)
    print(
        f"highlights.scm: {HELD} are the reader's in {len(good) - len(differ)} of "
        f"{len(good)} texts"
    )


def asked_by_name(home, paths, good, failures):
    """Check that a query may ask for each of the three kinds of node by its name."""
    found, words = found_by_name(home, paths)
    if found is None:
        names = ", ".join(f"`{name}`" for name in BY_NAME)
        failures.append(
            f"tree-sitter does not read a query that asks for {names} by their "
            f"names:\n{words}"
        )
    else:
        for name, count in found.items():
            if not count:
                failures.append(
                    f"a query that asks for `{name}` finds no node in the texts"
                )
        print(
            "a query that asks for a kind of node by its name finds "
            + ", ".join(f"{count} of `{name}`" for name, count in found.items())
            + f" in {len(good)} texts"
        )


def for_tree_sitter(home, folder, texts, said, failures):
    """Check the grammar of tree-sitter: its parser, its tests, and every text."""
    parser_made_anew(home, failures)
    tests_pass(home, failures)
    trees_name_fields(home, failures)
    good, paths = parsed(home, folder, texts, said, failures)
    # In those texts the parts are the reader's.
    starts = {
        path: [0] + [end.end() for end in re.finditer(rb"\n", text)]
        for _, path, text in good
    }

    def captures(query):
        """Return what a query captures in each text: the name, and the bytes."""
        ran = tree_sitter(home, "query", "--captures", query, "--paths", paths)
        if ran.returncode != 0:
            failures.append(f"tree-sitter does not read {query}:\n{ran.stderr[-600:]}")
        found, path = {path: [] for _, path, _ in good}, None
        for line in ran.stdout.split("\n"):
            if line.startswith(folder):
                path = line.strip()
            elif path and (match := CAPTURE.match(line)):
                a, b, c, d = (int(number) for number in match.groups()[1:])
                span = (starts[path][a] + b, starts[path][c] + d)
                found[path].append((match.group(1), span))
        return found

    ours = captures("queries/highlights.scm")
    highlighted(good, said, ours, failures)
    asked_by_name(home, paths, good, failures)
    for_copies(home, good, ours, captures, failures)


def for_copies(home, good, ours, captures, failures):
    """Check the copies of the queries that `queries.cotl` makes.

    The extension of Zed around its copy is checked with them.
    """
    ran = run([TOOL, "run", QUERIES])
    if ran.returncode != 0:
        for line in (ran.stdout + ran.stderr).splitlines():
            failures.append(f"{line}: cotl run editors/queries.cotl --write")
    emacs = os.path.join(home, "emacs.scm")
    ran = run([TOOL, "run", QUERIES, "--emacs-scm", emacs])
    if ran.returncode != 0:
        failures.append(f"queries.cotl wrote no patterns of Emacs:\n{ran.stderr}")
        return
    wanted = {
        path: {span for name, span in found if name != "spell"}
        for path, found in ours.items()
    }
    for name, copy in [
        ("Zed", os.path.join(ZED, "languages", "cotl", "highlights.scm")),
        ("Emacs", emacs),
    ]:
        theirs = captures(copy)
        same = sum(
            1 for path in wanted if {span for _, span in theirs[path]} == wanted[path]
        )
        if same != len(wanted):
            failures.append(
                f"the query for {name} captures other nodes than highlights.scm in "
                f"{len(wanted) - same} texts"
            )
        print(
            f"the query for {name}: it captures the nodes of highlights.scm in {same} "
            f"of {len(wanted)} texts"
        )

    # The extension of Zed: each query is read with the grammar, and the two files
    # of TOML name one language.
    language = os.path.join(ZED, "languages", "cotl")
    read = 0
    for name in sorted(os.listdir(language)):
        if name.endswith(".scm"):
            ran = tree_sitter(home, "query", os.path.join(language, name), good[0].path)
            if ran.returncode != 0:
                failures.append(f"zed: tree-sitter does not read {name}")
            else:
                read += 1
    with open(os.path.join(ZED, "extension.toml"), "rb") as file:
        extension = tomllib.load(file)
    with open(os.path.join(language, "config.toml"), "rb") as file:
        config = tomllib.load(file)
    with open(os.path.join(GRAMMAR, "tree-sitter.json"), encoding="utf-8") as file:
        grammar = json.load(file)["grammars"][0]
    servers = extension["language_servers"]
    if (
        config["grammar"] != grammar["name"]
        or config["path_suffixes"] != grammar["file-types"]
        or any(server["languages"] != [config["name"]] for server in servers.values())
    ):
        failures.append(
            "zed: the extension, its language and the grammar name two things"
        )
    print(f"zed: tree-sitter reads its {read} queries, and its files name one language")

    # The mode of Emacs, where no Emacs is named: its brackets balance.
    with open(EMACS, encoding="utf-8") as file:
        mode = file.read()
    depth = balance(mode)
    if depth != 0:
        failures.append("cotl-ts-mode.el: its brackets do not balance")
    print(
        "cotl-ts-mode.el: its list of patterns is made by queries.cotl, and its brackets "
        f"{'balance' if depth == 0 else 'do not balance'}"
    )


def balance(lisp):
    """Count the round brackets that a text of Lisp leaves open.

    Those in its texts, its comments and its characters are not counted. The count is
    less than nothing where a bracket closes too early.
    """
    depth, at = 0, 0
    while at < len(lisp):
        char = lisp[at]
        if char == ";":
            at = lisp.find("\n", at)
            if at < 0:
                break
        elif char == '"':
            at += 1
            while at < len(lisp) and lisp[at] != '"':
                at += 2 if lisp[at] == "\\" else 1
        elif char == "?":
            at += 2 if lisp[at + 1 : at + 2] == "\\" else 1
        elif char == "(":
            depth += 1
        elif char == ")":
            depth -= 1
            if depth < 0:
                return depth
        at += 1
    return depth


def scoped(grammar, text):
    """Sort the parts that the grammar of TextMate names in a text by their kinds.

    A part counts where its name is one that is held to the reader.
    """
    parts = nothing()
    for start, end, name in grammar.scopes(text):
        kind = kind_of(name, SCOPES)
        if kind:
            parts[kind].add((start, end))
    return parts


def for_textmate(home, texts, said, failures):
    """Check the grammar of TextMate, and the folder that VS Code takes it from.

    It returns the texts in which the grammar differs only where the end of a line means
    nothing.
    """
    with open(os.path.join(VSCODE, "package.json"), encoding="utf-8") as file:
        package = json.load(file)
    with open(
        os.path.join(VSCODE, "language-configuration.json"), encoding="utf-8"
    ) as file:
        json.load(file)
    entry = package["contributes"]["grammars"][0]
    path = os.path.join(VSCODE, entry["path"])
    try:
        grammar = textmate.Grammar(path)
    except (OSError, ValueError) as error:
        failures.append(f"the grammar of TextMate was not read: {error}")
        print("cotl.tmLanguage.json: FAILED")
        return set()
    if grammar.source["scopeName"] != entry["scopeName"]:
        failures.append("package.json and the grammar of TextMate name two scopes")

    good = [entry for entry in texts if said[entry.path].of_grammar]
    parts = {path: scoped(grammar, text) for _, path, text in good}
    differ = differing(good, said, parts.__getitem__)
    differing_in = {origin for origin, _ in differ}
    loose = lines_apart(
        home,
        "textmate",
        [
            entry
            for entry in good
            if is_loose(entry.origin) and entry.origin in differing_in
        ],
        parts.__getitem__,
        lambda entries: {path: scoped(grammar, text) for path, text in entries},
    )
    known = known_to(differ, {origin for origin, _, _ in good}, loose, failures)
    print(
        f"cotl.tmLanguage.json: {HELD} are the reader's in {len(good) - len(differ)} of "
        f"{len(good)} texts; of the others, {known}"
    )
    return loose


def vim_text(text):
    """Return a text as Vim writes one between single quotes."""
    return "'" + text.replace("'", "''") + "'"


def lua_text(text):
    """Return a text as Lua writes one between single quotes."""
    return "'" + text.replace("\\", "\\\\").replace("'", "\\'") + "'"


def syntax_first():
    """Return the command of Vim that puts the folder of the syntax first on its path.

    The path is a list with commas between its folders: a comma of the folder's own
    gets a backslash before it.
    """
    folder = VIM.replace(",", "\\,")
    return f"let &runtimepath = {vim_text(folder + ',')} . &runtimepath"


def shown(home, name):
    """Make a folder with the files that an editor is shown."""
    folder = os.path.join(home, name)
    os.mkdir(folder)
    for file_name, content in SHOWN.items():
        with open(os.path.join(folder, file_name), "w", encoding="utf-8") as file:
            file.write(content)
    return folder


def kept(name, path, wanted, failures):
    """Hold the lines that an editor wrote into a file to the wanted ones.

    The line of its version stands first, and the others are held. It prints how many
    are the wanted ones, with the name and the version of the editor.
    """
    try:
        with open(path, encoding="utf-8") as file:
            lines = file.read().split("\n")[:-1]
    except OSError:
        lines = []
    version = ""
    if lines and lines[0].startswith("version: "):
        version = lines.pop(0).removeprefix("version:")
    for line in wanted:
        if line not in lines:
            failures.append(f"{name} does not say: {line}")
    for line in lines:
        if line not in wanted:
            failures.append(f"{name} says: {line}")
    print(
        f"{name}{version}: {sum(1 for line in lines if line in wanted)} of "
        f"{len(wanted)} lines of what it does with a file are the wanted ones"
    )


def groups(output, text_of):
    """Sort the parts that an engine says of each file by their kinds.

    Vim and Neovim say groups of the syntax, Emacs says faces, and VS Code says names of
    the grammar of TextMate.
    """
    grouped, path = {}, None
    for line in output.split("\n"):
        if line.startswith("  "):
            start, end, name = line.split()
            start, end = int(start), int(end)
            kind = kind_of(name, GROUPS) or kind_of(name, SCOPES) or FACES.get(name)
            if name == "font-lock-constant-face" and text_of[path][start:end] in VALUES:
                kind = "words"
            if kind:
                grouped[path][kind].add((start, end))
        elif line:
            path = line
            grouped[path] = nothing()
    return grouped


def for_vim(home, texts, said, failures, vim):
    """Check the syntax of Vim as the engine of Neovim reads it.

    Where a Vim is named, it reads the syntax as well, and what that Vim does with a
    file of cotl is checked.
    """
    good = [entry for entry in texts if said[entry.path].of_grammar]
    text_of = {path: text for _, path, text in good}
    listed = os.path.join(home, "vim-paths")
    empty = os.path.join(home, "vim-home")
    os.mkdir(empty)
    env = within(empty)

    def neovim(paths, listed):
        """Return what Neovim says of the files of a list, which is written first."""
        with open(listed, "w", encoding="utf-8") as file:
            file.write("".join(path + "\n" for path in paths))
        return run(
            ["nvim", "--headless", "-u", "NONE", "-i", "NONE", "-n"]
            + ["--cmd", syntax_first(), "-l", os.path.join(HERE, "vim.lua")]
            + [listed],
            env=env,
            cwd=empty,
        )

    def once_more(entries):
        """Return the parts of files written for the check, as Neovim tells them."""
        if not entries:
            return {}
        ran = neovim([path for path, _ in entries], os.path.join(home, "vim-joined"))
        if ran.returncode != 0 or ran.stderr.strip():
            return {}
        return groups(ran.stdout, dict(entries))

    ran = neovim([path for _, path, _ in good], listed)
    engines = []
    if ran.returncode != 0 or ran.stderr.strip():
        failures.append(f"the syntax of Vim was not read:\n{ran.stderr[-600:]}")
        print("cotl.vim: FAILED")
    else:
        engines.append(("Neovim", ran.stdout))

    if vim:
        # Vim itself, as at a keyboard and with no terminal: the commands of its
        # Normal mode are not taken in its Ex mode.
        def asked(*lets):
            # What Vim writes is for a terminal, and is read as no text.
            return run(
                [vim, "-N", "-u", "NONE", "-i", "NONE", "-n", "--not-a-term"]
                + ["-T", "dumb", "--cmd", syntax_first()]
                + [
                    "--cmd",
                    " | ".join(f"let g:{name} = {vim_text(to)}" for name, to in lets),
                ]
                + ["-S", os.path.join(HERE, "vim.vim")],
                text=False,
                env=env,
                cwd=empty,
            )

        out = os.path.join(home, "vim-said")
        ran = asked(("list", listed), ("said", out))
        if ran.returncode != 0 or not os.path.exists(out):
            failures.append(f"Vim did not read the syntax: status {ran.returncode}")
            print("cotl.vim in Vim: FAILED")
        else:
            with open(out, encoding="utf-8") as file:
                engines.append(("Vim", file.read()))
        out = os.path.join(home, "vim-kept")
        asked(("folder", shown(home, "vim-shown")), ("kept", out))
        kept("Vim", out, IN_VIM, failures)

    # Where the end of a line means nothing is asked of Neovim, and holds for Vim,
    # which reads the same file.
    loose = set()
    for engine, output in engines:
        grouped = groups(output, text_of)
        differ = differing(good, said, grouped.__getitem__)
        if engine == "Neovim":
            differing_in = {origin for origin, _ in differ}
            loose = lines_apart(
                home,
                "vim",
                [
                    entry
                    for entry in good
                    if is_loose(entry.origin) and entry.origin in differing_in
                ],
                grouped.__getitem__,
                once_more,
            )
        known = known_to(
            differ,
            {origin for origin, _, _ in good},
            loose & {origin for origin, _ in differ},
            failures,
            f" for {engine}",
        )
        print(
            f"cotl.vim, read by {engine}: {HELD} are the reader's in "
            f"{len(good) - len(differ)} of {len(good)} texts; of the others, {known}"
        )


def quick_start():
    """Return the lines that the README has for the settings of Neovim.

    They are its first block of Lua, with the tool of this build as the program.
    """
    with open(os.path.join(HERE, "README.md"), encoding="utf-8") as file:
        readme = file.read()
    block = readme.split("## Neovim", 1)[1].split("```lua\n", 1)[1].split("```", 1)[0]
    named = "cmd = { 'cotl', 'lsp' }"
    if block.count(named) != 1:
        return None
    return block.replace(named, f"cmd = {{ {lua_text(TOOL)}, 'lsp' }}")


def for_neovim(home, failures):
    """Check Neovim with the lines of the README, and what it has from the server."""
    settings = quick_start()
    if settings is None:
        failures.append("the README has no lines for Neovim that name `cotl lsp`")
        return
    empty = os.path.join(home, "nvim-home")
    os.mkdir(empty)
    init = os.path.join(home, "nvim-init.lua")
    with open(init, "w", encoding="utf-8") as file:
        file.write(settings)
    # The folder that the editor has open is the one that holds `.git`.
    folder = shown(home, "nvim-shown")
    os.mkdir(os.path.join(folder, ".git"))
    with open(os.path.join(folder, FAR[0]), "w", encoding="utf-8") as file:
        file.write(FAR[1])
    out = os.path.join(home, "nvim-kept")
    # Neovim waits here for what a server answers, and for no text of the check: a
    # server that says nothing is found in two minutes.
    ran = run(
        ["nvim", "--headless", "-u", init, "-i", "NONE", "-n"]
        + ["--cmd", f"let g:folder = {vim_text(folder)} | let g:kept = {vim_text(out)}"]
        + ["-S", os.path.join(HERE, "nvim.lua")],
        env=within(empty),
        cwd=empty,
        limit=120,
    )
    kept("Neovim", out, IN_NVIM, failures)
    if ran.returncode != 0:
        failures.append(f"Neovim stopped:\n{ran.stderr[-1000:]}")


def for_emacs(home, texts, said, failures, emacs):
    """Check the mode of Emacs, in the Emacs that is named."""
    empty = os.path.join(home, "emacs-home")
    parsers = os.path.join(empty, ".emacs.d", "tree-sitter")
    os.makedirs(parsers)
    # The parser, compiled as the README says.
    source = os.path.join(GRAMMAR, "src")
    ran = run(
        ["cc", "-shared", "-fPIC", "-O2", "-I", source]
        + [os.path.join(source, "parser.c"), os.path.join(source, "scanner.c")]
        + ["-o", os.path.join(parsers, "libtree-sitter-cotl.so")],
        env=within(empty),
    )
    if ran.returncode != 0:
        failures.append(f"the parser was not compiled for Emacs:\n{ran.stderr[-600:]}")
        print("cotl-ts-mode.el in Emacs: FAILED")
        return

    def asked(function, *words):
        return run(
            [emacs, "--batch", "-Q", "-l", EMACS]
            + ["-l", os.path.join(HERE, "emacs.el"), "-f", function, *words],
            env=within(empty, PATH=os.pathsep.join((os.path.dirname(TOOL), SEARCH))),
            cwd=empty,
        )

    # The texts that tree-sitter is asked: of the grammar, and without U+0000.
    good = [
        entry
        for entry in texts
        if said[entry.path].of_grammar and b"\0" not in entry.data
    ]
    text_of = {path: text for _, path, text in good}
    listed = os.path.join(home, "emacs-paths")
    with open(listed, "w", encoding="utf-8") as file:
        file.write("".join(path + "\n" for _, path, _ in good))
    out = os.path.join(home, "emacs-said")
    ran = asked("cotl-check-said", listed, out)
    if ran.returncode != 0 or not os.path.exists(out):
        failures.append(f"Emacs did not run the mode:\n{ran.stderr[-1000:]}")
        print("cotl-ts-mode.el in Emacs: FAILED")
        return
    with open(out, encoding="utf-8") as file:
        grouped = groups(file.read(), text_of)
    differ = differing(good, said, grouped.__getitem__)
    tell(differ, failures)
    print(
        f"cotl-ts-mode.el in Emacs: {HELD} are the reader's in "
        f"{len(good) - len(differ)} of {len(good)} texts"
    )

    # What Emacs does with a file, and with the files of the repository.
    folder = shown(home, "emacs-shown")
    files = [
        path
        for origin, path, _ in good
        if origin.endswith(".cotl") and os.path.isfile(os.path.join(REPO, origin))
    ]
    with open(os.path.join(folder, "list"), "w", encoding="utf-8") as file:
        file.write("".join(path + "\n" for path in files))
    out = os.path.join(home, "emacs-kept")
    ran = asked("cotl-check-kept", folder, out)
    wanted = [
        *IN_EMACS,
        f"indentation: {len(files)} of {len(files)} files as they were",
    ]
    kept("Emacs", out, wanted, failures)
    if ran.returncode != 0:
        failures.append(f"Emacs stopped:\n{ran.stderr[-1000:]}")


def for_vscode(home, failures):
    """Check the folder of VS Code, and run the test of its client.

    What its `package.json` names is to be there, and its publisher is to be an
    identifier.
    """
    with open(os.path.join(VSCODE, "package.json"), encoding="utf-8") as file:
        package = json.load(file)
    # The tool that packs an extension takes letters, digits and hyphens.
    if not re.fullmatch(r"[a-z0-9][a-z0-9-]*", package["publisher"], re.IGNORECASE):
        failures.append("vscode: the publisher of package.json is no identifier")
    named = [package["main"]]
    named += [
        language["configuration"] for language in package["contributes"]["languages"]
    ]
    named += [grammar["path"] for grammar in package["contributes"]["grammars"]]
    for name in named:
        if not os.path.isfile(os.path.join(VSCODE, name)):
            failures.append(f"vscode: package.json names {name}, which is not there")
    # A level is two spaces (RFC 0021): what the editor writes at the Tab key in a
    # file of cotl is what `cotl fmt` leaves there.
    level = package["contributes"].get("configurationDefaults", {}).get("[cotl]", {})
    if level.get("editor.tabSize") != 2 or level.get("editor.insertSpaces") is not True:
        failures.append("vscode: package.json does not say that a level is two spaces")
    # The client tells the server of files and of documents that are not saved yet.
    # Where the files are on no disk, the grammar alone colours the text, and the
    # editor shows what `package.json` says of that.
    virtual = package.get("capabilities", {}).get("virtualWorkspaces", {})
    if virtual.get("supported") != "limited" or not virtual.get("description"):
        failures.append("vscode: package.json does not say what files on no disk get")
    # The test that runs inside the editor is read by Node, so that a fault of its
    # writing is found where no VS Code is named.
    read = run(
        ["node", "--check", "inside.js"],
        env=within(home, TMPDIR=home),
        cwd=VSCODE,
    )
    if read.returncode != 0:
        failures.append(f"vscode: Node does not read inside.js:\n{read.stderr[-1500:]}")
    ran = run(
        ["node", "test.js", TOOL],
        env=within(home, TMPDIR=home),
        cwd=VSCODE,
    )
    if ran.returncode != 0:
        failures.append(
            f"the test of the client of VS Code fails:\n{ran.stderr[-1500:]}"
        )
        print("vscode: FAILED")
    else:
        print(f"vscode: {ran.stdout.strip()}")


def for_code(home, texts, said, failures, code, loose):
    """Check the extension in the VS Code that is named.

    `loose` is the texts in which the grammar of TextMate, read by the check, differs
    only where the end of a line means nothing: the editor reads the same file.
    """
    good = [entry for entry in texts if said[entry.path].of_grammar]
    text_of = {path: text for _, path, text in good}
    listed = os.path.join(home, "code-paths")
    with open(listed, "w", encoding="utf-8") as file:
        file.write("".join(path + "\n" for _, path, _ in good))
    empty = os.path.join(home, "code-home")
    data = os.path.join(home, "code-data")
    os.makedirs(os.path.join(data, "User"))
    os.makedirs(os.path.join(empty, "run"), mode=0o700)
    # The setting of a person, which a folder cannot give: where the tool is.
    with open(
        os.path.join(data, "User", "settings.json"), "w", encoding="utf-8"
    ) as file:
        json.dump({"cotl.path": TOOL}, file)
    out, tokens = os.path.join(home, "code-kept"), os.path.join(home, "code-said")
    # The extension, as the README says a person takes it: its folder, copied into
    # the folder where the editor keeps the extensions of a person.
    extensions = os.path.join(home, "code-extensions")
    copied = os.path.join(extensions, "cotl")
    shutil.copytree(VSCODE, copied)
    # The editor takes tests only beside an extension that is being developed: one
    # that has a name and nothing else.
    other = os.path.join(home, "code-other")
    os.mkdir(other)
    with open(os.path.join(other, "package.json"), "w", encoding="utf-8") as file:
        json.dump(
            {
                "name": "other",
                "publisher": "check",
                "version": "0.0.1",
                "engines": {"vscode": "*"},
            },
            file,
        )
    ran = run(
        ["unshare", "--user", "--map-current-user", "--net", "--", code]
        + ["--user-data-dir", data]
        + ["--extensions-dir", extensions]
        + [f"--extensionDevelopmentPath={other}"]
        + [f"--extensionTestsPath={os.path.join(copied, 'inside.js')}"]
        + ["--disable-workspace-trust", "--skip-welcome", "--skip-release-notes"]
        + ["--disable-updates", "--disable-gpu", "--ozone-platform=headless"]
        + [shown(home, "code-shown")],
        env=within(
            empty,
            LANG="en_US.UTF-8",
            XDG_RUNTIME_DIR=os.path.join(empty, "run"),
            COTL_CHECK_OUT=out,
            COTL_CHECK_LIST=listed,
            COTL_CHECK_SAID=tokens,
        ),
        cwd=empty,
    )
    kept("VS Code", out, IN_CODE, failures)
    if ran.returncode != 0 or not os.path.exists(tokens):
        failures.append(f"VS Code ended with the status {ran.returncode}")
        print("cotl.tmLanguage.json in VS Code: FAILED")
        return
    with open(tokens, encoding="utf-8") as file:
        grouped = groups(file.read(), text_of)
    differ = differing(good, said, grouped.__getitem__)
    known = known_to(
        differ,
        {origin for origin, _, _ in good},
        loose & {origin for origin, _ in differ},
        failures,
        " for VS Code",
    )
    print(
        f"cotl.tmLanguage.json, read by VS Code: {HELD} are the reader's in "
        f"{len(good) - len(differ)} of {len(good)} texts; of the others, {known}"
    )


def arguments(words):
    """Read the arguments: the programs of the editors that are named, and folders.

    The programs are `vim`, `emacs` and `code`, each `None` where it is not named, and
    the folders are `folders`.
    """
    parser = argparse.ArgumentParser(
        prog="check.py",
        description=__doc__,
        formatter_class=argparse.RawDescriptionHelpFormatter,
        allow_abbrev=False,
    )
    for option, editor in (
        ("--vim", "Vim"),
        ("--emacs", "Emacs"),
        ("--code", "VS Code"),
    ):
        parser.add_argument(
            option,
            metavar="PROGRAM",
            help=f"the program of {editor}, which the check then starts",
        )
    parser.add_argument(
        "folders",
        nargs="*",
        metavar="FOLDER",
        help="a folder whose files are asked of the reader as well",
    )
    return parser.parse_args(words)


def not_found(asked):
    """Return the programs that this run starts and that are not found.

    They are looked for where the caller's shell looks: tree-sitter, Neovim and Node
    in every run, and with an editor that is named, what that part starts besides.
    """
    names = ["tree-sitter", "nvim", "node", asked.vim, asked.emacs, asked.code]
    if asked.emacs:
        names.append("cc")
    if asked.code:
        names.append("unshare")
    return [name for name in names if name and not shutil.which(name, path=SEARCH)]


def asked_to_end(number, _frame):
    """End the check where a signal asks for it, as a key at its terminal does.

    The program that runs is stopped, and the scratch folder is taken away. The status
    is the one that a shell gives a program that a signal ended.
    """
    sys.exit(128 + number)


def main():
    """Run every part of the check, and print each failure.

    The status is 1 where a part failed, and 0 where everything holds.
    """
    asked = arguments(sys.argv[1:])
    for number in (signal.SIGTERM, signal.SIGHUP):
        signal.signal(number, asked_to_end)
    if not (os.path.exists(READER) and os.path.exists(MAKER) and os.path.exists(TOOL)):
        raise SystemExit(
            "check: build the tool and the examples first: cargo build -p cotl --bin "
            "cotl -p cotl-core --example marks -p cotl-made --example files"
        )
    absent = not_found(asked)
    if absent:
        raise SystemExit(f"check: no such program on the PATH: {', '.join(absent)}")
    failures = []

    with tempfile.TemporaryDirectory() as home:
        # What the reader says of each text.
        folder = os.path.join(home, "texts")
        os.mkdir(folder)
        texts = []
        try:
            for number, (origin, text) in enumerate(
                texts_of(asked.folders, os.path.join(home, "made"))
            ):
                path = os.path.join(folder, f"{number:06}.cotl")
                with open(path, "wb") as file:
                    file.write(text)
                texts.append(Text(origin, path, text))
            said = read(home, [path for _, path, _ in texts])
        except NotEnded as not_ended:
            # Without the texts and what the reader says of them, nothing is checked.
            raise SystemExit(f"check: {not_ended}") from None
        for origin, path, _ in texts:
            if (
                origin.startswith((TEST, "made from"))
                and BROKEN not in origin
                and not said[path].of_grammar
            ):
                failures.append(f"{origin}: this text is not of the grammar")
            if origin.startswith(WRONG) and said[path].of_grammar:
                failures.append(f"{origin}: this text is of the grammar")
        of_grammar = sum(1 for entry in texts if said[entry.path].of_grammar)
        print(f"{len(texts)} texts, {of_grammar} of them of the grammar")

        with part("tree-sitter", failures):
            for_tree_sitter(home, folder, texts, said, failures)
        loose = for_textmate(home, texts, said, failures)
        with part("Vim and Neovim", failures):
            for_vim(home, texts, said, failures, asked.vim)
        with part("Neovim with the server", failures):
            for_neovim(home, failures)
        if asked.emacs:
            with part("Emacs", failures):
                for_emacs(home, texts, said, failures, asked.emacs)
        else:
            print("cotl-ts-mode.el: no Emacs is named, and the mode was not run")
        with part("the client of VS Code under Node", failures):
            for_vscode(home, failures)
        if asked.code:
            with part("VS Code", failures):
                for_code(home, texts, said, failures, asked.code, loose)

    for failure in failures:
        print(f"FAILED: {failure}")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
