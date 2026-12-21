---
title: "cotty Host & Embedding cotl-core"
linkTitle: "cotty & Embedding"
weight: 30
description: "How cotty mounts cotl across keystroke conditions and multi-agent workflows, and how to embed cotl-core into your own Rust host."
---

[cotty](https://nowa.im/cotty/) is the native terminal, built-in cross-machine session multiplexer, and programmable session kernel where `cotl` was born. It demonstrates why `cotl` separates language semantics from host capabilities across distinct mount points.

## How `cotty` mounts `cotl`

`cotty` exposes two capability levels inside one user configuration:

1. **Level 1 on the keystroke hot path (`when` conditions in settings):**
   - Evaluates against facts that the session kernel has already streamed to the client (`cwd`, `job`, `program`, `state`, `alt_screen`, `panes`, `zoomed`, `var.*`).
   - Because Level 1 forbids actions, waits, and unbounded loops, **every keypress resolves locally on the device in tens of nanoseconds**—zero subprocesses spawned, zero network round trips, and zero risk of freezing keyboard input.
2. **Level 2 for custom interactive actions and event rules (`actions/*.cotl`, `rules/*.cotl`):**
   - Composes modal prompts (`ask.pick`, `ask.text`), layout actions (`tab.new`, `pane.split`, `popup.open`), and cross-session notifications (`on agent held 2m …`).
   - Before activating an imported or agent-authored setup, `cotty config effects` uses `cotl-core`'s static effect analyzer to show every external command the configuration can start, every text it can type, and every file it can read.

Learn more about `cotty`'s architecture, single-parse QUIC state sync, and multi-agent primitives on the [cotty official site ↗](https://nowa.im/cotty/).

## Two ways to embed `cotl` in your own project

### Way 1: Zero-Rust integration via `cotl serve --pack` (Recommended for v0)

If your application is written in Go, Python, TypeScript, C++, or Rust and wants safe user- or agent-authored rules, write a `pack.json` describing your domain's events and actions and spawn `cotl serve --pack pack.json`. Your users immediately get `cotl check --fix`, `cotl fmt`, `cotl effects`, `cotl try`, and full editor LSP support with `cotl lsp --pack pack.json`.

### Way 2: Direct pure-Rust embedding via `cotl-core`

Because `cotl-core` is licensed under `MIT OR Apache-2.0`, forbids `unsafe`, and has zero external dependencies, Rust applications (and WebAssembly modules like the playground on this site!) can embed it directly:

1. Construct a `Place` and `Vec<Pack>` with `Place::from_json` and `Pack::from_json` (or pre-generate zero-parse Rust constructors at build time via `cotl_core::ready`).
2. Build a `Host::new(place, packs)` and load user source with `cotl_core::load`.
3. Inspect static effects (`loaded.effects(&host)`), evaluate pure Level 1 values (`loaded.compute(name, &mut facts, &zone)`), or step non-blocking Level 2/3 `Run` state machines (`run.go(reply, &mut facts, &zone)`).

*(Note: While `cotl` is in version `0.x`, `cotl-core`'s internal Rust API may evolve between pre-releases; protocol and language revisions are recorded in [RFC 0017](../rfcs/0017-a-language-for-rules-and-steps.md).)*
