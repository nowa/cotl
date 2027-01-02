# cotl serve on one page

`cotl serve FILE ... [-- PROGRAM ...]` stays, takes events, and sets off the rules of files of
cotl. Its events are the clock's, files that change, and those of one program that it starts,
the source. The language, with its rules, is on the page of `cotl guide language`, and the
steps of a rule use what a script uses, on the page of `cotl guide run`. `cotl describe place
serve` lists every name.

```cotl file=journal.cotl
place serve lines journal

# Shows an error of the journal on the desktop. Twenty may wait, and what comes past that is
# passed over.
on journal mode queue 20 when event.PRIORITY in ["0", "1", "2", "3"] {
  proc.run ["notify-send", "--", event.SYSLOG_IDENTIFIER ?? "journal", event.MESSAGE]
}

# Says each hour that the host is there.
on clock.tick 1h {
  out.print f"{clock.now}: watching the journal"
}
```

```text
cotl check journal.cotl
cotl serve journal.cotl -- journalctl -f -o json
```

The first line of the file says where it is read: at the place `serve`, with a source whose
lines are events of the name `journal`. So `cotl check`, `cotl serve` and an editor read it
alike, with no option.

## The command line

```text
cotl serve [--trace] [--json] [--record FILE | --dry-run [--assume NAME=VALUE]...] [--place FILE] [--state FOLDER]
           [--lines NAME | --pack FILE] FILE ... [-- PROGRAM [ARGUMENT ...]]

--lines NAME     the program is a plain source: each line that it writes is an event of this name
--pack FILE      the program gives the pack of this file, and speaks the protocol below
--state FOLDER   the place keeps: `keep`, and the runs that wait, in this folder
--place FILE     the place of a file: it may have less than `serve`, the level 3, any `units` and
                 `calls`, and higher `limits`
--trace          prints each rule when a run of it begins, and each call before it is done
--json           what the host says on the standard error, as lines of JSON
--record FILE    writes all that the rules go by into FILE, for `cotl try --events` to play
--dry-run        works every run out and does nothing: prints each call and each answer
--assume NAME=VALUE   what an action or a fact gives in a dry run, as with `cotl run`
```

- The program after `--` is started as an element of a command is: by its name, with each
  argument as it is, and no shell. It needs `lines` or `pack`: in the first line of a file,
  or as the option.
- What the first line of a file says needs no option: `place serve lines NAME` for `--lines
  NAME`, `place serve pack "FILE"` for `--pack FILE`, and `place "FILE"` for `--place FILE`,
  each path from the folder of the file. The files of one host are read at one place, so
  one of them may say it for all. A line that says otherwise than an option, or than the
  line of another file, is an error, `not_here`, and nothing is started. Where the line is
  `place serve`, `--place FILE` is the place instead.
- With no `--`, the host serves the clock and the files that change.
- Where a file has an error, nothing is started, and the status is 2.

## The events

- **The clock.** `on clock.tick 5m` is set off each time that duration has passed, the first
  time one duration after the host began. `on clock.at "08:30"` is set off at that time of
  each day, in the zone of the system. `event.time` is the time. A time that passed while the
  host did not run is not made up for.
- **Files that change.** `on file.changed "src/**/*.rs"` is set off when files that fit the
  pattern, one as that of `file.glob`, are made, written, renamed or removed. `event.paths` has
  their paths, of which one may be gone, and `event.time` the time. What changes within 50 ms is
  one event. The folder before the first `*` has to be there when the host begins. What changes
  while the rule's run goes on is gathered, and sets the rule off once when it has ended, in no
  order to count on. `mode restart` ends that run instead, and the next has its paths as well.
  A file that the rule writes sets it off again where it fits the pattern, so watch `src`, and
  not the folder that the rule writes to.
- **A plain source,** with `lines NAME`. A line that is a JSON object is the fields of the
  event, and any other line is the event `{line: TEXT}`. The name is words of small letters,
  digits and `_`, each beginning with a letter, with dots between them. Such an event takes no
  answer.
- **A source with a pack,** with `pack "FILE"`. The pack names its events, what a rule may ask
  each for, the answers that each takes, and the actions of the source. They are used as the
  host's own are.

## A run

- This place is of level 2: no `while`, and no action or function that reaches itself. A run
  has 10,000,000 units of work between two waits and 10,000 calls, and fails with `limit` past
  either. A call is a use of an action of a pack; to read a fact is none. A service that needs
  a `while` asks for level 3, with `--place FILE`.
- For larger data, raise `limits` and `units` together, in the file of `--place`: to take in
  and go through data counts units. `cotl guide run` says how such a file is made, here from
  `cotl describe place serve --json`.
- A rule may go through a stream: the lines of a file, or those of a program that it started.
  A `wait` inside such a loop does not begin the units anew, so the loop ends at the limit at
  the latest. What has no end is for a source: each line is an event then, with limits of its
  own.
- The steps use the facts and the actions of `cotl run`, with the same failures, but for
  seven: `script.input`, `script.bytes`, `script.lines`, `script.terminal`, `ask.confirm` and
  `ask.text` are not here, as a rule has no standard input and no terminal, nor is
  `script.fail`, as a rule fails with `fail`.
  `script.path` and `script.dir` are of the file in which the rule stands, and
  `script.here` is the folder of the file in which it is written.
- What an event carries comes from outside. Where it becomes an element of a command, write
  `"--"` before it, as the first example does, so that a text which begins with `-` is no
  option of the program. For a program that takes no `--`, let the `when` look at the text
  first: `when not (event.unit starts "-")`.
- A run that fails ends no other run and does not end the host. It is one line on the standard
  error, `FILE:LINE: failed: CODE: MESSAGE`. Where the step that failed kept the errors of its
  program, with `errors="keep"`, they stand before it, and with `--json` in the field `errors`.
- A `when` that fails does not hold, and the host says so.
- The runs take turns at their steps, and what they wait for goes on side by side. A `set` of
  a kept value is whole before another run goes on. Read and change the value in that one
  `set`, after the step that waits, as `set sent += 1`: what a `let` read before the wait is
  old by then, and to write it back undoes what other runs set.
- `mode` says what an event does that comes while a run of its rule goes on: `single`
  (nothing), `restart`, `queue N`, `parallel N`. A rule for an event that takes an answer is
  `parallel 64` without one, and every other rule is `single`. With `mode single` a request
  that comes meanwhile is answered with nothing, so a rule that denies something lets it
  through. So is one beyond the 64. `busy` in the answer counts the rules that passed it over:
  who asks before it acts takes any count but 0 as undecided, not as leave.
- A run that computes long holds the others up. Write what computes as an action of the file
  and use it with `each X in LIST parallel N`, also for one element: such uses are done on
  other threads, and the other runs go on. They have the units and the calls of their run
  together. An action that has a `wait`, or uses an action of the source, takes turns in the
  run. For more than the units of a run, let the rule start a script:
  `proc.read [script.tool, "run", f"{script.dir}/heavy.cotl"] as said`.
  Where the rules fill one core, start several hosts, each with a `--state` of its own, and
  send all events of one key to the same host. A rule of the clock runs in each of them.
- A program that a run began with `proc.start` is ended when that run ends. A program that a
  run starts has no standard input, unless `input=`, `from=` or `input_open=true` gives it one.
- `out.print` writes on the host's standard output, and `out.error` on its standard error.

## A source that takes answers

A program that wants an answer gives a pack: a file of JSON with its events, what each is
asked for, the answers that it takes, and its actions.

```json pack=hooks
{
  "pack": "hooks",
  "version": 1,
  "actions": [
    {"name": "http.send", "description": "Writes a line to the one who asked.",
     "main": "text", "effect": ["sends"],
     "params": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}}
  ],
  "events": [
    {"name": "http.get", "description": "A request came.", "asked_for": {"type": "string"},
     "fields": {"type": "object"}, "within": 10,
     "answers": [
       {"name": "respond", "main": "status",
        "params": {"type": "object",
                   "properties": {"status": {"type": "integer"}, "text": {"type": "string"}},
                   "required": ["status"]}}
     ],
     "combine": "first"},
    {"name": "http.post", "description": "A request with a body came.", "asked_for": {"type": "string"},
     "fields": {"type": "object"}, "within": 10,
     "answers": [
       {"name": "respond", "main": "status",
        "params": {"type": "object",
                   "properties": {"status": {"type": "integer"}, "text": {"type": "string"}},
                   "required": ["status"]}}
     ],
     "combine": "first"}
  ]
}
```

```cotl file=hooks.cotl
place serve pack "hooks.json"

# A request is let in when it carries the token of this machine. A request without the
# header fails the condition, and a condition that fails does not hold.
fn signed(request) = env("HOOK_TOKEN") != none and request.headers["x-hook-token"] == env("HOOK_TOKEN")

on http.get "/health" => respond(200, text="ok")

# Puts the site of this folder in place. One at a time, and three may wait.
on http.post "/hooks/deploy" mode queue 3 when signed(event) {
  if event.json.ref != "refs/heads/main" {
    return respond(202, text="not the main branch")
  }
  http.send "building"
  proc.run ["git", "pull", "--ff-only"] within=30s
  proc.run ["systemctl", "--user", "restart", "site"] within=15s
  return respond(200, text="in place")
}
example {event: {headers: {"x-hook-token": "t"}, json: {ref: "refs/heads/main"}}, env: "t"}
  gives {answer: "respond", status: 200}
example {event: {headers: {}, json: {ref: "refs/heads/main"}}, env: "t"} gives []
```

```text
cotl serve hooks.cotl -- hooks-listener 127.0.0.1:8080
```

Requests of HTTP need no program of yours: `cotl-http-server` comes with cotl, and its pack is
`http_server`. `cotl-http-server --pack > http_server.json` writes the pack, and
`cotl-http-server --help` has its options:

```cotl file=service.cotl
place serve pack "http_server.json"

on http_server.request "GET /users/{id}" => respond(200, json={id: event.params.id})
```

```text
cotl serve service.cotl -- cotl-http-server 127.0.0.1:8080
```

An event has `method`, `path`, `params`, `query` (a list for each name), `headers` (names in
small letters), `body` and `from`. `{name}` is one segment and `{name...}` the rest. An answer
is `respond(STATUS, text=…)`, or with `json=`, `bytes=` or `headers=`. It has no TLS and stands
behind a reverse proxy.

What holds for every pack of a source:

- **A type** in a pack is a JSON Schema, of which cotl reads `type`, `properties`, `required`,
  `additionalProperties`, `items`, `enum`, `const`, `anyOf`, `oneOf`, `minimum`, `maximum`,
  `minItems`, `maxItems`, `format` and `description`, and of a parameter itself `effect`: the
  words that a use has only with that argument, as `cotl effects` lists them. It passes over the
  rest, as `pattern`: the source looks at what it is given.
- **An address** is a parameter with `"format": "uri"`. A place file with
  `"hosts": ["api.example.com", "*.example.org", "127.0.0.1:*"]` lets each such parameter reach
  these hosts and no others: a written one that is not in the list is an error when the file is
  read, and a computed one fails its step with `refused`.
- **What an action does** is its `effect`, in words of yours, and `[]` where it does nothing
  outside the file. Without the field `cotl effects` lists each use with `effect unknown`.
  `cotl check --pack FILE` names what a pack leaves out, and each field that is not read.
- **What an event is asked for** stands after its name: `on http.post "/hooks/deploy"`. What
  the value means is the pack's.
- **An answer** is written as a function is, with the answer's first parameter without its
  name: `respond(200, text="ok")`. A rule answers with `=>` or with `return`. A run that ends
  without `return`, and a rule that is not set off, has answered nothing.
- **Several rules of one event are each set off,** and the pack's `combine` says whose answer
  counts: `"first"`, the first rule in the order of the files and the lines that answers; or a
  list of the answers' names, in which the one that stands earliest wins.
- **`within`** of an event is the seconds for which the host waits for answers. The run goes
  on after that, and what it answers then is dropped.
- **No answer is no.** A rule that lets something through is not set off when its condition
  fails, as when a header that it reads is missing: so nothing is answered, and a source for
  such rules takes no answer as a refusal. Write a service with rules that let through, each
  with what it needs in its own `when`.

## State

- With `--state FOLDER` a file may have `keep`, and what a rule sets of such a value is there
  for the runs after it and for the host that is started next. Without it, a `keep` is an
  error when `cotl serve` reads the file. `cotl check` reads a file of this place as a host
  with `--state` does, and so takes a `keep`.
- A run that waits for a time, in `wait`, `wait until`, `held` or `every`, is written down in
  the folder, and the host that is started next goes on with it. A run that waits for a
  program, or that started one, ends with its host.
- What a run set is written before the run uses an action. So a rule that sets and then calls
  has kept by the time it calls.
- What a rule set is written before its answer is said, too: a source that has read an answer
  finds what the rule had set, also with the host that is started next. The host writes the
  folder once for the events that came together, and then says their answers.
- One host uses a folder at a time.

```cotl file=build.cotl
place serve lines build

keep failures = 0

# Builds what was pushed, and says so after three failures in a row.
on build mode restart {
  proc.run ["make", "site"] within=5m else {
    set failures += 1
    if failures >= 3 { proc.run ["notify-send", f"the build failed {failures} times"] }
    fail failed
  }
  set failures = 0
}
example {event: {branch: "main"}, failures: 2} gives ["proc.run"] keeps {failures: 0}
```

## Known before it starts

The files stand first. Each says its place in its first line, so the three commands read it
as this host does. For a file without the line, `--place serve` says so, with `--lines NAME`
or `--pack FILE`.

```text
cotl check hooks.cotl                                     # reads the files and works the examples out
cotl effects build.cotl                                   # what each rule may start, write and read, and from what
cotl try hooks.cotl:10 --assume env='"t"' \
    --event '{"headers": {"x-hook-token": "t"}, "json": {"ref": "refs/heads/main"}}'
                                                          # works the rule of that line out with an event;
                                                          # a rule on several events takes the first, or the
                                                          # one of --assume event_name='"clock.at"'
cotl serve --dry-run ...                                  # takes the events of the source and does nothing
cotl serve --dry-run --lines job --assume proc.read='"v1"' hooks.cotl -- cat scene.jsonl
                                                          # plays a scene: each line of the file is an event
cotl try --events row.jsonl hooks.cotl                    # plays events that have a time each, by a clock of its
                                                          # own: see below
cotl serve --record night.jsonl ...                       # does all as without it, and writes such a row down
```

```text
on http.post "/hooks/deploy": set off
when signed(event)
read env("HOOK_TOKEN") = "t"
used 19 of 10,000,000 units
hooks.cotl:14: http.send "building"
hooks.cotl:15: proc.run ["git", "pull", "--ff-only"] within=30s
hooks.cotl:16: proc.run ["systemctl", "--user", "restart", "site"] within=15s
gives {answer: "respond", status: 200, text: "in place"}
used 29 of 10,000,000 units, 3 of 10,000 calls
```

The lines after the head are the condition and what it read: each fact, as a file writes its
use, and each kept value of the file, with what it was. The first 1,000 are listed. What the
condition counted toward the limit of the place is on the line behind them. Without
`--assume env=...` the line is `read env("HOOK_TOKEN") = none`, and the rule is not set off:
a fact that is not assumed is the empty value of its type. `--assume 'env("HOOK_TOKEN")="t"'` is
for that variable alone, and a trial that reads another one ends there. The last line has what the run
counted toward the limits of the place, where a wait begins the units anew.

**Events by their times.** What goes wrong in rules is mostly a matter of time and order.
`cotl try --events` plays a row of events by a clock of its own, and an hour takes no time.
Each line has `at`, the time from the beginning, and an `event`, `facts`, or what a call of an
`action` takes and gives. The last may have `at` alone, and says how long the play goes on:

```text
{"at": "0s", "action": "proc.run", "takes": "15s"}
{"at": "10s", "event": "job", "fields": {"name": "build", "ok": false}}
{"at": "12s", "facts": {"env(\"CI\")": "yes"}}
{"at": "5m"}
```

It prints each thing with its time, also why an event did not set off a rule: the condition
with what it read, or the runs that go on. `cotl help try` has it in short.

**What a host did, once more.** `cotl serve --record night.jsonl FILE ... -- PROGRAM` writes
such a row: the events, the facts that were read, what each call gave, and the time. With the
same rules `cotl try --events night.jsonl FILE ...` has each run and each call as it was. With
rules that were changed it shows what they do in the same situation, and marks a call that the
recording does not have. To keep a part of it as a test, take `files` out of the first line.

## The end and the status

- When the output of the source ends, the host takes no more events, lets each run have its
  turns until it ends or waits, and ends: with status 0 where the source ended with 0, or
  still ran 5 s after its input was closed and was ended by the host, and with 1 otherwise.
  The deferred steps of the runs that it ends then have 15 s, as at a signal.
- At the signals INT, TERM and HUP the host ends each run, with its deferred steps, ends the
  source, and ends with status 0. A run that is written down where it waits is not ended.
- Status 2: nothing was done.

## Writing a source

A source with a pack speaks in lines of JSON, each an object with `kind`: it writes them on
its standard output, and reads the host's on its standard input.

```text
source  {"kind": "hello", "protocol": 0, "pack": "hooks", "version": 1}
host    {"kind": "watches", "watches": [{"watch": 1, "name": "http.get", "asked": "/health"}, {"watch": 2, "name": "http.post", "asked": "/hooks/deploy"}]}
source  {"kind": "event", "event": 7, "name": "http.get", "watches": [1], "fields": {"path": "/health", "headers": {}}}
host    {"kind": "answer", "event": 7, "answer": "respond", "with": {"status": 200, "text": "ok"}}
source  {"kind": "event", "event": 8, "name": "http.post", "watches": [2], "fields": {"path": "/hooks/deploy", "headers": {}, "json": {"ref": "refs/heads/main"}}}
host    {"kind": "answer", "event": 8, "failed": 1}
source  {"kind": "event", "event": 9, "name": "http.post", "watches": [2], "fields": {"path": "/hooks/deploy", "headers": {"x-hook-token": "t"}, "json": {"ref": "refs/heads/main"}}}
host    {"kind": "call", "call": 1, "do": "http.send", "with": {"text": "building"}, "event": 9}
source  {"kind": "done", "call": 1}
host    {"kind": "answer", "event": 9, "answer": "respond", "with": {"status": 200, "text": "in place"}}
```

That is one session with the rules above, where `HOOK_TOKEN` is `t`. Event 8 carries no
token: its rule is not set off, and nothing is answered. Event 9 carries it: the rule uses
`http.send`, the source says that it is done, and the rule goes on to its answer. A source
that cannot do what a call asks says so instead, and the step fails with that code. Here no
step takes the failure, so the run ends, and nothing is answered:

```text
host    {"kind": "call", "call": 1, "do": "http.send", "with": {"text": "building"}, "event": 9}
source  {"kind": "failed", "call": 1, "code": "not_there", "message": "the client has gone", "final": true}
host    {"kind": "answer", "event": 9, "failed": 1}
```

- `hello` is the first line, within 5 s, with the name and the version of the pack's file.
- `watches` says each event and asked value that the rules name, numbered from 1. An event
  says the watches that it is for; without `watches` it is for every watch of its name.
- `event` of an event is a text or a whole number of the source's choosing, which the answer
  carries. For each such event that takes an answer the host writes one `answer`, also when
  nothing was answered: the line then has no `answer`.
- An `answer` also says how many rules gave no judgement, where there are any: `busy`, whose
  `mode` began no run; `failed`; and `late`, which were not done by the event's `within`.
  `"refused": true` says that no rule had the event, as one that is too large. A source that
  goes ahead where nothing is answered looks at them, since such a line does not say that no
  rule was against it.
- `{"kind": "cancel", "event": 9}` says that the answer is not needed any more, as where the
  client has gone. The host answers with nothing, and ends the runs of the rules that may
  answer: those with `=>` or with a `return` of something. A rule that works for itself goes on.
- A `call` is a use of an action of the pack. The source says `done`, with `gives` where the
  action gives something, or `failed`, with `code`, `message` and `final`.
- A fact of the pack with `"stream": true` is read by a rule as `for row in http.rows("r1")`.
  The host writes `open`, with `stream`, its number, `fact` and the arguments in `with`, and
  then one `next` for each element. The source answers each with an `element` and its `gives`,
  or with `no_more`, which has a `code` and a `message` where the stream fails. At `close` the
  source lets the stream go. No other fact of the pack is there for a rule.
- A value is written as JSON: `none` as `null`, a duration as its seconds, a time as its text.
  Where the pack says `"format": "date-time"` of a text in an event or in what an action gives,
  the rule has a time: `event.at.hour`. Bytes are a text in base64: where the pack says
  `"contentEncoding": "base64"`, the rule has the bytes and gives bytes. A text there that is
  no base64 fails the call with `bad_input`, and an event with one is refused.
- **Bytes as they are**, for an image or an upload, where both sides say so: the source
  `"bytes": true` in its `hello`, and the host in `watches`. A line then has the lengths of what
  follows its line feed, `"bytes": [4]`, and `{"$at": 0}` stands for the first of them where
  base64 would: `{"kind": "event", "name": "cam.frame", "fields": {"image": {"$at": 0}}, "bytes": [4]}`
  and 4 bytes, and then the next line with nothing between. The host writes its bytes so as
  well. A source that reads what a stranger sent should count the bytes and not look for a line
  end. After a line of which the host cannot tell how much follows, as one that is too long, it
  reads no more of the source. `"limits": {"text": 67108864}` in `watches` says how many bytes a
  line may have, and what follows it together.
- When the host ends it closes the source's input, and sends TERM after 5 s.
