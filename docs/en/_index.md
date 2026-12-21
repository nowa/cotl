---
title: "cotl"
description: "cotl is an open-source language between static data and unbounded code: statically auditable, structurally terminating at Levels 1 and 2, and built for everyday scripts and agent workflows."
---

**cotl** (pronounced "cottle") is an open-source programming language (`MIT OR Apache-2.0`) for the logic that lies between static data and an unbounded general-purpose language: instant conditions, multi-step interactive actions with retries and clean-up, durable event and clock rules, and everyday scripts that orchestrate programs and files.

Originally created for [cotty](https://nowa.im/cotty/)—the native terminal, cross-machine session multiplexer, and programmable session kernel—`cotl` names nothing of any host in its grammar and stands on its own across Linux, macOS, and WebAssembly.

## Core axioms

1. **Values and steps never mix (`Value ∩ Step = ∅`).** A value (`let`, `fn`, `when`) computes and changes nothing. A step uses a host `action` whose name is written literally in the text and never computed.
2. **Stratified capability levels (`L1 ⊂ L2 ⊂ L3`).**
   - **Level 1 (Pure Values):** expressions and pure `fn` definitions only; zero side effects and guaranteed termination in sub-microsecond time.
   - **Level 2 (Bounded Steps & Durable Rules):** adds host actions, `retry`, `defer`, and `on` rules while forbidding `while`, unbounded streams, and recursion—so every run terminates by its syntactic form (Meyer & Ritchie loop programs). With `keeps`, waiting runs serialize as data coordinates across host restarts.
   - **Level 3 (Everyday Scripts via `cotl run`):** unlocks `while`, streaming lines (`file.lines`, `proc.lines`, `script.lines`), and multicore `parallel N` while keeping full pre-run checking, static `cotl effects` enumeration, and `--dry --assume` simulation.
3. **One binary, one page.** The entire language fits on [one page](docs/language.md) so both engineers and coding agents write valid programs immediately, backed by `cotl run`, `cotl serve`, `cotl check --fix`, `cotl fmt`, `cotl effects`, `cotl try`, and `cotl lsp`.
