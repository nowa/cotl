---
title: "cotl"
description: "A lightweight, embeddable language for everyday scripts, event daemons, and AI agent workflows—where every side effect is known before it runs."
---

**cotl** (pronounced "cottle") is a lightweight, embeddable open-source programming language (`MIT OR Apache-2.0`) for everyday scripts, event daemons, and AI agent workflows—where every external side effect is known and auditable before step one runs.

Originally created for [cotty](https://nowa.im/cotty/)—the native terminal, cross-machine session multiplexer, and programmable session kernel—`cotl` names nothing of any host in its grammar and stands on its own across Linux, macOS, and WebAssembly.

## Core axioms

1. **Values and steps never mix (`Value ∩ Step = ∅`).** A value (`let`, `fn`, `when`) computes and changes nothing. A step uses a host `action` whose name is written literally in the text and never computed.
2. **Stratified capability levels (`L1 ⊂ L2 ⊂ L3`).**
   - **Level 1 (Pure Values):** expressions and pure `fn` definitions only; zero side effects and guaranteed termination in sub-microsecond time.
   - **Level 2 (Bounded Steps & Durable Rules):** adds host actions, `retry`, `defer`, and `on` rules while forbidding `while`, unbounded streams, and recursion—so every run terminates by its syntactic form (Meyer & Ritchie loop programs). With `keeps`, waiting runs serialize as data coordinates across host restarts.
   - **Level 3 (Everyday Scripts via `cotl run`):** unlocks `while`, streaming lines (`file.lines`, `proc.lines`, `script.lines`), and multicore `parallel N` while keeping full pre-run checking, static `cotl effects` enumeration, and `--dry-run --assume` simulation.
3. **One binary, one page.** The entire language fits on [one page](docs/language.md) so both engineers and coding agents write valid programs immediately, backed by `cotl run`, `cotl serve`, `cotl check --fix`, `cotl fmt`, `cotl effects`, `cotl try`, and `cotl lsp`.
