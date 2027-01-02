---
title: "Write scripts"
linkTitle: "Write scripts"
weight: 20
description: "Complete host reference for cotl run: CLI argument mapping, process groups, streaming lines, file operations, and multicore execution."
---

`cotl run FILE [WORD …]` executes a Level 3 `cotl` file as an everyday command-line script or multi-command taskfile.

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

- **Single-command script (`action main`):** Positional words and `--name value` / `--flag` / `--no-flag` options map directly onto `main`'s typed parameters (`text`, `int`, `num`, `duration`, `time`, `bool`, `list`, `words`, `record`, `[int]` and other lists of a type, a [record that the file declares](../reference/records.md), or `"a" | "b"` string unions). `--help` prints generated usage from `main`'s signature and leading comment.
- **Words for another program:** a last parameter of type `words` takes every word that is left as it is, also those that begin with a dash: `action test(args: words = []) { proc.run ["cargo", "test"] + args }`.
- **Multi-command taskfile (no `main`):** Every public action (not starting with `_`) becomes a subcommand. `cotl run tasks.cotl` lists them; `cotl run tasks.cotl check` runs one.
- **Automatic cleanup:** When a run finishes or receives `INT`, `TERM`, or `HUP`, `cotl run` executes open `defer` blocks (15 s grace), terminates any remaining `proc.start` process groups (unless `stay=true`), and deletes any `file.temp` files or folders (unless `keep=true`).

## Run a script without a file

A program that is needed once does not have to be saved. `cotl run -` reads it from the standard input, where a shell puts what a command line has behind `<<'E'`:

```sh
cotl run - notes.md <<'E'
# Puts the title in the place of the first line.
action main(file) {
  let lines = split(file.read(file), "\n")
  file.write file text=join(["# Notes"] + slice(lines, 1), "\n")
}
E
```

Write the word behind `<<` in quotes: the shell then changes nothing between it and the end line. The words behind `-` are the script's, so a value that comes from elsewhere is an argument and no part of the program.

A script that reads its standard input is given with `-e`, as the next word:

```sh
git diff --name-only | cotl run -e 'action main() {
  for file in script.lines { if file ends ".md" { out.print file } }
}'
```

Look at one of the two before it runs, as at a file: `cotl check -` and `cotl effects -` read the same text. What else holds of such a script is in [the reference](../reference/run.md#a-script-without-a-file).

## Let a person write a long text

While a person types at a terminal, the system limits the length of a line, on macOS to 1,023 bytes. For a longer text open the editor that they use, and read the file that they wrote:

```cotl
# Takes a text of any length from the editor of the person, and prints it.
action main() {
  let editor = shell.words(env("EDITOR") ?? "")
  file.temp prefix="text-" as draft
  proc.run (if editor == [] then ["vi"] else editor) + [draft]
  out.print file.read(draft)
}
```

The editor has the terminal of the script, which goes on once the editor has ended. Where the editor ends with a status other than 0, the script fails at that step. The file that `file.temp` made is removed when the run ends.

## Mounted facts

```text
script.path       -> text          # path of the script file
script.dir        -> text          # directory containing the script file
script.here       -> text          # directory of the file in which this name is written: a file taken with `use` finds what lies beside it
script.cwd        -> text          # working directory where cotl run started
script.tool       -> text          # path of the cotl that runs the script
script.os         -> "linux" | "macos"
script.arch       -> "x86_64" | "aarch64"
script.terminal   -> bool          # true when stdout is a tty
script.input      -> text          # full stdin text read to EOF
script.bytes      -> bytes         # the same input as bytes
script.lines(idle?, raw?) -> stream<text | none>  # streaming lines from stdin (in `for line in script.lines`)
env(name)         -> text | none
clock.now         -> time
file.exists(path) -> bool
file.is_dir(path) -> bool
file.read(path)   -> text
file.lines(path, raw?) -> stream<text>  # `raw=true` keeps the line ends
file.list(path)   -> list<text>
file.glob(pat)    -> list<text>
file.stat(path, follow?) -> {kind, size, modified, mode} | none
file.bytes(path, from?, count?) -> bytes  # `from=-8` counts from the end
file.sha256(path, from?, count?) -> text  # 64 lowercase hex digits
file.hmac_sha256(path, key, from?, count?) -> bytes  # 32 bytes, for a file of any size
proc.which(name)  -> text | none
proc.lines(program, idle?, raw?) -> stream<text | none>  # streaming stdout lines from `proc.start … output="read"`
```

## Mounted actions

```text
proc.run command [folder=] [mask=] [env=] [inherit_env=] [input=] [from=] [pipe=] [ok=] [within=]
                 [output=] [to=] [errors_to=] [append=] [errors=] [raw=]
proc.read command [folder=] [mask=] [env=] [inherit_env=] [input=] [from=] [pipe=] [ok=] [within=]
                  [errors_to=] [append=] [errors=] [raw=]
proc.bytes command [folder=] [mask=] [env=] [inherit_env=] [input=] [from=] [pipe=] [ok=] [within=]
                   [errors_to=] [append=] [errors=]
proc.start command [folder=] [mask=] [env=] [inherit_env=] [input=] [from=] [input_open=] [pipe=]
                   [output=] [to=] [errors_to=] [append=] [errors=] [stay=]
proc.write program [text=] [close=] [within=]
proc.wait program [ok=] [within=] [output=] [raw=]
proc.stop program [within=] [signal=] [output=] [raw=]
proc.stop_pid pid [within=] [signal=]
proc.wait_pid pid [within=]
file.write path text= [append=] [mode=]
file.copy from to=
file.move from to=
file.remove path [recursive=]
file.mkdir path [mode=]
file.temp [dir=] [prefix=] [under=] [keep=]
out.print text [end=]
out.error text [end=]
out.write data                     # bytes, as they are
script.fail [message] [status=]
ask.confirm title                  # y or yes at the terminal; a no fails with `cancelled`
ask.text title [initial=] [lines=] # a line, or several, that the person types at the terminal
http.get url [headers=] [ok=] [most=] [within=] [invalid=]
http.bytes url [headers=] [ok=] [most=] [within=]
http.send url [method=] [body=] [json=] [headers=] [ok=] [most=] [within=] [invalid=]
http.save url to= [sha256=] [mode=] [method=] [body=] [json=] [headers=] [ok=] [most=] [within=]
```

What is no text, as a picture or a signature, is read and written with the names that give and take `bytes`: [Work with bytes](bytes.md).

## Ask over the network

```cotl
# Prints the titles of the open issues of a repository.
action main(repo: text) {
  let token = env("GITHUB_TOKEN")
  let auth = {authorization: if token == none then none else f"Bearer {token}"}
  http.get f"https://api.github.com/repos/{repo}/issues?per_page=20" headers=auth within=10s as got
  for issue in json.parse(got.body) { out.print f"#{issue.number} {issue.title}" }
}

example {repo: "o/r", "http.get": {body: '[{"number": 7, "title": "A bug"}]'}} gives ["http.get", {"out.print": {text: "#7 A bug"}}]
```

`http.get` gives a text, `http.bytes` bytes, `http.send` sends a body, and `http.save` writes the answer to a file. A status outside 200 to 299 fails the step with `http_status`, and no whole answer with `unreachable`; `retry`, `else` and `ok=[404]` go with them as with any other action. Redirects, proxies, certificates and each parameter are in [the pack http](../reference/standard-packs.md#the-pack-http).

## Actions from a program of your own

Some work needs one open connection for the whole script, as a database does. Put it into a program, and the script uses its actions as it uses those of `cotl run`.

`db.json` says what the program can do and how it is started:

```json
{"pack": "db", "version": 1, "program": ["python3", "./db.py"],
 "actions": [{"name": "db.query", "main": "sql", "effect": ["reads"],
   "params": {"type": "object", "required": ["sql"],
     "properties": {"sql": {"type": "string"}, "values": {"type": "array"}}},
   "gives": {"type": "array"}}]}
```

`db.py`, beside it, speaks lines of JSON. It says `hello` first, and then what became of each `call`:

```python
"""Keeps one SQLite database open for a script."""
import json
import sqlite3
import sys


def say(**line):
    print(json.dumps(line), flush=True)


say(kind="hello", protocol=0, pack="db", version=1)
db = sqlite3.connect("orders.db")
db.row_factory = sqlite3.Row
for line in sys.stdin:
    asked = json.loads(line)
    if asked["kind"] != "call":  # the first line names the events that are watched: none here
        continue
    use = asked["with"]
    try:
        rows = db.execute(use["sql"], use.get("values", [])).fetchall()
        say(kind="done", call=asked["call"], gives=[dict(row) for row in rows])
    except sqlite3.Error as error:
        say(kind="failed", call=asked["call"], code="db_error", message=str(error))
```

The script names the file of the pack in its first line:

```cotl
place run pack "db.json"

# Prints the orders of a customer.
action main(customer) {
  db.query "select id, total from orders where customer = ?" values=[customer] as orders
  for order in orders { out.print f"{order.id}: {order.total}" }
}
```

The program starts with the first `db.query`, and ends after the last step of the run. `cotl check` holds each use to `db.json` without starting the program, and `cotl effects` prints which program would be started. A failure that the program says is one of the step, so `else` and `retry` work as they do for every action.

With `cotl run --pack db.json FILE`, the pack is named on the command line. [Packs from a program](../reference/run.md#packs-from-a-program) has every rule, and [the protocol](../reference/serve.md#the-protocol) every line.

## Do something before and after some steps

Some things come in pairs: a disk image is mounted and detached again, a service is paused and resumed. Write an action for each of the two, and leave the steps between them where they are:

```cotl
# Mounts a disk image for reading, and gives the folder where it is mounted.
action _mounts(image: text) {
  file.temp dir=true prefix="image-" as folder
  proc.run ["hdiutil", "attach", "-quiet", "-readonly", "-nobrowse", "-mountpoint", folder, image]
  return folder
}

action _unmounts(folder: text) {
  proc.run ["hdiutil", "detach", "-quiet", folder]
}

# Prints the files that one disk image has and the one before it had not.
action main(before: text, after: text) {
  _mounts before as old
  defer { _unmounts old }
  _mounts after as new
  defer { _unmounts new }
  for name in file.list(new) where name not in file.list(old) { out.print name }
}
```

- **Put the `defer` on the line after the step that acquires the resource.** Where that step fails, the run has not reached the `defer`, and undoes nothing that was not done. Once it has succeeded, the `defer` is done however the run goes on: to its end, by a failure or by a signal.
- **In the first action, let no step that can fail come after the one that acquires the resource.** A failure there ends the action with the image mounted, and the run does not reach the `defer` beside the call.
- **What `file.temp` made and what `proc.start` started needs no `defer`.** The run removes the one and ends the other when it ends. Do it yourself only where it has to be sooner.

What the steps between them give is there for the steps after them, as ever. Why an action takes no block of steps is among the [decisions](../design/decisions.md#the-shape-of-the-language).

## Complete examples

### End-to-end test runner with automatic server teardown

```cotl
# Starts a local server, waits for /health, runs tests, and cleans up automatically.
action main(port: int = 8080) {
  file.temp prefix="e2e-" as log
  proc.start ["./server", "--port", text(port)] to=log errors="output"
  http.get f"http://localhost:{port}/health" retry 20 wait 250ms else {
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
