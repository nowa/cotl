# cotl-std

The standard packs of [cotl](https://cotl.dev) for a program that embeds the language with [`cotl-core`](https://crates.io/crates/cotl-core): `clock`, `env` and `file`, as the declarations that a host mounts and as the facts that they give. A host mounts each of the three or not: `clock()`, `env()` and `file()` give one, `packs()` gives all, and `Standard` gives the values of their facts.

From version 0.1.0 on, the interface stays while versions begin with 0.1: [Compatibility](https://cotl.dev/releases/compatibility/) says what that covers. Until then it may change with each version.
