---
title: "Moving from Shell, Lua, justfiles or Python"
linkTitle: "Moving to cotl"
weight: 30
description: "Side-by-side translation guide for rewriting POSIX shell scripts, embedded Lua configs and plugins, justfiles, and glue Python scripts in cotl."
---

Nothing translates a script mechanically: read the old script or plugin, write the `cotl` file, check it with `cotl check` and `cotl effects`, dry-run it with `cotl run --dry-run --assume` or `cotl try`, and compare outputs.

## What changes at the root

- **There is no shell and no ambient OS escape.** Every command is a list of texts (`["git", "tag", tag]`), and each element is one exact argument. Nothing is split on spaces, no `*` or `~` is expanded implicitly, and embedded plugins cannot reach `os.execute` unless the host explicitly mounts a process pack.
- **A step that fails ends the run.** That is `set -euo pipefail` without bash's silent exceptions, and `check=True` everywhere. Mark expected non-zero statuses explicitly with `else pass`, `else { … }`, or `ok=[0, 1]`.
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
| `kill "$(cat app.pid)"`, and a wait for its end | `proc.stop_pid int(file.read("app.pid"))` |
| `tail --pid="$(cat app.pid)" -f /dev/null` | `proc.wait_pid int(file.read("app.pid"))` |
| Retry loop with `sleep` | `retry 5 wait 2s` on the call |
| `timeout 30 cmd` | `within=30s` on the call |
| `$1`, `getopts`, `shift` | Typed parameters on `action main(…)` |
| `for f in *.md` | `for f in file.glob("*.md") { … }` |
| `case "$x" in start\|stop) …;; *) …;; esac` | `match x { "start" \| "stop" { … }; else { … } }`; for a pattern, `if x starts "a" { … }` |
| `export K=V`, `cd dir`, `umask 077` | Per-call `env={K: V}`, `folder=dir`, `mask="077"` (no hidden global mutation) |
| `xargs -P 4` | `proc.run ["cmd", f] each f in files parallel 4` |
| `sha256sum file` | `file.sha256(path)` |
| `head -c 8 file`, `tail -c 8 file` | `file.bytes(path, count=8)`, `file.bytes(path, from=-8)` |
| `xxd -p file`, `base64 file`, `base64 -d` | `hex.encode(file.bytes(path))`, `base64.encode(file.bytes(path))`, `base64.decode(t)` |
| `gzip -dc file`, `zstd -dc file` | `gzip.decode(file.bytes(path))`, `zstd.decode(file.bytes(path))` |
| `openssl dgst -sha256 -hmac "$KEY" file` | `hex.encode(file.hmac_sha256(path, key=utf8.encode(secret)))` |
| `jq -r .name file.json` | `json.parse(file.read(path)).name` |
| `cut -d, -f2 file.csv`, `awk -F, …` | `[r[1] for r in csv.rows(file.read(path))]`, which reads quotes as well |
| `cmd < file`, `cmd 2> file` | `from=file`; `errors_to=file` |
| `env -i A=1 cmd` | `env={A: "1"} inherit_env=false` |
| `mkdir -m 700 dir` | `file.mkdir dir mode="700"` |
| `set -x` | `cotl run --trace` |
| `export NAME=value` | A record with a name, given as `env=` to the calls that need it |
| `cd folder` | `folder=` on the calls that need it |
| `cp a dir/`, `mv a dir/` | `file.copy "a" to=path.join(dir, "a")`: `to` is the path itself, and no folder to put it in |
| `while read -r line; do …; done < file` | `for line in file.lines(file) { }`, and `script.lines` for the standard input |
| `cmd \| while read -r line` | `proc.start ["cmd"] output="read" as p`, then `for line in proc.lines(p) { }` |
| `coproc`, `mkfifo` to talk with a program | `proc.start ["cmd"] output="read" input_open=true as p`, then `proc.write` and `proc.lines` |
| `while [ … ]`, `until` | `while VALUE { }`; `retry` and `wait until` where the loop only tries again or waits |
| `source lib.sh`, `. lib.sh` | `use "lib.cotl" as lib` |
| `exit 2` | `script.fail "why" status=2`; a `fail` with a text ends with 1 |
| `exec cmd "$@"` as the last line | `proc.run ["cmd"] + rest else { script.fail status=failed.result.exit_status ?? 1 }`, with `rest: words` as the last parameter. The script stays until the program has ended, and ends with its status, or with 1 where a signal ended it |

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

## Embedded Lua → `cotl` (Levels 1 & 2)

Applications that embed Lua for user configurations, keybinding filters, event callbacks, or third-party plugins inherit two systemic risks: callbacks can spin in unbounded loops that freeze the host UI thread, and `os.execute` / `io.popen` hide arbitrary side effects behind dynamic strings. Mounting `cotl` at **Level 1** (pure predicates, `0` I/O, `~38 ns`) and **Level 2** (only the actions that the host mounts, guaranteed halting, static `cotl effects` manifests) removes both hazards:

| In embedded Lua | In `cotl` (Levels 1 & 2) |
|---|---|
| Hot-path predicate `function(ctx) return … end` | **Level 1** `let` or `fn` expression (`0` I/O, inline `example` tests) |
| Event callback `app.on("line", function(ev) … end)` | **Level 2** `on log when … { … }` (structurally guaranteed to halt) |
| Shell escape `os.execute(…)` / `io.popen(…)` | Explicit host actions declared in a JSON Schema `--pack` (auditable via `cotl effects`) |
| Debounce timer + manual state table | Declarative `held 2m every 15m` and `mode queue 20` on the rule head |
| Module-level mutable variable `local count = 0` | `keep count = 0` and `set count += 1` (persisted across host restarts when `keeps` is enabled) |
| Blocking `sleep` / polling `while` loop | Non-blocking `wait until COND up to 30s` or `retry 3 wait 2s` |

A callback that tells of each error in a log, and the same as a rule of `cotl serve`:

```lua
local failed = 0

app.on("line", function(ev)
  if ev.line:match("^ERROR") then
    failed = failed + 1
    os.execute("notify-send 'error " .. failed .. "' '" .. ev.line .. "'")
  end
end)
```

```cotl
place serve lines log

keep failed = 0

# Tells of each error in the log, and says how many there were.
on log mode queue 20 when event.line starts "ERROR" {
  set failed += 1
  proc.run ["notify-send", "--", f"error {failed}", event.line]
}
```

A line of the log that holds a `'` runs as a command in the callback. In the rule it is one word, whatever it holds.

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
| `match x:`, `case "a" \| "b":`, `case _:` | `match x { "a" \| "b" => 1; else => 2 }`; a kind that no part has is told before a run |
| `d.get(k, 0)`, `d.items()` | `d[k] ?? 0`, `entries(d)` |
| `del d[k]` | `set d = without(d, k)` |
| `for line in open(p):` | `for line in file.lines(p) { … }` |
| `csv.DictReader(f)`, `csv.reader(f)` | `csv.parse(file.read(p))`, `csv.rows(file.read(p))`; every field is a text. Between tabs: `csv.parse(file.read(p), sep="\t")` |
| `csv.DictWriter(f, names)` with its rows | `file.write p text=csv.text(xs, columns=["a", "b"])` |
| `s.find(x)`, `s.index(x)`, `xs.index(x)`, and `s.indexOf(x)` of JavaScript | `find(t, a) ?? none`, which is `none` and not -1 where there is none, or `find(t, a)`, which fails there |
| `tomllib.load(f)` | `toml.parse(file.read(p))` |
| `ThreadPoolExecutor(4).map(fn, xs)` | `_work x each x in xs parallel 4 as results` |
| `for i, x in enumerate(xs):` | `for i in range(len(xs)) { … xs[i] … }` |
| `for a, b in zip(xs, xs[1:]):` | `for i in range(1, len(xs)) { … xs[i - 1], xs[i] … }` |
| `re.split(r"\s*[,;]\s*", s)` | `split(re.replace(t, re"\s*[,;]\s*", "\u{0}"), "\u{0}")` |
| `s.rstrip("\n")`, `s.rstrip()`, `s.lstrip()` | `strip_suffix(t, "\n")`, which takes one, `re.replace(t, re"\s+$", "")`, `re.replace(t, re"^\s+", "")` |
| `math.floor(x)`, `math.sin(x)`, `math.pi`, `math.hypot(a, b)` | `floor(x)`, `math.sin(x)`, `math.pi`, `math.sqrt(a * a + b * b)` |
| `[f(x) for x in xs if cond]` | `[f(x) for x in xs where cond]` |
| `os.environ.get("K", "d")` | `env("K") ?? "d"` |
| `sys.exit(2)` | `script.fail "why" status=2` |
| `subprocess.run([…], capture_output=True)` | `proc.run […] output="keep" errors="keep" as r`, with the statuses that are not a failure in `ok` |
| `[sys.executable, other]` | `[script.tool, "run", other]` |
| `argparse` | The parameters of `main` |
| `d[k] = v`, `xs.append(x)`, `n += 1` | `set d[k] = v`, `set xs += [x]`, `set n += 1` |
| `for line in f:`, `for line in sys.stdin:` | `for line in file.lines(path) { }`, `for line in script.lines { }` |
| `pool.map(work, xs)` | `work x each x in xs parallel 4 as results` |
| `ThreadPoolExecutor(8).map(fetch, urls)`, `asyncio.gather(…)` | `fetch u each u in urls concurrent 8 as pages` |
| `sys.path.insert(…)` and `import lib` | `use "../lib/lib.cotl" as lib` |
| `hashlib.sha256(…)` of the bytes of a file | `file.sha256(path)` |
| `open(p, "rb").read()`, `open(p, "wb").write(b)` | `file.bytes(path)`, `file.write path text=b` |
| `sys.stdin.buffer.read()`, `sys.stdout.buffer.write(b)` | `script.bytes`, `out.write b` |
| `sys.stdin.read()` where a person types it, `message=$(cat)` of a shell | `ask.text "Message" lines=true as message` |
| `subprocess.check_output([…])` of what is no text | `proc.bytes […] as b` |
| `hmac.compare_digest(a, b)`, `int.from_bytes(b[:4], "big")` | `hash.same(a, b)`, `bytes.int(bytes.part(b, 0, 4), order="big")` |
| `gzip.decompress(b)`, `zlib.decompress(b)` | `gzip.decode(b)`, `zlib.decode(b)` |
| `struct.unpack_from(">I", b, 16)` | `bytes.int(bytes.part(b, 16, 4), order="big")` |
| `@dataclass`, `TypedDict`, a model of pydantic, for the fields of what was read | `record item { name: text, size: int = 0 }`, whose name then reads a value |
| `class` with methods, and a function that a name holds | Not here: a record, and a function of the file |
| `requests.get(url)`, `requests.post(url, json=x)`, `urllib` | `http.get url as got` and `http.send url json=x as got`, and then `got.body` |
