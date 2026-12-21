---
title: "RFC Specifications"
linkTitle: "RFCs"
weight: 60
description: "Formal specifications for the cotl language, cotl run, cotl serve, editor LSP tooling, and canonical formatting."
---

Every semantic rule, grammar production, static limit, and wire protocol of `cotl` is specified in public RFCs—originally numbered within the [cotty](https://nowa.im/cotty/) engineering RFC series and dual-licensed under `MIT OR Apache-2.0` alongside the implementation.

Automated conformance suites in `core/tests/` and `run/tests/` read every `cotl` code block and every test-vector table directly out of these Markdown specifications on every `cargo test`, ensuring the prose specification and the Rust implementation cannot drift apart.
