# cotl

[cotl](https://cotl.dev) is a language for scripts, rules and plugins whose text shows what a program may do before it runs. This is its tool.

```text
cargo install cotl --version 0.1.0-alpha.50
```

```cotl
# Builds the pages and copies them to where they are served.
action main(to: text, force: bool = false) {
  proc.read ["git", "status", "--porcelain"] as changed
  if changed != "" and not force {
    script.fail "there are changes that are not committed"
  }
  proc.run ["make", "build"]
  for page in file.glob("public/*.html") {
    file.copy from=page to=path.join(to, path.name(page))
  }
}
```

- `cotl effects FILE` lists what the script may do: each program that it starts and each file that it writes, with where the arguments come from. `--since` compares that list with one that was approved.
- `cotl check FILE` says what is wrong in it, and `cotl run --dry-run FILE` goes through it and does nothing.
- `cotl run FILE` runs it, and `cotl serve FILE` stays and sets off its rules.
- `cotl guide` prints the language on one page, and `cotl lsp` serves an editor.

It runs on Linux and macOS. The pages of the language are at [cotl.dev](https://cotl.dev), and a program embeds it with [`cotl-core`](https://crates.io/crates/cotl-core).

This is an early version: the language and the tool may change with each release of `0.x`.
