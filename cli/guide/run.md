# cotl run on one page

`cotl run FILE [WORD ...]` runs a script: a file of cotl whose action `main` is done once,
with the words of the command line as its arguments. The language is on the page of
`cotl guide language`. This page is the host: what a script may read and use, how it gets its
arguments, and how it ends. `cotl describe place run` says the same of each name, at length,
and `cotl describe action proc.run` of one.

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

A program that is needed once needs no file. `cotl run -` reads it from the standard input, so
one that reads its own input is given with `-e`. A word behind either is an argument of it:

```text
$ cotl run - notes.md <<'E'
action main(file) {
  let text = file.read(file)
  file.write file text=replace(text, "draft", "final")
}
E
$ git diff --name-only | cotl run -e 'action main() { for f in script.lines { out.print f } }'
```

Write `'E'` with its quotes, or the shell changes the text. Either is a whole file, with its
`action main`. With `-`, a script that reads its input is refused. Its paths begin in the folder
of the command, and it has no `script.path`. `cotl check -` and `cotl effects -` read the same
text.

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
  `serve`, or names another file than `--place`. Where the line is `place run`, `--place
  FILE` is the place instead.
- A text holds 64 MiB here, and a list 1,000,000 elements. For more, raise the `limits` of a
  place on the command line: `cotl describe place run --json | head -1 > big.json`, change the
  numbers in it, and `cotl run --place big.json FILE`. A limit that is left out of the file is
  the lower one of the language, so keep the others. The first line of a file raises none.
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
  passing over those of type `bool`. A parameter of type `list`, or of a type as `[int]`, takes
  every word that is left, and gets one element each time its option is given.
- A word is the text of a `text`, is read as a number for `num` and as a whole one for `int`, as `90s` or `-5m` for
  `duration`, as `2026-12-24T09:00:00Z` for `time` and as JSON for `record`, and must be one of
  the texts of a parameter written as `"a" | "b"`. For a record that the file declares it is
  JSON as well, in which a time is such a text, a duration its seconds and bytes a text in
  base64. No word is `bytes`, `[bool]` or a list of lists: `main` cannot have such a parameter.
- After a word `--`, no word is an option, and that `--` itself is no word of the script. The
  word `-` alone and a number with a `-` before it, as `-4`, are no options either. `--help`
  prints the usage and ends with status 0.
- A last parameter of type `words` takes the words that are left as they are: once the
  parameters before it have their values, a word that begins with `-`, a `--` and a `--help`
  are elements as any other. So a script hands its words on to a program:
  `action test(args: words = []) { proc.run ["cargo", "test"] + args }`. Without `= []` it takes
  one word at the least. The parameters before it have no value after `=`, and are no `bool` and
  no list: `cotl check` warns of an action that no command line can start, `unfit_head`.
- A word that fits nothing, and a parameter without `=` that got no value, end the script
  before it starts, with the usage and status 2.

Options of the tool stand before the file:

```text
cotl run --trace FILE ...           # prints each call before it is done, as FILE:LINE: CALL
cotl run --dry-run FILE ...         # works the run out and does nothing: prints each call that it would make
cotl run --dry-run --assume proc.read='"v1.2"' --assume file.exists=true FILE ...
                                    # in a dry run an action gives none, or what --assume says for it;
                                    # a fact is read, or is what --assume says
cotl run --dry-run --assume 'file.read("a.txt")="red"' FILE ...
                                    # for calls with these arguments; another file.read ends the dry
                                    # run with status 2, where no --assume file.read=... is there
cotl run --dry-run --assume 'proc.read=fails "no repository"' FILE ...
                                    # fails so, as an example says it: the `else` is worked out
cotl run --record last.rec FILE ... # writes down what the run asks and what it is answered
cotl run --replay last.rec FILE     # does that run again from the recording, and nothing outside
cotl try FILE:main                  # works out the action of that name, and does nothing
cotl try FILE:LINE                  # the same for the action on a line; the last line has the units and
                                    # the calls that the run counted
cotl effects FILE                   # lists what the file may start, write, remove and read, with
                                    # `…` for each part of an argument that is computed, and below
                                    # each use what an argument is computed `from`, and what decides
                                    # `by` which value it has or whether the use is made
cotl effects --json FILE > LIST     # keeps that list, for a file that was read and approved
cotl effects --since LIST FILE      # prints what differs since then: `-` gone, `+` added, `~` a use
                                    # that takes what another use gives; status 1 where the list or
                                    # a text is another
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

## The same run once more

A run that `--record` wrote down is done again by `--replay`: each call and each fact gives
what it gave then, no program is started, no file is written, and no `wait` takes time. The
entry and its arguments are those of the recording. The unchanged script prints the same and
ends with the same status.

The script may be changed meanwhile, to look at a value or to mend it. `out.print`,
`out.error`, `out.write` and `script.fail` are its own. Every other call has to be the next call of the
recording, with the same arguments, and a fact has to be one that the run read before that
call. Where the script asks for something else, the replay ends with status 2 and a line
`FILE:LINE: not_recorded: ...` that says what the script asks and what the recording has:
no `else` takes that. The recording holds all that the script read, passwords as well, and
the whole paths of the script and its folders. Only the person can open the file: read it
before you give it to somebody else.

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
fact script.path gives a text            # the path of the script's file; not_there without one
fact script.dir gives a text             # the folder that it lies in
fact script.here gives a text            # the folder of the file that this is written in
fact script.cwd gives a text             # the folder that the script was started in
fact script.os gives "linux" or "macos"
fact script.arch gives "x86_64" or "aarch64"
fact script.tool gives a text            # the path of the cotl that runs the script
fact script.terminal gives a bool        # whether the standard output is a terminal
fact script.input gives a text           # the text of the standard input, to its end
fact script.bytes gives bytes            # the same input as bytes; a script may use both
fact script.lines(idle, raw) gives a stream of texts or none      # the lines of the standard input, each without its line end;
                                         # `script.lines` alone where nothing is given to it
fact env(name) gives a text or none      # a variable of the environment
fact env.names gives a list of texts     # the names of the variables, sorted, without their values
fact clock.now gives a time
fact file.exists(path) gives a bool
fact file.is_dir(path) gives a bool
fact file.read(path, invalid) gives a text        # fails with not_there where no file is there, and with
                                         # bad_input for bytes that are no UTF-8: invalid="replace" puts U+FFFD
fact file.lines(path, invalid, raw) gives a stream of texts   # the lines of a file, each without its line end
fact file.list(path) gives a list of texts           # the names in a folder, in the order of sort;
                                         # `file.list(p) ?? []` where the folder may not be there
fact file.glob(pattern) gives a list of texts        # the paths that fit: * and ? within a name, ** through folders
fact file.stat(path, follow) gives a record with kind, size, modified and mode, or none
                                         # kind is "file", "dir" or "link"; modified is a time; mode a text as "644".
                                         # with follow=true, what a link leads to at last, or none
fact file.bytes(path, from, count) gives bytes    # `from` is a place as in slice, below 0 from the end;
                                         # `count` is the most that are read, so a large file can be read in parts
fact file.sha256(path, from, count) gives a text     # of the bytes of a file, as 64 hexadecimal digits
fact file.hmac_sha256(path, key, from, count) gives bytes      # 32 of them, for a file of any size
fact proc.which(name) gives a text or none           # the path of the program that the name would start
fact proc.lines(program, idle, raw) gives a stream of texts or none     # the lines that a started program writes, as it writes them;
                                         # with idle=1s, none each time that no line came for so long
                                         # raw=true, for each of the three: the lines with their ends
```

## Actions

The first argument is written without its name. One in square brackets may be left out.

```text
action proc.run command [folder=] [mask=] [env=] [inherit_env=] [input=] [from=] [pipe=] [ok=] [within=] [output=] [to=] [errors_to=] [append=] [errors=] [invalid=] [raw=]
action proc.read command [folder=] [mask=] [env=] [inherit_env=] [input=] [from=] [pipe=] [ok=] [within=] [errors_to=] [append=] [errors=] [invalid=] [raw=]
action proc.bytes command [folder=] [mask=] [env=] [inherit_env=] [input=] [from=] [pipe=] [ok=] [within=] [errors_to=] [append=] [errors=]
action proc.start command [folder=] [mask=] [env=] [inherit_env=] [input=] [from=] [input_open=] [pipe=] [output=] [to=] [errors_to=] [append=] [errors=] [invalid=] [stay=]
action proc.write program [text=] [close=] [within=]
action proc.wait program [ok=] [within=] [output=] [raw=]
action proc.stop program [within=] [signal=] [output=] [raw=]
action proc.stop_pid pid [within=] [signal=]
action proc.wait_pid pid [within=]
action file.write path text= [append=] [mode=]
action file.copy from to=
action file.move from to=
action file.remove path [recursive=]
action file.mkdir path [mode=]
action file.temp [dir=] [prefix=] [under=] [keep=]
action out.print text [end=]
action out.error text [end=]
action out.write data
action script.fail [message] [status=]
action ask.confirm title
action ask.text title [initial=] [lines=]
action http.get url [headers=] [ok=] [most=] [within=] [invalid=]
action http.bytes url [headers=] [ok=] [most=] [within=]
action http.send url [method=] [body=] [json=] [headers=] [ok=] [most=] [within=] [invalid=]
action http.save url to= [sha256=] [mode=] [method=] [body=] [json=] [headers=] [ok=] [most=] [within=]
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
  text without the line ends at its end; `raw=true` keeps them, and `invalid="replace"` gives
  U+FFFD for bytes that are no UTF-8, which fail the step otherwise. A `proc.run` with
  `output="keep"` and a `proc.start` with `output="read"` take it too.
- `proc.bytes` gives the bytes of the standard output as they are, for what is no text. `input`
  of each of the four, and `text` of `proc.write`, may be bytes too.
- `output="keep"` and `errors="keep"` of a `proc.run` put what the program wrote into what the
  step gives, beside the status, and show it nowhere:
  `proc.run cmd output="keep" errors="keep" ok=[0, 1] as r` gives
  `{exit_status, output, errors}`, two texts without the line ends at their end. A step that
  fails has them in `failed.result` under the same names, up to there. A `proc.read` takes
  `errors="keep"` too: it gives the output alone, and a failure has the errors. Where no `else`
  takes that failure and the run ends by it, the kept errors are written on the standard error
  before the line of the failure.
- `proc.start` starts a program and does not wait. The program is ended when the run ends:
  `stay=true` leaves it behind. It gives a started program, a record with its `pid`, for
  `proc.write`, `proc.wait`, `proc.stop` and `proc.lines`. The program leads a group of processes of its own,
  and what it starts is in that group unless it leaves it. With `output="read"` its lines are
  taken with `for line in proc.lines(p) { }`.
  After a `for` that ended early nothing takes its lines any more, and the program waits at
  its write once the system holds no more for it: stop it then, or give a program that is to
  write on a file, with `to=`.
- `proc.wait` takes no line away, in the middle of a `for` or before it: what the program writes
  meanwhile is kept, up to the most that a text may hold. The `for` that goes on past that fails
  with `limit`.
- `for line in proc.lines(p, idle=1s) { }` is given `none` each time that it has waited so long
  and no whole line has come, so its steps can look at the time, or `break`. A line of which a
  part has come is given once it is whole.
- `script.lines(idle=1s)` does the same for the standard input.
- With `raw=true` the lines of `file.lines`, `script.lines` and `proc.lines` have their line
  ends as they came, and the last has none where the text ends without one. So a script that
  passes an output on writes it as it was: `out.print line end=""`.
- `proc.stop p output="keep" as r` and `proc.wait p output="keep" as r` give what the program
  wrote and no `for` took as `r.output`, whole or not at all. In a `defer`, where no `for`
  goes through a stream, that is how a script has what its program writes when it is
  interrupted.
- With `input_open=true` the standard input of a started program stays open, and
  `proc.write p text=t` writes to it, with no line end behind the text. `close=true` closes it,
  with a text or without one. `proc.wait` and `proc.stop` close it first, so
  `proc.start ["sort"] input_open=true to=log as p`, then `proc.write p text=t`, then
  `proc.wait p` is a whole script. A program that has ended or reads no more fails the step
  with `io`, and a text that it does not read is waited for, up to `within`. Take what it
  writes between two writes, or give it a file: where the program waits for a reader and the
  run for the program, neither goes on.
- `folder` is where the program starts, and a program that is named by a path which is not
  whole, as `./build.sh`, is taken from there, as after a `cd`. `mask` is the mask of the
  step for the files that are made, a text as `"077"`, as after a `umask`: the files of
  `to` and `errors_to` and what the programs make. No step sets one for the steps after it.
  `env` is a record of variables beside the script's; `none` takes one away, and
  `inherit_env=false` gives the program those of `env` alone. `input` is a text for its standard
  input, and `from` a file for it, of any size and of any bytes. `pipe` is a list of commands
  that follow, each reading what the one before it wrote.
- `ok` is a list of statuses that are no failure, `[0]` without it. `within` is a duration,
  the longest that the step waits. A `proc.run` or a `proc.read` that takes longer ends its
  programs, with all that they started, and fails with `late`. A `proc.wait` that takes longer
  fails with `late`, and the program runs on: `proc.wait p within=0s` asks whether it still runs.
- `output` is `"show"`, `"drop"` or `"keep"`; `errors` is `"show"`, `"drop"`, `"keep"` or `"output"`, which puts
  the standard error with the standard output. With `pipe`, that is where the output of the
  step goes, after its last program, and the errors of no program go into the pipe.
  `errors="pipe"` sends them there: what each program before the last writes to its standard
  error goes into the program after it, with its output, so a shell's `a 2>&1 | b` is
  `proc.run ["a"] pipe=[["b"]] errors="pipe"`. `to` is a file for the standard output and
  `errors_to` one for the standard error, both added to with `append=true`; for one file of
  both, write `to=log errors="output"`. The paths of `from`, `to` and `errors_to` are the
  script's, taken from `script.cwd` whatever `folder` says.
- One place for each: a step with `input` and `from`, with `output` and `to`, or with `errors`
  and `errors_to`, fails with `bad_arguments`.
- `proc.stop` sends `"TERM"`, or the `signal` that is named, to the group of the started
  program, waits for the program and for every process that is left in its group, and sends
  `"KILL"` after `within`, 5 s without it. Where the system does not let the host signal the
  program, as one that `sudo` started, it fails with `refused` and the program runs on.
- `proc.stop_pid` does the same to one process by its number, for a program that this run did
  not start: `proc.stop_pid int(file.read("app.pid"))`. It ends that process alone, neither its
  group nor what it started, and gives `{}`. Where no such process runs it is done at once. It
  may stand in a `defer`.
- `proc.wait_pid` waits for the end of such a process and does nothing to it. Past `within` it
  fails with `late`, and the process runs on: `proc.wait_pid pid within=0s` asks whether it
  still runs.

A step of a program fails with one of these codes, which `failed.code` is in its `else`:

```text
exit          the status is not in ok; failed.result is {exit_status}, with output for proc.read and proc.bytes, and
              with what was kept, output or errors
signal        a signal ended the program; failed.result is {signal}, and the same texts
late          the step took longer than its within
no_program    the program was not found, or could not be started, as in a folder that is not there;
              for a program that is not there failed.result is {exit_status: 127}, as a shell ends
no_file       the file of from= is not there; nothing was started
http_status   the status of an answer is not 200 to 299 and not in ok=: failed.result has it
unreachable   no whole answer came: no such host, no connection, a certificate that is not accepted
not_text      what proc.read or http.get took, or output="keep", is not UTF-8: invalid="replace" gives U+FFFD, as kept errors have it;
              also a line that the program of a pack wrote
io            the system refused something else, as a file of to= that cannot be made, or a
              proc.write to a program that has ended
```

A command whose program is a shell with `-c` and a text with values in it is an error when the
file is read, `shell_placeholder`: a space, a quote or a `;` in the value would be read as
code. Hand the value over as an argument of its own,
`["sh", "-c", "grep \"$1\" notes", "sh", word]`.

### Questions to the person

`ask.confirm "Delete it?"` shows `Delete it? [y/N] ` at the terminal of the script, and goes on
for `y` or `yes`. A no, an empty line and Ctrl+D fail with `cancelled`, which `retry` does not
repeat. `ask.text "Name" initial="main" as name` gives the line that the person types, and the
`initial` for an empty one. With `lines=true` the answer may have several lines: Ctrl+D at the
beginning of a line ends it, and before anything was typed takes it back. In cotty a client may
still ask for one line alone, so do not count on several. A system limits a line that is typed,
macOS to 1,023 bytes: a longer text comes from a file, from the standard input, or from an
editor that the script opens, as `proc.run ["vi", draft]` with a `file.temp`. Neither reads the standard input or writes the standard output.
Without a terminal, as in CI or in most tools in which an agent runs commands, both fail with
`not_there`. Where such a tool gives a terminal, the question waits there. Give the script a
parameter that leaves the question out, as `action main(yes: bool = false)` with
`if not yes { ask.confirm "Delete it?" }`.

### Requests over the network

- `http.get url as got` gives `{status, url, headers, body}`, and `got.body` is a text:
  `json.parse(got.body)` reads JSON. `http.bytes` gives the body as bytes. Begin the address
  with `https://` or `http://`, and put a part of it in by `url.encode(x)`.
- `http.send url json=x` sends the JSON of a value, and `body=` a text or bytes. Without
  `method=` it is a `POST`; `"PUT"`, `"PATCH"` and `"DELETE"` are the others.
- `http.save url to=path` writes the body to a file, which has its name only once all has come.
  With `sha256=` the content is held to that first.
- `headers={authorization: f"Bearer {token}"}` adds headers, and one that is `none` is left
  out. The names of `got.headers` have small letters: `got.headers["content-type"]`.
- A status outside 200 to 299 fails the step with `http_status`, unless `ok=[404]` names it.
  `failed.result` then has `status`, `headers` and the begin of the `body`, 64 KiB at most. Where no whole
  answer came, the step fails with `unreachable`. `retry 3 wait 2s` asks again after either.
- A step has 60 s in all, and `http.save` has 10 minutes: `within=5s` says another time.
- A `GET` follows up to ten redirects. On another host the headers of the file stay behind, but for
  `accept`, `accept-encoding`, `accept-language` and `user-agent`, so a key does not go along.
- `http_proxy`, `https_proxy` and `no_proxy` are heeded, and `SSL_CERT_FILE` names other roots
  than those of the system. The certificate of a host is always held to account.
- A place may say with `hosts` which hosts a script reaches. That bounds these actions, and no
  program that the script starts.

### Files, and what is printed

- `file.write` makes a file hold a text, or bytes, and no reader sees half of it. `mode` is a text as
  `"755"`, and the file has it before it holds the text.
- `to` of `file.copy` and `file.move` is the path itself, and never a folder to put it in. A
  file that is there is replaced, and a folder is copied with what it holds. `file.copy`
  follows a link that it is given, and `file.move` moves the link. A file is not copied or
  moved onto itself, nor a folder copied to a path in itself: each fails with `io`, and
  nothing is changed.
- `file.remove` of what is not there is no failure. A folder that holds something needs
  `recursive=true`. `file.mkdir` makes the folders above as well, and with `mode`, as
  `"700"`, a folder that it makes has that mode, and one that it makes above has no more. A
  folder that was there keeps its mode.
- `file.temp` gives the path of a new file, or of a new folder with `dir=true`, which only
  the one who runs the script can read. Its name begins with `prefix` and goes on as the host
  chooses, and it lies in the folder `under`, or in the system's folder for such files. It is
  removed when the run ends.
- `out.print` and `out.error` write a value as a text with values does, and then a line end,
  or `end`. `out.write` writes bytes as they are, with nothing behind them.

An action of a file fails with one of these codes. A fact of a file, as `file.read`, fails
with `not_there` where nothing is at its path:

```text
no_file       a file or a folder that the action needs is not there
io            the system refused something else
```

## Side by side

In a call for each element with `concurrent N` or `parallel N`, the programs write to the
terminal as they run, so their lines may stand mixed, and none of them has a standard input
unless `input=` or `from=` gives it one. `proc.read`, or `to=` with a file for each, keeps what they
write apart. A run has 64 uses going on at most.

With `parallel`, a use of an action of the file is done on a thread of its own. Such an action
reaches none of `script.input`, `script.bytes`, `script.lines`, `proc.start`, `proc.write`, `proc.wait`,
`proc.stop`, `proc.lines`, `ask.confirm` and `ask.text`: hand the use what it needs as an
argument, or say `concurrent`.

## Actions from a program

A script may use the actions of a program that you wrote, as one that keeps a database open.
The file of a pack names the program and what its actions take, and the script names that
file after its place, by a path from its own folder:

```json pack=db
{"pack": "db", "version": 1, "program": ["python3", "./db.py"],
 "actions": [{"name": "db.query", "main": "sql", "effect": ["reads"],
   "params": {"type": "object", "required": ["sql"],
     "properties": {"sql": {"type": "string"}, "values": {"type": "array"}}},
   "gives": {"type": "array"}}]}
```

```cotl file=orders.cotl
place run pack "db.json"

# Prints the orders of a customer.
action main(customer) {
  db.query "select id, total from orders where customer = ?" values=[customer] as orders
  for order in orders { out.print f"{order.id}: {order.total}" }
}
```

- The first use of one of its actions starts the program, and it ends after the last deferred
  step: its input is closed, TERM follows after 5 s, and KILL 5 s later.
- It speaks the protocol of `cotl guide serve`: it says `hello`, is told each use as a `call`,
  and says `done` or `failed` with the number of the call. What it says with `failed` is the
  failure of the step. It is told that no event is watched, and says none.
- A fact of the pack with `"stream": true` gives its elements one at a time to a `for`, as
  `proc.lines` does, which suits a result of many rows. No other fact of the pack is there.
- A program that is not found fails the use with `no_program`, and one that ends or says no
  `hello` within 5 s with `refused`. It is not started again in that run.
- An element of `program` that begins with `./` or `../` is a path from the folder of the
  pack's file. The others are given as they are.
- `cotl run --pack FILE` names a pack on the command line. With `--place FILE` only those are
  taken, so that a script cannot bring a program to a place that you narrowed.
- `cotl effects` prints the program with each use. `cotl check`, `cotl try` and a dry run start
  none. A call with `parallel` reaches no such action, and one with `concurrent` does.

## Three scripts

A test with a server of its own. The server is ended and the log is removed however the run
ends:

```cotl
# Runs the end-to-end tests against a server of their own.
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
