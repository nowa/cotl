---
title: "Standard packs"
weight: 100
group: tool
description: "The packs clock, env, file, files, proc, out and script: every fact and action, and how each fails."
---

## The standard packs

| Pack | Name | Is | Gives |
|---|---|---|---|
| `clock` | `clock.now` | A fact | The time now. |
| | `clock.at` | An event, asked for a time of day as `"08:30"` | Set off at that time of each day, with the field `time`. |
| | `clock.tick` | An event, asked for a duration | Set off each time that duration has passed, with the field `time`. |
| `env` | `env(name)` | A fact, with the effect `reads` | A variable of the host's environment, or `none`. |
| | `env.names` | A fact, with the effect `reads` | The names of the variables of the host's environment, in the order that `sort` gives, and none of their values. |
| `file` | `file.exists(path)` | A fact, with the effect `reads` | Whether a file or a folder is there. |
| | `file.read(path, invalid?)` | A fact, with the effect `reads` | The text of a file, up to the limit of a text. |
| | `file.list(path)` | A fact, with the effect `reads` | The names in a folder, in the order that `sort` gives. |

- A host mounts each of them or not. A host may give `file` a folder to stay within, or `env` a list of names; a use outside them fails with `refused`. `env.names` then gives the names of that list alone.
- `env.names` leaves out a name that is not UTF-8. A value is read by its name, `env("HOME")`, so `cotl effects` still lists which variables a file reads.
- `file.read` fails with `not_there` where no file is there, with `bad_input` where the file is not UTF-8, and with `limit` past the limit of a text. `file.list` fails with `not_there` where no folder is there. What the system does not let a fact read fails with `refused`.
- With `invalid="replace"`, `file.read` gives U+FFFD where the file is no UTF-8: one for a character that was begun and not completed, and one for each other byte. The limit of a text is of the text with what was put in. `invalid="fail"` is as without it.
- An event of the clock whose time passed while the host did not run is not made up for.
- Version 0 has no standard pack that starts a program, writes a file or reaches the network. A host that does such things gives actions of its own for them, as `cotl run` gives those of the packs below.

## The pack proc

| Name | Is | Gives |
|---|---|---|
| `proc.run` | An action; `command` is its main argument | `{exit_status}`, and with `"keep"` also `output`, `errors` or both |
| `proc.read` | An action; `command` is its main argument | The text that the program wrote to its standard output |
| `proc.bytes` | An action; `command` is its main argument | The bytes that the program wrote to its standard output, as they are |
| `proc.start` | An action; `command` is its main argument | A started program: a record with `pid` |
| `proc.write` | An action; `program` is its main argument | Nothing. It writes a text, or bytes, to the standard input of a started program |
| `proc.wait` | An action; `program` is its main argument | `{exit_status}`, when the started program has ended; with `output="keep"` also `output` |
| `proc.stop` | An action; `program` is its main argument | `{exit_status}`, or `{signal}` when a signal ended it; with `output="keep"` also `output` |
| `proc.stop_pid` | An action; `pid`, a whole number, is its main argument | `{}` |
| `proc.wait_pid` | An action; `pid`, a whole number, is its main argument | `{}` |
| `proc.which(name)` | A fact | The path of the program that a command with that name would start, or `none` |
| `proc.lines(program, idle?, raw?)` | A fact, a stream | The lines that a started program writes to its standard output, one at a time as they come, each without its line end, or with it by `raw=true`, and with `idle` also `none` |

The effect of the first four is `starts`, of `proc.write` it is `feeds`, of `proc.stop` and `proc.stop_pid` it is `signals`, and of `proc.which` and `proc.lines` it is `reads`. The parameters that name a file have an effect of their own: `from` has `reads`, and `to` and `errors_to` have `writes`.

| Parameter | Of | Type | Meaning |
|---|---|---|---|
| `command` | `run`, `read`, `bytes`, `start` | A list of texts, not empty | The program and its arguments. A program without a `/` in its name is looked for in the `PATH` that the program gets. One whose name has a `/` and does not begin with one is taken from the folder that the program starts in, as a shell takes `./build.sh` after a `cd`: the host makes that path whole before the start. A program that the system runs itself is handed its name as it is written; a file that is started through its first line, as a script with `#!/bin/sh`, is handed its whole path, as it is when it is found in `PATH`. |
| `folder` | `run`, `read`, `bytes`, `start` | A text | Where the program starts. Without it, `script.cwd`. |
| `env` | `run`, `read`, `bytes`, `start` | A record | Variables beside those of the script's environment. A value that is `none` takes the variable away. |
| `inherit_env` | `run`, `read`, `bytes`, `start` | A bool | With `false`, the program gets the variables of `env` and no other. Without it, `true`. |
| `mask` | `run`, `read`, `bytes`, `start` | A text | The mask of the step for the files that are made, in octal digits up to `"777"`, as `"077"`: the bits of a mode that a new file does not get, be it the file of `to` or of `errors_to`, or one that a program of the step, or what it starts, makes. A file of `to` or of `errors_to` that was there keeps its mode. Without it, the script's. |
| `input` | `run`, `read`, `bytes`, `start` | A text, or bytes, which are written as they are | Its standard input. Without it, the script's for `run`, and none for the others, nor for `run` in a script that names `script.input`, `script.bytes` or `script.lines`, or that was [read from it](run.md#a-script-without-a-file). |
| `from` | `run`, `read`, `bytes`, `start` | A text | A file for the standard input, in place of `input`. One that is not there fails the step with `no_file`, before any program is started. |
| `input_open` | `start` | A bool | With `true`, the standard input stays open, and the run writes to it with `proc.write`. It stands in place of `input` and `from`. |
| `pipe` | `run`, `read`, `bytes`, `start` | A list of commands | Programs that follow: each reads what the one before it wrote. What the step shows, takes or writes to a file is of the last. |
| `ok` | `run`, `read`, `bytes`, `wait` | A list of whole numbers | The statuses that are not a failure. Without it, `[0]`. |
| `within` | `run`, `read`, `bytes`, `write`, `wait`, `stop`, `stop_pid`, `wait_pid` | A duration | The longest that the step waits. See below. |
| `output` | `run`, `start`, `wait`, `stop` | `"show"` or `"drop"`, for `run` also `"keep"`, and for `start` also `"read"`; for `wait` and `stop` `"keep"` alone | Where the standard output goes: to the script's, nowhere, into what the step gives, or to the run, which takes it with `proc.lines`. Without it, `"show"`. Of a `wait` and a `stop`, see below. |
| `to` | `run`, `start` | A text | A file for the standard output, in place of `output`. It is made anew, or added to with `append=true`. |
| `errors_to` | `run`, `read`, `bytes`, `start` | A text | A file for the standard error, in place of `errors`, made or added to as that of `to` is. |
| `append` | `run`, `read`, `bytes`, `start` | A bool | With `true`, the files of `to` and `errors_to` are added to, and not made anew. |
| `errors` | `run`, `read`, `bytes`, `start` | `"show"`, `"drop"`, `"output"` or `"pipe"`, and for `run`, `read` and `bytes` also `"keep"` | Where the standard error goes. `"output"` puts it with the standard output, in the order of writing. `"keep"` shows it nowhere and hands it to the script: see below. `"pipe"` is of a step with `pipe`, and puts that of each program before the last into the program after it. Without it, `"show"`. |
| `invalid` | `run`, `read`, `start` | `"fail"` or `"replace"` | What is done with bytes of the output that are no UTF-8. `"fail"` without it. A `run` without `output="keep"` and a `start` without `output="read"` do not take it. |
| `raw` | `run`, `read`, `wait`, `stop` | A bool | With `true`, the texts that the step gives are as they were written, with their line ends. A `run`, a `wait` or a `stop` that keeps nothing does not take it. |
| `stay` | `start` | A bool | With `true`, the program is not ended with the run. |
| `program` | `write`, `wait`, `stop` | A started program | What `proc.start` gave in this run. Another record is `bad_arguments`. |
| `pid` | `stop_pid`, `wait_pid` | A whole number | The number of the process, from 2 to 2,147,483,647. |
| `text` | `write` | A text | What is written, as it is: no line end is put behind it. |
| `close` | `write` | A bool | With `true`, the input is closed once the text is written, and the program reads its end there. |
| `signal` | `stop`, `stop_pid` | A text | The signal to send first, as `"INT"`. Without it, `"TERM"`. |

- **`proc.run`** fails with `exit` when the status is not in `ok`, with `{exit_status}` as the failure's `result`.
- **`proc.read`** fails in the same way, and the `result` also has `output`, the text up to there. The text must be UTF-8, or the step fails with `not_text`. A text over the limit of a text ends the program, and the step fails with `limit`.
- **`proc.bytes`** takes what `proc.read` takes but for `raw` and `invalid`: no line end is taken off, and the output need not be a text. The `output` in the `result` of a failure is the bytes that were read. The standard error that `errors="keep"` keeps is a text here too.
- **What is kept.** With `output="keep"` a `proc.run` gives the text of the standard output as `output`, and with `errors="keep"` that of the standard error as `errors`, beside `exit_status`. A field that was not asked for is not there. Both texts are without the line ends at their end, as that of `proc.read` is, unless the step says `raw=true`. `output` must be UTF-8, or the step fails with `not_text`, unless it says `invalid="replace"`. In `errors` what is no UTF-8 is given as U+FFFD, in the way that `invalid="replace"` says: it is a text for a person, and a program that did its work does not fail the step by it. A text over the limit of a text, of either, ends the program, and the step fails with `limit`. When the step fails, the `result` of the failure has what was kept up to there under the same names, also beside a `signal` and after `late`. With `errors="output"`, what is kept as `output` holds both.
- **Bytes that are no UTF-8.** With `invalid="replace"`, U+FFFD stands where bytes are no UTF-8, and the step or the fact does not fail for them: one for a character that was begun and not completed, and one for each other byte. So the bytes `61 ff ff 62` give `a`, two of them and `b`, and `61 e4 b8 62` give `a`, one and `b`. It is the same in whatever pieces the bytes come. It is an argument of `proc.read`, of `proc.run` with `output="keep"`, of `proc.start` with `output="read"`, of `file.read` and of `file.lines`. The limit of a text is of the text with what was put in. Without it, or with `invalid="fail"`, they fail as is said at each. `script.input` and `script.lines` have no such argument and fail as before.
- **`proc.read` with `errors="keep"`** shows the standard error nowhere, as `proc.run` does. When the step fails, the failure's `result` has it as `errors`, beside `output`. When it is done it gives the text of the output alone, and what stood in the errors is gone: a script that wants it then as well takes `proc.run` with both kept.
- **`proc.start` keeps nothing,** since the errors of a program that runs beside the run would wait for a reader, and the program with them. It has `errors_to`, or `output="read" errors="output"`.
- **One place for each.** `input`, `from` and `input_open=true` are three ways to give one thing, and so are `output` and `to`, and `errors` and `errors_to`. A step with two of one kind is `bad_arguments`. So is one whose `to` and `errors_to` are the same file, by any name: each would write over the other. `to=PATH errors="output"` writes both into one file, in the order of writing.
- **`from`** hands the file itself to the program, so its size does not matter, and it need not be a text. A named pipe keeps the step waiting until something opens it to write, and `within` counts that time.
- **With `inherit_env=false`** the rule for a program without a `/` in its name holds as it stands: it is looked for in the `PATH` that the program gets. Where `env` has none, that is the system's own, `/bin` and `/usr/bin`, as with `env -i`, and never the script's. `env={PATH: env("PATH")}` hands that one on.
- **With `pipe`,** `input` and `from` are the first program's, and so is what `proc.write` writes. `folder`, `env`, `inherit_env`, `mask`, `errors` and `errors_to` are those of each, and `errors="keep"` keeps what all of them wrote, in the order of writing: with `errors="output"`, what any of them writes to its standard error goes where the step's output goes. With `errors="pipe"`, what a program before the last writes to its standard error goes into the program after it, with its output and in the order of writing, as a shell's `a 2>&1 | b` has it; that of the last program is shown, as without `errors`. A step without `pipe` that says `errors="pipe"` fails with `bad_arguments`. `within` is the time of all together. The step fails when any of the programs ends with a status that is not in `ok`, and the `exit_status` is that of the last one that did. A program before the last that the signal PIPE ended is no failure: the one after it had read enough, as `head` has after its lines.
- **`within`.** A `run` or a `read` that takes longer ends its programs, with [all that they started](run.md#the-run-and-its-end), and fails with `late`. A `wait` that takes longer fails with `late`, and the program runs on. `proc.stop` sends its signal to the program's process group, waits for the end of its programs and of every process that is left in the group, up to `within`, 5 s without it, and then sends KILL to the group.
- **`proc.stop`** of a program that has ended gives what it ended with, and does not fail. Where the system refuses its signal, it fails with `refused` and the program runs on, as [The run and its end](run.md#the-run-and-its-end) says of a program that the host cannot end.
- **`proc.stop_pid`** ends a program by the number of its process, for one that this run did not start, as a service that writes its number into a file. It ends that process alone, and neither its process group nor what it started. `signal`, `within` and the KILL after it are as for `proc.stop`, and it fails with `refused` where the system refuses the signal. The host takes hold of the process when the step begins and signals that process alone, so a number that another process gets while the step waits ends nothing else; a number that was given anew before the step cannot be told. Where no such process is there, or where it has ended and its parent has not yet asked for its status, the step is done at once. It gives an empty record, since only its parent learns how a process ended. A number below 2, one above 2,147,483,647, and that of the host itself fail with `bad_arguments`. It may stand in a `defer`, and its effect is `signals`.
- **`proc.wait_pid`** waits for the end of a program by the number of its process, for one that this run did not start. It sends no signal. Without `within` it waits as long as the process runs. Past `within` it fails with `late` and the process runs on, so `within=0s` asks whether it still runs. Which process it is, when the step is done at once, the empty record that it gives and the numbers that fail with `bad_arguments` are as for `proc.stop_pid`: the host takes hold of the process when the step begins, and a number that another process gets meanwhile is not waited for. It fails with `io` where the system does not let the host look at the process. It may stand in a `defer`, and it has no effect.
- **`proc.lines`** gives the lines of a program that was started with `output="read"`, and fails with `not_there` for another. A `for` over it takes each line when the program has written it, and ends when the program has closed its output; a second `for` goes on with the lines that the first left. With `errors="output"` the lines of both are given, in the order of writing, and with `pipe` those of the last program. A line that is not UTF-8 fails the `for` with `bad_input`, and one over the limit of a text with `limit`. The status of the program is `proc.wait`'s to give, and a `for` that ends early leaves the program running until `proc.stop`, or until the end of the run. With `idle=1s` the `for` is given `none` each time that it has waited so long and no whole line has come. The time runs from when the `for` begins to wait: what its steps take is not counted, and lines that are there come first. A line of which a part has come stays where it is, and is given when it is whole, or when the program has closed its output. An `idle` of no time or less is `bad_arguments`. `none` counts as an element for `take`, and `where line != none` leaves it out, so the steps are the place to look at it. What the program writes while no `for` takes it waits for the next `for`, and the program waits at its write once the system holds no more for it. So a program that is to run on after its first lines were read writes to a file, with `to`. A `proc.wait` takes no line away. While it waits, the host goes on reading what the program writes, so that the program does not wait for a reader, and keeps it for a `for`: for one that is in the middle of the lines, and for one that begins later. After the first `proc.wait` the host also does so whenever no `for` is in the middle of the lines. It keeps whole lines, as much as a text may hold, and lets go of what comes after those. The `proc.wait` does not fail by it: a `for` is given what was kept, and fails with `limit` only where it goes on to what was let go. `proc.stop` drops what was not taken, unless it says `output="keep"`, and a `for` after it has no line.
- **Lines with their ends.** With `raw=true`, each line of `proc.lines`, `file.lines` and `script.lines` has its line end as it came, `\n` or `\r\n`, and the last has none where the text ends without one. So all the lines joined are the text. The limit of a text is of the line with its end.
- **What a program wrote and nobody took.** With `output="keep"`, `proc.stop` and `proc.wait` give an `output` as well: the whole text that the program wrote to its standard output and that no `for` has taken, or an empty text. A `for` after it has no line. As for `proc.run`, the text is without the line ends at its end, unless the step says `raw=true`.
  - It is for a program that was started with `output="read"`, and `bad_arguments` for another.
  - A text that is not UTF-8 fails with `not_text`, unless the program was started with `invalid="replace"`.
  - Where the text is over the limit of a text, or where some of it was let go over that limit before, the step fails with `limit` and never gives a part.
  - By either of these two the program has ended all the same, and the failure's `result` says how. Where `proc.wait` fails with `exit` or `signal`, the `result` has the `output` as well. Where it fails with `late`, the program runs on and nothing is taken.
  - In a `defer`, where no `for` goes through a stream, this is how a script has what a program writes when a signal ends it.
- **`proc.write`** writes `text` to the standard input of a program that was started with `input_open=true`. It is done when the system has taken the whole text, which does not say that the program has read it. Once the system holds no more, it waits for the program; past `within` it fails with `late`, and a part of the text may have been written. A program that has ended, or has closed its input, fails the step with `io`, which an `else` takes: it does not end the run, as an output that nobody reads does. `proc.write p close=true` closes the input and writes nothing. A use with neither `text` nor `close=true` is `bad_arguments`, and so is one for a program whose input is not open, or no longer.
- **An input that was left open.** `proc.wait` and `proc.stop` close it first, since the run writes nothing while it waits, and a program as `sort` ends at the end of its input. It stays closed where the wait ended with `late`. A script that wants to know whether something comes, and to write on, takes `proc.lines` with `idle`. The end of the run closes every input that is open.
- **A program that a signal ended** fails its step with `signal`, and the `result` is `{signal}`, the signal's name.
- **A program that is not found,** or that the system does not let start, fails the step with `no_program`. For a program that is not there, the failure's `result` is `{exit_status: 127}`, the status that a shell ends with there, so a script that does not take the failure ends with 127. A start that fails otherwise, as in a folder that is not there, has no `result`, and such a script ends with 1.

## The pack files

| Name | Is | Gives |
|---|---|---|
| `file.is_dir(path)` | A fact | Whether a folder is there. |
| `file.stat(path, follow?)` | A fact | `{kind, size, modified, mode}`, or `none` when nothing is there. `kind` is `"file"`, `"dir"` or `"link"`, `modified` a time, `mode` a text as `"644"`. A link is told of itself; with `follow=true`, what it leads to at last is told, and `none` where nothing is there. |
| `file.glob(pattern)` | A fact | The paths that fit, in order. `*` and `?` stay within one name, `**` goes through folders, and a name that begins with a dot fits only a pattern part that does. `**` follows no link and goes into no folder whose name begins with a dot, and at the end of a pattern it is every name below, as `**/*` is. |
| `file.lines(path, invalid?, raw?)` | A fact, a stream | The lines of a file, one at a time, each without its line end, or with it by `raw=true`. It fails as `file.read` does, but that the limit of a text is of each line. |
| `file.bytes(path, from?, count?)` | A fact | The bytes of a file. `from` is the place where they begin, as in `slice`: a negative one counts from the end, and one past an end is that end, so a `from` behind the file gives `x""`. `count` is the most bytes that are read, and a file that ends before gives what there is; one below zero fails with `bad_arguments`. The limit is of what is read, so a short part of a very large file can be had. `from` is for a regular file, and fails with `bad_input` for any other. It fails as `file.read` does otherwise. |
| `file.sha256(path, from?, count?)` | A fact | The SHA-256 of the bytes of a file, as 64 hexadecimal digits in lower case. `from` and `count` say which part, as in `file.bytes`, and `count` may be more than a value may hold. It fails with `not_there` where no file is there, and as `file.bytes` does for `from` and `count`. |
| `file.hmac_sha256(path, key, from?, count?)` | A fact | The HMAC-SHA-256 of the bytes of a file, as 32 bytes: what `hash.hmac_sha256(file.bytes(path), key)` gives, for a file of any size. `key` is bytes. `from`, `count` and the failures are those of `file.sha256`, and no message says the key. |
| `file.write` | An action; `path` is its main argument; also `text`, `append`, `mode` | Nothing. The file holds the text. `text` may be bytes, which are written as they are. Without `append`, it is written beside the file and put in its place, so no reader sees half of it. With `mode`, the file has that mode afterwards, and has it before it holds the text: a new file is made for the person alone and given its mode, and then written. Without `mode`, a file that was there keeps its mode, and a new one has the system's. Where the path is a link, the file that it leads to is the one written. |
| `file.copy`, `file.move` | Actions; `from` is their main argument; also `to` | Nothing. `to` is the path of the copy, or of the thing after its move, and never a folder to put it in. A file at `to` is replaced where both are files; anything else at `to` is a failure, `io`. A folder is copied with what it holds, and a link in it as the link that it is. `file.copy` follows a link at `from`, and copies the file or the folder that it leads to; `file.move` moves the link itself. A file is not copied or moved onto itself, by its path or by another name of the same file, and a folder is not copied to a path in itself: each is a failure, `io`, and nothing is changed. |
| `file.remove` | An action; `path` is its main argument; also `recursive` | Nothing. What is not there is no failure. A folder that holds something needs `recursive=true`. |
| `file.mkdir` | An action; `path` is its main argument; also `mode` | Nothing. The folders above it are made too, and one that is there is no failure. With `mode`, a text as `"700"`, a folder that is made here has that mode, and is made with no more than it. A folder above it that is made here has no more than the mode either, and is the person's to write and to enter. A folder that was there keeps its mode, with `mode` and without it: it holds what is not this step's, where a file that `file.write` writes is made anew. Without `mode`, a new folder has the system's. |
| `file.temp` | An action; `dir`, `prefix`, `under`, `keep` | The path of a new file, or of a new folder with `dir=true`. Its name begins with `prefix`, and it lies in the folder `under`, or in the system's folder for such files. It is removed when the run ends, unless `keep=true`. |

`file.sha256` and `file.hmac_sha256` read a file in pieces, without holding it, and a signal ends the reading between two of them. A signature often stands at the end of what it signs, so `count` leaves it out:

```cotl
action main(path: text, key_file: text) {
  let size = file.stat(path).size
  if size < 32 { fail "the signature does not fit" }
  let signed = file.hmac_sha256(path, key=file.bytes(key_file), count=size - 32)
  if not hash.same(signed, file.bytes(path, from=-32)) { fail "the signature does not fit" }
}
```

The effect of the facts is `reads`, of `file.remove` it is `removes`, and of the other actions it is `writes`.

## The packs out and script

| Name | Is | Gives |
|---|---|---|
| `out.print` | An action; `text` is its main argument; also `end` | Nothing. The text is written to the standard output, and then `end`, which is a line end without it. |
| `out.error` | An action, with the same parameters | The same, to the standard error. |
| `out.write` | An action; `data` is its main argument, and takes bytes alone | Nothing. The bytes are written to the standard output as they are, with no line end. |
| `script.fail` | An action; `message` is its main argument; also `status` | Nothing: it always fails, and its `gives` is `false`. The failure has the code `failed`, the message, which is empty without one, and `{exit_status}` as its `result`: `status`, a whole number from 1 to 255, or 1 without it. It is final, so a `retry` does not use the action again. So the script ends with that status where no step takes the failure. Another `status` is `bad_arguments`. |
| `script.path`, `script.dir` | Facts | The path of the script's file, and the folder it lies in. A script [without a file](run.md#a-script-without-a-file) has the folder in which it was started, and no path: `script.path` fails with `not_there`. |
| `script.here` | Fact | The folder of the file in which this name is written, where the paths of that file's own `use` begin. In the file of the script it is `script.dir`, and in a file taken with `use` it is the folder of that file, which so reads what lies beside it: `file.read(path.join(script.here, "table.txt"))`. |
| `script.tool` | A fact | The path of the program that runs the script, which is `cotl`, as it was when the run began. `[script.tool, "run", PATH]` starts another script with it, whatever `PATH` holds. |
| `script.cwd` | A fact | The folder that the script was started in. |
| `script.os`, `script.arch` | Facts | `"linux"` or `"macos"`; `"x86_64"` or `"aarch64"`. |
| `script.terminal` | A fact | Whether the standard output is a terminal. |
| `script.input` | A fact | The text of the standard input, to its end. The host reads it at the first use and keeps it, so every use gives the same text. Lines that `script.lines` took before that use are not in it. In a script that names `script.input`, `script.bytes` or `script.lines`, a program that is started without `input`, `from` and `input_open=true` has no standard input, before that use as after it. |
| `script.bytes` | A fact | The bytes of the whole standard input. It reads the same input as `script.input`, and a script may use both: where `script.input` fails since the input is no UTF-8, the bytes are still to be had. What `script.lines` took before is not in it. |
| `script.lines(idle?, raw?)` | A fact, a stream | The lines of the standard input that have not been read, one at a time as they come, each without its line end. `idle` and `raw` are as for `proc.lines`. After a use of `script.input` or `script.bytes` there are none. |

- `out.print` and `out.error` take any value that a text with values takes, and write it as such a text does. Bytes are none of these: `out.write` writes them.
- The effect of `out.print`, `out.error` and `out.write` is `prints`, and of `script.input`, `script.bytes` and `script.lines` it is `reads`. `script.fail` has none.
- A fact of this host that cannot be read fails with a [code of a value](values.md), as `file.read` does: `script.input` fails with `bad_input` where the input is not UTF-8, and with `limit` past the limit of a text. `script.lines` fails so at a line that is not UTF-8 or is over that limit.

## The pack ask

| Name | What it is | What it gives |
|---|---|---|
| `ask.confirm` | An action; `title` is its main argument | Nothing. Where the person says no, it fails with `cancelled` |
| `ask.text` | An action; `title` is its main argument, and `initial` and `lines` may be given | The text that the person types: one line, or with `lines=true` several |

```cotl
action clean(folder, yes: bool = false) {
  if not yes { ask.confirm f"Delete everything in {folder}?" }
  file.remove folder recursive=true
}
```

- **The question is asked at the terminal.** The host writes it to the terminal that the script runs in, and reads the answer there. It takes nothing from the standard input and writes nothing to the standard output, so a script whose input or output is a pipe can ask as well.
- **Without a terminal it fails with `not_there`,** as in a scheduled job, in CI, or in a command tool of an agent that gives none, and never counts as a yes. Where such a tool gives a terminal, the question stands there until it is answered or the script is ended. A script that is to run with nobody there has a parameter of its own for it, as above. The host has no option that says yes to every question: each question of the script would be worth nothing with it.
- **`ask.confirm`** shows `TITLE [y/N] `. `y` and `yes` are a yes, `n`, `no` and an empty line are a no, in small letters or capitals, and after anything else it asks again.
- **`ask.text`** shows `TITLE: `, or with an `initial` `TITLE [INITIAL]: `, where an empty line takes the `initial`. Without one, an empty line gives an empty text. The text has no line end. What the person types is shown, so this is no way to ask for a password. The host changes no setting of the terminal: where a program that was killed left it so that Enter ends no line, `stty sane` puts it right.
- **Several lines** are asked for with `ask.text "What changed?" lines=true as message`. It shows `TITLE (Ctrl+D ends):`, or with an `initial` `TITLE [INITIAL] (Ctrl+D ends):`, and the answer begins on the next line. Enter begins a new line, and Ctrl+D at the beginning of a line ends the answer. Behind other characters of a line it has to be typed twice, and that line belongs to the answer. The lines are joined by line feeds, and one line end is taken off the end of the text, so empty lines in the middle and further ones after a non-empty line stay. An answer of empty lines alone takes the `initial`, and without one gives an empty text. Ctrl+D before anything was typed takes the question back. A line end in the `initial` is shown as `\n`, by the rule for control characters below.
- **How long a line may be is up to the system.** While a person types, Linux hands over at most 4,095 bytes of one line, and the rest of it is lost. macOS takes 1,023 bytes of a line and then nothing more, not even Enter: some of the line has to be deleted first, and what was typed beyond is lost. A pasted text is treated alike. A longer text comes from a file, from the standard input, or from an editor that the script opens ([Let a person write a long text](../guide/scripts.md#let-a-person-write-a-long-text)).
- **Taking it back.** Where the person types Ctrl+D before anything else, both fail with `cancelled`, and so does `ask.confirm` at the beginning of a line after it asked again. With `lines=true` a Ctrl+D at the beginning of a later line ends the answer. That failure is final: a `retry` does not ask again for it. Ctrl+C ends the script as ever.
- **Control characters in `title` and `initial`,** a line feed among them, and characters that turn the direction of a text are shown as escapes, as `\u{1b}`. So a text that was put into them can neither forge a prompt nor steer the terminal. What takes several lines is printed before, with `out.print`.
- **One question at a time.** Where steps side by side ask, one waits for the other. Lines that were typed ahead answer the questions that come, one each, or up to Ctrl+D where several lines are asked for. Both actions are marked `of_run`, so an action that a call with `parallel` uses cannot ask.
- **A dry run** asks nothing and prints the call as any other; `--assume` says what `ask.text` gives, with `\n` where an answer has several lines. **A recording** has the answers, with the text that was typed, and a replay asks nothing.
- The effect of both is `asks`. `cotl serve` does not have this pack: nobody is there who could answer.

## The pack http

| Name | Is | Gives |
|---|---|---|
| `http.get` | An action, its main parameter `url` | `{status, url, headers, body}`, with a text as the `body` |
| `http.bytes` | An action, its main parameter `url` | As `http.get`, with bytes as the `body` |
| `http.send` | An action, its main parameter `url` | As `http.get` |
| `http.save` | An action, its main parameter `url` | `{status, url, headers, size}`; the content is written to the file `to` |

| Parameter | Of | Type | Meaning |
|---|---|---|---|
| `url` | each | a text, `"format": "uri"` | The address, in the form that [Places](packs.md#places) gives under `hosts`, at a place without `hosts` as well. |
| `headers` | each | a record | The headers of the request, each a text. One that is `none` is as one that is not written. |
| `method` | `send`, `save` | `"POST"`, `"PUT"`, `"PATCH"` or `"DELETE"` | Without it `POST`, and `GET` for `http.save` without a body. |
| `body` | `send`, `save` | a text or bytes | What is sent, as it is. |
| `json` | `send`, `save` | any value | What is sent, as the text that `json.text` gives. Not beside `body`. |
| `ok` | each | a list of ints | The statuses that are no failure, beside 200 to 299. |
| `most` | each | an int | The most bytes that the body of the answer may have, 0 or more. One that has more fails with `out_of_range`. Without it `http.save` has no limit, and the others have that of a value, past which they fail with `limit`. |
| `within` | each | a duration | The longest that the step may take, from the look-up of the host to the end of the answer, with every redirect. Without it 60 seconds, and 10 minutes for `http.save`. |
| `invalid` | `get`, `send` | `"replace"` | What is no UTF-8 in the body becomes U+FFFD. Without it the step fails with `not_text`. |
| `to` | `save` | a text | The file. |
| `sha256` | `save` | a text | The SHA-256 that the content must have, as 64 hexadecimal digits, small or capital. |
| `mode` | `save` | a text | The bits of the mode of the file, as `mode` of `file.write`. |

- **Effects.** `http.get` and `http.bytes` have `fetches`, `http.send` has `sends`, and `http.save` has `fetches` and `writes`, and `sends` as well where `body`, `json` or `method` is written. An address may carry something out too, so what the list says of where the address comes from counts beside the label.
- **A text and bytes are two actions.** The type of a result does not turn on an argument. So a text given to `gzip.decode`, or bytes given to `json.parse`, is an error when the file is read. Bytes that come as the answer to what was sent go to a file by `http.save`.
- **The headers of a request.** Capital and small letters are the same in a name, and a name that is written twice fails with `bad_arguments`. So do `host`, `connection`, `content-length`, `expect`, `keep-alive`, `proxy-authorization`, `proxy-connection`, `te`, `trailer`, `transfer-encoding` and `upgrade`, which are the host's, a name that is no name of a header, and a value with a carriage return, a line feed or another control character than the tab. Without `user-agent` it is `cotl/VERSION`. Without `content-type` it is `application/json` for `json`, `text/plain; charset=utf-8` for a text and `application/octet-stream` for bytes.
- **The headers of an answer** have small letters in their names. Headers of one name are joined by `, ` in their order. Those of `set-cookie` are joined by a line feed, since a value of it may hold a comma: `lines(got.headers["set-cookie"] ?? "")` gives each. What is no UTF-8 in a value becomes U+FFFD.
- **Compression.** A request asks for none, and an answer is not decompressed. A file that writes `accept-encoding` itself takes the content with `http.bytes` and gives it to `gzip.decode` or `zstd.decode`.
- **An answer that is a failure.** Where the status is none that is taken, the step fails with `http_status`. `failed.result` has `status`, `url`, `headers` and `body`. The `body` is a text for each of the four: the first 64 KiB, in which what is no UTF-8 becomes U+FFFD.
- **Redirects.** A request that is a `GET` without a body follows the `location` of a 301, 302, 303, 307 and 308, up to ten times, and then fails with `http_status`. It does not where the status is in `ok`: the file then reads `got.headers.location` itself. Nor does it where the answer has no `location`, and the status then decides. `url` of the result is the last address. Any other request follows none, and a status from 300 on is for `ok` to take.
  - A `location` that is relative is completed by the address before. The whole address is held to the form of `url`, and to the `hosts` of the place where it has them. Where it does not fit, the step fails with `refused`, with the host alone in its message, and nothing is asked there.
  - Where the scheme, the host or the port is another than that of the address before, of `headers` only `accept`, `accept-encoding`, `accept-language` and `user-agent` are sent from then on, also where a later redirect leads back. So the new host gets neither `authorization` and `cookie` nor a key in another header, as `x-api-key`. From `https` to `http` on the same host is another. An address without a port has the default port of its scheme here, so `https://example.com` and `https://example.com:443` are the same.
  - All the requests have one `within` together.
- **What is held before anything is asked.** An address, a header, a `method`, a `sha256` or a `most` that does not fit fails with `bad_arguments`, and no request goes out.
- **A connection is kept and used again** for later requests of the host, where the scheme, the host, the port and the proxy are the same. That changes how long a request takes and nothing else. The uses of a call with `parallel` have connections of their own. The other side may have closed a connection that was kept, and so:
  - A `GET` without a body that went out on a kept connection, which broke before any byte of an answer came, is sent once more, on a new one.
  - Nothing else is sent again, and the step fails with `unreachable`: where a new connection broke, where a part of an answer had come, where the request has a body, and where its `method` is not `GET`. Whether the other side has done what was asked is then not known, and whether to ask again is for the file to say, as with `retry`.
- **`http.save`** writes to a file for the time being in the folder of `to`, and gives it the name of `to` once all of it has come and `sha256` fits. Where the step fails, is late, or its run is ended, that file is removed, and the one under `to` is as it was. A content that does not fit `sha256` fails with `bad_input`.
- **Not in it:** HTTP/2, a request with `HEAD`, the keeping of cookies, forms and bodies of several parts, WebSocket, an answer that comes piece by piece, a certificate of the client, and a proxy by SOCKS.

A script that saves the source of the newest release of a repository. It asks with `GITHUB_TOKEN` where that is set. The host of both addresses is written, so the token goes to `api.github.com` alone:

```cotl
# Downloads the source of the newest release of a repository.
action main(repo: text, to: text = "release.tar.gz") {
  let api = f"https://api.github.com/repos/{repo}"
  let token = env("GITHUB_TOKEN")
  let auth = {authorization: if token == none then none else f"Bearer {token}"}
  http.get f"{api}/releases/latest" headers=auth within=20s retry 2 wait 5s as got else {
    fail f"no release of {repo}: {failed.message}"
  }
  let tag = json.parse(got.body).tag_name
  http.save f"{api}/tarball/{url.encode(tag)}" to=to headers=auth as saved
  out.print f"{tag}: {saved.size} bytes"
}

example {repo: "o/r", "http.get": {body: '{"tag_name": "v1"}'}, "http.save": {size: 9}} gives ["http.get", {"http.save": {url: "https://api.github.com/repos/o/r/tarball/v1"}}, {"out.print": {text: "v1: 9 bytes"}}]
example {repo: "o/r", "http.get": fails "api.github.com answered 404"} fails "no release of o/r: api.github.com answered 404"
```

- **Protocol and certificates.** The host sends the requests itself and starts no program for them: by HTTP/1.1, and for `https` by TLS 1.2 or 1.3. A certificate is always held to account, and nothing turns that off. The roots are those of the system: on Linux its file of certificates, and on macOS those of its keychains—the roots of the system, and those that the person or an administrator has added and trusts for SSL, without those that one of them has marked as not trusted. A certificate that is trusted for one host, one program or one use of its key alone is none of them. With the variable `SSL_CERT_FILE` they are those of that PEM file alone. Where no root is found, a request by `https` fails with `unreachable`, and the message names `SSL_CERT_FILE`.
- **A proxy** is named by a variable of the environment, as `http://HOST:PORT`, with `USER:PASSWORD@` before the host where it needs one. Without a port it is 80.
  - A request by `http` goes by `http_proxy` in small letters alone: the `HTTP_PROXY` of a CGI program is what the other side wrote in the header `Proxy`. One by `https` goes by `https_proxy`, or else by `HTTPS_PROXY`, and reaches its host by `CONNECT`, so that the proxy does not see what is said.
  - `no_proxy`, or else `NO_PROXY`, lists the hosts that are reached without it, with commas between them: a name, which stands for the names below it as well, an IP address, a range as `10.0.0.0/8`, or `*` for all. `localhost`, `127.0.0.0/8` and `[::1]` never go by a proxy.
  - `hosts` is held to the host that is asked, and not to the proxy: that is named by the one who runs the script.

## Failures of this host

| Code | When | Final |
|---|---|---|
| `exit` | A program ended with a status that is not in `ok`. | No |
| `signal` | A signal ended a program. | No |
| `late` | A step took longer than its `within`. | No |
| `no_program` | A program was not found, or could not be started. | Yes |
| `not_text` | The output that `proc.read` took, or that `proc.run`, `proc.wait` or `proc.stop` kept, is not UTF-8, or a line that the program of a pack wrote is not. | Yes |
| `no_file` | A file or a folder that an action needs is not there. | Yes |
| `io` | The system refused something else. The message is the system's. | No |
| `cancelled` | The person said no to `ask.confirm`, or took a question back with Ctrl+D. | Yes |
| `lost` | With `--parallel processes`, the process that did a use ended by a fault, or wrote what the host could not read. | Yes |
| `http_status` | The status of an answer is none that is taken. | No |
| `unreachable` | No whole answer came: the host was not found or not reached, the proxy did not pass it on, its certificate was not accepted, the answer was not HTTP/1.1, or the connection broke. | No |

- The message of `exit`, `signal` and `late` names the program, and none of its arguments.
- The messages of `http_status` and `unreachable`, and that of `refused` for a host that is not in `hosts`, name the host and nothing else of the address, and no header: a key may stand there.
- `bad_arguments`, `refused` and `limit` are those of [Steps and actions](steps.md).
- **A text for a shell with a value inside it.** A written command, in `command` or in `pipe`, whose program is `sh`, `bash`, `zsh`, `dash` or `fish`, with `-c` and then a text with values, is an error when the file is read, `shell_placeholder`. Its `hint` shows the value handed over as an argument of its own: `["sh", "-c", "grep \"$1\" notes", "sh", word]`.
