---
title: "Embed cotl in your program"
linkTitle: "Embedding"
weight: 40
description: "How a host declares what a file may read, do and hear, and the three ways to give your own program scripts and rules."
---

The language has no input or output of its own. The program that runs a file, its **host**, says what the file may read, do and hear, and it says so as data:

1. **A pack** lists facts that a file reads, actions that it uses, and events that set off its rules. Each has a type, and each action says what it touches: `starts`, `writes`, `reads`, `removes` and so on.
2. **A place** says which packs and names a file gets, which level of the language applies, whether runs outlast a restart, and how much work a run may do.

Because both are data, one `cotl` checks, lays out, dry-runs and lists the effects of files for every host, and serves an editor for them. The form of both is on [Pack and place format](../reference/packs.md).

## Beside your program, in any language

Write a pack for the events and actions of your program, and start `cotl serve --pack pack.json rules.cotl -- your-program`. The two exchange one JSON object on each line; [`cotl serve`](../reference/serve.md#the-protocol) has the messages. Your users then have:

- `cotl check --pack pack.json rules.cotl` and `cotl lsp --pack pack.json`, which know the names and types of your pack;
- `cotl effects` and `cotl try`, to see what a rule may do and what it would do;
- runs that outlast a restart, with `--state`.

Of its facts, your program gives only streams this way, since a value never waits for another program. What a rule has to know comes with the event, in its fields, or from an action of yours that reads: see [A fact or an action](../reference/packs.md#a-fact-or-an-action).

After each change of the pack, run `cotl check --pack pack.json` without a file: it lists the words of your schemas that the language does not hold, as `pattern`. Your program has to look at those itself. It lists the fields that are not read, among which may be a name that is written wrongly. It also names each action that has no `effect`: the list of what a file may do shows a use of it as unknown.

This way needs no Rust, and a rule that fails cannot take your program down.

## Inside a Rust program

`cotl-core` reads a file, checks it and works it out. It has no dependencies, uses no `unsafe`, and does nothing on its own: each action of a run is handed to your code, which does it and gives back the result. It is all that a program needs which starts actions and waits for their answers. For rules take [`cotl-rules`](#rules) as well. Most places of a program of your own take level 2, which has every step but those that may go on without an end.

1. Make a `Place` and the `Pack`s, with `Place::from_json` and `Pack::from_json`, or as Rust code at build time with `cotl_core::ready`. `Pack::not_held` gives the words of a pack that your code has to hold its arguments to, `Pack::not_read` the fields that are passed over, and `Pack::without_effect` the actions of which it does not say what they do.
2. Make a `Host` of them, and read a file with `cotl_core::load`. It does not compute the examples of the file. `loaded.examples` does, and gives a finding for each that does not hold: call it where a person or an agent gives you a new file.
3. Compute a value with `loaded.compute`, list the effects with `loaded.listed`, which gives each use with its sources, or `loaded.effects`, which gives the uses alone, or go through a run step by step with `run.go`. A file whose list would pass its [bound](../reference/limits.md) has none: both give a finding in its place, and a host that shows the list before a run shows that.

What `run.go` gives says what the run asks for, and your answer goes into the next `run.go`, with the number that came with it:

| `Needs::…` | What your program does | The answer |
|---|---|---|
| `Call` | The action, with its arguments. | `Reply::Gave` with what it gave, or `Reply::Failed`. |
| `Wait` | It lets the `time` pass. | `Reply::Go`. |
| `Until` | It watches the facts of the run, and its `limit`. | `Reply::Go` whenever a fact has changed: the value is computed again. `Reply::AtLimit` where the limit has passed since the first time that the step asked. |
| `Next`, `Close` | The next element of a stream, or its end. | `Reply::Gave` or `Reply::Ended`; `Reply::Go`. |
| `Done`, `Failed`, `Stopped` | The run has ended. | None. |

- **A program in which no time passes,** as a game or a filter, sets [`"waits": false`](../reference/packs.md#places) at its place. A file that waits is then an error as it is read, and neither `Wait` nor `Until` comes.
- **The `units` of a place begin anew once a time has passed,** behind a `Wait` or an `Until`. The answer to a `Call` does not begin them anew: a run that never waits has them once, however many actions it uses. `calls` bounds the whole run.
- **A run that has reached a limit** ends with a failure whose code is `limit`. No `else` of a file takes it, and no file gives it itself, so your program can tell it from every failure that the file is meant to have.
- **The list of effects leaves out an action with `"effect": []`.** Where your program shows by the list which of its actions a file can reach, give each of them a word of your own, as `"effect": ["plays"]`.
- **The hosts that a file may reach** are those of [`hosts`](../reference/packs.md#places) at your place, which a parameter with `"format": "uri"` is held to before your code gets the call. Where your code goes on to another address, as by a redirect, ask `place.reaches(address)` first: it gives the failure that the action ends with.

A run asks for a fact in the middle of a value. `Facts::fact` returns it, and until then the run and all else in its thread stand still. An action comes as `Needs::Call`, and your code gives the answer to `run.go` when it is there. So give as a fact only what your program has at hand, and make each read that goes to another program or over a network, or that may take long, an action with `"effect": ["reads"]`, also if it changes nothing. [A fact or an action](../reference/packs.md#a-fact-or-an-action) says how to decide. Where your code does an action at once, as one that only sets a value in memory, the pack may say so with `"waits": false`.

An action like that need not stop the run either. `Facts::act` is asked for each use of an action before the run stops for it: with a result, or with a failure, the run goes on in the same call of `run.go`, and with `None` it stops with `Needs::Call` as before. What the file means is the same both ways, and so are the units and the calls that are counted. An action may be done at once one time and later another, as where the answer is in a cache only sometimes. A run may use many actions so before it gives anything back. A program that has other work gives `None` once in so many uses, or sets `units` at the place.

A `for` over a stream asks for each element with `Needs::Next`. Where your program has the next one at hand, as a line of what it has read already, give it from `Facts::next_element`: the run takes it without the way back to your loop. With `None` the run asks as before, and a program that waits for something else as well gives that after some elements, since a stream may have always one more.

A run that waits can outlast your program. `run.save()` gives it as a text, and `loaded.resume_saved` makes the run again from that text, in another process and with a later version of cotl as well. A file that has changed since, or one that it uses, does not go on with the run: the error says so, and your program lets the run go.

- **Keep with the text what only your program knows.** For a wait, that is the moment at which it is over. For a call, it is a name that you give the call before you begin it: put the text and the name on the disk, and then begin. After a start, look up by the name what became of the call.
- **`run.waits()` says what the run waits for,** with the number that goes with the answer to `run.go`. That number is another one than before, so take it from there. The run does not ask for the call anew: begin it where it was not begun. Where nobody can tell whether it was done, answer with a failure that has the code `lost` and is final.
- **Some runs cannot be put away,** and `save` says which: one that reads a stream, one with several uses side by side, and one that waits for a call of a deferred step. Where the answer may take days, as that of a person, call `save` before you ask for it.

[Rules](../reference/rules.md) has what your program does in which order.

### Rules

`cotl-core` says when a rule's condition holds and what its run asks for. When runs begin, wait, end and are taken up again is the work of [`cotl-rules`](https://crates.io/crates/cotl-rules), so that `held`, `every`, `wait` and `mode` mean in your program what they mean elsewhere. It has no dependency but `cotl-core`, and reads no clock and no file:

1. Make `Rules` of the files, the `Host`, the time zone, and the states that you kept.
2. Tell it what came, each time with the time: `event`, `call_ended`, `next_element`, `facts_changed`, or `time_passed` where nothing came.
3. Take what is to be done with `next_output` until there is nothing more, and do each before the next: a state to keep, a call to begin, an answer to hand over. A call that has ended at once is told with `call_ended` before you take the next, or is done in `RuleFacts::act` and does not come as an output at all.
4. Come back when something else comes, and at `wake_at` at the latest.
5. End with `end`, which lets the runs that are kept stand for the next start, or ends every run with its deferred steps.

A call may wait longer than your program lives, as one that asks a person does. Say so in `RuleFacts::outlasts`, which is asked before each call, where your program can find out later what became of it. The call then comes with a `ticket`, its name, behind the state that holds its run. Note the ticket with the file of the rule before you begin the call, and note the answer before you say `call_ended`. After a start, `Output::Awaits` says each call that a run still waits for, before `next_output` has nothing more for the first time: look it up by its ticket, and begin it where it was not begun. A ticket that you noted for one of the files you loaded, and that was not said by then, is that of a run that is gone.

Your program may start an action of a file itself, beside the rules or with no rule at all: a program that an agent wrote and a person let run, or a wait that your program does for someone. `Rules::start` takes the file, the action, its arguments and a name of your own for the run, and gives the number of the run. The run waits, is kept and goes on after a start as that of a rule does. `Output::Ended` has what its `return` gave. The numbers begin anew with each start of your program, and `Output::Began` says your name for the run, also for one that goes on. How many runs go on beside one another is yours to bound. `Rules::stop` ends one run, also that of a rule, with its deferred steps.

An event may be a question, as whether an agent may run a command. `Output::Answer` says beside the answer how many rules gave no judgement, in `missed`: because another run was in the way, because they failed, or because they were not done in time. Where your program goes ahead when nothing is answered, look at it, since no answer does not say then that no rule was against it. Its `number` says which event was answered, counted from 1 in the order in which they came, where you call two of them alike. When whoever asked has gone, `Rules::cancel` answers the event with nothing and ends what was done for the answer alone.

To show a person what their rules make of events, ask with `Setup::says_why_not` to be told of the others as well: `Output::NotSetOff` says of an event which rule it did not set off, and why. That is its condition with what this read, the runs that go on, or a full `queue`. `Rules::awaited` says what a run waits for, and `State::values` which kept values were set. The times are those that you say, so a program that sets its clock itself plays an hour of events at once, as [`cotl try --events`](../reference/cli.md#events-played-by-their-times) does.

`Output::Circles` says that five runs of a rule were set off by the same elements, each by an event that came while the one before it went on: the rule may set itself off. `Output::Overfull` says that an event which waits lists as much as a list may have, and that the rest is passed over. A host tells whoever looks after the rules, and has nothing else to do.

The files stay those that `Rules::new` was given. For a program that comes while yours runs, make `Rules` of its own, under a name for its file that no other has. Keep the text of the file beside its state, and let both go once its runs have ended.

The uses of a call with `parallel` take turns in their run, unless your program does them in other threads. Say with `Setup::apart` how many of one run it does at a time. `Output::Use` then hands you each of them: pass its `of` to a thread that has loaded the same file at the same place, make the run there with `Loaded::start_apart`, and bring it to its end as any other. Tell how it ended with `use_ended`; a value goes back between the threads as a `Sent`. `Output::EndUse` says that a use is to end, since its run is being ended. All of them count toward the limits of their run together. A program that has runs without `cotl-rules` says the same with `Run::apart_within_limits`, and is handed `Needs::Use`.

Facts are asked of you while a condition or a value is computed. Give your `Facts`, or a `RuleFacts` where a fact differs from rule to rule: it is told which rule asks, and which run.

For the events of the clock, `clock.at` and `clock.tick`, mount the pack `cotl_rules::clock()`: the crate sets them off itself. The pack `cotl_std::clock()` has the fact `clock.now` beside them, which your `Facts` has to give, as [`cotl-std`](https://crates.io/crates/cotl-std) does with `Standard::fact`.

`Standard` gives every variable of the environment and every file that the process may read. A host that lets a file read only some variables holds to its list itself, for two facts: it refuses the other names of `env`, and leaves them out of what `env.names` gives.

A state is given before the call and the answer that build on it. So a program that does things in their order loses nothing that it had promised when it is killed. The time that has passed counts the time that the machine slept: `CLOCK_BOOTTIME` on Linux, and `mach_continuous_time` on macOS.

### The limits of a place

How much a file may take is for your program to say. The sizes of texts, of lists and of files have [defaults](../reference/limits.md), which a place may lower or raise, and the work and the calls of a run are set by the place alone. [Setting the limits](../reference/limits.md#setting-the-limits) has the fields.

- **Units measure work, and not time.** For a condition that is computed at each key, decide how long it may take, measure on the slowest machine that you support how many units that is, and set `units` by it.
- **Take the limits of actions from real data.** Record the events of some time, play them with `cotl try --events`, and leave room for several times the most that one run used.
- **Set `calls` by itself.** It limits what is done outside, as how many messages a rule may send. `cotl effects` says already how often most calls are made at most.
- **Do not lower a limit later.** Rules that ran until then would fail. Where it has to be lowered, play the recorded events first.

### Values and JSON

`Value::from_json` and `Record::from_json` read a text of JSON as `json.parse` does, and `to_json` writes one as `json.text` does. Both take limits: one value may hold the same list many times over, and be small in memory and very long as a text. The limits of `from_json` are those of each text, name, list and object, and not of the whole, which is read to its end first: look at the length of a text that somebody sends you before you read it.

JSON has no times and no bytes. A pack says that a text is one of them: a time with the `format` `date-time`, and bytes in base64 with the `contentEncoding` `base64`. `read_wire` has them back, as `cotl serve` does with the lines of its source:

```rust
let limits = host.place().limits();
let fields = Record::from_json(text, limits)?;
let event = host.event_named("build.done").expect("an event of the place");
let fields = event.read_wire(fields)?;
```

For what an action gave, `host.gives("build.start")` gives the schema, and for a fact `host.fact_type("build.last")`: `schema.read_wire(value)` does the same by it. A text that says no time stays a text. One that is no base64 fails with `bad_input`, and your program refuses the event or lets the call fail: nearly all that takes bytes takes a text as well, so a rule would go on with the wrong thing. A duration is a number of seconds in JSON and stays one. `Time::parse` and `Time::text` read and write one moment, and `Time::fields` gives its year, its hour and the rest in a zone.

The other way `host.params("cam.show")` gives the schema of the arguments, and `schema.to_wire(&value)` has the text of the bytes in it. For an answer there is `event.answer_to_wire(&answer)`, and `Output::Answer` has the name of the event. `to_json` fails on bytes that no schema speaks of. `to_json_marked` writes them as `{"$bytes": "iVBORw=="}`, for a list or a log that a person or a tool reads. Your own actions are handed `Value::Bytes` and need none of this.

A text and bytes are both a text in JSON. A pack with which you speak in JSON has one place for each: `pack.for_wire()` says where one takes both, and `cotl` reads no such pack of a program.

To a person a value is written as a file writes it, or shown as `f"{x}"` shows it: `value.written()` and `value.shown(&zone)`. `written_most` ends at a number of bytes, for a value that a file made. `read_literal` reads a value that is written whole and computes nothing, as a default in the settings of your program; `read_value` works out one that is computed.

`schema.refuses(&value, Taker::Parameter { name: "to", of: "log.add" })` holds a value to what a pack says of an argument, for a value that comes from elsewhere than a file: from a form, or from a command line.

### Errors in the language of your program

A `Finding` and a `Failure` have a code, a sentence in English, and `about`: [the parts](../reference/cli.md#what-an-error-is-about) that the sentence is made of, as the name of the parameter, the kinds that it takes, and its bounds. Choose your own sentence by the code and by `about.why()`, and put the parts in. No part holds anything that a run was given, so the parts may be shown and logged where the message may not: that may write how a text of the data begins.

For a wrong name of your own, as one in a file of settings, a `Nearest` finds the names that are near to it, by the judgment of the checker and with a bound of its work. Have one for all the texts that you read at once, and give it to `load_with` as well.

`Failure::by` says who gave the failure. With `By::Script` a `fail` of the file made it, and its code and its message may be computed from data.

### An update that the user approves

A user who has approved a file does not have to read all of its list again when the file changes. Keep the text that was approved, with those of the files that it uses, and give each of these one name on both sides. Read both texts with the host that you have now, and show what differs:

```rust
let before = approved.listed(&host, "rules.cotl")?;
let now = update.listed(&host, "rules.cotl")?;
let changes = cotl_core::changes(&before, &now);
if changes.is_empty() {
    // The same list: neither a use nor what makes an action fail is another.
}
for change in &changes.uses {
    // `Gone`, `Added` or `Other`, with the use, its arguments and its sources.
}
for change in &changes.fails {
    // `Gone` or `Added`: what decides whether this action or rule fails.
}
```

The rules are those of [`cotl effects --since`](../reference/cli.md#a-list-that-was-approved). Where nothing differs and the texts are not the same, say that as well: a condition, a number or the order of the steps may be another.

Read with one host, the two lists do not show what changed in a pack. Of your own packs, tell the user yourself. Where a file brings its pack along, as a plugin may, keep the pack with the text, and read each text with a host that has its own: a pack that now says `starts` in place of `reads` is then a difference.

### Versions

The playground of this site is such a program, built for WebAssembly. [`cotl-core`](https://crates.io/crates/cotl-core) and `cotl-rules` are on crates.io. Their interface stays while versions begin with 0.2, so your manifest says `cotl-core = "0.2"`: [Compatibility](../releases/compatibility.md#the-rust-interface) says what that covers.

### A whole program to read

[Open Hand](https://github.com/nowa/cotl/tree/main/examples/open-hand) is a card puzzle whose cards are files of cotl, in about 2,000 lines of Rust and one page for a browser. It has what this page describes in one place: a pack and a place of its own, a run on a copy of the state to show what a card will do before it is played, a card that waits for the player and is saved meanwhile, and a card that never ends and leaves nothing behind.

## Inside a program in C, or in another language

`cotl.h` and its library give a program that is not in Rust the same: a function of yours for each fact and each action, files, runs that wait in your event loop, and rules. [cotl in a C program](c.md) begins with a whole program.

## Hosts today

| Host | Runs | Level |
|---|---|---|
| [`cotl run`](../reference/run.md) | Scripts and tasks | 3 |
| [`cotl serve`](../reference/serve.md) | Rules for clocks and for events of a program | 2 |
| [cotty](https://nowa.im/cotty/) | Conditions of keys and a person's actions, in a terminal | 1 and 2 |
