---
title: "Compatibility"
linkTitle: "Compatibility"
weight: 10
description: "What stays the same between versions of cotl, and what may still change."
---

The language is at version 0, which `cotl describe` prints as `language`. It is not frozen: before version 1 a release may still change what a file means, and [Releases](_index.md) then says so. The rules below are those by which the language is changed already.

## Within a version

- a word of the language keeps its meaning, and the words that are never names stay those of [Syntax](../reference/syntax.md);
- a new word is one that is read by its place, so no name of a person's file stops being a name;
- a function keeps its name and its meaning, the order of its arguments, and the name of each argument that may be given by its name. An argument that is given by its place alone has a name for the tables and the findings, and that name is no promise. A function may gain arguments that may be left out, behind those that it has;
- a new function may have any name, with a dot or without one. It changes no file and no place that has its name, since the names of a file come first, those of its place next, and those of the language last ([Values and operators](../reference/values.md));
- a file that is read without an error stays one that is read without an error. What a reader comes to find beside what this page has it refuse is a warning, and becomes an error with the next version alone. A reader that passed what this page has it refuse is mended, and that is no change of the language;
- a use of a function or of an operator that gives a value keeps giving it. A use that is refused for the kind of a value may come to give a value: this holds where the file is refused when it is read, with `bad_arguments` or `bad_kind` for a kind that is known ahead, and where the use fails while the file runs, with `wrong_kind`. So `sort` may come to order a kind of value that it does not order today, and a file that counted on the failure, as with `??` behind it, is given the value from then on. It holds for the kind of a value alone, and a failure with another code keeps its meaning;
- a field of a pack or of a place keeps its meaning, and new fields are optional. A pack and a place may gain names: a file that has one of them already keeps its own. Neither gains an answer or a fact with arguments under the name of a function that the language has by then, nor a family with arguments that holds one: the place comes before the language, so a file that uses the function would be given the pack's from then on;
- a limit is not lowered, what counts as a unit does not change, and a code keeps its meaning.

For a script that `cotl run` starts, three more rules hold:

- an option of `cotl run` keeps its meaning;
- the way from a command line to arguments does not change for an action whose head stays the same ([`cotl run`](../reference/run.md#the-command-line));
- a status keeps its meaning.

## The Rust interface

**From version 0.2.0 on,** a program that is built with `cotl-core`, `cotl-rules` or `cotl-std` is built with every later `0.2.x` as well, without a change to it. Its manifest says `cotl-core = "0.2"`. A program whose manifest says `"0.1"` stays with 0.1.x, which takes repairs only.

- **A public name stays.** While versions begin with `0.2`, a function, a type, a field or a trait is added, and none is taken away or changed. What has to change waits for 0.3.0, and [Releases](_index.md) then says what to write in its place.
- **What may grow says so.** The structs that a host reads, such as `Finding`, `Failure` and `Effect`, and the enums that may gain a case, such as `FailureCode`, are marked `#[non_exhaustive]`. A `match` on such an enum has an arm for the rest. So are `Level`, `By` and `Step`, which say how much a finding weighs, who gave a failure, and the way to the value that an error is about. The requests of a run may gain fields, so match them with `..`, as in `Needs::Call { id, action, args, .. }`.
- **What a host has to handle does not grow.** `Needs`, `Reply`, `Waiting`, `Value` and `Kind` gain no case: a run that asked for something that its host does not know would wait for ever. The compiler names each place that has to change with 0.3.0.
- **Threads.** `Host`, `Pack`, `Place` and `Finding` go to other threads and are read in several, with every name and every place in a file that the interface gives. A file that is loaded, its runs, its rules and their values stay in the thread that made them. So does what holds such a value: a `Failure`, a use in a list of effects, and the `State` of a file of rules, whose `bytes()` go anywhere. A flag that ends a run, `StopWord`, is set from any thread.

A new version of the three crates may need a newer Rust, which the `rust-version` of its manifest names.

The repository holds this with programs ([`compat`](https://github.com/nowa/cotl/tree/main/compat)). Each line of versions has hosts of its own, which are built and run with each version of the line. On the branch `0.1` they are written for 0.1.0 and 0.1.1, and nobody changes them. On `main` they are the same hosts, with what 0.2.0 asks for changed in them and marked there, and one more that is written for 0.2.0. While versions begin with `0.2`, nobody changes these three. Each public name stands in a list, so that a pull request shows what it adds.

## The C interface

**From version 0.2.4 on,** a program that was compiled with `cotl.h` runs with the shared library of every later `0.2.x`.

- **What is there stays.** Functions and numbers are added, and none is taken away or changed. `cotl_value`, `cotl_call` and `cotl_now` stay as they are.
- **What a host has to answer does not grow.** No number beside those of the header comes from `cotl_run_go`. A record of `cotl_rules_next` may have a `kind` that a program does not know: it takes the next one.
- **A saved run** is read by every later version.

`cotl_version` gives the version of the library that is used, and `COTL_VERSION_MAJOR`, `COTL_VERSION_MINOR` and `COTL_VERSION_PATCH` that of the header.

## The formats

A program in any language may write and read these. From version 0.2.0 on, this holds while versions begin with `0.2`:

| Format | Its number | What stays |
|---|---|---|
| A pack and a place, in JSON | None. The `version` in a pack is the number of that pack | A field keeps its meaning, and a new field may be left out |
| [The protocol](../reference/serve.md#the-protocol) of `cotl serve` with a source, and of `cotl run` with [the program of a pack](../reference/run.md#packs-from-a-program) | 0, in `hello` | The number stays. A line may gain a field, and a reader ignores one that it does not know |
| [The folder of `--state`](../reference/serve.md#state) | 2, in its file `cotl-state` | A version reads what any version before it wrote. One that finds a later number ends, and says so |
| [A recording](../reference/run.md#a-recording-and-its-replay) of `cotl run` | 1, in its first line | A version replays what any version before it wrote. With another version of the tool, the script is held to the recording as one that was changed |
| The lines of `--json` | None | A field and a `code` keep their meaning. A line may gain a field, and an output may gain lines of another `kind`: a program passes over what it does not know |

## What may change in version 0

- **The layout of `cotl fmt`.** A file that was in the layout may then be written once more ([Formatting rules](../reference/formatting.md)).
- **The names of the nodes of the tree-sitter grammar.** The capture names of its queries and the scope names of the TextMate grammar are the conventional ones, and stay.
- **The numbers that a host sets for its place,** and the times that `cotl serve` waits ([`cotl run`](../reference/run.md#the-place), [`cotl serve`](../reference/serve.md#the-place)). They are provisional.

## From 0.1 to 0.2

Version 0.2 has a new kind of value, [`bytes`](../guide/bytes.md). A file that ran with 0.1 is not changed for it: a name of the file, as `bytes` or `hash`, stays the file's own, and a pack that you give keeps an action that has one of the new names.

- **A pack that says `"contentEncoding": "base64"` of a string** gives `bytes` there, where 0.1 gave the text of the base64. Take the word out of the pack where a file is to have that text as before.
- **The folder of `--state`** is written in the form 2. An older `cotl serve` does not read it, and says so.
- **`shell.calls` takes a here-document and `<<<`** whose whole text is written, and 0.1 failed on every one. A rule that lets a call through by its program and its words alone now lets such a call through too. Have it look at `input` as well, or refuse where that is not `none`. A carriage return outside quotes is now a part of its word, and 0.1 read it as a blank.
- **`pow` of a `num`** gives the nearest `num`. The last digits may be others than those of 0.1.
- **A rule for an event with answers that names no `mode`** has `parallel 64`, and had `single`. `cotl check` of 0.1.1 and later names these rules, with `no_mode`. Write `mode single` where events are meant to be passed over.
- **A word for an `int` is no longer cut.** `1.9` became `1`, and now the usage is printed and the script ends with status 2. For what was done before, declare the parameter `num` and cut it with `int(n)`.
- **A host in Rust** has these to change, and the compiler points at each:

| In 0.1 | In 0.2 |
|---|---|
| A `match` on every case of `Value` or `Kind` | One case more, `Bytes` |
| `schema.with_times(value)`, `event.with_times(fields)` | `schema.read_wire(value)?`, `event.read_wire(fields)?`: a text that is no base64 is an error where the pack says bytes |
| A value or an answer that is written with `to_json` | `schema.to_wire(&value)` or `event.answer_to_wire(&answer)` first, where a pack says that something is bytes: `to_json` fails on them |
| `action.as_str()` of a `Call`, a `Needs::Call`, a `Waiting::Call`, an `Output::Call` or an `Output::Awaits`, where `action` is a `String` | `&*action`: it is an `Arc<str>`, which every call shares |
| `Output::Answer { … }` without `..` | The field `name` beside the others |
| `Code::NoMode` | Gone, with the warning |

## What is not covered

- **The Rust interface of the tools.** `cotl-run`, `cotl-lsp`, `cotl`, the module `cotl_core::tools` and the feature `checks` of `cotl-core` may change with any version, and so may what the documentation of a crate does not show. Name one version exactly in your manifest where you use them.
- **The text of messages.** A program should read the `code` of a finding with `--json`, and not its message.
- **What a program outside cotl does.** `proc.run` starts it as it is on the machine.
