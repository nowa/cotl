---
title: "Compiler and virtual machine"
linkTitle: "Engine"
weight: 30
description: "How cotl-core parses once into a flat IR, infers static kinds, runs 20-byte register bytecode alongside a reference interpreter, and serializes waiting continuations."
---

`cotl` is implemented across ten clean Rust crates (`cotl-core`, `cotl-std`, `cotl-rules`, `cotl-c`, `cotl-http`, `cotl-http-server`, `cotl-run`, `cotl-lsp`, `cotl-made`, and `cotl`), plus `cotl-wasm` for the browser playground, `cotl-bench` for the [performance baseline](https://github.com/nowa/cotl/blob/main/bench/README.md) and `cotl-compat` for the [promise of the Rust interface](../releases/compatibility.md#the-rust-interface). Everything in `cotl-core`, `cotl-rules`, `cotl-http` and `cotl-lsp` forbids `unsafe` and performs zero I/O.

## One reading, five projections

Every file is parsed once by a hand-written recursive-descent reader (bounded to nesting depth `64` and file size `1 MiB`) into a flat executable intermediate representation (**Form**). Name resolution against mounted JSON packs, cycle detection across `fn`/`action`/`use` graphs, level validation (`1`, `2`, or `3`), and fixed-point static kind inference (`int`, `bool`, `num`, or dynamic `Value`) happen once while constructing that Form.

All five tools project directly from the exact same Form so no two subcommands can ever interpret a symbol differently:

1. **`cotl check`** & inline **`example`** verification;
2. **`cotl effects`**, a static upper bound of the operations that a file may request, each with the inputs that it comes from;
3. **`cotl try`** & **`--dry-run --assume`** zero-side-effect trace simulation;
4. **`cotl lsp`** semantic tokens, hover types, references, and cross-file rename;
5. **The 20-byte register VM (`Engine`)** and **the tree-walking `Reference` interpreter**.

## Fixed-width 20-byte register instructions and unboxed slots

Each pure expression (`let`, `fn`, parameter defaults) and each non-waiting step compiles into a contiguous **Row** of 20-byte instructions (an opcode plus four 32-bit operand slots).

- **Two register files:** Values statically inferred as `int` or `bool` execute directly in an unboxed `i64` register array with overflow checking; all other values occupy 16-byte `Value` slots (`text`, `list`, and `record` share heap storage via cycle-free reference counting with copy-on-write in-place `set` optimization when `strong_count == 1`).
- **Own actions that never wait are calls:** Whether an action can wait is known when the file is loaded. A step that uses an action of the file whose steps, and those of every action that it uses, call no host, wait for nothing, defer nothing and never `stop` compiles into the same call instruction as a function, and so does the loop or the `if` around it. With `each`, `retry` or `else` the use goes step by step.
- **Arguments that must fit are not looked at:** When a step uses an action of the host a second time, its arguments are held to the schema by what is known for certain: a value that is written, the kind of a computed number, bool or text, and the parts of a written list or record. Where all of them fit and none is missing, every later use gives them on as they are. A step that is used once costs nothing for it. The word of a pack about what a fact gives is not taken, and the reference looks at every argument, so the tests hold the one to the other.
- **Loops that await only their host stop in place:** A `for` or a `while` in which nothing waits but plain uses of the host's actions, without `each`, `retry` or `else`, compiles into one row as well. At such a use the row ends with the number of the use, and the names, the place in each list and the counts stay in their slots. The answer of the host is written into its slot, and the row goes on with the next instruction. A run that is written down there reads the same coordinates and names out of the slots. A failure, a limit or a host that ends the run takes the names back into the steps, which leave their blocks from the line of the use as they always do. The steps of such a loop also have their rows one by one, for a run that goes on from what was written down.
- **Versions of a function:** Most heads name no type, and what is known of a parameter for every use is then nothing. A use that gives an `int` or a `bool` to such a parameter asks for a version of the function: the kinds of its values are worked out again with what the use gives, over the rules of that function alone, and its bytecode is made once more by them. What a version gives says more of the values in the unit that uses it, so the versions are worked out together with the file until nothing changes. A function has four of them at the most, and beyond that a use has what holds for every use. Failures, units and findings come from the same steps in each.
- **Heap-allocated continuations (`Run`):** A `Row` never blocks. Whenever an action reaches a host call or a timer `wait`, the VM yields a pure data structure holding active lexical bindings and block/loop cursors—consuming zero native C/Rust call stack frames.
- **Deterministic source-level unit accounting:** Evaluation units are defined on the [source grammar](../reference/limits.md), never on internal VM opcodes. Even when the bytecode compiler fuses or elides instructions, `Owed units` charge the exact grammar cost at branch, call, and host boundaries—guaranteeing identical `limit` behavior across versions and matching the `Reference` interpreter to the unit.

## Dual-engine differential fuzzing (`Engine ≡ Reference`)

Beside the register VM sits `reference`, a concise AST/Form evaluator written to mirror the prose specification line for line. In cotl's own tests, which turn on the feature `checks` of `cotl-core`, and in coverage-guided differential fuzzing:

1. Every generated or mutated program runs on both `Engine` and `Reference`.
2. Both must produce the exact same value or failure code, query host facts and actions in the exact same sequence, and count the exact same evaluation units.
3. On 6 of 7 microbenchmarks with full integer overflow checks and unit accounting enabled, the safe-Rust register VM outperforms the faster of CPython 3.14 and Lua 5.4 by **7% to 27%**.

## Text-anchored continuation persistence (`keeps`)

When a Level 2 host with `--state FOLDER` suspends a run at `wait`, `wait until`, `held`, `every`, or a retry delay, `Run::written` exports a JSON record in terms of **source text coordinates** `(line, column, variable bindings, file SHA-256)`—never internal bytecode offsets. After a daemon upgrade or machine reboot, `Loaded::resume` verifies file hashes and reconstructs the exact waiting continuation even if internal VM opcodes changed between releases.

## Crate map

| Crate | Role | `unsafe` | External deps |
|---|---|---|---|
| `cotl-core` | Lexer, parser, diagnostics & mechanical fixes, `cotl fmt` layout, Form IR, kind inference, `effects`, `examples`, 20-byte VM, `Reference` interpreter | Forbidden (`0`) | `0` |
| `cotl-std` | Standard JSON packs (`clock`, `env`, `file`) and read-only fact providers | Forbidden (`0`) | `0` |
| `cotl-lsp` | Transport-independent Language Server Protocol state machine | Forbidden (`0`) | `0` |
| `cotl-rules` | Scheduler of rules for embedding hosts: events, `held`, `every`, `mode`, answers, versioned state | Forbidden (`0`) | `0` |
| `cotl-c` | [The C interface](c.md): `cotl.h` with a shared and a static library over `cotl-core` and `cotl-rules` | At the border to C | `0` |
| `cotl-http` | HTTP/1.1 as bytes, for both sides: writes and reads requests and answers as they come, without a socket | Forbidden (`0`) | `0` |
| `cotl-http-server` | The source that hands requests of HTTP to `cotl serve`: one thread, `poll` | 1 Unix `sys` module | `libc` |
| `cotl-run` | `cotl run` (Level 3) and `cotl serve` (Level 2) hosts, process groups, signal multiplexing, `--state` persistence, requests over HTTP | 1 Unix `sys` module | `libc`, and `rustls` with `ring` for `https` |
| `cotl-made` | Grammar-driven program generator for property tests and differential fuzzing | Forbidden (`0`) | `0` |
| `cotl-wasm` | Safe buffered WebAssembly linear-memory bridge powering `cotl.dev` | `0` unsafe blocks | `0` |
| `cotl-bench` | Programs, files, rules and edits whose instructions and heap are held against a recorded baseline; not published | Forbidden (`0`) | `0` |
| `cotl-compat` | Hosts written for a version and never changed, which every compatible version builds and runs; not published | Forbidden (`0`) | `0` |
| `cotl` | Unified CLI binary (`run`, `serve`, `check`, `fmt`, `effects`, `try`, `describe`, `guide`, `lsp`) | Forbidden (`0`) | via `cotl-run` |
