---
title: "cotl run: Everyday Scripts & Taskfiles"
linkTitle: "cotl run (Scripts)"
weight: 10
description: "Complete host reference for cotl run: CLI argument mapping, process groups, streaming lines, file operations, and multicore execution."
---

`cotl run FILE [WORD …]` executes a Level 3 `cotl` file as an everyday command-line script or multi-command taskfile ([RFC 0018](../rfcs/0018-cotl-run-a-host-for-everyday-scripts.md)).

```cotl
#!/usr/bin/env -S cotl run
# Greets each name, so many times.
action main(names: list, times: int = 1, loud: bool = false) {
  for name in names {
    let line = if loud then upper(f"hello, {name}") else f"hello, {name}"
    for n in range(times) { out.print line }
  }
}
```

## Entry point and command-line parsing

- **Single-command script (`action main`):** Positional words and `--name value` / `--flag` / `--no-flag` options map directly onto `main`'s typed parameters (`text`, `int`, `num`, `duration`, `time`, `bool`, `list`, `words`, `record`, or `"a" | "b"` string unions). `--help` prints generated usage from `main`'s signature and leading comment.
- **Words for another program:** a last parameter of type `words` takes every word that is left as it is, also those that begin with a dash: `action test(args: words = []) { proc.run ["cargo", "test"] + args }`.
- **Multi-command taskfile (no `main`):** Every public action (not starting with `_`) becomes a subcommand. `cotl run tasks.cotl` lists them; `cotl run tasks.cotl check` runs one.
- **Automatic cleanup:** When a run finishes or receives `INT`, `TERM`, or `HUP`, `cotl run` executes open `defer` blocks (15 s grace), terminates any remaining `proc.start` process groups (unless `stay=true`), and deletes any `file.temp` files or folders (unless `keep=true`).

## Mounted facts

```text
script.path       -> text          # path of the script file
script.dir        -> text          # directory containing the script file
script.cwd        -> text          # working directory where cotl run started
script.tool       -> text          # path of the cotl that runs the script
script.os         -> "linux" | "macos"
script.arch       -> "x86_64" | "aarch64"
script.terminal   -> bool          # true when stdout is a tty
script.input      -> text          # full stdin text read to EOF
script.lines      -> stream<text>  # streaming lines from stdin (in `for line in script.lines`)
env(name)         -> text | none
clock.now         -> time
file.exists(path) -> bool
file.is_dir(path) -> bool
file.read(path)   -> text
file.lines(path)  -> stream<text>
file.list(path)   -> list<text>
file.glob(pat)    -> list<text>
file.stat(path, follow?) -> {kind, size, modified, mode} | none
file.sha256(path) -> text          # 64 lowercase hex digits
proc.which(name)  -> text | none
proc.lines(program, idle?) -> stream<text | none>  # streaming stdout lines from `proc.start … output="read"`
```

## Mounted actions

```text
proc.run command [folder=] [mask=] [env=] [inherit_env=] [input=] [from=] [pipe=] [ok=] [within=]
                 [output=] [to=] [errors_to=] [append=] [errors=] [raw=]
proc.read command [folder=] [mask=] [env=] [inherit_env=] [input=] [from=] [pipe=] [ok=] [within=]
                  [errors_to=] [append=] [errors=] [raw=]
proc.start command [folder=] [mask=] [env=] [inherit_env=] [input=] [from=] [input_open=] [pipe=]
                   [output=] [to=] [errors_to=] [append=] [errors=] [stay=]
proc.write program [text=] [close=] [within=]
proc.wait program [ok=] [within=]
proc.stop program [within=] [signal=]
file.write path text= [append=] [mode=]
file.copy from to=
file.move from to=
file.remove path [recursive=]
file.mkdir path [mode=]
file.temp [dir=] [prefix=] [under=] [keep=]
out.print text [end=]
out.error text [end=]
script.fail [message] [status=]
```

## Complete examples

### End-to-end test runner with automatic server teardown

```cotl
# Starts a local server, waits for /health, runs tests, and cleans up automatically.
action main(port: int = 8080) {
  file.temp prefix="e2e-" as log
  proc.start ["./server", "--port", text(port)] to=log errors="output"
  proc.run ["curl", "-fsS", "-o", "/dev/null", f"http://localhost:{port}/health"] errors="drop"
    retry 20 wait 250ms else {
      out.error file.read(log)
      fail "the server did not come up"
    }
  proc.run ["npm", "test"] env={BASE_URL: f"http://localhost:{port}"}
}
```

### Multi-command repository taskfile

```cotl
# Formats, lints, and runs the test suite.
action check() {
  _cargo ["fmt", "--check"]
  _cargo ["clippy", "--", "-D", "warnings"]
  test
}

# Runs tests matching an optional filter.
action test(filter = "") {
  _cargo ["test"] + (if filter != "" then [filter] else [])
}

# Removes build artifacts.
action clean() {
  file.remove "target" recursive=true
}

action _cargo(words: list) {
  proc.run ["cargo"] + words folder=script.dir
}
```
