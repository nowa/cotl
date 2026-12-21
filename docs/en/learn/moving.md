---
title: "Moving from Shell, justfiles, or Python"
linkTitle: "Moving to cotl"
weight: 20
description: "Side-by-side translation guide for rewriting POSIX shell scripts, justfiles, and glue Python scripts for cotl run."
---

Nothing translates a script mechanically: read the old script, write the `cotl` file, check it with `cotl check` and `cotl effects`, dry-run it with `cotl run --dry --assume`, and compare outputs.

## What changes at the root

- **There is no shell.** Every command is a list of texts (`["git", "tag", tag]`), and each element is one exact argument. Nothing is split on spaces, no `*` or `~` is expanded implicitly, and no quoting is needed. Use `file.glob("*.md")` for wildcards and `env("HOME")` for environment variables.
- **A step that fails ends the script.** That is `set -euo pipefail` without bash's silent exceptions, and `check=True` everywhere. Mark expected non-zero statuses explicitly with `else pass`, `else { … }`, or `ok=[0, 1]`.
- **Unknown names and wrong arguments fail before step 1 runs.**
- **Started programs and temp files end with the run.** `proc.start` process groups and `file.temp` paths are cleaned up automatically on exit or `INT`/`TERM`/`HUP` signals—no manual `trap` needed.

## POSIX shell → `cotl run`

| In POSIX shell | In `cotl` |
|---|---|
| `x=$(cmd)` | `proc.read ["cmd"] as x` |
| `cmd \|\| true` | `proc.run ["cmd"] else pass` |
| `if cmd; then …; fi`, `$?` | `proc.run ["cmd"] ok=[0, 1] as done`, then `if done.exit_status == 0 { … }` |
| `cmd1 \| cmd2` | `proc.run ["cmd1"] pipe=[["cmd2"]]` |
| `cmd1 2>&1 \| cmd2` | `proc.run ["cmd1"] pipe=[["cmd2"]] errors="pipe"` |
| `cmd > file`, `cmd >> file` | `proc.run ["cmd"] to=log`, `to=log append=true` |
| `cmd > /dev/null 2>&1` | `proc.run ["cmd"] output="drop" errors="drop"` |
| `trap 'rm -rf "$tmp"' EXIT`, `mktemp -d` | `file.temp dir=true as tmp` (removed automatically); `defer { … }` for custom cleanup |
| `cmd &`, `wait`, `kill` | `proc.start cmd as p`, `proc.wait p`, `proc.stop p` |
| Retry loop with `sleep` | `retry 5 wait 2s` on the call |
| `timeout 30 cmd` | `within=30s` on the call |
| `$1`, `getopts`, `shift` | Typed parameters on `action main(…)` |
| `for f in *.md` | `for f in file.glob("*.md") { … }` |
| `export K=V`, `cd dir`, `umask 077` | Per-call `env={K: V}`, `folder=dir`, `mask="077"` (no hidden global mutation) |
| `xargs -P 4` | `proc.run ["cmd", f] each f in files parallel 4` |
| `sha256sum file` | `file.sha256(path)` |
| `jq -r .name file.json` | `json.parse(file.read(path)).name` |

Example rewrite:

```sh
#!/bin/sh
set -eu
tag=${1:?usage: release.sh TAG}
if [ -n "$(git status --porcelain)" ]; then echo "commit the changes first" >&2; exit 1; fi
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
cargo build --release
for f in target/release/*.so; do cp "$f" "$tmp/"; done
tar -C "$tmp" -czf "release-$tag.tar.gz" .
git tag "$tag" && git push origin "$tag" || echo "the tag was not pushed" >&2
```

```cotl
# Builds the libraries, packs them, and sets the tag.
action main(tag) {
  proc.read ["git", "status", "--porcelain"] as changes
  if changes { fail "commit the changes first" }
  file.temp dir=true as tmp
  proc.run ["cargo", "build", "--release"]
  file.copy f to=path.join(tmp, path.name(f)) each f in file.glob("target/release/*.so")
  proc.run ["tar", "-C", tmp, "-czf", f"release-{tag}.tar.gz", "."]
  proc.run ["git", "tag", tag]
  proc.run ["git", "push", "origin", tag] else {
    out.error "the tag was not pushed"
  }
}
```

## `justfile` → `cotl run`

A `cotl` file without `main` works directly as a command suite: `cotl run tasks.cotl` lists all public actions with their doc comments, and `cotl run tasks.cotl serve --port 9000` runs one. Helper actions prefixed with `_` stay private to the file.

```cotl
let image = "site:latest"

# Builds the container image.
action build() {
  proc.run ["docker", "build", "-t", image, "."]
}

# Builds and serves the container on a port.
action serve(port: int = 8000) {
  build
  proc.run ["docker", "run", "--rm", "-p", f"{port}:80", image]
}
```

## Glue Python → `cotl run`

| In Python | In `cotl` |
|---|---|
| `subprocess.run([…], check=True)`, `check_output([…])` | `proc.run cmd`, `proc.read cmd as out` |
| `argparse.ArgumentParser()` | Parameters of `action main(…)` |
| `try: … except: …` and `finally:` | `else { … }` (with `failed`) and `defer { … }` |
| `sorted(xs, key=lambda x: x.size)` | `sort(xs, by=x => x.size)` |
| `d.get(k, 0)`, `d.items()` | `d[k] ?? 0`, `entries(d)` |
| `for line in open(p):` | `for line in file.lines(p) { … }` |
| `ThreadPoolExecutor(4).map(fn, xs)` | `_work x each x in xs parallel 4 as results` |
| `[f(x) for x in xs if cond]` | `[f(x) for x in xs where cond]` |
| `os.environ.get("K", "d")` | `env("K") ?? "d"` |
| `sys.exit(2)` | `script.fail "why" status=2` |
