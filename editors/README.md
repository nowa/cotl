# cotl in an editor

An editor gets these for a file of cotl, each from a place of its own:

| What | From | Taken by |
|---|---|---|
| The findings of `cotl check` while a file is written, their fixes, what each name is, what a name of the host does, the names that a place has, where a name of a file is given and used, another name for it, and the layout of `cotl fmt` | `cotl lsp`, a server of the Language Server Protocol in the tool | An editor with a client of the protocol |
| Colours from the tree of a file, with no server | `tree-sitter-cotl/`, a grammar for tree-sitter | Neovim, and the other editors that read such grammars |
| Colours from patterns, with no server and no tree | `vscode/syntaxes/cotl.tmLanguage.json`, a grammar in the form of TextMate | VS Code, and the editors and pages that read that form |
| The same, in the rules of Vim | `vim/syntax/cotl.vim` | Vim, and Neovim where no parser is set up |

The server reads a file with the reader of the tool, at the place that the file says. So it knows that `proc.run` is an action of the host, and that `mode` is a parameter in one file and a word of the language in another. The grammars read the text alone: they colour it where no server runs, and an editor that has both shows the server's answer over the grammar's.

Five editors have what each needs to take them: Neovim, VS Code, Zed, Vim and Emacs, below in that order. Each was run with what is here, in a home that held nothing else. What was asked of each stands in its section and under [The check](#the-check), and the run of the last four is recorded in [cotl in four editors](https://nowa.im/cotty/evidence/2026-12-cotl-in-four-editors/).

What each answers and names is specified in [RFC 0020](../docs/en/rfcs/0020-cotl-in-an-editor.md).

[中文说明](README.zh.md)

## Neovim

With `cotl` on the path, in `init.lua`:

```lua
vim.filetype.add({ extension = { cotl = 'cotl' } })
vim.lsp.config('cotl', { cmd = { 'cotl', 'lsp' }, filetypes = { 'cotl' }, root_markers = { '.git' } })
vim.lsp.enable('cotl')
```

`root_markers` says which folder is open: the nearest above the file that holds `.git`. The server looks in its files for the uses of a name, so a rename reaches a file that is not open. With no folder it reaches the open files alone, and `cotl check` then has a finding on a file that kept the old name.

`:lua vim.lsp.buf.format()` writes the buffer in the layout of `cotl fmt`. The server gives it, whatever the buffer is set to for tabs.

For the colours of the grammar, the parser is compiled into the folder where Neovim looks for parsers, the queries are copied beside it, and the highlighting is started for the files:

```sh
site=~/.local/share/nvim/site
mkdir -p $site/parser $site/queries/cotl
cc -shared -fPIC -O2 -I tree-sitter-cotl/src \
  tree-sitter-cotl/src/parser.c tree-sitter-cotl/src/scanner.c -o $site/parser/cotl.so
cp tree-sitter-cotl/queries/*.scm $site/queries/cotl/
```

```lua
vim.api.nvim_create_autocmd('FileType', {
  pattern = 'cotl',
  callback = function() vim.treesitter.start() end,
})
```

These lines were run as they stand with Neovim 0.12, in a home that held nothing else. The check starts Neovim with the first three, and asks it for a name: where it is given, its uses, a rename that the server refuses, and one that is done, in a file that is not open as well. Then it asks for the layout of a file that is not in it, in a buffer that is set to tabs.

## VS Code

The folder `vscode/` is an extension, and nothing is built: it is copied into the folder where VS Code keeps the extensions of a person, and VS Code is started again.

```sh
cp -r vscode ~/.vscode/extensions/cotl
```

The build Code - OSS keeps them in `~/.vscode-oss/extensions`.

- A file that ends in `.cotl` has the colours of the grammar, the comment mark and the brackets.
- With `cotl` on the path, the extension starts `cotl lsp` when such a file is first open. The setting `cotl.path` names the program where it is not on the path. The setting is the person's or a remote machine's: a folder cannot set it.
- "Go to Definition", "Find All References" and "Rename Symbol" ask the server. A rename that the server refuses is told in the server's words.
- "Format Document" asks the server, and writes the file in the layout of `cotl fmt`. What the editor is set to for tabs and spaces changes nothing of it.
- The command "cotl: Restart the server" starts the server anew. What the server writes beside the protocol, and how it ended, is in the output named `cotl`.

The client is `client.js`, written on what Node and VS Code have: the extension has no `node_modules`. Its test runs it under Node, with a stand-in for the editor, against the server of the tool:

```text
$ node vscode/test.js PATH-OF-COTL
```

In VS Code 1.138 the extension was run as it is taken above. The editor found it in the folder that it was copied into, and `inside.js`, which the editor starts in its extension host, asked it what it does with a file of cotl: the findings of the server, the server started anew by the command, the hover, the completions, the tokens, a fix put in, where a name of a used file is given, its uses, a rename, the layout of a file, a comment, and the colours of the grammar.

## Zed

Zed takes a language as an extension, and the grammar of an extension from a Git repository at a commit. The folder `zed/` is the extension without that one table. With the grammar committed in the checkout, this writes the extension into a folder, with the checkout as the repository:

```text
$ cotl run zed/dev.cotl FOLDER
```

In Zed, "zed: install dev extension" takes the folder. Zed then compiles the grammar and the code of the extension itself, for which it needs Rust from rustup; it fetches the crate `zed_extension_api` and what it compiles a grammar with.

- With `cotl` on the path of the project's shell, Zed starts `cotl lsp` for a file that ends in `.cotl`, in a project that the person trusts. The settings name another program, and its argument with it: Zed starts a program that the settings name by itself, with the arguments of the settings and no others.

  ```json
  { "lsp": { "cotl": { "binary": { "path": "/path/of/cotl", "arguments": ["lsp"] } } } }
  ```

- Zed asks the server for its tokens only where its settings say so:

  ```json
  { "languages": { "cotl": { "semantic_tokens": "combined" } } }
  ```

- Zed lays out a file when it is saved, unless its settings say otherwise, and asks the server for the layout. So a file of cotl is written in the layout of `cotl fmt` when it is saved. To have files left as they are:

  ```json
  { "languages": { "cotl": { "format_on_save": "off" } } }
  ```

These lines were followed in Zed 1.25, by a program that pressed the keys. Zed compiled the extension and the grammar, and showed the colours of the grammar, the findings of the server, a fix, the hover, the names after a dot, and the outline of a file. It was not asked where a name is given, for its uses, for a rename or for the layout of a file.

## Vim

The folder `vim/` is laid out as a folder of Vim's own, so it is added to the path where Vim looks for such folders, in `vimrc`:

```vim
set runtimepath+=/path/of/cotl/editors/vim
```

or its three files are copied into `~/.vim/`, each into the folder of the same name. A file that ends in `.cotl` then has its colours, `gq` and the comment commands know how a comment is written, and a level is two spaces, as `cotl fmt` lays a file out. With `let g:cotl_recommended_style = 0` in `vimrc`, or with `let g:filetype_recommended_style = 0` for every type, the levels stay as they are set elsewhere. Neovim reads the same files, and they colour a file there where the parser of the grammar is not set up.

Vim has no client of the protocol itself. A plugin that is one is given the command `cotl lsp` for the file type `cotl`. With the plugin `lsp` of Vim 9, in `vimrc`:

```vim
call LspAddServer([#{name: 'cotl', filetype: ['cotl'], path: 'cotl', args: ['lsp']}])
```

The three files were run in Vim 9.2 and in Neovim. Both know the file by its ending and by its first line, colour it as the reader of the tool reads it, and write its comments. Vim was asked what a level is as well: in a file of cotl, with each of the two variables, and in a buffer that became one of another type. The line for the plugin was not run: the plugin is another project's, and nothing of the server was seen in Vim.

## Emacs

Emacs 29.1 or later, built with tree-sitter. The parser is compiled into the folder where Emacs looks for parsers, under the name that it looks for:

```sh
mkdir -p ~/.emacs.d/tree-sitter
cc -shared -fPIC -O2 -I tree-sitter-cotl/src \
  tree-sitter-cotl/src/parser.c tree-sitter-cotl/src/scanner.c \
  -o ~/.emacs.d/tree-sitter/libtree-sitter-cotl.so
```

The mode is one file, loaded from the settings:

```elisp
(load "/path/of/cotl/editors/emacs/cotl-ts-mode.el")
```

- A file that ends in `.cotl` is opened in `cotl-ts-mode`: the colours of the grammar, the comment mark, the indentation, and the functions, the actions and the rules of the file as its items.
- With `cotl` on the path, `M-x eglot` starts `cotl lsp` for the file: the mode tells Eglot how. `M-.` then goes to where a name is given, `M-?` lists its uses, and `M-x eglot-rename` writes it as another name. `M-x eglot-format-buffer` writes the buffer in the layout of `cotl fmt`.

The patterns of the highlighting in the mode are made from `tree-sitter-cotl/queries/highlights.scm`, and a check holds them to it. The mode was run in Emacs 31.1 with the lines above: its faces, held to the reader of the tool, its items, its comments, a name beside a mark, a text in single quotes that ends with a backslash, its indentation, and Eglot with the server, with where a name is given, its uses, a rename and the layout of a buffer.

## Other editors

- **An editor with a client of the protocol** is given the command `cotl lsp`, for files that end in `.cotl`.
- **Helix** reads grammars for tree-sitter, and has names of its own for some captures of a query. `queries/highlights.scm` has the names of Neovim: with it, some words get the colour of a wider name there, and a few get none. No copy is made for it, and it was not run.

What each editor takes, and from where, is in [How editors take a language](https://nowa.im/cotty/research/studies/2026-12-how-editors-take-a-language/).

## What is in this folder

| Path | Is |
|---|---|
| `tree-sitter-cotl/grammar.js` | The grammar. A query may ask for three kinds of node by one name each: `_item`, what stands in a file; `_step`, what stands in a block; `_value`, a whole value where the grammar takes one, and not the parts of one |
| `tree-sitter-cotl/src/scanner.c` | What the grammar cannot tell by the next token: the end of a line that ends a step, and the words that are words of the language only before what follows them |
| `tree-sitter-cotl/src/parser.c`, `grammar.json`, `node-types.json` | Written by `tree-sitter generate`, and kept, so that an editor needs a C compiler and nothing else |
| `tree-sitter-cotl/src/tree_sitter/` | Three headers of tree-sitter, which `tree-sitter generate` writes beside the parser. They are tree-sitter's, under its MIT licence |
| `tree-sitter-cotl/queries/` | `highlights.scm`, and `injections.scm`, which hands the text of a pattern to a grammar for regular expressions |
| `tree-sitter-cotl/test/corpus/` | The tests of the grammar: a text, and the tree that it has, with the fields of its nodes |
| `tree-sitter-cotl/.gitattributes` | What git, and a site that shows the repository, are told of the folder: which files `tree-sitter generate` writes, and that the texts of the tests are kept byte for byte |
| `vscode/syntaxes/cotl.tmLanguage.json` | The grammar in the form of TextMate |
| `vscode/package.json`, `language-configuration.json` | What VS Code needs around it |
| `vscode/extension.js`, `client.js`, `test.js`, `inside.js` | The client of `cotl lsp` for VS Code, what starts it, its test under Node, and the test that VS Code itself starts |
| `zed/extension.toml`, `Cargo.toml`, `src/lib.rs` | The extension of Zed: its name, and the code that says how the server is started |
| `zed/languages/cotl/` | What Zed is told of the language: `config.toml`, and the queries. `highlights.scm` and `injections.scm` are made by `queries.cotl`; the brackets, the indentation, the outline and where a quote is closed are written there |
| `zed/dev.cotl` | Writes the extension with this checkout as the repository of the grammar |
| `vim/ftdetect/`, `vim/syntax/`, `vim/ftplugin/` | How Vim knows a file of cotl, its syntax, its comment mark, and its level of two spaces |
| `emacs/cotl-ts-mode.el` | The mode of Emacs. Its list of patterns is made by `queries.cotl` |
| `queries.cotl` | Makes the copies of the queries for Zed and for Emacs |
| `check.py`, `textmate.py`, `vim.lua`, `nvim.lua`, `vim.vim`, `emacs.el` | The check below, and what it has Neovim, Vim and Emacs run |

## What a grammar cannot tell

- **The place.** A name that begins a step is a call for a grammar, whether or not the host has the action.
- **tree-sitter and the character U+0000.** A text of cotl may hold it in a comment and in a text in quotes. The lexer that tree-sitter makes takes it for the end of what it reads, and the tree has an error there.
- **A word of the language in the place of a name.** `let`, `for`, `then` and the other words that are never names are an error for the reader where a name or a value is expected, as in `let a = then`. tree-sitter takes such a word for a name there: a parser at version 14 of its ABI cannot be told which words are never names.
- **A step that ends too early for tree-sitter.** Where a line ends inside a step that is not yet whole, as after `wait` or after `retry`, the reader says what is missing, and tree-sitter takes what the next line holds for the rest of the step. The same holds of a dot that ends a line in what an `if` asks. Every other dot at the end of a line or at its head is an error for tree-sitter as well.
- **The grammar of TextMate and the syntax of Vim read a line at a time.** A line that begins with `take`, `concurrent` or `parallel` and a value goes on the `each` above it, and is a call of an action of that name where no `each` is above it. Both take it for the first. A word that is read by its place is a word of the language for them where its line shows that: `each` before a name and `in`, `until` after `wait`, `given` before a value on the line that begins with its `example`, a type among the parameters of a function. The reader goes on to the next line where an item, a step or a value is not yet complete, so the end of a line may stand between such a word and what shows it, as in `action NAME` with its parameters on the next line. There they tell neither the word nor the types of those parameters. The word after a dot is a name whatever it is, and both take it for one, also with white space between the two. Where the dot ends the line before, they take such a word for what it is elsewhere, as `if` on the line after `event.`: outside brackets the reader refuses the name at that dot and reads the word so too, and inside brackets, where it takes the word for a name, they differ from it. A line of steps that begins with `example` and a value is a call of an action of that name: both take it for an example. A `given` on a line after that of its `example` is a name for them; where a text of the example goes over the end of a line, the line that the text ends on is still the example's. On the line of an example they take a name `given` for the word where a bracket stands after it with a space between, as in `given (1)`, and then a `given` right before it for a name. They take the word for a name where a minus stands after it, as in `given -1`, or a bracket with no space between, as in `given(1)`, which is how a function of that name is called.

## The check

```text
$ make editors
$ make editors WITH="--vim vim --emacs emacs --code code-oss"
```

It holds the two grammars and the syntax of Vim to the reader of the tool, over the files `*.cotl` of the repository, the blocks of the guide, of the README and of the RFCs, the texts of the grammar's tests, each of those once more for each place between two tokens of a line with the end of a line put there, and two thousand files made from the grammar. A folder named after `python3 editors/check.py` adds its files, as the corpus that the fuzzer keeps of its target `cotl-text`. In a file of such a folder, and in a text with an end of a line put into it, the grammar of TextMate and the syntax of Vim may differ from the reader where the end of a line means nothing: the check takes that end out, where the reader marks the same parts with a space in its place and refuses the text with a semicolon in its place, and holds the two to the reader in what is left. It prints how many texts those are. The second line names the programs of editors: the check starts each that is named, in a home that it makes and that is empty, and asks it what it does with a file of cotl. Every program that the check starts has a quarter of an hour to end in, and Neovim with the server two minutes: one that has not ended then is stopped with what it started, its part of the check fails, and the parts after it are run.

- `src/parser.c` is what `tree-sitter generate` makes of `grammar.js`, and the tests pass. The tree of each test names the fields of its nodes. tree-sitter holds the fields of a test to its tree only where the tree names one, so the check has the tool write every tree anew with its fields, and the trees of `test/corpus/` are the ones that it writes. A query that asks for `_item`, `_step` and `_value` by their names is read, and finds nodes of each in the texts.
- tree-sitter parses every text that is of the grammar with no error, and every other with one. Two kinds are left out: the texts of the tests that the end of a line was put into, and the errors that this grammar does not tell, as a `wait` in a function and those above, each of which `check.py` names. Of the texts of a folder that is given to the check, one that tree-sitter takes for another reason is printed and is no failure.
- In each of those texts, the words of the language, the types, the comments and the patterns are the ones that the reader marks, for the query of tree-sitter, for the grammar of TextMate and for the syntax of Vim. The grammar of TextMate is read as an editor reads it: `textmate.py` keeps the rules that are open, and Oniguruma, the library that the editors use, reads the patterns. The syntax of Vim is read by the engine of Neovim, which says through `vim.lua` what it takes each byte for. Where a Vim is named, Vim reads it as well, through `vim.vim`, and says what it does with a file: its type, by its ending and by its first line, its comment settings, `gq` on a comment, the comment commands, and what a level is.
- The copies of the queries for Zed, and the list of patterns in the mode of Emacs, are the ones that `queries.cotl` makes, and capture the nodes that `highlights.scm` captures.
- tree-sitter reads each query of the extension of Zed with the grammar, and the extension, its language and the grammar name one language.
- Neovim, started with the lines that this README has for it, has from the server the finding of a file, where a name is given, its uses, and a rename, each with a file of the folder that is not open, and the layout of a file that is not in it. This is done through `nvim.lua`.
- The brackets of the mode of Emacs balance. That is all that is said of the mode where no Emacs is named. Where one is, it loads the mode and `emacs.el`: the faces that it gives every text are held to the reader, and it says the mode of a file, its items, a value in a text, a comment, a name beside a mark, a backslash in single quotes, the files of the repository indented again from nothing, and what Eglot has from the server, with a fix put in, and with a name: where it is given, its uses, a rename that is refused and one that is done, and then the layout of a file that is not in it.
- The test of the client of VS Code passes, under Node, and Node reads `inside.js`, which only a VS Code runs. Where a VS Code is named, the folder `vscode/` is copied into its folder of extensions, and `inside.js` asks the editor from inside it: the findings, the server started anew, the hover, the completions, the tokens, a fix put in, a name given, used and written as another, the layout of a file, a comment, a bracket that is closed, and what the editor itself takes each byte of every text for by the grammar of TextMate.

It needs the `tree-sitter` program, the library Oniguruma, Neovim and Node on the machine, so it is no part of `make code`. It looks for the programs where the shell looks, by `PATH`, and for what cargo built under `target/` of the workspace, or where `CARGO_TARGET_DIR` says; a program that it does not find is named before anything runs. VS Code is started on a platform of its engine that needs no display, without the network. Zed takes no orders from a program: the harness of the record above presses its keys.

## Changing the grammar

After a change of `grammar.js`, in `tree-sitter-cotl/`:

```text
$ tree-sitter generate --abi 14 --js-runtime native
$ tree-sitter test
```

The parser is made at version 14 of tree-sitter's ABI and not at 15, the newest: a library of tree-sitter from before 2025 loads 14 and not 15, and of what 15 adds the grammar could use one thing, the list of the words that are never names. With `--js-runtime native` the program reads `grammar.js` itself, and no Node is needed. A new test is a name and a text in a file of `test/corpus/`, with the line `(a b: (c))` below them in the place of its tree; `tree-sitter test -u` writes the tree there, which is then read. Below a text with no tree, or with a tree that names no field, the tool writes the tree without its fields, and the check refuses it.

After a change of `queries/highlights.scm` or of `queries/injections.scm`, the copies are made again:

```text
$ cotl run queries.cotl --write
```
