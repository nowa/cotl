"""Makes `globs.txt`: a tree of files, and patterns with what Python's `glob` finds.

`file.glob` of `cotl run` goes through each folder once, with every part of the
pattern that its names are tried at. Python's `glob` goes through a pattern part by
part, and through a folder once for each way of reaching it. Where both read a
pattern the same way they must find the same paths, and this file is that
comparison: the test `what_another_walk_of_a_pattern_finds` of `run.rs` reads it.

Left out is what the two read differently by design: `**` at the end of a pattern,
where Python also gives the folder itself, and links, which Python's `**` follows.

    python3 cli/tests/globs.py > cli/tests/globs.txt
"""

import glob
import os
import random
import tempfile

random.seed(20261201)

NAMES = ["a", "b", "ab", "a.txt", "b.txt", ".h", ".hid", "c", "x1", "x2"]
PARTS = [
    "*", "**", "**", "a", "b", "ab", "c", "?", "??", "*.txt", "a*", "*b", ".h*", ".*",
    "x?", "..", ".", "a.txt", "*a*",
]  # fmt: skip


def tree():
    """Make the folders and the files below the folder that the program is in."""
    folders = [""]
    files = []
    for _ in range(160):
        parent = random.choice(folders)
        path = os.path.join(parent, random.choice(NAMES))
        if parent.count("/") < 5 and not os.path.lexists(path):
            os.makedirs(path)
            folders.append(path)
    for _ in range(320):
        path = os.path.join(random.choice(folders), random.choice(NAMES))
        if not os.path.lexists(path):
            open(path, "w").close()
            files.append(path)
    return folders[1:], files


def stays(parts):
    """Tell whether a pattern stays in the tree.

    `..` only goes back out of a folder that a part before it went into. `**` may be
    no folder, and `.` is none.
    """
    depth = 0
    for part in parts:
        if part == "..":
            depth -= 1
        elif part not in (".", "**"):
            depth += 1
        if depth < 0:
            return False
    return True


def patterns(count):
    """Make `count` patterns, each once, that stay in the tree and end with no `**`."""
    made = []
    while len(made) < count:
        parts = [random.choice(PARTS) for _ in range(random.randint(1, 5))]
        pattern = "/".join(parts)
        if parts[-1] != "**" and stays(parts) and pattern not in made:
            made.append(pattern)
    return made


def main():
    """Print the tree, and each pattern with the paths that Python's `glob` finds."""
    with tempfile.TemporaryDirectory() as root:
        os.chdir(root)
        folders, files = tree()
        print("# Made by globs.py: a tree, and what Python's glob finds in it.")
        for folder in folders:
            print(f"folder {folder}")
        for file in files:
            print(f"file {file}")
        for pattern in patterns(2000):
            print(f"pattern {pattern}")
            # Python finds a path once for each way of reaching it.
            for path in sorted(set(glob.glob(pattern, recursive=True))):
                print(f" {path}")
        os.chdir("/")


if __name__ == "__main__":
    main()
