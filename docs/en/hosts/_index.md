---
title: "Hosts & Capability Packs"
linkTitle: "Hosts & Packs"
weight: 40
description: "How cotl decouples the pure language from host environments through declarative JSON capability packs and places."
---

Unlike languages with a sprawling ambient standard library, `cotl` contains **zero built-in I/O or host globals**. Instead, the program that loads a `.cotl` file—its **Host**—declares in pure JSON data:

1. **Packs:** typed catalogs of read-only **facts** (and streaming line facts), external **actions** (tagged with static effect categories such as `starts`, `writes`, `reads`, `removes`, `types`, `asks`), and **events** (with optional typed answers and combination rules).
2. **Places:** named mount points specifying which packs and name patterns (`only`) are exposed, which capability level (`1`, `2`, or `3`) applies, whether state persistence (`keeps`) is active, and resource bounds (`units`, `calls`, `parallel`, `limits`).

Because packs and places are data rather than hard-wired Rust callbacks during static analysis, **one `cotl` binary can check, format, dry-run, list effects, and serve LSP completions for every host**—from `cotl run` and `cotl serve` to [cotty](https://nowa.im/cotty/) and your own applications.

## Standard & built-in packs

| Pack | Crate | Mounted in | Provides |
|---|---|---|---|
| `clock` | `cotl-std` | `run`, `serve`, `cotty` | `clock.now` fact; `clock.tick` and `clock.at` events (in rule hosts). |
| `env` | `cotl-std` | `run`, `serve`, `cotty` | `env(name)` read-only environment lookup. |
| `file` | `cotl-std` | `run`, `serve` | `file.exists`, `file.read`, `file.list`. |
| `files` | `cotl-run` | `run`, `serve` | `file.is_dir`, `file.stat`, `file.glob`, `file.lines`, `file.sha256`; actions `file.write`, `file.copy`, `file.move`, `file.remove`, `file.mkdir`, `file.temp`. |
| `proc` | `cotl-run` | `run`, `serve` | `proc.which`, `proc.lines`; actions `proc.run`, `proc.read`, `proc.start`, `proc.wait`, `proc.stop`. |
| `out` | `cotl-run` | `run`, `serve` | `out.print` and `out.error`. |
| `script` | `cotl-run` | `run` (partial in `serve`) | `script.path`, `script.dir`, `script.cwd`, `script.os`, `script.arch`, `script.terminal`, `script.input`, `script.lines`, `script.fail`. |
