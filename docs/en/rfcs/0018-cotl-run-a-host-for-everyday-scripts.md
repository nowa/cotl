---
title: cotl run, a host for everyday scripts
rfc: 18
status: accepted
created: 2026-11-29
affects:
  - architecture/cotl.md
  - handbook/engineering.md
---

## Summary

`cotl run` runs a file of cotl as a script: a person starts it from a shell, it starts programs and reads and writes files, and it ends with a status. It is the second host of cotl, the language of [RFC 0017](0017-a-language-for-rules-and-steps.md), and it adds nothing to the language. Its place is of level 3 of that language, so a script may loop until its work is done, take the lines of a file or of a program as they come, do one thing for several at a time, and use other files of its project. A script is an action, and the words of the command line are its arguments. A program that a script starts writes to the terminal while it runs; a script that wants what a program says asks with another action, which gives the text. A program that ends with a status other than 0 fails its step, and a failure that no step takes is the status of the script. The programs that a run started and the temporary files that it made end with the run. Since the file is cotl, all of it is read before its first step is done, a tool lists the programs it may start and the files it may write, and a dry run works it out with nothing started. What the packs hold is set by a measurement of forty everyday scripts written again in cotl. Version 0 has no rules, and runs on Linux and macOS.

## Motivation

A script that a person keeps beside their work is the logic that RFC 0017 is about: a few programs started in order, a choice, another try, a clean-up. It is written in a shell, which reads a whole language at each line and finds a misspelt word when it reaches it, or in a general language, which gives no list ahead of what a script may start. cotl was measured on such scripts before this RFC was written.

- **Scripts can be written in cotl, and what they lack is the host's.** Forty scripts were written again in cotl by agents that had one page of the language and one page of a stand-in host: thirty public shell scripts, Python scripts and justfiles, and ten of this repository. All forty programs were read by a checker of the grammar after one round. By the agents' notes 17 do all that their unit does and 23 a part ([Everyday scripts written in cotl](https://nowa.im/cotty/evidence/2026-11-everyday-scripts-written-in-cotl/)).
- **The first thing left out is the terminal.** The stand-in host collected what a started program wrote and gave it at the end. Fourteen units lost the output that is seen while a program runs, and four the order of its two streams. 28 of the 40 programs print a program's output in a step after it, and 17 wrote an action of their own for that.
- **Then come the edges of a command.** Eight units end with a status other than 0 and 1. Six take options that the stand-in could not say. Six start a program and need its end. Six make a temporary folder whose name or place they choose.
- **A few names carry nearly all of it.** Of the names of the stand-in host, `proc.run` stands in 37 of the 40 programs, `out.print` in 33 and `file.write` in 22. No program used its actions for the network or its events of the clock, and two asked the person a question.
- **Most scripts take few words.** Of the 139 actions that a person starts in those programs, 89 take no parameter, 31 take one and 19 two or more. Seven have two or more parameters without a default.
- **Clean-up is asked for.** Ten of the forty programs use `defer`, for a temporary folder, a started program or a login.
- **A script that stands where a Python script stands asks for more than the forty showed.** Of 119 public Python scripts that parse arguments and start programs, 37 have a `while`: in 15 the loops only wait or try again, in 10 more they also read what comes, a line, a message or the end of a program, and 12 have a loop that does neither. 14 do things at the same time. 30 change `sys.path` to reach other files of their project, 21 of them with a folder above their own. 38 import `hashlib`: 31 call `sha256`, and 22 read a file as bytes (the same record).

**If nothing is done,** goal 10 of RFC 0017 has no host, and a person who writes rules for cotty in cotl writes the script beside them in another language, which an agent must also learn, and which nothing checks ahead.

This serves a person who keeps scripts for their own work, and an agent that writes them: the agent's script is read, listed for what it starts, and tried dry before it is run.

## Goals and non-goals

Goals:

1. A file of cotl is a command: it takes words from the command line, starts programs, and ends with a status that a shell, a build or another script can read.
2. What a started program writes is seen as it is written. A script asks for a program's output only where it uses it.
3. A failure is never passed over in silence: a program's status other than 0 fails its step, and an unhandled failure ends the script with a status that is not 0.
4. Nothing that a run started outlasts it unless the script says so: started programs, temporary files.
5. Before a script runs, a person or an agent can know what it may start and write, and can try it with nothing started.
6. The host adds no word to the language. What it has is in packs, as data, and a second program can mount the same packs.
7. An agent writes a script from two pages, the language's and this host's, and moves a shell script, a justfile or a small Python script over with the guide.
8. The packs are small: what the measured scripts used, with the rest one program away.
9. A script that stands where a small Python script stands can be written: with a loop that goes on until its work is done, with lines taken as they come, with one thing done for several at a time, and with the files of its project that it shares code with.

Non-goals:

- **A shell.** No text is handed to a shell by the host, and nothing is split, quoted or expanded. A command is a list of words.
- **A build system.** There are no targets, no dependencies between actions and no test for what is out of date.
- **A sandbox.** A program that a script starts can do what the person can. What is offered is knowing ahead, not prevention.
- **Rules.** In version 0 a script runs one action and ends. Events, `every` and kept values need a host that stays; see [Open questions](#open-questions).
- **A translator.** No program turns a shell script into cotl. An agent does, with the guide, and says what it left.
- **A package of scripts.** A script uses other files by their paths. Nothing is fetched, nothing is found by a name alone, and there is no list of what others have published.

## Prior art

- **A POSIX shell** lets a command write to the terminal. Command substitution, `$( )`, takes what the command writes and removes the line ends at its end. A command that fails is passed over unless `set -e` is on, and a clean-up is a `trap` on `EXIT` (POSIX.1-2024, Shell Command Language).
- **bash has `pipefail`,** without which a pipeline has the status of its last command alone. GitHub Actions runs a step's text with `bash -e`, and with `-o pipefail` as well where the step names `bash` (its documentation, Workflow syntax). In a sample of 1,175 such texts, 81.4% run straight through ([What automation in other fields needs of a language](https://nowa.im/cotty/research/experiments/2026-11-what-automation-in-other-fields-needs/)).
- **Rust and Go split the two uses of a program.** `Command::status` in Rust lets the program have the standard streams of its parent and gives its status; `Command::output` takes what it writes and gives it back. Go has `Cmd.Run` and `Cmd.Output` (their standard libraries' documentation).
- **just** runs recipes of a `justfile`. A recipe takes its parameters by their order, with defaults and with one that takes the words that are left. A recipe whose name begins with `_` is left out of `just --list`. Each line of a recipe is handed to `sh` (its manual).
- **Typer** makes a command line from the head of a Python function: a parameter without a default is a word by its order, and one with a default is an option by its name (its documentation).
- **Deno** starts a script with no right to read, write, reach the network or start a program, and gives each by a flag. Its manual says that a program which a script starts is outside these rights.
- **make, xargs and GNU parallel** run commands side by side. With `make -j` and `xargs -P` the commands write as they run, so their lines may stand mixed; `make --output-sync` and GNU parallel hold what each command wrote and write it whole when it has ended. When a command fails, `make` without `-k` starts no further one and waits for those that run (their manuals).

## Proposal

### A script is an action

```text
#!/usr/bin/env -S cotl run
# Builds the site and puts it on a server.
action main(server, dry: bool = false) {
  proc.read ["git", "status", "--porcelain"] as changes
  if changes != "" { fail "commit the changes first" }
  proc.run ["make", "build"]
  proc.run ["rsync", "-a", "--delete"] + (if dry then ["--dry-run"] else []) + ["public/", f"{server}:/srv/site/"]
    retry 2 wait 10s
  out.print f"the site is on {server}"
}
```

The file's action `main` is what runs. Its parameters are the command line: `./deploy.cotl web1 --dry`. A first line that begins with `#!` is a comment, so a file can be started by its name.

A file without `main` is a set of commands, as a justfile is: each of its actions whose name does not begin with `_` is one, and the first word of the command line names it.

### Run a program, or read from it

- **`proc.run`** starts a program and waits for it. The program has the script's terminal: what it writes is seen as it writes it, and it can ask the person. The step gives the program's status.
- **`proc.read`** starts a program and takes what it writes to its standard output. The step gives that text, without the line ends at its end, as `$( )` does.

Both fail when the program ends with a status other than 0, so a step after them runs only when the program did what it was asked. `ok=[0, 1]` names other statuses that are not a failure, for a program like `grep` or `diff`.

A script that wants the status, the output and the errors of a program, each by itself, says that both are kept:

```text
action main(branch) {
  proc.run ["git", "fetch", "origin", branch] output="keep" errors="keep" ok=[0, 128] as got
  if got.exit_status == 128 { fail f"no branch {branch}: {got.errors}" }
}
```

A command is a list of words. No shell reads it, so a value is always one word, whatever it holds.

### Loops, lines as they come, and several at a time

The place of a script is of level 3 of the language, which no place of cotty is.

- **`while`** does its steps until its value no longer holds: for pages that are asked for until none comes, or for work that makes more work.
- **A `for` over lines** takes them one at a time, as they come, and never holds the whole: `file.lines(path)`, `script.lines` for the standard input, and `proc.lines(program)` for a program that was started with `output="read"`.
- **A call for each element** does one thing for each element of a list, and for N of them at a time with `concurrent N` or `parallel N`. With `concurrent` the uses take turns in the run, which suits uses that wait, each for a program or for a time. With `parallel` the uses of an action of the file are done apart from the run, on the cores of the machine.
- **`use "lib/git.cotl" as git`** takes the functions and the actions of another file.

```text
#!/usr/bin/env -S cotl run
use "lib/pictures.cotl" as pictures

# Makes a small copy of each picture that has none yet, four at a time.
action main(folder = ".", width: int = 800) {
  let todo = [p for p in file.glob(path.join(folder, "*.jpg")) where not file.exists(pictures.small(p))]
  proc.run ["convert", p, "-resize", text(width), pictures.small(p)] each p in todo parallel 4
  out.print f"{len(todo)} pictures made smaller"
}
```

The four programs write to the terminal as they run, so their lines may stand mixed. When one of them fails, no further one is started, those that run are awaited, and the script ends with the status of the first in the list that failed.

`concurrent 4` would do the same there: the host does an action of a pack whichever word is written, and four programs are four processes. The two words differ for an action of the file that computes:

```text
# Counts the words of each file of a folder, on every core.
action main(folder = ".") {
  _words p each p in file.glob(path.join(folder, "*.txt")) parallel 8 as counts
  out.print f"{sum(counts)} words"
}

action _words(p: text) {
  let n = 0
  for line in file.lines(p) {
    set n += len(split(line, " "))
  }
  return n
}
```

Each use of `_words` is a run of its own on a thread of the host. It has its argument and nothing else of the script's run, so it cannot read the standard input or wait for a program that another step started: `cotl check` says so, and names `concurrent` for such a call.

### What ends with the run

A run ends as done, as failed, or as stopped by a signal. In each case, after the deferred steps of the language:

- a program that the run started with `proc.start`, and that still runs, is ended;
- a file or a folder that the run made with `file.temp` is removed.

A script says `stay=true` or `keep=true` where it wants otherwise. So `defer` is left for what only the script knows how to undo.

### The status

- A run that ends as done gives 0.
- A run that fails gives the `exit_status` of its failure, where the failure has one, 128 and a signal's number where a signal ended a program, and 1 otherwise. A failed `proc.run` has the program's status, so a script that wraps a program ends as the program did, with nothing written for it.
- A script chooses its status with `script.fail`: `script.fail "usage: deploy SERVER" status=2`.
- 2 means that nothing was done: the file has an error, or the command line does not fit.

### Known before it runs

- **All of the file is read first.** A misspelt name in its last line stops the script before its first step, with the line and a fix.
- **`cotl effects`** lists each program that the file may start and each file that it may write or remove, with the arguments that are written and, where the text says it, the most times each can happen. Inside a `while` and a `for` over lines no number can be given. With `--since` it says how a script differs from a list of it that was approved ([RFC 0017](0017-a-language-for-rules-and-steps.md#a-list-that-was-approved)). Below each it names what the arguments are computed from and what decides whether it happens: an argument of the command line, a variable of the environment, the answer of a step.
- **`cotl run --dry-run`** works the run out for a command line and starts nothing: it prints each call that the run would make.

### The same run once more

- **`cotl run --record FILE`** does the run, and writes down each thing that the run asked of the host and what it was answered: the facts that it read, the calls that it made with what they gave, the lines that it was given.
- **`cotl run --replay FILE`** does the run again from that file. No program is started, no file is written and no time is waited: each answer is the one of then. A script that failed at night is looked into in the morning without a second deploy, and a changed script is tried against what the machine answered that night. Beside it, `cotl effects --since` says what a new version may do that the old one did not.

### What a host for scripts leaves out

The packs hold what at least three of the forty measured programs used, and what those need. Anything else is a program away: a script that wants an archive starts `tar`. The facts of the script and of its machine are the exception. The count could not tell them from the names that a program gives, and they are what a script cannot learn without starting a program. The hash of a file and the lines that come one at a time are here by another count, that of the 119 Python scripts: two of the forty programs asked for a hash, and 38 of those 119 import `hashlib`.

## Specification

This specifies the host `cotl run`: how it takes a file and a command line, how a run ends, its place, its packs, its failures, and what it adds to the tool `cotl`. The language, packs, places and the tool are those of [RFC 0017](0017-a-language-for-rules-and-steps.md#specification). It is for people who write scripts, authors of agents, authors of other hosts that mount these packs, and tests. The requirements use must, should and may.

### Stability and version

Version 0. `cotl describe` reports the version of each pack. Until `cotl` ships it, nothing here carries a promise of compatibility. Within a version, what RFC 0017 says of a pack holds, and:

- an option of `cotl run` keeps its meaning;
- the way from a command line to arguments does not change for a head that stays the same;
- a status keeps its meaning.

### Quick start

The file `deploy.cotl` of [A script is an action](#a-script-is-an-action), made executable:

```text
$ ./deploy.cotl
usage: deploy.cotl SERVER [--dry]
  Builds the site and puts it on a server.
  SERVER  text
  --dry   bool, false without it
$ echo $?
2
$ cotl effects deploy.cotl
deploy.cotl:4: starts: proc.read ["git", "status", "--porcelain"]; in main; at most 1
deploy.cotl:6: starts: proc.run ["make", "build"]; in main; at most 1
  by the answer of proc.read (line 4)
deploy.cotl:7: starts: proc.run ["rsync", "-a", "--delete"] + … + ["public/", f"{…}:/srv/site/"]; in main; at most 3
  command from the argument server
  command by the argument dry
  by the answer of proc.read (line 4), the answer of proc.run (line 7)
deploy.cotl:9: prints: out.print f"the site is on {…}"; in main; at most 1
  text from the argument server
  by the answer of proc.read (line 4)
$ ./deploy.cotl web1
```

The last line runs it: `make` and `rsync` write to the terminal as they work, and the script ends with 0, or with the status of the program that failed.

### Terms and invariants

| Term | Meaning |
|---|---|
| Script | A file of cotl that `cotl run` takes. |
| Entry | The action of a script that a command line starts: `main`, or the one that the command line names. |
| Command | A list of texts: a program, and then its arguments. |
| Started program | A program that `proc.start` began, which runs beside the run. |
| Status | The number with which a program ends, 0 to 255. |
| Lines | A stream of RFC 0017 whose elements are the lines of a file, of the standard input or of what a program writes, each without its line end. |

Invariants, beside those of RFC 0017:

1. The host hands no text to a shell. An element of a command reaches the program as one argument, as it is.
2. A script whose file has an error does nothing: no step of it is done.
3. A program's status that the step does not name in `ok` is a failure of the step.
4. When a run has ended, however it ended while the host ran, no program that `proc.start` began without `stay` runs, nor anything that stayed in such a program's process group, and no file that the run made with `file.temp` without `keep` is there.
5. A run that failed never ends with status 0.
6. `cotl run --dry-run`, `cotl effects` and `cotl check` use no action.
7. A run does one step at a time. The uses of a call for each element with `concurrent` take turns at their steps, and what they wait for goes on side by side. The uses of an action of the file by a call with `parallel` are runs of their own, which a worker of the host does apart, and a script gives the same whether they are done so or take turns.
8. A replay starts no program, sends no signal, writes and removes no file, and waits for no time. It reads the recording, the files of the script, and the files of `--place` and `--pack`, and nothing else of the machine. Of the actions it does `out.print`, `out.error` and `out.write` alone.

### Format and semantics

#### The file

- A script is a file, UTF-8, of the language of RFC 0017, read at the place `run`, together with the files that it uses.
- The script may say its place in its first line, as RFC 0017 has it for [a file that says its place](0017-a-language-for-rules-and-steps.md#the-language-a-file-that-says-its-place). `place run` says what this host does without the line. `place "FILE"` names the file of a place by a path from the folder of the script, and the host takes that file as `--place FILE` gives one, by the same rule, but with no limit higher than that of `run`. Where the line and `--place` both speak, they lead to the same file, or the line says `place run`, and in both cases the place is that of `--place`. After the place the line may name packs, as [Packs from a program](#packs-from-a-program) has it. A line that says otherwise than `--place`, that names `serve` or a place that this host does not have, that names the lines of a source, or that names a file which cannot be taken as a place or as a pack, is `not_here` at that part of the line: the host prints the finding on the standard error and ends with status 2, and nothing is done.
- The host reads all of them and computes their examples before anything is done. With an error, or with an example that does not hold, it prints the findings on the standard error and ends with status 2.
- A first line that begins with `#!` is a comment, as every line that begins with `#`, and is no part of the description of an action below it.
- A rule, and `keep`, are `not_here` at this place, as RFC 0017 has it for a place that mounts no event and does not keep.
- The entry is `main` where the file has that action. Otherwise it is the action that the first word after the file names, among the actions whose names do not begin with `_`. Such an action may have the name of a word that begins a step, as `stop` or `wait`: the command line uses it, and a step cannot, by RFC 0017. A word that names none of them, and no word, print the list of those actions, each with the first line of its comment, on the standard error, and end with status 2. A first word `--help` prints that list on the standard output, and ends with status 0. An action of a file that the script uses is no entry.

#### The command line

`cotl run [--dry-run [--assume NAME=VALUE …] | --record FILE | --replay FILE] [--trace] [--place FILE] [--pack FILE]… [--parallel WAY] FILE | - | -e CODE [WORD …]`

| Option | Does |
|---|---|
| `--dry-run` | Works the run out and uses no action: prints each call that it would make on the standard output, as `cotl try` does for the entry with these arguments, each as a line of `--trace` is. Each action gives `none`, or what an `--assume NAME=VALUE` before `FILE` says for it, where `VALUE` is a value as a file writes it and `NAME` an action or a fact of the place; a use of `script.fail` ends the run there, as failed, where no `else` follows it. A fact is read as in a run, or is what an `--assume` says for it; a stream is given a list, and gives its elements. A `NAME` with arguments is for the calls that fit it, and where nothing else is assumed for that name, a call that does not fit ends the dry run with status 2, and nothing is read for it ([RFC 0017](0017-a-language-for-rules-and-steps.md#the-language-examples)). No time is waited, as in an example of RFC 0017. The standard input is read where it is no terminal; at a terminal, `script.input` is empty and `script.lines` has no line. A `for` over the lines of a program has no line, since no program is started. The run is held to the limits that RFC 0017 gives a run that is worked out and not done, and the output says where it stopped: the line of a failure and the status are those of a run. No use is done apart, and a call that takes more than 64 MiB to write fails with `limit`. |
| `--trace` | Prints each call on the standard error before it is done, with its file and line. A line is `FILE:LINE: ` and the call as a file writes it: the main argument without its name, the others as `NAME=VALUE`, and each value as RFC 0017 has a file write a value. A call that takes more than 64 MiB to write has `…` for its arguments. |
| `--record FILE` | Does the run, and writes to `FILE` what it asked and what it was answered ([A recording and its replay](#a-recording-and-its-replay)). |
| `--replay FILE` | Does the run again from that file, and does nothing outside. The entry and its arguments are those of the recording, so no word stands behind the script. |
| `--place FILE` | Takes the place from a file, with the packs of this host. The place may have less than `run`, and more in one thing alone: the numbers of its `limits` may be higher ([The place](#the-place)). One that mounts a name that `run` does not, that keeps, or that has a higher level or more uses side by side is refused, and the message says each thing that is more. The first line of the script may name the file in place of the option, and then its `limits` are no higher than those of `run` either. |
| `--pack FILE` | Mounts the pack of this file beside those of the place, and may stand several times ([Packs from a program](#packs-from-a-program)). |
| `--parallel WAY` | Says how the uses of an action of the file by a call with `parallel` are done. `threads`, which is taken without the option: by threads of the host, as many at a time as the call says. `processes`: by processes of the tool, as many, so that a use which ends by a fault fails with `lost` and the run goes on. `turns`: in the run, as the uses of `concurrent`. |

The options of the tool stand before `FILE`, and are read as every command of the tool reads its words ([RFC 0017](0017-a-language-for-rules-and-steps.md#the-tool)): a value is the next word or stands behind `=`, an option of one value is given once and an `--assume` once for a name or a call of it, `--` ends the options, and `--help` or `-h` prints what `cotl run` takes. A word before `FILE` that begins with `-` and is none of these is refused, with the lines of the command's use. Every word after `FILE` is the script's. The words become the arguments of the entry:

1. The words are read from left to right. Before a word `--`, every word that begins with `-` is an option, but for the word `-` alone and for a number with a `-` before it, as `-4` and `-0.5`: no name begins with a digit. After `--`, no word is an option. A word that is an option is never taken as a word of 5: one that names no parameter is an error, by 8.
2. The option `--NAME` gives the parameter `NAME`, where a `-` in the word stands for a `_` in the name. The option of a parameter whose name is one letter is `-N`. Letters are not joined: `-fv` is not `-f` and `-v`, and names no parameter. Nor is a value joined to a letter: `-j8` names no parameter.
3. An option takes its value from the next word, whatever that word begins with, or from what follows `=`, as in `--NAME=VALUE` and `-N=VALUE`. A word that was taken as a value is nothing else: it is no option, no `--` and no `--help`. A parameter of type `bool` takes no value: `--NAME` is true and `--no-NAME` is false, and for a name of one letter `-N` and `--no-N`. Where the head also has a parameter `no_NAME`, the option `--no-NAME` is that parameter's.
4. A parameter of type `list` or `[TYPE]` gets one element each time its option is given. The option of any other parameter may be given once.
5. The options are taken first, wherever they stand, but for an entry of 9. Then each word that is not an option goes to the first parameter that has no value yet, in the order of the head, passing over those of type `bool`. A parameter of type `list` or `[TYPE]` takes every such word that is left.
6. A word is the text of a parameter of type `text`, is read as a number for `num`, with or without a `-` before it, and for `int` as one that is whole and within its range: `4`, `-4`, `2.0` and `1e3` are, and `1.9` is not. It is read as a number with its unit for `duration`, as a file writes it, `90s` or `1.5h`, with or without a `-` before it, and as a text of RFC 3339 for `time`, must be one of the texts of an `enum`, and is read as JSON for `record`. An element of a `[TYPE]` is read as a word for that type is, and one of a `list` is a text. For a declared record the word is read as JSON, and the record by its declaration as a host's argument is, so that a text of RFC 3339 is a time there, a number of seconds a duration and a text in base64 bytes.
7. `--help` among the options prints the usage on the standard output and ends with status 0, unless the entry has a parameter `help`. What is read first decides: after an error of 8, a `--help` further on is not reached.
8. An option that names no parameter, an option without its value or given once too often, a word that no parameter is left for, a value that cannot be read, and a parameter without a default that got no value, print the usage on the standard error and end with status 2. Nothing is done.
9. An entry whose last parameter is of type `words` hands words on. Its words are read once, from the left: each is an option, or a word of 5, as it comes, until every parameter before that one has a value. From there on no word is an option, a `--` or a `--help`: each word that is left is an element of the list, as it is. Where none is left the parameter got no value, so that `args: words = []` may be started without a word and `args: words` takes one at the least, by 8. The parameter has no option of its own, so where it is named `help`, a `--help` before it is still the usage of rule 7. An entry has one such parameter at the most, as its last, and those before it have no value after `=` and are of no type `bool`, `list` or `[TYPE]`. An entry with any other head that has one is not started: the host names the parameter on the standard error and ends with status 2. The other entries of the file start as ever. `cotl check` tells such a head as the warning `unfit_head`, of `main` alone where the file has one, and else of each action whose name does not begin with `_`.
10. A parameter of an entry cannot be `bytes`, nor a list of which a word cannot say an element: `[bool]`, `[bytes]`, `[list]`, `[words]` and a list of lists. Where `main` has one, the file has an error there, `unfit_head`. For `bytes` its `hint` names `file.bytes`: a word of a command line is a text, and might be meant as hexadecimal digits, as base64 or as the path of a file. For a list of lists it says to take a declared record, or a file. Another action that has one is told of as the warning of 9 and is not started, since it may be there for the files that use this one.

The usage is one line with the name of the script and the parameters as the command line takes them, then the comment lines above the action, then each parameter with its type and its default.

#### A script without a file

`cotl run - [WORD …]` reads the script from its standard input, up to the end of it. `cotl run -e CODE [WORD …]` takes the next word of the command line for the script. Either stands in the place of `FILE`: the options of the tool stand before it, and the words behind it are the script's.

- What is given is a whole file of the language, with an action to begin at. There is no shorter form: the same text, saved under a name, is the same script. Its examples are computed first, and the limits are those of a file.
- Its folder is the folder in which the command was started. The paths of `use`, `pack` and `place` begin there, and `script.dir`, and `script.here` in it, are `script.cwd`. It has no path, so `script.path` fails with `not_there`.
- Findings, failures and the lines of `--trace` name it `-` or `-e`, as in `-:3:5`. A file of that name is written `./-` or `./-e`.
- With `-`, the standard input holds the script and nothing else. A script that names `script.input`, `script.bytes` or `script.lines`, itself or in a file that it uses, is refused before anything is done, with the status 2, and the message says to give it with `-e` or as a file. With `--replay` it is not, since its input comes from the recording. A program that it starts has no standard input, unless the step gives it one. With `-e`, the standard input is the script's, as with a file. The questions of `ask` stand at the terminal, so both can ask.
- `--dry-run` works out such a script like any other. `--record` writes no `script.path` for it. `--replay` is given the script again, by any of the three ways, and tells by its text whether it is unchanged.
- A system limits the length of a word of a command line, Linux to 128 KiB. A longer script is given with `-`.

#### The run and its end

- The host does the steps of the entry in order, as RFC 0017 says for a run.
- `wait until` computes its value again every 100 ms, since this host is not told when a file or a variable changes.
- **Uses side by side.** A call for each element with `concurrent N` or `parallel N` has up to N uses going on at a time, and a run never more than the place's `parallel` in all, as RFC 0017 counts them. A program that is started for one of these uses, by the call itself or by an action of the file that it uses, writes to the script's output as it runs, so the lines of several may stand mixed; `proc.read`, or `to` with a file for each, keeps them apart. Such a program has no standard input unless `input`, `from` or `input_open=true` gives it one. A `within` is of each use. When a use fails, RFC 0017 says what follows: no further use begins, and those that go on are awaited. At a signal, each program that the uses wait for is sent it.
- **Uses apart.** The uses of an action of the file by a call with `parallel` are done by workers: threads of the host, or processes of the tool with `--parallel processes`. A worker is started when a use comes and none is free, so there are as many as uses go on at a time, which the calls say and the place lets, whatever the machine has of cores. It stays until the run of the script has ended, so the next use finds it with the script loaded. It loads the script from the texts that the host read at the start, so no file is read twice. A worker is a host of its own for its use: it starts and awaits the programs of the use, reads its files and its lines, and prints what it prints. What a use made with `file.temp` is the run's once the use has ended, and goes with the run. A use is given its arguments written out, and gives back what it gave or its failure in the same way: a value is never shared between two threads. Of the actions of a pack that a call with `parallel` uses itself, the workers do `file.write`, `file.copy`, `file.move` and `file.remove`, which may take long on one core; any other is done in the run, as with `concurrent`.
- **The room of a use apart.** The `parallel` of the place is of the whole run, with its uses apart. A use apart counts as one of it where its action has no call with `concurrent` or `parallel` in its steps, itself or through the actions that it uses. Where it has, the use counts as the place's `parallel` divided by the number that its call says, a whole number of 1 or more, and the calls inside it have that many uses at a time: at the 64 of this place, each use of a call with `parallel 8` has room for 8.
- **What is of the run** is marked `of_run` in the packs of this host: `script.input`, `script.bytes`, `script.lines`, `proc.start`, `proc.write`, `proc.wait`, `proc.stop`, `proc.lines`, `ask.confirm` and `ask.text`. There is one standard input and one terminal, and a started program is known to the run that started it, which ends it. An action of the file that a call with `parallel` uses reaches none of them, by RFC 0017: a script hands such a use what it needs as an argument, or says `concurrent`.
- **Uses apart at the end of a run.** At a signal each worker ends its use as the run is ended: the programs of the use are sent the signal and have their 5 s, its deferred steps are done, and all of it is within the 15 s of the run's deferred steps. A second signal ends them at once. A worker process whose host is gone ends its use, with its deferred steps, and then itself. Worker processes write to the standard output themselves: to a pipe a line of up to 4,096 bytes is whole, and a longer one may be cut by a line of another worker.
- **When the run ends,** as done or as failed, the host ends each started program that still runs and was not started with `stay`, the latest first, and then removes what `file.temp` made without `keep`. This comes after the deferred steps.
- **A started program has a process group of its own.** A signal from the terminal does not reach it, and what it starts is in its group unless it leaves. The `pid` of a started program is that of its first program, which leads the group, also with `pipe`. The host holds a started program that has ended until `proc.stop` or the end of the run, so that its number names no other process meanwhile; past 64 of them it lets the oldest go, and a `proc.stop` of that one sends no signal. A program of `proc.run` or of `proc.read` is in the script's group: the terminal's signals reach it, and it can read the terminal.
- **Ending a program** is the signal TERM, and KILL after 5 s to what still runs. For a started program both go to its process group, and KILL goes to each of its own programs that still runs by that program's number as well: one that left the group, as a program that `setsid` starts does, is not reached through the group, and the host would wait for it without an end. For a step whose programs are ended, at its `within` or with the run, both go to its programs and to all that these started: before the first signal, and again before KILL, the host asks the system which processes run under them. It stops each one with the signal STOP while it looks, so that none starts another one meanwhile, and lets them go on once the signal that ends them is sent. The step is over when none of them runs. A process whose own parent has ended is not found there and runs on: one that a program left in the background before, and one that a program still starts as it ends by the signal.
- **A program that the host cannot end.** The system may refuse the host's signal to a program: to one that runs as another user by now, as what `sudo` started does, and under a filter of the system that lets the host signal nothing. No signal of the host ends such a program, so the host does not wait for its end. A `proc.stop` of it fails with `refused`: at once where the first signal is refused, and otherwise when KILL is. A step whose program is to be ended, at its `within` or with the run, waits its 5 s after TERM, and ends when KILL was refused: at its `within` it fails with `late`, as it would have. At the end of the run the host waits for no such program. For each program that it was to end and that runs on, it then says a line on the standard error, `FILE: refused: NAME, process NUMBER runs on: the system does not let this host signal it`, and a run that would have ended with 0 ends with 1: something that it started is still there, which a status of 0 would hide. A program that has ended by itself is no such failure, and a process that is no more is ended. Under a filter that lets the host signal nothing, the host cannot ask the system whether a group has a member left: there a started program whose own programs have ended counts as ended.
- **A signal.** At INT, TERM or HUP the host ends the run, as RFC 0017 says for a host that ends a run. The program that a step waits for is sent the same signal, where the system has not already sent it, and has 5 s to end by it: what still runs then is sent KILL, and a second such signal sends KILL at once. All that this program started is ended with it. Where the terminal sent the signal to the script's group, the host sends it on to the processes that have left that group. Where the program itself has already ended by the signal, the host does not find them, and they run on. A run that computes and asks the host for nothing is ended where its units are counted, and long work of the host itself, as the hash of a file, the walk of a pattern and the copy of a folder, between its parts. A run that is in the middle of deferred steps does that `defer` to its end first, as RFC 0017 has it: what a deferred step waits for is waited for still, and its program is not sent a signal that a process sent to the host alone. A signal that the system sends to that program itself reaches it without the host: that of ctrl+c at a terminal, which goes to every program of the run, and that of a service manager which signals every process of its unit. Where the program ends by it, its step has failed, which ends that `defer` unless an `else` takes the failure. Only a call is waited for so: a deferred step that computes when the signal comes fails with `limit`, and so does one for which the host does such long work then. The deferred steps have 15 s, which is longer than the 5 s that a `proc.stop` waits. A program that one of them still waits for at that time is ended as one is at its `within`, and a second such signal ends the deferred steps at once, with the programs that they wait for. Then the run's end is as above.
- **A signal that is ignored.** One of INT, TERM and HUP that is ignored when the host starts stays ignored: the host does not end at it, and the programs that it starts have it ignored as well. Whoever started the host said so, as `nohup` does, and a shell for what it starts behind `&`.
- **An output that nobody reads.** When what read the script's standard output or its standard error has gone, a write of `out.print`, `out.error` or `out.write` ends the run as the signal PIPE would, and the host is not ended by that signal itself: the deferred steps have 15 s, and the run's end is as above. What a deferred step writes to an output that nobody reads is let go, and the step is done: the rest of its `defer` is done still.
- **A host that does not return from the system,** as one that opens a pipe with a name to write into it while nobody reads it, takes no signal there. A second signal that comes 2 s or more after the first ends the host at once, with 128 and the signal's number, and nothing of the run's end is done. A fact that reads a pipe is none of these: a signal ends it at once, whether it waits for something to open the pipe or to write into it.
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
| A replay that came to a question which its recording does not answer | 2 | One line, `FILE:LINE: not_recorded: MESSAGE`, or `replay_differs` in place of `not_recorded` ([A recording and its replay](#a-recording-and-its-replay)). |
| Ended at a signal | 128 and the signal's number | Nothing. |

What `main` returns is not used.

**Errors that were kept and that nobody took.** Where a run ends as failed, and the failure is that of a step with `errors="keep"`, the host writes the kept text on the standard error, before the line of the table. The step showed it nowhere, and the script did not take the failure, so without this the person would read that a program ended with status 2 and not why. A step that is to say nothing in any case has `errors="drop"`.

#### The place

```json
{"place": "run", "level": 3, "packs": ["clock", "env", "file", "files", "proc", "out", "script", "ask", "http"],
 "only": ["clock.now", "env", "env.names",
          "file.exists", "file.read", "file.list", "file.is_dir", "file.stat", "file.glob", "file.lines",
          "file.bytes", "file.sha256", "file.hmac_sha256", "file.write", "file.copy", "file.move", "file.remove", "file.mkdir", "file.temp",
          "proc.*", "out.*", "script.*", "ask.*", "http.*"],
 "keeps": false, "parallel": 64, "limits": {"text": 67108864, "list": 1000000}}
```

- `clock`, `env` and `file` are the standard packs of RFC 0017. No event is mounted.
- The place is of level 3, and sets no `units` and no `calls`: a run ends with its steps, with a failure, or when the person ends it. The examples of a file, and a dry run, have the limits that RFC 0017 gives what is worked out and not done.
- A path that does not begin with `/` is taken from `script.cwd`. The words of a command are no such paths: they are the program's, which reads them where it starts.
- The tool reads 64 MiB of one file at most, in each of its commands: a file of cotl, a file that one uses, the file of a place or of a pack, and the standard input of `cotl fmt -`. A longer one is not read to its end, a device without an end among them: the command says so and ends with status 2, and a file that another file uses gives a finding at its `use`. The limit of a file of cotl stays the reader's, 1 MiB where the place sets no other, and a place raises it no further than what the tool reads.
- The numbers of `parallel` and `limits` are provisional. A text may hold 64 MiB and a list a million elements, where RFC 0017 has 1 MiB and 100,000, since what a program wrote is a text here: the `git log` of this repository's 173 commits is 0.2 MiB. With `-p` it is 73 MB, which is over that limit, and such an output is taken line by line. Both are counts that are not kept runs.
- **The person who runs a script may raise its limits.** `text`, `file`, `list`, `depth` and `kept` in `limits` bound the memory that a script takes. The memory is that of the machine, so the person who runs the script decides: the file that `--place` names on the command line may have higher numbers than `run`, and no number is the most. The place that the first line of a script names is what its author asks for, and it only goes lower.
- **A limit that the file of a place leaves out is that of RFC 0017, and not that of `run`.** Where `limits` has `text` alone, a list takes 100,000 elements at most. To raise a limit, begin with what `cotl describe place run --json` prints: its first line is the file of the whole place, in which a number can be changed.
- **That only `--place` may raise a limit is no boundary of trust.** The `#!` line of a script may have a `--place` too, as `#!/usr/bin/env -S cotl run --place big.json` does. Its author wrote that command line, and the person who starts the script may not have read it. A script that is not trusted is run as `cotl run --place FILE SCRIPT`, with a place of the person's own.

#### The pack proc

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
| `input` | `run`, `read`, `bytes`, `start` | A text, or bytes, which are written as they are | Its standard input. Without it, the script's for `run`, and none for the others, nor for `run` in a script that names `script.input`, `script.bytes` or `script.lines`, or that was [read from it](#a-script-without-a-file). |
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
- **`within`.** A `run` or a `read` that takes longer ends its programs, with [all that they started](#the-run-and-its-end), and fails with `late`. A `wait` that takes longer fails with `late`, and the program runs on. `proc.stop` sends its signal to the program's process group, waits for the end of its programs and of every process that is left in the group, up to `within`, 5 s without it, and then sends KILL to the group.
- **`proc.stop`** of a program that has ended gives what it ended with, and does not fail. Where the system refuses its signal, it fails with `refused` and the program runs on, as [The run and its end](#the-run-and-its-end) says of a program that the host cannot end.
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

#### The pack files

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

```text
action main(path: text, key_file: text) {
  let size = file.stat(path).size
  if size < 32 { fail "the signature does not fit" }
  let signed = file.hmac_sha256(path, key=file.bytes(key_file), count=size - 32)
  if not hash.same(signed, file.bytes(path, from=-32)) { fail "the signature does not fit" }
}
```

The effect of the facts is `reads`, of `file.remove` it is `removes`, and of the other actions it is `writes`.

#### The packs out and script

| Name | Is | Gives |
|---|---|---|
| `out.print` | An action; `text` is its main argument; also `end` | Nothing. The text is written to the standard output, and then `end`, which is a line end without it. |
| `out.error` | An action, with the same parameters | The same, to the standard error. |
| `out.write` | An action; `data` is its main argument, and takes bytes alone | Nothing. The bytes are written to the standard output as they are, with no line end. |
| `script.fail` | An action; `message` is its main argument; also `status` | Nothing: it always fails, and its `gives` is `false`. The failure has the code `failed`, the message, which is empty without one, and `{exit_status}` as its `result`: `status`, a whole number from 1 to 255, or 1 without it. It is final, so a `retry` does not use the action again. So the script ends with that status where no step takes the failure. Another `status` is `bad_arguments`. |
| `script.path`, `script.dir` | Facts | The path of the script's file, and the folder it lies in. A script without a file has the folder in which it was started, and no path: `script.path` fails with `not_there`. |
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
- A fact of this host that cannot be read fails with a code of a value, as RFC 0017 has it for `file.read`: `script.input` fails with `bad_input` where the input is not UTF-8, and with `limit` past the limit of a text. `script.lines` fails so at a line that is not UTF-8 or is over that limit.

#### The pack ask

| Name | What it is | What it gives |
|---|---|---|
| `ask.confirm` | An action; `title` is its main argument | Nothing. Where the person says no, it fails with `cancelled` |
| `ask.text` | An action; `title` is its main argument, and `initial` and `lines` may be given | The text that the person types: one line, or with `lines=true` several |

```text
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
- **How long a line may be is up to the system.** While a person types, Linux hands over at most 4,095 bytes of one line, and the rest of it is lost. macOS takes 1,023 bytes of a line and then nothing more, not even Enter: some of the line has to be deleted first, and what was typed beyond is lost. A pasted text is treated alike. A longer text comes from a file, from the standard input, or from an editor that the script opens.
- **Taking it back.** Where the person types Ctrl+D before anything else, both fail with `cancelled`, and so does `ask.confirm` at the beginning of a line after it asked again. With `lines=true` a Ctrl+D at the beginning of a later line ends the answer. That failure is final: a `retry` does not ask again for it. Ctrl+C ends the script as ever.
- **Control characters in `title` and `initial`,** a line feed among them, and characters that turn the direction of a text are shown as escapes, as `\u{1b}`. So a text that was put into them can neither forge a prompt nor steer the terminal. What takes several lines is printed before, with `out.print`.
- **One question at a time.** Where steps side by side ask, one waits for the other. Lines that were typed ahead answer the questions that come, one each, or up to Ctrl+D where several lines are asked for. Both actions are marked `of_run`, so an action that a call with `parallel` uses cannot ask.
- **A dry run** asks nothing and prints the call as any other; `--assume` says what `ask.text` gives, with `\n` where an answer has several lines. **A recording** has the answers, with the text that was typed, and a replay asks nothing.
- The effect of both is `asks`. `cotl serve` does not have this pack: nobody is there who could answer.

#### The pack http

| Name | Is | Gives |
|---|---|---|
| `http.get` | An action, its main parameter `url` | `{status, url, headers, body}`, with a text as the `body` |
| `http.bytes` | An action, its main parameter `url` | As `http.get`, with bytes as the `body` |
| `http.send` | An action, its main parameter `url` | As `http.get` |
| `http.save` | An action, its main parameter `url` | `{status, url, headers, size}`; the content is written to the file `to` |

| Parameter | Of | Type | Meaning |
|---|---|---|---|
| `url` | each | a text, `"format": "uri"` | The address, in the form that RFC 0017 gives under `hosts`, at a place without `hosts` as well. |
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

```text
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

#### Packs from a program

A pack may come from a program, which the pack's file names in `program`. A script uses its actions as it uses those of this host.

```json
{"pack": "db", "version": 1, "program": ["./db-pack"],
 "actions": [{"name": "db.query", "main": "sql", "effect": ["reads"],
   "params": {"type": "object", "required": ["sql"],
     "properties": {"sql": {"type": "string"}, "values": {"type": "array"}}},
   "gives": {"type": "array"}}]}
```

```text
place run pack "db.json"

action main(customer) {
  db.query "select id, total from orders where customer = ?" values=[customer] as orders
  for order in orders { out.print f"{order.id}: {order.total}" }
}
```

- **Which packs.** Those that the first line of the script names with `pack "FILE"`, by a path from the folder of the script, and those of `--pack FILE`. Where a link leads to a script, or to the file of a pack, its folder is that of the file that the link leads to, as for a `use`. Where both speak, they name the same files, as RFC 0017 has it. Each is mounted beside the packs of the place. A pack without `program` is refused: nothing here would do its actions.
- **With `--place FILE`,** the packs are those of `--pack` alone, and a script whose line names another is not read. `--place` is how a person lets a script do less, and a pack starts a program: the person names it. A place that the line of the script names itself, without `--place`, goes with the packs of that line. So `cotl run --place narrow.json --pack db.json orders.cotl` runs a script that begins with `place run pack "db.json"` at the narrower place, and without `--pack` it does not.
- **What is mounted** is the actions of the pack, and those of its facts that are streams. Its events are not, since this host takes no rule, and its other facts are not, as with `cotl serve`: a value never waits for a program. A use of any of these is `not_here`, and the message says that a script takes the actions and the streams of such a pack alone. A name that this host or another of the packs has already, and two packs of one name, are an error: nothing is done, and the status is 2. A pack that this host gained after 0.1.0, as `ask`, gives way instead: where a given pack has its name or one of its names, that pack stands in its place, so a script that ran before runs still. In a place that a person wrote, only a pack of the same name does so: that place lists the packs that they mean. A single name that an earlier pack gained, as `file.changed`, gives way at every place.
- **A stream of the pack** is asked for as in [RFC 0019](0019-cotl-serve-a-host-for-rules.md#the-protocol), one element after the other. Opening one is a use as any other: the first use of the pack starts the program, and so `starts` stands among the effects of each. A stream is of the run, so an action that a call with `parallel` uses does not reach it. A dry run starts no program, and there the stream has no elements, unless an `--assume` gives some.
- **`program`** is a list of texts, one at least: a command, started without a shell. An element that begins with `./` or `../` is a path from the folder of the pack's file, wherever it stands in the list, and the program is given it as a whole path. So `["python3", "-u", "./db.py"]` starts the same program from every folder. Every other element is given as it is written. A first element without `/` is looked for on `PATH`. One with a `/` begins with `/`, `./` or `../`, or the pack is refused.
- **When it starts.** With the first use of one of the pack's actions in a run, as `proc.start` starts a program: in a process group of its own, with the environment and the working folder of the script, and a pipe to its standard input and one from its standard output. Its standard error is the host's. It is started once in a run at most, however many uses there are. The list of a script's actions, `--help`, `--dry-run`, `cotl check`, `cotl describe`, `cotl effects` and `cotl try` start none.
- **What is said** is the protocol of [RFC 0019](0019-cotl-serve-a-host-for-rules.md#the-protocol). The program says `hello`, for which the host waits 5 s. The host answers with `{"kind": "watches", "watches": []}`, so that a program made for `cotl serve` finds here what it finds there. Each use is then a `call`, which has no `event`. A line `event` is passed over, and the host says so as RFC 0019 has it. One that says its `event` is answered with nothing, so that a program which waits for an answer goes on. Bytes may go without base64, where both sides say so, as with a source.
- **What fails.** A program that is not found, or that the system does not start, fails the use with `no_program`. A `hello` that does not come in time or that says another protocol, pack or version, an input that the program closed, an output that ended before the answer came and a program that ended before it fail it with `refused`. What a program wrote before it ended is read first. What it started and left behind answers nothing, also where that still holds its output. It is the step that fails: its `else` has its turn, and what stands in a `defer` is done. The program is not started again in that run. Each later use fails at once, in the same way. An answer that holds more than a value may hold here fails its use with `limit`, which no `else` takes. A line that is longer than a text may be, or that is not UTF-8, fails the use whose number stands in its first 4,096 bytes, with `limit` or `not_text`. Where these bytes do not say what the line is about, each use that waits fails so. A line that is about none, as an `event`, is passed over. The program stays in both cases, and a deferred step may still use it. One that said `"bytes": true` does not: where the host cannot read how much follows a line, it says so, closes the program's input and takes the program as ended.
- **Side by side.** The uses of a call with `concurrent` are calls side by side, which the program may answer in any order. With `parallel` there are none: every action of such a pack is of the run, as if its file said `of_run`, so a file in which a call with `parallel` reaches one is an error when it is read.
- **How long a use takes** is the program's to bound. The step waits for its answer, and a program that gives up says `failed`.
- **Its end.** The program ends after the last deferred step, which may still use it, also after a signal. The host closes its input, sends TERM to its process group after 5 s, and KILL after 5 s more to what still runs. A second signal sends KILL at once. The status that it ends with is not looked at: what became of each call was said already.
- **Known ahead.** Each use of an action of such a pack has the effect `starts`, before the words that the pack gives and also where it gives none, and `cotl effects` prints the program with it, as the file of the pack writes it. The words of the pack are its author's, and nobody holds the program to them.

#### Failures of this host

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
- `bad_arguments`, `refused` and `limit` are those of RFC 0017.
- **A text for a shell with a value inside it.** A written command, in `command` or in `pipe`, whose program is `sh`, `bash`, `zsh`, `dash` or `fish`, with `-c` and then a text with values, is an error when the file is read, `shell_placeholder`, as in cotty. Its `hint` shows the value handed over as an argument of its own: `["sh", "-c", "grep \"$1\" notes", "sh", word]`.

#### A recording and its replay

A run computes from three things: its text, its arguments, and what the host answers. So the answers, in the order in which the run was given them, are enough to do it again.

**The file.** A recording is a text of lines, each an object of JSON.

| Line | Has |
|---|---|
| The first | `recording`, the number of the format, which is 1; `cotl`, the version of the tool; `began`, the time; `files`, the script, each file that it uses, and each file of a place and of a pack: `role`, which is `named` for the script and otherwise `used`, `place` or `pack`, `path`, the way to it from the folder of the script, which itself has none, and `sha256`, as `cotl effects --json` has them; `entry`, the name of the action; `arguments`, those that the command line gave; `script`, the facts `script.path`, `script.dir`, `script.cwd`, `script.tool`, `script.os`, `script.arch` and `script.terminal` |
| A fact | `fact`, its name; `arguments`, a list; and what it gave |
| A call of an action | `call`, its number; `action`; `arguments`, a record; `at`, the file and the line |
| A stream that is opened, and closed | `stream`, its number, with `fact` and `arguments`; `closed`, its number |
| A step that begins to wait for something else | `wait`, its number, and `time`; `wait_until`, its number, and `limit`; or `next`, its number, and `of`, the stream whose element is asked for |
| An answer | `answer`, the number of the call or of the step that waits; `waited`, which is `true` where the run had nothing left to do but wait when it came; and what came: what it gave; `passed` for a time; `look` for a `wait until` that computes its value again; `at_limit` for its limit; `ended` for a stream without another element |
| A signal | `signal`, its name; `units`, the units that the run had counted since the last line of the order that a changed script is held to, which is below; and `computing`, which is `true` where the signal came upon the run while it computed |
| The last | `end`, which is `done`, `failed` or `signal`; `status`; `let_go`, which is `true` where a second signal came or the time of the deferred steps was over, so that the host did not await them, and the status says which signal it was; and `runs_on`, the programs that the host could not end, where there are some |

- What something gave is `gives` with a value, or `fails` with `code`, `message`, `result` and `final`.
- **A value keeps its kind.** `none`, a `bool`, a text, a list and a record are `null`, `true` or `false`, a string, an array and an object. An `int` is a number without a point and without an exponent, and a `num` is one with a point or an exponent, `3.0`. A duration is `{"$duration": "1500ms"}` and a time is `{"$time": "2026-12-26T08:09:47.6Z"}`, each written as RFC 0017 has a value written as a text. Bytes are `{"$bytes": "iVBORw=="}`, in base64. A record with a name that begins with `$` is `{"$record": [[NAME, VALUE], …]}`. So `clock.now`, the `modified` of a file and an argument of the type `duration` are read again as what they were, and not as the text and the number that RFC 0017 gives JSON for them. A value is read again however deep its lists and records stand inside one another.
- **A recording has the arguments of each fact,** so the `key` of `file.hmac_sha256` stands in it. It is a secret as any other that a run reads.
- **An answer has a line of its own,** which stands where the run was given it, and not at the call. With several uses at a time the lines say which program ended first, how often a `wait until` looked, and where a signal came between two answers.
- What a program writes to the script's own output, as `proc.run` lets it without `output`, does not pass through the host, and is not in a recording. What `out.print`, `out.error` and `out.write` were given is.

**Recording.**

- The file is begun when the script was read without an error and its arguments were taken, and before the first step. What stands under `FILE` has to be a file or nothing: a link, a folder or a device is refused, with status 2, and nothing is done.
- **The mode is 0600, whatever stood there.** The host makes a new file beside `FILE` that only the person can open, writes the first line, and then gives it the name `FILE`. A file that was there under that name is not written to: its mode, wider or not, is no matter, and who had it open reads nothing of the recording. The mask of the person does not change the mode.
- **What was asked is in the file before it is done.** Each line of a call is handed to the system before the call begins, and all lines before the host waits and before it ends. A run that fails, or that a signal ends, has a whole recording. The recording of a host that was killed ends at what the run was doing; the facts that it had read since its last call may be missing.
- Where the system refuses to write the file further, as on a full disk, the run goes on and the recording ends there. The host says so on the standard error, `FILE: io: the recording ends here: MESSAGE`, and the status stays that of the run: what the script did was done.
- **A line takes 256 MiB at most.** A value whose parts are held more than once may take more than any memory to write. Where a line would be longer, the recording ends there in the same way, with `FILE: limit: the recording ends here: MESSAGE`, and the run goes on. A text of a script holds 64 MiB at most, unless `--place` raises that limit, so what one program printed has room in a line. Raised limits do not raise this one.
- **The uses of `parallel` take turns** in the run while it is recorded, as with `--parallel turns`: one order of the answers is written down, and threads have none. The programs that the uses start run side by side as they would. What the uses compute is done on one core, so a script that computes much in them takes longer while it is recorded. `--parallel threads` and `--parallel processes` are refused beside `--record`.

**Replaying.**

- The script is read and checked as for a run. `--place` and `--pack` are given as they were for the run, since they say how the file is read; the line of a refusal names one that the recording has and the command line has not.
- **Every answer is the recording's.** That holds for a fact of the machine as well: `script.dir` is the folder of then, `script.terminal` says whether there was a terminal then, and on another machine or in another folder a replay gives the same. `file.temp` gives the path of then, makes nothing there, and at the end nothing is removed. What `proc.start` gave holds the `pid` of then, which is a number for the calls that follow and names no program: no signal is sent to it. A `within`, an `idle` and a `wait` take no time. `script.here` is made of the `script.dir` of then and the `path` of each file in the first line.
- `out.print`, `out.error` and `out.write` write, to the outputs of the replay. A replay shows nothing for what the programs of the run wrote there themselves; with `--trace` it prints each call before it takes its answer, and so shows where they stood.
- **The unchanged script.** The script is unchanged where the tool has the version of the recording and the files have their hashes: the script itself, whatever its name is now; the used files, each by its `path`; and those of a place and of packs by their `role`, wherever they lie now. Then the replay asks what the run asked, line for line, and ends as it ended, with its status and its line on the standard error. This holds for a run that a signal ended too, also in the middle of a computation, or while it read a fact: units are counted from the text, so the count says where it was. Where a question is another than the recording's, the replay ends with `replay_differs` and status 2: that is a fault of cotl, or a file that was changed by hand.
- **A changed script,** or another version of the tool. Calls and their answers, streams that are opened, their elements, the looks of a `wait until` and signals stand in the recording in one order, and the replay goes along it. The calls of `out.print`, `out.error`, `out.write` and `script.fail` are not of that order, nor are their answers:

  | The script | The replay |
  |---|---|
  | Calls an action | It has to be what comes next in that order: a call with the same name and the same arguments. Its line may be another. Otherwise the replay stops, so too where a `concurrent 2` was made a `concurrent 4`: the recording has an answer there before the third call. |
  | Leaves a call out, or makes two in another order | It stops at the next call that it makes: what came after was answered by a machine on which the call had been made. |
  | Uses `out.print`, `out.error`, `out.write` or `script.fail` | They are not held to the recording: each is done as in a run. A line that prints a value may be put in and taken out anywhere. Those that the recording has are passed over: none of them stands between two readings of a fact, before a `wait`, or among the calls that were not made. |
  | Reads a fact | It is given the next reading of the same fact with the same arguments that stands before the next line of that order. Where the script reads it more often there, it is given the last of these again, but for `clock.now`. A reading that the script leaves out is passed over. |
  | Reads `env`, `script.input`, `script.bytes`, or a fact of the first line | Nothing changes these while a script runs, so a reading that stands anywhere in the recording answers, and the facts of the first line also where the run never read them. |
  | Reads another fact, or one that stands only before an earlier call or behind a later one | It stops: a call between the two may have changed it. The message says where the recording has it. |
  | Has a `wait` | Where the recording has one of the same time before the next call, it passes where that one passed. Any other passes at once, and one that was left out is passed over. |
  | Has a `wait until` whose value does not hold at once | It takes the next one that the recording has before the next call, looks as often as that one looked, with the facts of each look, and comes to its limit where that one did, whatever its own limit is. It goes on where its value holds sooner. Where it would look once more than the recording has, or the recording has none, it stops. One that is left out is passed over, with its looks. |
  | Goes through a stream | Opening it is held to the order as a call is: the next has to be a stream of the same fact with the same arguments, so that a `file.lines("a")` which became a `file.lines("b")` stops there. Its elements come as they came. Where the script ends a `for` sooner, the rest is passed over. Where it asks for more, it stops, and so does another `for` over the lines of a program or of the standard input of which some were passed over. |
  | Comes to a signal | The run is ended by it as it was then, with its deferred steps, as far as they were awaited then, and with the status of the signal. That is where the order has the signal: when the script has been given what stands before it, and next asks for something of the order or waits. Where the signal came while the run read a fact, it is when the script reads that fact there, for which the run was given nothing. Where it computes or prints there without an end, it is when it has counted more units since the line before in the order than the run had. |
  | Ends while the recording has more calls | The run has ended as it ended, with its status. A line on the standard error says how many calls of the recording were not made, and names the first. |

  The entry is the recording's. Its arguments go to the parameters of the same names: a name that the head no longer has, a value of another type, and a new parameter without a default end the replay before the first step, with status 2. A parameter that the command line did not give has the default that the script has now.
- **A replay that stops** does not guess an answer. It ends with status 2, on the standard error stands `FILE:LINE: not_recorded: ` with what the script asked and what the recording has there, and the steps end where they are: it is no failure of the script, so no `else` and no `retry` takes it, and no `defer` is done. It stops so too at the end of a recording that was cut. The status 2 tells it from a script that failed then and fails so again, unless the script ends with 2 itself; the line tells the two apart in any case.
- `--dry-run`, `--assume`, `--parallel` and `--record` are refused beside `--replay`, as `--dry-run` and `--assume` are beside `--record`. `--trace` goes with both. A recording whose number of the format the tool does not know is refused with status 2. So is one whose first line is longer than 256 MiB; at a longer line behind it the replay stops, with status 2.

The script of [A script is an action](#a-script-is-an-action), after a night on which the server did not answer:

```text
$ cotl run --record last.rec deploy.cotl web1 2> /dev/null
$ cotl run --replay last.rec deploy.cotl
deploy.cotl:7: exit: rsync ended with status 255
$ echo $?
255
$ sed -i 's/"build"/"release"/' deploy.cotl
$ cotl run --replay last.rec deploy.cotl
deploy.cotl:6: not_recorded: the script calls proc.run ["make", "release"], and the recording has proc.run ["make", "build"] here (deploy.cotl:6)
$ echo $?
2
$ sed -n 2,5p last.rec
{"call": 1, "action": "proc.read", "arguments": {"command": ["git", "status", "--porcelain"]}, "at": "deploy.cotl:4"}
{"answer": 1, "gives": ""}
{"call": 2, "action": "proc.run", "arguments": {"command": ["make", "build"]}, "at": "deploy.cotl:6"}
{"answer": 2, "gives": {"exit_status": 0}}
```

#### The tool

`cotl` gains what a host needs, beside the commands of RFC 0017:

| Command | Does | Exit status |
|---|---|---|
| `cotl run …` | As above. | As above |
| `cotl check FILE …`, `cotl effects FILE …`, `cotl try FILE:LINE …` | Without `--pack` and `--place`, they read each file at the place that its first line says, and a file without that line at the place `run`. `--place run` says the same of a file without the line, and a file whose line says another place is then not read, as RFC 0017 has it. With `--place FILE` and no `--pack`, the packs are those of this host. With `--place run`, and with a line that names `run`, `--pack` mounts packs from programs as `cotl run` does. The file of a place with `--pack` may be of one of several hosts, as said below. `--pack` without `--place` reads a file without that line at a place of those packs alone, as RFC 0017 has it. | As in RFC 0017 |
| `cotl describe place [NAME \| --place FILE] [--pack FILE]… [--json]` | Prints a place and the entries of its packs, with the packs of `--pack` and the place of `--place` as `cotl check` takes them, but that `serve` keeps nothing here: objects of kind `place`, `fact`, `action` and `event`. The text for a person says at its head that the steps and the functions of the language are beside these, in `cotl guide language`. Without a name, `run`. | 0; 2 when no place has that name |
| `cotl describe fact\|action\|event [NAME] [--place FILE] [--pack FILE]… [--json]` | Prints that entry, or all of its kind, of the place that `--place` and `--pack` name; without them, of `run`. A name that is there as another kind, or as a function of the language, is told with the command that prints it. | 0; 2 when nothing has that name |
| `cotl describe pack NAME` | Prints a pack of this tool as the file that `--pack` reads: one JSON object, with no `kind` and no line of a summary, with `--json` and without. So `cotl describe pack clock > clock.json` gives a file that can be used. Its `clock` has the fact `clock.now`. A host that mounts `cotl_rules::clock()` alone does not give that fact, and its pack is `cotl_rules::CLOCK`. | 0; 2 when no pack has that name |
| `cotl guide [TOPIC]` | Prints the guide, in Markdown: `language`, `run`, `moving`, or all. | 0; 2 for a topic that is not known |

- **The file of a place with packs beside it,** those of `--pack` or of the first line, may be the place of another host, of `cotl serve` or of `cotl run`. These commands, `cotl describe` and the language server take the first of these that holds:
  1. The first line of the file that is read names `run` or `serve`: that host. `cotl describe place` reads no such line.
  2. `--lines` is there: `cotl serve`.
  3. The place lists one pack at least, each pack that it lists is one of those beside it, and one at least of those beside it has no `program`: a place of its own host, with these packs, as RFC 0017 has it. Nothing of this host or of `cotl serve` is mounted there, and no program is started.
  4. The place has `keeps`, or there is one pack beside it, whose file has no `program`: `cotl serve --place FILE --pack FILE`.
  5. Otherwise `cotl run --place FILE --pack FILE …`. So a place that lists nothing but packs with a `program` is one for scripts, and `cotl effects` prints `starts` and the program there.

  A pack with `program` that is also the source of a file of rules is thus read as one for scripts, unless the file of rules begins with `place serve`. The rules of the host that is found hold in full, so `cotl check` finds what that host would find. Where a name is missing since the place was taken for one of `cotl serve`, the hint says so: of its facts a source gives streams alone. Where the place lists a pack that was not given, the hint names it, with the `--pack` that is wanting.
- **The guide** comes with the program, so it fits the version. `language` is the language on one page, with the list of the words that are never names: the pages of the form's measurement lacked it, and three programs gave a thing such a word as its name. `run` is this host on one page: its packs, the command line, the status. `moving` says how a shell script, a justfile and a small Python script are written again, with what cannot be carried over and how to say so. Each example in it is one that `cotl check` accepts, and the tests check each.
- **`moving`** has at least these, for a shell script and for a Python script:

| In a shell | Here |
|---|---|
| `x=$(cmd)` | `proc.read ["cmd"] as x` |
| `cmd \|\| true` | `proc.run ["cmd"] else pass` |
| `cmd1 \| cmd2` | `proc.run ["cmd1"] pipe=[["cmd2"]]`, or the functions of the language on what `proc.read` gave |
| `cmd > file`, `cmd > /dev/null 2>&1` | `to=file`; `output="drop" errors="drop"` |
| `cmd < file`, `cmd 2> file` | `from=file`; `errors_to=file` |
| `env -i A=1 cmd` | `env={A: "1"} inherit_env=false` |
| `cmd1 2>&1 \| cmd2` | `proc.run ["cmd1"] pipe=[["cmd2"]] errors="pipe"` |
| `umask 077` | `mask="077"` on the steps whose programs make files or that write one with `to`, and a mode where the script makes one itself, as `file.mkdir dir mode="700"` |
| `mkdir -m 700 dir` | `file.mkdir dir mode="700"` |
| `trap 'rm -rf "$tmp"' EXIT`, `mktemp -d` | `file.temp dir=true`, which is removed with the run; `defer { }` for the rest |
| `cmd &`, `wait`, `kill` | `proc.start`, `proc.wait`, `proc.stop` |
| A loop that tries again with `sleep` | `retry N wait D` on the call |
| `set -x` | `cotl run --trace` |
| `$1`, `getopts` | The parameters of `main` |
| `for f in *.md` | `for f in file.glob("*.md")` |
| `export NAME=value` | A record with a name, given as `env=` to the calls that need it |
| `cd folder` | `folder=` on the calls that need it |
| `cp a dir/`, `mv a dir/` | `file.copy "a" to=path.join(dir, "a")`: `to` is the path itself, and no folder to put it in |
| `while read -r line; do …; done < file` | `for line in file.lines(file) { }`, and `script.lines` for the standard input |
| `cmd \| while read -r line` | `proc.start ["cmd"] output="read" as p`, then `for line in proc.lines(p) { }` |
| `coproc`, `mkfifo` to talk with a program | `proc.start ["cmd"] output="read" input_open=true as p`, then `proc.write` and `proc.lines` |
| `while [ … ]`, `until` | `while VALUE { }`; `retry` and `wait until` where the loop only tries again or waits |
| `xargs -P 4`, or `cmd &` in a loop and `wait` | `proc.run ["cmd", f] each f in files parallel 4` |
| `source lib.sh`, `. lib.sh` | `use "lib.cotl" as lib` |
| `sha256sum file` | `file.sha256(file)` |
| `head -c 8 file`, `tail -c 8 file` | `file.bytes(file, count=8)`, `file.bytes(file, from=-8)` |
| `xxd -p file`, `base64 file`, `base64 -d` | `hex.encode(file.bytes(file))`, `base64.encode(file.bytes(file))`, `base64.decode(t)` |
| `gzip -dc file`, `zstd -dc file` | `gzip.decode(file.bytes(file))`, `zstd.decode(file.bytes(file))` |
| `openssl dgst -sha256 -hmac "$KEY" file` | `hex.encode(file.hmac_sha256(file, key=utf8.encode(secret)))` |
| `exit 2` | `script.fail "why" status=2`; a `fail` with a text ends with 1 |

| In Python | Here |
|---|---|
| `subprocess.run([…], check=True)`, `subprocess.check_output([…])` | `proc.run […]`, `proc.read […] as text` |
| `subprocess.run([…], capture_output=True)` | `proc.run […] output="keep" errors="keep" as r`, with the statuses that are not a failure in `ok` |
| `[sys.executable, other]` | `[script.tool, "run", other]` |
| `argparse` | The parameters of `main` |
| `try:` with `except:`, and `finally:` | `else { }` after the step, where `failed` is the failure; `defer { }` |
| `sorted(xs, key=lambda x: x.size)` | `sort(xs, by=x => x.size)` |
| `d[k] = v`, `xs.append(x)`, `n += 1` | `set d[k] = v`, `set xs += [x]`, `set n += 1` |
| `for line in f:`, `for line in sys.stdin:` | `for line in file.lines(path) { }`, `for line in script.lines { }` |
| `pool.map(work, xs)` | `work x each x in xs parallel 4 as results` |
| `ThreadPoolExecutor(8).map(fetch, urls)`, `asyncio.gather(…)` | `fetch u each u in urls concurrent 8 as pages` |
| `sys.path.insert(…)` and `import lib` | `use "../lib/lib.cotl" as lib` |
| `hashlib.sha256(…)` of the bytes of a file | `file.sha256(path)` |
| `open(p, "rb").read()`, `open(p, "wb").write(b)` | `file.bytes(path)`, `file.write path text=b` |
| `sys.stdin.buffer.read()`, `sys.stdout.buffer.write(b)` | `script.bytes`, `out.write b` |
| `subprocess.check_output([…])` of what is no text | `proc.bytes […] as b` |
| `hmac.compare_digest(a, b)`, `int.from_bytes(b[:4], "big")` | `hash.same(a, b)`, `bytes.int(bytes.part(b, 0, 4), order="big")` |
| `gzip.decompress(b)`, `zlib.decompress(b)` | `gzip.decode(b)`, `zlib.decode(b)` |
| `struct.unpack_from(">I", b, 16)` | `bytes.int(bytes.part(b, 16, 4), order="big")` |
| `class`, and a function that a name holds | Not here: a record, and a function of the file |
| `requests.get(url)`, `requests.post(url, json=x)`, `urllib` | `http.get url as got` and `http.send url json=x as got`, and then `got.body` |
| `sys.exit(2)`, `parser.error(…)` | `script.fail "why" status=2` |

### Detection and fallback

- `cotl describe place run --json` says what this host has, with the version of each pack. A script that needs a newer pack is refused when it is read, by the name that is not there.
- A script whose first line names `cotl run` fails to start where `cotl` is not installed, with the shell's own message.
- Where `env` has no `-S`, the first line names the path of a small file that starts `cotl run "$@"`.

### Relation to existing protocols

- **RFC 0017.** This is a host by its specification: it adds a place, four packs, and commands of the tool. See [Compatibility and migration](#compatibility-and-migration) for what that RFC says differently from now on.
- **cotty.** `cotl run` knows nothing of cotty and needs none of it. An action of a person's cotty files that wants a script starts it with `command.run`. The words `else`, `retry` and `defer`, the failure's record and `shell_placeholder` mean the same in both.
- **The shell.** A script is started as any program is, takes words, reads its standard input, and ends with a status. It can start a shell script, and a shell script can start it.

### Examples and test vectors

A test with a server of its own. The server is ended and the log is removed however the run ends:

```text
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

A justfile written again. `cotl run tasks.cotl` lists `check`, `test` and `clean`; `cotl run tasks.cotl test parse` runs the tests whose names hold `parse`:

```text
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
  proc.run ["cargo"] + words env={CARGO_TERM_COLOR: "always"}
}
```

A status that is not a failure, a status that the script chooses, and a script that fails without a line of its own:

```text
# Prints the lines that still hold a TODO. Its status is 1 when there are some,
# and 2 when it was given no folder.
action main(folder = ".") {
  if not file.is_dir(folder) { script.fail f"{folder} is no folder" status=2 }
  proc.read ["grep", "-rn", "TODO", folder] ok=[0, 1] as found
  if found != "" {
    out.print found
    fail {code: "todo", message: ""}
  }
}
```

A loop whose end is not written: pages are asked for until one comes empty.

```text
# Lists the open issues of a repository, by all the pages that the API gives.
action main(repo) {
  let page = 1
  while true {
    proc.read ["gh", "api", f"repos/{repo}/issues?page={page}"] as body
    let issues = json.parse(body)
    if issues == [] { break }
    for i in issues { out.print f"{i.number} {i.title}" }
    set page += 1
  }
}
```

The lines of a program as it writes them. The build is ended with the run if the script fails first:

```text
# Runs the build, and prints the lines that tell of an error as the build writes them.
action main() {
  proc.start ["make", "-k"] output="read" errors="output" as build
  let errors = 0
  for line in proc.lines(build) where line matches re"error:" {
    set errors += 1
    out.print line
  }
  proc.wait build ok=[0, 2]
  if errors > 0 { fail f"{errors} lines with an error" }
}
```

The lines of the standard input, and the hash of a file:

```text
# Reads lines of a hash and a path, as sha256sum writes them, and says which files differ.
action main() {
  let wrong = 0
  for line in script.lines where line != "" {
    let parts = split(line, "  ")
    if file.sha256(parts[1]) != parts[0] {
      set wrong += 1
      out.print f"{parts[1]} differs"
    }
  }
  if wrong > 0 { fail {code: "differs", message: ""} }
}
```

The command line, for the head `action main(source, dest = "out", jobs: int = 4, force: bool = false, tag: list = [])`:

| Words | Arguments, or what happens |
|---|---|
| `a.txt` | `source="a.txt"` |
| `a.txt b` | `source="a.txt" dest="b"` |
| `a.txt --jobs 8 --force` | `source="a.txt" jobs=8 force=true` |
| `--dest=b a.txt` | `source="a.txt" dest="b"` |
| `a.txt --tag x --tag y` | `source="a.txt" tag=["x", "y"]` |
| `a.txt b 2 x y` | `source="a.txt" dest="b" jobs=2 tag=["x", "y"]` |
| `-- --odd` | `source="--odd"` |
| `--no-force a.txt` | `source="a.txt" force=false` |
| `b --source a.txt` | `source="a.txt" dest="b"` |
| `a.txt --jobs -1` | `source="a.txt" jobs=-1` |
| `a.txt b -1` | `source="a.txt" dest="b" jobs=-1` |
| `-1` | `source="-1"` |
| `a.txt --dest --` | `source="a.txt" dest="--"` |
| `a.txt --dest --help` | `source="a.txt" dest="--help"` |
| No word | The usage, status 2 |
| `a.txt --jobs many` | The usage, status 2 |
| `a.txt --speed 3` | The usage, status 2 |
| `-n a.txt` | The usage, status 2 |
| `a.txt --jobs 2 --jobs 3` | The usage, status 2 |
| `--help` | The usage, status 0 |
| `a.txt --help --speed 3` | The usage, status 0 |
| `a.txt --speed 3 --help` | The usage, status 2 |

For the head `action main(f: bool = true, n: int = 1)`, the words `--no-f -n=5` give `f=false n=5`, and `-n5` is the usage with status 2.

Two entries that hand words on, `action test(args: words = [])` and `action on(host, command: words)`:

| Entry | Words | Arguments, or what happens |
|---|---|---|
| `test` | No word | `args=[]` |
| `test` | `--nocapture` | `args=["--nocapture"]` |
| `test` | `a -- --nocapture` | `args=["a", "--", "--nocapture"]` |
| `test` | `-- --nocapture` | `args=["--", "--nocapture"]` |
| `test` | `--help` | `args=["--help"]` |
| `on` | `web1 df -h` | `host="web1" command=["df", "-h"]` |
| `on` | `--host web1 df -h` | `host="web1" command=["df", "-h"]` |
| `on` | `web1 --host web2` | `host="web1" command=["--host", "web2"]` |
| `on` | `-- -web1 df` | `host="-web1" command=["df"]` |
| `on` | `web1 --help` | `host="web1" command=["--help"]` |
| `on` | `web1` | The usage, status 2 |
| `on` | `--help` | The usage, status 0 |
| `on` | `--command df web1` | The usage, status 2 |

How a run ends:

| The entry's steps | Status |
|---|---|
| `proc.run ["true"]` | 0 |
| `proc.run ["false"]` | 1, with a line that names `false` |
| `proc.run ["sh", "-c", "exit 7"]` | 7 |
| `proc.run ["sh", "-c", "exit 7"] else pass` | 0 |
| `proc.run ["sh", "-c", "exit 7"] ok=[0, 7]` | 0 |
| `proc.run ["no-such-program"]` | 127, `no_program` |
| `proc.run ["true"] folder="no/such/folder"` | 1, `no_program` |
| `proc.run ["no-such-program"] else { script.fail failed.code status=failed.result.exit_status }` | 127, with the line `no_program` |
| `proc.run ["sh", "-c", "echo out; echo err >&2"] pipe=[["tr", "a-z", "A-Z"]] errors="pipe"` | 0, and it prints `OUT` and `ERR` |
| `proc.run ["true"] errors="pipe"` | 1, `bad_arguments` |
| `proc.run ["true"] mask="1077"` | 1, `bad_arguments`: a mask has no more than `"777"` |
| `proc.run ["sh", "-c", "echo out; echo why >&2; exit 3"] output="keep" errors="keep" ok=[3] as r`, then `out.print json.text(r)` | 0, with the line `{"exit_status": 3, "output": "out", "errors": "why"}` |
| `proc.run ["sh", "-c", "echo why >&2; exit 3"] errors="keep"` | 3, with `why` and the line of `exit` on the standard error |
| `proc.run ["sh", "-c", "echo why >&2; exit 3"] errors="keep" else { out.print failed.result.errors }` | 0, with the line `why`, and nothing on the standard error |
| `proc.read ["sh", "-c", "echo out; echo why >&2"] errors="keep" as t`, then `out.print t` | 0, with the line `out`, and nothing on the standard error |
| `proc.run ["sh", "-c", "printf 'a\\377b' >&2"] errors="keep" as r`, then `out.print r.errors` | 0, with `a`, U+FFFD and `b` |
| `proc.run ["true"] raw=true` | 1, `bad_arguments` |
| `proc.read ["printf", "a\\377\\377b"] invalid="replace" as t`, then `out.print t` | 0, with `a`, two times U+FFFD, and `b` |
| `proc.run ["printf", "a\\342\\202b"] output="keep" invalid="replace" as r`, then `out.print r.output` | 0, with `a`, one U+FFFD and `b` |
| `proc.run ["true"] invalid="replace"` | 1, `bad_arguments` |
| `proc.run ["wc", "-l"] from="two-lines.txt"` | 0, and it prints `2` |
| `proc.run ["cat"] from="no-such-file"` | 1, `no_file` |
| `proc.run ["cat"] from="a.txt" input="b"` | 1, `bad_arguments` |
| `proc.run ["true"] to="log" errors_to="./log"` | 1, `bad_arguments` |
| `proc.read ["env"] env={A: "1"} inherit_env=false as t`, then `out.print t` | 0, with the one line `A=1` |
| `fail "no"` | 1, with the line `no` |
| `fail {code: "usage", message: "two files are needed", result: {exit_status: 2}}` | 2 |
| `proc.start ["sleep", "100"]`, then the end of the steps | 0, and `sleep` no longer runs |
| `proc.start ["sh", "-c", "sleep 100 & wait"]`, then the end of the steps | 0, and neither `sh` nor `sleep` runs |
| `file.temp dir=true as d`, then `fail "no"` | 1, and the folder is not there |
| `wait 10s`, and INT after 1 s | 130 |
| `proc.run ["yes"] pipe=[["head", "-n", "1"]]` | 0, though the signal PIPE ended `yes` |
| `proc.run ["sh", "-c", "kill -TERM $$"]` | 143, with a line that names `sh` |
| `for n in range(50000) { out.print n }`, with `head -n 1` reading its output | 141, and nothing on the standard error |
| `proc.run ["sh", "-c", "exit $1", "sh", text(n)] each n in [0, 3, 5] parallel 3` | 3: the failure of the earliest element that failed |
| `proc.run ["sleep", "100"] each n in [1, 2] parallel 2`, and INT after 1 s | 130, and no `sleep` runs |
| `proc.start ["yes"] output="read" as y`, then `for line in proc.lines(y) take 2 { out.print line }` | 0, with two lines `y`, and `yes` no longer runs |
| `proc.start ["sh", "-c", "printf ha; sleep 3; echo lf"] output="read" as p`, then `for line in proc.lines(p, idle=2s) { out.print line ?? "nothing" }` | 0, with the lines `nothing` and `half` |
| `proc.start ["true"] output="read" as p`, then `for line in proc.lines(p, idle=0s) { }` | 1, `bad_arguments` |
| `proc.start ["sort"] input_open=true to="sorted" as p`, then `proc.write p text="b\na\n"`, then `proc.wait p` | 0, and the file `sorted` has the lines `a` and `b` |
| `proc.start ["true"] input_open=true as p`, then `wait 1s`, then `proc.write p text="a" else { out.print failed.code }` | 0, with the line `io` |
| `proc.start ["cat"] input_open=true as p`, then `proc.write p text="a" close=true`, then `proc.write p text="b"` | 1, `bad_arguments` |
| `for line in script.lines { out.print line }`, with an input of the two lines `a` and `b` | 0, with those two lines |
| `while true { }`, and INT after 1 s | 130 |
| `out.print kind(clock.now)`, then `out.print f"{file.stat("a").modified.year} {text(3.0)}"`, with `--record`, and its `--replay` in an empty folder of another machine | The same output and status both times |
| `proc.run ["sh", "-c", "sleep $1; exit $1", "sh", text(n)] each n in [3, 1, 2] parallel 3`, with `--record`, and its `--replay` | 3 both times, and no program is started and no second passes the second time |
| `while true { }` with `--record` and INT after 1 s, and its `--replay` | 130 both times |
| `file.temp as t`, then `proc.start ["sleep", "9"] as p`, then `proc.stop p`, with `--record`; then a file is made at the path that `t` had, and `--replay` | 0 both times, and the file is there |
| `proc.run ["false"]` with `--record`, and a `--replay` of the same file with the line `out.print env("HOME")` before the step, where nothing had read `HOME` | 2, with a line `not_recorded` that names `env` |
| The same, with `out.print script.cwd` in place of that line | 1, with the folder of the recording |
| `let a = file.read("a")`, then `proc.run ["true"]`, with `--record`, and a `--replay` with the two steps the other way round | 2, with a line `not_recorded` that says where the recording has `file.read` |
| `wait until file.exists("a") up to 1m`, which held at its third look, with `--record`, and `--replay` with the limit `1s` | 0 both times, and no time passes the second time |
| `script.fail "no"` with `--record FILE`, where `FILE` is there with the mode 0644 | 1, and `FILE` has the mode 0600 and a line `end` |
| `out.print 1` with `--record FILE` where `FILE` is a link, and with `--replay FILE` and a word behind the script | 2, and nothing is done |
| `defer { proc.run ["sh", "-c", "sleep 1; echo cleaned"] }`, then `out.print "body"`, and TERM to the host alone while that `sleep` runs | 143, with the lines `body` and `cleaned` |

A script without a file:

| Command | Standard input | Ends with |
|---|---|---|
| `cotl run - a b` | `action main(rest: words) { out.print join(rest, ",") }` | 0, and it prints `a,b` |
| `cotl run -e 'action main() { for l in script.lines { out.print l } }'` | The lines `a` and `b` | 0, and it prints both lines |
| `cotl run -` | The script of the row above | 2, and nothing is done; the message has the line and `-e` |
| `cotl run -e 'action main() { out.print script.dir == script.cwd }'` | Nothing | 0, and it prints `true` |
| `cotl run -e 'action main() { out.print script.path }'` | Nothing | 1, `not_there` at `-e:1` |

### Known implementations

The crate `cotl-run` of this repository, with the tool `cotl`, which has `run`, `guide` and `describe place`.

## Alternatives considered

- **One action that always takes the output,** as the stand-in host of the measurement had. Not chosen: fourteen of forty units lost the output that is seen while a program runs, and 28 programs printed it in a step of their own.
- **One action with a parameter that says whether the output is taken.** Not chosen: the two commonest uses would differ by a parameter and by what the step gives, a record in one case and a text in the other.
- **`output` and `errors` in every record of `proc.run`,** as `none` where they were not kept. Not chosen: a script that writes the record out would write two fields that say nothing. `proc.stop` leaves out the `signal` that was none in the same way.
- **Kept errors shown once a `proc.read` is done.** Not chosen: `"keep"` would show them in the one action and not in the other, a progress line would come when the program had ended, and `git fetch` writes to its standard error also when all went well. A failure that nobody takes shows them instead.
- **`input="open"` for an input that stays open.** Not chosen: `input` takes any text, and this one would no longer reach a program.
- **`errors="keep"` for `proc.start`,** given by `proc.wait`. Not chosen: it would be read without anyone asking for it, for as long as the program runs.
- **A limit for one line, which fails the `for`,** in place of `idle`. Not chosen: a loop that does something at a time of its own, as a line of progress each second, would begin anew after each failure. With `none` the steps can do both.
- **The effect `writes` for `proc.write`.** Not chosen: a reader of `cotl effects` looks under it for files. What a program that was handed a text does is the program's, as with `starts`.
- **A query to a program as a fact,** so that it stands inside a value. Not chosen: starting a program is an effect, and invariant 1 of RFC 0017 says that computing a value starts nothing.
- **A text for a shell,** as each line of a justfile is. Not chosen: a value inside it is read again by the shell, which goal 7 of RFC 0017 rules out, and a tool cannot list what such a text starts. A script that wants a shell names it as its program.
- **Started programs that outlast the script,** as in a shell. Not chosen as the default: a script that fails half way leaves them, which is what a `trap` is written against. `stay=true` says it where it is wanted.
- **An action that sets a variable, or the folder, for the calls after it.** Five of the forty programs used such an action of the stand-in. Not chosen: what a call does would no longer stand at the call, and `cotl effects` would list less than the truth.
- **An action that puts a program in the script's place,** as `exec` does. Five programs used it, to end as the program ends. Not chosen: the status passes through without it, and the run's end would have no process to happen in.
- **The command line as a call of the language:** the first parameter by its place, every other by its name. Not chosen: six of the forty programs have an entry with two or more parameters without a default, and a recipe of a justfile takes its words by their order.
- **A short form for `-e`, without `action main()`.** Not taken. There would be a second syntax, and a text that works behind `-e` would not work in a file. The words that it saves cost an agent next to nothing.
- **The script and its input in one standard input, parted by a mark.** Not taken. A mark can stand in the data, and a mistake is not seen: a part of the data would be read as code. `-e` leaves the whole input to the script.
- **An empty text, or `-`, for `script.path`.** Not taken. A step that takes it for a path would fail far from the cause, or work on another file. A script that can do without the path writes `script.path ?? "…"`.
- **An option of the tool that hands every word on,** as `cotl run --raw FILE`. Not chosen: what a file does with its words would hang on how it was started, and neither a reader of the file nor `cotl check` would know. Nor does a `list` take words that begin with `-`: a script with `folders: list` is to say that an option was written wrongly.
- **A parameter with a value after `=`, or a `bool`, before one of type `words`.** Not chosen for version 0: of `test(verbose: bool = false, args: words)` nothing says whose a `--verbose` is. It may be let in later, and could not be taken back.
- **Typer's rule:** a parameter without a default by its order, one with a default by its name only. Not chosen: a recipe of a justfile gives its parameters with defaults by their order too.
- **A step or an action that ends the script with a status and is no failure,** an exit, with 0 among its statuses. Not chosen: it would be a second way to end a run. A script that is done ends with `stop` or `return`, and one that ends with another status fails, through `script.fail`, so an `else` and a `defer` meet it as they meet every failure. An argument of the language's `fail` for the status was not chosen either: it would put a word of this host into the language.
- **A pack for the network in version 0.** Not chosen: none of the forty programs used the stand-in's actions for it, and it brings a library for TLS, which is a dependency to decide on its own.
- **Facts from a program that are no streams,** beside its actions and its streams. A condition would then wait for a program at each place that reads the fact, a `wait until` would ask it ten times a second, and what goes wrong in the program would fail a value and no step. Not chosen: a step with `as` takes the same value, and has its `else` and its `retry`.
- **A place that lists the packs which a script may bring,** by their names. Not chosen: the name of a pack is said in its own file, so a script could bring a file with that name and any program.
- **The program on the command line,** after `--`, as `cotl serve` has it. Not chosen: the words behind a script are the script's, and one that is started by its own name has nowhere to write it.
- **A program that is started before the first step.** One that is not there would be told of sooner. Not chosen: a script would wait for a program that its command line does not need, and an action that only tidies up could not run without it.
- **A program that is started again after it ended.** Not chosen: what it held, as an open transaction, would be gone without a word.
- **`proc.start`, `proc.write` and `proc.lines` alone,** with which a script speaks with any program already. They stay the way for a program that is used in one script. Not chosen as the only way: `cotl check` holds no argument of such a line to anything, and `cotl effects` cannot say what it asks for.
- **Rules in a script,** for a file that changes or a time of day. Not chosen for version 0: one program in forty wrote a rule, and it needs a host that stays and keeps its state.
- **Names below the bar:** a link, a change of mode, a walk through a folder, a question to the person, the hash of a text. Each stood in one or two of the forty programs, or in none, and 5 of the 119 Python scripts make a text into bytes inside the argument of a hash. Left to programs, and to a later version by its own count.
- **The lines of a program as a fact that starts it,** so that one `for` does both. Not chosen: starting a program is an effect, and stays an action. What the started program wrote is then read as a fact, and the `for` of RFC 0017 takes a stream as it takes a list.
- **Memory that the uses of `parallel` share,** as the threads of one program do. A value has a count of its holders that is not safe between threads, and what a `set` counts turns on that count. Made safe, every read of a value would pay for it, also in a script that never says `parallel`. Not chosen: the uses are runs of their own, and what goes between them is written out.
- **Processes alone for the uses of `parallel`,** as the pools of Python. A use took 1.2 µs to hand to a thread and 3.2 µs to a process, and eight workers held 2.2 MiB as threads and 5.0 MiB as processes, with the same time for the work itself ([cotl on many cores](https://nowa.im/cotty/evidence/2026-12-cotl-on-many-cores/)). Not chosen as what is done without an option: threads take less of both, and with them a fault in a use ends the host. `--parallel processes` is there for a script that would rather lose one use.
- **The output of uses side by side held back,** and written whole when each has ended, as GNU parallel does. Not chosen as the default: goal 2 has a program's output seen as it is written, and a program whose output is held is no longer at a terminal. `proc.read` and `to` do it where it is wanted.
- **A limit of work for a run,** as the places of cotty have. Not chosen: a script that reads the lines of a log as they come would end at any number, and the person who started it can end it. RFC 0017 keeps a limit for what is worked out and not done.
- **Values that look like a secret masked in a recording.** Not chosen: the script would be given another value than then, so rule and failure could differ, and no list of patterns finds every secret. The mode of the file and a plain word about what it holds are what can be kept.
- **The values of a recording as RFC 0017 has a value in JSON.** Not chosen: a time would come back as a text and a duration as a number, and a script that reads `.year` would fail in its replay and not in its run. The text of a value as a file writes it keeps the kinds, but a tool that reads JSON could not look into it.
- **Every fact of a changed script held to its place, as calls are.** One rule less. Not chosen: a reading that computes nothing new, put in or left out, would stop the replay, and to look at a value is what a replay is for. A reading changes nothing outside, so what came after it was answered the same with it and without.
- **A fact answered from anywhere in the recording.** Not chosen but for what no step can change: a file that was read before a program ran says nothing of the file after it.
- **A call that the recording does not have, answered with `none` or with an `--assume`,** as a dry run does. Not chosen: the run would go on from an answer that nobody gave, and what it does then would look like what it did. `--dry-run --assume` is there for that question.
- **Threads that are recorded,** each with an order of its own. Not chosen: which use printed or failed first is an order between them, and a second kind of order would have to be written down and kept.
- **Every run recorded without being asked,** the last one kept. Not chosen: a file with the secrets of a run would lie there that nobody asked for.

## Compatibility and migration

- **RFC 0017** changed in three places when this was accepted, in the same change set. The tool `cotl` was said to have no host; it has one, in `cotl run`. Its commands read at the place `run` where no pack and no place is named. Its open question 9 is answered here; the three things that it asked of the language are in its own specification since 2026-11-29.
- **The stand-in host of the measurement** differs from this one. `proc.run` no longer takes the output, and `proc.read` does. `proc.pipe` is the parameter `pipe`. `seconds` is `within`. `proc.signal` is `proc.stop`. The facts of one word are under `script`, or read with `env`. `proc.replace`, `env.set`, `http.*`, `ask.*`, `file.link`, `file.chmod`, `file.walk` and the events are not here. `file.sha256` is here as it was. A started program ends with the run.
- **A shell script, a justfile and a Python script** are written again by an agent or a person, with `cotl guide moving`. Nothing reads them by machine. What cannot be carried over is left as a comment with its reason and the source line, and the script that was moved starts the old one for that part where it can.
- **Short options.** A script that had `-v` beside `--verbose` keeps one of them: the head has no way to give a parameter two names. See [Open questions](#open-questions).

## Security and privacy

- **A script can do what the person can.** It starts any program, and a program is outside anything that the host could refuse. So the host prevents nothing here, and says so.
- **A pack from a program** gives a script nothing that `proc.start` would not. Where a person takes `proc` away with `--place`, a script brings no pack either: only `--pack` mounts one there.
- **The pack `http`.**
  - An address is read once: the host that is held to `hosts` is the one that is then reached, that stands in the request and that the certificate is held to. It is the name and not the address that it leads to: where a name of `hosts` leads is up to who has that domain.
  - An address or a header with a carriage return, a line feed or a NUL is refused before anything goes out, so that none can put in another header or another request.
  - The headers of an answer have 256 KiB together at most, and its body is held to `most` or to the limit of a value. An answer that says its length in two ways is not taken.
  - A kept connection is used again only where the scheme, the host, the port and the proxy are the same. A run may use one that another run of the same host left. A connection stands for nobody: a key stands in the headers of each request and nowhere else.
  - A recording has the headers of the requests, as it has the variables of the environment, and the person alone can read it.
- **What is offered is knowing ahead.** The whole file is read before a step is done. `cotl effects` lists what it may start, write and remove, with what each argument is computed from and what decides whether it happens. It does not say what the file does with these, nor what a program that is started does. `cotl run --dry-run` shows the calls for one command line. An agent that wrote a script, and a person who took one from elsewhere, can read these first.
- **A value is one argument.** No text reaches a shell through the host, and a text with values for a shell that the script names itself is an error when the file is read.
- **A value that begins with `-`** is still an argument that a program may read as an option. cotty refuses such a text where a program gave it; here the words of the command line are the person's own, and passing options on is what a wrapping script is for. A text that a file or a program gave is not held to that rule in version 0, by open question 7: the one who writes the script writes `"--"` before it.
- **The environment** of the script reaches the programs it starts, as in a shell, with what it holds.
- **The code behind `-e` can be read by others.** On most systems every user of the machine sees the command lines of all processes. A secret belongs in no word of a command line, and so not in `CODE`: a script reads it from a file or from `env`.
- **`--trace` prints commands whole,** with their arguments, and only when it is asked for. The line for a failure names the program alone.
- **A recording holds in clear what the run was given:** each variable of the environment and each file that the script read, what its programs wrote where the script took it, the lines of its standard input, and every argument, a token among them. It is made with a mode that only the person can read, and nothing in it is masked: a masked answer could not be given again, and a file that looks clean would be handed on. Whoever gives it to somebody else gives all of this. A variable that the script did not read is not in it.
- **A replay does nothing that its recording could ask for.** What a recording from somebody else says reaches the script as values, and the script can print them and nothing more.
- **A temporary file** is made with a mode that only the person can read.
- **A file with a mode is never open to more than the mode says.** What `file.write` and `file.mkdir` make with `mode` has the mode before it holds anything, and the folders that `file.mkdir` makes above such a folder have no more than it. A text that a step gives a program as its `input` is held in a file without a name, which only the person could open while it had one. `mask` gives a step the mask for the files of its `to` and its `errors_to` and for what its programs make themselves, so a script that writes what others must not read says so where it writes it. The host has no mask of its own to set: one that stayed would be a state between steps, as a folder that stays would be, and each step says where its programs start and with which mask.

## Drawbacks and risks

- **One more runner** beside `sh`, `make` and `just`, and one more thing to install where a script is used.
- **Two actions to tell apart.** A person who writes `proc.run` and wants the text gets a record with a status. The checker can say so where the result's `output` is read.
- **Ending what was started surprises** a script that meant to leave a program behind. The guide says `stay=true` in its first lines on `proc.start`.
- **Not everything that was started is ended.** A program that leaves its process group runs on, and so does what the program of a `proc.run` began when the step's `within` ends that program alone.
- **A script may not end.** At this place nothing but its steps, a failure or the person ends a loop, and `cotl effects` gives no number of times for what stands in one.
- **Lines side by side stand mixed.** A person who runs four programs at a time and wants to read what they wrote takes it with `proc.read`, or gives each a file.
- **A program whose lines are no longer taken comes to a stop.** After a `for` that ended early it waits at its write once the system holds no more for it, and nothing says so. The guide says to give such a program a file.
- **A script and a program can wait for each other.** Where the program waits at its write until its lines are taken, and the run waits in `proc.write` until the program reads, neither goes on. `within` ends that; taking the lines between two writes, or `to` a file, prevents it.
- **No questions to the person,** no short option beside a long one, no rules. Each is a program away or an open question, and each will be asked for.
- **Streams of texts alone.** `proc.start`, `proc.lines`, `file.lines` and `script.lines` have to do with texts alone. Bytes come whole, by `proc.bytes`, `file.bytes` and `script.bytes`, or go from program to program through `pipe` and files.
- **A script is slower to start than a shell's,** by the reading of the host's packs, of the whole file and of its examples. The time is measured, and stands in the verification.
- **A recording is as large as what the run was given and what it handed on.** A script that reads a log of 1 GB line by line has a recording that is larger than the log.
- **A replay says what the script does with the answers of then.** It does not say whether a program would answer so today, nor whether a shorter `wait` would have been long enough.
- **Numbers from one sample.** The bar for the packs is three of forty programs, written by one model against one page.

## Verification

- **The forty units again,** by the method of the measurement, with this host's page in place of the stand-in's. What is counted: the programs that read at the first try, the units that are whole, and what is left out. The output that is seen while a program runs, the status, and the end of a started program should leave the table of what is left out. Measured on 2026-12-04, with agents of two makers and three pages of the guide ([The forty units with the guide](https://nowa.im/cotty/evidence/2026-12-the-forty-units-with-the-guide/)): of 80 programs `cotl check` read 73 at the first try and all after one round of its lines. By the agents' notes 22 do all that their unit does, 57 a part and one nothing, and the two makers count differently: 19 and 3 of forty are whole. The output and the status are gone from what is left out. The end of a started program was left in three units, for the end of its whole group and for a question whether it still runs: the host has both, and its page had neither, which it has now. Nothing was run, so that a program does what its unit does is the agent's word.
- **The form.** Measured with this host's page beside two others: twenty scripts and twenty units of automation, in two forms, by agents of two makers ([Two forms of cotl written by agents of two makers](https://nowa.im/cotty/evidence/2026-11-two-forms-of-cotl-written-by-agents/)). The page of that day gave `file.temp` an argument named `in`, which is a word that is never a name; it is `under` now.
- **Agents with the guide alone,** of two makers, move twenty shell scripts and justfiles that were not in the sample. `cotl check` and a run of each script beside the one it came from judge them. Measured ([Twenty scripts moved and run](https://nowa.im/cotty/evidence/2026-12-twenty-scripts-moved-and-run/)): `cotl check` read all 40 programs at the first try, with no finding. Each program was run beside its script in a sandbox, in 229 scenarios with 240 command lines. On 208 of them the program of each maker did what the script did: the same status, standard output, programs started and files left. Of the 32 lines that differ for a maker, 10 and 9 come of a rule of this host: a word that begins with `-`, `--help`, the status 2 of the usage, a run without a word, the status 1 for a program that is not there. 15 and 18 come of a thing the host has not got: a mask for new files, a file that a shell reads as its own text, a question to the person, a file of values for the environment, the standard error of one program into a pipe. 6 and 4 come of a thing the script does on this machine that its writer hardly meant, and 1 each of the agent. The notes that the agents wrote with their programs name 25 of the 32. With the host of 2026-12-05 the same 40 programs do what the script does on 209 of the 240 lines for each maker: the line of a program that is not there ends with 127 now. No program of the round says a mask, which the host had not got; with it said by hand on three steps of one maker's program for the script that sets `umask 077`, and on one step of the other's, 13 and 12 of that script's 13 lines are the same, where 1 and 4 were.
- **Each row of the vectors** is a test. For the endings, a test looks for the programs and the files that must be gone, among them a program that a started program began, also after INT and TERM, and after a failure inside a `defer`. A test sends TERM to the host alone in the middle of deferred steps: that `defer` is done to its end where its step waits for a program, where it waits for the end of a started program, and where its steps are each answered at once; a second TERM ends it with its program; and with no second one the program is ended after the 15 s. Other tests hold that a signal to the whole group ends that program, with an `else` after its step and without one; that a run with uses side by side, of which one computes at the signal, ends that program with the rest at once; and that what a deferred step writes to an output that nobody reads is let go: where a step of the run wrote to nobody first, where the deferred step is the first that does, and where another use is in the middle of deferred steps then.
- **Level 3 at this host.** Tests for the lines of a program that writes slowly, that writes a line over the limit, and that writes bytes which are no text; for uses side by side, the failure of the earliest element, the await of the others, and a signal; for uses apart, each script started three ways, with threads, with processes and in turns, which must give the same; and for a dry run of a loop that would not end. The scripts that agents wrote again for RFC 0017's verification were written against this host's page: 74 programs for 37 scripts, of which a check read 61 at the first try and all after one round ([Scripts written in cotl at its third level by agents of two makers](https://nowa.im/cotty/evidence/2026-11-python-scripts-written-in-cotl-at-level-3/)). The notes of 20 of them say that the script cannot end with a status that it chooses; `script.fail` is for that, by open question 11.
- **Nothing is started** by `--dry-run`, `effects` and `check`: they are tested in a build of the host that has no action.
- **Recordings.** A generator makes scripts with uses side by side, `wait until`, streams, deferred steps and calls that fail. Each is recorded, some with a signal at any moment and some with a second one. The files that it read are taken away, and its replay has to give the same output of the script, the same status and the same line for a failure, also where lines that print were put into the script. A replay is a host of its own, whose code has no action but `out.print` and `out.error`. Each row of the table for a changed script is a test.
- **The way from words to arguments** is a target of [the fuzzer](https://nowa.im/cotty/architecture/fuzzing/), with the usage as its only other outcome.
- **The time to start,** for a script of ten steps, beside `sh`, `python3`, `dash` and `just` on the same steps. Measured ([What a script takes to start](https://nowa.im/cotty/evidence/2026-12-what-a-script-takes-to-start/)): with ten steps that each start a program, `cotl run` took 1.90 ms, `sh`, which was bash, 2.26 ms and `python3` 13.49 ms; with no step that starts one, 0.46 ms, 0.38 ms and 5.50 ms. In a later run with `dash` and `just`, the same two scripts took 1.95 ms and 0.42 ms under `cotl run`, 1.64 ms and 0.25 ms under `dash`, and 5.81 ms and 0.58 ms under `just`. Since 2026-12-05 the host holds its packs in the program and parses none at a start: in run 3 of [Packs made at build time](https://nowa.im/cotty/evidence/2026-12-packs-made-at-build-time/), the script of ten steps that start programs took 2.04 ms under `cotl run`, 2.60 ms under bash and 1.74 ms under `dash`, and the script of no step 0.43 ms, 0.48 ms and 0.29 ms. The budget: `cotl run` takes less time than bash, `python3` and `just` on the same steps, in the same run on the same machine, whether the steps start programs or not. Outside the budget, and said here: `dash` ends before it on every script, in the four runs of that record by 0.22 to 0.31 ms where ten steps start programs and by 0.11 to 0.18 ms where none does.

## Open questions

They stand together. The second asks something of the language, and so of RFC 0017; the third and the fourth did, and are answered there. The fifth, sixth and seventh turn on who is trusted less than the person. Four things were decided by the maintainer on 2026-11-29, as they were proposed: a started program ends with its run unless it has `stay`; the words of a command line go to the parameters in their order, and options by name; version 0 has no pack for the network; and a parameter of one letter is its short option, with no second name for a parameter. The second, the sixth, the eighth and the ninth were decided on 2026-11-30, and the seventh was put off the same day, with its reason, and decided on 2026-12-04, after its count. Whether the budget of the tenth holds beside `dash` was decided on 2026-12-05. The thirteenth was decided the same day and is asked again, with a count that came after the decision.

1. **Two names for one parameter.** Decided on 2026-11-29 for version 0: a parameter of one letter is a short option, and no parameter has two names. Six of the forty units took options that the stand-in could not say, short ones among them, so this is looked at again with what people ask for. With this host, on 2026-12-04, the agents of both makers named a short name beside a long one as left out in three of the forty units, and a command line that is handed on whole in five and six of the ten shell scripts of a folder `bin`: such a script hands every word to a program, and here the person writes `--` before the words that begin with `-` ([The forty units with the guide](https://nowa.im/cotty/evidence/2026-12-the-forty-units-with-the-guide/)). That second thing has an answer since 2026-12-24: a parameter of type `words`, by rule 9 of [The command line](#the-command-line).
2. **Rules in a script:** `on file.changed`, `every`, `keep`. They need a host that stays and a folder for its state. Decided on 2026-11-30: a later version, as `cotl run --stay`, after the forty units are written again. Changed on 2026-12-29: such a script is a file of rules, run by `cotl serve FILE`, which has `file.changed` as an event of its own ([RFC 0019](0019-cotl-serve-a-host-for-rules.md#files-that-change)).
3. **A file that uses another.** Decided on 2026-11-29, in RFC 0017: `use`. Four of the ten Python units took functions from other files of their project, and 30 of the 119 fetched Python scripts change `sys.path` for it.
4. **Steps side by side, and a program's output piece by piece.** Decided on 2026-11-29 that both are specified; RFC 0017 has the call for each element and the stream. Decided the same day for this host, as they were proposed: the lines of programs side by side stand mixed, and such a program has no standard input; a program whose lines are read is started with `output="read"` and read with `proc.lines`; `file.sha256` is here, and no hash of a text; and this place sets no limit of work.
5. **A pack for the network.** Decided on 2026-11-29: version 0 has none. Decided on 2027-01-02: there is [the pack `http`](#the-pack-http), which the host does itself, with `rustls` and `ring` for TLS.
6. **Narrowing by arguments:** only these programs, only this folder. A place can already mount less. Whether the host should refuse by arguments depends on whom that stops, since a started program is outside it. Decided on 2026-11-30: not in version 0.
7. **A text that begins with `-`.** cotty refuses a text that a program gave as an element of a command, when it begins with `-` and no `--` stands before it. Here such a text comes from a file, from what a program wrote or from `file.glob`, and is trusted less than the person; the words of the command line are the person's own. Against the rule, a script that reads options from a file hands them on in just this way. Put off on 2026-11-30, until `cotl effects` lists the commands of a script: with it, it is counted in the forty programs how many hand such a text to a command, and how many of those mean an option. Until then this host refuses no such text. Counted on 2026-12-04 in the 80 programs that agents of two makers wrote for the forty units ([The forty units with the guide](https://nowa.im/cotty/evidence/2026-12-the-forty-units-with-the-guide/)): 24 programs hand such a text on, in 78 elements of their commands, and none of the 78 means an option; they are paths under a folder that a program named, names from a listing, the paths of a glob, and a version or a number that a program wrote. The programs that hand options on take them from the command line or from the default of a parameter. The elements were sorted by the text of the programs and then read, by one reader. Decided on 2026-12-04, with the same question of [RFC 0019](0019-cotl-serve-a-host-for-rules.md): this host refuses no such text in version 0. A value does not say where it came from, so the host cannot tell a text that a file gave from a word of the person's, which a script that hands its words on must be free to give; a value that said it would be a change of the values of the language, for every host. The one who writes the script writes `"--"` before such an element, as the guide has it, and `cotl effects` lists each command with the elements that are computed. What the count says is the cost of such a rule, should values come to say where they are from: it would refuse nothing that these programs mean.
8. **A question to the person.** Two of the forty programs asked for a yes. Decided on 2026-11-30: `ask.confirm` and `ask.text`, with cotty's names and parameters, in the version after 0. Done on 2026-12-30 ([The pack ask](#the-pack-ask)).
9. **Windows.** A command as a list of words carries over; signals, modes and the first line do not. Decided on 2026-11-30: not in version 0.
10. **The numbers:** `parallel`, `limits`, the 64 calls inside one another, the 5 s and the 15 s, the 100 ms, and a budget for the time to start. Decided on 2026-11-29, as rules: a run has no limit of work, and none of memory beyond those of a text and of a list; after a signal the deferred steps have longer than a `proc.stop` waits, and a second signal ends them; a dry run waits for nothing and reads no terminal. The budget for the time to start was written on 2026-12-04, after its measurement, and stands in the verification. It names bash, `python3` and `just`. Decided on 2026-12-05: it does not hold beside `dash`, and this RFC says so where it states the budget. `dash` is ahead on every script, by 0.18 to 0.19 ms where no step starts a program. Of the 1,860,758 instructions of a start, 1,433,594 read the packs, and the change that took 2,460,883 instructions out of that reading took 0.16 ms: by that measure, packs that were held ready would save about 0.09 ms, and leave `dash` ahead. A prototype measured it on 2026-12-05 ([Packs made at build time](https://nowa.im/cotty/evidence/2026-12-packs-made-at-build-time/)): they save 0.12 ms, which puts `cotl run` ahead of bash where no step starts a program, and leaves `dash` ahead there by 0.11 to 0.15 ms. Decided by the maintainer on the same day: the tool takes the change. Since then the host holds its packs in the program, the tool as built starts 0.13 to 0.14 ms sooner, and the budget names bash on every script. The rest is the tool itself and the reading of the whole file before a step is done, which is what the time is spent for.
11. **A status to end with.** Decided on 2026-11-29, as it was proposed: the action `script.fail`. Before it, a script chose its status only through a failure whose `result` has an `exit_status`, written as a record after `fail`. In the measurement of level 3, two of 74 programs wrote that, and the notes of 20 say that there is no way ([Scripts written in cotl at its third level by agents of two makers](https://nowa.im/cotty/evidence/2026-11-python-scripts-written-in-cotl-at-level-3/)): the host's page had the rule in a paragraph, and the agents looked for it in the list of actions. Not chosen: a line of the guide alone, and an argument of `fail`, which would put a word of this host into the language. The pack says with `gives` as `false` that the action always fails, by RFC 0017, so that a run that is worked out ends where it stands. That an entry may be named `stop` or `wait` was decided the same day, in open question 13 of RFC 0017.
12. **Several cores.** Decided on 2026-12-01: a call for each element says `concurrent` or `parallel`, as RFC 0017 has them, and this host does the uses of `parallel` on threads, or in processes with `--parallel processes`. Measured on eight cores of a quiet machine, eight pieces that only compute took the time of one, a use took 1.2 µs to hand to a thread, and a call whose uses do less than a few microseconds of work each is faster with `concurrent` ([cotl on many cores](https://nowa.im/cotty/evidence/2026-12-cotl-on-many-cores/)). Left for later: several uses in one hand-over, for uses that do next to nothing; and workers on macOS, which were not run.
13. **A run without a word.** A file of several actions that is started with no word prints the list of its actions and ends with status 2, where a justfile does its first recipe. For the one justfile of the twenty whose first recipe does work, the agents of both makers wrote an action `default`, which the host does not run without its name. Decided on 2026-12-05: nothing is changed, and a run without a word lists. That was decided with the count of the ten justfiles of the twenty scripts, nine of which list their recipes when they are started so. Counted the same day in the 120 justfiles of the sample ([Twenty scripts moved and run](https://nowa.im/cotty/evidence/2026-12-twenty-scripts-moved-and-run/)): the first recipe of 71 lists the recipes, and 44 do work without a word, 38 by the lines of their first recipe, 5 through the recipes that it names and 1 by starting `just` again. So it was asked again, with that count: whether a file may say which of its actions a run without a word does. For a way to say it: more than a third of the justfiles work so, and the person who starts such a file with no word means that work. Against it: a run that lists does nothing that must be undone, where a run that works unasked may; and which action a command line starts is then read from the file and no longer from the command line alone. Answered on 2026-12-27: the rule stays, and a file has no way to name a default action. A list does nothing and shows what there is to run, which suits a file that is looked at before it is run, and 71 of the 120 justfiles list by hand what this host lists by itself. A file that is to work without a word says so in its head already: `action main(task = "build", …)` has one action, whose first parameter names the work and has a default.

## Implementation

A crate `cotl-run`, open source under MIT OR Apache-2.0 as the other crates of cotl: the host and its four packs. It depends on `libc`, for the groups of processes and their signals, and from 2027-01-02 on `rustls` with its library `ring`, for `https` alone. Its calls of the system are in the module `sys`, the only one of this crate that has `unsafe`. The tool `cotl` gains `run`, `guide` and `describe place`. How the host stands on the engine is in [cotl](https://nowa.im/cotty/architecture/cotl/). This host is the first that is built: its work is step 3 of RFC 0017's order, after the reader and the values, and before anything of cotty's. Its own order:

1. The place and the packs as data, and `cotl describe place`.
2. The way from a command line to arguments, the usage, and its target in the fuzzer.
3. `proc.run` and `proc.read`, the statuses, and the line for a failure.
4. The packs `files`, `out` and `script`.
5. `proc.start`, `proc.wait` and `proc.stop`, the end of a run, and signals.
6. The lines of a file, of the input and of a program, and uses side by side.
7. `--dry-run` and `--trace`, and later `--record` and `--replay`.
8. The guide, and the forty units again.

Beside this order, by the maintainer's decision of 2026-12-01: the uses of `parallel` on threads and in processes, before the guide.

Read first: [RFC 0017](0017-a-language-for-rules-and-steps.md), [cotl](https://nowa.im/cotty/architecture/cotl/), and [Everyday scripts written in cotl](https://nowa.im/cotty/evidence/2026-11-everyday-scripts-written-in-cotl/).

## Revisions

- 2026-12-01: what the host left open is said, by the maintainer's decision. It showed while the host was built and when another reader went through it ([cotl](https://nowa.im/cotty/architecture/cotl/)). A program that a step waits for has 5 s to end at a signal, and a second signal sends KILL at once. A run that computes is ended where its units are counted, and long work of the host between its parts. A host that does not return from the system ends at a second signal that comes 2 s or more after the first. The `pid` of a started program is that of its first program, a started program that has ended is held until `proc.stop` or the end of the run, up to 64 of them, and `proc.stop` waits for every process of the group. The line of a failure is `FILE:LINE: CODE: MESSAGE`, and a line of `--trace` is the call as a file writes it. A place of `--place` has less than `run` and nothing more, and `cotl check --place FILE` with no pack reads with the packs of this host. `**` at the end of a pattern is every name below, follows no link and goes into no folder whose name begins with a dot. Times are shown in UTC. The calls of the system are in one module, the only one with `unsafe`. What `--dry-run` prints is the lines of `--trace` on the standard output, with the line of a failure and the status of a run; the `VALUE` of an `--assume` is a value as a file writes it, and what is assumed for a fact holds for any arguments.
- 2026-12-01: the uses of `parallel` are done on several cores, and what a run that is worked out writes has a most, by the maintainer's decision ([cotl](https://nowa.im/cotty/architecture/cotl/), [cotl on many cores](https://nowa.im/cotty/evidence/2026-12-cotl-on-many-cores/)). A call for each element says `concurrent`, whose uses take turns in the run as those of `parallel` did, or `parallel`, whose uses of an action of the file are done apart by workers: threads of the host, or processes of the tool with the new option `--parallel`. The packs mark what is of the run, which such a use does not reach. A worker ends its use at a signal as the run is ended, and stays no longer than the run. The code `lost` is the failure of a use whose process ended by a fault. `--dry-run` does no use apart and fails a call that takes more than 64 MiB to write, and `--trace` writes `…` for the arguments of such a call. A host that is given what a run assumes without `--dry-run` runs nothing.
- 2026-12-02: as many uses apart go on at a time as the call says, by the maintainer's decision ([cotl](https://nowa.im/cotty/architecture/cotl/), [cotl on many cores](https://nowa.im/cotty/evidence/2026-12-cotl-on-many-cores/)). The workers were as many as the system gives the tool cores, so a call with `parallel 64` whose uses wait did them a few at a time. A use apart counts as one of the place's `parallel`, or as its share of it where its action has uses of its own side by side.
- 2026-12-04: the time to start is measured and has its budget ([What a script takes to start](https://nowa.im/cotty/evidence/2026-12-what-a-script-takes-to-start/)). `dash` is named beside `sh`, `python3` and `just`: the `sh` of the measurement is bash, and `dash` is the shell that is made to start fast. The budget is written as the project's other budgets are, less time than the others on the same measure, in the same run on the same machine, and it says beside which of them it holds: beside bash, `python3` and `just` where the steps of a script start programs, and beside `python3` and `just` where none does. `dash` ends before `cotl run` on every script, and bash on a script that starts no program; both are said and are outside the budget. Whether the budget is to hold beside `dash` is the tenth open question's.
- 2026-12-04: twenty scripts outside the sample were moved by agents of two makers and each was run beside the script it came from, and the verification has what was found ([Twenty scripts moved and run](https://nowa.im/cotty/evidence/2026-12-twenty-scripts-moved-and-run/)). The guide's page of this host now says where `errors="output"` puts the standard error when a step has `pipe`. Five things that the scripts do and a program cannot, or does otherwise, are put to the maintainer, and nothing is changed for them here: a mask for new files, an action for a run without a word, the status 127 for a program that is not there, the standard error of one program into a pipe, and the host's own line on the standard error where a started program ends a script.
- 2026-12-04: the forty units were written again with the guide, and the verification has what was found ([The forty units with the guide](https://nowa.im/cotty/evidence/2026-12-the-forty-units-with-the-guide/)). The first open question has what the agents now name as left out of a command line, and the seventh has its count. The guide says what it lacked.
- 2026-12-04: from where a program's own path is taken is said, and the seventh open question is decided, by the maintainer's decision ([cotl](https://nowa.im/cotty/architecture/cotl/)). The RFC said where a program starts, and not from where the path of the program is taken when it is not whole, as `./build.sh`: the host handed the path and the folder to the system, which on Linux takes the path from the folder, and the library that the host starts programs with says that systems differ in it. It is the folder that the program starts in, as a shell does after a `cd` and as the agents of both makers wrote it in the one unit of the forty that does so ([The forty units with the guide](https://nowa.im/cotty/evidence/2026-12-the-forty-units-with-the-guide/)). The host makes the path whole before the start. A program that the system runs itself is still handed its name as it is written; a script that is started through its first line is handed its whole path, where a shell after a `cd` hands it the path as it was written. A text that begins with `-` is not refused in version 0, as [RFC 0019](0019-cotl-serve-a-host-for-rules.md) has it for its host.
- 2026-12-05: the five things of the twenty scripts are decided by the maintainer, with a program that the host cannot end, and what is decided is built ([Twenty scripts moved and run](https://nowa.im/cotty/evidence/2026-12-twenty-scripts-moved-and-run/), [cotl](https://nowa.im/cotty/architecture/cotl/)). A mask: the host sets none that stays. `proc.run`, `proc.read` and `proc.start` take `mask`, the mask of the step for the file of its `to` and for what its programs make, and `file.mkdir` takes `mode`. A folder that was there keeps its mode, and the folders that are made above a folder with a `mode` have no more than it: both rules, and the mask for the file of `to`, came of the script that sets `umask 077`, run beside its programs. `file.write` gives a file its mode before the file holds the text, and the file that holds a step's `input` is made for the person alone. A program that is not there fails with `no_program` and the `exit_status` 127, so a script that does not take the failure ends as a shell does there; a start that fails otherwise ends with 1, as before. `errors="pipe"` sends the standard error of each program before the last into the program after it. A run without a word lists, as before; it is the thirteenth open question since its count. The host's own line on the standard error, where a started program ends a script, stays. A program that the host cannot end, since the system refuses the signal, is named in a line and left: `proc.stop` of it fails with `refused`, the end of the run does not wait for it, and a run that would have ended with 0 ends with 1. The budget for the time to start does not hold beside `dash`, by the tenth open question, and a script that is started through its first line is still handed its whole path. The counts behind the decisions: a mask is set in 2 of the 120 files for a shell and in 2 of the 120 in Python; the standard error goes into a pipe in 6 of the 120 files for a shell and in 1 of the 120 justfiles; and 4 of the 360 files give the status 127, each for a program that is not there or cannot be started.
- 2026-12-05: a script may say its place in its first line, with the revision of RFC 0017 of the same day ([cotl](https://nowa.im/cotty/architecture/cotl/)). `place run` says what the host does without the line, and `place "FILE"` is taken as `--place FILE` is. A line that says otherwise than the command line, or that names what this host does not take, which is the place `serve`, a pack and the lines of a source, is `not_here`, and the script is not run. [The file](#the-file), the row of `--place` and the row of the commands that start nothing say it: those three commands read each file at the place that its line says.
- 2026-12-05: what packs made at build time save is measured ([Packs made at build time](https://nowa.im/cotty/evidence/2026-12-packs-made-at-build-time/)). The tenth open question estimated 0.09 ms of a start, and a prototype saves 0.12 ms on every script. With it `cotl run` ends before bash on a script that starts no program as well, and `dash` stays ahead. The prototype is not merged, so the budget is as it was: whether the tool takes it is the maintainer's decision.
- 2026-12-05: by the maintainer's decision the host holds its packs in the program, made when the tool is built. A start parses no JSON for them and takes 0.13 to 0.14 ms less ([Packs made at build time](https://nowa.im/cotty/evidence/2026-12-packs-made-at-build-time/), runs 3 and 4). The budget for the time to start names bash on every script, where it named bash only on a script whose steps start programs; `dash` stays outside it. Nothing else that a script, or a person at the command line, sees is changed.
- 2026-12-05: the known implementation has the guide as well.
- 2026-12-05: the example that waits for a server is written as `cotl fmt` lays it out ([RFC 0021](0021-cotl-fmt-one-layout-for-a-file.md), which is under discussion): the block of its `else` opens on a line that goes on, and its steps stand one level in from that line. What it says is the same.
- 2026-12-08: a signal in the middle of deferred steps lets that `defer` end ([The run and its end](#the-run-and-its-end)), by the maintainer's decision of that day and with the revision of [RFC 0017](0017-a-language-for-rules-and-steps.md#the-language-steps) of the same day. Until now the program that a deferred step waited for was sent the signal, and the rest of that `defer` was not done. What a deferred step waits for is waited for still, within the 15 s of the deferred steps, and its program is sent no signal that a process sent to the host alone. A second signal ends the deferred steps with their programs at once, as before. What a deferred step writes to an output that nobody reads is let go and the step is done, where the rest of its `defer` was given up before. The vectors have a row for the signal.
- 2026-12-19: the options of `cotl run` are read as every command of the tool reads its words, with the revision of [RFC 0017](0017-a-language-for-rules-and-steps.md#the-tool) of the same day. A value may stand behind `=`. A word of one dash before `FILE` is refused, where it was taken for the file. `--` before `FILE` ends the options. An `--assume` is given once for a name, where two of one name were both kept. `--help` before `FILE` prints what the command takes. The example of `cotl effects --json` has the member `computed` in each line, as the tool writes it, and the summary with its three counts. The maintainer decided on 2026-12-19 that what a review of the interfaces found to hold is changed before the first release, and has not confirmed the shape of this revision.
- 2026-12-21: the option that works a run out is written `--dry-run`, where it was `--dry`, here and for `cotl serve` ([RFC 0019](0019-cotl-serve-a-host-for-rules.md#revisions)). cotty's own commands write the option so, as `cotty skill` of [RFC 0016](https://nowa.im/cotty/rfcs/0016-keys-actions-and-scripts/#the-commands) does, and the package of version 0.1 holds both programs, by the maintainer's decision of that day: one package has one spelling. The old spelling is not read, since no version shipped with it. A parameter `dry` of a script is the script's own word, and is written `--dry` as before, as in the example `deploy.cotl`. The maintainer has not confirmed this revision.
- 2026-12-21: the tool reads 64 MiB of one file at most ([The place](#the-place)). It read a file whole before the reader looked at its length, so that a device without an end, as `cotl check /dev/zero`, took memory until the system ended the tool. The maintainer has not confirmed this revision.
- 2026-12-21: one of INT, TERM and HUP that is ignored when the host starts stays ignored ([The run and its end](#the-run-and-its-end)). The host took it all the same: one that was started with `nohup` ended at HUP, and the programs that it started did not have the signal ignored. The maintainer has not confirmed this revision.
- 2026-12-21: KILL to a started program goes to each of its own programs that still runs by that program's number as well ([The run and its end](#the-run-and-its-end)). It went to the group alone, so a program of a `pipe` that had left the group, as one that `setsid` starts, was not ended: a `proc.stop` and the end of a run waited until that program ended by itself. The maintainer has not confirmed this revision.
- 2026-12-22: a file is not copied onto itself, and a folder not into itself ([The pack files](#the-pack-files)). `file.copy` of a file to its own path, or to another name of the same file, left the file empty and was done. Of a folder to a path in itself, it copied the folder into itself, a folder in a folder, until a path was too long for the system, and left that tree. Each is a failure, `io`, now, and nothing is changed. The maintainer has not confirmed this revision.
- 2026-12-24: a file is not moved onto itself, and a link that `file.copy` is given is followed ([The pack files](#the-pack-files)). Of a file with two names the system leaves both when one is moved to the other, and `file.move` said that it was done. Where one folder was mounted at two places, a move of a file from the one to the same file at the other was a copy onto itself and then a removal: the file was gone, and the action was done. Both are a failure, `io`, now. A folder was copied into itself where a part of it was mounted elsewhere and `to` lay there: the copy stops where it comes upon what it makes, and takes that away. Of a link to a folder `file.copy` made a link, and of a link to a file a copy of the file; it follows both. The maintainer confirmed this revision on 2026-12-24.
- 2026-12-24: the text of `cotl describe place` says at its head that the steps and the functions of the language are beside what it lists, and where they are told. Nothing there said that a script can wait. The maintainer confirmed this revision on 2026-12-24.
- 2026-12-24: `file.stat` takes `follow`, a word of the command line is read for a parameter of the types `duration` and `time`, `cotl describe place` takes `--place` and `--pack`, and `cotl describe` prints one fact, action or event. Thirteen of twenty agents that wrote a browser of files missed the first, and the names of a pack of one's own could be described nowhere. The maintainer confirmed this revision on 2026-12-24.
- 2026-12-24: an entry whose last parameter is of type `words` takes the words that are left as they are, by rule 9 of [The command line](#the-command-line). A script that hands its words on to a program could not take one that begins with `-`: the person wrote a `--` before it, and a `--` for the program was lost. The first open question had counted such scripts. In [Twenty scripts moved and run](https://nowa.im/cotty/evidence/2026-12-twenty-scripts-moved-and-run/), the type in the place of `list` in 29 heads made 11 more of 480 command lines the same as the scripts, and none worse. The maintainer confirmed this revision on 2026-12-24.
- 2026-12-24: `output="keep"` and `errors="keep"` hand the script what a program wrote ([The pack proc](#the-pack-proc)). `proc.read` gave the output and lost the status and the errors, and `proc.run` gave the status alone. 42 of 120 public Python scripts use the errors of a program, 36 of them beside its status and its output. Errors that were kept are written on the standard error when the run ends by that failure, so that a script that forgets to look at them does not hide them. The maintainer confirmed this revision on 2026-12-24.
- 2026-12-24: `from` and `errors_to` name files for the standard input and the standard error, beside `to`, `inherit_env=false` starts a program with the variables of `env` alone, and `script.tool` is the path of `cotl` ([The pack proc](#the-pack-proc), [The packs out and script](#the-packs-out-and-script)). For the first two a script started a `cat` in front, or a shell, to which a command is one text. The maintainer confirmed this revision on 2026-12-24.
- 2026-12-24: `to`, `errors_to` and `from` have an effect of their own, `writes` or `reads`, by the revision of [RFC 0017](0017-a-language-for-rules-and-steps.md#packs) of the same day. The maintainer confirmed this revision on 2026-12-24.
- 2026-12-24: `proc.lines` takes `idle`, a time after which the `for` is given `none` ([The pack proc](#the-pack-proc)). A `for` over the lines of a program that wrote nothing waited without an end, and nothing in the script could end it. The maintainer confirmed this revision on 2026-12-24.
- 2026-12-24: `input_open=true` and `proc.write` let a script write to a program that runs ([The pack proc](#the-pack-proc)). An input had to be whole before the program was started, so a script could not talk with one. The maintainer confirmed this revision on 2026-12-24.
- 2026-12-25: a script takes actions from a program, whose pack the first line or `--pack` names ([Packs from a program](#packs-from-a-program)). `cotl run` had its own packs alone. Of the 119 Python scripts of the sample, 4 work with a database, 6 open a connection of their own, and 1 keeps one for HTTP, by a count that is not a kept run: `curl` in a step does not do for these, since each would connect anew. The facts of such a pack are not mounted. `--place FILE` narrows a script that begins with `place run`, and the tool says which host the file of a place beside `--pack` belongs to ([The tool](#the-tool)). The maintainer confirmed this revision on 2026-12-25.
- 2026-12-25: a program of a pack that has ended answers nothing more, also where something that it started still holds its output, and a line that is too long or no text fails the use that its beginning names ([Packs from a program](#packs-from-a-program)). A use waited until the last holder of the output was gone, and one bad line failed every use that waited. A place that lists nothing but packs with a `program` is read as one of `cotl run` ([The tool](#the-tool)): `cotl effects` left out there that each use starts a program. The maintainer confirmed this revision on 2026-12-25.
- 2026-12-26: the example of `cotl effects` in [Quick start](#quick-start) shows the list for a person, with the sources that RFC 0017 gives each use from this day on ([Sources of a use](0017-a-language-for-rules-and-steps.md#sources-of-a-use)). It showed the objects of `--json`. The maintainer confirmed this revision on 2026-12-26.
- 2026-12-26: `cotl run` takes `--record FILE` and `--replay FILE` ([A recording and its replay](#a-recording-and-its-replay)). A run that failed on a machine could be looked into only by running it again there, with everything that it does. A recording has what the run asked and was answered, in its order, and a replay does the run again from it and does nothing outside. `cotl serve` has neither. The maintainer confirmed this revision on 2026-12-26.
- 2026-12-26: a line of a recording takes 256 MiB at most ([A recording and its replay](#a-recording-and-its-replay)). A script can hold in a few kilobytes a value that no memory can hold once it is written, and a run that went without `--record` did not end with it. A replay read a line of any length, so a file from somebody else could take all memory. The maintainer confirmed this revision on 2026-12-26.
- 2026-12-27: a run without a word stays a list, and a file has no way to name a default action ([open question 13](#open-questions)). The question was open since the count of 120 justfiles, 44 of which work without a word. Nothing changes in the host. The maintainer confirmed this revision on 2026-12-28.
- 2026-12-28: a `proc.wait` takes no line away from a `for` ([The pack proc](#the-pack-proc)), and a step that is ended ends all that its programs started ([The run and its end](#the-run-and-its-end)). Before, a `proc.wait` let go of every line that was not taken. In the middle of a `for`, `proc.wait p within=0s`, which asks whether the program still runs, ended the loop without a failure, and lines were lost. A `within` ended the program alone, and what it had started ran on after the script. Both came out in [an experiment](https://nowa.im/cotty/evidence/2026-12-programs-for-failure-and-time/) in which agents wrote 72 programs: they are behind all three programs in cotl that were wrong. The maintainer confirmed this revision on 2026-12-28.
- 2026-12-28: `invalid="replace"` of `proc.run`, `proc.read`, `proc.start` and `file.lines` gives U+FFFD for what is no UTF-8 ([The pack proc](#the-pack-proc), [The pack files](#the-pack-files)). One such byte in the output of a program, or in a log, lost a script the whole text or the rest of the lines. `errors="keep"` follows the same rule: a character that was begun and not completed is one U+FFFD, and was one for each of its bytes. The maintainer confirmed this revision on 2026-12-28.
- 2026-12-28: `cotl describe pack NAME` prints a pack of the tool as a file, and a hint says where a place was taken for one of `cotl serve` ([The tool](#the-tool)). A host of its own mounts the clock beside its pack, as the readme of `cotl-rules` says. With that pack alone, `cotl check` said that the place did not have the facts of it, and not that the pack of the clock was wanting, nor where to get it. The maintainer confirmed this revision on 2026-12-28.
- 2026-12-28: `proc.stop_pid` ends a process by its number ([The pack proc](#the-pack-proc)). `proc.stop` takes what `proc.start` gave and nothing else, so a script had `kill` alone for a program that another one started, as an application that `open` starts on macOS. A `defer` does not wait, so it could not send TERM, wait and send KILL. It is an action of its own, since a place allows actions by their names: a file that may stop what it started may not stop any other program by that. The maintainer confirmed this revision on 2026-12-28.
- 2026-12-29: the place `run` mounts the fact `env.names` as well ([The place](#the-place)), which the pack `env` has since that day ([RFC 0017](0017-a-language-for-rules-and-steps.md#the-standard-packs)). The maintainer confirmed this revision on 2026-12-29.
- 2026-12-29: a stream of lines may keep the line ends, `script.lines` takes `idle`, and `proc.stop` and `proc.wait` may give what is left of the output ([The pack proc](#the-pack-proc)). A script that passed an output on line by line lost each `\r` and wrote a line end too many, and one that was interrupted could not have what its program wrote after the signal. The maintainer confirmed this revision on 2026-12-30.
- 2026-12-29: the pack `ask`, with which a script asks the person at the terminal for a yes or for a line ([The pack ask](#the-pack-ask)). It was decided on 2026-11-30. A script could only read an answer from its standard input, and could not ask where that was a pipe. The maintainer confirmed this revision on 2026-12-29.
- 2026-12-29: the place `run` names each fact and action of `file` in `only`, in the place of `file.*` ([The place](#the-place)): the pack has the event `file.changed` since that day, which is for `cotl serve` alone ([RFC 0019](0019-cotl-serve-a-host-for-rules.md#files-that-change)). What a script has stays the same. A place that is written for scripts and lists the pack `files` whole does not have the event either, so one that was written before is taken as it was. The maintainer confirmed this revision on 2026-12-30.
- 2026-12-30: a pack that this host gained after 0.1.0 gives way to a given one that has its name or one of its names ([Packs from a program](#packs-from-a-program)). `ask` is the first such pack. A script with a pack `ask` of its own, or with a pack that has an action `ask.confirm`, ran with 0.1.1 and would have been refused. The maintainer confirmed this revision on 2026-12-30.
- 2026-12-30: bytes at this host: `file.bytes`, `proc.bytes`, `script.bytes` and `out.write`, and bytes for `file.write`, for `input` and for `proc.write` ([The pack proc](#the-pack-proc)). An entry takes none from a command line, and a recording holds them as `{"$bytes": …}`. They come with the kind `bytes` of [RFC 0017](0017-a-language-for-rules-and-steps.md#the-language-values), and with 0.2.0. The maintainer confirmed this revision on 2026-12-30.
- 2026-12-30: a script can be given without a file, with `cotl run -` and `cotl run -e CODE` ([A script without a file](#a-script-without-a-file)). An agent often writes a program into the command itself. `cotl run /dev/stdin` could do that, but took `use` from `/dev`, and a script that read its input got an empty one without a word. From 0.2.0. The maintainer confirmed this revision on 2026-12-30.
- 2026-12-30: a command line fills a parameter whose type is `[TYPE]` or a declared record ([The command line](#the-command-line)). The two came with RFC 0017. The maintainer confirmed this revision on 2026-12-30.
- 2026-12-31: a word for an `int` is a whole number within its range ([The command line](#the-command-line)). `1.9` became `1` without a word, and is now an error with the usage. From 0.2.0. The maintainer confirmed this revision on 2026-12-31.
- 2026-12-30: `ask.text` takes `lines` ([The pack ask](#the-pack-ask)). A message for a commit or a task for an agent has more than one line, and with a question for one line the rest of a pasted text answered the questions that came next. The name and the meaning are those of cotty. It also says how much of a line the system hands over. The maintainer confirmed this revision on 2026-12-30.
- 2026-12-31: the HMAC of a file of any size, `file.hmac_sha256`, and `from` and `count` for `file.sha256` ([The pack files](#the-pack-files)). `hash.hmac_sha256` takes one value, which has a limit, so a script had to write the algorithm itself or start another program to check the signature of a large file. The maintainer confirmed this revision on 2026-12-31.
- 2027-01-01: a signal ends a fact that reads a pipe at once ([The command line](#the-command-line)). The host waited in the system until the other end was opened or closed, which the text gave as the example of a host that takes no signal. The example is now one that writes. The maintainer confirmed this revision on 2027-01-01.
- 2027-01-01: a text that is longer than a line of the terminal may come from an editor that the script opens ([The pack ask](#the-pack-ask)). The maintainer confirmed this revision on 2027-01-01.
- 2027-01-01: An `--assume` of a dry run may be for calls with certain arguments, and a call that fits none, where nothing else is assumed for its name, ends the dry run with status 2 ([The command line](#the-command-line)). The maintainer confirmed this revision on 2027-01-01.
- 2027-01-01: The fact `script.here` (see [The packs out and script](#the-packs-out-and-script)). A file that was taken with `use` could not tell its own folder, so it could not read what lies beside it unless the script that used it handed it the path. The maintainer confirmed this revision on 2027-01-01.
- 2027-01-02: `proc.wait_pid` waits for a process by its number ([The pack proc](#the-pack-proc)). `proc.wait` took what `proc.start` gave and nothing else, and `proc.stop_pid` sends a signal. So a script waited for a program that another one started by a third, and by another on each system: `tail --pid` on Linux and `caffeinate -w` on macOS. It is an action of its own, since only a parent learns how a process ended, and what this one gives is not what `proc.wait` gives. The maintainer confirmed this revision on 2027-01-02.
- 2027-01-02: Bytes can go between the host and the program of a pack without base64, where both say so ([Packs from a program](#packs-from-a-program)). It is the same as with a source, which has the reason ([RFC 0019](0019-cotl-serve-a-host-for-rules.md#revisions)). The maintainer confirmed this revision on 2027-01-02.
- 2027-01-02: of the pack of a program the facts that are streams are mounted beside its actions ([Packs from a program](#packs-from-a-program)). A script could ask such a program for one value at a time, and had a large result as a whole or not at all. The maintainer confirmed this revision on 2027-01-02.
- 2027-01-02: [The pack `http`](#the-pack-http) is there. A script started `curl` for the network before. A key among its arguments could be seen by the other processes of the machine, a place that took `curl` took any address and any file with it, and the body of an answer that was a failure could not be had together with its status. The maintainer confirmed this revision on 2027-01-02.
- 2027-01-03: The `--place` of a command line may raise the numbers of `limits` ([The place](#the-place)). Until now whoever had larger data had to build a host. The limits protect the machine of the person who runs a script, so the person who writes the command line sets them. The place that the first line of a script names still only goes lower. The maintainer confirmed this revision on 2027-01-03.
