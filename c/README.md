# cotl-c

The C interface of [cotl](https://cotl.dev): `cotl.h` and a library, for a program in C, or in
any language that can call a C function. The program registers functions for the facts and the
actions of a place, loads files, and does runs.

```c
static int hp_add(const cotl_call *call, const cotl_value *args, size_t count, cotl_value *out) {
    game *g = call->user;
    g->hp += args[0].i;
    *out = cotl_int(g->hp);
    return COTL_DONE;
}
```

Each release has the library for Linux, macOS and Windows. For another system, build it here:

```sh
cargo build --release -p cotl-c
```

It makes `libcotl.so` (`libcotl.dylib`, `cotl.dll`) and `libcotl.a` (`cotl.lib`). The header is
`include/cotl.h`. What each function does stands in it, and how they go together in
[Embedding cotl](https://cotl.dev/design/embedding/).

A program in Rust uses [`cotl-core`](https://crates.io/crates/cotl-core) and
[`cotl-rules`](https://crates.io/crates/cotl-rules) instead.
