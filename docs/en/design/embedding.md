---
title: "Embed cotl in your program"
linkTitle: "Embedding"
weight: 40
description: "How a host declares what a file may read, do and hear, and the two ways to give your own program scripts and rules."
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

After each change of the pack, run `cotl check --pack pack.json` without a file: it lists the words of your schemas that the language does not hold, as `pattern`. Your program has to look at those itself.

This way needs no Rust, and a rule that fails cannot take your program down.

## Inside a Rust program

`cotl-core` reads a file, checks it and works it out. It has no dependencies, uses no `unsafe`, and does nothing on its own: each action of a run is handed to your code, which does it and gives back the result.

1. Make a `Place` and the `Pack`s, with `Place::from_json` and `Pack::from_json`, or as Rust code at build time with `cotl_core::ready`. `Pack::not_held` gives the words of a pack that your code has to hold its arguments to.
2. Make a `Host` of them, and read a file with `cotl_core::load`.
3. Compute a value with `loaded.compute`, list the effects with `loaded.listed`, which gives each use with its sources, or `loaded.effects`, which gives the uses alone, or go through a run step by step with `run.go`. A file whose list would pass its [bound](../reference/limits.md) has none: both give a finding in its place, and a host that shows the list before a run shows that.

The playground of this site is such a program, built for WebAssembly. [`cotl-core`](https://crates.io/crates/cotl-core) is on crates.io. The Rust interface may change with each version of `0.x`, so ask for one version exactly in your manifest: `cotl-core = "=0.1.0-alpha.50"`.

## Hosts today

| Host | Runs | Level |
|---|---|---|
| [`cotl run`](../reference/run.md) | Scripts and tasks | 3 |
| [`cotl serve`](../reference/serve.md) | Rules for clocks and for events of a program | 2 |
| [cotty](https://nowa.im/cotty/) | Conditions of keys and a person's actions, in a terminal | 1 and 2 |
