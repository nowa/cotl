---
title: "Editors & Tooling"
linkTitle: "Tooling"
weight: 50
description: "Built-in Language Server (cotl lsp), canonical formatter (cotl fmt), Tree-sitter and TextMate grammars, and setup for Neovim, VS Code, Zed, Vim, and Emacs."
---

One binary, `cotl`, ships the entire developer toolchain—no third-party linter, formatter, or separate language-server package is needed.

## Built-in developer commands

| Command | Purpose |
|---|---|
| `cotl check [--fix] [--json] FILE …` | Parses files, resolves every name against the file's declared `place`, verifies inline `example` assertions, and applies mechanical error fixes with `--fix`. |
| `cotl fmt [--check] FILE …` | Formats files into the single canonical indentation and spacing layout of the language ([RFC 0021](../rfcs/0021-cotl-fmt-one-layout-for-a-file.md)), or reads from `-` on stdin. |
| `cotl effects [--json] FILE …` | Statically enumerates every external effect (`starts`, `writes`, `reads`, `removes`, `prints`) with written arguments and call-count bounds. |
| `cotl try [--assume K=V]… FILE:LINE` | Dry-runs the action or rule on `LINE` with mocked facts, events, or return values and prints every step without executing anything. |
| `cotl lsp` | Runs the Language Server Protocol server over stdio ([RFC 0020](../rfcs/0020-cotl-in-an-editor.md)). |

## What `cotl lsp` provides

- **Live diagnostics & quick-fix code actions** from `cotl check`, including nearest-name typo suggestions and mechanical syntax fixes.
- **Semantic token highlighting** that colors every identifier by what the compiler resolved it to be: host fact, host action, file action, pure function, `let` value, `keep` state, event, parameter, or record field.
- **Hover documentation** showing signatures, inferred kinds, and pack descriptions for built-in functions, facts, actions, and events.
- **Context-aware completion** for facts, actions, functions, named parameters, and `place` headers.
- **Go to definition, find references, and cross-file rename** across files connected via `use "…" as …`.
- **Format on save** powered by the exact same `cotl fmt` layout engine.

## Editor setup (`editors/`)

The repository's `editors/` folder contains tested configurations, a Tree-sitter grammar (`editors/tree-sitter-cotl`), and a TextMate grammar (`editors/vscode/syntaxes/cotl.tmLanguage.json`) for five editors:

### 1. Neovim (0.11+)

With `cotl` on `PATH`, add to `init.lua` (and optionally compile `editors/tree-sitter-cotl` for Tree-sitter highlighting when no server runs):

```lua
vim.filetype.add({ extension = { cotl = "cotl" } })
vim.lsp.config("cotl", { cmd = { "cotl", "lsp" }, filetypes = { "cotl" }, root_markers = { ".git" } })
vim.lsp.enable("cotl")
```

### 2. VS Code

Copy or symlink `editors/vscode` into `~/.vscode/extensions/cotl` (zero `node_modules`, nothing to build) and restart VS Code. It registers `.cotl` files, loads `syntaxes/cotl.tmLanguage.json` for immediate highlighting, and spawns `cotl lsp` automatically when `cotl` is on `PATH`.

### 3. Zed

Generate a dev extension pointing at your local checkout with `cotl run editors/zed/dev.cotl FOLDER`, then choose **zed: install dev extension** in Zed. It compiles `tree-sitter-cotl` and launches `cotl lsp`.

### 4. Vim

Add `set runtimepath+=/path/to/cotl/editors/vim` to `vimrc` (or copy its `ftdetect/`, `syntax/`, and `ftplugin/` folders into `~/.vim/`), and point your LSP client plugin at `["cotl", "lsp"]` for filetype `cotl`.

### 5. Emacs (29.1+ with Tree-sitter and `eglot`)

Compile `libtree-sitter-cotl.so` into `~/.emacs.d/tree-sitter/` and load `editors/emacs/cotl-ts-mode.el` in `init.el`:

```elisp
(load "/path/to/cotl/editors/emacs/cotl-ts-mode.el")
(add-hook 'cotl-ts-mode-hook #'eglot-ensure)
```
