---
title: cotl in an editor
rfc: 20
status: accepted
created: 2026-12-05
affects:
  - architecture/cotl.md
---

## Summary

The tool `cotl` gains `cotl lsp`, a server of the Language Server Protocol on its standard input and output. With it an editor shows what `cotl check` finds while a file is written, puts the fix of a finding in, shows each name as what it is, tells what a name of the host or of the language does, and offers the names that the place has. For a name that a file gives, it goes to where the name is given, shows where it is used, and writes it in another way wherever it stands. It gives a document the layout of `cotl fmt`. Beside the server stand two grammars, for an editor or a page that colours a text with no server: one for tree-sitter, and one in the form of TextMate. The server is the reader of [RFC 0017](0017-a-language-for-rules-and-steps.md) itself, and the grammars are held to that reader by tests. Four editors are given what each needs to take the two: VS Code a client, Zed an extension, Vim the files of its own syntax, and Emacs a mode. Neovim takes them with lines of its settings.

## Motivation

- **A finding is seen when the tool is run, and not before.** An agent runs `cotl check` after each change that it makes. A person who writes a file in an editor sees nothing until they run it too. A finding is data, with where it lies, a code, a message, a hint and the text of its fix, and an editor's protocol carries exactly that: a diagnostic, and an edit that puts the fix in.
- **What a name is depends on the place.** `proc.run` is an action at the place `run`, and no name at a place that does not mount it. A word as `set`, `mode` or `each` is a word of the language where the grammar puts it and a name elsewhere. Only a reader that reads the file at its place knows either, and a grammar of patterns does not.
- **A file says its place** since the revision of RFC 0017 of 2026-12-05. So a server reads each file where its host does, and nobody sets the server up for a folder of rules.
- **A name that a file gives is used elsewhere,** in the file and in the files that use it. Where it is given, and which other places name the same thing, is what the reader of names works out for every file: `total` in a function may be its parameter, a name of its value or a `let` of the file. A search for the letters finds all three, and a replacement of the letters changes all three.
- **Not every text is in an editor with a server.** A page on the web, a difference between two versions, and an editor before its server has started colour a text from the text alone. They take a grammar.
- **An editor does not take a server and a grammar by itself.** VS Code starts a server only from the code of an extension. Zed takes a language only as an extension. Vim colours a text with rules of its own, and Emacs takes the colours of a tree from a mode in Lisp. VS Code and Zed are in wide use, and Vim and Emacs are named beside them.
- **Without this,** a file of cotl is plain text everywhere, and each person who wants colours writes a grammar that differs from the next one's.

## Goals and non-goals

Goals:

1. One reader. The server reads a document with the reader of the tool, at the place that the document says. What an editor shows is what `cotl check` prints for the same text: the same findings, at the same positions, with the same fixes.
2. Nothing from outside in the tool. The protocol is written in the tool, with the JSON that the language has, and adds no package.
3. Opening a file does nothing. The server uses no action and starts no program, as `cotl check` does not.
4. Grammars that agree with the reader on a file without an error: the grammar for tree-sitter reads every such file with no error of its own, and a word is a word of the language for it where it is one for the reader.
5. An editor that has a client of the protocol needs no code for cotl: the command `cotl lsp` in its settings, and the files of a grammar.
6. VS Code, Zed, Vim and Emacs each get what they need beyond that, in their own form: a client, an extension, the files of a syntax, a mode. None of it brings a package with it but the one crate that Zed requires of an extension with code.
7. A name that is written in another way leaves every text that is changed reading as before: each name in it is given where it was, and it has the findings that it had. Where that would not hold, nothing is written, and the server says why.

Non-goals:

- A layout of the server's own. The server gives a document the layout of `cotl fmt` ([RFC 0021](0021-cotl-fmt-one-layout-for-a-file.md)), whole, and no other: it lays out no part of a document, and nothing as a person types.
- An index of the folders that are open. The server looks through them when the uses of a name are asked for, and keeps nothing of them.
- A client on a package. The client for VS Code is written on what Node and VS Code have. The package that extensions take for the protocol comes with a tree from npm, and an extension that has it is built before it is used.
- An extension in a store. The marketplace of VS Code, the registry of Zed and the archives of packages for Vim and for Emacs take an extension from a repository of its own, which cotl has not got yet. Until then an editor takes the folder.
- Changes as differences. A document is sent whole on each change: a file of cotl has a megabyte at most.
- Findings for files that are not open.
- Settings of a place by the editor. A file says its place, and one that says none is a script.

## Prior art

What an editor takes of a language, and from where, is in [How editors take a language](https://nowa.im/cotty/research/studies/2026-12-how-editors-take-a-language/): the Language Server Protocol and what starts a server in each editor, the two forms of grammar and who reads each, the names that queries and themes use, and the versions of tree-sitter's ABI.

## Proposal

### The server is the tool

```text
$ cotl lsp
```

An editor starts the command and speaks the protocol with it. For each document that the editor has open, the server reads the text as `cotl check` reads a file: at the place that the first line of the document says, and at `run` where it says none; with the files that it uses; and with its examples computed. Each finding is a diagnostic. Where a finding carries a fix, the server offers it as an edit, and the editor puts it in.

### A name is shown as what it is

The reader knows of each word of a file what it is: a word of the language, a function, an action, a fact, an event, a parameter, a name of the steps, a field. The server hands that to the editor as semantic tokens, in the types that the protocol names, so that the themes that exist colour them:

```cotl
place serve lines build

keep failures = 0

on build mode restart {
  proc.run ["make", "site"] within=5m else {
    set failures += 1
  }
}
```

Here `build` after `on` is an event, `mode` and `restart` are words of the language, `proc.run` is an action of the host, `within` is the name of an argument, and `failures` is a kept value. In a script, `mode` may be the name of a parameter, and is then shown as one.

### A name leads to where it is given

For each name that a file gives, the reader knows where it gives it: after `let`, `keep`, `fn` or `action`, in a head, after `as`, in a loop. The server answers from that.

```cotl
use "lib/version.cotl" as ver

fn next(tag, step = 1) = ver.parse(tag) + step

action main() {
  let tag = "v2"
  out.print next(tag, step=2)
}
```

Asked where `tag` in the last line is given, the server says the `let` above it, and not the parameter of `next`. Asked for `ver.parse`, it says the `fn parse` of the file `lib/version.cotl`. Asked where `step` is used, it says the head of `next`, its value, and the argument `step=2`. A key of the record that an example is given is such a use: after an action with a parameter `tag`, the `tag` of `example {tag: "v1"} gives ["out.print"]` names that parameter.

Asked to write `parse` as `read`, the server answers with the edits in both files, and in each other file of the open folders that uses `lib/version.cotl` and names `parse`. Before it answers it reads the texts as they would be. If `read` is given already in that file, or a place would then name something else, in a text that is written or in one that uses the file and is not, it writes nothing and says which place.

### Two grammars for where no server runs

The grammar for tree-sitter reads the whole language, lines included, with a scanner for the ends of lines and for the words that are read by what follows them. The grammar in the form of TextMate colours comments, texts, patterns, numbers, and the words that are never names; a word that is read by its place it colours where the patterns of one line can tell. Both name what they find in the names that themes know.

### What each editor is given

All of it lies in the folder `cotl/editors`.

| Editor | For the server | For the colours with no server | Beside them |
|---|---|---|---|
| Neovim | Three lines of its settings | The grammar for tree-sitter, compiled, with its queries | |
| VS Code | `vscode/`, an extension with a client of the protocol | The grammar in the form of TextMate | The comment mark and the brackets; a setting that names the program; a command that starts the server anew |
| Zed | `zed/`, an extension that says how the server is started | The grammar for tree-sitter, with the query in the names that Zed reads | The brackets, the indentation and the outline, as queries |
| Vim | Lines of its settings for a plugin that is a client | `vim/`, a syntax in the rules of Vim | How a file of cotl is known, and the comment mark |
| Emacs | `emacs/cotl-ts-mode.el`, a mode that tells Eglot how the server is started | The grammar for tree-sitter, with the query in the faces of Emacs | The comment mark, the indentation, and the items of a file |

The query that names the parts of a tree is written once. The copies for Zed and for Emacs are made from it by a program, and a check holds them to it.

## Specification

This specifies what `cotl lsp` answers, and what the two grammars name. It is implemented by the tool `cotl`; the other side is an editor's client of the protocol, and a theme.

### Stability and version

Experimental. The server says the version of the tool. The protocol is version 3.17, of which the server answers the part below. The names of the nodes of the tree-sitter grammar may change while the language is at its version 0; the capture names of its queries and the scope names of the TextMate grammar are the conventional ones and stay. The parser of the tree-sitter grammar is made at version 14 of tree-sitter's ABI.

### Quick start

Neovim, in `init.lua`, with `cotl` on the path:

```lua
vim.filetype.add({ extension = { cotl = 'cotl' } })
vim.lsp.config('cotl', { cmd = { 'cotl', 'lsp' }, filetypes = { 'cotl' }, root_markers = { '.git' } })
vim.lsp.enable('cotl')
```

`root_markers` names the folder that is open, the nearest above a file that holds `.git`: the uses of a name are looked for in its files. For VS Code, Zed, Vim and Emacs, the README of `cotl/editors` has the lines.

### Terms and invariants

- A **document** is a text that the editor has open, known by its URI. Its text is the editor's, whatever the disk holds.
- A **mark** is a part of a text with what the reader found it to be.

1. The diagnostics of a document are the findings that `cotl check` gives for a file with the same text at the same path: as many, in the same order, each with the same range, level, code and message. The one difference is a file that the document names and the server does not read, by [what it reads of the disk](#documents): the finding of the line that names it says so.
2. The edit of a fix is the fix of its finding: the range of the finding, and the text of its `fix`. Putting in the fix of each error of a document, and reading again, is what `cotl check --fix` does.
3. The server changes no file and uses no action. It reads the files that a document names: the files that it uses, and the files of a place and of packs that its first line names. For the uses of a name that another file may take, it reads the files of cotl in the folders that the editor has open, and for another name, the files that those of them that would change name. Each is a file, and no folder, pipe or device, within a bound.
4. No message ends the server but `exit`. A message that is not of the protocol is answered with an error, or passed over where it asks for no answer.
5. A word of a document without an error has one mark, and the marks of a document do not overlap.
6. The edits of a name that is written in another way leave each text that they change with the marks that it had, each what it was and given where it was, and with the findings that it had, each with its code and its level where it was. The places that name it are those that named it. Each place of a text that uses the file, changed or not, that names something of the file names what it named.
7. The edit of a layout, put in, makes the document the text that `cotl fmt` writes for a file with the same text. A document that `cotl fmt` leaves as it is, or refuses, has no edit.

### Format and semantics

#### The command

`cotl lsp` takes no file and no option of its own. The word `--stdio`, which some clients add, is taken and means nothing. Any other word is refused with the usage, and the status is 2.

#### Messages

- A message is a header and a body, as the protocol has it: `Content-Length: N`, an empty line, and `N` bytes of JSON in UTF-8. Other fields of the header are passed over. A header that says no length is passed over, and a line on the standard error says so.
- A body of more than 16 MiB is read and dropped, and a line on the standard error says so. A body that is no JSON, or no object, is answered with the error `-32700`, and one that is no request, notification or response with `-32600`, each with `id` as `null`. The `id` of a message is a number or a text, and its `method` a text: a message with another `id` is answered with `-32600` and `id` as `null`, and one with another `method` with `-32600` and its `id`.
- A request that the server does not answer is answered with the error `-32601`. A notification that it does not know is passed over.
- A request before `initialize` is answered with the error `-32002`. A second `initialize`, and a request after `shutdown`, are answered with `-32600`. A notification before `initialize` or after `shutdown` is passed over, unless it is `exit`.
- A request that does not name what it needs, a document, a range, a position or a new name, is answered with the error `-32602`. An answer that is more than a message holds is the error `-32603`.
- A name that cannot be written in the way that is asked for is answered with the error `-32803`, whose message says why in a sentence.
- `shutdown` is answered with `null`. `exit` ends the server: with status 0 after a `shutdown`, and with status 1 otherwise. So does the end of the standard input, with status 1.
- The server writes nothing but messages on its standard output.

#### What the server says it can do

The answer to `initialize`:

```json
{
  "capabilities": {
    "positionEncoding": "utf-16",
    "textDocumentSync": { "openClose": true, "change": 1 },
    "codeActionProvider": { "codeActionKinds": ["quickfix"] },
    "hoverProvider": true,
    "completionProvider": { "triggerCharacters": ["."] },
    "semanticTokensProvider": {
      "legend": {
        "tokenTypes": ["comment", "string", "regexp", "number", "operator", "keyword", "function", "method", "variable", "parameter", "property", "event", "namespace", "type"],
        "tokenModifiers": ["declaration", "readonly", "defaultLibrary"]
      },
      "full": true
    },
    "definitionProvider": true,
    "referencesProvider": true,
    "renameProvider": { "prepareProvider": true },
    "documentFormattingProvider": true,
    "workspace": { "workspaceFolders": { "supported": true, "changeNotifications": true } }
  },
  "serverInfo": { "name": "cotl", "version": "VERSION" }
}
```

A position is a line from 0 and a count of UTF-16 code units in it, which every client takes. A line ends with a line feed, with a carriage return and a line feed, or with a carriage return alone. The server says no position past the end of a line: a place between a carriage return and its line feed is the end of the line. A position that a client names past the end of a line is the end of that line, one inside a character is the start of the character, and a line past the last is the end of the text.

#### Documents

- `textDocument/didOpen` gives a document its text, `textDocument/didChange` gives it a new text whole, and `textDocument/didClose` ends it. After a close, the server publishes no diagnostics for the URI: an empty list.
- The new text of a change is that of the last of its `contentChanges` that names no range. One that names a range is passed over: the server said that it takes a text whole.
- A request about a document that is not open is answered with nothing of it: no fixes, no tokens, `null` for a hover and for where a name is given, no names and no uses. A new name for a name of it is refused.
- **The folders that the editor has open** are those of `workspaceFolders` of `initialize`, and the one of `rootUri` where that names no list. `workspace/didChangeWorkspaceFolders` takes folders away and adds folders. A folder whose URI is not of the scheme `file`, or names another machine than `localhost`, is passed over, and a folder that is named twice is one folder.
- A URI of the scheme `file` is the path of the document: the files that it uses and the files that its first line names are found from its folder. A document of another scheme has no folder, and each such file is not there for it.
- A file that a document uses is read from the disk, unless it is itself an open document: then its text is the editor's.
- **What the server reads of the disk** for a document is a file of at most 16 MiB, the most that a document itself may be in one message: a file that the document uses, and the file of a place or of a pack that its first line names. A folder, a pipe and a device are not opened: a pipe would be waited for until something writes to it, and a device may have no end. The finding of the line that names such a thing says `it is no file`, and that of a longer file that it is longer than the server reads of one.
- After each open and each change the server reads the document again and publishes its diagnostics, with the version of the document. It does the same for each open document that uses the one that changed. Where several changes of one document wait to be read, the last is read.

#### Diagnostics

`textDocument/publishDiagnostics`, one diagnostic for each finding:

| Of the diagnostic | From the finding |
|---|---|
| `range` | From its start to its end |
| `severity` | 1 for an error, 2 for a warning |
| `code` | Its code, as `no_action` |
| `source` | `cotl` |
| `message` | Its message. Then, each on a line of its own where the finding has it: `hint: ` and its hint, `nearest: ` and the nearest names with commas between them |

A document is read at the place that its first line says, as RFC 0017 has it for [a file that says its place](0017-a-language-for-rules-and-steps.md#the-language-a-file-that-says-its-place), and at `run` where it says none. A line that names what the tool cannot take is a finding of the document, as it is for `cotl check`.

#### Fixes

`textDocument/codeAction` is answered with one action for each finding that carries a fix and whose range touches the range that is asked for:

| Of the action | Is |
|---|---|
| `title` | `fix: ` and the text of the fix, or `fix: take it out` where that text is empty, or `fix: a line feed` where it is a line feed alone |
| `kind` | `quickfix` |
| `diagnostics` | The diagnostic of the finding |
| `isPreferred` | `true` for the fix of an error |
| `edit` | `changes`, with one edit for the URI of the document: the range of the finding and the text of the fix |

A finding `missing_case` carries no fix, since what is to be done with a kind is for the author to say. Where it names what is missing, its action begins these parts behind the last part of the `match`, each on a line of its own where the closing bracket has one: `renamed =>` in a value, which is an error until something stands behind it, and `renamed { }` among steps. Its `title` is ``add the part `renamed` ``, or `add the 3 parts that are missing`, and `isPreferred` is `false`.

#### Semantic tokens

`textDocument/semanticTokens/full` is answered with the marks of the document in the order of the text, each as the five numbers of the protocol. A mark that goes over several lines, as a text may, is a token for each of its lines.

| The reader found | Type | Modifiers |
|---|---|---|
| A comment | `comment` | |
| A text; of a text with values, its quotes and what is plain in it | `string` | |
| A pattern | `regexp` | |
| A number, a duration | `number` | |
| A mark of an operation, as `+`, `==`, `??` and `=>` | `operator` | |
| A word of the language, where it is read as one | `keyword` | |
| A function of the language | `function` | `defaultLibrary` |
| A function or a declared record of the file, or of a file that it uses; an answer of an event | `function` | `declaration` where the file gives it |
| An action of the host | `method` | `defaultLibrary` |
| An action of the file, or of a file that it uses | `method` | `declaration` where the file gives it |
| A fact of the host; `event` and `failed` | `variable` | `readonly`, `defaultLibrary` |
| A `let` of the file | `variable` | `readonly`; `declaration` where it is given |
| A kept value; a name of the steps or of a value | `variable` | `declaration` where it is given |
| A parameter; the name of an argument where it is given, as `within=` | `parameter` | `declaration` in a head |
| A field after a name; a key of a record | `property` | |
| An event in the head of a rule; the name after `lines` | `event` | |
| A file's name for a file that it uses; the name of a place | `namespace` | `declaration` after `as` |
| The type of a parameter, or of a field of a declared record | `type` | |

A name that the reader does not find has no token, and a bracket, a comma and a `=` have none. In a document with an error, the marks are those of the parts that could be read.

#### Hover

`textDocument/hover` at a position is answered by what stands there:

- For a function of the language, what `cotl describe function NAME` prints.
- For a fact, an action or an event of the host, what `cotl describe place` prints for it. A name of a family of facts ([RFC 0017](0017-a-language-for-rules-and-steps.md#packs)), as `var.file`, is answered with what it prints for the family.
- For a function, an action, a `let` or a kept value of the file, its head as the file writes it, and the comment lines above it. For a declared record, also where its name stands as a type, all that the file writes of it, and those lines.
- For anything else, `null`.

The answer has `contents`, which is Markdown, and the `range` of the name. The first line, which is the head, is a block of code, fenced as `cotl` where the file writes it and as `text` otherwise, and the other lines stand after it.

#### Completion

`textDocument/completion` at a position is answered with names, by what stands before the position:

- After a name and a dot, as `proc.`, the next words of the names of the host that begin so, each once: `run`, `read`, `start`. A family of facts has a name for every word, so no word is offered for its `*`: the words before it are offered as any others, each as a word that a dot follows, and after `var.` the family `var.*` gives nothing.
- Otherwise, the first words of the names of the host; the functions of the language; the functions, the declared records, the actions, the `let`s and the kept values of the document; the names that it gives the files that it uses; and the names that are given above the position in the function, the action or the rule that holds it.

An item has `label`, `kind` and, where the name is whole, `detail` with its head. The `kind` is that of the protocol: a method for an action, a function, a variable for a fact and for a name of the steps, an event, a constant for a `let`, and a module for a word that a dot follows and for the name of a file that is used. The editor filters the items by what is written.

#### Where a name is given

`textDocument/definition` at a position is answered with a location, the URI of a text and the range of the name where it is given, or with `null`.

| At the position stands | The location |
|---|---|
| A function, a declared record, also as a type, an action, a `let` or a kept value of the document | Its name in the item that gives it |
| A parameter, or the name of an argument of a function or an action of the document | The parameter in the head |
| A key of the record that an example is given, with quotes or without, that names a parameter or a kept value | The parameter in the head, or the name of the kept value |
| A name of the steps or of a value | Where it is given: after `let`, in a loop or a search, after `as`, or before `=>` |
| The document's name for a file that it uses | The name after `as` |
| A function, a declared record, also as a type, an action or a `let` of a file that is used, as `parse` in `ver.parse` | Its name in that file |
| The name of an argument of a function or an action of a file that is used | The parameter in the head, in that file |
| The path of a `use` | The start of the file that it names |
| A name where it is given | That place |
| Anything else: a name of the host or of the language, a word of the language, a field, a name that nothing has | `null` |

- A position is at a name where it lies inside the name, before its first character, or directly after its last.
- Where a name is given twice in one block, each use names the one that was given last before it. Where a file gives a name twice, which is its error, the first is the name.
- **The record that an example is given** names what it gives a value to. Of an example that stands after an action, a key of the written record names the parameter of that action of the same name. Of every example, a key names the kept value of the file of that name, where it names no such parameter. A key in quotes names the same, where nothing but the name stands between its quotes: the name is then the part between them. Any other key is a field, and so is every key of a record that is not written where the example is given one.
- A file that is used is read as the document reads it: from the folder of the document, and as the editor has it where it is an open document. Its URI is the one of that document, or `file://` and the path of the file: below a folder that the editor has open, the path under that folder as the editor named it, and otherwise the name under which the tool knows the file. A file that cannot be read gives `null`.
- A file of the disk is located as an editor holds it: the mark U+FEFF at its head is no character of it.
- A name of a file that is used which begins with `_` is that file's own, and gives `null`.

#### The uses of a name

`textDocument/references` at a position is answered with the locations that name what the name at the position names: a list, which is empty where no name that a file gives stands there. The place that gives the name is among them unless `context.includeDeclaration` is `false`.

- **In the text that gives the name,** every place that names it, the keys of what an example is given among them.
- **In other texts,** where a file that uses that text may name it: a function, a declared record, an action or a `let` whose name does not begin with `_`, and a parameter of the head of such a function or action. Those texts are the other documents that are open, and the files in the folders that the editor has open whose names end in `.cotl`. A text is looked through where a `use` of it names the file that gives the name.
- **How the folders are looked through.** The folders are gone through from the top, each folder before the folders in it. An entry whose name begins with a dot is passed over. A link to a folder is not gone into. A link to a file is read as the file that it leads to, and a file that is reached twice is read once. A file is named by its path under the folder as the editor named it, by whatever links that path goes. An entry whose name is not UTF-8 counts, and names nothing that is read. A folder is not gone into where it says that it is a cache, by a file `CACHEDIR.TAG` of at most 4,096 bytes that begins as the Cache Directory Tagging Specification has it, which is what cargo writes into `target`; nor where its name is `node_modules`. A folder that the editor has open is looked through all the same. A file of the folders is read at the place that its own line says, as it is when it is open, and not at the place of the text that gives the name. One of more bytes than a file may have at its own place has an error there, and no name is found in it, open or not. The place of what a line names, a place by its name or by the files that the line names, is built once for a request, by whatever path each file names it. No more than 100,000 entries are looked at for one request, no more than 16 MiB of files of cotl are read, and no more than 32 places are built; a file of more bytes than a request reads in all is passed over. Where the folders hold more, the answer has what was found, and before it the server says `window/showMessage` with the type 2, a warning, that a file past them is not seen.
- A file outside those folders that uses the file is not seen; a link in a folder to such a file is a file of the folder. Where the editor has no folder open, the documents that are open are all.
- The locations stand text by text: the text that gives the name first, then the open documents, then the files of the folders in the order in which they were found; and in a text in its order.

#### Another name for a name

`textDocument/prepareRename` at a position is answered with the `range` of the name that stands there and its text as `placeholder`, where a file gives the name, and with `null` otherwise.

`textDocument/rename` at a position, with `newName`, is answered with the edits that write the new name at every place that [the uses of the name](#the-uses-of-a-name) are, the place that gives it among them: `changes`, with a list of edits for the URI of each text, each edit the range of one place and the new name. A new name that is the name already is answered with no edits.

The request is refused with the error `-32803`:

| Where | The message |
|---|---|
| No name that a file gives stands at the position | `no name that a file gives stands there` |
| The new name is not one word of the letters a to z, digits and `_`, with no digit first | `` `NEW` is no name: `` and how a name is written |
| The text that gives the name, or a text that uses it, has a part that the reader gave up | That no name is written in another way while FILE has an error of the grammar |
| A text that would be changed would be longer than a file may be | `` `NEW` cannot be the name: with it, FILE is longer than the `` N `` bytes that are read of a file `` |
| A text that would be changed would have other marks | `` `NEW` cannot be the name: with it, FILE:LINE:COLUMN reads in another way `` |
| A text that would be changed would have a finding that it has not | `` `NEW` cannot be the name: FILE:LINE:COLUMN: `` and the message of the first such finding |
| A text that would be changed would be without a finding that it has | `` `NEW` cannot be the name: with it, this is found no more at FILE:LINE:COLUMN: `` and the message of the first such finding |
| A place would name something else: in the text that gives the name, a place that did not name it; in a text that uses that one, a place that names something of it | `` `NEW` cannot be the name: with it, FILE:LINE:COLUMN names something else `` |

- **The texts are read as they would be,** before the answer. For each text that would be changed, the server finds the marks of the new text and compares them with those of the text as it is, each moved by the edits before it: as many, each what it was, and each name given where it was. It finds the findings of the new text as `cotl check` does, with the other new texts in the place of the files that it uses, and compares them in the same way: as many, each with its code and its level where it was, in whatever order. So a new name is refused where it is a word of the language at one of the places, where a name between a place and where its name is given has it already, where a name of the host or of the language would be taken for it, and where the file gives it already. A finding that would go is a reason as one that would come: an example that did not hold and would, says that the file would compute something else.
- **What names it, and what a text that uses the file names.** In the new text that gives the name, the places that name it are those that were written, and no other: a key in quotes that had the new name already would name it. In each text that uses that text, whether it is changed or not, each place that names something of the file names what it named. So a text that asked the file for the new name in vain, and would now be given what was renamed, refuses the rename, though nothing is written in it.
- **A text of which a part was given up** refuses the rename, where it is the text that gives the name or one that uses it: a name in that part would stay as it was, and whether one stands there is not known.
- **What is not seen.** A file outside the open folders that names the name keeps the old name, and `cotl check` says so of that file. Where the folders hold more than is looked through, the server warns as for the uses. Where the file that gives the name lies in no folder that the editor has open, and a file that uses it may name the name, no file was looked through for it: before the edits the server says so, by `window/showMessage` with the type 2, and that the name is written anew in the open documents alone. A key in quotes that is written with an escape, and a record that is computed, are not known to name anything.
- `FILE` is the last part of the name of the text, and the line and the column count from 1: in the text as it would be, and for a finding that would go, in the text as it is. Of a new name of more than 80 characters, the first 80 are shown.

#### The layout

`textDocument/formatting` is answered with the edits that give the document the layout of [RFC 0021](0021-cotl-fmt-one-layout-for-a-file.md): a list of one edit, or a list of none.

- **The edit** is the lines of the document that change. Its range begins at the head of the first line that the document and its layout do not have in common, and ends at the head of the line after the last such line, or at the end of the document. Its text is the lines that the layout has between the two. So no end of the range lies inside a line, or between a carriage return and its line feed.
- **No edit** is given for a document that is in the layout, for one that has an error of the grammar, and for one that is not open. The findings of the document say what the error is.
- `options` is not read: the layout has nothing to set.
- A part of a document is not laid out, and nothing is laid out as a person types: `textDocument/rangeFormatting` and `textDocument/onTypeFormatting` are not answered.
- Where the layout of the document would be over the limit of a file, the server answers with the error `-32803` and a message that says so, and the document stays as it is: the findings of the document have nothing to say of it.
- Where the server finds that what it wrote does not read as the document reads, which is a fault of its own, it answers with the error `-32603`, and the document stays as it is.

#### The grammar for tree-sitter

- Its name is `cotl`, its scope `source.cotl`, and its files end in `.cotl`. Its root node is `file`.
- It reads the grammar of RFC 0017, [The language: its text](0017-a-language-for-rules-and-steps.md#the-language-its-text). What that grammar tells by more than the next token, a scanner tells, with tokens of no length: the end of a line that ends an item, a step or a `let` at the head of a value, where the next line that holds something does not go on with the line above; that `each`, `any`, `all`, `count` and `first` are words of the language, before a name and `in`; and that `until` after `wait` is one, where something follows it on its line. Every other word that may be a name is a word of the language where a rule of the grammar has it, and a name elsewhere.
- A text that is of the grammar for the reader has a tree with no error, but for a text that holds the character U+0000: the lexer that tree-sitter makes takes it for the end of what it reads.
- The query `highlights.scm` names what it finds with the captures that Neovim reads:

  | Capture | For |
  |---|---|
  | `@comment` | A comment |
  | `@string`, `@string.escape`, `@string.regexp` | A text and a text with values; an escape in one, with `{{` and `}}`; a pattern |
  | `@number`, `@boolean`, `@constant.builtin` | A number and a duration; `true` and `false`; `none` |
  | `@keyword`, and `@keyword.function`, `@keyword.import`, `@keyword.conditional`, `@keyword.repeat`, `@keyword.return`, `@keyword.exception`, `@keyword.operator` | A word of the language, by what it does |
  | `@operator`, `@punctuation.bracket`, `@punctuation.delimiter`, `@punctuation.special` | A mark of an operation; a bracket; a comma, a dot, a colon and a semicolon; the brackets of a value in a text |
  | `@function`, `@function.call` | The name of a function or an action where it is given; the name that begins a step, and the name of a function that is used |
  | `@variable`, `@variable.parameter`, `@property` | A name; a parameter and the name of an argument; a field after a name and a key of a record |
  | `@type.builtin`, `@type`, `@type.definition` | The type of a parameter or of a field, where it is a word of the language; where it is a declared record; the name of such a record where it is declared |
  | `@module`, `@label` | A file's name for a file that it uses and the name of a place; an event in the head of a rule and the name after `lines` |

- A word is captured as a keyword, as `@boolean` or as `@constant.builtin` exactly where the reader marks a word of the language, in a text that is of the grammar. So are `@type.builtin` and the types, `@comment` and the comments, and `@string.regexp` and the patterns.
- The grammar does not know the place. A name that begins a step is a call for it, and a name with a round bracket after it a function; whether the host has either is the server's to say.
- The query `injections.scm` hands the text of a pattern to a grammar named `regex`, where the editor has one.

#### The grammar in the form of TextMate

- One file of JSON, `cotl.tmLanguage.json`, with the scope `source.cotl`. Its patterns are those that Oniguruma reads, the library of the editors that take this form.
- It names:

  | Scope | For |
  |---|---|
  | `comment.line.number-sign.cotl` | A comment |
  | `string.quoted.double.cotl`, `string.quoted.single.cotl`, `string.interpolated.cotl` | A text in double quotes, one in single quotes, and a text with values |
  | `constant.character.escape.cotl`, `invalid.illegal.escape.cotl` | An escape in a text, and a backslash before what is none |
  | `meta.embedded.line.cotl`, with `punctuation.section.embedded.begin.cotl` and `…end.cotl` | A value in a text, and its brackets |
  | `string.regexp.cotl` | A pattern |
  | `constant.numeric.cotl`, `constant.language.cotl` | A number and a duration; `true`, `false` and `none` |
  | `keyword.control.cotl`, `keyword.other.cotl`, `keyword.operator.word.cotl` | A word of the language: of the steps and of a choice; of an item, of a rule and of a name; of a comparison |
  | `keyword.operator.cotl` | A mark of an operation |
  | `storage.type.function.cotl`, `entity.name.function.cotl` | `fn` and `action` before a name, and that name; also the name of a function that is used |
  | `entity.name.namespace.cotl` | The name of a place |
  | `support.type.cotl`, `entity.name.type.cotl` | The type of a parameter or of a field, where it is a word of the language; the name of a declared record, there and after its `record`, which is `storage.type.cotl` |

- The words that are never names are words of the language for it everywhere but after a dot and before the colon of a key. A word that is read by its place is one where its line shows it: a word that begins an item, at the head of a line, with what the item holds after it; a word that begins a step, at the head of a line and after `{` and `;`, with no dot after it; `until` after `wait`; `each`, `any`, `all`, `count` and `first` before a name and `in`; `take`, `concurrent` and `parallel` before a value; `wait` after `retry` on its line; `pack` and `lines` on the line of a place; and a type among the parameters of a function or an action. Such a word that is given a value with `=`, or stands before a colon, is a name.
- It reads a line at a time, and differs from the reader where what tells a word stands on another line. A line that begins with `take`, `concurrent` or `parallel` and a value is the rest of an `each` for it, also where no `each` stands above and the line is a call. A word that is read by its place is a name for it where what shows it stands on the next line, and so are the types of parameters that begin there. The word after a dot that ends the line above is for it what it is elsewhere, and inside brackets it is a name. A line of steps that begins with `example` and a value is an example for it, and `given` is a word of the language on the line of an example alone.
- In every other text that the check has, the words that it names so, its types, its comments and its patterns are the ones that the reader marks.
- The folder `vscode` holds it as VS Code takes a grammar: with a `package.json` that names the language and its files, and a `language-configuration.json` with the comment mark and the brackets. The client is in the same folder.

#### The copies of the query

- `highlights.scm` is written once. `queries.cotl` makes of it the query of the extension of Zed and the list of patterns in the mode of Emacs, and of `injections.scm` the one of Zed. A copy is not changed by hand.
- Where two patterns take the same node, the later one holds: in Neovim, in Zed, and in Emacs, whose rules are given with `:override t` in the order of the patterns.
- For Zed, three captures have other names. `@spell` is left out. `@string.regexp` is `@string.regex`. `@module` is `@variable @namespace`: of two captures of a node Zed takes the right one where the theme has it, and else the left one. A name with a dot that a theme has not got is read by Zed as the name before the dot, so the others stand as they are.
- For Emacs, a capture is the name of a face, and a pattern belongs to a feature, which the levels of Emacs turn on and off:

  | Capture | Face | Feature | Level |
  |---|---|---|---:|
  | `@comment` | `font-lock-comment-face` | `comment` | 1 |
  | `@function` | `font-lock-function-name-face` | `definition` | 1 |
  | `@keyword`, and each `@keyword.…` | `font-lock-keyword-face` | `keyword` | 2 |
  | `@string`; `@string.regexp` | `font-lock-string-face`; `font-lock-regexp-face` | `string` | 2 |
  | `@type.builtin` | `font-lock-type-face` | `type` | 2 |
  | `@boolean`, `@constant.builtin`, `@module`, `@label` | `font-lock-constant-face` | `constant` | 3 |
  | `@string.escape` | `font-lock-escape-face` | `escape-sequence` | 3 |
  | `@number` | `font-lock-number-face` | `number` | 3 |
  | `@punctuation.special` | `font-lock-misc-punctuation-face` | `string-interpolation` | 3 |
  | `@punctuation.bracket`; `@punctuation.delimiter` | `font-lock-bracket-face`; `font-lock-delimiter-face` | `bracket`; `delimiter` | 4 |
  | `@function.call` | `font-lock-function-call-face` | `function` | 4 |
  | `@operator` | `font-lock-operator-face` | `operator` | 4 |
  | `@property` | `font-lock-property-use-face` | `property` | 4 |
  | `@variable`; `@variable.parameter` | `font-lock-variable-use-face`; `font-lock-variable-name-face` | `variable` | 4 |

  `@spell` is left out.

#### The client for VS Code

- The folder `vscode` is an extension: `package.json`, `extension.js`, which VS Code starts when a file of cotl is first open, and `client.js`, the client. The code requires `vscode` and what Node has, and no package. Nothing is built: the folder is the extension. `package.json` names its publisher by the identifier `nowazhu`, in the letters, digits and hyphens that the store of extensions takes for one, and the maintainer as its author.
- **The program** is the one that the setting `cotl.path` names, and `cotl` on the path where it names none: a setting that is no text names none, and so does an empty one. The client starts it with the one word `lsp`, where the editor runs and not in the folder that is open. The setting has the scope `machine`: it is set for the person or for a remote machine, and a folder cannot set it.
- **The documents.** The client tells the server of each open document whose language is cotl and which is a file or has not been saved yet, the schemes `file` and `untitled`: that it is open, each change with the whole text, and that it is closed. A save changes nothing and is not told. A document that was closed before the server had started is not told of. A document of another scheme, as the earlier side of a comparison that the editor shows, is left alone, and what the editor is given is given for the two schemes.
- **The diagnostics** of a document are shown for the version that the document has: findings that the server says of a version before it are left out. A diagnostic carries its range, its level, its code and `cotl` as its source.
- **What the editor is given** follows what the server says that it can do: the semantic tokens with the server's own list of types and modifiers, the hover, the completion with the server's characters, the fixes as quick fixes, each with its edit, and preferred where the server says so, where a name is given, its uses, another name for it, and the layout of a document.
- **The folders that are open** in the editor are told to the server when it starts, and each change of them after that.
- **A name that the server does not write** in the way that is asked for is said to the person in the server's words, and so is what the server says with `window/showMessage`.
- **The tokens of a document** are asked for again by the editor when the document changes. Where diagnostics come for a version whose tokens were given already, a file that the document uses has changed, and the client tells the editor that the tokens are not the document's any more.
- An answer that comes after the editor took its question back is not given.
- **A server that ends by itself** is started again and told of the open documents again, four times within three minutes at most. After that the client says so once, and the command `cotl.restart`, "cotl: Restart the server", starts it. A program that could not be started is said once, with the name of the setting, and is not tried again: so is a name that no program can have, as one with a zero byte in it. A change of the setting starts the program that it names now. A server that sends what is no message, as `null` where an object is expected, is sent SIGTERM, and SIGKILL where it has not left 2 s after that, and is a server that ended by itself.
- **One change of the server at a time.** A restart that is asked for while another change goes on waits for it, so that one server runs at most, and the client knows of each server that it started. After the client was told to end, none is started.
- **What the server writes on its standard error** is put into the output `cotl` of the editor, a line at a time, and so is how each server ended. A last line that has no line feed is put there when the server closes its standard error.
- **At its end** the client sends `shutdown` and `exit`. A server that has not left after 2 s is sent SIGTERM, and one that has not left 2 s after that is ended with SIGKILL, which no process refuses.
- The extension is on in a folder that is not trusted: opening a file runs nothing, and the folder does not name the program. It runs where the files are, on the remote machine where the editor is connected to one. Where the files are on no disk, the grammar colours their text and the server is told of none of them, and of a document that has not been saved yet as in any folder: `package.json` says `limited` of such a workspace, with a sentence that the editor shows.
- **A level** is two spaces in a file of cotl, as `cotl fmt` writes it ([RFC 0021](0021-cotl-fmt-one-layout-for-a-file.md)). `package.json` sets `editor.tabSize` to 2 and `editor.insertSpaces` for the language, and what a person sets for the language goes before it.

#### The extension for Zed

- The folder `zed` holds `extension.toml`, which names the extension `cotl` and its server for the language `cotl`; `languages/cotl/config.toml`, with the ending `.cotl`, the first line of a script, the comment mark, the brackets and a step of two columns; and the queries beside it: `highlights.scm` and `injections.scm`, which are made, and `brackets.scm`, `indents.scm`, `outline.scm` and `overrides.scm`.
- **The code** of the extension, `src/lib.rs`, says one thing, how the server is started. The program is the `cotl` on the path of the project's shell. Its words are those of `lsp.cotl.binary.arguments` in the settings, and else the one word `lsp`. It runs with the environment of the project's shell, and with what `lsp.cotl.binary.env` adds. Where no `cotl` is on that path, the extension says so, and names the setting. Where the settings name a program under `lsp.cotl.binary.path`, Zed does not ask the extension: it starts that program itself, with the arguments of the settings and with none where they give none, so the settings then say `lsp` as well.
- The code depends on the crate `zed_extension_api`, which Zed requires of an extension with code, and Zed compiles it to WebAssembly when it takes the extension. It is a workspace of its own: no part of the tool is built with it.
- **The grammar.** Zed takes a grammar from a Git repository at a commit, and compiles it itself. `extension.toml` names none. `dev.cotl` writes the extension into a folder with the checkout that it is run from as the repository, at its commit, and Zed's "install dev extension" takes that folder.
- **The outline** has the functions, the declared records, the actions, the rules by their events, and the kept values. **The indentation** is a step further in between two brackets.
- Zed asks for no semantic tokens unless its setting `semantic_tokens` says so. Without it the grammar colours the text, and the server gives the rest.

#### The syntax for Vim

- The folder `vim` is laid out as Vim's own folders are: `ftdetect/cotl.vim` knows a file by the ending `.cotl` and a script by its first line, `syntax/cotl.vim` is the syntax, and `ftplugin/cotl.vim` says how a comment is written and that a level is two spaces. The level is left as it was set elsewhere where `g:cotl_recommended_style` is 0. Neovim reads the same files.
- The syntax reads what the grammar in the form of TextMate reads, in the rules of Vim: comments, texts and their values, patterns, numbers, the words that are never names, and a word that is read by its place where its line shows it. It reads a line at a time as well, and differs from the reader in the same places.
- Its groups are linked to the groups that every colour scheme has:

  | Group | For |
  |---|---|
  | `Comment` | A comment |
  | `String` | A text, a text with values, and a pattern |
  | `SpecialChar`, `Error` | An escape in a text, and a backslash before what is none |
  | `Special` | The brackets of a value in a text |
  | `Number`, `Constant` | A number and a duration; `true`, `false` and `none` |
  | `Statement`, `Keyword` | A word of the language: of the steps and of a choice; of an item, of a rule and of a name |
  | `Operator` | A word of a comparison, and a mark of an operation |
  | `Function` | The name after `fn` and `action`, and the name of a function that is used |
  | `Identifier` | The name of a place |
  | `Type` | The type of a parameter or of a field, and the name of a declared record |

- In every text that the check has but the one of the line above, the words that it marks so, its types, its comments and its patterns are the ones that the reader marks.
- Vim has no client of the protocol. A plugin that is one is given the command `cotl lsp` for the file type `cotl`.

#### The mode for Emacs

- `emacs/cotl-ts-mode.el` is one file. It gives the major mode `cotl-ts-mode`, for Emacs 29.1 or later with the parser of the grammar for tree-sitter compiled where Emacs looks for parsers, and takes the files that end in `.cotl` and the scripts of `cotl`.
- The colours are the patterns of the query, in the faces and the features of the table above. The list is made by `queries.cotl`, between two lines of the file that say so. A text with values has a function of the mode in the place of its face, which gives the face of a text to what stands around the values: in Emacs a face that is given to a node lies on everything inside it, and a value in a text is no text.
- A line stands a step further in than the bracket that holds it, by `cotl-ts-mode-indent-offset`, which is 2. The functions, the declared records, the actions and the rules of a file are its items for Imenu and for the moves from one to the next.
- The mode tells Eglot how the server is started, `cotl lsp`, and `M-x eglot` starts it.

### Detection and fallback

- A client that asks for no semantic tokens gets none, and its grammar colours the text.
- A client that asks for something the server does not answer gets the error `-32601`, and goes on.
- A client that names no folder gets the uses of a name in the documents that are open, and in no other file.
- A document that says no place is read as a script. A file of rules without its first line has findings there: its first line is how the server knows it, as `cotl check` does.
- Where the tool is not on the path, the editor says so, and the grammars colour the text. The client for VS Code says it once, with the name of its setting.
- A server that ends is started again by the client for VS Code, four times within three minutes at most, and by the other editors as each of them does.

### Relation to existing protocols

- The server speaks a part of the Language Server Protocol 3.17 and adds nothing to it: no method, no type of token and no modifier of its own.
- The tree-sitter grammar is one that `tree-sitter generate` reads, and its parser is the C that it writes.
- The TextMate grammar is in the JSON form of that format.

### Examples and test vectors

A session, each line a message without its header. `C` is the client.

```text
C  {"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"capabilities": {}}}
S  {"jsonrpc": "2.0", "id": 1, "result": {"capabilities": {…}, "serverInfo": {"name": "cotl", "version": "…"}}}
C  {"jsonrpc": "2.0", "method": "initialized", "params": {}}
C  {"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {"textDocument": {"uri": "file:///w/a.cotl", "languageId": "cotl", "version": 1, "text": "action main(a) {\n  if a && true { out.print \"x\" }\n}\n"}}}
S  {"jsonrpc": "2.0", "method": "textDocument/publishDiagnostics", "params": {"uri": "file:///w/a.cotl", "version": 1, "diagnostics": [{"range": {"start": {"line": 1, "character": 7}, "end": {"line": 1, "character": 9}}, "severity": 1, "code": "syntax", "source": "cotl", "message": "`&&` is `and`"}]}}
C  {"jsonrpc": "2.0", "id": 2, "method": "textDocument/codeAction", "params": {"textDocument": {"uri": "file:///w/a.cotl"}, "range": {"start": {"line": 1, "character": 7}, "end": {"line": 1, "character": 7}}, "context": {"diagnostics": []}}}
S  {"jsonrpc": "2.0", "id": 2, "result": [{"title": "fix: and", "kind": "quickfix", "diagnostics": [{…}], "isPreferred": true, "edit": {"changes": {"file:///w/a.cotl": [{"range": {"start": {"line": 1, "character": 7}, "end": {"line": 1, "character": 9}}, "newText": "and"}]}}}]}
C  {"jsonrpc": "2.0", "id": 3, "method": "shutdown"}
S  {"jsonrpc": "2.0", "id": 3, "result": null}
C  {"jsonrpc": "2.0", "method": "exit"}
```

### Known implementations

`cotl lsp` of the tool `cotl`, in this repository; and in its folder `cotl/editors` the two grammars, the client for VS Code, the extension for Zed, the syntax for Vim and the mode for Emacs.

## Alternatives considered

- **A server on packages that exist for the protocol.** They bring the types of the whole protocol and a runtime for tasks with them, and what cotl answers is a part of it that a crate of fourteen hundred lines holds. The tool had no package from outside but `libc` then, and has `rustls` for `https` beside it since; the crate of the server has none.
- **A server as a program of its own.** It would be a second thing to install and to keep at the version of the tool. As a command of the tool it reads with the reader that runs the file.
- **Types of token of cotl's own,** as `action` and `fact`. The protocol allows them, and no theme colours a type that it does not know. An action is shown as `method` and a fact as a `variable` that is `readonly` and of the `defaultLibrary`, which themes have.
- **Positions in UTF-8,** which the protocol lets two sides agree on. The reader counts bytes, so nothing would be converted. A client need not offer it, so the conversion to UTF-16 is needed in any case, and one way is tested and not two.
- **Changes as differences.** They save the sending of a text of a megabyte at most, and add a way for the server's text to differ from the editor's.
- **Diagnostics that the client asks for,** which the protocol has beside those that the server publishes. Fewer clients ask, and a document that uses another is read again when that one changes, which the server knows and the client does not.
- **A list of the names that a new name must not be,** in the place of reading the texts as they would be: the words of the language, the names of the host, the names that the file gives. Such a list is never whole. Whether a new name is taken for another depends on where it stands: a name of a value hides a parameter only between where it is given and the end of its block. The reader says that of each place, and the server asks the reader.
- **An index of the folders, kept and held up to date.** It would answer a second question about a name faster, and the server would hold every file of a folder, and watch the folder, for a question that is asked now and then. What one look takes is in the verification.
- **Renaming in the open documents alone.** A file that is not open and names the name would be left with the old name, and that is the usual case: a file that is used is open while the files that use it are not.
- **Refusing a rename where the folders hold more than is looked through.** A person in a large folder could then give no function another name. The server writes what it found and warns: a file that it did not see has a finding at once.
- **The grammar alone, and no server.** A grammar does not know the place, and cannot say that a name is not there.
- **The server alone, and no grammar.** A page on the web runs no server.
- **The tree-sitter parser as the reader of the tool.** The reader is written by hand so that each finding has its message and its fix, and goes on after an error in its own way. A parser that is made gives an error node.
- **One grammar, converted into the other form.** No converter gives a grammar that is right about lines. Each is written for what its form can do.
- **The package `vscode-languageclient` for the client.** It is what most extensions for VS Code take, and it speaks the whole protocol. It comes with a tree of packages from npm, and an extension that has it carries that tree or is put into one file by a bundler before it is used. The server speaks a part of the protocol that fewer than 400 lines of JavaScript hold, written on what Node has.
- **A syntax for Vim made from the grammar of TextMate.** The two forms order their rules in opposite ways and look around a word in different ways, so what is made would be read by nobody. The syntax is written by hand and held to the reader by the same check.
- **A mode for Emacs on regular expressions,** for an Emacs without tree-sitter. It would be one more thing that follows the language. Emacs has had tree-sitter since version 29.
- **A query for each editor, written by hand.** Three files would say one thing and drift apart. One is written, and the copies are made.
- **Reading only the person's settings in Zed,** so that the settings of a project cannot name the program. An extension is handed the settings of a project and of the person as one, and Zed applies the settings of a project, and starts a server, only for a project that the person trusts.

## Compatibility and migration

Nothing changes for a file of cotl, for `cotl check`, or for a host. An editor that is set up for the server needs the tool at a version that has it.

## Security and privacy

- Opening a file does not run it. The server uses no action and starts no program: it reads, and computes the examples of the file, which use nothing and are held to the limits of RFC 0017.
- The server reads the files that a document names, with the rights of the person who started the editor: a file that it uses, and the files of a place and of packs. Each is a file of at most 16 MiB, and no folder, pipe or device: a file in a folder that someone else wrote cannot make the server wait for a pipe, or read a device to no end. What the server shows of them is a finding of the document.
- For the uses of a name the server reads the files in the open folders whose names end in `.cotl`: what is a file, and no pipe or device; no folder behind a link; and within the two bounds of [the uses of a name](#the-uses-of-a-name). It runs none of them. A text that a rename would change is read as `cotl check` reads it, with its examples computed and with the files that it names, each read as those of a document are. No other text of the folders is.
- The server writes no file. The edits of a rename are an answer, and the editor puts them in.
- The server sends nothing anywhere: it speaks with the editor that started it, on its standard input and output.
- **Which program an editor starts** is the person's to say, and not a folder's. In VS Code the setting `cotl.path` has the scope `machine`, which a folder cannot set, so the extension is on in a folder that is not trusted. In Zed the settings of a project may name the program, as for every server there, and Zed applies them and starts a server only once the person trusts the project. In Neovim, Vim and Emacs the command stands in the person's own settings.
- The client for VS Code starts that one program, with the word `lsp`, and nothing else. It is not started in the folder that is open, so that folder is not searched for the program.
- The extension for Zed is compiled from a crate that is not the tool's, `zed_extension_api`, with what that crate depends on. It is the extension's alone: the tool is not built with it.

## Drawbacks and risks

- **Four things follow the language.** A change of the grammar of RFC 0017 changes the reader, and with it the two grammars and the syntax for Vim. Tests hold them together, and they are still more to change. The copies of the query follow by themselves.
- **Five editors change under what they are given.** The names of captures, the interface of an extension and the settings of each are the editor's, and a version of an editor may read what is here otherwise. The client for VS Code uses the interface as VS Code has had it since version 1.75, and the extension for Zed the crate at version 0.7.
- **The TextMate grammar and the syntax for Vim are not exact** about a word that is read by its place, and cannot be. Where one is wrong, a name has the colour of a word of the language, or the reverse.
- **A text with the character U+0000** has an error in the tree of tree-sitter, where the reader has none. The language takes the character in a comment and in a text in quotes, and the lexer that tree-sitter makes does not.
- **A document that is half written** has errors, and where the reader cannot read a part, that part has no marks until it can. No name is written in another way in such a text.
- **A file that the server does not see keeps the old name:** one outside the open folders, one past the bounds, and one whose name does not end in `.cotl`, as a script without an ending. `cotl check` finds it in that file.
- **A rename reads each text that it changes several times:** its marks when its places are found, again before the new name and once after it, and its findings before and after, with its examples computed. Where 950 texts are changed, that is most of the 3.20 s of the verification.

## Verification

- **The server against the tool.** The tool is started as an editor starts it, and spoken to through its pipes: the diagnostics of a document are the findings of `cotl check --json` for a file with the same text, a file that is used among them, and the fixes of its errors, put in, give the text that `cotl check --fix` writes. A file that is open is read as the editor has it, whatever the disk holds.
- **Each message of the protocol** that the server answers has a test of a session, and so has each error. The session of this RFC is one of them.
- **Any bytes as a client.** The target `cotl-lsp` of [the fuzzer](https://nowa.im/cotty/architecture/fuzzing/#the-targets) speaks to the server with messages that its input makes. It neither ends but at `exit` nor says anything that is no JSON; the diagnostics of a document are the findings that the target computes of the same text itself, at the positions that it counts in its own way; a fix is the fix of a finding; and a token lies on a line of the text, after the one before it. Its first minute found the server ending where the names were asked for after a character of more than one byte, and its ten minutes after the fix, 876,113 runs, found nothing. What a run takes, and its bounds, are in [What a run of the fuzzer takes](https://nowa.im/cotty/evidence/2026-11-what-a-fuzzer-run-takes/#the-run-for-the-servers-target).
- **The marks.** They stand in the order of the text, none shares a byte with another, and a word of a text without an error has one. The fuzzer's targets for texts and for files made from the grammar check that of each input. Over the 22,914 texts that a night of fuzzing had kept for the first of them, the check failed on 32, all for one cause: `cotl check` did not look at the names in the count of a `retry`, so that a name that nothing has stood there in a text without an error. It looks at them now, and the 22,914 pass.
- **The names.** The tests of the reader hold, of each kind of name, where it is given: a name that an item gives, a parameter with the arguments that name it, a name of a file that is used with its parameters, a name that is given again, a file that gives a name twice, and a key of the record that an example is given, with quotes and without. They hold how far a name is open as well: a parameter that hides a name of the file, a default of a parameter, the name of a built list, of a search and of a loop, and a name after `as` or before `=>`, which the block after `else` does not have. The tests of sessions ask where each is given, at its end as well as inside it, where it is used, with and without the place that gives it, and write it in another way: in the document, in a file that is used, and in a file of the open folders that no document is, one with the mark U+FEFF at its head among them. They ask for each refusal of the table, and for a rename that a text refuses in which nothing would be written: it asked the file for the new name in vain. They hold the bounds: seventeen files of a megabyte, a folder of 100,000 entries, and thirty-three files that each name a place of their own. A file that is longer than a file may be at the place of the text that gives the name is found at its own place, and one that is longer than its own place takes is not, open or not; forty files that name the file of one place, each by its path, have that place built once. A rename of a name that other files may name says that it wrote the open documents alone where the file lies in no open folder, and says nothing where the name is the document's own, where the rename is refused, and where the folder is open. A folder that the editor names twice is looked through once, and one is found by each form of its URI. Forty-six defects were planted one at a time, in the marks of the reader, in what the server finds and holds a rename to, and in what the tool reads of the disk: each was found by a test, one of them after a test was written for it.
- **A rename on the disk.** The tool is started as an editor starts it, in a folder that holds, beside three files of cotl, a folder with a dot first, a link to the folder above, a link to a folder outside in which a file uses the file, a link to one of the three files, a folder that says that it is a cache and a folder `node_modules`, each with a file that uses the file, a file that is no UTF-8, and a pipe with the ending `.cotl`. The uses are the three files, each once. The edits of the rename, put into the files, leave three files that `cotl check` takes with no finding. With the link to the folder gone into the test finds a fourth file, with a file told from another by its path alone one file comes twice, and with the pipe opened it waits for ever: each was seen to fail so. A second folder holds what a text names that is no file: a pipe that one file uses, a pipe that another names as its place, and a link with the ending `.cotl` to a device that has no end. The rename is answered, with the five files that use the file, and a document that names a pipe has the finding that it is no file. A third folder is open by a link to it: the uses, in files that were never opened and in a link to a file outside, are named under the folder as the editor named it.
- **Any bytes as a client, for the names.** The target `cotl-lsp` asks where a name is given, for its uses, and for another name, of thirteen names: names that nothing has, that the texts give, that the host and the language have, and what is no name. A location lies inside the text of its URI, no use is said twice, and an edit lies between two characters, after the edit before it, and writes the name that was asked for. After each rename that is answered, the target puts the edits into the texts that it holds and computes the findings of each open document itself: they are those of before. A rename that is refused has the code `-32803` and says why. Its first minute with the names found a rename that was answered and left a document with one finding fewer: the document had asked the file for the new name in vain, and nothing was written in it. The server now holds every text that uses the file to what it named, and the minute after found nothing.
- **The layout.** A test of a session asks for the layout of a document that is not open, of one whose lines differ in two places, of one that is in the layout, of one whose last line has no end, of one with empty lines at its end, of one whose lines end with a carriage return and a line feed, of one with a character of two code units above the lines that change, of one that the grammar refuses, and of one whose layout is over the limit of a file, which is answered with the error. The edit is whole lines in the place of whole lines, what the request says of tabs is not read, and nothing is published before the answer, since the document is not read for it. The tool, started as an editor starts it, is asked for the layout of seven texts, and each edit, put in, makes what `cotl fmt` writes of the same text on its standard input; a text that `cotl fmt` leaves or refuses has no edit. The target `cotl-lsp` asks for the layout of the documents that it opens, with any tabs: the one edit begins and ends where a line does, puts whole lines in, and makes the text that the layout gives of the text that the target holds; a document that is not open, that the grammar refuses or that is in the layout has none.
- **An editor.** Neovim 0.12, in a home that holds nothing but the lines of the quick start and of the README of the grammars, opens a file with an error: it shows the diagnostic, the colours of the grammar, and the tokens of the server over them. The check starts Neovim with the lines of the quick start as well, in a folder that holds a file which uses a name and is never opened: it asks where the name is given, for its uses, which are in three files, for a rename that the server refuses, which Neovim tells in the server's words, and for one that is done, in the three files. With `root_markers` taken out of the lines, the file that is not open kept the old name: the check was seen to fail so.
- **The client for VS Code.** Its test runs the client under Node, with a stand-in for the editor that has what the client uses of the editor's interface, in the names and the shapes of that interface's declarations. The client speaks with the server of the tool. The test goes through a document with an error and its fix put in, the tokens, the hover and the completion, a file that a document uses and that changes, a save, a document that is closed, characters of more than one byte, a server that is ended under the client, one that ends again and again, a program that is not there, a change of the setting, findings of a version that the document has left behind, an error of the process after its start, a name that no program can have, a setting that is no text, two restarts at once, a restart at the end and after it, a server that sends what is no message, a last line of the standard error without a line feed, a server that does not leave when it is told to, and the end. Fifteen defects planted in the client, one at a time, were each found, and thirteen more with the revision of 2026-12-21. What the client does in VS Code itself is below.
- **The grammars against the reader.** `cotl/editors/check.py`, which `make editors` runs, asks the reader of every text it has whether the text is of the grammar and what each of its parts is: the files of cotl of the repository, the blocks of the guide, of the README and of the RFCs, the texts of the tests of the tree-sitter grammar, and two thousand files made from the grammar; and, where a folder is named, its files, as the corpus that the fuzzer keeps of its target for texts.
  - The parser in the repository is what `tree-sitter generate` makes of the grammar, and the 53 tests of the grammar pass: a text, and the tree that it has.
  - tree-sitter parses each text that is of the grammar with no error. With the fuzzer's corpus of 2026-12-05 that is 2,437 texts of 2,437, beside 4 that hold U+0000 and are not asked.
  - In each of those texts the words of the language, the types, the comments and the patterns that `highlights.scm` captures are the reader's: 2,437 of 2,437.
  - The same four of the TextMate grammar are the reader's in 2,440 of 2,441 texts. The grammar is read as an editor reads it: a program of the check keeps the rules that are open, and Oniguruma reads the patterns. The one text that differs is the test of a line that begins with `take` where no `each` stands above it, and the check names it and requires that it differs.
  - The same four of the syntax for Vim are the reader's in 2,440 of 2,441 texts, and the one text that differs is the same. The syntax is read by the engine that reads it in an editor: Neovim loads it, and says what it takes each byte for. Vim 9.2 reads it to the same result, with the same text apart.
  - The copies of the query for Zed and for Emacs are what `queries.cotl` makes, and each captures the nodes that `highlights.scm` captures in 2,437 of 2,437 texts. tree-sitter reads the six queries of the extension for Zed with the grammar. Where no Emacs is named, the check says of the mode that its brackets balance, and no more.
  - A defect planted in each was found: a word taken out of the grammar, a word taken out of the query, the scanner made to go on at `take` everywhere, a word taken out of the TextMate grammar, a pattern that Oniguruma does not read, a comment by another mark, and a pattern that ends at the end of its line. So were fourteen in what the editors are given: four in the syntax for Vim, four in the extension for Zed, two in the mode for Emacs, two in the script that makes the queries, and two in the folder for VS Code.
- **The four other editors, each run with its piece,** in a home that held nothing else ([cotl in four editors](https://nowa.im/cotty/evidence/2026-12-cotl-in-four-editors/)). The check starts the editors that are named and asks each what it does with a file of cotl, in lines that it knows; Zed takes no orders from a program, so one presses its keys in front of a compositor of its own, and what Zed and the server said to each other is read.
  - Vim 9.2 knows a file by its ending and a script by its first line, breaks a long comment with `gq`, goes on with a comment on a new line, and makes a line a comment with its own comment commands: 11 of 11 lines.
  - Emacs 31.1 opens the files in the mode, lists the function, the action and the rule of a file as its items, gives a value in a text no face of a text, and indents each file of cotl of the repository as it is, from no indentation. Through Eglot it has the finding of a file, the hover, the completions and a fix, after which no finding is left: 19 of 19 lines. The faces that it gives are the reader's words, types, comments and patterns in 2,437 of 2,437 texts.
  - VS Code 1.138 finds the extension in the folder that it was copied into. It has the finding of a file, another process of the server after the command that starts it anew, the hover, the completions, the tokens by the server's legend and a fix, after which no finding is left; it writes a comment and closes a bracket: 16 of 16 lines. The grammar of TextMate as the editor itself reads it is the reader's in 2,440 of 2,441 texts, with the same text apart.
  - Zed 1.25 compiles the code of the extension and the grammar by itself. With the keys of a person it shows the finding, puts in its fix, shows the hover of a name of the host and the names after a dot, makes a line a comment, takes a script without the ending for cotl, and lists its items: 15 of 15 things were so.
  - The trials before these runs found two defects in the mode for Emacs, one in the client for VS Code and one in the README's settings for Zed. Each is fixed, and has a line of the check or a phase in Zed.
  - Not seen: the server in Vim, which needs a plugin of another project; any of the four on macOS or Windows; and the colours of Vim, Emacs and VS Code on a screen, since each ran without one.
  - The names came after that record. The check was run again on 2026-12-05 with the same Emacs and VS Code: each says where `double`, which one file gives and another uses, is given, its uses in the two files, why `size` is refused as its name, in the server's words, and the two lines once it is `twice`. Zed and Vim were not asked for the names.
  - The layout came after the names. The check was run again on 2026-12-05 with Neovim 0.12 and the same Emacs and VS Code: each has the server lay out a file whose lines stand otherwise, in a buffer that is set to tabs, and its lines are then those that `cotl fmt` writes. The first of these runs found that VS Code did not read the test that runs inside it, for a name that was written twice in it: the check has Node read that file now, where no VS Code is named as well. Zed was not asked for the layout.
- **What the uses of a name take in open folders.** Measured ([The uses of a name in open folders](https://nowa.im/cotty/evidence/2026-12-the-uses-of-a-name-in-open-folders/)), as medians on a laptop, the server spoken to through its pipes, up to the two bounds of a request. Going through 99,000 entries that are no files of cotl takes 15.5 ms. 16 MiB of files of cotl that do not write `use` are read in 5.94 ms, and 16 MiB that use another file are marked in 0.56 s. A rename in 950 texts that all use the file takes 3.20 s, and one in 61 texts 0.20 s. The server holds 6.7 MiB for the uses and 52.9 MiB for the rename at the bounds; before it let the marks of each text go, it held 158.8 MiB and 301.9 MiB. The numbers are of the server after its review. What the review added to a rename shows in none of them: the run before it is within 7 in a hundred wherever a request takes a millisecond or more.
- **The time from a change to its diagnostics,** beside the server of ruff on the same steps written in Python. Measured ([From a change to its diagnostics](https://nowa.im/cotty/evidence/2026-12-from-a-change-to-its-diagnostics/)), as medians on a laptop, each server spoken to through its pipes, on files of 19, 181, 1,801, 18,001 and 25,489 lines; the last is the megabyte that a file of cotl has at most.
  - One change of a file without an error: 0.053 ms under `cotl lsp` and 0.063 ms under ruff's server at 19 lines, 0.382 ms and 0.256 ms at 181, 3.49 ms and 2.21 ms at 1,801, 49.0 ms and 24.5 ms at 18,001, and 71.3 ms and 35.7 ms at the megabyte.
  - Ten changes that come at once: 0.080 ms and 0.358 ms at 19 lines, 3.47 ms and 19.0 ms at 1,801, and 50.5 ms and 329 ms at the megabyte. `cotl lsp` reads a document when no message waits, and so the last of the ten; ruff's server reads after each.
  - From the start of a server to the first diagnostics: 0.71 ms and 3.83 ms with the file of 19 lines, 4.84 ms and 5.63 ms at 1,801, 58.4 ms and 28.2 ms at 18,001, and 85.2 ms and 38.2 ms at the megabyte.
  - What a server holds: 4.9 MB and 61 MB with the file of 19 lines, 10.5 MB and 60 MB at 1,801, and 98 MB and 121 MB at the megabyte.
  - The semantic tokens of a document take a read of their own: 0.46 ms at 181 lines, 4.63 ms at 1,801 and 77 ms at the megabyte. The names that a completion offers take 0.25 ms at 1,801 lines and 2.7 ms at the megabyte.
  - **The budget.** In the same run on the same machine, `cotl lsp` takes less time than ruff's server from a change of a file of 19 lines to its diagnostics, from ten changes at once to the diagnostics of the last at every size, and from its start to the first diagnostics of a file of 1,801 lines or fewer; and it holds less memory at every size.
  - **Outside the budget, and said here:** one change of a file of 181 lines or more takes `cotl lsp` 1.5 to 2.0 times as long as ruff's server, and its start with a file of 18,001 lines or more 2.1 to 2.2 times as long. A line costs it about twice what it costs ruff's server. The two do different work: ruff's server reads a file and runs its rules, and `cotl lsp` looks up each name at the place, works out the kinds, builds what the engine runs and computes every example. No one part holds the time of a line, and it is left as it is.
  - Before the measurement, a change of the file of 19 lines took 0.173 ms: the host of a document was built from the packs at every change. The tool now keeps the hosts that it reads no file for, the place `run`, the place `serve`, and `serve` with the lines of a source. A host that a file is read for, as a place or a pack in a file, is built at each change: the file may have changed.

## Open questions

The first seven were decided by the maintainer on 2026-12-05, and the eighth is put off. The ninth was decided on 2026-12-06.

1. **The TextMate grammar.** Decided: it is kept beside the other. A page on the web and an editor without tree-sitter take nothing else.
2. **Which editors are given something.** Decided: VS Code and Zed, and Vim and Emacs, beside Neovim. Each has what this RFC specifies, and each was run with it in the editor itself: Neovim first, and the other four in [cotl in four editors](https://nowa.im/cotty/evidence/2026-12-cotl-in-four-editors/).
3. **A place for the server from its command line,** as `cotl check` has `--place`, for files that say none. Decided: none. A file says its place.
4. **Going to where a name is given, its uses, and renaming.** Decided: after this version. On 2026-12-05 the maintainer asked for them now, and they are specified here and built.
5. **Where the grammars and the extensions are published.** Decided: it waits for a repository of cotl's own. Zed takes a grammar from a repository at a commit, and the stores take an extension from one.
6. **A client for an editor that needs code to start a server.** Decided: written for VS Code, on what the editor and Node have, with no package; and for Zed, on the crate that Zed requires.
7. **The publisher of the extension for VS Code.** Decided: the maintainer, Nowa Zhu. The manifest names the publisher by an identifier, `nowazhu`, since the program that packs an extension for the store takes letters, digits and hyphens there and refuses a name with a space; the name that the store shows beside it is given where the publisher is registered. The manifest names the maintainer as the author as well.
8. **Helix.** It reads grammars for tree-sitter and names some captures in its own way. Put off: the maintainer named the editors of this version, and Helix is not among them. A copy of the query for it would be held to nothing until someone runs it there, so none is made before then.
9. **Which files the uses of a name are looked for in.** Decided on 2026-12-06, as written: the open documents, and the files that end in `.cotl` in the folders that the editor has open, outside a folder that says that it is a cache and outside `node_modules`, within 100,000 entries and 16 MiB for one request, with a warning past them. What a request takes up to those bounds is measured ([The uses of a name in open folders](https://nowa.im/cotty/evidence/2026-12-the-uses-of-a-name-in-open-folders/)). The other ways are among the alternatives: the open documents alone, an index that is kept, and a rename that is refused past the bounds. A review that the maintainer passed on recommends what is written, and the maintainer left the points of that review to be decided with the work on it. Two details came with the review and are specified: a file of the folders is read at its own place, and a rename says where it wrote the open documents alone.

## Implementation

In the crate `cotl-core`, a pass that gives the marks of a text at a place. The crate `cotl-lsp` holds the protocol and the server, and the tool gives it its pipes and reads its documents as `cotl check` reads a file. The grammars are in `cotl/editors`, with their check, and with a README that says how an editor takes each; what the four editors are given is in the same folder. How they stand on the reader is in [cotl](https://nowa.im/cotty/architecture/cotl/#the-server-for-editors). All eleven steps are written, and what was run of each, and in what, is in the verification. The order:

1. The marks of a text.
2. The messages, the documents and the diagnostics.
3. Fixes, semantic tokens, hover and completion.
4. The target of the fuzzer, and the run in Neovim.
5. The grammar for tree-sitter, with its tests against the marks.
6. The grammar in the form of TextMate, with its matcher.
7. The client for VS Code, with its test.
8. The copies of the query, and the extension for Zed.
9. The syntax for Vim.
10. The mode for Emacs.
11. Where a name is given, in the marks; and in the server where it is given, its uses and another name for it, with the client for VS Code.
12. The layout of a document as one edit, with the client for VS Code.

Read first: [RFC 0017](0017-a-language-for-rules-and-steps.md), and [cotl](https://nowa.im/cotty/architecture/cotl/).

## Revisions

- 2026-12-05: accepted by the maintainer, with the publisher of the seventh open question. After it the four other editors were run with their pieces ([cotl in four editors](https://nowa.im/cotty/evidence/2026-12-cotl-in-four-editors/)): the verification and the second open question say what each did, and Helix is put off. The runs changed three things of the specification. Zed starts a program that its settings name by itself, so the extension reads no `path` there, and the settings name the argument. The client for VS Code takes documents of the schemes `file` and `untitled`. The mode for Emacs gives a text with values a function in the place of a face.
- 2026-12-05: the identifier of the publisher is `nowazhu`, by the maintainer's word. It was written `nowa-zhu` when the RFC was accepted and in the runs of the four editors.
- 2026-12-05: where a name is given, its uses and another name for it are specified and built, by the maintainer's word of that day: the fourth open question had put them after this version. With them come the seventh goal, the sixth invariant, the folders that an editor has open, the error `-32803`, and three members of what the server says it can do. Which files the uses are looked for in is the ninth open question, and is the maintainer's to say. Of those folders, one that says that it is a cache and the folder `node_modules` are not gone into, the marks of a text are let go before the next is read ([The uses of a name in open folders](https://nowa.im/cotty/evidence/2026-12-the-uses-of-a-name-in-open-folders/)), and the quick start names the folder for Neovim by `root_markers`. A review of the names before they were committed added four things to the specification: the keys of the record that an example is given are names; a rename is held to what every text that uses the file names, changed or not, and a finding that would go refuses it as one that would come; what the server reads of the disk is a file of at most 16 MiB, and no pipe or device; and a file of an open folder is named under the folder as the editor named it.
- 2026-12-05: the server answers `textDocument/formatting` with the layout of `cotl fmt`, by the maintainer's word of that day that `cotl fmt` is built now. [RFC 0021](0021-cotl-fmt-one-layout-for-a-file.md), which specifies the layout, is under discussion, and what this RFC says of the message follows it. The non-goal that said that the server formats nothing says now that the server has no layout of its own. With it come the seventh invariant and one member of what the server says it can do.
- 2026-12-06: the ninth open question is decided as it was written, on a review that the maintainer passed on to be followed. Two things of the specification change with it. A file of the open folders is read at the place that its own line says, as it is when it is open: it was read at the place of the text that gives the name, so a file that is longer than that place takes was not read, though its own place takes it, and a rename left it with the old name. The place of what a line names is built once for a request, and no more than 32 are, which is the third bound of a request. And where a name that other files may name is written anew while the file that gives it lies in no open folder, the server says that it wrote the open documents alone.
- 2026-12-06: [RFC 0021](0021-cotl-fmt-one-layout-for-a-file.md) is accepted, and what this RFC says of `textDocument/formatting` stands as it is.
- 2026-12-06: a pack can say a family of facts, by a revision of [RFC 0017](0017-a-language-for-rules-and-steps.md#packs) of this day. A name of one, as `var.file`, is marked as a fact, and hover answers it with what `cotl describe place` prints for the family. Completion offers no word for the `*` of a family.
- 2026-12-21: the table of a fix has a third title, `fix: a line feed`, which the server gives for a fix whose text is a line feed alone: the title would otherwise be `fix: ` and a line feed, in which an editor shows nothing of the fix. The maintainer has not confirmed this revision.
- 2026-12-21: the client for VS Code makes one change of its server at a time and starts none after its end: two restarts that were asked for at once had started servers of which the client knew one. It takes a setting that is no text as none, and says a name that no program can have as a program that could not be started, where each had thrown an error at the editor. It ends a server that sends what is no message, shows the last line of a server's standard error where it has no line feed, ends with SIGKILL a server that SIGTERM did not end, and holds an error of the process after its start for no end of the server. `package.json` says what a workspace on no disk gets, and that a level is two spaces. The maintainer has not confirmed this revision.
- 2026-12-24: the client for VS Code ends a server that sends what is no message as it ends one at its own end, with SIGKILL where SIGTERM did not, and tells the server of no document that was closed before the server had started, which the server had held as open for as long as it ran. The maintainer confirmed this revision on 2026-12-24.
- 2026-12-24: the text says in full where the grammar of TextMate and the syntax of Vim differ from the reader, that the files for Vim set the level of two spaces, and that a document which has not been saved yet is told to the server in a workspace on no disk as well. The maintainer confirmed this revision on 2026-12-24.
- 2026-12-31: an editor knows the records that a file declares, by a revision of [RFC 0017](0017-a-language-for-rules-and-steps.md#the-language-records-that-a-file-declares) of 2026-12-30. A name of one is marked as a function is, or as a type, leads to its declaration, is offered and is written anew; hover shows the declaration whole. The grammars, the outline and the list of items have such a record. The maintainer confirmed this revision on 2026-12-31.
- 2026-12-31: an editor begins the parts that a `match` has not ([Fixes](#fixes)), which [RFC 0017](0017-a-language-for-rules-and-steps.md#the-language-one-of-several-records) has since this day. It is an action that a person chooses and no fix: `cotl check --fix` writes nothing for `missing_case`. The maintainer confirmed this revision on 2026-12-31.
