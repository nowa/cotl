"""Writes the extension of Zed as Zed takes one that is being worked on.

    python3 editors/zed/dev.py FOLDER

Zed takes the grammar of an extension from a Git repository, at a commit: its
`extension.toml` names both. The repository of the tool is no place that a reader of
this file has, so the `extension.toml` beside this file names none, and this writes
the extension into FOLDER with the checkout that it is run from as the repository,
at the commit that the checkout is at. In Zed, "zed: install dev extension" then
takes FOLDER. Zed compiles the grammar and the code of the extension itself.

The grammar is taken from the commit, and not from the files as they lie: where
they differ, this says so and writes nothing.
"""

import os
import shutil
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
GRAMMAR = "editors/tree-sitter-cotl"
PARTS = ["extension.toml", "Cargo.toml", "src", "languages"]


def git(*words):
    return subprocess.run(
        ["git", "-C", HERE, *words], check=False, capture_output=True, text=True
    )


def main():
    if len(sys.argv) != 2:
        print(__doc__.strip(), file=sys.stderr)
        return 2
    folder = os.path.abspath(sys.argv[1])
    if os.path.exists(folder) and os.listdir(folder):
        print(f"dev.py: {folder} holds something already", file=sys.stderr)
        return 1
    top = git("rev-parse", "--show-toplevel")
    commit = git("rev-parse", "HEAD")
    if top.returncode != 0 or commit.returncode != 0:
        print("dev.py: this folder is in no checkout of Git", file=sys.stderr)
        return 1
    top, commit = top.stdout.strip(), commit.stdout.strip()
    changed = git("status", "--porcelain", "--", os.path.join(top, GRAMMAR))
    if changed.returncode != 0 or changed.stdout.strip():
        print(
            f"dev.py: {GRAMMAR} is not as its commit has it; Zed would take the commit",
            file=sys.stderr,
        )
        return 1
    os.makedirs(folder, exist_ok=True)
    for part in PARTS:
        source, target = os.path.join(HERE, part), os.path.join(folder, part)
        if os.path.isdir(source):
            shutil.copytree(source, target)
        else:
            shutil.copy(source, target)
    with open(os.path.join(folder, "extension.toml"), "a", encoding="utf-8") as file:
        file.write(
            "\n[grammars.cotl]\n"
            f'repository = "file://{top}"\n'
            f'rev = "{commit}"\n'
            f'path = "{GRAMMAR}"\n'
        )
    print(f"written: {folder}, with the grammar of {commit[:12]}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
