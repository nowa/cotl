---
title: "Roadmap"
linkTitle: "Roadmap"
weight: 20
description: "What is planned for cotl next, in order, and what is not planned."
---

This is the order of work, without dates. Each item is designed in the open before it is built, so its form may still change, and an item may move to a later version.

## In 0.1.x

Repairs only, which are released from the branch `0.1`. What is new goes into 0.2.x.

## In 0.2.x

Each of these adds something. None changes what a file means that there is, and a program with cotl inside needs no change.

- **Requests by HTTP and HTTPS,** which a script and a rule send without another program.
- **Rules that answer requests by HTTP,** with a source of their own for it.
- **The extensions for editors** can be installed from the stores of the editors.

## Later

- **Large data.** Streams of records, and a part of the list of a large folder.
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
