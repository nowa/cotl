---
title: cotl serve, a host for rules
rfc: 19
status: accepted
created: 2026-12-02
affects:
  - architecture/cotl.md
---

## Summary

`cotl serve` stays, takes events, and sets off the rules of files of cotl. It is the host of the rules of [RFC 0017](0017-a-language-for-rules-and-steps.md) on a person's own machine, as `cotl run` of [RFC 0018](0018-cotl-run-a-host-for-everyday-scripts.md) is the host of its scripts, and it adds nothing to the language. Its events are the clock's and those of one program that it starts, the source. A source that knows nothing of cotl writes lines, and each line is an event. A source that gives a pack speaks a protocol of JSON lines: it says what happened, takes the answer that the rules gave, and does the actions of its pack. So what listens to a network or reads a queue is a program away, and the host listens on no port. A rule is as RFC 0017 has it, with `when`, `held`, `every`, `mode`, and an answer by `=>` or `return`; its steps use the packs of `cotl run`, at a place of level 2 with limits of work, so every run ends, and a run that fails ends nothing but itself. With a folder for its state the host keeps the kept values and the runs that wait. Since the files are cotl, all of them are read before the source is started, a tool lists what each rule may start and write, an example of a rule is worked out when its file is read, and a rule is tried with an event that is written. Version 0 has one source and no listener of its own, and runs on Linux and macOS.

## Motivation

RFC 0017 specifies rules, and no host runs them yet. The tool reads a rule, works out its examples, lists its effects, and tries it with an event that is written. What sets a rule off when something happens is a host, and there is none. The runner of cotty, which RFC 0017 plans, is for cotty's own events and comes after cotty's first version. What follows is why rules want a host that is not cotty's, and why that host listens to nothing itself.

- **People write programs that stay.** Of 300 public shell scripts around Hyprland, 7.3% listen to its events and stay. Of 5,719 automations of Home Assistant, 15.8% have a state that must hold for a time, 13.0% say what happens when the automation is set off while it runs, and 35.8% use a value that the program keeps for them ([What automation in other fields needs of a language](https://nowa.im/cotty/research/experiments/2026-11-what-automation-in-other-fields-needs/)).
- **What stays is mostly a loop around something that waits.** Of 119 public Python scripts that parse arguments and start programs, 37 have a `while`: in 15 every such loop only waits or tries again, and in 10 more it waits or reads what comes ([Everyday scripts written in cotl](https://nowa.im/cotty/evidence/2026-11-everyday-scripts-written-in-cotl/)).
- **A script can stay, and then has none of what a rule has.** In `cotl run` a script takes the lines of a program with a `for` over a stream. It then does one line at a time, a step that fails with no `else` ends the script, no limit of work holds for a turn, and what happens when a line comes while the last is not done is written by hand each time.
- **A listener is another kind of program.** To ask over a network is what the pack `http` of RFC 0018 does, and to be asked is other work: a program that faces a network holds every connection to limits of size and of time. Programs that do so exist, and each already has a way to hand what it took to another program.
- **If nothing is done,** a rule of cotl runs only inside cotty, and a service on a person's machine is a script in a general language around the same few forms: wait for an event, test it, start programs, and not twice at once.

## Goals and non-goals

Goals:

1. The rules of RFC 0017 run on a person's machine with nothing but the tool: `when`, `held`, `every`, `mode`, answers and their joining, kept values, and runs that wait.
2. Any program can be a source. One that writes lines is a source as it is. One that takes answers speaks a protocol that fits on a page, and is written in a few dozen lines of any language that reads JSON.
3. A service stays there. Every run ends by its form and its limits, a run that fails ends no other, and a rule that is set off while it runs does what its `mode` says.
4. What RFC 0017 says of a file before anything runs holds here: no source is started for a file with an error, and the checker, the list of effects, the examples and the trying of a rule start no source.
5. An error falls shut. An event that takes an answer gets one line of answer whatever happened, and a rule that failed has answered nothing.
6. The time from the line of an event to the line of its answer is held against the same rule written for other programs that filter lines, in a kept run. The budget is set with that run: for an event that comes alone, what the host takes over the floor of the measurement is no more than what the best of those programs takes in the same turns. [From an event to its answer](https://nowa.im/cotty/evidence/2026-12-from-an-event-to-its-answer/) is the run. The budget is not met, and by the decision of open question 17 nothing is changed for it: on four cores of one speed the host took 13.7 to 15.6 µs over the floor where jq took 11.5 to 15.1 µs, behind it by 0.1 to 3.5 µs in each of six rounds, and ahead of Ruby, Python and Node in each.

Non-goals:

- **A listener.** HTTP, TLS, a WebSocket, a queue: each is a source, and none is part of the host. A source for HTTP comes with cotl and is a program of its own ([The source for HTTP](#the-source-for-http)).
- **Several sources.** Version 0 starts one program.
- **Facts of a source.** Version 0 mounts the events and the actions of a source's pack, and those of its facts that are streams. Any other fact of it is not mounted.
- **Runs on many cores.** The runs of rules take turns on one thread. What computes much is an action that a rule uses with `parallel`, and those uses are done on other threads ([The place](#the-place)).
- **Reading a changed file again.** The host is started again; with a folder for its state, what it kept is there.
- **Starting the host with the machine,** and starting it again after a fault. That is the work of systemd or launchd.
- **cotty's runner.** It stays as RFC 0017 has it, and does not become this host with cotty as the source: it is a host of its own, built on the crate of this one ([Open questions](#open-questions), the ninth).

## Prior art

- **CGI.** A web server starts a program for each request, gives it the request in variables of the environment and the body on its standard input, and takes the response from its standard output ([RFC 3875](https://www.rfc-editor.org/rfc/rfc3875)). Nothing stays between two requests.
- **inetd, and systemd after it,** listen for a program: with `Accept=yes` in a socket unit, "a service instance is spawned for each incoming connection and only the connection socket is passed to it" (systemd.socket(5), systemd 262).
- **webhook** makes HTTP endpoints from a file of hooks. A hook has an `id`, a command to execute and a `trigger-rule` that the request must meet, and data of the request reaches the command as arguments or as variables of the environment ([its README](https://github.com/adnanh/webhook)).
- **websocketd** starts a program for each WebSocket connection: a message from the client is a line on the program's standard input, and a line that the program prints is a message ([its README](https://github.com/joewalnes/websocketd)).
- **The runtime API of AWS Lambda** has the program ask for its next event: it gets the event from `/runtime/invocation/next`, where a header says the time by which it must be done, and posts what it gives to `/runtime/invocation/ID/response` ([its documentation](https://docs.aws.amazon.com/lambda/latest/dg/runtimes-api.html)).
- **Programs say what happens as lines.** `journalctl -o json` "formats entries as JSON objects, separated by newline characters" (journalctl(1), systemd 262), and `inotifywait -m` prints a line for each change in a folder, in a form that an option sets.
- **Home Assistant** gives an automation a `mode` for when it is set off while it runs, which RFC 0017 took for its rules.

## Proposal

### A source is a program

```sh
cotl serve journal.cotl --lines journal -- journalctl -f -o json
```

```text
# Shows an error of the journal on the desktop. Twenty may wait, and what comes
# past that is passed over.
on journal mode queue 20 when event.PRIORITY in ["0", "1", "2", "3"] {
  proc.run ["notify-send", "--", event.SYSLOG_IDENTIFIER ?? "journal", event.MESSAGE]
}

# Says each hour that the host is there.
on clock.tick 1h {
  out.print f"{clock.now}: watching the journal"
}
```

- The host reads the files, and then starts the program that stands after `--`. That program is the source. It ends with the host.
- With `--lines NAME`, each line that the source writes is an event of that name. A line that is a JSON object is the event's fields, and any other line is the field `line`.
- The clock's events are the host's own. With no source, the host serves the clock and the [files that change](#files-that-change).
- The steps are those of a script of `cotl run`: the same packs, with the same failures.

### A source that takes answers

A program that wants an answer gives a pack: a file of JSON in the format of RFC 0017, with its events, what each is asked for, the answers it takes, and its actions.

```sh
cotl serve hooks.cotl --pack hooks.json -- hooks-listener 127.0.0.1:8080
```

```text
# A request is let in when it carries the token of this machine. A request without the
# header fails the condition, and a condition that fails does not hold.
fn signed(request) = env("HOOK_TOKEN") != none and request.headers["x-hook-token"] == env("HOOK_TOKEN")

on http.get "/health" => respond(200, text="ok")

# Puts the site of this folder in place. One at a time, and three may wait.
on http.post "/hooks/deploy" mode queue 3 when signed(event) {
  if event.json.ref != "refs/heads/main" {
    return respond(202, text="not the main branch")
  }
  proc.run ["git", "pull", "--ff-only"] within=30s
  proc.run ["systemctl", "--user", "restart", "site"] within=15s
  return respond(200, text="in place")
}
```

The host and the source speak in lines of JSON. The host says which events the rules name, the source says each that came, and the host says what the rules answered:

```text
source  {"kind": "hello", "protocol": 0, "pack": "hooks", "version": 1}
host    {"kind": "watches", "watches": [{"watch": 1, "name": "http.get", "asked": "/health"}, {"watch": 2, "name": "http.post", "asked": "/hooks/deploy"}]}
source  {"kind": "event", "event": 7, "name": "http.get", "watches": [1], "fields": {"path": "/health", "headers": {}}}
host    {"kind": "answer", "event": 7, "answer": "respond", "with": {"status": 200, "text": "ok"}}
source  {"kind": "event", "event": 8, "name": "http.post", "watches": [2], "fields": {"path": "/hooks/deploy", "headers": {}, "json": {"ref": "refs/heads/main"}}}
host    {"kind": "answer", "event": 8, "failed": 1}
```

- The second request carries no token. Its rule is not set off, nothing is answered, and the line says so. What the source does then is its own: this one would answer 404.
- `hooks-listener` is a program made up to show [the protocol](#the-protocol). To take requests of HTTP there is [`cotl-http-server`](#the-source-for-http).

### Every run ends, and none ends another

- The place is of level 2: no `while`, no action that reaches itself. A run has the `units` and the `calls` of the place, and a step that waits for a program has its `within`.
- A run that fails is told on the standard error, with its file, its line and its failure. The host goes on.
- `mode` is of RFC 0017: `single`, `restart`, `queue N`, `parallel N`. Without it, an event that comes while the rule's run goes on sets off nothing.
- The runs take turns at their steps, as the uses of `concurrent` do in a script. What they wait for goes on side by side.
- A service that needs a `while`, or an action that reaches itself, asks for it: `--place FILE`, with a place of level 3.

### No answer is no

Two rules of RFC 0017 decide how a service is written that lets something through.

- **Several rules of one event are each set off.** `combine` says whose answer counts. It holds no rule back, so a rule that refuses does not stop the steps of another.
- **A condition that fails does not hold.** A rule that refuses when a header is wrong is not set off when the header is missing, since reading it fails.

So a rule that refuses can let through, and a rule that lets through cannot: when its condition fails, nothing is done and nothing is answered. A service is written with rules of the second kind, each with what it needs in its own `when`, as `signed(event)` above. A pack for such a source says that no answer is a refusal, and its program holds to it.

Some sources go ahead where nothing is answered, as the hook of an agent does whose rules only deny. Such a source should look at `busy`, `failed`, `late` and `refused`. An empty answer that has one of them does not say that no rule was against it.

### State that stays

- With `--state FOLDER`, the place keeps: a file may have `keep`, and a run that waits in `wait`, `wait until`, `held` or `every` goes on when the host is started again, as RFC 0017 says of a place that keeps.
- Without it, a `keep` in a file is an error when the file is read, and a run that waits ends with the host. The host then says that `--state` makes the place keep. The file of a place that says `keeps` needs the folder as well.
- A run that waits goes on from its wait whichever way the host before ended: killed, ended by a signal, or ended with its source. At a signal a run that is written down is not ended, and its deferred steps are still ahead of it for the next host. A run that was in the middle of its steps when the host was killed is lost, as RFC 0017 says, and nothing of it is done a second time.
- Until it is set, a kept value is what its `keep` says, as the file has it now. Once it is set it stays so, also for the host that is started next, for as long as the file has a `keep` of its name. What was kept under a name that no `keep` of the file has any more is let go when the host starts.
- A kept value is of its file, and a file is known by its path, with the links of that path followed. A file that several files use has its kept values once, for all of them.

### Known before it starts

- `cotl check --place serve` reads the files as the host does, and works out the examples of each rule.
- `cotl effects` lists, for each rule, what it may start, write and read.
- `cotl try FILE:LINE --event JSON` works the rule of a line out with an event that is written, and does nothing.
- `cotl serve --dry-run` takes the events of a source and does nothing: each call that a rule would make is printed, and so is each answer.

### What this host leaves out

Whatever listens is a program: a web server with a small program behind it, `socat`, a client of a queue. So TLS, the limits of a connection and the sign-in of a network are where they are already written, and the host's own code reads lines from a pipe.

## Specification

The key words must, should and may are used as in [RFC 2119](https://www.rfc-editor.org/rfc/rfc2119).

### Stability and version

- The shape of the host is decided, and so is each of the [Open questions](#open-questions). Steps 1 to 4 of [Implementation](#implementation) are built as this text has them: the rules in the language's crate, the host with a plain source, the clock, `mode` and its end, the protocol with a source that gives a pack, and the state with `--state`, which is the kept values and the runs that wait. Of step 5, `--dry-run`, `--json`, the fuzz target and the page of the guide are built, and the first of the two kept runs is done.
- The protocol has the number 0. A source says the number that it speaks in its first line, and the host takes a source of its own number alone.
- The numbers of the place, and the times that the host waits, are provisional.

### Quick start

```sh
cotl check --place serve --lines journal journal.cotl
cotl serve journal.cotl --lines journal -- journalctl -f -o json
cotl serve --trace cron.cotl
cotl try hooks.cotl:8 --place serve --pack hooks.json --event '{"headers": {"x-hook-token": "t"}, "json": {"ref": "refs/heads/main"}}' --assume env='"t"'
```

### Terms and invariants

| Term | Meaning |
|---|---|
| Source | The program that the host starts. Its lines are events. |
| Plain source | A source that speaks no protocol: each of its lines is an event of one name. |
| Watch | One event that the rules name, with what it is asked for. The host numbers its watches. |
| Turn | The steps of one run up to the next thing that it waits for. |

Invariants, beside those of RFC 0017:

1. The host hands no text to a shell, as in RFC 0018.
2. Where a file has an error, no source is started and no rule is set off.
3. A run that fails ends no other run, and does not end the host.
4. The host does one turn at a time. A `set` of a kept value is whole before another run goes on.
5. For each event of a source that takes an answer and says its `event`, the host writes one line `answer`, for as long as the source reads what it is told: also when no rule answered, when the time of the event was over, and when the event was refused, unless its line was longer than a text of the place may be. A host that a second signal ends at once writes no more.
6. When the host has ended, however it ended while it ran, its source has ended, and so has every program that a run started with `proc.start` without `stay`, but for a program that the system kept the host from ending, which the host has named on its standard error.
7. `cotl check`, `cotl effects`, `cotl try` and `cotl serve --dry-run` use no action, and the first three start no source.
8. With `--state`, no run uses an action and the host says no answer while something that a run set before it, or a run that was written down before it, is not in the folder, unless the folder cannot be written, which the host says.

### Format and semantics

#### The command line

`cotl serve [--trace] [--json] [--record FILE | --dry-run [--assume NAME=VALUE …]] [--place FILE] [--state FOLDER] [--lines NAME | --pack FILE] FILE … [-- PROGRAM [ARGUMENT …]]`

| Option | Does |
|---|---|
| `--lines NAME` | Takes the source as a plain source, whose lines are events of this name. |
| `--pack FILE` | Takes the source as one that speaks the protocol and gives the pack of this file. |
| `--state FOLDER` | Makes the place keep, with what it keeps in this folder. |
| `--place FILE` | Takes the place from a file, with the packs of this host. It may have less than the place `serve`, and more in three things alone: its level may be 3; its `units` and `calls` may be any number, and at level 3 it may leave them out; and the numbers of its `limits` may be higher, as [RFC 0018](0018-cotl-run-a-host-for-everyday-scripts.md#the-place) has it. The first line of a file of rules may name the file in place of the option, and then its `limits` are no higher than those of `serve`. |
| `--trace` | Prints each call on the standard error before it is done, as `cotl run --trace` does, and each rule when a run of it begins: `FILE:LINE:` and its head. |
| `--json` | Writes what the host says on the standard error as lines of JSON, each with `kind`. |
| `--record FILE` | Runs as without it, and writes all that the rules go by into `FILE`, for `cotl try --events` to play ([Recording](#recording)). Not with `--dry-run`. |
| `--dry-run` | Works every run out and uses no action, as `cotl run --dry-run` does. Each call and each answer is printed on the standard output. An `--assume NAME=VALUE` says what an action or a fact of the place or of the source gives, as with `cotl run`. |

- A program after `--` needs `--lines` or `--pack`, and each of the two needs a program. Otherwise nothing is done, and the status is 2. The first line of a file may say either in place of the option, and the file of a place in place of `--place`, as [The files](#the-files) have it.
- With no `--`, the host serves its own events alone: those of the clock, and [files that change](#files-that-change). Where no rule of the files names one of them either, nothing could set a rule off: nothing is done, and the status is 2.
- An option stands before the files or after them, and before `--`: what follows `--` is the source's.
- The program is started as an element of a command of RFC 0018 is: by its name, found on `PATH`, with each argument as it is.

With `--json`, each thing that the host says on the standard error is an object of JSON on one line:

| `kind` | Its fields | What it says |
|---|---|---|
| `finding` | Those of `cotl check --json` | An error of a file. The host does not start. |
| `host` | `message`, and `file` and `line` where it is of a rule | Something of the host itself: why it did not start, what it passed over or refused, what it could not write. |
| `rule` | `file`, `line`, `rule` | With `--trace`: a run of the rule begins. With `goes_on` as `true`, a run that waited goes on. |
| `call` | `file`, `line`, `call` | With `--trace`: a call, before it is done. |
| `run` | `file`, `line`, `event`, `ended`, `code`, `message`, `errors` | A run that ended as failed and a condition that failed, with `ended` as `failed`, and with `errors` where the step that failed kept those of its program. A run that waited and is let go, with `ended` as `let go` and no `code`. `event` is what the source calls the event, where it does. |

What a rule writes with `out.error`, and what a program that it starts writes on its standard error, is not the host's, and stays as it is written.

#### The files

- Each file is read as RFC 0017 says, at the place below. Where one has an error, each finding is written as `cotl check` writes it, nothing is started, and the status is 2.
- The order of the files is that of their names, as in RFC 0017, whatever the order of the command line: the name of a file is the last part of its path, and of two files with one name the path as it was written decides. A file that is named twice is read once.
- A file may hold actions, functions and `let`s beside its rules, and may use other files, as a script does. The host starts no action by itself.
- A file may say its place in its first line, as RFC 0017 has it for [a file that says its place](0017-a-language-for-rules-and-steps.md#the-language-a-file-that-says-its-place): `place serve`, or `place "FILE"` for the file of a place as `--place FILE` gives one, but with no limit in `limits` higher than that of `serve`, and after it `pack "FILE"` for the pack that the source gives or `lines NAME` for the name of its lines. The host takes from the lines of its files what the command line leaves out: where `hooks.cotl` begins with `place serve pack "hooks.json"`, the command `cotl serve hooks.cotl -- hooks-listener 127.0.0.1:8080` is whole.
- The files of one host are read at one place, so what the line of one file says holds for the others. A line `place serve` goes with `--place FILE`, and so does one that leads to the same file. In both cases the place is that of `--place`. A line that says otherwise than the command line or than the line of another of the files, that names `run` or a place that this host does not have, that names more than one source, or that names a file which cannot be taken as a place or as a pack, is `not_here` at that part of the line: the finding is written as `cotl check` writes it, nothing is started, and the status is 2. So it is with a line that names a source where no program stands after `--`, which the host says in a line of its own.

#### The place

```json
{"place": "serve", "level": 2, "packs": ["clock", "env", "file", "files", "proc", "out", "script", "http"],
 "only": ["clock.*", "env", "env.names", "file.*", "proc.*", "out.*", "script.path", "script.dir", "script.here", "script.cwd", "script.tool", "script.os", "script.arch", "http.*"],
 "keeps": false, "units": 10000000, "calls": 10000, "parallel": 64,
 "limits": {"text": 67108864, "list": 1000000}}
```

- The packs are those of RFC 0018, and `clock` with its two events. The standard input is not mounted, nor `script.fail`: a rule fails with `fail`.
- **Who raises `limits` mostly raises `units` with them.** Data that is gone through counts units: one for each element of a list, and one for each 64 bytes of a text or of bytes, those of the event that came among them. The 10,000,000 units of `serve` are enough to take in 640 MB of text, or to go once through a list of ten million elements. Where `limits.text` or `limits.list` is raised alone, a rule on larger data fails with `limit` once its units are used up.
- The time of day of `clock.at` is of the zone of the system. On a day whose clock passes over that time, the event comes at the time that the system puts in its place.
- A time is shown in the zone of the system as well: its fields, and its text, as `2026-12-02T09:00:00+08:00`. What is worked out, by an example and by `cotl try`, shows a time in UTC, so that it is the same on every machine.
- What a rule asks the clock for is looked at before anything is started: `clock.tick` a duration of more than nothing, and `clock.at` a time of day as `"08:30"`. Another value is an error of the file, and the status is 2. The first event of `clock.tick` comes one such duration after the host began.
- The pack of the source is mounted beside them: its events, its actions and those of its facts that are streams, and no other fact of it. A name of it that meets a name of the host's packs is an error, and nothing is started. A pack that the host gained after 0.1.0 gives way to it instead, as [RFC 0018](0018-cotl-run-a-host-for-everyday-scripts.md#packs-from-a-program) has it.
- With `--lines NAME`, the pack of the source is one event of that name, with any fields, that is asked for nothing and takes no answer. The name is words of small letters, digits and `_`, each beginning with a letter, with dots between them.
- With `--state`, `keeps` is true.
- `script.path` and `script.dir` are of the file in which the rule stands, and `script.here` is the folder of the file in which it is written.
- The uses of an action of the file by a call with `parallel` are done by other threads of the host, which goes on with other events meanwhile: 64 at a time for all its runs together, and what is more waits for a thread. RFC 0017 says how they are held to the limits of their run, and when they take turns in it. A host that records (`--record`), one that works its runs out (`--dry-run`) and the replay of a recording have all such uses in turns, so that they come to the same each time. Where a run is ended, its uses end first, each with its deferred steps, and then the deferred steps of the run are done; where the host gives deferred steps a time, those of the uses are within it.

#### The source

- The host starts the source after the files are read, as `proc.start` starts a program: in a process group of its own, with a pipe to its standard input and one from its standard output. Its standard error is the host's.
- A plain source's standard input is closed.
- The host says of a line that it passes over, and of an event that it refuses, once in a minute for each kind of such a thing: a source that writes many of them does not fill the standard error.
- When the source's output ends, the host takes no more of its events. Each run that goes on has its turns until it ends or waits, and so has each run that waits its turn by the `mode` of its rule. Then the host ends: a run that waits for a time stays written down where the place keeps ([State](#state)), and is ended as stopped otherwise, with its deferred steps. Once every run that is left is being ended so, their deferred steps have the time that they have at a signal, and what still goes on then is not awaited.
- When the output of a source that speaks the protocol has ended, a call of it that a run waits for fails with `refused`, and so does each call that is made after. The output of such a source has ended as well once the program that the host started has ended and what it wrote is read, also where something that it left behind still holds the output. Its input stays open until the host ends: what the rules answer to its last events is written still.
- When the host ends, it closes the source's input, and after 5 s sends TERM to the source's process group, and KILL after 5 s more to what still runs. What the source has not read yet of what the host wrote is written first, for as long as the source reads, and until TERM is sent at the latest. What the source writes until then is read and let go, so that a source which writes on its way out is not held by a pipe that is full. A plain source has no input that could be closed: where a signal ends the host, it is sent TERM at once.

#### A plain source

- A line is the bytes up to a line feed, without it and without a carriage return before it. The last line needs no line feed.
- A line that is a JSON object is the fields of the event. Any other line is the event `{line: TEXT}`.
- A line that is not UTF-8, or that is longer than a text of the place may be, is no event, and the host says so.

#### The protocol

Each line is one JSON object in UTF-8 with a field `kind`, a text. A reader ignores a field that it does not know. A line of a kind that it does not know, and a line that is no such object, is passed over, and the host says so. `cotl run` speaks the same protocol with the program of a pack ([RFC 0018](0018-cotl-run-a-host-for-everyday-scripts.md#packs-from-a-program)). This host starts the program after `--` and passes over the `program` of a pack.

From the source:

| `kind` | Fields | Meaning |
|---|---|---|
| `hello` | `protocol`, `pack`, `version`, `bytes` | The first line. The number of the protocol, and the name and the version of the pack that the source gives. `"bytes": true` says that the source can write bytes behind a line and read them there. |
| `event` | `event`, `name`, `watches`, `fields`, `bytes` | An event came. `event` is a text or a whole number of the source's choosing, which the answer carries. `name` is the event's name. `watches` lists the watches that it is for; without it, it is for every watch of that name. `fields` is an object; without it, the event has none. |
| `cancel` | `event` | The answer to this event is not needed any more, as where the client that asked has gone. `event` is what the source called it. |
| `done` | `call`, `gives`, `bytes` | The call was done, and gives this value; without `gives`, `none`. |
| `failed` | `call`, `code`, `message`, `final` | The call failed, as a failure of RFC 0017: a code, a message, and whether the same call would fail again. |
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

- The source must write `hello` first. The host waits 5 s for it. Where it does not come, or where its protocol, its pack or its version is not that of the pack's file, the host closes the source's input, sends TERM to its process group, and KILL after 5 s to what still runs, and ends with status 2.
- The host writes one watch for each event and asked value that the rules of its files name. A source should send an event with the watches that it is for, and need not send one that no watch is for. What an asked value means is the pack's: the source decides which watches an event is for.
- A value is written as JSON: `none` as `null`, a duration as its seconds, and a time as its text. JSON has no times, so where the pack says that something is one, with the `format` `date-time`, a text of RFC 3339 is read as that time: in the fields of an event and in what an action gives, and there in each member and each element that the pack describes. Any other text stays a text, also one there that says no time.
- Where a pack says that something is bytes, with `contentEncoding` `base64`, a text in base64 is read as those bytes, and bytes are written as such a text, as RFC 0017 has it. Where what comes there is no text in base64, it does not stay a text. If a call gave it, the call fails with `bad_input`. If a field of an event has it, the host refuses the event with a warning, as it does with a name that the pack does not have. Both name the field. The limit of bytes is of their length once they are read. The protocol stays as it is: with a pack that says nothing of the kind, what is read and written is what it was.
- **Bytes without base64.** Where both sides agree, bytes follow the line of a message as they are. The source says `"bytes": true` in its `hello`, and the host in `watches`. Each may write such messages once it has read that of the other.
  - Such a message has `bytes`, the lengths of the pieces that follow, as `"bytes": [1024, 88]`. The first begins right behind the `\n` of the line. The pieces stand one behind another with nothing between them and nothing at the end, and the byte behind the last one begins the next line.
  - Where the pack says that something is bytes, `{"$at": N}` stands in place of the text in base64, for the piece N, counted from 0. A piece may be named more than once, and one that is not named is passed over. A text in base64 is taken as before, so a source chooses for each message. Anywhere else `{"$at": N}` is a record as any other.
  - A piece that is not there is taken as a text that is no base64: the call fails with `bad_input`, and the event is refused.
  - The pieces of a message are together no longer than a text of the place may be. Where they are, the host reads past them without keeping them, refuses the event or fails the call with `limit`, and goes on with the next message. It asks for memory by what has come, and not by the lengths that are written.
  - Where a source that said `bytes` writes a line of which the host cannot read how much follows, as one that is too long, is not UTF-8, is no JSON object or has a `bytes` that is no list of whole numbers from 0, nobody knows where the next line begins. The host says so, closes the source's input, and takes the source as ended.
  - The host's `watches` then has `"limits": {"text": N}` as well, the most bytes that a text of the place may have. A source keeps each line that it writes, and the pieces of one message together, within N. A host that says no `limits` is an older one. At `cotl serve` and `cotl run`, N is 67,108,864 unless `--place` says otherwise.
  - Once both agreed, the host writes all bytes so. A recording has them in base64.
- A pack of a program cannot say that one place takes both a text and bytes, for the two are one text in JSON. It is refused when it is read, and the message says to have a parameter for each. That is so for the pack of a source as well. A pack of the host itself has no JSON between, and may.
- An event that holds more than a value of the place may, or which names no event of the pack, is refused, and the host says so. Where the host finds its `event` in the line, it answers the event with nothing, unless the name is that of an event which takes no answer. A line that is longer than a text of the place may be is not read at all: an event in it has no answer.
- A source that needs an answer no more may write `cancel`, or say nothing and pass the answer over when it comes. After a `cancel`, what is done for this answer alone is ended ([Events and rules](#events-and-rules)). Where the event is answered already, never came or was cancelled before, the host passes the line over and says nothing of it, since a cancel and an answer may cross. A host from before this revision does not know the line, says so and passes it over.
- The watches are numbered from 1, in the order in which the rules name them: that of the files and of the lines. Two rules ask an event for the same where the two values are equal.
- An event that names a watch which the host did not write, or a watch of another event, counts for its other watches, and the host says so. An event that takes an answer and says no `event` sets its rules off and cannot be answered, and the host says so. A line `event` whose `event` is neither a text nor a whole number is passed over.
- A time in a line of the host is written in UTC, whatever the zone of the system: a line is the same on every machine.
- Apart from bytes, of which more is said above, the host does not hold what the source says to the schemas of its pack: the fields of an event, and what a call gives. A value of another type than the pack says fails where a rule uses it, as RFC 0017 has it: in a `when`, which then does not hold, or in a step.
- In `failed`, the code is `failed` where none is written, and the message is empty where none is. The failure is the one that a `fail` makes of such a record: without `final`, it is final where its code says so, and a record of which `fail` makes no failure, as one with the code `limit`, fails the call with `wrong_kind`.
- A `done` or a `failed` whose call no run waits for is passed over. The host says so where it never made that call.
- A `done` or a `failed` that holds more than a value may hold here fails its call with `limit`. One whose line is longer than a text may be, or is not UTF-8, fails the call whose number stands in the first 4,096 bytes of the line, with `limit` or `not_text`. Where these bytes do not say what the line is about, each call that a run waits for fails so.
- **Streams.** The pack of a source may have facts that are streams, and a rule goes through one with a `for`. For each `next` the host waits for one `element` or `no_more`, and asks for no other before. A source sends no element that was not asked for. Where the loop is left early, and where the run ends or is stopped, the host writes `close`, and it writes none for a stream that ended with `no_more`. What comes for a stream after its `close` is passed over without a word, since the two may cross on their way. An element that is not of the type that the pack says fails the stream with `bad_input`. When the output of the source has ended, each stream that a run goes through fails with `refused`, and so does each that is opened after. Any other fact of the pack is not mounted, as before.
- An `element` that was not asked for is passed over, and the host says so. A `no_more` that comes before the next element is asked for ends the stream where it is asked for. An `element` that holds more than a value may hold here, and one in a line that is lost, fails its stream as a `done` fails its call, and the host writes `close`.
- The host writes its lines without waiting for the source. What the source has not read yet waits in the host, up to what a text of the place may be. Where nothing waits, a line is taken with the bytes behind it, however long they are. Past that limit the host says so, closes the source's input and tells it nothing more: an answer that was to be written is lost, and a call of the source fails with `refused` from then on. A call whose line the input had not taken as a whole when it was closed, by the host or by the source, fails with `refused` as well. One that the input took is waited for.
- While the host ends at a signal it goes on reading the lines of the source, for what they say of calls: a deferred step may use an action of the source. An event that comes then is refused, and is answered with nothing where it takes an answer.

#### Events and rules

- The host takes the events in the order in which their lines came, and looks at each when it comes: for each rule that names one of the event's watches, in the order of the files and of the lines, it works out the `when`, and sets the rule off by its `mode`.
- A `when` that fails does not hold. The host says so, once for each rule and each code of failure in a minute.
- An event of the clock is looked at as an event of a source is. One whose time passed while the host did not run does not come. One whose time passed while the machine slept, or while the host did a turn, comes once at the next look, however often its time passed. Once the source's output has ended, the clock sets nothing off either.
- With `restart`, of several events that come before the run that is being ended has ended, the last has the next run.
- A rule that names one event twice, with the same value asked, is set off by it once.
- **The answer** of an event that takes one is written when it is known: with `combine` a list, when a rule gave the answer that stands first in the list, or when every run that the event set off has ended; with `"first"`, when the first rule in the order of the files and the lines that answers has answered and every rule before it has ended; and at the event's `within` whatever came. An answer that comes after that is dropped.
- Of several rules that give the answer which is written, the first in the order of the files and the lines counts, among those that have given it by then. So with a list, a rule that gives the answer which stands first in it is not held back by a rule before it that takes longer.
- A run has answered when it has ended, with its deferred steps, as RFC 0017 has it.
- A rule that is not set off because of its `mode`, and one that waits in a `queue` past the time of the event, has answered nothing. With `restart`, a run that is ended for the next event has answered nothing, and so has an event whose turn another event took.
- A run that an event set off goes on after the answer was written. Its steps are not ended by the event's time.
- **Rules that gave no judgement.** Where nothing was answered, it may be that no rule had anything against it, and it may be that a rule did not get to look. So that whoever asks can tell the two apart, the line of the answer has these fields as well, each left out where it is 0. They count only the rules that may answer: those with `=>` in the head, or with a `return` in their own steps whose value is not a written `none`. A `return` inside an action that the rule uses does not count. Each rule is in one of them at the most.
  - `busy`: the rules that began no run because of their `mode`. Among them are those in whose `queue` the event still waited, or for whose turn with `restart` it still waited, at its time or when the host ended, those where a later event took its turn with `restart`, and those whose run was ended by `restart`.
  - `failed`: the rules whose `when` failed, or whose run ended as failed. A rule whose answer is larger than a line may be counts here as well.
  - `late`: the rules whose run had begun and had not ended at the event's `within`, or when the host ended.
  - `refused`: `true` where the host handed the event to no rule at all, as where it is larger than it may be, or where the host is ending.

  They come with an answer too, as they stand when it is written. Where `combine` makes the answer known early, a rule whose run still goes on is not `late`, since what it gives would not change the answer. They are numbers alone, without a file or a line: a source may hand them to somebody else.
- **`cancel` ends what is done for the answer alone.** The host answers the event with nothing at once, without the fields above, so each event that takes an answer still has one line. Of the runs that the event set off, those of rules that may answer are ended as `mode restart` ends one: they wait for no call any more, do their deferred steps, and have ended as stopped. Where the event still waits in the `queue` of such a rule, or for its turn with `restart`, it is taken out. Every other rule goes on: a deployment or a message is not left half done because whoever asked has gone. A rule that is to do both is written as two on the same event. A run that was taken up from the state is not touched, since its event was that of a host before this one.

#### Files that change

`file.changed` is an event of the host's own, as those of the clock are. It takes no source, and stands beside one as well.

```text
on file.changed "src/**/*.rs" mode restart {
  out.print f"{len(event.paths)} files changed"
  proc.run ["cargo", "test"]
}
```

- **What a rule asks for** is a pattern of paths, written and read as that of `file.glob`. It cannot be left out: without one, or with an empty one, the status is 2, as for `clock.tick` without a duration. It is looked at before anything is started: the folder that it names before its first `*` or `?` must be there, or the status is 2.
- **What counts as a change:** a file that fits is made, removed or renamed, or its size, its time of change or the file itself is not what the host saw last, as where an editor writes another file and renames it. A change of its mode alone and a reading of it do not count, and neither does what happens to a folder itself. A write that leaves both the size and the time of change as they were does not count. A link is what it leads to. Where what it leads to is not there yet, the link is looked at again when something changes in its own folder.
- **`event.paths`** has the paths that changed, each once, written as `file.glob` gives them. A file among them may be gone. Each rule has those alone that fit its own pattern, and a rule that names the event several times has one event with the paths that fit any of them. `event.time` is the time at which it was set off, and that of the last of them where several were joined. Other programs choose the names. Where the pattern begins with `*`, a path may begin with `-`, which a program would take for an option: write `"./*.md"`, or `--` before the paths.
- **Changes that come together.** For one saving of an editor the system may tell of several changes. The host waits until 50 ms have passed without another, and sets off one event for all of them. Where the changes never stop, it does so once a second. On macOS, a change of any name in a watched folder counts as another there, since the system does not say which it was.
- **While a run of the rule goes on,** the paths that change are gathered, up to the 1,000,000 that a list may have, and set the rule off once when the run has ended. With `mode restart`, the new run has the paths of the one that it ended as well. So a rule whose last step is a `wait` takes the changes of that time together.
- **Nothing is made up for.** A change while the host did not run sets nothing off, and a file that is there when the host begins is no change.
- **How many.** A host watches 20,000 folders and files at the most, for all its patterns together. Where there are more at the start, or the system lets the host watch fewer, the status is 2, with the pattern. Where there come to be more later, the host says so once on its standard error, and goes on with those that it has.
- **Where a watched folder goes,** its files count as removed. The host says so on its standard error where it is the folder that the pattern names, and watches the folder again once it is back.
- **What a rule writes itself** sets the rule off again where it fits the pattern. A pattern leaves out what its rule makes: `src`, and not `target`. Where five runs of a rule were set off by the same paths, each by a change that came while the one before it went on, the host says so on its standard error, with the paths, once for each rule. A run that another event set off may stand between two of them.
- **A source that has an event of this name** keeps it, and the host watches no files then.
- In a recording and in a play it is as every event: the recording has the paths, and a play looks at no file.

`cotl run` does not have the event, since a script has no rules. A script that is to stay and act at a change or a time is a file of rules, run by `cotl serve FILE`.

#### The source for HTTP

`cotl-http-server` is a source that comes with cotl. It takes requests of HTTP, hands each to `cotl serve` as an event, and sends the client what the rules answered. Its pack is `http_server`. The host itself still listens on no port.

```text
place serve pack "http_server.json"

# Whether the body was signed with the key of this machine. The header is `x-signature: sha256=HEX`.
# Without it, or with one that is no hexadecimal text, this is false and does not fail.
fn signed(request) =
  env("HOOK_KEY") != none and hash.same(
    hash.hmac_sha256(utf8.encode(request.body), key=utf8.encode(env("HOOK_KEY"))),
    hex.decode(strip_prefix(request.headers["x-signature"] ?? "", "sha256=")) ?? x"",
  )

on http_server.request "GET /health" => respond(200, text="ok")

on http_server.request "POST /deploy/{service}" when not signed(event) => respond(401)

# This rule asks for the signature itself: the one above answers, but it holds back no steps.
on http_server.request "POST /deploy/{service}" mode queue 3 when signed(event) {
  if event.params.service not in ["site", "docs"] { return respond(404) }
  proc.run ["systemctl", "--user", "restart", "--", event.params.service] within=15s
  return respond(200, json={restarted: event.params.service})
}
```

```text
cotl-http-server --pack > http_server.json
cotl check hooks.cotl
cotl serve hooks.cotl -- cotl-http-server 127.0.0.1:8080
```

- **The command line** is `cotl-http-server [OPTION …] ADDRESS:PORT`. The address is always written: an IP address and a port, as `127.0.0.1:8080` or `[::1]:8080`. With the port `0` the system chooses one. The program takes connections only once it has the address and has found nothing wrong with what the rules ask for, and then writes one line on its standard error, `cotl-http-server: listening on ADDRESS:PORT`. Where the command line does not fit, the address cannot be had or a rule asks for something that is wrong, it says why and ends with status 2, and the host ends with it.
- **`--pack`** writes the file of the pack on the standard output and ends. With `place serve pack "http_server.json"` in the first line of a file of rules, `cotl check`, an editor and the host all read it. The `version` of the pack is raised only where something that is there changes its meaning.
- **The version of HTTP.** The program takes requests of HTTP/1.1 and HTTP/1.0. It has no TLS, no HTTP/2 and no WebSocket. A service that others reach should stand behind a reverse proxy, which has TLS, the certificates, and HTTP/2 and HTTP/3 towards the clients. HTTP/1.0 is taken because some proxies speak it to what is behind them unless they are told otherwise, as nginx did before 1.29.7.
- **Connections.** A connection of HTTP/1.1 is kept for the next request, and one of HTTP/1.0 is closed after its answer. The requests of one connection are done one after another: the next is read once the answer to the one before has been sent. An answer has a `content-length`, but for those with 204 and 304, and is never chunked. To a request with `expect: 100-continue` the program sends `100 Continue` once it has decided to read the body.

**The events.** The two differ in the type of `body` alone:

| Event | `body` |
|---|---|
| `http_server.request` | A text. Where the body is not UTF-8, the program answers 400 itself and there is no event. A character set in `content-type` is not looked at |
| `http_server.bytes` | Bytes, whatever they are |

| Field | Meaning |
|---|---|
| `method` | The method, as `"GET"`, in the letters that the request has |
| `path` | The path, decoded. It begins with `/` and has nothing of the query |
| `params` | A record: the text that stands for each `{name}` of what the rule asks for |
| `query` | A record: for each name of the query a list of texts, since a name may come several times. `?a=1&a=2&b` is `{a: ["1", "2"], b: [""]}`, and a `+` is a space |
| `headers` | A record: the headers, with names in small letters. The values of a name that comes several times are joined with `, `, those of `cookie` with `; ` |
| `body` | The body, empty where there is none |
| `from` | The IP address of the other side, without a port. Behind a reverse proxy it is that of the proxy |

**What a rule asks for** says which requests it takes, as `"METHOD PATH"`, for example `"GET /users/{id}"`. Without a method it takes any. It cannot be left out: that is an error at the start.

- A method has capital letters, digits, `-` and `_`. A path begins with `/`, and its segments stand between slashes. A segment is written decoded, as `/价格`, and has no `%`, `?`, `#` or control character. `/users` and `/users/` are two paths.
- `{name}` is a whole segment, and stands for one that is not empty. `{name...}` is the last segment, and stands for all that is left of the path, which may be nothing: `"/files/{path...}"` takes `/files/` and `/files/a/b`, and not `/files`. The name is written as that of a variable, and stands once in what one rule asks for.
- **A request goes to one of them alone.** Of those whose method and path fit, it is the one whose path is more specific, and of two with the same path the one that names a method. A path is more specific than another where every path that fits it fits the other, and not the other way round: `/users/me` is more specific than `/users/{id}`, and that more than `/users/{rest...}`.
- **Where nothing decides, it is an error.** Where two may take the same request and the rule above does not say which does, the program ends at its start and shows a request that fits both. `"GET /posts/{id}"` and `"GET /{kind}/latest"` both fit `GET /posts/latest`. So it is where the same is asked of `http_server.request` and of `http_server.bytes`, since a body has one of the two types.
- **Several rules may ask for the same, letter for letter.** They have the same event, and the first answer in the order of the files and the lines counts (`combine` is `"first"`). The answer of one rule does not hold back the steps of another ([Events and rules](#events-and-rules)). So where the first answers 401, the second still says the same condition in its own `when`, as above.
- **A wide path is no check in front of the others.** `"/api/{rest...}"` has only the requests that nothing more specific takes, and does not see those of the others first. What every request is held to is a `fn` that the `when` of each rule uses.
- **`HEAD`** is looked for among what names `HEAD`, and where none of it fits, as a `GET` would be. The rule still has `"HEAD"` in `event.method`. The program writes the `content-length` as ever and sends no body.

**How a path is decoded.** It is split at each `/`, and each segment is decoded then. These requests are answered with 400 and go to no rule: one with a `%` without two hexadecimal digits behind it; one that is not UTF-8 once it is decoded, or has a NUL; one with a `%2F` in its path, in capital or small letters; one with a segment that is `.` or `..` once it is decoded; and one where a value of `params` begins with `/`. The first two hold for the query as well, where a `%2F` is decoded as ever. So the value of a `{name}` has no `/`, and a value of `params` behind the name of a folder leads nowhere outside that folder, but for symbolic links. Where the value of a `{name}` goes into an address, it goes through `url.encode`, since it may still have a `?`, a `#` or a `%`.

**The answer** is `respond(status, text=, json=, bytes=, headers=)`:

- `status` is a whole number from 200 to 599. At most one of `text`, `json` and `bytes` is given, and without any the body is empty. 204, 205 and 304 have no body.
- Without a `content-type`, it is `text/plain; charset=utf-8` for `text`, `application/json` for `json` and `application/octet-stream` for `bytes`.
- A value of `headers` is a text, or a list of texts for a name that has several lines, as `{"set-cookie": ["a=1", "b=2"]}`. The program writes `connection`, `content-length`, `date` and `transfer-encoding`, and they cannot be given.
- Where an answer does not hold to this, or a header has a name or a value that may not stand there, as one with a line break, the client is answered with 500, and the program says why on its standard error.
- A run has ended once it has answered. To answer first and work afterwards takes two rules that ask for the same: the one that answers stands first, and the one that works does not answer. Neither the time of the answer nor a client that goes away ends the second.

**The status where nothing was answered:**

| What happened | Status |
|---|---|
| No path that a rule asks for fits | 404 |
| A path fits and the method does not | 405, with the methods that do in `allow`, and `HEAD` among them where `GET` is |
| The host handed the event to no rule (`refused`), as where it is ending | 503 |
| The `when` or the run of a rule failed (`failed`) | 500 |
| The time of the answer is over, or the host ended before the rule did (`late`) | 504 |
| A rule did not run because of its `mode` (`busy`), as where `mode queue 3` is full | 503 |
| None of these: a rule saw the event and gave no answer | 404 |

- Of several, the one that stands first counts. Where a rule answered, its answer does.
- The body is the phrase of the status and nothing of what failed. The host says that on its standard error.
- A `when` that reads a header which is not there fails, and the client is answered with 500 and not with 401 or 404. What a request may lack has a `??`, as `request.headers["x-signature"] ?? ""` above.

**The time of the answer** is counted by the program, from when it hands the event to the host, with the time in a `queue`. The events of the pack have no `within`. When it is over, the client is answered with 504 and the program sends the host a `cancel`. It sends one as well where the client closes the connection before it was answered, also where it closes its sending side alone.

**Limits.** Each has an option. A size is a number of bytes, or has `KiB` or `MiB` behind it. A time is written as a duration of cotl:

| Limit | Option | Default | Past it |
|---|---|---|---|
| The line of the request and its headers | `--max-head` | 32 KiB | 431, and the connection is closed |
| The body of one request | `--max-body` | 8 MiB | 413, and the connection is closed without the rest being read |
| All bodies that the program holds, with the answers that are not sent | `--max-held` | 256 MiB | A new request is answered with 503 |
| Open connections | `--max-connections` | 1,000 | No further one is taken, and the system lets them wait |
| The time to read a head | `--head-within` | `10s` | The connection is closed |
| The time to read a body | `--body-within` | `60s` | 408, and the connection is closed |
| The time of the answer | `--answer-within` | `30s` | 504 |
| The time in which a client reads nothing | `--write-within` | `60s` | The connection is closed |
| The time between two requests | `--idle` | `75s` | The connection is closed |

**The length of an event.** The whole line of an `event`, and the bytes that go with it, are each within what the host says under `limits` in its `watches` ([The protocol](#the-protocol)). A request that would be longer is answered with 413, the connection is closed, and nothing of it goes to the host. That bound holds beside `--max-body`, so the program follows a `--place` that lowers or raises `limits.text`. Where the host names no bound, it is 64 MiB.

**Requests that are not well formed.** Where two programs read two different requests in the same bytes, one may get past what the proxy checks. So these are answered with 400, the connection is closed, and nothing is guessed: one with a `content-length` and a `transfer-encoding`; one with several `content-length`, or with one that is no decimal number; one whose `transfer-encoding` is not `chunked`, or that has one in HTTP/1.0; one of HTTP/1.1 without a `host`, or with several; one with white space between the name of a header and the colon; one with a header that goes on in the next line; one with a line that does not end with CRLF; and one with a control character in the line of the request or in a header. `CONNECT` and `OPTIONS *` have no path and are answered with 400 as well.

**The end.** When its standard input is closed, or at `TERM` or `INT`, the program takes no more connections, answers 503 to the requests that still wait, sends the answers that it has for 3 s at the most, and ends with status 0.

**Several processes.** The rules of one host run on one thread, and calls with `parallel` use the other processors. Where one host is not enough, several are started:

- With `--share-port` several `cotl-http-server` of one user have the same address and port, and the system shares new connections among them. It is there on Linux and FreeBSD. macOS does not promise to share them so, and the option ends the program with status 2 there.
- Each host has its own kept values and its own `mode`, and knows nothing of the others: `mode single` holds for the runs of one host. Where a key should always go to the same host, give each host a port of its own and let the reverse proxy choose by the key.

#### The run

- A run does its steps as a run of RFC 0018 does: the same actions with the same failures, the same end of a program at its `within`, and the same end of what `proc.start` began.
- A program that a run began with `proc.start` without `stay` is ended when that run ends, as RFC 0018 ends it at the end of a script, and not when the host ends. With `stay` it is ended neither with the run nor with the host.
- A program that the host was to end and that the system keeps it from ending runs on, as RFC 0018 says of [a program that the host cannot end](0018-cotl-run-a-host-for-everyday-scripts.md#the-run-and-its-end): a `proc.stop` of it fails with `refused`, and the end of its run waits for it no longer than RFC 0018 says. As soon as the host finds that such a program runs on, it says a line for it on its standard error, `cotl serve: NAME, process NUMBER runs on: the system does not let this host signal it`. The status of the host stays that of its own end, as it does where a run has failed: a host that stays has no run whose 0 would hide the program.
- A run that ends as failed, and a condition that failed, is one line on the standard error: `FILE:LINE: failed: CODE: MESSAGE`. With `--json` it is `{"kind": "run", "file": …, "line": …, "event": …, "ended": "failed", "code": …, "message": …, "by": …, "about": …}`, with `by` and `about` as [RFC 0017](0017-a-language-for-rules-and-steps.md#what-an-error-is-about) has them. Where the failure is that of a step with `errors="keep"` and there were errors, they are written before that line, as [RFC 0018](0018-cotl-run-a-host-for-everyday-scripts.md#the-run-and-its-end) has it. With `--json` they are the field `errors` of the object instead, at most their last 64 KiB, so that each line stays one of JSON.
- `out.print` writes on the host's standard output, and `out.error` on its standard error. A program that a run starts has no standard input unless `input`, `from` or `input_open=true` gives it one.
- Where what reads the host's standard output has gone, the host ends as at a signal, and its status is 128 and the number of PIPE, as `cotl run` has it.
- A call of an action of the source waits for its `done` or `failed`. Where the run is ended before, the call is awaited no longer, and what the source says of it later is passed over.
- With `--dry-run`, a run is worked out as `cotl run --dry-run` works one out. Each call is printed on the standard output as a line of `--trace` is, and gives `none`, or what an `--assume` says for its action; a call of an action whose `gives` is `false` fails, as RFC 0017 has it of every use of one. A fact is read as in a run, or is what an `--assume` says for it. No time is waited: a `wait` has passed, a `wait until` is at its limit, a `held` has held, and the steps of an `every` are done once. A call of an action of the source is printed as any other, and is not said to the source.
- With `--dry-run`, the answer to an event is printed on the standard output, as the line that a host which does its runs writes to the source. The source is told that nothing was answered, once the answer is known: it waits for nothing, and does what it does where no rule answers.

#### State

- The folder of `--state` is made where it is not there, for the user alone. It holds a file `cotl-state` of one line, `cotl state 2`, which says the form of the folder, and which the host holds locked for as long as it runs. A folder of an earlier form, `cotl state 0` or `cotl state 1`, is read, and is written on in this one. One host uses a folder at a time: a second one that is given the same folder ends with status 2.
- A folder that holds other things and no `cotl-state` is none of a host's: nothing is written there, and the status is 2. An empty folder becomes a host's.
- For each file the host writes there its kept values and its runs that wait, as RFC 0017 says of a place that keeps, within the limit of that RFC for one file. Beside `cotl-state` stands one file for each file of cotl of which something is kept, named by the SHA-256 of the path under which that file is known. Toward the limit, each kept value that was set counts as its name and the bytes of its JSON, and each run that waits as the bytes of its JSON. Either may hold bytes, which count as their base64 is long.
- What is written is the host's own form, with a number for the form. It holds every value that a run can make, each as the kind that it is: a duration that was kept is a duration when it is read again. The runs that wait have a number of their own: where the host does not read their form, they are let go as those of a file that has changed, and the kept values stay. A host that does not read the form of a folder, or that of the kept values in one of its files, ends with status 2, and changes nothing there.
- What a run set of its kept values is in the folder before any run uses an action, before the host says an answer to its source, and before the host waits for anything. So the order of a `set` and a call in the text is their order for a host that is killed between the two: a rule that sets and then calls has kept by the time it calls, and one that calls and then sets has called by the time it keeps. And an answer is never ahead of what stands behind it: a source that has read an answer finds, with the host that is started next, what the rule had set when it gave that answer.
- Between two of those the host writes the folder once, for all that was set. It takes the lines that its source wrote a few at a time, 64 at most, does the turns that they set off, writes the folder, and then says the answers, in the order in which they were given. So a rule that sets and answers is written once for the events that came together, and a rule that uses an action after each `set` is written at each. How many lines are taken together is the host's own, and nothing may count on it. A host that is killed before that writing has lost what the rules set for those lines, and has answered none of them: for the source, these are events without an answer.
- A run is written down when it begins to wait for a time and for nothing else: in a `wait`, in a `wait until`, in the `held` or the `every` of its rule, and between two tries of a call with `retry` and `wait`. It is written once for each such wait: a `wait until` that looks again is not written anew.
- What is written of a run is what RFC 0017 says: the rule by its line and column; each use of an action of a file that the run is inside, with the names of the text and their values, and what is open in it by the line and column of each step; and what the run has counted. A column counts the bytes of its line, from 1. With it stand the SHA-256 of the text of the rule's file and of each file that it uses, and the time of the system at which the wait ends.
- A run is written into the file of state of its rule's file, with the kept values of that file: what the run set there and where it waits are written as one. A run that would pass the limit fails with `limit` at the step where it would have waited.
- A run is not written down where it waits for more than a time: for a program, for an action, for a stream, or with uses side by side. Nor is a run that is being ended, nor one for which the host holds something that ends with the run: a program that the run started with `proc.start`, or a file that `file.temp` made. Such a run ends with its host. This host says of no call that it outlasts it ([RFC 0017](0017-a-language-for-rules-and-steps.md#the-language-rules)).
- A run that goes on after its wait is written down no longer, and the folder says so before anything is done for the run. A host that is killed after that has lost the run, and does none of its steps a second time. What a run only computed and set between two waits is written with the second wait, or not at all.
- Two files of the folder are not written as one. The files of the command line are written first, in their order, and then the files that they use. So a run is written before the kept values of a file that it uses: a host that is killed between the two has the run at its new wait, and has lost what an action of the used file set on the way there.
- When the host starts, it takes up the runs that are written for its files. A run whose file, or a file that it uses, has another hash, and a run that the host cannot make again from the text, is let go: none of its deferred steps is done, and the host says so on the standard error, with the line of the rule. A run that is taken up waits on. Its wait ends at the time that was written, also where the clock of the system is set meanwhile, and at once where that time has passed. A `wait until` and a `held` look at once at what they wait for, and then have what is left of their limit. With `--trace` the host says of each run that it takes up.
- A run that was taken up is a run of its rule for the `mode`. What it gives answers no event: the event that set it off was of the host before.
- When the host ends, at a signal or with its source, a run that is written down is not ended. It stays written, none of its deferred steps is done, and the next host takes it up. The events that waited their turn behind it by the `mode` of its rule are let go: a host takes up runs, and no events.
- A file of the folder is written as a whole beside the one that is there, made sure of on the disk, and then put in its place. The one that is there is whole whenever the host or the machine ends.
- Where the folder cannot be written, the host says so once, goes on with what it keeps in memory, and writes when it next can. What was written before stays there meanwhile. So where a host is killed then, the next one takes a run up where it was last written, and does the steps after that a second time.
- With `--dry-run`, the host reads the folder and writes nothing. It makes no folder, and one that is not there keeps nothing. It takes the folder from no host, so a host that runs may use it at the same time, and it takes up no run that waits there. What a run sets is there for the runs after it, until the host ends.

#### The rules in a program of one's own

`cotl-rules` is a crate of Rust that holds what this page says of events, of `held`, `every`, `wait`, `wait until` and `mode`, of answers, and of what is kept. A program that has the language built in, with `cotl-core`, sets off rules with it as `cotl serve` does, and `cotl serve` is made with it, so that neither can come to mean something else. The crate reads no clock, opens no file, and starts no thread and no program. Its host tells it what came, and it says what is to be done.

- **What the host tells it,** each with the time: that an event came, with what the host calls it, its name, its fields, and whether an answer is awaited; that it starts an action, that it stops a run, and that an event is cancelled; how a call ended; the next element of a stream; that facts have changed; that nothing came and only the time has gone on; that a state could not be kept; and that the host ends. The facts of a condition or a value are asked of the host while it is computed, with the rule and the run that ask.
- **What it says in return** comes in an order, and the host does each before the next. Each thing is worked out only once the host comes for it: what the host told of a call by then counts, and the condition of a rule is looked at once the calls before it that end at once are done, as the text of the rules has them.

  | It says | The host |
  |---|---|
  | A state to keep, for one file of cotl | Puts it in the place of the one that it has of that file, as a whole |
  | A call, with a number, the action, its arguments by their names, the file and the line, and a ticket where its run is kept at it | Begins it, and says under that number how it ended |
  | A call that a host before this one was asked for, with a number, its ticket, the action, its arguments, and the file and the line | Looks it up by its ticket, begins it where it was not begun, and says under that number how it ended |
  | A stream that is opened, asked for its next element, or closed | Does so |
  | A use of an action of the file to be done apart, with a number, its run, the action and what it is given | Does it in another thread as a run of its own, and says under that number how it ended |
  | The end of such a use | Ends it with its deferred steps, and says under its number once it has ended |
  | A number that is given up | Ends that call or lets it go on, as it chooses. What it says of it later is passed over |
  | An answer to an event, with how many rules gave no judgement | Hands it to who waits |
  | That a run began, or goes on from a state; that it has ended, as done with what it gave, as stopped, or as failed with the failure; that a run of a state was let go, and why; and that a condition failed: each with its rule. Where the host asked for it, also that an event did not set a rule off, and why | Tells whom it tells |

- **A state stands before what builds on it.** Where a run set a kept value or began to wait, the state comes before the next call of any run, before the next answer, and before the scheduler has nothing more to say. So a host that does things in their order keeps the promises of [State](#state) without knowing them. Where nothing that is kept has changed there is no state. A state that could not be kept is said once more, as it is by then, after the next thing that the host tells.
- **Two times.** With everything that it tells, the host gives the time that has passed since a moment of its choice, and the time of the wall. The first counts the time that the machine slept and does not go back; every wait, `held`, `every` and `within` is reckoned by it. The second is what `clock.at` goes by, what an event of the clock carries, and what stands with a run that is written down. So what is left of a wait that another host began is reckoned anew by the wall each time that the host tells something, and such a wait ends at the time that was written also where that clock is set meanwhile. The clocks of a day are those of the zone that the host gives.
- **When to come back.** After each thing that it was told the scheduler says the next moment at which it is to be told the time, or that there is none. A host that comes later has lost nothing but the time: a wait that is over ends then, and the steps of an `every` and an event of the clock whose time passed several times come once.
- **`wait until`** and `held` look at what they wait for when the host says that facts have changed, and when a run has set a kept value to something else. Of a kept value the host says nothing: they look as soon as the run that set it asks for something, waits or has ended, and before anything else goes on. So a rule that the same event sets off next finds a `held` ended whose condition holds no longer. Two runs may set what the other waits for, over and over: once a run has looked 100 times so, it looks again when the host tells something next, and `wake_at` asks the host to come at once. A host that cannot tell of its facts gives an interval, and the scheduler looks again at all of them at once, each time that long after the last; that of `cotl serve` is its own.
- **What is kept** is what [State](#state) says: the kept values, and the runs that wait for a time and for nothing else, with those that wait for a call that has a ticket. A run that waits for any other call, and an event that waits its turn in a `queue`, are of this host alone, and are not there when it starts again. A file has its state by its name. So two files that are given under one name are refused, and so is a file with a `keep` that is there under one name with two texts, as one that is given and one that another file uses.
- **A call that outlasts the host,** as [RFC 0017](0017-a-language-for-rules-and-steps.md#the-language-rules) has it. Before each call the scheduler asks the host whether this one does, with the action and its arguments. A host that does not take the question has said no.
  - **The ticket** is the name of the call. It is made of the name of the file, the time at which the state of that file gave its first ticket, and a number that the state counts up. So no two calls have one ticket, also after a restart and after a state was taken away.
  - **The state** with the run and its ticket comes before the call. Where a run goes from one such call to the next and does nothing between them but compute, one state takes the place of the other: a host that is killed there has lost nothing. Where the host says that it could not keep that state, the call is taken back before it is begun, and its step fails with `refused`.
  - **A call has no ticket** where the host said no, where nothing is kept, where the host holds something for the run, and where RFC 0017 keeps no run at the call. It goes on as every call does, and ends with the host.
  - **After a start** each call that a run still waits for is said once, before the scheduler has nothing more to say for the first time. A ticket that the host noted for a file whose state was read, and that was not said by then, is that of a run that is gone: the host ends that call or lets it go on. For a file that was not loaded it decides nothing, since the runs may stand in its state still. A run is let go, and the host told why, where the host now says no of its call.
- **An action that the host starts.** A host starts a run of an action that one of its files gives, with its arguments by their names: a program that an agent wrote and a person let run, or a wait that the host does for someone who is to be told once it is over. A file for that needs no rule. The run is worked through like that of a rule: it waits, stands in the state where the place keeps, goes on after a start with the same texts, asks for calls that outlast the host, and is ended with the others.
  - **Its number** comes back at once, and is the one that stands with its beginning, its calls and its end. The host may give the run a name of its own, which is a value, as it gives one to an event. It comes back with the beginning of the run, and stands in the state with it: the numbers begin anew with each host, and by its name the next one knows whose run goes on.
  - **What it gave** is said with its end, and is the value of its `return`. With the end of a rule's run that is `none`, since what such a run gives is its answer to the event.
  - **What is wrong** is told at once where nothing begins: the host has given no such file, the file gives no such action, or the host ends. An argument that the action does not take, and one that is missing, fail the run with `bad_arguments` before its first step.
  - **Its place among the rules.** What the scheduler says of a run names its rule by the place of that in the list of the rules. An action has one place in this list, behind the rules, from its first run on, also where that was read from a state. All its runs have this one, so that the list grows with the actions that were started, and not with their runs.
  - **How many runs** of an action go on beside one another is the host's to bound. `mode` is said of a rule.
  - A version of the crate before this one that reads such a state lets the run go, and the kept values stay.
- **To stop one run,** also that of a rule, the host names its number. The run is ended as `restart` ends one: what it waits for is given up, its blocks are left with their deferred steps, whose calls the host still does, and its end is said as stopped. A host that does not wait for such a call says that it failed. A number of no run is passed over. A run that computes and asks for nothing is ended by the word of the host, as before.
- **A program that comes while the host runs** has a scheduler of its own. The files are those that were given at the start, and none is added or taken away: a file has its state by its name, two files may use a third, and a rule is known by its place in the list, which holds since the files stay. So a host makes a scheduler for each program that it is handed, with a name for its file that no other has, keeps the text beside the state, makes the scheduler again after a start, and lets it go once its runs have ended. Each counts its runs and calls from 1.
- **The form of a state** has two numbers, one for the kept values and one for the runs. The kept values are the person's, gathered over many versions of a program: from version 0.1.0 of the crate on, each version reads the kept values that any version before it wrote. A run is of the moment. Runs in a form that a version does not read are let go, as those whose file has changed are, and the kept values beside them stay. A state whose kept values are in a form that the version does not read, as one of a later version, or that is no state, is refused whole, and the host is told: it does not start with nothing where something was. A host that has a state and cannot read it says so to the scheduler, and that refuses likewise.
- **What a host holds for a run,** as a program that it started for the run, ends with the run. The host says that it holds such a thing, and that run is not kept while it waits. Said of a run that waits for a call with a ticket, the next state is without that run, and the call goes on as one without a ticket.
- **The events of the clock.** `cotl_rules::clock()` is a pack `clock` with the two events that the crate sets off itself, `clock.at` and `clock.tick`. The one of `cotl-std` has the fact `clock.now` beside them, which its host has to give: a host that mounts that one and gives no such fact has rules that pass the check and fail as they run.
- **One thread.** A scheduler and its runs stay on the thread that made them. A host that does calls elsewhere brings back how they ended. A run that computes gives the thread back when it asks for something or has ended; before that, a host ends it with a word that it sets from elsewhere, and the run looks for that word where its units are counted.
- **Uses apart.** A host that does the uses of `parallel` in other threads says at the start how many of one run it does at a time. Each of its threads loads the file once more, at the same place. Without that number the uses take turns in their run, and so they do where the runs are worked out. Where a run is ended, the scheduler first says the end of each of its uses, and goes on with the deferred steps of the run once all of them have ended.
- **Worked out.** A host can have the runs worked out, as `--dry-run` does: it does no call and says what each is taken to give, no time is waited, and a state is read and none is given.
- **An end** is one of four, and each ends more than the one before it. A host may ask for the next while one goes on:
  1. The runs that go on, and those whose turn is still to come, do their steps up to where they wait for a time, or for a call with a ticket. This is the end of `cotl serve` with its source.
  2. The runs that go on are ended, each with its deferred steps, whose calls the host still does. This is its end at a signal.
  3. The runs that are kept as they wait are ended as well.
  4. Every run is let go where it stands, and none of its deferred steps is done. This is its end once the time of the deferred steps is over.

  In the first two a run that is kept as it waits stands in the last state, and the host is told so. The call that such a run waits for is not given up, and an answer that comes by then is noted by the host for the next one. One that waits and is not kept is ended.

#### The end and the status

| Status | When |
|---|---|
| 0 | The source's output ended and the source ended with status 0, or still ran after its 5 s and was ended by the host; or a signal asked the host to end, and it ended as below. |
| 1 | The source ended with another status, or by a signal that the host did not send. |
| 2 | Nothing was done: a file has an error, the command line does not fit, nothing could set a rule off, the source could not be started, or its `hello` was not as it must be. |
| 128 and the signal's number | A second signal ended the host before its runs and its source had ended. |

- At the signals INT, TERM and HUP the host takes no more events, ends each run as RFC 0018 ends a run at a signal, with the same time for the deferred steps, ends the source, and ends. A run that is written down where it waits is not ended: it stays so ([State](#state)). At a second signal it ends at once: the deferred steps that were left are not done, and the status is 128 and the number of that signal, as `cotl run` has it.
- How a run ended is no part of the status.

#### The tool

- `cotl check`, `cotl effects` and `cotl try` with `--place serve` read at the place above. `--lines NAME` and `--pack FILE` add the pack of a source, as they do for `cotl serve`. A file whose first line says the same, as `place serve lines journal`, is read so without the options.
- `cotl describe place serve` prints the place and what it mounts, as RFC 0018 has it for `run`.
- `cotl guide serve` prints the page of this host: a fourth topic of the guide, beside the three of RFC 0018. `cotl guide` without a topic has it after the page of `run`. Each block of cotl of the page is one that `cotl check` accepts at this place, with the source that the block names, and the tests check each, as RFC 0018 says of the guide. What the page shows of `cotl try` is what the tool prints, and a test holds that as well.
- With `--lines NAME` and the file of a place, the three read at that place as `cotl serve --place FILE --lines NAME` does. With `--pack FILE` and the file of a place, [RFC 0018](0018-cotl-run-a-host-for-everyday-scripts.md#the-tool) says of which host the place is. It is of this one where the file that is read begins with `place serve`, and else where the place is not a host's own with the packs of `--pack` alone, and either has `keeps` or stands beside one pack without `program`.
- The examples of a rule, the effects of a rule and `cotl try` with `--event JSON` are those of RFC 0017: the JSON is the record `event`.
- The three read a file at the place as `--state` makes it, with `keeps`: whether a host is given a folder is a matter of its start, and none of the file.
- An example and `cotl try` are given a kept value under its name, as they are given a fact; one that is not given is what its `keep` says. `cotl try` prints each kept value that the run would set, as it then is: `keeps NAME = VALUE`, and with `--json` a line of the kind `keeps` with `name` and `value`. A kept value that the condition of the rule read stands among what the condition read, `read NAME = VALUE`, as RFC 0017 has it for a fact.

#### Events played by their times

`cotl try --events EVENTS FILE …` plays a row of events to the rules of the files, by a clock of its own, and does nothing. What goes wrong in rules is mostly a matter of time and order: two events that come close together, a `held` that is a second short, a `queue` that is full, a call that is still going on when the next event comes. `cotl try` with one event shows none of that, and with a real source a person waits as long as the rules do.

```cotl file=hall.cotl
place serve lines motion

# Lights the hall, and puts the light out three minutes after the last motion.
on motion mode restart {
  proc.run ["light", "on"]
  wait 3m
  proc.run ["light", "off"]
}
```

```json
{"at": "0s", "action": "proc.run", "takes": "15s"}
{"at": "10s", "event": "motion", "fields": {"room": "hall"}}
{"at": "20s", "event": "motion", "fields": {"room": "hall"}}
{"at": "5m"}
```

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

- **`EVENTS`** is a file of lines, each an object of JSON. `at` says how long after the beginning the line counts: a duration as a file of cotl writes one, as a text, or a number of seconds. No line counts before the one above it, and an empty line is passed over. Beside `at` a line has one of these, or nothing where it only says how long the play goes on:

  | The line has | From then on |
  |---|---|
  | `event`, with `fields` and `asked` | The event comes, once, with these fields. With `asked` it is for the rules that ask it for this value, and for those that ask for nothing. Without `asked` it is for the latter alone, and a line whose event only rules with something to ask take is an error |
  | `facts`, an object | Each fact in it has this value. A fact is named as `cotl try` names one that a condition read, `env("HOME")`, or by its name alone, which is for all arguments that no other name fits. A name that is written as a call is that call as a whole: all arguments have to be the same |
  | `action`, with `takes`, `gives` and `fails` | A call of this action takes so long, and then gives this value, or fails with the `code` and the `message` of `fails`. Without `takes` it takes no time, and without `gives` it gives `none`. For a call that goes on already nothing changes |

  These lines are mostly those of a [recording](#recording), and may be written by hand as well:

  | The line has | Meaning |
  |---|---|
  | `call`, a number, with `action` and `with` | The rules made this call at this moment, with these arguments. The line does nothing by itself: later lines name the call by its number, and a play is held against it |
  | `ended`, with `gives` or `fails` | A call ends now. A number is that of a line with `call`. The name of an action is the call of it that began first and has not ended, and `with` may say its arguments, or some of them. A call for which such a line is to come does not go by the lines with `action` |
  | `given_up`, a number | The run waits for this call no longer, as when `mode restart` ends it. What the call would have given, the recording does not know |
  | `cancel`, a number | The answer to this event is not needed any more. The number is that of the line of the event, in `number` |
  | `stream`, a number, with `fact` and `with` | The rules opened this stream at this moment, with this list of arguments |
  | `element`, with `of` | The next element of a stream comes now. `of` is the number of the stream, or the name of the fact for the stream of it that was opened first and has not ended. |
  | `no_more`, with `fails` | A stream has no more elements. It is the number of the stream or the name of the fact, as in `of`. With `fails` the stream ends with that failure |
  | `clock`, or `zone`, with `from` | From now on the clock of the wall shows the time in `clock`; from now on the zone is `zone` seconds ahead of UTC, or, with `from`, from that time up to the next one of which a line says so. The first line may have a `zone` too, and without one it is 0 |
  | `end` | The host ends now. With `"as_they_wait"`, as when its source has ended, no more events come, and each run goes on to its end or to a wait. With `"with_defer"` it takes no more events and ends the runs with their deferred steps, and a wait that was kept stays as it is. With `"at_once"` it waits for no deferred step any longer. Waits are kept where a file has a `keep`, as a host has a folder for it then |

  - **`late`** may stand in any line: the host is so late. A wait, a step of an `every` and an event of the clock that came due in that time before the line are done with it and not at their own times, and one that came due several times is done once. `{"at": "9h", "late": "8h"}` is a machine that slept for eight hours.
  - **A line with `event`** may have four fields more. `asks` stands in the place of `asked`, with a list of values: the event is for the rules that ask for one of them, and `null` in it stands for the rules that ask for nothing. With `"just": true` beside it the event is for the rules alone that ask for all of them and for nothing else, as each `file.changed` of a recording is. `"awaited": false` says that no one waits for an answer. `number` is the number of the event, for a line with `cancel`. In a recording each event that awaits an answer has one.
  - **A line with `facts`** may say `{"$fails": {"code": …, "message": …}}` as a value: reading the fact fails. With `"told": false` the values are others from now on and the rules are not told: a `wait until` and a `held` find it when they look next.
  - A time, a duration and a record with a name that begins with `$` may be written as [`cotl run --record`](0018-cotl-run-a-host-for-everyday-scripts.md#a-recording-and-its-replay) writes them, so that they keep their type.
  - A line that names a call or a stream of which nothing goes on, a `cancel` of an event that waits for no answer any more, and an event after the `end` are passed over, and the output says so.

- **The clock** goes from one thing that is due to the next and waits for none. The first line may say in `start`, as a time with its zone, when the play begins, and else it begins on 2026-01-01 at 00:00. The zone is UTC, as for all that `cotl try` works out, unless a line says another. The events of the clock come by it, and `clock.now` is its time. The play ends with the last line, once what is due by then is done.
- **What nothing says** is as in `cotl try`: `--assume` gives a fact, or what an action gives, from the beginning, and any other fact is the empty value of its type. In a play a call that fits no `--assume` with arguments is the empty value as well, and the play goes on. Nothing of the machine is read but the files, and no state: each kept value begins as its `keep` says. So the same files give the same output, wherever and whenever they are played.
- **What is held against the place.** An event, a fact or an action that the place lacks, a field that the pack does not have for the event, and a value that is not of the type that the pack says are errors, with their line of `EVENTS`, before anything is played. A field that is said to be bytes is written in base64, or as `{"$bytes": "…"}`, which is bytes in any field and is then held to what the pack says of it. What a real host hands over is not looked at so, and a row of events that a person or an agent writes has mistakes of its own.
- **The output** has a line for each thing, in its order, with its time first, where the time that is over since the beginning stands as cotl writes a duration: an event with its fields; what a line of `facts` says; each rule of an event that began no run, and why, which is its condition with what that read, a run that goes on with `mode single`, or a `queue` that is full or in which the event now waits; a run that begins, a call as `cotl try` prints it, a call that its run waits for no longer, a kept value that was set, an event that needs no answer any more, an answer, with how many rules gave no judgement, and a run that has ended, with its failure where it failed. Last come the runs that go on, each with what it waits for. They are left as they are, and their deferred steps are not done.
- **`--json`** gives a line of JSON for each, with `at` in seconds and the fields that the line of `cotl try --json` has for the same, and a line of the kind `summary` at the end. The last line says [what a run and a condition counted](0017-a-language-for-rules-and-steps.md#what-a-run-counted) at most.
- **The status** is 0 where the row was played to its end, 1 where a run or a condition failed in it, and 2 where something is wrong with a file or with the command line, or where a recording that is played with the same rules differs. Each run is held to the units and the calls that `cotl try` allows one.
- **A program** that has `cotl-rules` built in can do the same: it says the times of its own. It asks the scheduler to tell also which rules an event did not set off, and why ([The rules in a program of one's own](#the-rules-in-a-program-of-ones-own)); a host that does not ask is told of none.

#### Recording

`cotl serve --record FILE …` runs as without it, and writes all that the rules go by into `FILE`, in the order in which it happened: the events, the facts that were read, what calls and streams gave, and the time. `FILE` is a file of `EVENTS`, which `cotl try --events FILE …` plays ([Events played by their times](#events-played-by-their-times)). With the same rules the play has each run and each call as it was. With rules that were changed it shows what they do in the same situation. A recording can also be cut down to a small example that is kept beside the rules, as a test of them.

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

- **The first line** has `recording`, the number of the form, 1 for now; `cotl`, the version of the tool; `start` and `zone`, the time and the zone at the beginning; `files`, each file of rules, the files that they use, and those of the place and the packs, with the fields that [`cotl run --record`](0018-cotl-run-a-host-for-everyday-scripts.md#a-recording-and-its-replay) has, and in `absolute` its whole name, which `script.path`, `script.dir` and `script.here` give in a play; and with `--state` also `kept`, which has for each file of rules the kept values at the beginning, `values`, and the runs that waited, `waiting`, in a form of the host's own.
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
  | use `out.print`, `out.error` or `script.fail` | They are done as in any play, and not held against the recording |
  | read a fact that the recording has not | It is the empty value of its type, and a line says so the first time |
  | read a fact at a moment at which it was not read | It has the value that was read last before |
  | do not make a call that the recording has | The end says how many these are, and which was the first |

  Unlike [`cotl run --replay`](0018-cotl-run-a-host-for-everyday-scripts.md#a-recording-and-its-replay), a play does not stop at the first difference. In a script each step stands on what came before it. Rules and their runs are apart from one another, and after a difference in one the rest still tells something.
- With `--json` the line of a call has `recorded`: the moment of the call in the recording that was taken, or `null`.

### Detection and fallback

- A source says its protocol in `hello`. The host of this RFC takes 0 and nothing else.
- A source learns that it speaks to a host of another number when its input is closed with nothing said.
- A plain source needs to know nothing: every program that writes lines is one.

### Relation to existing protocols

- **[RFC 0017](0017-a-language-for-rules-and-steps.md):** this host does what that RFC asks of a host, points 1 to 8, and changes nothing of the language, of the format of a pack or of a place.
- **[RFC 0018](0018-cotl-run-a-host-for-everyday-scripts.md):** the packs, their failures and the rules of a started program are that RFC's. `cotl run` stays the host of scripts, and has no rules.
- **[RFC 0016](https://nowa.im/cotty/rfcs/0016-keys-actions-and-scripts/):** its interface for scripts is how cotty's runner hears cotty's events. This protocol is not that interface, and nothing of cotty speaks it in version 0.

### Examples and test vectors

A rule with `mode restart`, and the lines of a plain source one second apart:

```text
on build mode restart {
  proc.run ["make", "site"] within=5m
}
```

```text
source  {"branch": "main"}
host    sets the rule off: run 1
source  {"branch": "main"}
host    ends run 1 as stopped, with its deferred steps and with `make` ended; sets the rule off: run 2
```

An event that two rules answer, where the pack says `"combine": ["deny", "allow"]`:

```text
source  {"kind": "event", "event": "a1", "name": "tool.use", "fields": {"tool": "shell", "command": "git push"}}
        the rule of line 3 gives allow(), and the rule of line 9 gives deny("not on main")
host    {"kind": "answer", "event": "a1", "answer": "deny", "with": {"text": "not on main"}}
```

An event past its time, where the pack says `"within": 10` and the one rule of the event still waits for a program:

```text
source  {"kind": "event", "event": 9, "name": "http.post", "watches": [2], "fields": {"path": "/hooks/deploy"}}
        ten seconds pass
host    {"kind": "answer", "event": 9, "late": 1}
```

A call of an action of the source:

```text
host    {"kind": "call", "call": 1, "do": "http.send", "with": {"text": "building"}, "event": 9}
source  {"kind": "done", "call": 1}
host    {"kind": "call", "call": 2, "do": "http.send", "with": {"text": "done"}, "event": 9}
source  {"kind": "failed", "call": 2, "code": "not_there", "message": "the client has gone", "final": true}
```

Bytes behind the lines, where both sides said that they can have them:

```text
source  {"kind": "hello", "protocol": 0, "pack": "cam", "version": 1, "bytes": true}
host    {"kind": "watches", "watches": [{"watch": 1, "name": "cam.frame"}], "bytes": true, "limits": {"text": 67108864}}
source  {"kind": "event", "event": 1, "name": "cam.frame", "fields": {"image": {"$at": 0}}, "bytes": [4]}
source  89 50 4e 47, and the next line right behind them
host    {"kind": "call", "call": 1, "do": "cam.show", "with": {"image": {"$at": 0}}, "event": 1, "bytes": [4]}
host    89 50 4e 47
source  {"kind": "done", "call": 1}
```

A rule goes through a stream of the source. Each element is asked for, and the stream ends by itself:

```text
source  {"kind": "event", "event": 1, "name": "http.post", "fields": {"body": "r1"}}
host    {"kind": "open", "stream": 1, "fact": "http.rows", "with": {"of": "r1"}, "event": 1}
host    {"kind": "next", "stream": 1}
source  {"kind": "element", "stream": 1, "gives": ["a", "b"]}
host    {"kind": "next", "stream": 1}
source  {"kind": "no_more", "stream": 1}
```

What `cotl-http-server` and the host say:

```text
source  {"kind": "hello", "protocol": 0, "pack": "http_server", "version": 1, "bytes": true}
host    {"kind": "watches", "watches": [{"watch": 1, "name": "http_server.request", "asked": "GET /health"}, {"watch": 2, "name": "http_server.request", "asked": "POST /deploy/{service}"}], "bytes": true, "limits": {"text": 67108864}}
source  {"kind": "event", "event": 1, "name": "http_server.request", "watches": [1], "fields": {"method": "GET", "path": "/health", "params": {}, "query": {}, "headers": {"host": "127.0.0.1:8080"}, "body": "", "from": "127.0.0.1"}}
host    {"kind": "answer", "event": 1, "answer": "respond", "with": {"status": 200, "text": "ok"}}
source  {"kind": "event", "event": 2, "name": "http_server.request", "watches": [2], "fields": {"method": "POST", "path": "/deploy/site", "params": {"service": "site"}, "query": {}, "headers": {"host": "127.0.0.1:8080"}, "body": "{}", "from": "127.0.0.1"}}
host    {"kind": "answer", "event": 2, "answer": "respond", "with": {"status": 401}}
```

### Known implementations

The crate `cotl-run` of this repository has the host, with all five steps of [Implementation](#implementation), and the tool has `cotl serve`. The source for HTTP is the crate `cotl-http-server`, and its program is in the same archive of a release as `cotl`.

## Alternatives considered

- **A listener in the host,** as `cotl serve --listen 127.0.0.1:8080`. Not chosen: it brings a reader of HTTP that faces strangers, and with TLS a dependency. What a listener must hold a connection to is the same for every program behind it, and web servers do it. `cotl-http-server` is a source, a program of its own, and the host still has no listener.
- **The host as a filter,** with events on its standard input and answers on its standard output. Not chosen: `out.print` then has nowhere to write, a source that takes answers needs both ends joined by hand, and the host cannot end what it did not start.
- **A socket that sources connect to.** Not chosen for version 0: it adds an address, the rights to it, and sources that come and go while runs wait for them.
- **A script of level 3 as the service.** It needs nothing new, and is what `cotl run` gives today. Not chosen as the answer: it has no `mode`, no `held`, no answer with a time, and one failure ends it.
- **The pack said by the source alone,** in its first line. Not chosen: a file could then be checked only by starting a program.
- **A rule that refuses holds the others back,** so that a guard is written once, as a rule of its own. Not chosen: the order of rules would decide what runs, across files, and a guard whose condition fails would let through.
- **JSON-RPC 2.0** for the lines. Its form is a call and its result. Here most lines are events, an event is for several watches at once, and its answer may be nothing; and cotty's other lines of JSON carry `kind`.
- **Runs of rules on several cores.** Not chosen for version 0: a rule's work is mostly waiting, and kept values are whole between turns only on one thread.
- **FastCGI or SCGI in place of HTTP/1.1.** The server in front reads the request, and the program is smaller. Not chosen: each needs such a server before anything works, so a request cannot be sent to it on one's own machine, and every reverse proxy speaks HTTP/1.1.
- **HTTP/2.** Not chosen: many requests on one connection and shorter headers help mostly where a connection crosses a network with a long way, and the reverse proxy has HTTP/2 towards the clients. It is usually on the same machine or the same network as the program, and can keep its connections. A rule does not see the version, so support that comes later changes no file of rules.
- **An event for each method,** as `http_server.get "/users/{id}"`. Not chosen: each method is declared again, and nothing says "any method" by itself.
- **From the left, written text first.** It would decide between `"/posts/{id}"` and `"/{kind}/latest"` too. Not chosen: which rule has a request would hang on a convention that is easily missed. It is an error at the start, and whoever writes the rules decides.

## Compatibility and migration

- Nothing existing changes: `cotl run`, the language and the format of a pack stay as they are.
- A script of `cotl run` that loops over the lines of a program becomes a file of rules by taking the body of its loop as the steps of a rule and its `if` as the `when`. The actions are the same.
- A hook of webhook becomes a rule: its `trigger-rule` is the `when`, and its command a `proc.run`.

## Security and privacy

- **Whose things these are.** The files are the person's. The source is a program that the person chose, and has the rights of the host. The fields of an event are whoever's can reach the source: a rule treats them as a stranger's.
- **No shell.** A field reaches a program as one argument, as it is. A field that begins with `-` is read by most programs as an option: an element `--` is written before such an element, as in the first example. The host refuses no such element in version 0, as `cotl run` refuses none ([Open questions](#open-questions), the seventh).
- **Errors fall shut,** by [No answer is no](#no-answer-is-no).
- **A flood of events** costs one `when` for each event and each rule. The runs of a rule are held to its `mode`, and each to the limits of the place.
- **What is written down.** With `--state`, kept values and waiting runs hold fields of events. The folder is the user's alone. What the host says on the standard error holds the messages of failures, which may hold such fields, and `--trace` prints every argument of every call.
- **What a recording holds.** It has the fields of the events, the facts that were read, the values of environment variables among them, and the arguments and results of the calls. Its mode is 0600, which a copy or a commit does not keep, so look through a recording before you pass it on.
- **The host sends nothing of itself.** It asks over the network only where a rule uses the pack `http`, and it listens on no port.
- **Whoever can reach the port can send a request.** `127.0.0.1` keeps out other machines alone: the other users of the machine can send one, and so can any page that is open in a browser. So a rule that does something asks for a signature or a token, and may look at the headers `host` and `origin`.
- **`from` is who is connected.** Behind a reverse proxy the address of the client is in a header that the proxy writes, as `x-forwarded-for`. A client can write that header too, so only what the proxy put there itself is to be relied on.
- **Every text of a request is a stranger's.** A value of `params` has no `..`, and may begin with `-`: where it is an argument of a program, `--` stands before it.
- **A signature is compared with `hash.same`.** `==` stops at the first byte that differs, and `cotl check` warns of it with `compared_signature`.

## Drawbacks and risks

- **A second host to keep,** with a protocol that sources come to rely on.
- **One thread.** A run that computes for long holds the others up, within the units of the place.
- **A rule is not the place to follow a stream without an end.** The units of a run are not counted anew while it goes through a stream, so it comes to its limit at some time. What has no end comes as events of a source: each has limits of its own, the `mode` of the rule says what happens when two meet, and a failure ends one of them alone.
- **A call that the source does not answer** holds its run, and by the `mode` of the rule the events that come after. Nothing ends such a call but the end of its run: a call has no time of its own.
- **An answer waits for the disk.** Where a rule set a kept value, its answer is said after the folder is written, and after the turns of the lines that the host took with it. On a disk that takes 12 ms to make sure of a file, that is the least such an answer takes.
- **The answer and the steps part ways.** An event whose time is over is answered with nothing, and the run goes on: a source that tries again then meets a rule that still runs, and what happens is the rule's `mode`.

## Verification

- Every block of cotl in this RFC is read by a test, at the place of this host with the packs that the block names, and every transcript is played against the host by a test.
- The reference and the engine of the language give the same for every rule that the tests and the fuzzer make.
- A fuzz target feeds the host lines of a source: no line ends the host or makes it write a line that is no JSON.
- A kept run measures the time from an event's line to its answer's line, and what the host holds while nothing comes, and sets the budget of goal 6. Done: [From an event to its answer](https://nowa.im/cotty/evidence/2026-12-from-an-event-to-its-answer/). Idle, the host held 4.7 MiB, of which 0.46 MiB has no file behind it, and it gave a first answer 1.6 to 2.5 ms after its start.
- A source for a day: a kept run in which a program writes events for a day, with rules of each `mode`, and the host's memory is read each hour. Done, on another machine, from 2026-12-03 to 2026-12-04 ([A source for a day](https://nowa.im/cotty/evidence/2026-12-a-source-for-a-day/)): a source wrote 1,190,429 jobs and 99,446 beats in 24 hours, every job had one line of answer within its time, and a second host read the kept counts back from the folder as they were sent. The host held 704 KB with no file behind it after the first hour and 712 KB from the seventh hour to the last, on one thread. A check of three parts of 5 s before that day had 3,092 late answers to 4,841 jobs on that machine, whose disk takes about 12 ms to make sure of a file; with the host of 2026-12-05, which writes the folder once for the lines that it took together, the same check had none to 5,196, and the check of six parts of 20 s had none to 11,334, as before.
- A host that is killed has answered nothing that its folder has not got. A test kills the host three times in the middle of events of which each sets a kept value and is answered, after 1, 70 and 333 answers that the source has read: the next host over the folder holds a count that is no less than the highest that the source was answered with. A second test holds the store of a host that is fed: the answers to the lines that came together are held until the folder is written, it is written once for them, and they are said in their order.

## Open questions

The first five stand together: they are the shape of the host. They, the eleventh and the twelfth were decided by the maintainer on 2026-12-02, as they were proposed. What the building of the protocol had left open was decided on the same day, as [The source](#the-source) and [The protocol](#the-protocol) now have it. The thirteenth to the seventeenth were decided by the maintainer on 2026-12-03: the thirteenth to the sixteenth as they are built, and the seventeenth so that nothing is changed for it. The sixth to the tenth were decided by the maintainer on 2026-12-04, and they stand together: a source gives events and no facts, so cotty's runner, whose rules read cotty's facts, is no source of this host; and what a version after 0 may add, a source for HTTP and more sources than one, is added beside one source and the clock. None waits. The RFC was accepted by the maintainer on 2026-12-04.

1. **The name.** Decided on 2026-12-02: `cotl serve`. `cotl rules` says what the host runs and stands nearer to cotty's `cotty rules run`; `serve` says what it does, and is the word of programs that stay.
2. **Who starts whom.** Decided on 2026-12-02: the host starts the source. The other ways are in [Alternatives considered](#alternatives-considered).
3. **A plain source.** Decided on 2026-12-02: in version 0, with the option `--lines NAME`, so that a program which exists is a source as it is. Without it, every source would speak the protocol.
4. **The level.** Decided on 2026-12-02: 2 with limits, and level 3 by `--place`.
5. **The status at a signal.** Decided on 2026-12-02: 0, since a host that was asked to end has done what was asked. `cotl run` gives 128 and the signal's number, for a script that did not finish. A host that a second signal ended at once did not finish its end, and gives 128 and the signal's number as well.
6. **Facts of a source.** Decided on 2026-12-04: none in version 0. A value never waits, and a fact that a program gives would be asked for in the middle of one. What a rule needs of its source comes with the event, in its fields. Since 2027-01-02 the facts that are streams are mounted: a stream is the one kind of fact for which a run waits, in a `for` among its steps and never in the middle of a value.
7. **An element of a command that begins with `-`.** Decided on 2026-12-04: this host refuses none in version 0, as `cotl run` refuses none, and `cotl check` says nothing of one. The question was whether the host refuses an element that was not written in the file and stands before no `--`, and how it knows which were written. A value does not say where it came from, and one that did would be a change of the values of the language, for every host and for what a host keeps. Without that the host has only how an element is written. Were every element refused that is not a written text, an action that is handed its options as a list would be refused with it. Were an element refused that is written as a field of `event`, a `let` before the command would take the refusal away, and two files that say the same would not do the same. So the one who writes the rule says it: `"--"` before such an element, or a `when` that looks at the text where the program takes no `--`, as the guide has both; and `cotl effects` lists each command of a file with the elements that are computed. RFC 0018 asks the same of `cotl run`, and counts it in the forty programs when they are written again: what the count gives is for both hosts.
8. **A source for HTTP.** Decided on 2026-12-04: none in version 0. Decided on 2027-01-02: it is `cotl-http-server`, which speaks HTTP/1.1 and stands behind a reverse proxy. The comparison with FastCGI and SCGI is in [Alternatives considered](#alternatives-considered).
9. **cotty's runner.** Decided on 2026-12-04: `cotty rules run` does not become this host with a program of cotty as the source. Its rules read cotty's facts, and a source gives none. It is a host of its own that is built on the crate of this one, so that the turns of the runs, their waits and what is kept are written once. How much of the two is one is settled when the runner is built, at its step of RFC 0017.
10. **Several sources,** and events of the host's own beside the clock's, as a change of a file. Decided on 2026-12-04: one source in version 0, and no event of the host's own but the clock's. A program that watches is a source: one that watches files gives its lines with `--lines`. Two sources are two hosts. Changed on 2026-12-29: `file.changed` is an event of the host's own as well, since the program that watches files is another on each system and has to be installed, and most uses want no more than that. One source stays.
11. **The zone of `clock.at`, and of a time that is shown.** Decided on 2026-12-02: the system's for both, since a person writes the time of the wall and reads it. The host reads the system's table of zones for it, which `cotl run` does not: it writes a time in UTC. What is worked out, by an example and by `cotl try`, stays in UTC, so that it is the same on every machine.
12. **A time for a call of the source.** Decided on 2026-12-02: none in version 0. A call that the source does not answer holds its run. The host cannot know how long an action of a source may take, and a source that has ended, or that reads no more, fails its calls already. Where a time is needed later, an action of a pack says `within`, as an event does, and such a call fails with `timeout`: that is a change of the format of a pack, and is none of version 0.
13. **Kept values: what the texts left open.** Decided on 2026-12-03, as it is built. The value of a `keep` names no fact and nothing of the file, so that it is one value, which the text says alone; RFC 0017 says so since that day. Until it is set, a kept value is that value as the file has it now, and is not written down. A `set` of a kept value counts a unit for each 64 bytes of what the value counts as, as a text that is made does, so that the work of counting is held to the units of the place. A kept value counts as its name and its JSON. What a run set is written before the run uses an action, where the first text of this RFC said before the end of its turn. The form of the folder is the one in which a value goes from one run to another, and no text that a person reads: it holds a value of any depth, which a text that the reader of cotl reads back does not. A folder with other things is refused. The tool reads a file as `--state` makes the place. Where the folder cannot be written, the host goes on. A host whose folder was written at a place that keeps more may read a value that is more than its own place keeps: it counts the value as what it is, and takes a `set` that makes it no larger, which RFC 0017 says of a `set` that makes what is kept smaller. For that a host says to a run what such a value counts as, which is one more function of a host. A place of `--place` keeps no more for a file than the place `serve`.
14. **Runs that wait: what the texts left open.** Decided on 2026-12-03, as it is built. A run is written down only where it waits for a time and for nothing else, and where its host holds nothing that ends with it: so a run that started a program ends with the host, as every run does where the place does not keep. A column counts bytes. The hashes are those of the rule's file and of every file that it uses, whether the run stands in that file or not. A run is written once where it begins to wait, and what a `wait until` counted while it looked is not kept. Once a run goes on it is written down no longer, so that a host which is killed loses a run and never does a step twice; for the same reason a run is written before the kept values of a file that it uses. At a signal, and at the end with the source, a run that is written down stays, where a run that is not written is ended with its deferred steps; what waited its turn behind it is let go. A host that starts lets a `wait until` look at once, and says on the standard error of each run that it lets go. Each wait is a writing of the file of state as a whole, made sure of on the disk, and the action after it is one more. A kept run timed the two ([What a wait takes where the host keeps](https://nowa.im/cotty/evidence/2026-12-what-a-wait-takes-where-the-host-keeps/)): 0.9 to 1.7 ms on a laptop's disk for a file of state up to 64 KiB, and 7.3 to 8.2 ms with 8 MiB of kept values in the file, which are written each time though the wait changed nothing of them. On another machine's disk the two took 18.2 to 24.6 ms for a file up to 64 KiB. The host does nothing else while it writes. The runs stay in the file of the kept values in this form of the folder: for a rule that waits seconds or longer a wait takes a millisecond or two on the first disk and 18 to 25 ms on the second, and a file of their own for the runs is looked at again where the form of the folder changes.
15. **A host that works its runs out: what the texts left open.** Decided on 2026-12-03, as it is built. The source is told that nothing was answered, so that what was worked out with every action giving `none` moves nothing, and the answer that was worked out is printed as the line of the protocol. The folder of `--state` is read and not taken, so that a person can work new rules out against what a host that runs has kept. This host had no `--assume` then: an action gave `none`. The events of the clock come at their times.
16. **The lines of `--json`.** Decided on 2026-12-03, as it is built. Five kinds, as [The command line](#the-command-line) has them. A condition that failed is of the kind `run`, as a run that failed is. A run that waited and is let go is of that kind too. What `out.error` and a started program write is left as it is, so the standard error is lines of JSON alone only where the rules write nothing there.
17. **The rest of goal 6.** Decided on 2026-12-03: the budget stays unmet beside jq, as goal 6 says, and none of the three things below is done, since each changes the values of the language or which failure a text gets, for a few microseconds of an event. The host is behind jq by 0.1 to 3.5 µs for an event that comes alone, and the kept run says what that is made of: for an event the host asks for memory 91 times where jq asks 24 times. Three things would take from it, and none is built. The line of an event read into its record in one pass, where it is read as JSON and the record made from that: it changes which failure a text gets that is too large and is no JSON as well, since the limit would be found while the text is read. A text held as one piece of memory, where it is a holder and its bytes: a change of the values of the language, for every host. A run that is made with less. Or the budget stays unmet beside jq, and the RFC says so, as it does now.

## Implementation

In this order, each step with its tests:

1. Rules in the language's crate: a rule in the form that is run, in the reference and in the engine; `event`, answers and their joining; the examples of a rule, its effects, and `cotl try` with `--event`. Built.
2. The host: many runs that take turns, the clock's events, a plain source, `mode`, `held` and `every`, what the host says, and its end. Built, with `--trace` and `--place`.
3. The protocol: `hello`, the watches, events with answers and their times, and calls. Built.
4. State: `keep`, and the runs that wait. Built, with `--state` and its folder.
5. `--dry-run` and `--json`, the fuzz target, the two kept runs, and the page of the guide. `--dry-run`, `--json`, the fuzz target and the page of the guide are built, and the kept run of goal 6 is done. The run of a day is done as well: it ended on 2026-12-04.

## Revisions

- 2026-12-04: the day beside a source was run and collected, and the verification and the fifth step of the implementation say what it found ([A source for a day](https://nowa.im/cotty/evidence/2026-12-a-source-for-a-day/)). The fourteenth open question has the time of the two writings on a second disk, which is sixteen to twenty times that of the first ([What a wait takes where the host keeps](https://nowa.im/cotty/evidence/2026-12-what-a-wait-takes-where-the-host-keeps/)). Nothing of the host is changed by either. One thing is put to the maintainer: a rule that sets a kept value at every event writes the file of state once for each, about 12 ms on the second disk, and one writing for all the lines that the host read from its source at once would make that less.
- 2026-12-05: the maintainer decided what the line of 2026-12-04 put to them, and it is built. The rule is written first: invariant 8, and the lines on state in [Format and semantics](#format-and-semantics), say that no action is used and no answer is said while what stands behind it is not in the folder, and that between two such moments the host writes the folder once. The host takes the lines of its source a few at a time, 64 at most, does the turns that they set off, writes the folder, and then says the answers in their order; the first text had a writing at the end of each turn, before the next line was read. A run that begins to wait is written in the same writing, and a run still has the folder written before it uses an action. With it, the check of three parts of 5 s on the second disk, which had 3,092 late answers to 4,841 jobs, has none to 5,196, and the same parts on the first disk and six parts of 20 s on the second have none, as before ([A source for a day](https://nowa.im/cotty/evidence/2026-12-a-source-for-a-day/)). The answers that wait for the writing are held in one text that keeps its room from one writing to the next, and with them what the host holds with no file behind it rose by 180 KB over a run of ten minutes, to 740 KB, where the host before it rose by 164 KB, to 696 KB. The verification has that check and two tests, and a new drawback says that an answer waits for the disk. Of the same day, with the revision of RFC 0018 for a program that the host cannot end: such a program is named on the standard error of this host and left, which invariant 6 and a line of [Format and semantics](#format-and-semantics) say; the status of the host is not changed by it.
- 2026-12-05: a file of rules may say its place in its first line, with the revision of RFC 0017 of the same day ([cotl](https://nowa.im/cotty/architecture/cotl/)). `place serve`, or the file of a place, with `pack "FILE"` or `lines NAME` after it, says what `--place`, `--pack` and `--lines` say, and the host takes from the lines of its files what the command line leaves out. The files of one host are read at one place: a line that says otherwise than the command line or than another file's line, or that names what this host does not take, is `not_here`, and the host does not start. Two lines of [The files](#the-files), a sentence of [The command line](#the-command-line) and one of [The tool](#the-tool) say it.
- 2026-12-05: the known implementation has all five steps.
- 2026-12-21: the option that works every run out is written `--dry-run`, where it was `--dry`, with the revision of [RFC 0018](0018-cotl-run-a-host-for-everyday-scripts.md#revisions) of the same day, which has the reason. The old spelling is not read. The maintainer has not confirmed this revision.
- 2026-12-21: the name of `--lines` is said as the tool takes it: words of small letters, digits and `_`, each beginning with a letter, with dots between them. The text had "a name of RFC 0017", which may have capital letters, and the tool refuses those. The events of the packs are all written so, and a narrower name can be opened later with no file changed. The maintainer has not confirmed this revision.
- 2026-12-24: `cotl serve --dry-run` takes `--assume`. A scene of events could be played to a rule from a file, with `cat` as the source, and every action gave `none`, so the steps behind an answer could not be seen. Twenty-two agents in two measurements wanted to play one. The maintainer confirmed this revision on 2026-12-24.
- 2026-12-24: the place has `script.tool`, and the line of a failed run has the errors that its step kept, with the revisions of [RFC 0018](0018-cotl-run-a-host-for-everyday-scripts.md#revisions) of the same day ([The place](#the-place), [The command line](#the-command-line)). With `--json` the errors are a field, since raw text between the lines would be no JSON, and they are cut to their end, where a program says why it ended. The maintainer confirmed this revision on 2026-12-24.
- 2026-12-25: `cotl run` speaks the protocol of this host with a program that gives a script its actions, and this host passes over the field `program` of a pack ([The protocol](#the-protocol)). A line `place serve` goes with `--place FILE` ([The files](#the-files)), and the tool tells a place of this host from one of `cotl run` beside `--pack` ([The tool](#the-tool)). It goes with the revision of [RFC 0018](0018-cotl-run-a-host-for-everyday-scripts.md#revisions) of the same day. The maintainer confirmed this revision on 2026-12-25.
- 2026-12-25: a call of an action of the source fails where its answer passes a limit, where the line of the answer is too long or no text, and where the source has ended while something that it started holds its output ([The source](#the-source), [The protocol](#the-protocol)). In each of these cases the call waited for an answer that could not come any more. The maintainer confirmed this revision on 2026-12-25.
- 2026-12-26: what this page says of rules, waits and state is a crate of its own, `cotl-rules`, on which `cotl serve` is built ([The rules in a program of one's own](#the-rules-in-a-program-of-ones-own)). A program that has `cotl-core` built in had the language and no way to set off a rule with `held` or `every`, or to let one wait: that was written once, inside `cotl serve`, together with its files and its programs, and each host would have written it once more. With it the time that the machine slept counts as passed for every wait. `cotl serve` reckoned by a clock that stands still meanwhile, so an `every 1h` on a laptop came late by the time that its lid was closed, while a host that was started again counted that time. The maintainer confirmed this revision on 2026-12-26.
- 2026-12-26: a folder of `--state` has the form 1, in which each of its files is a state as `cotl-rules` writes it, and one of the form 0 is read still ([State](#state)). The numbers of the two forms of a state stand in the file itself now, so that runs in another form are let go and the kept values stay. The maintainer confirmed this revision on 2026-12-27.
- 2026-12-27: a time that a source or the program of a pack says is a time in the rule and in the script ([The protocol](#the-protocol)). A pack could say so of a field, and the check then let `event.at.hour` pass, while the host handed over the text as it stood in the JSON, so that the run failed there. `cotl-rules` has a pack with its two events of the clock ([The rules in a program of one's own](#the-rules-in-a-program-of-ones-own)). The maintainer confirmed this revision on 2026-12-27.
- 2026-12-27: three ends that a review of the crates found. A wait that another host began ends at the time that was written also where the clock of the system is set meanwhile. A machine without a clock of its own starts with a time that is long over and has it set once it has asked the network, and what was left was reckoned once, at the start: a wait of an hour then went on for as many days as the clock had been behind. Where a source had ended, the deferred steps of a run that was ended for it had no end of their own, and a program in one of them held the host; they have the time that they have at a signal ([The source](#the-source)). And a program with `cotl-rules` built in is refused where two files would have one state, and can say that it has a state and cannot read it ([The rules in a program of one's own](#the-rules-in-a-program-of-ones-own)). The maintainer confirmed this revision on 2026-12-27.
- 2026-12-28: `cotl-rules` keeps a run that waits for a call that outlasts its host ([The rules in a program of one's own](#the-rules-in-a-program-of-ones-own)). It asks the host before each call, gives such a call a ticket, and says after a start which calls are still waited for. Nothing changes for `cotl serve`. [State](#state) says as well what was left unsaid: while the folder cannot be written, a host that is killed leaves steps that are done a second time. The maintainer confirmed this revision on 2026-12-28.
- 2026-12-28: a `held` and a `wait until` look again as soon as a run sets a kept value to something else ([The rules in a program of one's own](#the-rules-in-a-program-of-ones-own)). Until now they did so only at the word or the interval of the host. `cotl serve` missed a value that changed and changed back within 100 ms, and at a host without an interval a `held` did its steps though its condition had long ended. The maintainer confirmed this revision on 2026-12-29.
- 2026-12-29: the place `serve` mounts the fact `env.names` as well, which the pack `env` has since that day ([RFC 0017](0017-a-language-for-rules-and-steps.md#the-standard-packs)). The maintainer confirmed this revision on 2026-12-29.
- 2026-12-29: a host starts an action of a file with `cotl-rules`, and stops one run ([The rules in a program of one's own](#the-rules-in-a-program-of-ones-own)). Until now only an event could set something off there. A host that ran the program of an agent, or waited for something in its place, had to write anew what the scheduler does for rules: waits, the state, calls that outlast it, and the end. `end` was for all runs at once, so that a host could not end one alone. What a run is called by its host stands in the state with it, since the numbers of runs begin anew with each host. The maintainer confirmed this revision on 2026-12-29.
- 2026-12-29: `cotl try --events` plays a row of events to rules by a clock of its own ([Events played by their times](#events-played-by-their-times)). Until now one event at a time could be tried, and `cotl serve --dry-run` took a row of them without their times, with every wait over at once: what a rule does while a run of it still goes on showed only at a real source. A call can take a time there, so that `mode` can be seen at work. `cotl-rules` tells a host that asks which rules an event did not set off, and why. The maintainer confirmed this revision on 2026-12-29.
- 2026-12-29: `cotl serve --record` records all that the rules go by, and `cotl try --events` plays it ([Recording](#recording)). When rules did something wrong while nobody watched, a few lines on the standard error were all that was left: which event had come and what was read, nobody could tell, and rules that were changed could not be tried in the same situation. A recording has the form of `EVENTS`, which people write by hand, so it can be cut down and kept as a test. `EVENTS` gains what calls and streams give, a host that comes late, a clock and a zone that change, and the end of the host. Each `wait until` and each `held` now look again at the same time. The maintainer confirmed this revision on 2026-12-29.
- 2026-12-29: a source says with `cancel` that it needs an answer no more, and the line of an answer says how many rules gave no judgement ([Events and rules](#events-and-rules)). Until now a program that a rule had started for an asker who had gone went on to its end, and took a place of the rule's `mode`. And where a rule was busy, failed or late, or the event was refused, the line was the same as where no rule had anything against it. The version of the protocol stays. The maintainer confirmed this revision on 2026-12-29.
- 2026-12-29: the host sets off `file.changed` itself ([Files that change](#files-that-change)). To act at a change took a program that watches as the source, another one on Linux than on macOS, and none of them knows the other files that editors write. It takes the place of `cotl run --stay`, which was planned: that would be a second host that stays, with other rules for its end and its state. The maintainer confirmed this revision on 2026-12-29.
- 2026-12-30: a pack that the host gained after 0.1.0 gives way to that of a source ([The place](#the-place)), as [RFC 0018](0018-cotl-run-a-host-for-everyday-scripts.md#packs-from-a-program) has it for a script. A source whose pack is called `ask` was taken by 0.1.1 and would have been refused. The maintainer confirmed this revision on 2026-12-30.
- 2026-12-30: four points of `file.changed` that were found when it was built ([Files that change](#files-that-change)). A link is what it leads to. A rule that names the event several times has one event for all of its patterns, and `just` tells such an event from another in a recording ([Events played by their times](#events-played-by-their-times)). A source that has an event of this name keeps it, so that a pack which an earlier version read is read as before. And only where the folder goes that a pattern names does the host say so, since folders below it come and go as files do. The maintainer confirmed this revision on 2026-12-30.
- 2026-12-30: what changes while a run of the rule goes on is joined to the next event ([Files that change](#files-that-change)). The maintainer confirmed this revision on 2026-12-30.
- 2026-12-30: when the host says that a rule may set itself off is told by what each of the five runs came during ([Files that change](#files-that-change)). The text spoke of five runs in a row, and with `mode queue` a run of another event may stand between two of them. The words are mended, and the host does what it did. The maintainer confirmed this revision on 2026-12-30.
- 2026-12-30: bytes at this host ([The protocol](#the-protocol)). Where a pack says that something is bytes, the lines have a text in base64. The form of the state folder is `cotl state 2`. They come with the kind `bytes` of [RFC 0017](0017-a-language-for-rules-and-steps.md#the-language-values), and with 0.2.0. The maintainer confirmed this revision on 2026-12-30.
- 2027-01-01: It is said that a name written as a call in `facts` is that call as a whole, and what an `--assume` with arguments does in a play ([Events played by their times](#events-played-by-their-times)). The maintainer confirmed this revision on 2027-01-01.
- 2027-01-01: The fact `script.here` (see [The place](#the-place)). A file that was taken with `use` could not tell its own folder, so it could not read what lies beside it unless the script that used it handed it the path. The maintainer confirmed this revision on 2027-01-01.
- 2027-01-02: The uses of a call with `parallel` are done by other threads of the host ([The place](#the-place)). They took turns in the run, and a rule that computes much held up every other. A host that records, works its runs out or replays them keeps them in turns. To run the rules themselves on several threads was not chosen: what a recording says of the order of events and of kept values would hold no longer. The maintainer confirmed this revision on 2027-01-02.
- 2027-01-02: Bytes can follow the line of a message as they are, where the source and the host both say so ([The protocol](#the-protocol)). In base64 they take a third more, and each side works them over once. Where a pack says nothing of bytes, and where one side does not say that it can have them, nothing changes. The maintainer confirmed this revision on 2027-01-02.
- 2027-01-02: the pack of a source may have facts that are streams, and a rule goes through them ([The protocol](#the-protocol)). Until now no fact of a source was mounted, so a rule had what its source knows only with an event or as the one value of a call, and a large result could not come part by part. The other facts stay out: a value never waits for another program. The version of the protocol stays. The maintainer confirmed this revision on 2027-01-02.
- 2027-01-02: The pack `http` of RFC 0018 is mounted here as well ([The place](#the-place)), so a rule asks over the network without another program. The text said of the host that it opens no socket. It says now that it listens on no port, and asks only where a rule does. The maintainer confirmed this revision on 2027-01-02.
- 2027-01-02: A source for HTTP comes with cotl, `cotl-http-server` with its pack `http_server` ([The source for HTTP](#the-source-for-http)). Until now whoever wanted rules for requests of HTTP had to write a listener first. It speaks HTTP/1.1 and stands behind a reverse proxy. The host still listens on no port. The protocol gains one thing: in `watches` the host says how long a text of its place may be ([The protocol](#the-protocol)), since a source that said `bytes` and writes a longer line is taken as ended. The maintainer confirmed this revision on 2027-01-02.
- 2027-01-03: The `--place` of a command line may raise the numbers of `limits` ([The place](#the-place)), by the same rule as in the revision of RFC 0018 of this day. The text says as well that `units` and `calls` may be any number. The host always took that, and the text had only that a place of level 3 may leave them out. The maintainer confirmed this revision on 2027-01-03.
