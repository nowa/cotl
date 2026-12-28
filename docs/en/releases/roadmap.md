---
title: "Roadmap"
linkTitle: "Roadmap"
weight: 20
description: "What is planned for cotl next, in order, and what is not planned."
---

This is the order of work, without dates. Each item is designed in the open before it is built, so its form may still change, and an item may move to a later version.

## Before 0.1.0

- **The tests run on macOS as well,** at every change, and the programs of a version are built for Linux and macOS and can be downloaded.
- **Three tools of [cotty](https://nowa.im/cotty/) move from Python to cotl.** What they show to be shaped wrongly is changed before 0.1.0 promises its [interfaces](compatibility.md). What is only missing can be added later.

## In 0.1.x

First, what a host needs that judges or runs programs which others wrote:

- **`cotl effects` says which values an argument may have,** as `["git", "status" | "diff"]` where it says `["git", …]` today. A rule can then judge what a program may do, and not only a person. Whether rules and readers judge better with it is measured first.
- **The list of `cotl effects` is easier to read.** What only counts elements is told apart from what copies them, a path that is joined of written parts shows them, and the answer that a rule gives has a line of its own.
- **`cotl-rules` runs an action by its name,** and not only the rules of a file, with the same waits and the same state that outlasts the host.
- **Recording and replaying for `cotl serve`,** with a way to play a row of events to a file of rules.

Then, what a script needs:

- **A file is read line by line faster.** The time for a line joins the [performance baseline](https://github.com/nowa/cotl/blob/main/bench/README.md), and is brought below that of Python and Lua.
- **A random draw from a seed,** the same on every machine ([#80](https://github.com/nowa/cotl/issues/80)).
- **An example says what a rule keeps** ([#82](https://github.com/nowa/cotl/issues/82)).
- **A line or a time.** `script.lines` may end its wait after a time without a line, as `proc.lines` does.
- **Questions to the person.** `ask.confirm` and `ask.text` for a script of `cotl run`.
- **`cotl run --stay`.** A script stays and acts when a file changes or a time comes.
- **A script starts with less.** What the standard packs hold no longer adds to each start.
- **The extensions for editors** can be installed from the stores of the editors.

## In 0.2.0

- **`bytes`, a kind of value,** with data read by the fields that a layout declares. A new kind of value changes what a host has to handle, so it begins a new version.
- **A bound that is known before a run.** At levels 1 and 2, where every run ends, `cotl check` says how many units and calls a rule may take at most, as far as the file tells it.

## Later

- **The network and large data.** A pack that opens connections, streams of records, a file that is read from a place in it, and a part of the list of a large folder.
- **Packs that are written in cotl,** with a tool that fetches them and a file that says which versions are meant.
- **Links, modes of files and a walk through a folder** for scripts, as use shows the need.

## Before version 1 of the language

- The limits and the names of the standard packs are settled.
- The rules for the language on [Compatibility](compatibility.md) become a promise.

## Not planned

- Actions or functions as values. [Trade-offs](../design/decisions.md) says why.
- Options for `cotl fmt`.
- Classes and exceptions. Records, functions and `else` after a step take their place.
