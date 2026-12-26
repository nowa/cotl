# cotl-std

The standard packs of [cotl](https://cotl.dev) for a program that embeds the language with [`cotl-core`](https://crates.io/crates/cotl-core): `clock`, `env` and `file`, as the declarations that a host mounts and as the facts that they give. A host mounts each of the three or not: `clock()`, `env()` and `file()` give one, `packs()` gives all, and `Standard` gives the values of their facts.

This is an early version, and its interface may change with each release of `0.x`.
