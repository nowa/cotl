"""Makes `patterns.jsonl`: patterns and texts with what Python's `re` finds in them.

The matcher of cotl goes through a text once and tries nothing again. Python's goes
back and tries again. Where both read a pattern the same way they must find the same
match with the same groups, and this file is that comparison: the test
`what_another_matcher_finds` of `src/pattern.rs` reads it.

Left out is what the two families read differently by design: a repetition of
something that may match nothing, `$`, which Python also takes before a last line end,
and what Python writes otherwise or does not have.

    python3 cotl/core/tests/patterns.py > cotl/core/tests/patterns.jsonl
"""

import json
import random
import re

random.seed(20261130)

LETTERS = "abc"


def atom(depth):
    """A thing that takes one character or more, and whether it may match nothing."""
    choice = random.random()
    if choice < 0.40:
        return random.choice(LETTERS), False
    if choice < 0.50:
        return ".", False
    if choice < 0.60:
        return random.choice(
            ["[ab]", "[^a]", "[b-c]", r"\w", r"\d", r"\s", r"[^\s]", r"[\dab]"]
        ), False
    if choice < 0.66:
        return random.choice(["^", r"\b", r"\B", r"\A"]), True
    if depth >= 3:
        return random.choice(LETTERS), False
    inner, empty = alternatives(depth + 1)
    opening = random.choice(["(", "(", "(?:", "(?i:", "(?s:"])
    return f"{opening}{inner})", empty


def piece(depth):
    text, empty = atom(depth)
    choice = random.random()
    if empty or choice < 0.55:
        return text, empty
    repeat = random.choice(
        ["*", "+", "?", "*?", "+?", "??", "{2}", "{1,2}", "{0,2}", "{1,}", "{2,3}?"]
    )
    least = repeat.startswith(("*", "?", "{0"))
    return text + repeat, least


def sequence(depth):
    pieces = [piece(depth) for _ in range(random.choice([1, 1, 2, 2, 3, 4]))]
    return "".join(text for text, _ in pieces), all(empty for _, empty in pieces)


def alternatives(depth):
    parts = [sequence(depth) for _ in range(random.choice([1, 1, 1, 2, 2, 3]))]
    return "|".join(text for text, _ in parts), any(empty for _, empty in parts)


def text():
    letters = "aabbc1 A\n"
    return "".join(random.choice(letters) for _ in range(random.randrange(0, 12)))


seen = set()
while len(seen) < 3000:
    pattern, empty = alternatives(0)
    if random.random() < 0.1:
        pattern = "(?i)" + pattern
    subject = text()
    if (pattern, subject) in seen:
        continue
    seen.add((pattern, subject))
    compiled = re.compile(pattern)
    found = compiled.search(subject)
    case = {"pattern": pattern, "text": subject, "first": None}
    if found:
        spans = [found.span()] + [
            found.span(number) for number in range(1, compiled.groups + 1)
        ]
        case["first"] = [None if span == (-1, -1) else list(span) for span in spans]
    # Every match, where no match is empty: the two families step past an empty one
    # in two ways.
    if not empty:
        case["all"] = [list(each.span()) for each in compiled.finditer(subject)]
    print(json.dumps(case))
