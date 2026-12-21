# cotl run on one page

`cotl run FILE [WORD ...]` runs a script: a file of cotl whose action `main` is done once,
with the words of the command line as its arguments. The language is on the page of
`cotl guide language`. This page is the host: what a script may read and use, how it gets its
arguments, and how it ends. `cotl describe place run` says the same of each name, at length.

```cotl file=greet.cotl
#!/usr/bin/env -S cotl run
# Greets each name, so many times.
action main(names: list, times: int = 1, loud: bool = false) {
  for name in names {
    let line = if loud then upper(f"hello, {name}") else f"hello, {name}"
    for n in range(times) { out.print line }
  }
}
```

```text
$ cotl run greet.cotl ann bob --times 2 --loud
$ cotl run greet.cotl --help
usage: greet.cotl NAMES … [TIMES] [--loud]
  Greets each name, so many times.
  NAMES …  list
  TIMES    int, 1 without it
  --loud   bool, false without it
```

## The file and its entry

- The host reads the script and the files that it uses, and computes their examples, before
  anything is done. With an error, or with an example that does not hold, it prints the
  findings and ends with status 2. `cotl check FILE` does that much and no more, and ends
  with status 1 where it found one.
- The entry is `main`. A file without `main` is a set of commands, as a justfile is: each
  action whose name does not begin with `_` is one, and the first word of the command line
  names it. `cotl run tasks.cotl` lists them, each with the first line of its comment.
- A script needs no line that says its place: `cotl run` and `cotl check` read a file
  without one here. `place run` as the first line says the same. `place "FILE"` names the
  file of a place, as `--place FILE` does. `cotl run` does not run a file whose line says
  `serve`, or says otherwise than `--place`.
- A first line that begins with `#!` is a comment. A path that does not begin with `/` is
  taken from `script.cwd`, the folder that the script was started in.
- This place is of level 3, and has no events and keeps nothing: a rule and a `keep` are
  errors here.

## The command line

The words after the file become the arguments of the entry:

- `--NAME VALUE` or `--NAME=VALUE` gives the parameter `NAME`; a `-` in the option is a `_` in
  the name. A parameter whose name is one letter has the option `-N`. Letters are not joined:
  `-fv` is no two options.
- A parameter of type `bool` takes no value: `--NAME` is true and `--no-NAME` is false.
- The words that are no options go, in their order, to the parameters that have no value yet,
  passing over those of type `bool`. A parameter of type `list` takes every word that is left,
  and gets one element each time its option is given.
- A word is the text of a `text`, is read as a number for `int` and `num`, must be one of the
  texts of a parameter written as `"a" | "b"`, and is read as JSON for `record`.
- After a word `--`, no word is an option, and that `--` itself is no word of the script. The
  word `-` alone and a number with a `-` before it, as `-4`, are no options either. `--help`
  prints the usage and ends with status 0.
- A word that fits nothing, and a parameter without `=` that got no value, end the script
  before it starts, with the usage and status 2.

Options of the tool stand before the file:

```text
cotl run --trace FILE ...           # prints each call before it is done, as FILE:LINE: CALL
cotl run --dry FILE ...             # works the run out and does nothing: prints each call that it would make
cotl run --dry --assume proc.read='"v1.2"' --assume file.exists=true FILE ...
                                    # in a dry run an action gives none, or what --assume says for it;
                                    # a fact is read, or is what --assume says
cotl try FILE:LINE                  # works out the action of that line, and does nothing
cotl effects FILE                   # lists what the file may start, write, remove and read
```

Every command of the tool reads its options as a script reads its words: `--NAME VALUE` or
`--NAME=VALUE`, and `--` ends them: the words after it are files, and for `cotl serve` the
program of the source. A word of one dash, as `-c`, is no file, and is refused before a
file is read. `cotl help` prints what each command takes, and `cotl help run` or
`cotl run --help` what one does.

## The status

```text
The run ended as done                                      0
It failed, and failed.result.exit_status is 1 to 255       that number
It failed with signal, as a signal ended a step's program  128 and the signal's number
It failed otherwise                                        1
The file or the command line has an error                  2      nothing was done
A signal ended the run                                     128 and the signal's number
```

- A run that fails prints one line on the standard error, `FILE:LINE: CODE: MESSAGE`, and
  nothing when the message is empty.
- A failed `proc.run` has the program's status, or the signal that ended it, in its `result`.
  So a failure that no step takes ends the script as the program ended.
- `script.fail "why" status=2` ends the script with a status of your choosing. `fail "why"`
  ends it with 1. What `main` returns is not used.

## What ends with the run

When the run ends, however it ends, the host does the deferred steps, then ends each program
that `proc.start` began and that still runs, the latest first, and then removes what
`file.temp` made. `stay=true` and `keep=true` say otherwise. At the signals INT, TERM and HUP
the same is done: the program that a step waits for is sent the signal, and the deferred steps
have 15 s. A program that the host was to end and that the system does not let it signal runs
on: the host says a line for it on the standard error, and a run that would end with 0 ends
with 1.

## Facts

A fact is a value. One with brackets is asked with arguments. Reading a fact changes nothing
and starts no program. A stream gives its elements one at a time, as they come: it stands
after the `in` of a `for` among steps, and nowhere else.

```text
fact script.path gives a text            # the path of the script's file
fact script.dir gives a text             # the folder that it lies in
fact script.cwd gives a text             # the folder that the script was started in
fact script.os gives "linux" or "macos"
fact script.arch gives "x86_64" or "aarch64"
fact script.terminal gives a bool        # whether the standard output is a terminal
fact script.input gives a text           # the text of the standard input, to its end
fact script.lines gives a stream of texts            # the lines of the standard input, each without its line end
fact env(name) gives a text or none      # a variable of the environment
fact clock.now gives a time
fact file.exists(path) gives a bool
fact file.is_dir(path) gives a bool
fact file.read(path) gives a text        # fails with not_there where no file is there
fact file.lines(path) gives a stream of texts        # the lines of a file, each without its line end
fact file.list(path) gives a list of texts           # the names in a folder, in order
fact file.glob(pattern) gives a list of texts        # the paths that fit: * and ? within a name, ** through folders
fact file.stat(path) gives a record with kind, size, modified and mode, or none
                                         # kind is "file", "dir" or "link"; modified is a time; mode a text as "644"
fact file.sha256(path) gives a text      # of the bytes of a file, as 64 hexadecimal digits
fact proc.which(name) gives a text or none           # the path of the program that the name would start
fact proc.lines(program) gives a stream of texts     # the lines that a started program writes, as it writes them
```

## Actions

The first argument is written without its name. One in square brackets may be left out.

```text
action proc.run command [folder=] [mask=] [env=] [input=] [pipe=] [ok=] [within=] [output=] [to=] [append=] [errors=]
action proc.read command [folder=] [mask=] [env=] [input=] [pipe=] [ok=] [within=] [errors=] [raw=]
action proc.start command [folder=] [mask=] [env=] [input=] [pipe=] [output=] [to=] [append=] [errors=] [stay=]
action proc.wait program [ok=] [within=]
action proc.stop program [within=] [signal=]
action file.write path text= [append=] [mode=]
action file.copy from to=
action file.move from to=
action file.remove path [recursive=]
action file.mkdir path [mode=]
action file.temp [dir=] [prefix=] [under=] [keep=]
action out.print text [end=]
action out.error text [end=]
action script.fail [message] [status=]
```

### Programs

- `command` is a list of texts, the program and then its arguments. There is no shell to hand
  a text to, so nothing is quoted, split or expanded: a `*` is a star, and `file.glob` gives
  the paths.
- What a file, a program or `file.glob` gave may begin with `-`, and a program would read it
  as an option. Where it becomes an element of a command, write `"--"` before it, for a
  program that takes one: `proc.run ["grep", "-F", word, "--"] + file.glob("*.log")`.
- `proc.run` starts a program and waits for its end. The program has the script's terminal:
  what it writes is seen as it writes it. It gives `{exit_status}`.
- `proc.read` does the same and gives what the program wrote to its standard output, as a
  text without the line ends at its end; `raw=true` keeps them.
- `proc.start` starts a program and does not wait. The program is ended when the run ends:
  `stay=true` leaves it behind. It gives a started program, a record with its `pid`, for
  `proc.wait`, `proc.stop` and `proc.lines`. The program leads a group of processes of its own,
  and what it starts is in that group unless it leaves it. With `output="read"` its lines are
  taken with `for line in proc.lines(p) { }`.
  After a `for` that ended early nothing takes its lines any more, and the program waits at
  its write once the system holds no more for it: stop it then, or give a program that is to
  write on a file, with `to=`.
- `folder` is where the program starts, and a program that is named by a path which is not
  whole, as `./build.sh`, is taken from there, as after a `cd`. `mask` is the mask of the
  step for the files that are made, a text as `"077"`, as after a `umask`: the file of `to`
  and what the programs make. No step sets one for the steps after it. `env` is a record of variables beside the script's; `none` takes one
  away. `input` is a text for its standard input. `pipe` is a list of commands that follow,
  each reading what the one before it wrote.
- `ok` is a list of statuses that are no failure, `[0]` without it. `within` is a duration,
  the longest that the step waits. A `proc.wait` that takes longer fails with `late`, and the
  program runs on: `proc.wait p within=0s` asks whether it still runs.
- `output` is `"show"` or `"drop"`; `errors` is `"show"`, `"drop"` or `"output"`, which puts
  the standard error with the standard output. With `pipe`, that is where the output of the
  step goes, after its last program, and the errors of no program go into the pipe.
  `errors="pipe"` sends them there: what each program before the last writes to its standard
  error goes into the program after it, with its output, so a shell's `a 2>&1 | b` is
  `proc.run ["a"] pipe=[["b"]] errors="pipe"`. `to` is a file for the standard output, added to
  with `append=true`. Its path is the script's, taken from `script.cwd` whatever `folder`
  says.
- `proc.stop` sends `"TERM"`, or the `signal` that is named, to the group of the started
  program, waits for the program and for every process that is left in its group, and sends
  `"KILL"` after `within`, 5 s without it. Where the system does not let the host signal the
  program, as one that `sudo` started, it fails with `refused` and the program runs on.

A step of a program fails with one of these codes, which `failed.code` is in its `else`:

```text
exit          the status is not in ok; failed.result is {exit_status}, and for proc.read also output
signal        a signal ended the program; failed.result is {signal}
late          the step took longer than its within
no_program    the program was not found, or could not be started, as in a folder that is not there;
              for a program that is not there failed.result is {exit_status: 127}, as a shell ends
not_text      what proc.read took is not UTF-8
io            the system refused something else, as a file of to= that cannot be made
```

A command whose program is a shell with `-c` and a text with values in it is an error when the
file is read, `shell_placeholder`: a space, a quote or a `;` in the value would be read as
code. Hand the value over as an argument of its own,
`["sh", "-c", "grep \"$1\" notes", "sh", word]`.

### Files, and what is printed

- `file.write` makes a file hold a text, and no reader sees half of it. `mode` is a text as
  `"755"`, and the file has it before it holds the text.
- `to` of `file.copy` and `file.move` is the path itself, and never a folder to put it in. A
  file that is there is replaced, and a folder is copied with what it holds.
- `file.remove` of what is not there is no failure. A folder that holds something needs
  `recursive=true`. `file.mkdir` makes the folders above as well, and with `mode`, as
  `"700"`, a folder that it makes has that mode, and one that it makes above has no more. A
  folder that was there keeps its mode.
- `file.temp` gives the path of a new file, or of a new folder with `dir=true`, which only
  the one who runs the script can read. Its name begins with `prefix` and goes on as the host
  chooses, and it lies in the folder `under`, or in the system's folder for such files. It is
  removed when the run ends.
- `out.print` and `out.error` write a value as a text with values does, and then a line end,
  or `end`.

An action of a file fails with one of these codes. A fact of a file, as `file.read`, fails
with `not_there` where nothing is at its path:

```text
no_file       a file or a folder that the action needs is not there
io            the system refused something else
```

## Side by side

In a call for each element with `concurrent N` or `parallel N`, the programs write to the
terminal as they run, so their lines may stand mixed, and none of them has a standard input
unless `input=` gives it one. `proc.read`, or `to=` with a file for each, keeps what they
write apart. A run has 64 uses going on at most.

With `parallel`, a use of an action of the file is done on a thread of its own. Such an action
reaches none of `script.input`, `script.lines`, `proc.start`, `proc.wait`, `proc.stop` and
`proc.lines`: hand the use what it needs as an argument, or say `concurrent`.

## Three scripts

A test with a server of its own. The server is ended and the log is removed however the run
ends:

```cotl
# Runs the end-to-end tests against a server of their own.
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

A set of commands. `cotl run tasks.cotl` lists `check`, `test` and `clean`, and
`cotl run tasks.cotl test parse` runs the tests whose names hold `parse`:

```cotl
# Formats, lints and tests: what a change must pass.
action check() {
  _cargo ["fmt", "--check"]
  _cargo ["clippy", "--", "-D", "warnings"]
  test
}

# Runs the tests whose names hold the filter.
action test(filter = "") {
  _cargo ["test"] + (if filter != "" then [filter] else [])
}

# Removes what the build made.
action clean() {
  file.remove "target" recursive=true
}

action _cargo(words: list) {
  proc.run ["cargo"] + words folder=script.dir
}
```

Lines as they come, and the count of what they said:

```cotl
# Follows a log and says each error, until the program ends or ten were seen.
action main(log) {
  let seen = 0
  proc.start ["tail", "-n", "0", "-f", log] output="read" as tail
  for line in proc.lines(tail) where line matches re"(?i)\berror\b" take 10 {
    set seen += 1
    out.print f"{seen}: {line}"
  }
  proc.stop tail
  if seen == 0 { script.fail "no error was seen" status=3 }
}
example {log: "app.log", proc: {lines: ["ok", "ERROR: disk"], start: {pid: 1}}} gives ["proc.start", "out.print", "proc.stop"]
```
