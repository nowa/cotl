---
title: "Command line"
linkTitle: "Command line"
weight: 105
group: tool
description: "Complete reference for all subcommands, flags, JSON outputs, and exit codes of the cotl binary."
---

Every capability of the language and its two standard hosts lives inside one binary, `cotl`.

## Subcommands

### `cotl run`

```text
cotl run [--dry-run [--assume NAME=VALUE]…] [--trace] [--place FILE]
         [--pack FILE]… [--parallel threads|processes|turns]
         [--record FILE | --replay FILE] FILE | - | -e CODE [WORD …]
```

Runs `FILE` as a Level 3 script. Options before `FILE` belong to `cotl run`; every word after `FILE` is parsed against the parameters of `action main(...)` (or selects a named public action when `main` is omitted).

- `-` in the place of `FILE` reads the script from the standard input, and `-e CODE` takes the next word for it, as [A script without a file](run.md#a-script-without-a-file) says.
- `--dry-run`: evaluates the control flow without executing external actions; mocked values come from `--assume` (written as `cotl` literals, e.g. `--assume proc.read='"v1.2"'`).
- `--trace`: prints `FILE:LINE: CALL` to stderr before each host call executes.
- `--record FILE`: writes what the run asks of the machine and what it is answered to `FILE`, as [A recording and its replay](run.md#a-recording-and-its-replay) says.
- `--replay FILE`: does the run again from such a file. Nothing is done outside, and no word stands behind the script: its arguments are in the recording.
- `--place FILE`: runs the script at the place of a JSON file, which mounts a part of what `run` does and may [raise its limits](limits.md#from-the-command-line).
- `--pack FILE`: mounts the actions of a pack whose file names a `program`, as [Packs from a program](run.md#packs-from-a-program) says. It is given once for each pack.

### `cotl serve`

```text
cotl serve [--record FILE | --dry-run [--assume NAME=VALUE]…] [--trace] [--json] [--place FILE]
           [--state FOLDER] [--lines NAME | --pack FILE] FILE …
           [-- PROGRAM [ARGUMENT …]]
```

Stays running and triggers rules in `FILE …` from clock events and from the standard output of `PROGRAM`.

- `--lines NAME`: treats each output line of `PROGRAM` as an event named `NAME` (parsed as JSON fields if an object, else `{line: TEXT}`).
- `--pack FILE`: speaks the bidirectional JSON-lines pack protocol with `PROGRAM`.
- `--state FOLDER`: enables `keeps`, persisting `keep` values and mid-wait continuations across restarts.

### `cotl check`

```text
cotl check [--json] [--fix] [--place FILE] [--pack FILE]… [--lines NAME] FILE … | - | -e CODE
cotl check [--json] --pack FILE …
```

Checks grammar, name resolution against each file's declared `place` (or CLI options), and inline `example` assertions. `--fix` applies mechanical error fixes in up to eight rounds without touching files that have warnings only.

Exit status: 0 without errors; 1 with.

**`cotl check --pack FILE`** without a file of cotl reads the packs alone, for the person who writes them. It lists each word of their schemas that may forbid a value and that no file is held to, as `pattern` or `exclusiveMinimum`, with its place in the pack. The host of the pack has to hold its arguments to such a word itself; the words that are held are on [Pack and place format](packs.md). It lists each field that is passed over, with the name that was probably meant: a fact whose `type` was written as `gives` may be any value. It names each action for which the pack has no `effect` as well: `cotl effects` cannot say what a use of one does. Where that is nothing outside the file, write `"effect": []`. Exit status: 0 where the packs are read, whatever is printed of them; 2 where one is not.

**`cotl check --fix`** puts into each file that is named the `fix` of each of its errors that has one, and reads the text again, since a fix may show what stood behind an error: until a reading has no error with a fix, and up to 8 times. Where the part of a finding begins before the end of a part that was changed in the same reading, or where that part began, its fix is left, and the finding is found again where it still holds. The fixes of a reading are left as well where the file would then have more bytes than its place takes, since it would not be read. The file is then written whole and once, by a new file with its permissions that takes its name, and a link is followed; a file in which nothing was fixed is not written, and only the files that are named are. Every file that is named is read before one is written, so a file that cannot be read ends the command with no file changed. The fix of a warning is not put in. A file without errors is loaded, and the fix of a warning changes what such a file does: `f` before `"{cwd}"` makes a text that was written as it stands read a value. So `--fix` changes no file that is loaded. Each fix that was put in is printed before the findings that are left: as its finding with `fixed` where the level stands, at the place that it had in the reading that found it, and with `--json` as the object of its finding with `fixed`. The last line counts them after the errors and the warnings, as `, 3 fixed`. The status is that of the findings that are left.

### `cotl fmt`

```text
cotl fmt [--check] FILE …
cotl fmt [--check] -
```

Rewrites files into the one canonical indentation and spacing layout. `--check` exits with `1` when any file differs from canonical layout and `2` on syntax errors.

### `cotl effects`

```text
cotl effects [--json] [--place FILE] [--pack FILE]… [--lines NAME] FILE … | - | -e CODE
cotl effects --since LIST [--json] [--place FILE] [--pack FILE]… [--lines NAME] FILE | - | -e CODE
```

Lists, for each public action and each rule of a file, every use of a name that has an effect: `starts`, `writes`, `reads`, `removes`, `prints` and so on. A use of an action whose pack does not say what it does is listed with `effect unknown`. Each stands with the arguments that are written, the most times that one run makes it (`at most N`) where the text says it, and `deferred` where it stands in a `defer`. An action whose name begins with `_` is listed where one of those reaches it. The lines below a use name [what it comes from](#where-a-use-comes-from). Nothing runs. With `--since`, the file is compared with [a list of it that was approved](#a-list-that-was-approved).

Exit status: 0; 2 where a file has an error, whose findings stand in the place of its list. With `--since`: 0 where the list and every text are the same, 1 where one of them is another, and 2 where they could not be compared.

### `cotl try`

```text
cotl try [--json] [--place FILE] [--pack FILE]… [--lines NAME]
         [--event JSON] [--assume NAME=VALUE]… FILE:LINE | FILE:ACTION
cotl try --events EVENTS [--json] [--place FILE] [--pack FILE]… [--lines NAME]
         [--assume NAME=VALUE]… FILE …
```

Works out the rule or the action that stands on that line, or the action of the file that has that name, with the facts and what the actions give as assumed, and carries out no action. It prints whether a rule would be set off, the value of its condition with the facts it read, each call it would make, the kept values it would set, and what it would give or how it would fail.

The `VALUE` of an `--assume` is a value as a file writes it, a text in quotes, and a `NAME` is given once. It may be a call with its arguments, and each call is then given once, as `--assume 'file.read("a.txt")="red"' --assume 'file.read("b.txt")="blue"'`, by the rules of [an example](files.md#examples). In the place of the value may stand `fails` and a failure, as `--assume 'proc.read=fails "no repository"'`. A `NAME` that is a parameter of the action gives that argument; `event_name` gives the event that sets a rule off, which is the first that the rule names where it is not given, and one that the rule does not name is a wrong use; any other is a fact, or an action and what it gives, and what is assumed for the name of a fact holds for any other arguments. The `JSON` of `--event` is the record `event`; a text in it is a time where the pack says so of the field of the event that sets the rule off.

Exit status: For a rule, 0 when it would be set off and 1 when not, however its run would end. For an action, 0 when the run would end as done and 1 when it would fail. 2 for a file with an error, for a line on which neither stands, and for a name that no action has.

With `--events`, a row of events is played to all rules of the files: see [Events played by their times](#events-played-by-their-times).

### `cotl describe`

```text
cotl describe [--json] [function [NAME]]
cotl describe [--json] place [NAME | --place FILE] [--pack FILE]…
cotl describe pack NAME
cotl describe [--json] fact|action|event [NAME] [--place FILE] [--pack FILE]…
cotl describe [--json] [--place FILE] [--pack FILE]… [--lines NAME] FILE …
```

- **The language.** Prints the version of the language and its functions, or one of them.
- **A place.** Prints a place, `run` or `serve`, and what it mounts. With `--place` and `--pack` it is the place that `cotl check` reads at with the same options.
- **A pack.** Prints a pack of the tool as the file that `--pack` reads: one JSON object and nothing beside it, with `--json` and without. `cotl describe pack clock > clock.json` gives a file that can be used. Its `clock` has the fact `clock.now`. A host that mounts `cotl_rules::clock()` alone does not give that fact, and its pack is `cotl_rules::CLOCK`.
- **An entry of a place.** Prints one entry of a place, or every one of the kind where no name is given. Without an option it is the place `run`.
- **A file.** Prints what a file gives to a file that uses it, as follows.

**`cotl describe FILE`** lists the names of a file that another file may write behind its `use`: its actions, its functions, its declared records and its `let`s, in the order of the text, without those that begin with `_`. A rule and a kept value have no such name, and a name that the file takes from another is not its own, so none of these is listed. For each it prints the line of the name, the head as the file writes it with the type of each parameter, the kinds of value that it may give where the text says them, and the comment directly above it. A declared record has a line for each of its fields, with the comment of the field below it. The file is read at its place, as `cotl check` reads it, but its examples are not computed: nothing of the file runs, neither a value nor an action, and no fact is read. The words `function`, `place`, `pack`, `fact`, `action` and `event` say what else is described. Any other first word is a file, and a file whose name is one of the six is written `./place`.

For a file `lib/version.cotl` that holds

```cotl
# The parts of a version: "v1.2.3" gives [1, 2, 3].
fn parts(tag: text) = [int(part) for part in split(slice(tag, 1), ".")]

# Tags the commit and sends the tag.
action publish(tag: text, remote: text = "origin") {
  proc.run ["git", "tag", tag]
  proc.run ["git", "push", remote, tag]
}
```

`cotl describe lib/version.cotl` prints:

```text
lib/version.cotl:2: fn parts(tag: text) gives list
    The parts of a version: "v1.2.3" gives [1, 2, 3].

lib/version.cotl:5: action publish(tag: text, remote: text = "origin")
    Tags the commit and sends the tag.
```

Exit status: 0; 2 where nothing has the name that is asked for, and where a file has an error, whose findings stand in the place of its list.

### `cotl guide` and `cotl lsp`

- `cotl guide [language | run | serve | moving]`: prints the embedded Markdown guides.
- `cotl lsp [--stdio]`: starts the Language Server Protocol server on stdin/stdout.

## Events played by their times

`cotl try --events EVENTS FILE …` plays a row of events to the rules of the files by a clock of its own, and does nothing. It shows what one event at a time does not: two events that come close together, a `held` that is a second short, a `queue` that is full, a call that is still going on when the next event comes.

For a file `hall.cotl` that holds

```cotl file=hall.cotl
place serve lines motion

# Lights the hall, and puts the light out three minutes after the last motion.
on motion mode restart {
  proc.run ["light", "on"]
  wait 3m
  proc.run ["light", "off"]
}
```

and a file `hall.jsonl` with these lines

```json
{"at": "0s", "action": "proc.run", "takes": "15s"}
{"at": "10s", "event": "motion", "fields": {"room": "hall"}}
{"at": "20s", "event": "motion", "fields": {"room": "hall"}}
{"at": "5m"}
```

`cotl try --events hall.jsonl hall.cotl` prints:

```text
10s: motion {room: "hall"}
10s: hall.cotl:4: run 1 begins
10s: hall.cotl:5: proc.run ["light", "on"]
20s: motion {room: "hall"}
20s: hall.cotl:5: run 1 waits no longer for proc.run
20s: hall.cotl:4: run 1 has ended: stopped
20s: hall.cotl:4: run 2 begins
20s: hall.cotl:5: proc.run ["light", "on"]
215s: hall.cotl:7: proc.run ["light", "off"]
230s: hall.cotl:4: run 2 has ended: done
5m: a run used at most 8 of 10,000,000 units, 2 of 10,000 calls
```

**The lines of `EVENTS`.** Each is an object of JSON. `at` says how long after the beginning the line counts: a duration as a file of cotl writes one, in a text, or a number of seconds. No line counts before the one above it. An empty line is passed over. Beside `at` a line has one of these, or nothing where it only says how long the play goes on:

| The line has | From then on |
|---|---|
| `event`, with `fields` and `asked` | The event comes, once, with these fields. With `asked` it is for the rules that ask it for this value, as `on file.changed "notes"` does, and for those that ask it for nothing. Without `asked` it is for the latter alone. |
| `facts`, an object | Each fact in it has this value: a use of the fact as a file writes it, `env("HOME")`, or its name alone, which stands for all arguments of which nothing else is said. The value of a stream is a list of its elements. |
| `action`, with `takes`, `gives` and `fails` | A call of this action takes so long and then gives this value, or fails with the `code` and the `message` of `fails`. Without `takes` it takes no time, and without `gives` it gives `none`. A call that goes on already stays as it is. |

**More lines.** A [recording of `cotl serve`](serve.md#recording) has these as well, and they may be written by hand:

| The line has | Meaning |
|---|---|
| `ended`, with `gives` or `fails` | A call ends now. `ended` is the name of an action, for the call of it that began first and has not ended, and `with` may say its arguments, or some of them. A call for which such a line is to come does not go by the lines with `action`. |
| `element`, with `of` | The next element of a stream comes now. `of` is the name of the fact, for the stream of it that was opened first and has not ended. |
| `no_more`, with `fails` | The stream of this fact has no more elements. With `fails` it ends with that failure. |
| `clock` | From now on the clock of the wall shows this time. |
| `zone`, with `from` | From now on the zone is so many seconds ahead of UTC. With `from`, from that time up to the next one of which a line says so. The first line may have a `zone` beside anything else. |
| `end` | The host ends now. `"as_they_wait"`: its source has ended, no more events come, and each run goes on to its end or to a wait. `"with_defer"`: a signal has come, and each run is ended with its deferred steps. `"at_once"`: it waits for no deferred step any longer. |
| `call`, a number, with `action` and `with` | The rules made this call at this moment. The line does nothing by itself: `ended` and `given_up` may name the call by its number. `given_up` says that its run waited for it no longer. |
| `cancel`, a number | The answer to an event is not needed any more. The number is what the line of the event says in `number`. |
| `stream`, a number, with `fact` and `with` | The rules opened this stream at this moment, with this list of arguments. `of` and `no_more` may name it by its number. |

- **`late`** may stand in any line: the host is so late. What came due in that time before the line is done with the line, and what came due several times is done once. `{"at": "9h", "late": "8h"}` is a machine that slept for eight hours.
- **`event`** may have `asks` in the place of `asked`: a list of values, where the event is for the rules that ask for one of them, and `null` stands for the rules that ask for nothing. With `"just": true` beside it the event is for the rules alone that ask for all of them and for nothing else, as each `file.changed` of a recording is. `"awaited": false` says that no one waits for an answer. `number` is the number of the event, for a line with `cancel`.
- **`facts`** may have `{"$fails": {"code": "…", "message": "…"}}` as a value: reading the fact fails. With `"told": false` the values are others from now on, and a `wait until` and a `held` find it when they look next.
- A time and a duration may be written as [`cotl run --record`](run.md#a-recording-and-its-replay) writes them, `{"$time": "…"}` and `{"$duration": "…"}`, where the pack does not say which a text is. Bytes are written in base64 where the pack says that a field is bytes, and as `{"$bytes": "…"}` in any field.
- A line that names a call or a stream of which nothing goes on, a `cancel` of an event that waits for no answer any more, and an event after the `end` are passed over, and the output says so.

- **What nothing says.** A fact is the empty value of its type, and an action gives `none` at once. `--assume` gives a fact, or what an action gives, from the beginning. A call that fits no `--assume` with arguments is the empty value as well, and the play goes on. Nothing of the machine is read but the files, and no kept state: each kept value begins as its `keep` says. The same files give the same output on every machine.
- **The time.** `clock.now` and the events of the clock go by the clock of the play. It begins on 2026-01-01 at 00:00, or at the time that the first line gives in `start`, as `"2026-03-01T08:00:00+01:00"`. The zone is UTC where no line says another. A `wait until` that reads `clock.now` computes its value again every 100 ms, as with `cotl serve`.
- **What comes first at one moment.** What is due by the time of a line is done before the line: a call that ends, a wait that is over, an event of the clock.
- **The end.** The play ends with the last line. The runs that go on are printed with what they wait for, and their deferred steps are not done. Each run is held to the units and the calls that `cotl try` allows one.
- **What is wrong with a line.** The lines are held against the place before anything is played. An event, a fact or an action that the place lacks is an error, and so are a value of another type than the pack says and a field that the pack rules out. So is an event without `asked` where each rule that hears it asks it for something.

**The output.** Each line begins with the time that is over since the beginning. A rule that an event did not set off says why: its condition with what that read, the runs that go on where its `mode` lets no more begin, or a `queue` in which the event waits or which is full. With `--json` each line is an object with `at`, in seconds, and `kind`:

| `kind` | What it says | Fields |
|---|---|---|
| `event` | An event came | `event`, `asked` or `asks`, `fields` |
| `facts` | Facts have other values | `facts`, and `told` where it is `false` |
| `not_set_off` | An event did not set off a rule | `file`, `line` and `why`: `condition` with `when`, `read` and `more`; `failed` with the failure of the condition; `goes_on`, `parallel`, `waits`, `full` and `joined` with `runs`, those that go on; or `overtaken`. `joined`: a run of the rule goes on, and what the event lists sets the rule off after it, together with that of the others that wait. |
| `begins` | A run begins, or with `goes_on` goes on from where it waited when the host ended | `file`, `line`, `run`, `goes_on` |
| `call` | A run uses an action | `run`, `do`, `with`, `file`, `line`, `deferred`, and in the play of a recording `recorded`, the moment of the call there, or `null`. A call that only prints has none |
| `given_up` | A run waits no longer for a call | `run`, `do`, `file`, `line` |
| `keeps` | A kept value has another value | `file`, `name`, `value` |
| `answer` | An event that takes an answer has it | `event`, `answer`, which is `null` where no rule answered, and `busy`, `failed` and `late`, how many rules [gave no judgement](serve.md#events-and-rules), where there are any |
| `cancel` | An event needs no answer any more | `event` |
| `ended` | A run has ended | `file`, `line`, `run`, and `ended`: `done`, `stopped`, or `failed` with the failure and `failed_at` |
| `goes_on` | At the end of the play, a run goes on | `file`, `line`, `run`, `waits` |
| `clock`, `zone`, `end` | A line of `EVENTS` says so | `clock`; `zone` and `from`; `end` |
| `passed_over` | A line of `EVENTS` has nothing to act on | `events_line`, `why` |
| `let_go` | A run that waited cannot go on with the rules as they are | `file`, `line`, `why` |
| `not_recorded` | The rules read a fact that a recording does not have, told once | `fact`, `value` |
| `not_made` | At the end, the rules did not make all calls of a recording | `calls`, `first` with `at` and `do` |
| `recording_ends` | Why a recording has no more lines | `over`: `host`, `limit` or `unsaid` |
| `replay_differs` | A recording that is played with the same rules does not go as it went | `events_line`, `message` |
| `summary` | The last line | `runs`, `calls`, `failed`, `units`, the most of one run, and `condition_units`, the most of one condition |

Where a line is about an event of `EVENTS`, `events_line` is the line there.

Exit status: 0 where the row was played to its end, 1 where a run or a condition failed in it, and 2 where something is wrong with a file, with `EVENTS` or with the command line, or where a recording that is played with the same rules differs.

## How the words are read

**A text in the place of a file.** `cotl check` and `cotl effects`, also with `--since`, take `-` for one file on the standard input, and `-e CODE` for one that is the next word, as `cotl run` does ([A script without a file](run.md#a-script-without-a-file)). No other file stands beside it. It is known as `-` or `-e`, and its folder is the one in which the command was started. `check --fix` has no file to write then, and is refused. `check` tells nothing of a script that reads its standard input, since `cotl run -e` can run it.

Every command reads its words in one way, the way of [a script's own words](run.md#the-command-line). An option begins with `--` and stands before the files or after them. Its value is the next word, whatever that word begins with, or stands behind `=` in the same word, as `--place=FILE`. An option of one value is given once, and `--pack` once for each pack. A word of one dash and more is no file: `-h` is `--help`, `-e` of `run`, `check` and `effects` takes the next word for a file's text, any other is refused, and a file of that name is written `./-name` or stands after `--`, behind which every word is a file. In `serve` the words after `--` are the source, [a program with its own words](serve.md#the-command-line), and a `--` that is the value of an option ends nothing. `--help` takes no value. An argument that is not UTF-8 names nothing that the tool reads, and ends it with the status 2 before a command reads the words. A word that a command does not take ends it with the status 2 before it reads or writes a file, and the lines of that command's use follow what is said. The status 1 is the answer of a command that is no: `check` found an error, `cotl fmt --check` a file that is not in [the layout](formatting.md), and `try` a rule that would not be set off or an action that would fail. `serve` ends with 1 where its source [did not end as done](serve.md#the-end-and-the-status). The status 2 says that a command could not do what it was asked: a wrong use, a file that cannot be read or written, and a file with an error that `effects`, `try`, `fmt`, `run` or `serve` was to read. A reader of the standard output that goes away ends what is printed, and nothing else: the files are written and the status is the same. An output that cannot be written is said on the standard error, and the status is 2.

### Without a place

Without `--pack` and `--place`, they read each file at the place that its first line says, and a file without that line at the place `run`. `--place run` says the same of a file without the line, and a file whose line says another place is then not read. With `--place FILE` and no `--pack`, the packs are those of this host.

### With packs

With `--place run`, and with a line that names `run`, `--pack` mounts [packs from programs](run.md#packs-from-a-program) as `cotl run` does. With `--place serve`, and with a line that names `serve`, it is the pack of the source. `--pack` without `--place` reads a file without that line at a place of those packs alone.

The file of a place with packs beside it, those of `--pack` or of the first line, may be the place of another host, of `cotl serve` or of `cotl run`. The commands and the language server take the first of these that holds:

1. The first line of the file that is read names `run` or `serve`: that host. `cotl describe place` reads no such line.
2. `--lines` is there: `cotl serve`.
3. The place lists one pack at least, each pack that it lists is one of those beside it, and one at least of those beside it has no `program`: a place of its own host, with these packs. Nothing of `cotl run` or of `cotl serve` is mounted there.
4. The place has `keeps`, or there is one pack beside it, whose file has no `program`: `cotl serve --place FILE --pack FILE`.
5. Otherwise `cotl run --place FILE --pack FILE …`. So a place that lists nothing but packs with a `program` is one for scripts, and `cotl effects` prints `starts` and the program there.

The rules of the host that is found hold in full, so `cotl check` finds what that host would find. Where a name is missing since the place was taken for one of `cotl serve`, the hint says so: of its facts a source gives streams alone. Where the place lists a pack that was not given, the hint names it, with the `--pack` that is wanting.

## What the commands print

Without `--json`, `cotl effects` prints a line for each use: `FILE:LINE: EFFECTS: USE; in ACTION`, then `; at most N` where the times are known and `; deferred` where they are deferred, and `; program COMMAND` where the action is of a pack whose program the host starts, with the command as the file of the pack writes it: `; program ["./db-pack"]`. The use is written as a file writes it, with `…` for each part of an argument that is computed. The lines below it name its [sources](#where-a-use-comes-from). `cotl try` prints each call as `FILE:LINE: CALL`, then `gives VALUE`, or the line of the failure as a host prints it, and last [what the run counted](#what-a-run-counted). Of a rule it prints first the rule's head on one line, with `: set off` or `: not set off`, and with the failure of a condition that failed. Where the rule has a condition, the line `when CONDITION` follows, with the condition on one line: one space stands where the text has a line end or a comment between two tokens, a line end inside a text in double quotes is written as `\n`, a carriage return there as `\r`, and a text in single quotes that goes over lines is written as a value is, so that the line is the same condition. Then comes a line `read USE = VALUE` for each fact and each kept value of the file that the condition read, once, in the order in which it first read them: a fact as a file writes its use, `env("HOME")`. They are what decided whether the rule is set off. What the condition did not come to, as after an `and` that did not hold or after its failure, is not among them. The first 1,000 are listed, and a line `read N more` counts the readings of what is not listed: there a thing that is read twice counts twice.

**What is said of an argument that is computed.** Of an argument that is computed, `cotl effects` says each part that the text writes, with `…` for each part that is computed: `["git", "tag", …]`, `["git", "add"] + …`, `f"{…}/cotl"`, `{PATH: "/usr/bin", TOKEN: …}`. A name that one `let` gives and no `set` changes is said as what the `let` writes, also where the `let` is of a file that is used. Everything else is computed, as what a function or an `if` gives. What is said holds in every run, and nothing is said of the rest: `f"{…}/cotl"` is some text that ends so, and not the program `cotl`. A text block adds white space to a value of several lines ([Syntax](syntax.md)). Such a value is said with that white space where all of it is written. Where a part of it is computed, all of it is `…`, since where its lines end is known only in the run. At most 64 parts of an argument and 1,000 bytes of its texts are looked at, and `…` stands for what lies past them. With `--json`, the field `shape` has under the name of the argument a record with one field: `written`, a value; `list`, its elements; `record`, its fields; `text`, its parts in their order, with `null` for one that is computed; `joined`, lists one after another, where what is computed has any number of elements; or `computed`, which is `true`. The elements, the fields and the joined lists are such records themselves.

### Where a use comes from

What a file computes, it computes from what its run is given: the arguments, the event, what a fact gives, what an action answers, and the values that the file keeps. `cotl effects` names these **sources** below each use. It works them out from the text, so a file says nothing for them, and cannot hold one back.

```text
deploy.cotl:7: starts: proc.run ["rsync", "-a", "--delete"] + … + ["public/", f"{…}:/srv/site/"]; in main; at most 3
  command from the argument server
  command by the argument dry
  by the answer of proc.read (line 4), the answer of proc.run (line 7)
```

| Line | What it names |
|---|---|
| `ARGUMENT from SOURCES` | what the value of the argument is computed from |
| `ARGUMENT by SOURCES` | what decides which of several values the argument has |
| `by SOURCES` | what decides whether the use is made, and how often |

A line that would name nothing is left out. A source is written so:

| Source | Written |
|---|---|
| What a fact gives | its use, as `env("HOME")` |
| What an action gives at a step, or that it fails | `the answer of proc.read (line 4)` |
| An argument of the action | `the argument server` |
| The event of a rule, and its name | `event`, `event_name` |
| A kept value, as the run finds it | `the kept value seen` |
| More than 64 sources, or a file whose sources would take too long to work out | `anything` |

- **A field** is named where the file uses no more of the source: `mail.read(…).subject`.
- **Read `by` as well as `from`.** A file can tell a secret by whether it sends something. The text that it sends then comes from nothing, and only `by env("TOKEN")` shows it.
- **What is promised.** The list may name a source that changes nothing. It leaves out none that does: where the sources of a use give the same, the use is made as often and with the same arguments, unless a run fails or comes to a limit.
- **What is not said.** A source says what went in, and not what was done with it. What a program that was started reads or sends by itself is beyond the list.

A step that fails ends the run, so each step before a use decides about it too. That is said once for the action, and only with `--json`, in the object `fails`.

A tool writes 64 MiB of one call or of one value at most. A value that holds its parts in several places is as long, written, as all that it holds, which may be more than any memory. `cotl try` says on the standard error that it does not write such a value, and ends with 2.

The list of one file has 65,536 uses at most, where a use counts once for each action and each rule that it is listed under, and 64 MiB at most as it is written. A file that asks for more has no list: an error with the code `limit` stands in its place, at the action or the rule with which the list passes a bound, and the status is 2. The list is never cut short, since a part of it would hide the rest. The file itself is checked and run as any other.

### A list that was approved

Whoever has read the list of a file and let the file run does not have to read all of it again for the next version. Keep what `cotl effects --json FILE` printed. `cotl effects --since LIST FILE` then prints what differs:

```text
$ cotl effects --json deploy.cotl > approved.json
  … deploy.cotl is changed …
$ cotl effects --since approved.json deploy.cotl
- deploy.cotl:7: starts: proc.run ["rsync", "-a", "--delete"] + … + ["public/", f"{…}:/srv/site/"]; in main; at most 3
    command from the argument server
    command by the argument dry
    by the answer of proc.read (line 4), the answer of proc.run (line 7)
+ deploy.cotl:7: reads: env("DEPLOY_HOST"); in main; at most 1
    by the answer of proc.read (line 4)
+ deploy.cotl:8: starts: proc.run ["rsync", "-a", "--delete"] + … + ["public/", f"{…}:/srv/site/"]; in main; at most 3
    command from env("DEPLOY_HOST"), the argument server
    command by the argument dry
    by the answer of proc.read (line 4), the answer of proc.run (line 8)
+ deploy.cotl:3: fails: main
    by env("DEPLOY_HOST")
2 added, 1 gone, 0 with other answers, 3 the same; other text: deploy.cotl
```

| Line | What it says |
|---|---|
| `- FILE:LINE: …` | The use is gone. |
| `+ FILE:LINE: …` | The use is added. A use of which any part is another is one that is gone and one that is added. |
| `~ FILE:LINE: …` | The use is written the same, and another use gives an answer or a fact that goes into it or decides it. The lines below it are those that name such a source. |
| `- FILE:LINE: fails: ACTION`, `+ FILE:LINE: fails: ACTION` | Sources that decided whether the action fails, or do now. |

- **The place of a use changes nothing.** The file, the line and the column are not compared. An answer is the same where the use that gives it is the same, with its own sources, however many uses lie behind it.
- **Nothing is taken for harmless.** A use that has a source less, or is made fewer times, is listed too: the source may be a check that was taken out.
- **The texts are compared as well,** by their SHA-256: that of the file, and those of the files that it uses, of its place and of its packs. `if dry` and `if not dry` have the same list. Where the list is the same and a text is not, the line `the list is the same, and the text is not: a condition, a number or the order of the steps may be another` says so, and the status is 1.
- **Names.** Another name of a `let`, of a function or of an action that begins with `_` changes nothing. Another name of any other action of the file, of its parameters or of a `keep` does, and so does another name in the head of a rule.
- **`LIST`** is the output of `cotl effects --json` for one file, whole. The files are known by their paths from the folder of the one that is listed, so a list that is kept beside a file holds on every machine. Give the options `--place`, `--pack` and `--lines` as they were given for the list.
- **What it does not do.** `cotl run` does not ask for a list. The comparison says something only where the one who writes the file cannot write the list.

### What a run counted

The last line of `cotl try` has what the run counted toward the two [limits of work](limits.md) of its place:

```text
used 160 of 10,000,000 units, 2 of 10,000 calls
```

- **The units** are counted anew after each wait in which time passes. The line has the most that the run came to between two waits, since that is what the limit is held against.
- **A place without a limit** has the number alone: `used 403 units, 1 call`.
- **A run that reaches a limit** has come to that limit. What its deferred steps do from then on counts beside it, and the line leaves it out.
- **The `when` of a rule** has the same limit for its units, and uses no action. What it counted is on a line of its own, after what it read: `used 19 of 10,000,000 units`. The line is there also where the condition does not hold or fails.
- **With `--events`** there are two lines for the whole play. `a condition used at most 9 of 10,000,000 units` has the most units that the `when` of a rule came to for one event. It is left out only where no event came to a rule that has a `when`. `a run used at most 160 of 10,000,000 units, 2 of 10,000 calls` has the most units and the most calls that any one run came to, and is left out where no run began. With `held` or `every` a run looks at the condition again later: that is counted in the run.
- **With `--json`** the line `summary` has the units of the run in `units`. Its `calls` is the count of all calls that are listed, also of those after a limit. The units of the condition are in `units` of the line `value`, and with `--events` in `condition_units` of the line `summary`, which is left out where the line of the condition is.

A rule that is not set off begins no run. It has no line for one, and with `--json` both numbers of its `summary` are 0.

### With `--json`

Each line is an object with `kind`:

| `kind` | From | Fields |
|---|---|---|
| `cotl` | `describe`, first | `version`, that of the tool, and `language`, the version of the language |
| `function` | `describe function` | `name`, `params`, `gives`, `description` |
| `action`, `function`, `let` | `describe FILE` | `file`, `line`, that of the name, `name`; `params`, but for a `let`, each with `name`, `optional`, `type`, which a parameter of a function without a type has not, and `default`, the value after its `=` as the file writes it; `gives`, the kinds of value that it may give, as `int or num`, `none` for an action that returns nothing, `pattern` for a `let` that names a pattern and `any` where the text does not say it, and left out where it fails each time; and `description`, the comment lines directly above it; of an action also `schema`, the JSON Schema of its arguments, as for a record |
| `record` | `describe FILE` | `file`, `line`, `name`, `description`; `fields`, each with `name`, `type`, `optional`, `default` and `description`; `one_of`, the names of the records behind its `=`, where it has these; `list_of`, the type between the brackets behind its `=`, where it has that; and `schema`, its JSON Schema, or `null` where that would pass [its limits](limits.md) |
| `finding` | `check` | `file`, `line`, `column`, `end_line`, `end_column`, `level`, which is `error` or `warning`, `code`, `message`, `hint`, `nearest`, up to three names that are there and close to one that was not found, and `fix`, the text to put there, where the fix is mechanical; `about`, [what the error is about](#what-an-error-is-about), where it says something; `failure`, for an example that does not hold where the run or the value failed, or the condition of the rule: `code`, `message`, `by`, and `about`, `file` and `line` where it has them, as in the line `failure`; and `fixed`, which is `true`, where `--fix` put it there |
| `not_read` | `check` of packs alone | `file`, the pack; `at`, the place of the field in it, as `facts[0].gives`; `field`, its name; and `near`, the name that was probably meant, where there is one |
| `not_held` | `check` of packs alone | `file`, the pack; `at`, the place of the word in it, as `actions[0].params.properties.width`; and `word`, the word |
| `no_effect` | `check` of packs alone | `file`, the pack, and `name`, an action for which it has no `effect` |
| `file` | `effects`, before the uses of a file | `file`; `role`, which is `named` for a file of the command line, `used` for one that it uses, and `place` or `pack`; `path`, the way to it from the folder of the file of the command line, which itself has none; and `sha256`, the hash of its bytes. One object for each file that the list was made from |
| `effect` | `effects` | `file`, `line`, `column`, `in`, the rule's head on one line or the action's name, `said`, the use as a list for a person writes it, `name`, `effect`, which is `null` where the pack does not say what the action does, `program`, the command of the pack's program where the host starts one, as the file of the pack writes it, `with`, the arguments that are written, `computed`, the names of those that are not, `shape`, what the text says of each of those of which it says something, `sources`, under the name of an argument a record with `from` and `by`, lists of [sources](#where-a-use-comes-from), `by`, the list of those that decide about the use itself, each of these left out where it names none, `deferred`, where the use stands in a `defer` or is reached through one, and `times`, the most times in one run where the text says it: 1 outside a `for`; inside one, the least of a written `take`, the length of a written list and that of a `range` of written numbers, multiplied through the loops around the use; and in each case times one more than the number of a `retry`. The `each` of a call counts as a `for` around its use. A use that an action or a rule reaches in several ways is one object, with the times of the ways added up, and one more with `deferred` where some of the ways lie in a `defer`. `times` is left out where a `for` around the use has none of the three, where the `retry` of the call is no written number, and where the use stands in a `while`, in a `for` over a stream, or in an action that reaches itself |
| `fails` | `effects`, behind the uses of an action or of a rule | `file`, `line`, `in`, and `from`, the sources that decide whether a step ends the run with a failure, and those of its message. Left out where there is none |
| `file`, `effect`, `fails` | `effects --since` | the same fields, for what differs alone, and `since`: `gone`, `added`, or `other`, for a use with `~` and for a text that is another |
| `rule` | `try` of a rule, first | `rule`, its head on one line; `set_off`; and `code`, `message`, `by` and `about` where its condition failed, which does not hold |
| `value` | `try` of a rule that has a condition, after `rule` | `when`, the condition on one line; `holds`; `read`, an object with what the condition read, each with what it was: a fact under its use as a file writes it, and a kept value of the file under its name; and `more`, where it read more than the first 1,000 that are listed: the count of its readings of what is not listed, in which a thing that is read twice counts twice; and `units`, those that the condition counted |
| `call` | `try` | `do`, `with`, `file`, `line`, and `deferred` where a step that was put off makes the call, itself or through the actions of the file that it uses |
| `gives` | `try` | `value`, what the run would give |
| `keeps` | `try` | `name` and `value`: a kept value of the file that the run would set, as it then would be |
| `failure` | `try` | `code`, `message`, `by`, `about` where it says something, and `file` and `line` where the failure has a place: how the run would fail |
| `summary` | last, from every command | The counts of the lines before it: for `check`, `files`, `errors` and `warnings`, and `fixed` with `--fix`, and of packs alone `packs`, `not_read`, `not_held` and `no_effect`; for `effects`, `files`, `effects`, and `errors`, the errors of the files that have no list; with `--since`, in the place of `effects`, `added`, `gone`, `other` and `same`, the counts of the uses, and `texts`, that of the texts that are others; for `describe`, `functions`, of a place `facts`, `actions` and `events`, and of files `files`, `actions`, `functions`, `records`, `lets` and `errors`; for `try` of an action, `action`, `calls` and `units`; for `try` of a rule, `rule`, `calls` and `units`, also where the rule is not set off, and the modifiers that would have waited: `held` and `every`, each with its time as a file writes it; and for `try` of a file with an error, `errors` |
| `error` | last, in the place of `summary` | `code`, which is `bad_arguments` for a wrong use and `failed` for anything else, and `message`. The command could not do what it was asked and ends with the status 2; with `--json` this line says so, and nothing is said on the standard error. Of a wrong use it is this line where `--json` is written among the options, also where the command ended at a word that stands before it, and so it is where an argument is not UTF-8 |

### What an error is about

The message of a finding and of a failure is a sentence in English, for a person and for an agent. Beside it stands what the sentence is made of, under `about`, for a host that says the error in another language, and for one that must not show what the data held:

| Part | What it is |
|---|---|
| `why` | With `bad_arguments`, what does not fit, by which a host chooses its sentence: `missing`, a parameter or a field that is needed is not given; `unknown`, nothing there has the name; `twice`, it is given a second time; `kind`, the value is of another kind; `one_of`, it is none of the values that the schema names; `range`, it is outside the bounds; `count`, the number of its elements is |
| `name` | The name that the error is about, as a file or a schema writes it: of a parameter, a field, a fact, an action, a function, an event, or a limit of the place. Where several are missing, it is the first |
| `in` | The name of what has it, as the action or the function of a parameter |
| `path` | The way from there to the value that does not fit, where that lies further in: a list with the name of each field, and `[]` for an element of a list |
| `takes` | The kinds of value that are taken there, a list of the words that `kind(x)` gives |
| `given` | The kinds that the value given may have, a list of the same words: one, while a file runs |
| `one_of` | The values that the schema names |
| `lacks` | What has no part in a `match`, each as the part begins |
| `least`, `most` | The bounds that hold there, each where there is one. For a `given` of `duration` they are seconds |

So `column(width=5)`, where the schema has `width` from 0.3 to 1, is `{"why": "range", "name": "width", "in": "column", "given": ["int"], "least": 0.3, "most": 1}`.

| Code | Its parts, each where it is known |
|---|---|
| `bad_arguments` | `why`, `name`, `in`, `path`; with `kind`, `takes` and `given`; with `one_of`, `one_of`; with `range`, `given`, `least` and `most`; with `count`, `least` and `most` |
| `bad_input`, where a declared record does not read the value | as with `bad_arguments` |
| `bad_kind`, `wrong_kind` | `takes` and `given` where one value alone decides it, and `name` and `in` where that was given to a function |
| `not_there` | `name`, where the text writes the name of the field |
| `no_fact`, `no_action`, `no_function`, `no_event`, `not_here`, `event_field`, `no_field` | `name`, and `in` where the text says it |
| `limit` | `name`, as a place names the limit, and `most` |
| `missing_case` | `lacks`, where the values that there may be are known |

- **The parts are of the text and of the schemas, never of the data.** A text that was given, a number outside its bounds, and the name of a field that only the data has are in no part, though the message may write how they begin. So a host can show the parts, and keep them in a log, where the data may be what a person copied.
- **Who gave the failure** stands beside its code as `by`: `language`, where the language says that the step fails; `host`, for what the host answered for a fact or an action; and `script`, for each `fail`, `fail failed` as well. The code, the message and the result of a failure by `script` may be computed from data, and it has no parts.
- **The message is written from the parts** wherever there are any, so that the two do not come to say different things.
- An error without parts says its code and its place, as each error of the syntax does. A later version may give a code more parts, and a part that is there keeps its meaning.
- The record `failed` in an `else` has neither `about` nor `by`: they are for the host.

## Exit statuses

| Status | Meaning |
|---|---|
| `0` | Success (`check` clean, `fmt --check` formatted, `run` / `try` completed). |
| `1` | Finding or runtime failure (`check` found errors, `fmt --check` saw unformatted files, `try` rule not set off, or unhandled `fail`), or a difference that `effects --since` found. |
| `2` | Usage, CLI flag, or pre-run load error—nothing was executed or modified. |
| `1..255` | Propagated exit code of a failed child command in `cotl run`. |
| `128 + N` | Terminated by Unix signal `N`. |
