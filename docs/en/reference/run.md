---
title: "cotl run"
weight: 120
description: "How a script is read, started, ended and tried out."
---

## The file

- A script is a file, UTF-8, of the language, read at the place `run`, together with the files that it uses.
- The script may say its place in its first line, as every [file that says its place](files.md#a-file-that-says-its-place) does. `place run` says what this host does without the line. `place "FILE"` names the file of a place by a path from the folder of the script, and the host takes that file as `--place FILE` gives one, by the same rule. Where the line and `--place` both speak, they lead to the same file, or the line says `place run`, and `--place` narrows it. After the place the line may name packs, as [Packs from a program](#packs-from-a-program) has it. A line that says otherwise than `--place`, that names `serve` or a place that this host does not have, that names the lines of a source, or that names a file which cannot be taken as a place or as a pack, is `not_here` at that part of the line: the host prints the finding on the standard error and ends with status 2, and nothing is done.
- The host reads all of them and computes their examples before anything is done. With an error, or with an example that does not hold, it prints the findings on the standard error and ends with status 2.
- A first line that begins with `#!` is a comment, as every line that begins with `#`, and is no part of the description of an action below it.
- A rule, and `keep`, are `not_here` at this place, as at every place that mounts no event and does not keep.
- The entry is `main` where the file has that action. Otherwise it is the action that the first word after the file names, among the actions whose names do not begin with `_`. Such an action may have the name of a word that begins a step, as `stop` or `wait`: the command line uses it, and a step [cannot](syntax.md). A word that names none of them, and no word, print the list of those actions, each with the first line of its comment, on the standard error, and end with status 2. A first word `--help` prints that list on the standard output, and ends with status 0. An action of a file that the script uses is no entry.

## The command line

`cotl run [--dry-run [--assume NAME=VALUE …]] [--trace] [--place FILE] [--pack FILE]… [--parallel WAY] [--record FILE | --replay FILE] FILE [WORD …]`

| Option | Does |
|---|---|
| `--dry-run` | Works the run out and uses no action: prints each call that it would make on the standard output, as `cotl try` does for the entry with these arguments, each as a line of `--trace` is. Each action gives `none`, or what an `--assume NAME=VALUE` before `FILE` says for it, where `VALUE` is a value as a file writes it and `NAME` an action or a fact of the place; a use of `script.fail` ends the run there, as failed, where no `else` follows it. A fact is read as in a run, or is what an `--assume` says for it, for any arguments; a stream is given a list, and gives its elements. No time is waited, as in an [example](files.md#examples). The standard input is read where it is no terminal; at a terminal, `script.input` is empty and `script.lines` has no line. A `for` over the lines of a program has no line, since no program is started. The run is held to the [limits](limits.md) of a run that is worked out and not done, and the output says where it stopped: the line of a failure and the status are those of a run. No use is done apart, and a call that takes more than 64 MiB to write fails with `limit`. |
| `--trace` | Prints each call on the standard error before it is done, with its file and line. A line is `FILE:LINE: ` and the call as a file writes it: the main argument without its name, the others as `NAME=VALUE`, and each value [as a file writes it](values.md). A call that takes more than 64 MiB to write has `…` for its arguments. |
| `--place FILE` | Takes the place from a file, with the packs of this host. The place may have less than `run` and nothing more: one that mounts a name that `run` does not, that keeps, or that has a higher level, more uses side by side or a larger limit is refused, and the message says each thing that is more. The first line of the script may name the file in place of the option. |
| `--pack FILE` | Mounts the pack of this file beside those of the place, and may stand several times ([Packs from a program](#packs-from-a-program)). |
| `--parallel WAY` | Says how the uses of an action of the file by a call with `parallel` are done. `threads`, which is taken without the option: by threads of the host, as many at a time as the call says. `processes`: by processes of the tool, as many, so that a use which ends by a fault fails with `lost` and the run goes on. `turns`: in the run, as the uses of `concurrent`. |
| `--record FILE` | Writes what the run asks and what it is answered into a file that only the person can open ([A recording and its replay](#a-recording-and-its-replay)). |
| `--replay FILE` | Does the run again from such a file: each answer is the recording's, and nothing is done outside. |

The options of the tool stand before `FILE`, and are read as every command of the tool [reads its words](cli.md#how-the-words-are-read): a value is the next word or stands behind `=`, an option of one value is given once and an `--assume` once for a name, `--` ends the options, and `--help` or `-h` prints what `cotl run` takes. A word before `FILE` that begins with `-` and is none of these is refused, with the lines of the command's use. Every word after `FILE` is the script's. The words become the arguments of the entry:

1. The words are read from left to right. Before a word `--`, every word that begins with `-` is an option, but for the word `-` alone and for a number with a `-` before it, as `-4` and `-0.5`: no name begins with a digit. After `--`, no word is an option. A word that is an option is never taken as a word of 5: one that names no parameter is an error, by 8.
2. The option `--NAME` gives the parameter `NAME`, where a `-` in the word stands for a `_` in the name. The option of a parameter whose name is one letter is `-N`. Letters are not joined: `-fv` is not `-f` and `-v`, and names no parameter. Nor is a value joined to a letter: `-j8` names no parameter.
3. An option takes its value from the next word, whatever that word begins with, or from what follows `=`, as in `--NAME=VALUE` and `-N=VALUE`. A word that was taken as a value is nothing else: it is no option, no `--` and no `--help`. A parameter of type `bool` takes no value: `--NAME` is true and `--no-NAME` is false, and for a name of one letter `-N` and `--no-N`. Where the head also has a parameter `no_NAME`, the option `--no-NAME` is that parameter's.
4. A parameter of type `list` gets one element each time its option is given. The option of any other parameter may be given once.
5. The options are taken first, wherever they stand, but for an entry of 9. Then each word that is not an option goes to the first parameter that has no value yet, in the order of the head, passing over those of type `bool`. A parameter of type `list` takes every such word that is left.
6. A word is the text of a parameter of type `text`, is read as a number for `int` and `num`, with or without a `-` before it, as a number with its unit for `duration`, as a file writes it, `90s` or `1.5h`, with or without a `-` before it, and as a text of RFC 3339 for `time`, must be one of the texts of an `enum`, and is read as JSON for `record`.
7. `--help` among the options prints the usage on the standard output and ends with status 0, unless the entry has a parameter `help`. What is read first decides: after an error of 8, a `--help` further on is not reached.
8. An option that names no parameter, an option without its value or given once too often, a word that no parameter is left for, a value that cannot be read, and a parameter without a default that got no value, print the usage on the standard error and end with status 2. Nothing is done.
9. An entry whose last parameter is of type `words` hands words on. Its words are read once, from the left: each is an option, or a word of 5, as it comes, until every parameter before that one has a value. From there on no word is an option, a `--` or a `--help`: each word that is left is an element of the list, as it is. Where none is left the parameter got no value, so that `args: words = []` may be started without a word and `args: words` takes one at the least, by 8. The parameter has no option of its own, so where it is named `help`, a `--help` before it is still the usage of rule 7. An entry has one such parameter at the most, as its last, and those before it have no value after `=` and are of no type `bool` or `list`. An entry with any other head that has one is not started: the host names the parameter on the standard error and ends with status 2. The other entries of the file start as ever. `cotl check` tells such a head as the warning `unfit_head`, of `main` alone where the file has one, and else of each action whose name does not begin with `_`.

The usage is one line with the name of the script and the parameters as the command line takes them, then the comment lines above the action, then each parameter with its type and its default.

## The run and its end

- The host does the steps of the entry in order, as [Steps and actions](steps.md) says.
- `wait until` computes its value again every 100 ms, since this host is not told when a file or a variable changes.
- **Uses side by side.** A call for each element with `concurrent N` or `parallel N` has up to N uses going on at a time, and a run never more than the place's `parallel` in all. A program that is started for one of these uses, by the call itself or by an action of the file that it uses, writes to the script's output as it runs, so the lines of several may stand mixed; `proc.read`, or `to` with a file for each, keeps them apart. Such a program has no standard input unless `input`, `from` or `input_open=true` gives it one. A `within` is of each use. When a use fails, the same holds [as everywhere](steps.md): no further use begins, and those that go on are awaited. At a signal, each program that the uses wait for is sent it.
- **Uses apart.** The uses of an action of the file by a call with `parallel` are done by workers: threads of the host, or processes of the tool with `--parallel processes`. A worker is started when a use comes and none is free, so there are as many as uses go on at a time, which the calls say and the place lets, whatever the machine has of cores. It stays until the run of the script has ended, so the next use finds it with the script loaded. It loads the script from the texts that the host read at the start, so no file is read twice. A worker is a host of its own for its use: it starts and awaits the programs of the use, reads its files and its lines, and prints what it prints. What a use made with `file.temp` is the run's once the use has ended, and goes with the run. A use is given its arguments written out, and gives back what it gave or its failure in the same way: a value is never shared between two threads. Of the actions of a pack that a call with `parallel` uses itself, the workers do `file.write`, `file.copy`, `file.move` and `file.remove`, which may take long on one core; any other is done in the run, as with `concurrent`.
- **The room of a use apart.** The `parallel` of the place is of the whole run, with its uses apart. A use apart counts as one of it where its action has no call with `concurrent` or `parallel` in its steps, itself or through the actions that it uses. Where it has, the use counts as the place's `parallel` divided by the number that its call says, a whole number of 1 or more, and the calls inside it have that many uses at a time: at the 64 of this place, each use of a call with `parallel 8` has room for 8.
- **What is of the run** is marked `of_run` in the packs of this host: `script.input`, `script.lines`, `proc.start`, `proc.write`, `proc.wait`, `proc.stop` and `proc.lines`. There is one standard input, and a started program is known to the run that started it, which ends it. An action of the file that a call with `parallel` uses [reaches none of them](steps.md): a script hands such a use what it needs as an argument, or says `concurrent`.
- **Uses apart at the end of a run.** At a signal each worker ends its use as the run is ended: the programs of the use are sent the signal and have their 5 s, its deferred steps are done, and all of it is within the 15 s of the run's deferred steps. A second signal ends them at once. A worker process whose host is gone ends its use, with its deferred steps, and then itself. Worker processes write to the standard output themselves: to a pipe a line of up to 4,096 bytes is whole, and a longer one may be cut by a line of another worker.
- **When the run ends,** as done or as failed, the host ends each started program that still runs and was not started with `stay`, the latest first, and then removes what `file.temp` made without `keep`. This comes after the deferred steps.
- **A started program has a process group of its own.** A signal from the terminal does not reach it, and what it starts is in its group unless it leaves. The `pid` of a started program is that of its first program, which leads the group, also with `pipe`. The host holds a started program that has ended until `proc.stop` or the end of the run, so that its number names no other process meanwhile; past 64 of them it lets the oldest go, and a `proc.stop` of that one sends no signal. A program of `proc.run` or of `proc.read` is in the script's group: the terminal's signals reach it, and it can read the terminal.
- **Ending a program** is the signal TERM, and KILL after 5 s to what still runs. For a started program both go to its process group, and KILL goes to each of its own programs that still runs by that program's number as well: one that left the group, as a program that `setsid` starts does, is not reached through the group, and the host would wait for it without an end. For the program of a step that is ended at its `within`, they go to that program alone.
- **A program that the host cannot end.** The system may refuse the host's signal to a program: to one that runs as another user by now, as what `sudo` started does, and under a filter of the system that lets the host signal nothing. No signal of the host ends such a program, so the host does not wait for its end. A `proc.stop` of it fails with `refused`: at once where the first signal is refused, and otherwise when KILL is. A step whose program is to be ended, at its `within` or with the run, waits its 5 s after TERM, and ends when KILL was refused: at its `within` it fails with `late`, as it would have. At the end of the run the host waits for no such program. For each program that it was to end and that runs on, it then says a line on the standard error, `FILE: refused: NAME, process NUMBER runs on: the system does not let this host signal it`, and a run that would have ended with 0 ends with 1: something that it started is still there, which a status of 0 would hide. A program that has ended by itself is no such failure, and a process that is no more is ended. Under a filter that lets the host signal nothing, the host cannot ask the system whether a group has a member left: there a started program whose own programs have ended counts as ended.
- **A signal.** At INT, TERM or HUP the host ends the run, as [every host](packs.md#what-a-host-does) does. The program that a step waits for is sent the same signal, where the system has not already sent it, and has 5 s to end by it: what still runs then is sent KILL, and a second such signal sends KILL at once. A run that computes and asks the host for nothing is ended where its units are counted, and long work of the host itself, as the hash of a file, the walk of a pattern and the copy of a folder, between its parts. A run that is in the middle of deferred steps does that `defer` to its end first: what a deferred step waits for is waited for still, and its program is not sent a signal that a process sent to the host alone. A signal that the system sends to that program itself reaches it without the host: that of ctrl+c at a terminal, which goes to every program of the run, and that of a service manager which signals every process of its unit. Where the program ends by it, its step has failed, which ends that `defer` unless an `else` takes the failure. Only a call is waited for so: a deferred step that computes when the signal comes fails with `limit`, and so does one for which the host does such long work then. The deferred steps have 15 s, which is longer than the 5 s that a `proc.stop` waits. A program that one of them still waits for at that time is ended as one is at its `within`, and a second such signal ends the deferred steps at once, with the programs that they wait for. Then the run's end is as above.
- **A signal that is ignored.** One of INT, TERM and HUP that is ignored when the host starts stays ignored: the host does not end at it, and the programs that it starts have it ignored as well. Whoever started the host said so, as `nohup` does, and a shell for what it starts behind `&`.
- **An output that nobody reads.** When what read the script's standard output or its standard error has gone, a write of `out.print` or `out.error` ends the run as the signal PIPE would, and the host is not ended by that signal itself: the deferred steps have 15 s, and the run's end is as above. What a deferred step writes to an output that nobody reads is let go, and the step is done: the rest of its `defer` is done still.
- **A host that does not return from the system,** as one that opens a pipe with a name that nobody writes to, takes no signal there. A second signal that comes 2 s or more after the first ends the host at once, with 128 and the signal's number, and nothing of the run's end is done.
- **Times** are shown in UTC: this host reads no table of zones.
- **A host that is killed** does none of this.

| The run | Status | On the standard error |
|---|---|---|
| Ended as done | 0 | Nothing. |
| Ended as done, and a program that the host was to end runs on, since the system refused the signal | 1 | A line for each such program. Such a line follows the run's own in every other row as well, and changes no other status. |
| Ended as failed, and the failure's `result` is a record whose `exit_status` is a whole number from 1 to 255 | That number | One line, `FILE:LINE: CODE: MESSAGE`: the file, the line of the step that failed, the failure's code and its message. Nothing when the message is empty. |
| Ended as failed with `signal`, and the `result` names a signal | 128 and the signal's number | That line, and nothing where the signal is PIPE. |
| Ended as failed otherwise | 1 | That line. |
| Did not start: an error of the file, or of the command line | 2 | The findings, or the usage. |
| Ended at a signal | 128 and the signal's number | Nothing. |

What `main` returns is not used.

**Errors that were kept and that nobody took.** Where a run ends as failed, and the failure is that of a step with `errors="keep"`, the host writes the kept text on the standard error, before the line of the table. The step showed it nowhere, and the script did not take the failure, so without this the person would read that a program ended with status 2 and not why. A step that is to say nothing in any case has `errors="drop"`.

## A recording and its replay

A run computes from its text, its arguments and what the machine answers. `cotl run --record last.rec FILE` writes those answers down, in the order in which the run was given them, and `cotl run --replay last.rec FILE` does the run again with them: on another machine and a year later it prints the same, fails at the same line and ends with the same status. A replay starts no program, writes no file, and waits for nothing.

**The recording** is a text of lines, each an object of JSON: first the version of the tool, the hashes of the files, the entry, its arguments and the facts of the machine; then each fact, each call, each wait and each answer, as they came; and last how the run ended.

- Only the person can open the file, whatever the mask is and whatever stood at its place. It holds all that the script read and what programs answered, passwords as well, and the whole paths of the script and of its folders, which may have the name of the person in them. Read it before you give it to somebody else.
- Each call is in the file before it is done. A run that fails or that a signal ends has a whole recording, and that of a killed host ends at what the run was doing.
- What a program writes on the script's own output, as `proc.run` lets it, does not pass through the host and is not in the recording. A replay with `--trace` shows where those calls stood.
- The uses of `parallel` take turns while a run is recorded, so that there is one order of the answers. The programs that they start run side by side as they would.
- What stands at the place of the recording has to be a file or nothing. Where the disk is full, or a line would take more than 256 MiB, the recording ends there, a line on the standard error says so, and the run goes on. A replay reads no longer line either.

**The script may have changed.** Calls and their answers, streams and their elements, the looks of a `wait until` and signals have one order in the recording, and the script is held to it:

| The script | The replay |
|---|---|
| Uses `out.print`, `out.error` or `script.fail` | They are the script's own. A line that prints a value may be put in and taken out anywhere. |
| Calls an action | The next call of the recording has to be the same, with the same arguments. Otherwise the replay stops: what came after was answered by a machine on which that call had been made. |
| Reads a fact | It is given what the run read of the same fact with the same arguments before the next call. Where the run did not read it there, the replay stops, since a call may have changed it. |
| Reads `env`, `script.input`, or a fact as `script.dir` | Nothing changes these while a script runs, so a reading anywhere in the recording answers. |
| Has a `wait` or a `wait until` | No time passes. A `wait until` looks as often as that of the recording did, with the facts of each look, whatever its limit is now. |
| Goes through a stream | Its elements come as they came. The script may end the `for` sooner. |
| Ends while the recording has more calls | The run has ended as it ended, and a line on the standard error says how many calls were not made. |

**A replay that stops** guesses no answer. It ends with status 2 and says what the script asked and what the recording has there:

```text
deploy.cotl:6: not_recorded: the script calls proc.run ["make", "release"], and the recording has proc.run ["make", "build"] here (deploy.cotl:6)
```

No `else` and no `retry` of the script takes that, and no `defer` is done. The entry and its arguments are those of the recording: no word stands behind the script. `--place` and `--pack` are given as they were for the run. `--dry-run`, `--assume` and `--parallel` do not go with `--replay`, nor `--dry-run`, `--parallel threads` and `--parallel processes` with `--record`.

## The place

```json
{"place": "run", "level": 3, "packs": ["clock", "env", "file", "files", "proc", "out", "script"],
 "only": ["clock.now", "env", "file.*", "proc.*", "out.*", "script.*"],
 "keeps": false, "parallel": 64, "limits": {"text": 67108864, "list": 1000000}}
```

- `clock`, `env` and `file` are the [standard packs](standard-packs.md). No event is mounted.
- The place is of level 3, and sets no `units` and no `calls`: a run ends with its steps, with a failure, or when the person ends it. The examples of a file, and a dry run, have the [limits](limits.md) of what is worked out and not done.
- A path that does not begin with `/` is taken from `script.cwd`. The words of a command are no such paths: they are the program's, which reads them where it starts.
- The tool reads 64 MiB of one file at most, in each of its commands: a file of cotl, a file that one uses, the file of a place or of a pack, and the standard input of `cotl fmt -`. A longer one is not read to its end, a device without an end among them: the command says so and ends with status 2, and a file that another file uses gives a finding at its `use`. The limit of a file of cotl stays the reader's, 1 MiB where the place sets no other, and a place raises it no further than what the tool reads.
- The numbers of `parallel` and `limits` are provisional. A text may hold 64 MiB and a list a million elements, where the language has 1 MiB and 100,000 by itself, since what a program wrote is a text here: the `git log` of this repository's 173 commits is 0.2 MiB. With `-p` it is 73 MB, which is over that limit, and such an output is taken line by line. Both are counts that are not kept runs.

## Packs from a program

A pack may come from a program, which the pack's file names in `program`. A script uses its actions as it uses those of this host.

```json
{"pack": "db", "version": 1, "program": ["./db-pack"],
 "actions": [{"name": "db.query", "main": "sql", "effect": ["reads"],
   "params": {"type": "object", "required": ["sql"],
     "properties": {"sql": {"type": "string"}, "values": {"type": "array"}}},
   "gives": {"type": "array"}}]}
```

```cotl
place run pack "db.json"

action main(customer) {
  db.query "select id, total from orders where customer = ?" values=[customer] as orders
  for order in orders { out.print f"{order.id}: {order.total}" }
}
```

- **Which packs.** Those that the first line of the script names with `pack "FILE"`, by a path from the folder of the script, and those of `--pack FILE`. Where a link leads to a script, or to the file of a pack, its folder is that of the file that the link leads to, as for a `use`. Where both speak, they name the [same files](files.md#a-file-that-says-its-place). Each is mounted beside the packs of the place. A pack without `program` is refused: nothing here would do its actions.
- **With `--place FILE`,** the packs are those of `--pack` alone, and a script whose line names another is not read. `--place` is how a person lets a script do less, and a pack starts a program: the person names it. A place that the line of the script names itself, without `--place`, goes with the packs of that line. So `cotl run --place narrow.json --pack db.json orders.cotl` runs a script that begins with `place run pack "db.json"` at the narrower place, and without `--pack` it does not.
- **What is mounted** is the actions of the pack. Its events are not, since this host takes no rule, and its facts are not, as with `cotl serve`: a value never waits for a program. A use of either is `not_here`, and the message says that a script takes the actions of such a pack alone. A name that this host or another of the packs has already, and two packs of one name, are an error: nothing is done, and the status is 2.
- **`program`** is a list of texts, one at least: a command, started without a shell. An element that begins with `./` or `../` is a path from the folder of the pack's file, wherever it stands in the list, and the program is given it as a whole path. So `["python3", "-u", "./db.py"]` starts the same program from every folder. Every other element is given as it is written. A first element without `/` is looked for on `PATH`. One with a `/` begins with `/`, `./` or `../`, or the pack is refused.
- **When it starts.** With the first use of one of the pack's actions in a run, as `proc.start` starts a program: in a process group of its own, with the environment and the working folder of the script, and a pipe to its standard input and one from its standard output. Its standard error is the host's. It is started once in a run at most, however many uses there are. The list of a script's actions, `--help`, `--dry-run`, `cotl check`, `cotl describe`, `cotl effects` and `cotl try` start none.
- **What is said** is the protocol of [`cotl serve`](serve.md#the-protocol). The program says `hello`, for which the host waits 5 s. The host answers with `{"kind": "watches", "watches": []}`, so that a program made for `cotl serve` finds here what it finds there. Each use is then a `call`, which has no `event`. A line `event` is passed over, and the host says so on the standard error, once in a while. One that says its `event` is answered with nothing, so that a program which waits for an answer goes on.
- **What fails.** A program that is not found, or that the system does not start, fails the use with `no_program`. A `hello` that does not come in time or that says another protocol, pack or version, an input that the program closed, an output that ended before the answer came and a program that ended before it fail it with `refused`. What a program wrote before it ended is read first. What it started and left behind answers nothing, also where that still holds its output. It is the step that fails: its `else` has its turn, and what stands in a `defer` is done. The program is not started again in that run. Each later use fails at once, in the same way. An answer that holds more than a value may hold here fails its use with `limit`, which no `else` takes. A line that is longer than a text may be, or that is not UTF-8, fails the use whose number stands in its first 4,096 bytes, with `limit` or `not_text`. Where these bytes do not say what the line is about, each use that waits fails so. A line that is about none, as an `event`, is passed over. The program stays in both cases, and a deferred step may still use it.
- **Side by side.** The uses of a call with `concurrent` are calls side by side, which the program may answer in any order. With `parallel` there are none: every action of such a pack is of the run, as if its file said `of_run`, so a file in which a call with `parallel` reaches one is an error when it is read.
- **How long a use takes** is the program's to bound. The step waits for its answer, and a program that gives up says `failed`.
- **Its end.** The program ends after the last deferred step, which may still use it, also after a signal. The host closes its input, sends TERM to its process group after 5 s, and KILL after 5 s more to what still runs. A second signal sends KILL at once. The status that it ends with is not looked at: what became of each call was said already.
- **Known ahead.** Each use of an action of such a pack has the effect `starts`, before the words that the pack gives and also where it gives none, and `cotl effects` prints the program with it, as the file of the pack writes it. The words of the pack are its author's, and nobody holds the program to them.
