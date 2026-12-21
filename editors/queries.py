"""Makes the copies of the queries that two editors read in names of their own.

    python3 editors/queries.py [--write]

`tree-sitter-cotl/queries/highlights.scm` is written once, in the names of captures
that Neovim documents. Zed reads the same names but three, and Emacs reads the names
of its faces. So that a change of the query is made in one place, the copies are
made from it by this file:

- `zed/languages/cotl/highlights.scm`, the query with the captures that Zed names
  otherwise put in Zed's way, and `injections.scm` beside it, which Zed reads as it
  is written;
- the list `cotl-ts-mode--queries` in `emacs/cotl-ts-mode.el`, the patterns of the
  query in their order, each with the face of its capture and with the feature that
  Emacs turns on and off by its levels.

Without `--write` it says whether the copies in the repository are the ones that it
makes, and its status is 1 where one is not. `check.py` asks the same.
"""

import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
SOURCE = os.path.join(HERE, "tree-sitter-cotl", "queries", "highlights.scm")
INJECTIONS = os.path.join(HERE, "tree-sitter-cotl", "queries", "injections.scm")
ZED = os.path.join(HERE, "zed", "languages", "cotl", "highlights.scm")
ZED_INJECTIONS = os.path.join(HERE, "zed", "languages", "cotl", "injections.scm")
EMACS = os.path.join(HERE, "emacs", "cotl-ts-mode.el")

# A piece of a query: a comment, a text in quotes, a capture, a bracket, or the rest.
PIECE = re.compile(
    r"""(?P<comment>;[^\n]*)
      | (?P<text>"(?:[^"\\\n]|\\.)*")
      | (?P<capture>@[A-Za-z0-9_.\-]+)
      | (?P<open>[(\[])
      | (?P<close>[)\]])
      | (?P<space>\s+)
      | (?P<rest>[^;"@()\[\]\s]+)""",
    re.VERBOSE,
)

# What Zed names otherwise. The names with a dot that its themes do not have are read
# as the name before the dot, so `keyword.repeat` is `keyword` for it. Of two
# captures of one node Zed takes the right one where the theme has it, and else the
# left one. A capture that is given nothing here stays as it is, and one that is
# given an empty text is left out.
FOR_ZED = {
    "spell": "",
    "module": "@variable @namespace",
    "string.regexp": "@string.regex",
}

# The face of each capture for Emacs, and the feature that its pattern belongs to.
FOR_EMACS = {
    "comment": ("font-lock-comment-face", "comment"),
    "spell": None,
    "variable": ("font-lock-variable-use-face", "variable"),
    "variable.parameter": ("font-lock-variable-name-face", "variable"),
    "module": ("font-lock-constant-face", "constant"),
    "function": ("font-lock-function-name-face", "definition"),
    "function.call": ("font-lock-function-call-face", "function"),
    "property": ("font-lock-property-use-face", "property"),
    "label": ("font-lock-constant-face", "constant"),
    "type.builtin": ("font-lock-type-face", "type"),
    "string": ("font-lock-string-face", "string"),
    "string.escape": ("font-lock-escape-face", "escape-sequence"),
    "string.regexp": ("font-lock-regexp-face", "string"),
    "punctuation.special": ("font-lock-misc-punctuation-face", "string-interpolation"),
    "number": ("font-lock-number-face", "number"),
    "boolean": ("font-lock-constant-face", "constant"),
    "constant.builtin": ("font-lock-constant-face", "constant"),
    "keyword": ("font-lock-keyword-face", "keyword"),
    "keyword.function": ("font-lock-keyword-face", "keyword"),
    "keyword.import": ("font-lock-keyword-face", "keyword"),
    "keyword.conditional": ("font-lock-keyword-face", "keyword"),
    "keyword.repeat": ("font-lock-keyword-face", "keyword"),
    "keyword.return": ("font-lock-keyword-face", "keyword"),
    "keyword.exception": ("font-lock-keyword-face", "keyword"),
    "keyword.operator": ("font-lock-keyword-face", "keyword"),
    "operator": ("font-lock-operator-face", "operator"),
    "punctuation.bracket": ("font-lock-bracket-face", "bracket"),
    "punctuation.delimiter": ("font-lock-delimiter-face", "delimiter"),
}

# The patterns that Emacs is given a function for in the place of a face. A text
# with values is one node, and the values stand inside it: the function of the mode
# gives the face to the node but for its values, which else have the colour of the
# text wherever the level of Emacs leaves the features of a value off.
BY_FUNCTION = {
    "(text_with_values) @font-lock-string-face": (
        "(text_with_values) @cotl-ts-mode--text-with-values"
    ),
}

# The features of Emacs by the level that turns them on, as its manual orders them.
LEVELS = [
    ["comment", "definition"],
    ["keyword", "string", "type"],
    ["constant", "escape-sequence", "number", "string-interpolation"],
    ["bracket", "delimiter", "function", "operator", "property", "variable"],
]

BEGIN = ";; The patterns: made by editors/queries.py from highlights.scm.\n"
END = ";; The end of what is made.\n"


def pieces(query):
    """The pieces of a query, each with its kind."""
    at, found = 0, []
    while at < len(query):
        match = PIECE.match(query, at)
        if not match:
            raise ValueError(f"highlights.scm: not read at byte {at}")
        found.append((match.lastgroup, match.group()))
        at = match.end()
    return found


def for_zed(query, name="highlights.scm"):
    """The query with the captures that Zed names otherwise."""
    head = (
        f"; Made by editors/queries.py from tree-sitter-cotl/queries/{name}, in\n"
        "; the names of captures that Zed reads. Change that file, and not this.\n\n"
    )
    out = [head]
    found = pieces(query)
    # The comment at the head of the query says whose names it has, and is left out.
    while found and found[0][0] in ("comment", "space"):
        found.pop(0)
    for kind, text in found:
        if kind == "capture" and text[1:] in FOR_ZED:
            text = FOR_ZED[text[1:]]
            if not text and out[-1].isspace():
                out.pop()
        out.append(text)
    return "".join(out)


def patterns(query):
    """The patterns of a query, in their order: each as its pieces without comments,
    from the first piece outside every bracket to the last capture after it."""
    found, now, depth = [], [], 0
    for kind, text in pieces(query):
        if kind == "comment":
            continue
        closed = bool(now) and depth == 0 and any(k == "capture" for k, _ in now)
        if closed and kind in ("open", "text", "rest"):
            found.append(now)
            now = []
        if kind == "space" and not now:
            continue
        if kind == "open":
            depth += 1
        elif kind == "close":
            depth -= 1
        now.append((kind, text))
    if now:
        found.append(now)
    return found


def for_emacs(query):
    """The pairs of a feature and a query for Emacs: the patterns in their order, the
    neighbours of one feature together."""
    pairs, functions = [], set()
    for pattern in patterns(query):
        features, out = set(), []
        for kind, text in pattern:
            if kind == "capture":
                given = FOR_EMACS[text[1:]]
                if given is None:
                    while out and out[-1].isspace():
                        out.pop()
                    continue
                text = "@" + given[0]
                features.add(given[1])
            elif kind == "space":
                text = " "
            out.append(text)
        if len(features) != 1:
            raise ValueError(f"highlights.scm: a pattern of {len(features)} features")
        feature = features.pop()
        text = re.sub(r"(?<=[(\[]) | (?=[)\]])", "", "".join(out).strip())
        if text in BY_FUNCTION:
            text = BY_FUNCTION[text]
            functions.add(text)
        if pairs and pairs[-1][0] == feature:
            pairs[-1] = (feature, pairs[-1][1] + "\n" + text)
        else:
            pairs.append((feature, text))
    known = {feature for level in LEVELS for feature in level}
    used = {feature for feature, _ in pairs}
    if used != known:
        raise ValueError(f"the features and the levels differ: {sorted(used ^ known)}")
    if functions != set(BY_FUNCTION.values()):
        raise ValueError("a pattern of BY_FUNCTION is not in highlights.scm")
    return pairs


def lisp(text):
    return '"' + text.replace("\\", "\\\\").replace('"', '\\"') + '"'


def block(query):
    """What stands in the mode of Emacs between BEGIN and END."""
    out = [BEGIN, "(defconst cotl-ts-mode--queries\n  '("]
    out.append(
        "\n    ".join(
            f"({feature} . {lisp(text)})" for feature, text in for_emacs(query)
        )
    )
    out.append(
        ')\n  "The patterns of the highlighting, each with its feature, in their order.")\n\n'
    )
    out.append("(defconst cotl-ts-mode--levels\n  '(")
    out.append("\n    ".join("(" + " ".join(level) + ")" for level in LEVELS))
    out.append(
        ')\n  "The features of the highlighting, by the level that turns them on.")\n'
    )
    out.append(END)
    return "".join(out)


def with_block(mode, made):
    """The text of the mode with the block that is made in its place."""
    begin, end = mode.find(BEGIN), mode.find(END)
    if begin < 0 or end < begin:
        raise ValueError(
            "cotl-ts-mode.el: the two lines around what is made are not there"
        )
    return mode[:begin] + made + mode[end + len(END) :]


def stale():
    """The copies that are not what this file makes, each as its path and the text
    that it is to have."""
    with open(SOURCE, encoding="utf-8") as file:
        query = file.read()
    with open(INJECTIONS, encoding="utf-8") as file:
        injections = file.read()
    with open(EMACS, encoding="utf-8") as file:
        mode = file.read()
    wanted = [
        (ZED, for_zed(query)),
        (ZED_INJECTIONS, for_zed(injections, "injections.scm")),
        (EMACS, with_block(mode, block(query))),
    ]
    found = []
    for path, text in wanted:
        try:
            with open(path, encoding="utf-8") as file:
                same = file.read() == text
        except FileNotFoundError:
            same = False
        if not same:
            found.append((path, text))
    return found


def main():
    found = stale()
    for path, text in found:
        if "--write" in sys.argv[1:]:
            with open(path, "w", encoding="utf-8") as file:
                file.write(text)
            print(f"written: {os.path.relpath(path, HERE)}")
        else:
            print(f"not what queries.py makes: {os.path.relpath(path, HERE)}")
    return 1 if found and "--write" not in sys.argv[1:] else 0


if __name__ == "__main__":
    sys.exit(main())
