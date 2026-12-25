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

## What may change in version 0

- **The layout of `cotl fmt`.** A file that was in the layout may then be written once more ([Formatting rules](../reference/formatting.md)).
- **The names of the nodes of the tree-sitter grammar.** The capture names of its queries and the scope names of the TextMate grammar are the conventional ones, and stay.
- **The numbers that a host sets for its place,** and the times that `cotl serve` waits ([`cotl run`](../reference/run.md#the-place), [`cotl serve`](../reference/serve.md#the-place)). They are provisional.

## What is not covered

- **The Rust interface of the crates.** `cotl-core`, `cotl-run` and the others may change with any release of `0.x`. Name one commit or one version in your manifest.
- **The text of messages.** A program should read the `code` of a finding with `--json`, and not its message.
- **What a program outside cotl does.** `proc.run` starts it as it is on the machine.
