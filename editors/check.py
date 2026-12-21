"""Holds the grammars for editors to the reader of the language, and what each
editor is given to what it is made from.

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
- every text that is of the grammar is parsed with no error;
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
  as the file is, after every line of it has lost its indentation; and Eglot starts
  the server of the tool, shows its findings, has its hover and its completions,
  and puts in a fix, after which no finding is left;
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

They run with a scratch folder as their home, and nothing is left behind. The status
is 0 when everything holds.
"""

import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import tomllib

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(HERE)
GRAMMAR = os.path.join(HERE, "tree-sitter-cotl")
VSCODE = os.path.join(HERE, "vscode")
ZED = os.path.join(HERE, "zed")
VIM = os.path.join(HERE, "vim")
READER = os.path.join(REPO, "target/debug/examples/marks")
MAKER = os.path.join(REPO, "target/debug/examples/files")
TOOL = os.path.join(REPO, "target/debug/cotl")

sys.path.insert(0, HERE)
import textmate

# How many files of each kind are made from the grammar.
MADE = 500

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

# What is held to the reader, and the marks of the reader that say each.
KINDS = {"Word": "words", "Type": "types", "Comment": "comments", "Pattern": "patterns"}

HELD = "the words, the types, the comments and the patterns"

# The captures of highlights.scm that say each.
CAPTURES = [
    (re.compile(r"^(keyword(\..*)?|boolean|constant\.builtin)$"), "words"),
    (re.compile(r"^type\.builtin$"), "types"),
    (re.compile(r"^comment$"), "comments"),
    (re.compile(r"^string\.regexp$"), "patterns"),
]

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
    (re.compile(r"^support\.type\."), "types"),
    (re.compile(r"^comment\."), "comments"),
    (re.compile(r"^string\.regexp\."), "patterns"),
]

# The groups of the syntax of Vim that say each. `cotlOperator` is the marks of
# operations, and is no word.
GROUPS = [
    (
        re.compile(
            r"^cotl(Keyword|Control|OperatorWord|Constant|ItemWord|PlaceWord|Step"
            r"|WaitUntil|Until|RetryWait|UpTo|To|ElsePass|Pass|Each|EachLine|Given|Mode"
            r"|ModeWord|Time)$"
        ),
        "words",
    ),
    (re.compile(r"^cotlType$"), "types"),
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
    "completion: error print",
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
    "eglot: cotl lsp",
    "eglot: connected",
    "diagnostic: eglot-error at 24: cotl [syntax]: `&&` is `and`",
    "hover: action out.print text [end=]",
    "completion: error print",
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
}

# How many times over a text is read once more with ends of lines taken out of it.
ROUNDS = 8

# What a text of the tests is cut into, for an end of a line between two pieces of
# one of its lines: a text in quotes, a comment, a word with its dots, white space,
# the end of a line, and any other character.
PIECE = re.compile(
    r"""(?:re|f)?"(?:\\.|[^"\\\n])*"?|(?:re)?'[^'\n]*'?|\#[^\n]*|[A-Za-z0-9_.]+|[ \t]+|\n|.""",
    re.DOTALL,
)

# What is put between two pieces: the end of a line alone, after a space, after a
# comment, two of them, and with a carriage return.
ENDS = ("\n", " \n", " # c\n", "\n\n", "\r\n")

# How such a text is named after the text that it is made of.
BROKEN = ", with the end of a line after "


def broken(text):
    """A text once more for each place between two pieces of one of its lines and for
    each of `ENDS`, with that end of a line there in place of the white space, as
    (the place, the end, the new text)."""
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
    """Whether a text is one in which a grammar that reads a line at a time may differ
    from the reader where the end of a line means nothing: a file of a folder that
    the command line names, which is told by its whole path, and a text of the tests
    with an end of a line put into it."""
    return os.path.isabs(origin) or BROKEN in origin


def texts_of(folders, made):
    """Every text the check has, as (where it is from, its bytes), each once. `made`
    is the folder that the files made from the grammar are written into."""
    found = []
    listed = subprocess.run(
        ["git", "-C", REPO, "ls-files", "-co", "--exclude-standard", "*.cotl"],
        capture_output=True,
        text=True,
        check=True,
    ).stdout.split("\n")
    for path in filter(None, listed):
        with open(os.path.join(REPO, path), "rb") as file:
            found.append((path, file.read()))
    for page in PAGES:
        block, number = None, 0
        with open(os.path.join(REPO, page), encoding="utf-8") as file:
            for line in file:
                if block is None:
                    if re.match(r"^```(cotl|text)\b", line):
                        block = []
                elif line.rstrip("\n") == "```":
                    number += 1
                    found.append((f"{page} block {number}", "".join(block).encode()))
                    block = None
                else:
                    block.append(line)
    corpus = os.path.join(GRAMMAR, "test/corpus")
    for name in sorted(os.listdir(corpus)):
        with open(os.path.join(corpus, name), "rb") as file:
            parts = re.split(rb"(?m)^=+\r?\n(.*)\r?\n=+\r?\n", file.read())
        for title, rest in zip(parts[1::2], parts[2::2]):
            text = rest[: rest.rindex(b"\n---\n") + 1].strip(b"\n") + b"\n"
            found.append((f"{TEST}{name}: {title.decode()}", text))
    # Each of these once more as an editor of another system writes it: with a
    # carriage return before each line feed.
    for origin, text in list(found):
        if origin not in APART and b"\n" in text:
            both = text.replace(b"\r\n", b"\n").replace(b"\n", b"\r\n")
            found.append(
                (f"{origin}, with a carriage return before each line feed", both)
            )
    # Each text of the tests once more with the end of a line where a line of it
    # could go on: the reader goes on to the next line where an item, a step or a
    # value is not yet complete, and the grammars are held to it there.
    for origin, text in list(found):
        if origin.startswith(TEST) and origin not in APART and BROKEN not in origin:
            if origin.endswith("before each line feed"):
                continue
            for at, end, new in broken(text.decode()):
                found.append(
                    (f"{origin}{BROKEN}{at} of its pieces: {end!r}", new.encode())
                )
    os.mkdir(made)
    subprocess.run([MAKER, str(MADE), made], check=True, env={"PATH": "/usr/bin:/bin"})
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
                    found.append((origin, file.read()))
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
    return {kind: set() for kind in KINDS.values()}


def by_kind(marks):
    """The parts that are held to the reader among the marks of a text, by their
    kinds."""
    parts = nothing()
    for start, end, what in marks:
        if what in KINDS:
            parts[KINDS[what]].add((start, end))
    return parts


def read(home, paths):
    """What the reader says of each file: whether it is of the grammar, and the bytes
    of each part that is held to it, by its kind."""
    return {
        path: (verdict, by_kind(marks))
        for path, (verdict, marks) in marked(home, paths).items()
    }


def marked(home, paths):
    """What the reader says of each file: whether it is of the grammar, and each of
    its marks in the order of the text, as (start, end, what) in bytes."""
    ran = subprocess.run(
        [READER],
        check=False,
        input="".join(path + "\n" for path in paths),
        capture_output=True,
        text=True,
        env={"HOME": home, "PATH": "/usr/bin:/bin"},
        cwd=home,
    )
    if ran.returncode != 0:
        raise SystemExit(f"check: the reader failed:\n{ran.stderr[-2000:]}")
    said, path = {}, None
    for line in ran.stdout.split("\n"):
        if line.startswith("  "):
            start, end, what = line.split()
            said[path][1].append((int(start), int(end), what))
        elif line:
            path, _, verdict = line.rpartition(": ")
            said[path] = (verdict == "of the grammar", [])
    return said


def kind_of(name, names):
    for pattern, kind in names:
        if pattern.match(name):
            return kind
    return None


def differing(texts, said, found, failures):
    """How many of the texts have parts that are not the reader's, with a line for
    each of the first twenty. `found` gives the parts of a text by its path."""
    differ = []
    for origin, path, text in texts:
        lines = []
        for kind, ours in said[path][1].items():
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
    for _, lines in differ[:20]:
        failures.extend(lines)
    if len(differ) > 20:
        failures.append(f"… and {len(differ) - 20} more texts in which they differ")


def gaps(text, marks):
    """The ends of lines of a text, each with what stands around it and says
    nothing: the white space and the comments between the last character of a line
    and the first one after it, as (start, end) in bytes."""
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
    """The marks of a text in their order, each as what it is and its bytes, but for
    the comments that stand in one of the gaps `without`."""
    return [
        (what, text[start:end])
        for start, end, what in marks
        if not (
            what == "Comment"
            and any(first <= start and end <= last for first, last in without)
        )
    ]


def lines_apart(home, name, texts, found, parts_of):
    """Of texts in which a grammar that reads a line at a time differs from the
    reader, those in which it differs only where the end of a line means nothing: the
    places they are from.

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
    text)."""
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
        origin: (text, first[path][1], found(path)) for origin, path, text in texts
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
                if answers[spaced][0]
                and not answers[ended][0]
                and sequence(without(text, gap), answers[spaced][1])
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
    """Tells the texts that differ and that neither `APART` names nor `loose` holds,
    and those that `APART` names and that do not differ. It gives the words for how
    many of the texts that differ are known to."""
    known = [origin for origin, _ in differ if origin in APART]
    tell(
        [entry for entry in differ if entry[0] not in APART and entry[0] not in loose],
        failures,
    )
    for origin in sorted(APART & origins - set(known)):
        failures.append(f"{origin}: is named in APART, and does not differ{by}")
    return (
        f"APART names {len(known)}, and {len(loose)} differ only where the end of a "
        f"line means nothing"
    )


def tree_sitter(home, *words):
    return subprocess.run(
        ["tree-sitter", *words],
        check=False,
        cwd=GRAMMAR,
        capture_output=True,
        text=True,
        env={"HOME": home, "PATH": "/usr/bin:/bin"},
    )


def for_tree_sitter(home, folder, texts, said, failures):
    """The grammar of tree-sitter: its parser, its tests, and every text."""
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

    ran = tree_sitter(home, "test")
    if ran.returncode != 0:
        failures.append("the tests of test/corpus fail:\n" + ran.stdout[-2000:])
        print("tree-sitter test: FAILED")
    else:
        print(f"tree-sitter test: {len(re.findall('✓', ran.stdout))} tests pass")

    good = [entry for entry in texts if said[entry[1]][0]]
    zero = sum(1 for _, _, text in good if b"\0" in text)
    if zero:
        print(
            f"{zero} of the texts of the grammar hold U+0000 and are not asked of tree-sitter"
        )
    good = [entry for entry in good if b"\0" not in entry[2]]

    # Each text of the grammar is parsed with no error.
    paths = os.path.join(home, "paths")
    with open(paths, "w") as file:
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
    taken = sum(1 for _, path, _ in texts if not said[path][0] and path not in wrong)
    print(
        f"tree-sitter parse: {len(good) - len(refused)} of {len(good)} without an error; "
        f"of the {len(texts) - len([e for e in texts if said[e[1]][0]])} texts that are "
        f"not of the grammar it takes {taken}"
    )

    # In those texts the parts are the reader's.
    good = [entry for entry in good if entry[1] not in wrong]
    with open(paths, "w") as file:
        file.write("".join(path + "\n" for _, path, _ in good))
    starts = {
        path: [0] + [end.end() for end in re.finditer(rb"\n", text)]
        for _, path, text in good
    }

    def captures(query):
        """What a query captures in each text: the name, and the bytes."""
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
    captured = {}
    for path, found in ours.items():
        captured[path] = nothing()
        for name, span in found:
            kind = kind_of(name, CAPTURES)
            if kind:
                captured[path][kind].add(span)
    differ = differing(good, said, lambda path: captured[path], failures)
    tell(differ, failures)
    print(
        f"highlights.scm: {HELD} are the reader's in {len(good) - len(differ)} of "
        f"{len(good)} texts"
    )
    for_copies(home, good, ours, captures, failures)


def for_copies(home, good, ours, captures, failures):
    """The copies of the queries that `queries.cotl` makes, and the extension of Zed
    around its copy."""
    queries_script = os.path.join(HERE, "queries.cotl")
    zed_highlights = os.path.join(HERE, "zed", "languages", "cotl", "highlights.scm")
    emacs_el = os.path.join(HERE, "emacs", "cotl-ts-mode.el")

    chk = subprocess.run(
        [TOOL, "run", queries_script],
        check=False,
        capture_output=True,
        text=True,
        cwd=REPO,
    )
    if chk.returncode != 0:
        for line in (chk.stdout + chk.stderr).splitlines():
            if line.strip():
                failures.append(
                    f"{line.strip()} (run: cotl run editors/queries.cotl --write)"
                )

    emacs = os.path.join(home, "emacs.scm")
    gen = subprocess.run(
        [TOOL, "run", queries_script, "--emacs-scm", emacs],
        check=False,
        capture_output=True,
        text=True,
        cwd=REPO,
    )
    if gen.returncode != 0:
        failures.append(f"queries.cotl --emacs-scm failed:\n{gen.stderr}")

    wanted = {
        path: {span for name, span in found if name != "spell"}
        for path, found in ours.items()
    }
    for name, copy in [("Zed", zed_highlights), ("Emacs", emacs)]:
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
            ran = tree_sitter(home, "query", os.path.join(language, name), good[0][1])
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
    with open(emacs_el, encoding="utf-8") as file:
        mode = file.read()
    depth = balance(mode)
    if depth != 0:
        failures.append("cotl-ts-mode.el: its brackets do not balance")
    print(
        "cotl-ts-mode.el: its list of patterns is made by queries.cotl, and its brackets "
        f"{'balance' if depth == 0 else 'do not balance'}"
    )


def balance(lisp):
    """How many round brackets of a text of Lisp are left open, outside its texts,
    its comments and its characters; less than nothing where one closes too early."""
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
    """The parts of a text that the grammar of TextMate gives a name that is held to
    the reader, by their kinds."""
    parts = nothing()
    for start, end, name in grammar.scopes(text):
        kind = kind_of(name, SCOPES)
        if kind:
            parts[kind].add((start, end))
    return parts


def for_textmate(home, texts, said, failures):
    """The grammar of TextMate, and the folder that VS Code takes it from. It gives
    the texts in which the grammar differs only where the end of a line means
    nothing."""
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

    good = [entry for entry in texts if said[entry[1]][0]]
    parts = {path: scoped(grammar, text) for _, path, text in good}
    differ = differing(good, said, parts.__getitem__, failures)
    differing_in = {origin for origin, _ in differ}
    loose = lines_apart(
        home,
        "textmate",
        [entry for entry in good if is_loose(entry[0]) and entry[0] in differing_in],
        parts.__getitem__,
        lambda entries: {path: scoped(grammar, text) for path, text in entries},
    )
    known = known_to(differ, {origin for origin, _, _ in good}, loose, failures)
    print(
        f"cotl.tmLanguage.json: {HELD} are the reader's in {len(good) - len(differ)} of "
        f"{len(good)} texts; of the others, {known}"
    )
    return loose


def shown(home, name):
    """A folder with the files that an editor is shown."""
    folder = os.path.join(home, name)
    os.mkdir(folder)
    for file_name, content in SHOWN.items():
        with open(os.path.join(folder, file_name), "w", encoding="utf-8") as file:
            file.write(content)
    return folder


def kept(name, path, wanted, failures):
    """Whether the lines that an editor wrote into a file are the wanted ones, after
    the line of its version. It prints how many are, with the name and the version
    of the editor."""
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
    """The parts that an engine says of each file, by their kinds. Vim and Neovim say
    groups of the syntax, Emacs says faces, and VS Code says names of the grammar of
    TextMate."""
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
    """The syntax of Vim, read by the engine of Neovim, and by Vim where one is
    named, with what that Vim does with a file of cotl."""
    good = [entry for entry in texts if said[entry[1]][0]]
    text_of = {path: text for _, path, text in good}
    listed = os.path.join(home, "vim-paths")
    empty = os.path.join(home, "vim-home")
    os.mkdir(empty)
    env = {"HOME": empty, "PATH": "/usr/bin:/bin"}

    def neovim(paths, listed):
        """What Neovim says of the files of a list, which is written first."""
        with open(listed, "w", encoding="utf-8") as file:
            file.write("".join(path + "\n" for path in paths))
        return subprocess.run(
            ["nvim", "--headless", "-u", "NONE", "-i", "NONE", "-n"]
            + ["--cmd", f"set runtimepath^={VIM}", "-l", os.path.join(HERE, "vim.lua")]
            + [listed],
            check=False,
            capture_output=True,
            text=True,
            env=env,
            cwd=empty,
        )

    def once_more(entries):
        """The parts of files that are written for the check, as Neovim tells them."""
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
            return subprocess.run(
                [vim, "-N", "-u", "NONE", "-i", "NONE", "-n", "--not-a-term"]
                + ["-T", "dumb", "--cmd", f"set runtimepath^={VIM}"]
                + ["--cmd", " | ".join(f"let g:{name} = '{to}'" for name, to in lets)]
                + ["-S", os.path.join(HERE, "vim.vim")],
                check=False,
                stdin=subprocess.DEVNULL,
                capture_output=True,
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
        differ = differing(good, said, grouped.__getitem__, failures)
        if engine == "Neovim":
            differing_in = {origin for origin, _ in differ}
            loose = lines_apart(
                home,
                "vim",
                [
                    entry
                    for entry in good
                    if is_loose(entry[0]) and entry[0] in differing_in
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
    """The lines that the README has for the settings of Neovim: its first block of
    Lua, with the tool of this build as the program."""
    with open(os.path.join(HERE, "README.md"), encoding="utf-8") as file:
        readme = file.read()
    block = readme.split("## Neovim", 1)[1].split("```lua\n", 1)[1].split("```", 1)[0]
    named = "cmd = { 'cotl', 'lsp' }"
    if block.count(named) != 1:
        return None
    return block.replace(named, f"cmd = {{ '{TOOL}', 'lsp' }}")


def for_neovim(home, failures):
    """Neovim with the lines of the README, and what it has from the server."""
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
    try:
        ran = subprocess.run(
            ["nvim", "--headless", "-u", init, "-i", "NONE", "-n"]
            + ["--cmd", f"let g:folder = '{folder}' | let g:kept = '{out}'"]
            + ["-c", "luafile " + os.path.join(HERE, "nvim.lua")],
            check=False,
            stdin=subprocess.DEVNULL,
            capture_output=True,
            text=True,
            env={"HOME": empty, "PATH": "/usr/bin:/bin"},
            cwd=empty,
            timeout=120,
        )
    except subprocess.TimeoutExpired:
        failures.append("Neovim did not end within two minutes")
        return
    kept("Neovim", out, IN_NVIM, failures)
    if ran.returncode != 0:
        failures.append(f"Neovim stopped:\n{ran.stderr[-1000:]}")


def for_emacs(home, texts, said, failures, emacs):
    """The mode of Emacs, in the Emacs that is named."""
    empty = os.path.join(home, "emacs-home")
    parsers = os.path.join(empty, ".emacs.d", "tree-sitter")
    os.makedirs(parsers)
    # The parser, compiled as the README says.
    source = os.path.join(GRAMMAR, "src")
    ran = subprocess.run(
        ["cc", "-shared", "-fPIC", "-O2", "-I", source]
        + [os.path.join(source, "parser.c"), os.path.join(source, "scanner.c")]
        + ["-o", os.path.join(parsers, "libtree-sitter-cotl.so")],
        check=False,
        capture_output=True,
        text=True,
        env={"HOME": empty, "PATH": "/usr/bin:/bin"},
    )
    if ran.returncode != 0:
        failures.append(f"the parser was not compiled for Emacs:\n{ran.stderr[-600:]}")
        print("cotl-ts-mode.el in Emacs: FAILED")
        return

    def asked(function, *words):
        return subprocess.run(
            [
                emacs,
                "--batch",
                "-Q",
                "-l",
                os.path.join(HERE, "emacs", "cotl-ts-mode.el"),
            ]
            + ["-l", os.path.join(HERE, "emacs.el"), "-f", function, *words],
            check=False,
            stdin=subprocess.DEVNULL,
            capture_output=True,
            text=True,
            env={"HOME": empty, "PATH": f"{os.path.dirname(TOOL)}:/usr/bin:/bin"},
            cwd=empty,
        )

    # The texts that tree-sitter is asked: of the grammar, and without U+0000.
    good = [entry for entry in texts if said[entry[1]][0] and b"\0" not in entry[2]]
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
    differ = differing(good, said, grouped.__getitem__, failures)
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
    """The folder of VS Code: what its `package.json` names is there, its publisher is
    an identifier, and the test of its client passes."""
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
    # The test that runs inside the editor is read by Node, so that a fault of its
    # writing is found where no VS Code is named.
    read = subprocess.run(
        ["node", "--check", "inside.js"],
        check=False,
        capture_output=True,
        text=True,
        env={"HOME": home, "PATH": "/usr/bin:/bin", "TMPDIR": home},
        cwd=VSCODE,
    )
    if read.returncode != 0:
        failures.append(f"vscode: Node does not read inside.js:\n{read.stderr[-1500:]}")
    ran = subprocess.run(
        ["node", "test.js", TOOL],
        check=False,
        capture_output=True,
        text=True,
        env={"HOME": home, "PATH": "/usr/bin:/bin", "TMPDIR": home},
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
    """The extension in the VS Code that is named. `loose` is the texts in which the
    grammar of TextMate, read by the check, differs only where the end of a line
    means nothing: the editor reads the same file."""
    good = [entry for entry in texts if said[entry[1]][0]]
    text_of = {path: text for _, path, text in good}
    listed = os.path.join(home, "code-paths")
    with open(listed, "w", encoding="utf-8") as file:
        file.write("".join(path + "\n" for _, path, _ in good))
    empty = os.path.join(home, "code-home")
    data = os.path.join(home, "code-data")
    os.makedirs(os.path.join(data, "User"))
    os.makedirs(os.path.join(empty, "run"), mode=0o700)
    # The setting of a person, which a folder cannot give: where the tool is.
    with open(os.path.join(data, "User", "settings.json"), "w") as file:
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
    ran = subprocess.run(
        ["unshare", "--user", "--map-current-user", "--net", "--", code]
        + ["--user-data-dir", data]
        + ["--extensions-dir", extensions]
        + [f"--extensionDevelopmentPath={other}"]
        + [f"--extensionTestsPath={os.path.join(copied, 'inside.js')}"]
        + ["--disable-workspace-trust", "--skip-welcome", "--skip-release-notes"]
        + ["--disable-updates", "--disable-gpu", "--ozone-platform=headless"]
        + [shown(home, "code-shown")],
        check=False,
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
        env={
            "HOME": empty,
            "PATH": "/usr/bin:/bin",
            "LANG": "en_US.UTF-8",
            "XDG_RUNTIME_DIR": os.path.join(empty, "run"),
            "COTL_CHECK_OUT": out,
            "COTL_CHECK_LIST": listed,
            "COTL_CHECK_SAID": tokens,
        },
        cwd=empty,
    )
    kept("VS Code", out, IN_CODE, failures)
    if ran.returncode != 0 or not os.path.exists(tokens):
        failures.append(f"VS Code ended with the status {ran.returncode}")
        print("cotl.tmLanguage.json in VS Code: FAILED")
        return
    with open(tokens, encoding="utf-8") as file:
        grouped = groups(file.read(), text_of)
    differ = differing(good, said, grouped.__getitem__, failures)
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
    """The programs of the editors that are named, and the folders."""
    programs, folders = {}, []
    words = list(words)
    while words:
        word = words.pop(0)
        if word in ("--vim", "--emacs", "--code"):
            if not words:
                raise SystemExit(f"check: {word} takes the program of the editor")
            programs[word[2:]] = words.pop(0)
        elif word.startswith("--"):
            raise SystemExit(f"check: {word} is not known")
        else:
            folders.append(word)
    return programs, folders


def main():
    programs, folders = arguments(sys.argv[1:])
    if not (os.path.exists(READER) and os.path.exists(MAKER) and os.path.exists(TOOL)):
        raise SystemExit(
            "check: build the tool and the examples first: cargo build -p cotl --bin "
            "cotl -p cotl-core --example marks -p cotl-made --example files"
        )
    failures = []

    with tempfile.TemporaryDirectory() as home:
        # What the reader says of each text.
        folder = os.path.join(home, "texts")
        os.mkdir(folder)
        texts = []
        for number, (origin, text) in enumerate(
            texts_of(folders, os.path.join(home, "made"))
        ):
            path = os.path.join(folder, f"{number:06}.cotl")
            with open(path, "wb") as file:
                file.write(text)
            texts.append((origin, path, text))
        said = read(home, [path for _, path, _ in texts])
        for origin, path, _ in texts:
            if (
                origin.startswith((TEST, "made from"))
                and BROKEN not in origin
                and not said[path][0]
            ):
                failures.append(f"{origin}: this text is not of the grammar")
        print(
            f"{len(texts)} texts, {sum(1 for _, path, _ in texts if said[path][0])} of them "
            f"of the grammar"
        )

        for_tree_sitter(home, folder, texts, said, failures)
        loose = for_textmate(home, texts, said, failures)
        for_vim(home, texts, said, failures, programs.get("vim"))
        for_neovim(home, failures)
        if "emacs" in programs:
            for_emacs(home, texts, said, failures, programs["emacs"])
        else:
            print("cotl-ts-mode.el: no Emacs is named, and the mode was not run")
        for_vscode(home, failures)
        if "code" in programs:
            for_code(home, texts, said, failures, programs["code"], loose)

    for failure in failures:
        print(f"FAILED: {failure}")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
