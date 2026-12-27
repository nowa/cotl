---
title: "Roadmap"
linkTitle: "Roadmap"
weight: 20
description: "What is planned for cotl next, in order, and what is not planned."
---

This is the order of work, without dates. Each item is designed in the open before it is built, so its form may still change, and an item may move to a later version.

## Before 0.1.0

- **The Rust interface is a list.** Which names of `cotl-core`, `cotl-rules` and `cotl-std` a host may count on through every `0.1.x`, as [Compatibility](compatibility.md) describes it.
- **The memory of patterns has a bound when a file is loaded,** as it has one while they are used.
- **How well agents write cotl from its documentation is measured** three times more: fifty automations from other tools, written again in today's grammar; programs that need `defer`, `retry` and `take`; and examples with `given`, for functions that read facts. A form that is written wrongly more often than rightly gets another form.

## In 0.1.x

- **The list of `cotl effects` is easier to read.** What only counts elements is told apart from what copies them, a path that is joined of written parts shows them, and the answer that a rule gives has a line of its own.
- **Questions to the person.** `ask.confirm` and `ask.text` for a script of `cotl run`.
- **`cotl run --stay`.** A script stays and acts when a file changes or a time comes.
- **A line or a time.** `script.lines` may end its wait after a time without a line, as `proc.lines` does.
- **Recording and replaying for `cotl serve`,** with a way to play a row of events to a file of rules.

## In 0.2.0

- **`bytes`, a kind of value,** with data read by the fields that a layout declares. A new kind of value changes what a host has to handle, so it begins a new version.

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
