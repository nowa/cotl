---
title: "Roadmap"
linkTitle: "Roadmap"
weight: 20
description: "What is planned for cotl next, in order, and what is not planned."
---

This is the order of work, without dates. Each item is designed in the open before it is built, so its form may still change, and an item may move to a later version.

## In 0.1.x

Repairs only, which are released from the branch `0.1`. What is new goes into 0.2.0.

## In 0.2.0

- **`bytes`, a kind of value,** also for a part of a large file. A new kind of value changes what a host has to handle, so it begins a new version.
- **Records that a file declares.** `record release { tag_name: text, … }` says which fields a value from outside has. It is held to them where it is read, and `cotl check` finds a field that is written wrongly.

## In 0.2.x

Each of these adds a form or a query. None changes what a file means that there is, and a program with cotl inside needs no change.

- **Loops and steps that take less.** A loop over `range` makes no list first, and the steps of an action run in bytecode, as functions do.
- **Small functions of everyday use.** `find`, which says where something stands, and the trigonometric functions.
- **One of several records.** `record change = added | removed` tells records apart by a tag. `match` has a part for each, and `cotl check` says which one is missing.
- **Binary data by its layout.** A declaration says how wide each field is and in which order its bytes stand, and `bytes` are read into a record by it.
- **A bound that is known before a run.** At levels 1 and 2, where every run ends, `cotl check` says how many units and calls a rule may take at most, as far as the file tells it.
- **The extensions for editors** can be installed from the stores of the editors.

## Later

- **The network and large data.** A pack that opens connections, streams of records, and a part of the list of a large folder.
- **Packs that are written in cotl,** with a tool that fetches them and a file that says which versions are meant.
- **Links, modes of files and a walk through a folder** for scripts, as use shows the need.

## Before version 1 of the language

- The limits and the names of the standard packs are settled.
- The rules for the language on [Compatibility](compatibility.md) become a promise.

## Not planned

- Actions or functions as values. [Trade-offs](../design/decisions.md) says why.
- Options for `cotl fmt`.
- Classes and exceptions. Records, functions and `else` after a step take their place.
- The values that an argument may have in the list of `cotl effects`, as `["git", "status" | "diff"]`. It was measured: in programs that others wrote, it would have settled 14 of the 1,145 arguments that the list leaves open.
