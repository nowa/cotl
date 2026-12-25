---
title: "Roadmap"
linkTitle: "Roadmap"
weight: 20
description: "What is planned for cotl next, in order, and what is not planned."
---

This is the order of work, without dates. Each item is designed in the open before it is built, so its form may still change.

## Next

1. **CSV and TOML.** Read both into lists and records, and write them, as `json.parse` and `json.text` do for JSON.
2. **Bits and bases.** Functions for the bits of a whole number, and numbers written in hexadecimal, octal and binary.
3. **`cotl describe FILE`.** Print the actions, functions and parameters of a file, with their descriptions, for people and for agents.
4. **Packs from a program, for scripts.** `cotl serve` takes actions and events from a program that speaks its protocol. `cotl run` is to take actions and facts in the same way.
5. **`use` at a lesser place.** Read a file with fewer rights than the file that uses it.

## Before version 1

- The limits and the names of the standard packs are settled.
- Three measurements of how well agents write cotl from its documentation are still to be made: fifty automations from other tools, written again in today's grammar; programs that need `defer`, `retry` and `take`; and examples with `given`, for functions that read facts. A form that is written wrongly more often than rightly gets another form.
- The compatibility rules of [Compatibility](compatibility.md) become a promise.

## Not planned

- Actions or functions as values. [Trade-offs](../design/decisions.md) says why.
- Options for `cotl fmt`.
- Classes and exceptions. Records, functions and `else` after a step take their place.
