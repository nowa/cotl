# Moving a script to cotl

How a shell script, a justfile and a small Python script are written again for `cotl run`.
The language is on the page of `cotl guide language`, and the host on that of `cotl guide run`.
Nothing moves a script by machine: read the old one, write the new one, and hold the two side
by side.

1. Write the script. Each thing that it does to the machine is a step, and each thing that it
   only computes is a value.
2. `cotl check new.cotl` reads it and names what is wrong, with the fix; with `--fix` it puts
   the fixes of the errors into the file.
3. `cotl effects new.cotl` lists what it may start, write and remove, and below each use what
   that comes from: an argument, a variable, the answer of a step. Hold that against what the
   old script does.
4. `cotl run --dry-run new.cotl WORDS` prints each call that a run would make, and starts nothing.
   An action gives `none` there, so a step that uses what one gave may fail: say the value,
   as `--assume 'file.temp="/tmp/x"'` and `--assume 'proc.read="v1.2"'` before the file.
5. Run both where it is safe to, and compare what they print and their statuses.

## What is different at the root

- **There is no shell.** A command is a list of texts, and each text is one argument as it is
  written. Nothing is split at spaces, no `*` is expanded, no `~` and no `$NAME` is read. So
  no quoting is needed, and none is done. `file.glob` gives the paths of a pattern, and
  `env("HOME")` a variable.
- **A step that fails ends the script.** That is `set -e` without its exceptions, and
  `check=True` everywhere. A step that may fail says so: `else pass`, `else { }`, or `ok=[0, 1]`
  for a program whose status 1 is an answer.
- **A name that is not there is found before anything runs,** as `set -u` finds it in the
  middle of a run. So is a wrong argument of an action.
- **In a pipe, every program counts,** as with `set -o pipefail`, but for one case: a program
  before the last that the signal PIPE ended is no failure, as `yes` before `head -n 1`.
- **What a program prints is shown** as it runs, with `proc.run`. A script that wants the text
  asks for it, with `proc.read`, and gets it without the line end at its end.
- **What was started ends with the script,** and what `file.temp` made goes with it. No `trap`
  is needed for either.

## A shell script

| In a shell | Here |
|---|---|
| `x=$(cmd)` | `proc.read ["cmd"] as x` |
| `cmd \|\| true` | `proc.run ["cmd"] else pass` |
| `if cmd; then …; fi`, `$?` | `proc.run ["cmd"] ok=[0, 1] as done`, and then `if done.exit_status == 0 { }`: the list names the statuses that are answers, and any other still fails the step |
| `cmd1 \| cmd2` | `proc.run ["cmd1"] pipe=[["cmd2"]]`, or the functions of the language on a text that was read |
| `cmd > file`, `cmd >> file` | `to=log`; `to=log append=true` |
| `cmd > /dev/null 2>&1`, `cmd 2>&1` | `output="drop" errors="drop"`; `errors="output"` |
| `cmd < file`, `cmd 2> file` | `from=log`; `errors_to=log` |
| `out=$(cmd 2> err)`, and then `$?` and `$(cat err)` | `proc.run cmd output="keep" errors="keep" ok=[0, 1] as done`, and then `done.exit_status`, `done.output` and `done.errors` |
| `env -i A=1 cmd` | `env={A: "1"} inherit_env=false` |
| `coproc`, `mkfifo` to talk with a program | `proc.start cmd output="read" input_open=true as p`, then `proc.write p text=t` and `for line in proc.lines(p) { }` |
| `cmd1 2>&1 \| cmd2` | `proc.run ["cmd1"] pipe=[["cmd2"]] errors="pipe"`: the errors of each program before the last go into the program after it, with its output |
| `cmd <<< "$text"`, a here-document | `input=t`, where a text block may stand for `t`. The shell adds a line end to both, and this adds none: `input=t + "\n"` |
| `trap 'rm -rf "$tmp"' EXIT`, `mktemp -d` | `file.temp dir=true as tmp`, which is removed with the run; `defer { }` for the rest |
| `cmd &`, `wait`, `kill` | `proc.start cmd as p`, `proc.wait p`, `proc.stop p` |
| `kill "$(cat app.pid)"`, and a wait for its end | `proc.stop_pid int(file.read("app.pid"))` |
| `tail --pid="$(cat app.pid)" -f /dev/null` | `proc.wait_pid int(file.read("app.pid"))` |
| `nohup cmd &` | `proc.start ["nohup"] + cmd stay=true to=log errors="output"`: `stay=true` keeps the host from ending the program with the run and no more, so nohup is still the program that passes over the signal HUP, and `to=log` says where the output goes |
| A loop that tries again with `sleep` | `retry 5 wait 2s` on the call |
| `timeout 30 cmd` | `within=30s` |
| `sleep 5` | `wait 5s` |
| `set -x` | `cotl run --trace` |
| `$1`, `getopts`, `shift` | The parameters of `main` |
| `"$@"` handed on to a program, `*args` and `+args` of a justfile | `action main(xs: words = []) { proc.run ["cmd"] + xs }`: a last parameter of type `words` takes every word that is left as it is, those that begin with a dash among them. `action main(xs: words) { proc.run ["cmd"] + xs }` takes one word at the least |
| `exec cmd` | `proc.run cmd` as the last step: a step that fails ends the script with the status of its program |
| `for f in *.md` | `for f in file.glob("*.md") { }` |
| `export NAME=value` | A record with a name, given as `env=vars` to the calls that need it |
| `cd folder` | `folder=dir` on the calls that need it |
| `cp a dir/`, `mv a dir/` | `file.copy a to=path.join(dir, path.name(a))`, `file.move a to=path.join(dir, path.name(a))`: the path itself, and no folder to put it in |
| `mkdir -p`, `rm -rf` | `file.mkdir dir`, `file.remove dir recursive=true` |
| `mkdir -m 700 dir` | `file.mkdir dir mode="700"` |
| `umask 077` | `mask="077"` on the steps whose programs make files or that write one with `to=b`, and a mode where the script makes one itself, as `file.mkdir dir mode="700"` and `file.write a text=t mode="600"`: no mask stays for the steps after it |
| `while read -r line; do …; done < file` | `for line in file.lines(log) { }`, and `script.lines` for the standard input |
| `read -p "Name: " name`, `read -p "Go? [y/N] "` and a test | `ask.text "Name" as name`, `ask.confirm "Go?"` |
| `cmd \| while read -r line` | `proc.start cmd output="read" as p`, then `for line in proc.lines(p) { }` |
| `while [ … ]`, `until` | `while n < 3 { }`; `retry` and `wait until` where the loop only tries again or waits |
| `xargs -P 4`, or `cmd &` in a loop and `wait` | `proc.run ["cmd", f] each f in files parallel 4` |
| `source lib.sh`, `. lib.sh` | `use "lib.cotl" as lib` |
| `sha256sum file` | `file.sha256(log)` |
| `head -c 8 file`, `tail -c 8 file` | `file.bytes(log, count=8)`, `file.bytes(log, from=-8)` |
| `xxd -p file`, `base64 file`, `base64 -d` | `hex.encode(file.bytes(log))`, `base64.encode(file.bytes(log))`, `base64.decode(t)` |
| `gzip -dc file`, `zstd -dc file` | `gzip.decode(file.bytes(log))`, `zstd.decode(file.bytes(log))` |
| `openssl dgst -sha256 -hmac "$KEY" file` | `hex.encode(file.hmac_sha256(log, key=utf8.encode(a)))` |
| `exit 2` | `script.fail "why" status=2`; a `fail` with a text ends with 1 |
| `exec cmd "$@"` as the last line | `proc.run ["cmd"] + rest else { script.fail status=failed.result.exit_status ?? 1 }`, with `rest: words` as the last parameter. The script stays until the program has ended, and ends with its status, or with 1 where a signal ended it |
| `echo text`, `echo text >&2` | `out.print t`, `out.error t` |
| `[ -e x ]`, `[ -d x ]`, `[ -f x ]` | `file.exists(a)`, which holds for a folder too; `file.is_dir(a)`; `file.exists(a) and not file.is_dir(a)` |
| `command -v x` | `proc.which(a) != none`, for a program on the path: it knows no word that only a shell has, as cd is |
| `[ -z "$x" ]`, `[ -n "$x" ]` | `not a`, `a`: an empty text does not hold |
| `${NAME:-default}` | `env("NAME") or "default"` |
| `$(dirname "$0")`, `$PWD` | `script.dir`, `script.cwd` |
| `basename`, `dirname` | `path.name(a)`, `path.parent(a)` |
| `${f%.*}`, `${f##*.}` | `path.stem(a)`, `path.ext(a)`, which are of the name alone: of `"dir/b.tar.gz"` they are `"b.tar"` and `"gz"`, where the shell's first is `"dir/b.tar"`, and a name without a dot has the extension `""` |
| `$((n + 1))`, `expr` | `n + 1` |
| An array, `"${xs[@]}"` in a command | A list, and `["cmd"] + xs` |
| `grep -q pat <<< "$x"`, `[[ $x =~ re ]]` | `a matches re"pat"` |
| `sed 's/a/b/g' <<< "$x"`, `tr a-z A-Z` | `replace(t, "a", "b")`, `re.replace(t, re"a+", "b")`, `upper(t)` |
| `wc -l`, `sort -u`, `head -n 3` on a text | `len(lines(t))`, `unique(sort(lines(t)))`, `slice(lines(t), 0, 3)` |
| `jq -r .name file.json` | `json.parse(file.read(log)).name` |
| `cut -d, -f2 file.csv`, `awk -F, …` | `[r[1] for r in csv.rows(file.read(log))]`, which reads quotes as well |
| `date -u +%FT%TZ` | `time.text(clock.now)`, which has the part of a second as well: `"2026-12-03T15:54:17.52652Z"` |
| `case "$x" in a*) …;; *) …;; esac` | `if a starts "a" { } else { }` |
| `case "$x" in start\|stop) …;; *) …;; esac` | `match a { "start" \| "stop" { }; else { } }` |
| A function | `fn` where it computes, `action` where it does something |

A shell script, and the same in cotl:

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

The old script printed its own usage; here the head of `main` is the usage. The `||` of the
last line took the failure of either command, and here only the push may fail: where the old
script is loose, say which step may fail.

## A justfile

- A recipe is an action, and its comment is the comment above the action. A recipe that only
  other recipes use has a name that begins with `_`.
- A file without `main` is a set of commands: `cotl run tasks.cotl` lists them, and
  `cotl run tasks.cotl NAME WORDS` runs one. There is no recipe that runs without a name: a
  recipe that only lists the others, as one with `just --list`, is left out.
- A recipe that another depends on is a step of it: the name of the action, first.
- A parameter of a recipe is a parameter of the action, with its default after `=`. A variable
  of the file is a `let`.
- Each line of a recipe is a `proc.run` with a list. A line that needs a shell, for a pipe or a
  `&&`, is written with `pipe=` or as two steps. A line that begins with `-` may fail:
  `else pass`. An alias is an action that uses the other.

```cotl
let image = "site:latest"

# Builds the image.
action build() {
  proc.run ["docker", "build", "-t", image, "."]
}

# Builds, and runs the image on a port.
action serve(port: int = 8000) {
  build
  proc.run ["docker", "run", "--rm", "-p", f"{port}:80", image]
}
```

## A small Python script

| In Python | Here |
|---|---|
| `subprocess.run([…], check=True)`, `subprocess.check_output([…])` | `proc.run cmd`, `proc.read cmd as t2` |
| `subprocess.run([…], capture_output=True)` | `proc.run cmd output="keep" errors="keep" as done`, with `ok=[0, 1]` where a status is no failure |
| `Popen(…, stdin=PIPE)`, `p.stdin.write(t)`, `p.stdin.close()` | `proc.start cmd input_open=true as p`, `proc.write p text=t`, `proc.write p close=true` |
| `[sys.executable, other]` | `[script.tool, "run", a]` |
| `argparse`, `sys.argv` | The parameters of `main` |
| `try:` with `except:`, and `finally:` | `else { }` after the step, where `failed` is the failure; `defer { }` |
| `sorted(xs, key=lambda x: x.size)` | `sort(xs, by=x => x.size)` |
| `match x:`, `case "a" \| "b":`, `case _:` | `match a { "a" \| "b" => 1; else => 2 }` |
| `d[k] = v`, `xs.append(x)`, `n += 1` | `set d[k] = v`, `set xs += [a]`, `set n += 1` |
| `d.get(k, 0)`, `d.items()` | `d[k] ?? 0`, `entries(d)` |
| `del d[k]` | `set d = without(d, k)` |
| `for line in f:`, `for line in sys.stdin:` | `for line in file.lines(log) { }`, `for line in script.lines { }` |
| `pool.map(work, xs)` | `_work x each x in xs parallel 4 as results` |
| `ThreadPoolExecutor(8).map(fetch, urls)`, `asyncio.gather(…)` | `_fetch u each u in urls concurrent 8 as pages` |
| `sys.path.insert(…)` and `import lib` | `use "lib.cotl" as lib` |
| `hashlib.sha256(…)` of the bytes of a file | `file.sha256(log)` |
| `open(p, "rb").read()`, `open(p, "wb").write(b)` | `file.bytes(log)`, `file.write log text=x"0a"` |
| `sys.stdin.buffer.read()`, `sys.stdout.buffer.write(b)` | `script.bytes`, `out.write x"0a"` |
| `subprocess.check_output([…])` of what is no text | `proc.bytes ["cmd"] as b` |
| `hmac.compare_digest(a, b)`, `int.from_bytes(b[:4], "big")` | `hash.same(x"01", x"02")`, `bytes.int(bytes.part(x"00 00 01 02", 0, 4), order="big")` |
| `gzip.decompress(b)`, `zlib.decompress(b)` | `gzip.decode(file.bytes("a.gz"))`, `zlib.decode(file.bytes("a.z"))` |
| `struct.unpack_from(">I", b, 16)` | `bytes.int(bytes.part(file.bytes("a.png"), 16, 4), order="big")` |
| `open(p).read()`, `json.load(open(p))` | `file.read(log)`, `json.parse(file.read(log))` |
| `csv.DictReader(f)`, `csv.reader(f)` | `csv.parse(file.read(log))`, `csv.rows(file.read(log))`; every field is a text. Between tabs: `csv.parse(file.read(log), sep="\t")` |
| `csv.DictWriter(f, names)` with its rows | `file.write log text=csv.text(xs, columns=["a", "b"])` |
| `tomllib.load(f)` | `toml.parse(file.read(log))` |
| `open(p, "w").write(t)` | `file.write log text=t` |
| `print(x)`, `print(x, file=sys.stderr)` | `out.print a`, `out.error a` |
| `os.environ.get("NAME", "d")` | `env("NAME") ?? "d"` |
| `os.path.join`, `basename`, `dirname` | `path.join(a, b)`, `path.name(a)`, `path.parent(a)`. More than two paths are joined as a list: `path.join([dir, a, b])` |
| `splitext` | `path.stem(a)` and `path.ext(a)`, of the name alone and without the dot, where Python's keeps the folder and the dot |
| `glob.glob("**/*.py", recursive=True)` | `file.glob("**/*.py")` |
| `shutil.copy`, `shutil.rmtree`, `os.makedirs(…, exist_ok=True)` | `file.copy a to=b`, `file.remove dir recursive=true`, `file.mkdir dir` |
| `tempfile.mkdtemp()`, `tempfile.TemporaryDirectory()` | `file.temp dir=true keep=true as tmp`, which stays; `file.temp dir=true as tmp`, which is removed with the run |
| `time.sleep(5)` | `wait 5s` |
| `x if c else y`, `None`, `x is None` | `if n > 0 then a else b`, `none`, `a == none` |
| `for i, x in enumerate(xs):` | `for i in range(len(xs)) { out.print f"{i} {xs[i]}" }` |
| `for a, b in zip(xs, xs[1:]):` | `for i in range(1, len(xs)) { out.print f"{xs[i - 1]} {xs[i]}" }` |
| `re.split(r"\s*[,;]\s*", s)` | `split(re.replace(t, re"\s*[,;]\s*", "\u{0}"), "\u{0}")` |
| `s.rstrip("\n")`, `s.rstrip()`, `s.lstrip()` | `strip_suffix(t, "\n")`, which takes one, `re.replace(t, re"\s+$", "")`, `re.replace(t, re"^\s+", "")` |
| `math.floor(x)`, `math.sin(x)`, `math.pi`, `math.hypot(x, y)` | `floor(n)`, `math.sin(n)`, `math.pi`, `math.sqrt(n * n + 1)` |
| `[f(x) for x in xs if c]` | `[upper(x) for x in xs where x != ""]` |
| `{x.id: x for x in xs}`, `dict(zip(files, xs))`, `{**d, **p}` | `{(x.id): x for x in xs}`, `{(files[i]): xs[i] for i in range(len(files))}`, `merge(d, with=p)` |
| `f"{x:.2f}"`, `f"{n:03}"`, `f"{n:x}"` | `text(n, digits=2)`, `text(n, whole=3)`, `text(n, 16)` |
| `"""…"""`, `textwrap.dedent("""…""")` | a text block, between three quotes of either kind, whose lines lose the blanks that stand before the last ones. With an `f` before the first ones it reads values in braces |
| `s.ljust(20)`, `s.rjust(6)` | `pad(t, 20)`, `pad(t, 6, left=true)` |
| `any(…)`, `all(…)`, `sum(1 for …)`, `next(…)` | `any x in xs where x == a`, `all x in xs where x != a`, `count x in xs where x == a`, `first x in xs where x == a` |
| `",".join(xs)`, `s.split(",")`, `s.strip()` | `join(xs, ",")`, `split(t, ",")`, `trim(t)` |
| `s.find(x)`, `s.index(x)`, `xs.index(x)`, and `s.indexOf(x)` of JavaScript | `find(t, a) ?? none`, which is `none` and not -1 where there is none, or `find(t, a)`, which fails there |
| `re.search(r"\d+", s)`, `re.sub` | `re.find(t, re"\d+")`, `re.replace(t, re"\d+", "n")` |
| `[m.span() for m in re.finditer(r"\d+", s)]` | `[[m.from, m.to] for m in re.places(t, re"\d+")]` |
| `(?!…)`, `(?=…)`, `(?<=…)`, `(?<!…)` and `\1` in a pattern | Not in a pattern: match more widely and test, `[m.text for m in re.all(t, re"\w+") where not (m.text matches re"^tmp")]`, or take a group, `re.find(t, re"(\w+)=").groups[0]` |
| `@dataclass`, `TypedDict`, a model of pydantic, for the fields of what was read | `record item { name: text, size: int = 0 }`, whose name then reads a value |
| `class` with methods, and a function that a name holds | Not here: a record, and a function of the file |
| `requests.get(url)`, `urllib` | `http.get url as got`, whose field `body` is the text. It waits `within=60s` |
| `requests.post(url, json=x)`, `r.raise_for_status()` | `http.send url json=d as got`, which fails for a status outside 200 to 299 |
| `input("Name: ")`, `click.confirm("Go?", abort=True)` | `ask.text "Name" as name`, `ask.confirm "Go?"` |
| `sys.stdin.read()` where a person types it, `message=$(cat)` of a shell | `ask.text "Message" lines=true as message` |
| `sys.exit(2)`, `parser.error(…)` | `script.fail "why" status=2` |

## What cannot be carried over

These have nothing here. Start a program for them, or leave the part where it is:

- A variable that is set for everything after it, as `export`, `cd` and `umask` do: each call
  says its own `env=`, `folder=` and `mask=`.
- A program that takes the place of the script, as `exec` does. The last step may be the
  program: a failure that no step takes ends the script with the program's status.
- A link, the mode of a file that is there, an archive: `ln`, `chmod` and `tar` are programs.
- A text that is put together and then run as code, as with `eval` and with a text for
  `sh -c` that has a variable in it. A command whose program is a shell with `-c` and a text
  with values in it is an error when the file is read, `shell_placeholder`: hand each value
  over as an argument of its own, `["sh", "-c", "grep \"$1\" notes", "sh", word]`.
- An option with two names, as `-v` beside `--verbose`: a parameter has one name.
- A Python script that is a program of its own, with classes, a connection that it holds or
  the modules of its project. Leave it in Python, and start it.

What was not moved is said where it would stand, in a comment with the reason and the line of
the old script. Where it can, the new script starts the old one for that part:

```cotl
# Puts the site in place.
action main(host) {
  proc.run ["rsync", "-a", "--delete", "public/", f"{host}:/srv/site/"]
  # NOT MOVED: deploy.sh:14-31 asks for the passphrase of the key and holds an agent for the
  # run. The part is started as it is.
  proc.run ["sh", path.join(script.dir, "deploy-keys.sh"), host]
}
```
