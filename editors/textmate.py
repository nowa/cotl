"""Reads a text with a grammar of TextMate, as an editor does.

A grammar of TextMate is a list of rules, and each rule holds patterns. An editor
reads a text line by line: where it stands in a line, it asks every rule that may
come there for the first place its pattern is found from there on, and takes the
rule that is found first, and of two found at one place the one that stands first.
A rule with a `begin` opens a part of the text that has rules of its own, until its
`end` is found.

This file reads the part of that format that the grammar of cotl uses:

- `match`, with `name` and `captures`;
- `begin` and `end`, with `name`, `beginCaptures`, `endCaptures` and `patterns`;
- `include` of an entry of the repository;
- an entry of the repository that is a list of `patterns`.

The patterns are read by Oniguruma, the library that the editors read them with,
and it is asked as VS Code asks it: the text as UTF-8, a line at a time with the end
of the line as its last character, and the groups of a pattern kept. So a pattern
that Oniguruma does not read, or reads in a way of its own, is seen here as an
editor sees it. The library is the one on the machine, as `jq` brings it.
"""

import ctypes
import ctypes.util
import json
import re


class Region(ctypes.Structure):
    """Where the groups of a pattern were found: `OnigRegion`, as far as it is read."""

    _fields_ = [
        ("allocated", ctypes.c_int),
        ("num_regs", ctypes.c_int),
        ("beg", ctypes.POINTER(ctypes.c_int)),
        ("end", ctypes.POINTER(ctypes.c_int)),
    ]


class Oniguruma:
    """The library, with what VS Code sets when it asks it."""

    # ONIG_OPTION_CAPTURE_GROUP: the groups without a name are kept.
    GROUPS = 256

    def __init__(self):
        """Load the library, and say what its functions take and give."""
        name = ctypes.util.find_library("onig")
        if name is None:
            raise OSError("no library Oniguruma (libonig) on this machine")
        self.lib = lib = ctypes.CDLL(name)
        pointer = ctypes.c_void_p
        lib.onig_new.argtypes = [
            ctypes.POINTER(pointer),
            pointer,
            pointer,
            ctypes.c_uint,
            pointer,
            pointer,
            pointer,
        ]
        lib.onig_search.argtypes = [pointer] * 6 + [ctypes.c_uint]
        lib.onig_region_new.restype = ctypes.POINTER(Region)
        lib.onig_error_code_to_str.argtypes = [pointer, ctypes.c_int, pointer]
        self.utf8 = ctypes.addressof(ctypes.c_char.in_dll(lib, "OnigEncodingUTF8"))
        self.syntax = ctypes.c_void_p.in_dll(lib, "OnigDefaultSyntax").value
        if lib.onig_initialize((pointer * 1)(self.utf8), 1) != 0:
            raise OSError("Oniguruma did not start")
        self.region = lib.onig_region_new()

    def pattern(self, source):
        """Have the library read a pattern, and return it."""
        text = source.encode("utf-8")
        held = ctypes.create_string_buffer(text)
        start = ctypes.addressof(held)
        pattern, wrong = ctypes.c_void_p(), (ctypes.c_void_p * 3)()
        status = self.lib.onig_new(
            ctypes.byref(pattern),
            start,
            start + len(text),
            self.GROUPS,
            self.utf8,
            self.syntax,
            wrong,
        )
        if status != 0:
            said = ctypes.create_string_buffer(256)
            self.lib.onig_error_code_to_str(said, status, ctypes.addressof(wrong))
            raise ValueError(
                f"Oniguruma does not read {source!r}: {said.value.decode()}"
            )
        return pattern

    def search(self, pattern, line, length, start):
        """Find where a pattern stands first in a line from `start` on.

        It returns the bytes of each of its groups, the whole of it first, and (-1, -1)
        for a group that took no part; None where the pattern is not found.
        """
        found = self.lib.onig_search(
            pattern, line, line + length, line + start, line + length, self.region, 0
        )
        if found < -1:
            raise ValueError(f"Oniguruma failed with {found}")
        if found < 0:
            return None
        region = self.region.contents
        return [(region.beg[n], region.end[n]) for n in range(region.num_regs)]


class Rule:
    """A rule that takes a part of a line."""

    def __init__(self, entry, onig):
        """Read a rule from its entry in the file of a grammar."""
        self.name = entry.get("name")
        self.first = onig.pattern(entry.get("match") or entry["begin"])
        self.end = onig.pattern(entry["end"]) if "begin" in entry else None
        self.captures = named(entry.get("captures") or entry.get("beginCaptures"))
        self.end_captures = named(entry.get("endCaptures"))
        self.patterns = entry.get("patterns", [])


def named(captures):
    """Return the groups of some captures with their names, as (group, name)."""
    return [(int(group), entry["name"]) for group, entry in (captures or {}).items()]


def lines(text):
    """Yield the lines of a text as an editor gives them to a grammar.

    Each comes with where it begins, and with one end of a line as its last character.
    """
    at = 0
    for end in re.finditer(rb"\r\n|\r|\n", text):
        yield at, text[at : end.start()] + b"\n"
        at = end.end()
    yield at, text[at:] + b"\n"


class Grammar:
    """A grammar of TextMate, from its file."""

    def __init__(self, path):
        """Read a grammar from its file, and every pattern of it."""
        with open(path, encoding="utf-8") as file:
            self.source = json.load(file)
        self.onig = Oniguruma()
        # The rule that an entry of the file is, and the rules that a list of the
        # file comes to. A list is asked for when a text first comes to it: a rule
        # may hold, some rules further in, the list that it stands in.
        self.rules = {}
        self.lists = {}
        self.every(self.source)
        self.top = self.listed(self.source["patterns"])

    def every(self, part):
        """Read the patterns of every rule of the file.

        So a pattern that Oniguruma does not read is told when the grammar is read.
        """
        if isinstance(part, dict):
            if "match" in part or "begin" in part:
                self.rules[id(part)] = Rule(part, self.onig)
            for inner in part.values():
                self.every(inner)
        elif isinstance(part, list):
            for inner in part:
                self.every(inner)

    def of(self, entry):
        """Return the rules that one entry comes to."""
        if "include" in entry:
            name = entry["include"]
            if not name.startswith("#"):
                raise ValueError(f"an include of {name}, which is not read here")
            return self.of(self.source["repository"][name[1:]])
        if "match" in entry or "begin" in entry:
            return [self.rules[id(entry)]]
        return self.listed(entry["patterns"])

    def listed(self, patterns):
        """Return the rules that a list comes to, in its order."""
        if id(patterns) not in self.lists:
            self.lists[id(patterns)] = found = []
            for entry in patterns:
                found.extend(self.of(entry))
        return self.lists[id(patterns)]

    def scopes(self, text):
        """Return the parts of a text that a rule gives a name.

        Each is (start, end, name) in bytes. A part that is open at the end of the text
        ends there.
        """
        found = []
        # The rules that are open, each with where its part began.
        open_ = []
        for start, bytes_ in lines(text):
            line = Line(self.onig, start, bytes_)
            at, turns = 0, 0
            while True:
                turns += 1
                if turns > 4 * line.length + 64:
                    raise ValueError(f"the grammar does not get past byte {start + at}")
                rules = self.listed(open_[-1][0].patterns) if open_ else self.top
                rule, best = None, None
                if open_:
                    best = line.search(open_[-1][0].end, at)
                for other in rules:
                    hit = line.search(other.first, at)
                    if hit is not None and (best is None or hit[0][0] < best[0][0]):
                        rule, best = other, hit
                if best is None:
                    break
                whole = (start + best[0][0], start + best[0][1])
                if rule is None:
                    rule, began = open_.pop()
                    found.extend(line.named(rule.end_captures, best))
                    if rule.name:
                        found.append((began, whole[1], rule.name))
                elif rule.end is None:
                    if whole[0] == whole[1]:
                        raise ValueError(f"a rule takes nothing at byte {start + at}")
                    if rule.name:
                        found.append((*whole, rule.name))
                    found.extend(line.named(rule.captures, best))
                else:
                    found.extend(line.named(rule.captures, best))
                    open_.append((rule, whole[0]))
                at = best[0][1]
        for rule, began in open_:
            if rule.name:
                found.append((began, len(text), rule.name))
        return found


class Line:
    """A line that the patterns are asked of, with where it begins in its text."""

    def __init__(self, onig, start, line):
        """Keep a line for the library, with where it begins in its text."""
        self.onig, self.start, self.length = onig, start, len(line)
        self.held = ctypes.create_string_buffer(line)
        # What each pattern gave on this line, and from where it was asked.
        self.asked = {}

    def search(self, pattern, at):
        """Find where a pattern stands first from `at` on."""
        before = self.asked.get(pattern.value)
        # What was found at or after here is still the first from here on, and what
        # was not found is not found further on.
        if before is None or (before[1] is not None and before[1][0][0] < at):
            hit = self.onig.search(
                pattern, ctypes.addressof(self.held), self.length, at
            )
            before = self.asked[pattern.value] = (at, hit)
        return before[1]

    def named(self, captures, hit):
        """Return the named groups of what was found, as parts of the text."""
        return [
            (self.start + hit[group][0], self.start + hit[group][1], name)
            for group, name in captures
            if group < len(hit) and hit[group][0] < hit[group][1]
        ]
