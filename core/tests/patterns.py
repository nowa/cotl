"""Makes `patterns.jsonl`: patterns and texts with what Python's `re` finds in them.

The matcher of cotl goes through a text once and tries nothing again. Python's goes
back and tries again. Where both read a pattern the same way they must find the same
match with the same groups, and this file is that comparison: the test
`what_another_matcher_finds` of `src/pattern.rs` reads it.

Left out is what the two families read differently by design: a repetition of
something that may match nothing, `$`, which Python also takes before a last line end,
and what Python writes otherwise or does not have.

    python3 core/tests/patterns.py > core/tests/patterns.jsonl
"""

import json
import random
import re

random.seed(20261130)

LETTERS = "abc"


def atom(depth):
    """Make one atom of a pattern, and tell whether it may match nothing.

    An atom is a character, a class, an anchor or a group. Groups lie in one another
    three deep at the most.
    """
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
    """Make an atom, repeated or not, and tell whether it may match nothing.

    An atom that may match nothing is not repeated.
    """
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
    """Make pieces one after another, and tell whether they may match nothing."""
    pieces = [piece(depth) for _ in range(random.choice([1, 1, 2, 2, 3, 4]))]
    return "".join(text for text, _ in pieces), all(empty for _, empty in pieces)


def alternatives(depth):
    """Make sequences as alternatives, and tell whether one may match nothing."""
    parts = [sequence(depth) for _ in range(random.choice([1, 1, 1, 2, 2, 3]))]
    return "|".join(text for text, _ in parts), any(empty for _, empty in parts)


def text():
    """Make a text of eleven characters at the most to look for a pattern in."""
    letters = "aabbc1 A\n"
    return "".join(random.choice(letters) for _ in range(random.randrange(0, 12)))


def main():
    """Print 3000 cases as lines of JSON: a pattern, a text and what `re` finds."""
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


if __name__ == "__main__":
    main()
