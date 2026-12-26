# cotl-lsp

The language server of [cotl](https://cotl.dev) without its pipes: it takes the messages of an editor and gives the messages that it says in return, with diagnostics, fixes, semantic tokens, hover and completion. The tool [`cotl`](https://crates.io/crates/cotl) runs it as `cotl lsp`; [cotl.dev](https://cotl.dev/reference/language-server/) says how an editor starts it.

This is an early version, and its interface may change with each release of `0.x`.
