---
title: "cotl serve"
weight: 130
group: tool
description: "How a host of rules reads events from a program, answers them and keeps its state."
---

## The command line

`cotl serve [--trace] [--json] [--record FILE | --dry-run [--assume NAME=VALUE …]] [--place FILE] [--state FOLDER] [--lines NAME | --pack FILE] FILE … [-- PROGRAM [ARGUMENT …]]`

| Option | Does |
|---|---|
| `--lines NAME` | Takes the source as a plain source, whose lines are events of this name. |
| `--pack FILE` | Takes the source as one that speaks the protocol and gives the pack of this file. |
| `--state FOLDER` | Makes the place keep, with what it keeps in this folder. |
| `--place FILE` | Takes the place from a file, with the packs of this host. It may have less than the place `serve`, and more in three things alone: its level may be 3; its `units` and `calls` may be any number, and at level 3 it may leave them out; and the numbers of its `limits` may be higher, as [`cotl run`](run.md#the-place) has it. The first line of a file of rules may name the file in place of the option, and then its `limits` are no higher than those of `serve`. |
| `--trace` | Prints each call on the standard error before it is done, as `cotl run --trace` does, and each rule when a run of it begins: `FILE:LINE:` and its head. |
| `--json` | Writes what the host says on the standard error as lines of JSON, each with `kind`. |
| `--record FILE` | Runs as without it, and writes all that the rules go by into `FILE`, for `cotl try --events` to play ([Recording](#recording)). Not with `--dry-run`. |
| `--dry-run` | Works every run out and uses no action, as `cotl run --dry-run` does. Each call and each answer is printed on the standard output. An `--assume NAME=VALUE` says what an action or a fact of the place or of the source gives, as with `cotl run`. |

- A program after `--` needs `--lines` or `--pack`, and each of the two needs a program. Otherwise nothing is done, and the status is 2. The first line of a file may say either in place of the option, and the file of a place in place of `--place`, as [The files](#the-files) have it.
- With no `--`, the host serves its own events alone: those of the clock, and [files that change](#files-that-change). Where no rule of the files names one of them either, nothing could set a rule off: nothing is done, and the status is 2.
- An option stands before the files or after them, and before `--`: what follows `--` is the source's.
- The program is started as an element of a command of [`proc.run`](standard-packs.md#the-pack-proc) is: by its name, found on `PATH`, with each argument as it is.

With `--json`, each thing that the host says on the standard error is an object of JSON on one line:

| `kind` | Its fields | What it says |
|---|---|---|
| `finding` | Those of `cotl check --json` | An error of a file. The host does not start. |
| `host` | `message`, and `file` and `line` where it is of a rule | Something of the host itself: why it did not start, what it passed over or refused, what it could not write. |
| `rule` | `file`, `line`, `rule` | With `--trace`: a run of the rule begins. With `goes_on` as `true`, a run that waited goes on. |
| `call` | `file`, `line`, `call` | With `--trace`: a call, before it is done. |
| `run` | `file`, `line`, `event`, `ended`, `code`, `message`, `errors` | A run that ended as failed and a condition that failed, with `ended` as `failed`, and with `errors` where the step that failed kept those of its program. A run that waited and is let go, with `ended` as `let go` and no `code`. `event` is what the source calls the event, where it does. |

What a rule writes with `out.error`, and what a program that it starts writes on its standard error, is not the host's, and stays as it is written.

## The files

- Each file is read as every file of the language, at the place below. Where one has an error, each finding is written as `cotl check` writes it, nothing is started, and the status is 2.
- The order of the files is that of their names, whatever the order of the command line: the name of a file is the last part of its path, and of two files with one name the path as it was written decides. A file that is named twice is read once.
- A file may hold actions, functions and `let`s beside its rules, and may use other files, as a script does. The host starts no action by itself.
- A file may say its place in its first line, as every [file that says its place](files.md#a-file-that-says-its-place) does: `place serve`, or `place "FILE"` for the file of a place as `--place FILE` gives one, but with no limit in `limits` higher than that of `serve`, and after it `pack "FILE"` for the pack that the source gives or `lines NAME` for the name of its lines. The host takes from the lines of its files what the command line leaves out: where `hooks.cotl` begins with `place serve pack "hooks.json"`, the command `cotl serve hooks.cotl -- hooks-listener 127.0.0.1:8080` is whole.
- The files of one host are read at one place, so what the line of one file says holds for the others. A line `place serve` goes with `--place FILE`, and so does one that leads to the same file. In both cases the place is that of `--place`. A line that says otherwise than the command line or than the line of another of the files, that names `run` or a place that this host does not have, that names more than one source, or that names a file which cannot be taken as a place or as a pack, is `not_here` at that part of the line: the finding is written as `cotl check` writes it, nothing is started, and the status is 2. So it is with a line that names a source where no program stands after `--`, which the host says in a line of its own.

## The place

```json
{"place": "serve", "level": 2, "packs": ["clock", "env", "file", "files", "proc", "out", "script", "http"],
 "only": ["clock.*", "env", "env.names", "file.*", "proc.*", "out.*", "script.path", "script.dir", "script.here", "script.cwd", "script.tool", "script.os", "script.arch", "http.*"],
 "keeps": false, "units": 10000000, "calls": 10000, "parallel": 64,
 "limits": {"text": 67108864, "list": 1000000}}
```

- The packs are those of [`cotl run`](run.md#the-place), and `clock` with its two events. The standard input is not mounted, nor `script.fail`: a rule fails with `fail`.
- **Who raises `limits` mostly raises `units` with them.** Data that is gone through counts units: one for each element of a list, and one for each 64 bytes of a text or of bytes, those of the event that came among them. The 10,000,000 units of `serve` are enough to take in 640 MB of text, or to go once through a list of ten million elements. Where `limits.text` or `limits.list` is raised alone, a rule on larger data fails with `limit` once its units are used up.
- The time of day of `clock.at` is of the zone of the system. On a day whose clock passes over that time, the event comes at the time that the system puts in its place.
- A time is shown in the zone of the system as well: its fields, and its text, as `2026-12-02T09:00:00+08:00`. What is worked out, by an example and by `cotl try`, shows a time in UTC, so that it is the same on every machine.
- What a rule asks the clock for is looked at before anything is started: `clock.tick` a duration of more than nothing, and `clock.at` a time of day as `"08:30"`. Another value is an error of the file, and the status is 2. The first event of `clock.tick` comes one such duration after the host began.
- The pack of the source is mounted beside them: its events, its actions and those of its facts that are streams, and no other fact of it. A name of it that meets a name of the host's packs is an error, and nothing is started. A pack that the host gained after 0.1.0 gives way to it instead, as for [the packs of a script](run.md#packs-from-a-program).
- With `--lines NAME`, the pack of the source is one event of that name, with any fields, that is asked for nothing and takes no answer. The name is words of small letters, digits and `_`, each beginning with a letter, with dots between them.
- With `--state`, `keeps` is true.
- `script.path` and `script.dir` are of the file in which the rule stands, and `script.here` is the folder of the file in which it is written.
- The uses of an action of the file by a call with `parallel` are done by other threads of the host, which goes on with other events meanwhile: 64 at a time for all its runs together, and what is more waits for a thread. [The language: steps](steps.md) says how they are held to the limits of their run, and when they take turns in it. A host that records (`--record`), one that works its runs out (`--dry-run`) and the replay of a recording have all such uses in turns, so that they come to the same each time. Where a run is ended, its uses end first, each with its deferred steps, and then the deferred steps of the run are done; where the host gives deferred steps a time, those of the uses are within it.
- The numbers of this place, and the times that the host waits, are provisional.

## The source

- The host starts the source after the files are read, as `proc.start` starts a program: in a process group of its own, with a pipe to its standard input and one from its standard output. Its standard error is the host's.
- A plain source's standard input is closed.
- The host says of a line that it passes over, and of an event that it refuses, once in a minute for each kind of such a thing: a source that writes many of them does not fill the standard error.
- When the source's output ends, the host takes no more of its events. Each run that goes on has its turns until it ends or waits, and so has each run that waits its turn by the `mode` of its rule. Then the host ends: a run that waits for a time stays written down where the place keeps ([State](#state)), and is ended as stopped otherwise, with its deferred steps. Once every run that is left is being ended so, their deferred steps have the time that they have at a signal, and what still goes on then is not awaited.
- When the output of a source that speaks the protocol has ended, a call of it that a run waits for fails with `refused`, and so does each call that is made after. The output of such a source has ended as well once the program that the host started has ended and what it wrote is read, also where something that it left behind still holds the output. Its input stays open until the host ends: what the rules answer to its last events is written still.
- When the host ends, it closes the source's input, and after 5 s sends TERM to the source's process group, and KILL after 5 s more to what still runs. What the source has not read yet of what the host wrote is written first, for as long as the source reads, and until TERM is sent at the latest. What the source writes until then is read and let go, so that a source which writes on its way out is not held by a pipe that is full. A plain source has no input that could be closed: where a signal ends the host, it is sent TERM at once.

## A plain source

- A line is the bytes up to a line feed, without it and without a carriage return before it. The last line needs no line feed.
- A line that is a JSON object is the fields of the event. Any other line is the event `{line: TEXT}`.
- A line that is not UTF-8, or that is longer than a text of the place may be, is no event, and the host says so.

## The protocol

Each line is one JSON object in UTF-8 with a field `kind`, a text. A reader ignores a field that it does not know. A line of a kind that it does not know, and a line that is no such object, is passed over, and the host says so. `cotl run` speaks the same protocol with the [program of a pack](run.md#packs-from-a-program). `cotl serve` starts the program after `--` and passes over the `program` of a pack.

From the source:

| `kind` | Fields | Meaning |
|---|---|---|
| `hello` | `protocol`, `pack`, `version`, `bytes` | The first line. The number of the protocol that the source speaks, which is 0, and the name and the version of the pack that it gives. `"bytes": true` says that the source can write bytes behind a line and read them there. |
| `event` | `event`, `name`, `watches`, `fields`, `bytes` | An event came. `event` is a text or a whole number of the source's choosing, which the answer carries. `name` is the event's name. `watches` lists the watches that it is for; without it, it is for every watch of that name. `fields` is an object; without it, the event has none. |
| `cancel` | `event` | The answer to this event is not needed any more, as where the client that asked has gone. `event` is what the source called it. |
| `done` | `call`, `gives`, `bytes` | The call was done, and gives this value; without `gives`, `none`. |
| `failed` | `call`, `code`, `message`, `final` | The call failed: a code, a message, and whether the same call would fail again. |
| `element` | `stream`, `gives`, `bytes` | The next element of a stream. |
| `no_more` | `stream`, `code`, `message` | The stream has no more elements. With `code` it ends with that failure. |

From the host:

| `kind` | Fields | Meaning |
|---|---|---|
| `watches` | `watches`, `bytes`, `limits` | The first line after `hello`. Each watch has `watch`, its number, `name`, the event, and `asked`, what a rule asks the event for, where it asks. `"bytes": true` says the same of the host. `limits` says how long what the source writes may be, as is said below. |
| `answer` | `event`, `answer`, `with`, `busy`, `failed`, `late`, `refused`, `bytes` | What the rules answered to the event: the name of the answer and its arguments. Without `answer`, nothing was answered. The other fields say which rules gave no judgement ([Events and rules](#events-and-rules)). |
| `call` | `call`, `do`, `with`, `event`, `bytes` | A use of an action of the pack. `call` is a whole number of the host's choosing. `event` is the event that set off the run which makes the call, where one of this source did. |
| `open` | `stream`, `fact`, `with`, `event`, `bytes` | A rule begins to go through a fact of the pack that is a stream. `stream` is a whole number of the host's choosing, and `with` has the arguments. `event` is as in `call`. |
| `next` | `stream` | The next element is wanted. |
| `close` | `stream` | The stream is not needed any more. |

In an `event`, a `done`, an `element`, an `answer`, a `call` and an `open`, `bytes` is the lengths of the bytes that follow the line.

- The source must write `hello` first. The host waits 5 s for it. Where it does not come, where its protocol is not the host's own, 0, or where its pack or its version is not that of the pack's file, the host closes the source's input, sends TERM to its process group, and KILL after 5 s to what still runs, and ends with status 2.
- The host writes one watch for each event and asked value that the rules of its files name. A source should send an event with the watches that it is for, and need not send one that no watch is for. What an asked value means is the pack's: the source decides which watches an event is for.
- A value is written as JSON: `none` as `null`, a duration as its seconds, and a time as its text. JSON has no times, so where the pack says that something is one, with the `format` `date-time`, a text of RFC 3339 is read as that time: in the fields of an event and in what an action gives, and there in each member and each element that the pack describes. Any other text stays a text, also one there that says no time.
- JSON has no bytes either. Where a pack says that something is bytes, with the `contentEncoding` `base64`, a text in base64 is read as those bytes, and bytes are written as such a text. Where what comes there is no text in base64, it does not stay a text. If a call gave it, the call fails with `bad_input`. If a field of an event has it, the host refuses the event with a warning. Both name the field. The pack of a source cannot say that one place takes both a text and bytes, for the two are one text in JSON: it is refused when it is read.
- **Bytes without base64.** Where both sides agree, bytes follow the line of a message as they are. The source says `"bytes": true` in its `hello`, and the host in `watches`. Each may write such messages once it has read that of the other.
  - Such a message has `bytes`, the lengths of the pieces that follow, as `"bytes": [1024, 88]`. The first begins right behind the `\n` of the line. The pieces stand one behind another with nothing between them and nothing at the end, and the byte behind the last one begins the next line.
  - Where the pack says that something is bytes, `{"$at": N}` stands in place of the text in base64, for the piece N, counted from 0. A piece may be named more than once, and one that is not named is passed over. A text in base64 is taken as before, so a source chooses for each message. Anywhere else `{"$at": N}` is a record as any other.
  - A piece that is not there is taken as a text that is no base64: the call fails with `bad_input`, and the event is refused.
  - The pieces of a message are together no longer than a text of the place may be. Where they are, the host reads past them without keeping them, refuses the event or fails the call with `limit`, and goes on with the next message. It asks for memory by what has come, and not by the lengths that are written.
  - Where a source that said `bytes` writes a line of which the host cannot read how much follows, as one that is too long, is not UTF-8, is no JSON object or has a `bytes` that is no list of whole numbers from 0, nobody knows where the next line begins. The host says so, closes the source's input, and takes the source as ended.
  - The host's `watches` then has `"limits": {"text": N}` as well, the most bytes that a text of the place may have. A source keeps each line that it writes, and the pieces of one message together, within N. A host that says no `limits` is an older one. At `cotl serve` and `cotl run`, N is 67,108,864 unless `--place` says otherwise.
  - Once both agreed, the host writes all bytes so. A recording has them in base64.
- An event that holds more than a value of the place may, or which names no event of the pack, is refused, and the host says so. Where the host finds its `event` in the line, it answers the event with nothing, unless the name is that of an event which takes no answer. A line that is longer than a text of the place may be is not read at all: an event in it has no answer.
- A source that needs an answer no more may write `cancel`, or say nothing and pass the answer over when it comes. After a `cancel`, what is done for this answer alone is ended ([Events and rules](#events-and-rules)). Where the event is answered already, never came or was cancelled before, the host passes the line over and says nothing of it, since a cancel and an answer may cross. A host of cotl 0.1.1 or before does not know the line, says so and passes it over.
- The watches are numbered from 1, in the order in which the rules name them: that of the files and of the lines. Two rules ask an event for the same where the two values are equal.
- An event that names a watch which the host did not write, or a watch of another event, counts for its other watches, and the host says so. An event that takes an answer and says no `event` sets its rules off and cannot be answered, and the host says so. A line `event` whose `event` is neither a text nor a whole number is passed over.
- A time in a line of the host is written in UTC, whatever the zone of the system: a line is the same on every machine.
- Apart from bytes, of which more is said above, the host does not hold what the source says to the schemas of its pack: the fields of an event, and what a call gives. A value of another type than the pack says fails where a rule uses it: in a `when`, which then does not hold, or in a step.
- In `failed`, the code is `failed` where none is written, and the message is empty where none is. The failure is the one that a `fail` makes of such a record: without `final`, it is final where its code says so, and a record of which `fail` makes no failure, as one with the code `limit`, fails the call with `wrong_kind`.
- A `done` or a `failed` whose call no run waits for is passed over. The host says so where it never made that call.
- A `done` or a `failed` that holds more than a value may hold here fails its call with `limit`. One whose line is longer than a text may be, or is not UTF-8, fails the call whose number stands in the first 4,096 bytes of the line, with `limit` or `not_text`. Where these bytes do not say what the line is about, each call that a run waits for fails so.
- **Streams.** The pack of a source may have facts that are streams, and a rule goes through one with a `for`. For each `next` the host waits for one `element` or `no_more`, and asks for no other before. A source sends no element that was not asked for. Where the loop is left early, and where the run ends or is stopped, the host writes `close`, and it writes none for a stream that ended with `no_more`. What comes for a stream after its `close` is passed over without a word, since the two may cross on their way. An element that is not of the type that the pack says fails the stream with `bad_input`. When the output of the source has ended, each stream that a run goes through fails with `refused`, and so does each that is opened after. Any other fact of the pack is not mounted, as before.
- An `element` that was not asked for is passed over, and the host says so. A `no_more` that comes before the next element is asked for ends the stream where it is asked for. An `element` that holds more than a value may hold here, and one in a line that is lost, fails its stream as a `done` fails its call, and the host writes `close`.
- The host writes its lines without waiting for the source. What the source has not read yet waits in the host, up to what a text of the place may be. Where nothing waits, a line is taken with the bytes behind it, however long they are. Past that limit the host says so, closes the source's input and tells it nothing more: an answer that was to be written is lost, and a call of the source fails with `refused` from then on. A call whose line the input had not taken as a whole when it was closed, by the host or by the source, fails with `refused` as well. One that the input took is waited for.
- While the host ends at a signal it goes on reading the lines of the source, for what they say of calls: a deferred step may use an action of the source. An event that comes then is refused, and is answered with nothing where it takes an answer.

## Events and rules

- The host takes the events in the order in which their lines came, and looks at each when it comes: for each rule that names one of the event's watches, in the order of the files and of the lines, it works out the `when`, and sets the rule off by its `mode`.
- A `when` that fails does not hold. The host says so, once for each rule and each code of failure in a minute.
- An event of the clock is looked at as an event of a source is. One whose time passed while the host did not run does not come. One whose time passed while the machine slept, or while the host did a turn, comes once at the next look, however often its time passed. The time that the machine slept counts for a `wait`, a `held`, an `every` and a `within` as well. Once the source's output has ended, the clock sets nothing off either.
- With `restart`, of several events that come before the run that is being ended has ended, the last has the next run.
- A rule that names one event twice, with the same value asked, is set off by it once.
- **The answer** of an event that takes one is written when it is known: with `combine` a list, when a rule gave the answer that stands first in the list, or when every run that the event set off has ended; with `"first"`, when the first rule in the order of the files and the lines that answers has answered and every rule before it has ended; and at the event's `within` whatever came. An answer that comes after that is dropped.
- Of several rules that give the answer which is written, the first in the order of the files and the lines counts, among those that have given it by then. So with a list, a rule that gives the answer which stands first in it is not held back by a rule before it that takes longer.
- A run has answered when it has ended, with its deferred steps.
- A rule that is not set off because of its `mode`, and one that waits in a `queue` past the time of the event, has answered nothing. With `restart`, a run that is ended for the next event has answered nothing, and so has an event whose turn another event took.
- A run that an event set off goes on after the answer was written. Its steps are not ended by the event's time.
- **Rules that gave no judgement.** Where nothing was answered, it may be that no rule had anything against it, and it may be that a rule did not get to look. So that whoever asks can tell the two apart, the line of the answer has these fields as well, each left out where it is 0. They count only the rules that may answer: those with `=>` in the head, or with a `return` in their own steps whose value is not a written `none`. A `return` inside an action that the rule uses does not count. Each rule is in one of them at the most.
  - `busy`: the rules that began no run because of their `mode`. Among them are those in whose `queue` the event still waited, or for whose turn with `restart` it still waited, at its time or when the host ended, those where a later event took its turn with `restart`, and those whose run was ended by `restart`.
  - `failed`: the rules whose `when` failed, or whose run ended as failed. A rule whose answer is larger than a line may be counts here as well.
  - `late`: the rules whose run had begun and had not ended at the event's `within`, or when the host ended.
  - `refused`: `true` where the host handed the event to no rule at all, as where it is larger than it may be, or where the host is ending.

  They come with an answer too, as they stand when it is written. Where `combine` makes the answer known early, a rule whose run still goes on is not `late`, since what it gives would not change the answer. They are numbers alone, without a file or a line: a source may hand them to somebody else. A source that goes ahead where nothing is answered, as the hook of an agent whose rules only deny, should look at them: an empty answer that has one of them does not say that no rule was against it.
- **`cancel` ends what is done for the answer alone.** The host answers the event with nothing at once, without the fields above, so each event that takes an answer still has one line. Of the runs that the event set off, those of rules that may answer are ended as `mode restart` ends one: they wait for no call any more, do their deferred steps, and have ended as stopped. Where the event still waits in the `queue` of such a rule, or for its turn with `restart`, it is taken out. Every other rule goes on: a deployment or a message is not left half done because whoever asked has gone. A rule that is to do both is written as two on the same event. A run that was taken up from the state is not touched, since its event was that of a host before this one.

## Files that change

`file.changed` is an event of the host's own, as those of the clock are. It takes no source, and stands beside one as well.

```cotl
place serve

on file.changed "src/**/*.rs" mode restart {
  out.print f"{len(event.paths)} files changed"
  proc.run ["cargo", "test"]
}
```

- **What a rule asks for** is a pattern of paths, written and read as that of `file.glob`. It cannot be left out: without one, or with an empty one, the status is 2, as for `clock.tick` without a duration. It is looked at before anything is started: the folder that it names before its first `*` or `?` must be there, or the status is 2.
- **What counts as a change:** a file that fits is made, removed or renamed, or its size, its time of change or the file itself is not what the host saw last, as where an editor writes another file and renames it. A change of its mode alone and a reading of it do not count, and neither does what happens to a folder itself. A write that leaves both the size and the time of change as they were does not count. A link is what it leads to. Where what it leads to is not there yet, the link is looked at again when something changes in its own folder.
- **What is told late.** The system does not tell the host of a write through another name of the file that lies outside the pattern, nor that a folder on the way to what a link leads to was renamed. On macOS it does not tell of a write to a pipe, to a device, or to a file that the host may not read either. The host sees such a change when it next looks at the folder, as where another name in it changes.
- **`event.paths`** has the paths that changed, each once, written as `file.glob` gives them. A file among them may be gone. Each rule has those alone that fit its own pattern, and a rule that names the event several times has one event with the paths that fit any of them. `event.time` is the time at which it was set off, and that of the last of them where several were joined. Other programs choose the names. Where the pattern begins with `*`, a path may begin with `-`, which a program would take for an option: write `"./*.md"`, or `--` before the paths.
- **Changes that come together.** For one saving of an editor the system may tell of several changes. The host waits until 50 ms have passed without another, and sets off one event for all of them. Where the changes never stop, it does so once a second. After a look at the folders that took long, it waits four times as long, and 10 s at the most, before it looks again. On macOS, a change of any name in a watched folder counts as another there, since the system does not say which it was.
- **While a run of the rule goes on,** the paths that change are gathered, up to the 1,000,000 that a list may have, and set the rule off once when the run has ended. With `mode restart`, the new run has the paths of the one that it ended as well. So a rule whose last step is a `wait` takes the changes of that time together.
- **Nothing is made up for.** A change while the host did not run sets nothing off, and a file that is there when the host begins is no change.
- **How many.** A host watches 20,000 folders and files at the most, for all its patterns together. Where there are more at the start, or the system lets the host watch fewer, the status is 2, with the pattern. Where there come to be more later, the host says so once on its standard error, and goes on with those that it has.
- **Where a watched folder goes,** its files count as removed. The host says so on its standard error where it is the folder that the pattern names, and watches the folder again once it is back.
- **What a rule writes itself** sets the rule off again where it fits the pattern. A pattern leaves out what its rule makes: `src`, and not `target`. Where five runs of a rule were set off by the same paths, each by a change that came while the one before it went on, the host says so on its standard error, with the paths, once for each rule. A run that another event set off may stand between two of them.
- **A source that has an event of this name** keeps it, and the host watches no files then.
- In a recording and in a play it is as every event: the recording has the paths, and a play looks at no file.

`cotl run` does not have the event, since a script has no rules. A script that is to stay and act at a change or a time is a file of rules, run by `cotl serve FILE`.

## The run

- A run does its steps as a run of [`cotl run`](run.md#the-run-and-its-end) does: the same actions with the same failures, the same end of a program at its `within`, and the same end of what `proc.start` began.
- A program that a run began with `proc.start` without `stay` is ended when that run ends, as at the end of a script, and not when the host ends. With `stay` it is ended neither with the run nor with the host.
- A program that the host was to end and that the system keeps it from ending runs on, as [a program that the host cannot end](run.md#the-run-and-its-end) does: a `proc.stop` of it fails with `refused`, and the end of its run waits for it no longer than is said there. As soon as the host finds that such a program runs on, it says a line for it on its standard error, `cotl serve: NAME, process NUMBER runs on: the system does not let this host signal it`. The status of the host stays that of its own end, as it does where a run has failed: a host that stays has no run whose 0 would hide the program.
- A run that ends as failed, and a condition that failed, is one line on the standard error: `FILE:LINE: failed: CODE: MESSAGE`. With `--json` it is `{"kind": "run", "file": …, "line": …, "event": …, "ended": "failed", "code": …, "message": …, "by": …, "about": …}`, with `by` and `about` as [`cotl try`](cli.md#what-an-error-is-about) has them. Where the failure is that of a step with `errors="keep"` and there were errors, they are written before that line, as [`cotl run`](run.md#the-run-and-its-end) writes them. With `--json` they are the field `errors` of the object instead, at most their last 64 KiB, so that each line stays one of JSON.
- `out.print` and `out.write` write on the host's standard output, and `out.error` on its standard error. A program that a run starts has no standard input unless `input`, `from` or `input_open=true` gives it one.
- Where what reads the host's standard output has gone, the host ends as at a signal, and its status is 128 and the number of PIPE, as `cotl run` has it.
- A call of an action of the source waits for its `done` or `failed`. Where the run is ended before, the call is awaited no longer, and what the source says of it later is passed over.
- With `--dry-run`, a run is worked out as `cotl run --dry-run` works one out. Each call is printed on the standard output as a line of `--trace` is, and gives `none`, or what an `--assume` says for its action; a call of an action whose `gives` is `false` fails, as every use of one does. A fact is read as in a run, or is what an `--assume` says for it. No time is waited: a `wait` has passed, a `wait until` is at its limit, a `held` has held, and the steps of an `every` are done once. A call of an action of the source is printed as any other, and is not said to the source.
- With `--dry-run`, the answer to an event is printed on the standard output, as the line that a host which does its runs writes to the source. The source is told that nothing was answered, once the answer is known: it waits for nothing, and does what it does where no rule answers.

## State

- The folder of `--state` is made where it is not there, for the user alone. It holds a file `cotl-state` of one line, `cotl state 2`, which says the form of the folder, and which the host holds locked for as long as it runs. A folder of an earlier form, `cotl state 0` or `cotl state 1`, is read, and is written on in this one. One host uses a folder at a time: a second one that is given the same folder ends with status 2.
- A folder that holds other things and no `cotl-state` is none of a host's: nothing is written there, and the status is 2. An empty folder becomes a host's.
- For each file the host writes there its kept values and its runs that wait, as a [place that keeps](packs.md#places) does, within the [limit](limits.md) for one file. Beside `cotl-state` stands one file for each file of cotl of which something is kept, named by the SHA-256 of the path under which that file is known. Toward the limit, each kept value that was set counts as its name and the bytes of its JSON, and each run that waits as the bytes of its JSON.
- What is written is the host's own form, with a number for the form. It holds every value that a run can make, each as the kind that it is: a duration that was kept is a duration when it is read again. The runs that wait have a number of their own: where the host does not read their form, they are let go as those of a file that has changed, and the kept values stay. A host that does not read the form of a folder, or that of the kept values in one of its files, ends with status 2, and changes nothing there.
- What a run set of its kept values is in the folder before any run uses an action, before the host says an answer to its source, and before the host waits for anything. So the order of a `set` and a call in the text is their order for a host that is killed between the two: a rule that sets and then calls has kept by the time it calls, and one that calls and then sets has called by the time it keeps. And an answer is never ahead of what stands behind it: a source that has read an answer finds, with the host that is started next, what the rule had set when it gave that answer.
- Between two of those the host writes the folder once, for all that was set. It takes the lines that its source wrote a few at a time, 64 at most, does the turns that they set off, writes the folder, and then says the answers, in the order in which they were given. So a rule that sets and answers is written once for the events that came together, and a rule that uses an action after each `set` is written at each. How many lines are taken together is the host's own, and nothing may count on it. A host that is killed before that writing has lost what the rules set for those lines, and has answered none of them: for the source, these are events without an answer.
- A run is written down when it begins to wait for a time and for nothing else: in a `wait`, in a `wait until`, in the `held` or the `every` of its rule, and between two tries of a call with `retry` and `wait`. It is written once for each such wait: a `wait until` that looks again is not written anew.
- What is written of a run is: the rule by its line and column; each use of an action of a file that the run is inside, with the names of the text and their values, and what is open in it by the line and column of each step; and what the run has counted. A column counts the bytes of its line, from 1. With it stand the SHA-256 of the text of the rule's file and of each file that it uses, and the time of the system at which the wait ends.
- A run is written into the file of state of its rule's file, with the kept values of that file: what the run set there and where it waits are written as one. A run that would pass the limit fails with `limit` at the step where it would have waited.
- A run is not written down where it waits for more than a time: for a program, for an action, for a stream, or with uses side by side. Nor is a run that is being ended, nor one for which the host holds something that ends with the run: a program that the run started with `proc.start`, or a file that `file.temp` made. Such a run ends with its host. This host says of no call that it outlasts it ([Rules](rules.md)).
- A run that goes on after its wait is written down no longer, and the folder says so before anything is done for the run. A host that is killed after that has lost the run, and does none of its steps a second time. What a run only computed and set between two waits is written with the second wait, or not at all.
- Two files of the folder are not written as one. The files of the command line are written first, in their order, and then the files that they use. So a run is written before the kept values of a file that it uses: a host that is killed between the two has the run at its new wait, and has lost what an action of the used file set on the way there.
- When the host starts, it takes up the runs that are written for its files. A run whose file, or a file that it uses, has another hash, and a run that the host cannot make again from the text, is let go: none of its deferred steps is done, and the host says so on the standard error, with the line of the rule. A run that is taken up waits on. Its wait ends at the time that was written, also where the clock of the system is set meanwhile, and at once where that time has passed. A `wait until` and a `held` look at once at what they wait for, and then have what is left of their limit. With `--trace` the host says of each run that it takes up.
- A run that was taken up is a run of its rule for the `mode`. What it gives answers no event: the event that set it off was of the host before.
- When the host ends, at a signal or with its source, a run that is written down is not ended. It stays written, none of its deferred steps is done, and the next host takes it up. The events that waited their turn behind it by the `mode` of its rule are let go: a host takes up runs, and no events.
- A file of the folder is written as a whole beside the one that is there, made sure of on the disk, and then put in its place. The one that is there is whole whenever the host or the machine ends.
- Where the folder cannot be written, the host says so once, goes on with what it keeps in memory, and writes when it next can. What was written before stays there meanwhile. So where a host is killed then, the next one takes a run up where it was last written, and does the steps after that a second time.
- With `--dry-run`, the host reads the folder and writes nothing. It makes no folder, and one that is not there keeps nothing. It takes the folder from no host, so a host that runs may use it at the same time, and it takes up no run that waits there. What a run sets is there for the runs after it, until the host ends.

## The end and the status

| Status | When |
|---|---|
| 0 | The source's output ended and the source ended with status 0, or still ran after its 5 s and was ended by the host; or a signal asked the host to end, and it ended as below. |
| 1 | The source ended with another status, or by a signal that the host did not send. |
| 2 | Nothing was done: a file has an error, the command line does not fit, nothing could set a rule off, the source could not be started, or its `hello` was not as it must be. |
| 128 and the signal's number | A second signal ended the host before its runs and its source had ended. |

- At the signals INT, TERM and HUP the host takes no more events, ends each run as [`cotl run`](run.md#the-run-and-its-end) ends one at a signal, with the same time for the deferred steps, ends the source, and ends. A run that is written down where it waits is not ended: it stays so ([State](#state)). At a second signal it ends at once: the deferred steps that were left are not done, and the status is 128 and the number of that signal, as `cotl run` has it.
- How a run ended is no part of the status.

## The tool

- `cotl check`, `cotl effects` and `cotl try` with `--place serve` read at the place above. `--lines NAME` and `--pack FILE` add the pack of a source, as they do for `cotl serve`. A file whose first line says the same, as `place serve lines journal`, is read so without the options.
- `cotl describe place serve` prints the place and what it mounts, as it does for `run`.
- `cotl guide serve` prints the page of this host: a topic of the guide beside `language`, `run` and `moving`. `cotl guide` without a topic has it after the page of `run`. Each block of cotl of the page is one that `cotl check` accepts at this place, with the source that the block names, and the tests check each. What the page shows of `cotl try` is what the tool prints, and a test holds that as well.
- With `--lines NAME` and the file of a place, the three read at that place as `cotl serve --place FILE --lines NAME` does. With `--pack FILE` and the file of a place, [the page of the tool](cli.md#with-packs) says of which host the place is.
- The examples of a rule, the effects of a rule and `cotl try` with `--event JSON` are those of [the tool](cli.md): the JSON is the record `event`. `cotl try --events` plays a row of events by a clock of its own ([Events played by their times](cli.md#events-played-by-their-times)).
- The three read a file at the place as `--state` makes it, with `keeps`: whether a host is given a folder is a matter of its start, and none of the file.
- An example and `cotl try` are given a kept value under its name, as they are given a fact; one that is not given is what its `keep` says. `cotl try` prints each kept value that the run would set, as it then is: `keeps NAME = VALUE`, and with `--json` a line of the kind `keeps` with `name` and `value`. A kept value that the condition of the rule read stands among what the condition read, `read NAME = VALUE`, as a fact does.

## Recording

`cotl serve --record FILE …` runs as without it, and writes all that the rules go by into `FILE`, in the order in which it happened: the events, the facts that were read, what calls and streams gave, and the time. `FILE` is a file of `EVENTS`, which `cotl try --events FILE …` plays ([Events played by their times](cli.md#events-played-by-their-times)). With the same rules the play has each run and each call as it was. With rules that were changed it shows what they do in the same situation. A recording can also be cut down to a small example that is kept beside the rules, as a test of them.

```json
{"at": 0, "recording": 1, "cotl": "0.1.1", "start": "2026-12-29T19:04:10.25Z", "zone": 28800, "files": [{"role": "named", "path": "hall.cotl", "sha256": "…", "absolute": "…"}]}
{"at": 10.004102, "event": "motion", "fields": {"room": "hall"}}
{"at": 10.004102, "call": 1, "action": "proc.run", "with": {"command": ["light", "on"]}}
{"at": 20.118205, "event": "motion", "fields": {"room": "hall"}}
{"at": 20.118205, "given_up": 1}
{"at": 20.118205, "call": 2, "action": "proc.run", "with": {"command": ["light", "on"]}}
{"at": 35.204411, "ended": 2, "gives": {"exit_status": 0}}
{"at": 215.204639, "late": 0.000228}
{"at": 215.204639, "call": 3, "action": "proc.run", "with": {"command": ["light", "off"]}}
{"at": 230.31705, "ended": 3, "gives": {"exit_status": 0}}
{"at": 3600.5, "end": "with_defer"}
{"at": 3600.5, "over": "host"}
```

- **The first line** has `recording`, the number of the form, 1 for now; `cotl`, the version of the tool; `start` and `zone`, the time and the zone at the beginning; `files`, each file of rules, the files that they use, and those of the place and the packs, with the fields that [`cotl run --record`](run.md#a-recording-and-its-replay) has, and in `absolute` its whole name, which `script.path`, `script.dir` and `script.here` give in a play; and with `--state` also `kept`, which has for each file of rules the kept values at the beginning, `values`, and the runs that waited, `waiting`, in a form of the host's own.
- **The order.** A fact that is read anew while the host works something through, which is an event, the end of a call, an element of a stream or a time that has come, stands before the line of it. One that is read after a call was made stands behind the line of that `call`, and counts in a play as soon as the rules have made it. So the rules read in each place what they read then. Lines of one moment count in this order as well. Two things that come to the rules never have the same moment, but for one: what a call or a stream gives less than 1 ms after the rules asked for it stands directly behind it, with its moment, and a play gives it at once as well.
- **A fact** is written only where its value is another than the last time. One that the condition for an event or a step of a run read has `"told": false`, and one that a `wait until` or a `held` read when it looked again has not. A look that changed nothing is not written.
- **All calls** are in it, those that only print among them. `holds` beside `ended` says that the host held something for the run by then, so that a wait of it was not kept. `after` in a line says that the host told the rules of it when they had said only so many things since the line before, as where a print took 1 ms or more, or where a signal came while a run computed.
- **The time** is exact to the microsecond. Where the host came later than something was due, `late` says how much. A clock of the wall that was set is a line with `clock`. Where the rules need the zone of some time, and it is not what the lines so far say, a line has `zone` with `from`, so a change to summer time comes again too.
- **What recording changes in a run** is two things. Between two things that come to the rules, the same fact, with the same arguments, is read once, `clock.now` as well. And the clock of the wall goes on with the steady one, and is set anew once the two are more than 1 ms apart.
- **The file is written** as `cotl run --record` writes one: with the mode 0600; beside `FILE` first, and then renamed to it; the line of a call is with the system before the call begins, and all lines are before the host waits. Where the system takes no more, the recording ends there, the host says so on its standard error, and the rules go on.
- **It has at most 256 MiB.** The recording ends there, and the rules go on. The host does not drop the oldest lines instead: without the state at the beginning, the rest cannot be played as it was. For a long recording, start the host again from time to time with another `FILE`.
- **The last line** says why the recording ends:

  | The last line | Meaning |
  |---|---|
  | `"over": "host"` | The host has ended, and a line with `end` stands before. Where it did not wait for the deferred steps, there is one more, `"end": "at_once"` |
  | `"over": "limit"` | The recording has reached its bound, and the host went on |
  | Neither | The host was killed, the system took no more, or the host still runs |

  A play says at its end which it was. A call that was still waited for by then has a line with `call`, and none with `ended` or `given_up`.

**Playing a recording:**

- The rules, the place and the packs are given again as they were then. The kept values and the runs that waited come from the first line. Each value is taken as the host had it and is not held against the pack, since a real host does not do so either.
- **With the same rules,** which is the same version of the tool and the same hashes in `files`, each call has to be that of the next line with `call`, at the same moment. Where it is not, the play stops with `replay_differs` and the status 2: cotl has a defect, or someone changed the recording. Who cuts a recording down takes `files` out of the first line, and it is then played as below.
- **With rules that were changed,** with another version of the tool, or without `files`:

  | The rules | The play |
  |---|---|
  | make a call that the recording has, with the same action and arguments | It takes as long as it did, and gives what it gave. The one of the same moment is taken, or else the last one before it, or else the first one after it. One that was given up is waited for as long as it was, and gives `none`, with `(given up in the recording)` at the end of its line. One that had not ended is waited for until the play ends |
  | make a call that the recording has not | It goes by the lines with `action`, and without one it gives `none` at once. Its line ends with `(not in the recording)`, and the play goes on |
  | use `out.print`, `out.error`, `out.write` or `script.fail` | They are done as in any play, and not held against the recording |
  | read a fact that the recording has not | It is the empty value of its type, and a line says so the first time |
  | read a fact at a moment at which it was not read | It has the value that was read last before |
  | do not make a call that the recording has | The end says how many these are, and which was the first |

  Unlike [`cotl run --replay`](run.md#a-recording-and-its-replay), a play does not stop at the first difference. In a script each step stands on what came before it. Rules and their runs are apart from one another, and after a difference in one the rest still tells something.
- With `--json` the line of a call has `recorded`: the moment of the call in the recording that was taken, or `null`.
