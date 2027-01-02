---
title: "Language server"
weight: 140
group: tool
description: "What cotl lsp answers, and the grammars for editors without it."
---

## The command

`cotl lsp` takes no file and no option of its own. The word `--stdio`, which some clients add, is taken and means nothing. Any other word is refused with the usage, and the status is 2.

## Messages

- A message is a header and a body, as the protocol has it: `Content-Length: N`, an empty line, and `N` bytes of JSON in UTF-8. Other fields of the header are passed over. A header that says no length is passed over, and a line on the standard error says so.
- A body of more than 16 MiB is read and dropped, and a line on the standard error says so. A body that is no JSON, or no object, is answered with the error `-32700`, and one that is no request, notification or response with `-32600`, each with `id` as `null`. The `id` of a message is a number or a text, and its `method` a text: a message with another `id` is answered with `-32600` and `id` as `null`, and one with another `method` with `-32600` and its `id`.
- A request that the server does not answer is answered with the error `-32601`. A notification that it does not know is passed over.
- A request before `initialize` is answered with the error `-32002`. A second `initialize`, and a request after `shutdown`, are answered with `-32600`. A notification before `initialize` or after `shutdown` is passed over, unless it is `exit`.
- A request that does not name what it needs, a document, a range, a position or a new name, is answered with the error `-32602`. An answer that is more than a message holds is the error `-32603`.
- A name that cannot be written in the way that is asked for is answered with the error `-32803`, whose message says why in a sentence.
- `shutdown` is answered with `null`. `exit` ends the server: with status 0 after a `shutdown`, and with status 1 otherwise. So does the end of the standard input, with status 1.
- The server writes nothing but messages on its standard output.

## What the server says it can do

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

## Documents

- `textDocument/didOpen` gives a document its text, `textDocument/didChange` gives it a new text whole, and `textDocument/didClose` ends it. After a close, the server publishes no diagnostics for the URI: an empty list.
- The new text of a change is that of the last of its `contentChanges` that names no range. One that names a range is passed over: the server said that it takes a text whole.
- A request about a document that is not open is answered with nothing of it: no fixes, no tokens, `null` for a hover and for where a name is given, no names and no uses. A new name for a name of it is refused.
- **The folders that the editor has open** are those of `workspaceFolders` of `initialize`, and the one of `rootUri` where that names no list. `workspace/didChangeWorkspaceFolders` takes folders away and adds folders. A folder whose URI is not of the scheme `file`, or names another machine than `localhost`, is passed over, and a folder that is named twice is one folder.
- A URI of the scheme `file` is the path of the document: the files that it uses and the files that its first line names are found from its folder. A document of another scheme has no folder, and each such file is not there for it.
- A file that a document uses is read from the disk, unless it is itself an open document: then its text is the editor's.
- **What the server reads of the disk** for a document is a file of at most 16 MiB, the most that a document itself may be in one message: a file that the document uses, and the file of a place or of a pack that its first line names. A folder, a pipe and a device are not opened: a pipe would be waited for until something writes to it, and a device may have no end. The finding of the line that names such a thing says `it is no file`, and that of a longer file that it is longer than the server reads of one.
- After each open and each change the server reads the document again and publishes its diagnostics, with the version of the document. It does the same for each open document that uses the one that changed. Where several changes of one document wait to be read, the last is read.

## Diagnostics

`textDocument/publishDiagnostics`, one diagnostic for each finding:

| Of the diagnostic | From the finding |
|---|---|
| `range` | From its start to its end |
| `severity` | 1 for an error, 2 for a warning |
| `code` | Its code, as `no_action` |
| `source` | `cotl` |
| `message` | Its message. Then, each on a line of its own where the finding has it: `hint: ` and its hint, `nearest: ` and the nearest names with commas between them |

A document is read at the place that its first line says, as with every [file that says its place](files.md#a-file-that-says-its-place), and at `run` where it says none. A line that names what the tool cannot take is a finding of the document, as it is for `cotl check`.

## Fixes

`textDocument/codeAction` is answered with one action for each finding that carries a fix and whose range touches the range that is asked for:

| Of the action | Is |
|---|---|
| `title` | `fix: ` and the text of the fix, or `fix: take it out` where that text is empty, or `fix: a line feed` where it is a line feed alone |
| `kind` | `quickfix` |
| `diagnostics` | The diagnostic of the finding |
| `isPreferred` | `true` for the fix of an error |
| `edit` | `changes`, with one edit for the URI of the document: the range of the finding and the text of the fix |

A finding `missing_case` carries no fix, since what is to be done with a kind is for the author to say. Where it names what is missing, its action begins these parts behind the last part of the `match`, each on a line of its own where the closing bracket has one: `renamed =>` in a value, which is an error until something stands behind it, and `renamed { }` among steps. Its `title` is ``add the part `renamed` ``, or `add the 3 parts that are missing`, and `isPreferred` is `false`.

## Semantic tokens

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

## Hover

`textDocument/hover` at a position is answered by what stands there:

- For a function of the language, what `cotl describe function NAME` prints.
- For a fact, an action or an event of the host, what `cotl describe place` prints for it. A name of a [family of facts](packs.md#packs), as `var.file`, is answered with what it prints for the family.
- For a function, an action, a `let` or a kept value of the file, its head as the file writes it, and the comment lines above it. For a declared record, also where its name stands as a type, all that the file writes of it, and those lines.
- For anything else, `null`.

The answer has `contents`, which is Markdown, and the `range` of the name. The first line, which is the head, is a block of code, fenced as `cotl` where the file writes it and as `text` otherwise, and the other lines stand after it.

## Completion

`textDocument/completion` at a position is answered with names, by what stands before the position:

- After a name and a dot, as `proc.`, the next words of the names of the host that begin so, each once: `run`, `read`, `start`. A family of facts has a name for every word, so no word is offered for its `*`: the words before it are offered as any others, each as a word that a dot follows, and after `var.` the family `var.*` gives nothing.
- Otherwise, the first words of the names of the host; the functions of the language; the functions, the declared records, the actions, the `let`s and the kept values of the document; the names that it gives the files that it uses; and the names that are given above the position in the function, the action or the rule that holds it.

An item has `label`, `kind` and, where the name is whole, `detail` with its head. The `kind` is that of the protocol: a method for an action, a function, a variable for a fact and for a name of the steps, an event, a constant for a `let`, and a module for a word that a dot follows and for the name of a file that is used. The editor filters the items by what is written.

## Where a name is given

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

## The uses of a name

`textDocument/references` at a position is answered with the locations that name what the name at the position names: a list, which is empty where no name that a file gives stands there. The place that gives the name is among them unless `context.includeDeclaration` is `false`.

- **In the text that gives the name,** every place that names it, the keys of what an example is given among them.
- **In other texts,** where a file that uses that text may name it: a function, a declared record, an action or a `let` whose name does not begin with `_`, and a parameter of the head of such a function or action. Those texts are the other documents that are open, and the files in the folders that the editor has open whose names end in `.cotl`. A text is looked through where a `use` of it names the file that gives the name.
- **How the folders are looked through.** The folders are gone through from the top, each folder before the folders in it. An entry whose name begins with a dot is passed over. A link to a folder is not gone into. A link to a file is read as the file that it leads to, and a file that is reached twice is read once. A file is named by its path under the folder as the editor named it, by whatever links that path goes. An entry whose name is not UTF-8 counts, and names nothing that is read. A folder is not gone into where it says that it is a cache, by a file `CACHEDIR.TAG` of at most 4,096 bytes that begins as the Cache Directory Tagging Specification has it, which is what cargo writes into `target`; nor where its name is `node_modules`. A folder that the editor has open is looked through all the same. A file of the folders is read at the place that its own line says, as it is when it is open, and not at the place of the text that gives the name. One of more bytes than a file may have at its own place has an error there, and no name is found in it, open or not. The place of what a line names, a place by its name or by the files that the line names, is built once for a request, by whatever path each file names it. No more than 100,000 entries are looked at for one request, no more than 16 MiB of files of cotl are read, and no more than 32 places are built; a file of more bytes than a request reads in all is passed over. Where the folders hold more, the answer has what was found, and before it the server says `window/showMessage` with the type 2, a warning, that a file past them is not seen.
- A file outside those folders that uses the file is not seen; a link in a folder to such a file is a file of the folder. Where the editor has no folder open, the documents that are open are all.
- The locations stand text by text: the text that gives the name first, then the open documents, then the files of the folders in the order in which they were found; and in a text in its order.

## Another name for a name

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

## The layout

`textDocument/formatting` is answered with the edits that give the document the layout of [`cotl fmt`](formatting.md): a list of one edit, or a list of none.

- **The edit** is the lines of the document that change. Its range begins at the head of the first line that the document and its layout do not have in common, and ends at the head of the line after the last such line, or at the end of the document. Its text is the lines that the layout has between the two. So no end of the range lies inside a line, or between a carriage return and its line feed.
- **No edit** is given for a document that is in the layout, for one that has an error of the grammar, and for one that is not open. The findings of the document say what the error is.
- `options` is not read: the layout has nothing to set.
- A part of a document is not laid out, and nothing is laid out as a person types: `textDocument/rangeFormatting` and `textDocument/onTypeFormatting` are not answered.
- Where the layout of the document would be over the limit of a file, the server answers with the error `-32803` and a message that says so, and the document stays as it is: the findings of the document have nothing to say of it.
- Where the server finds that what it wrote does not read as the document reads, which is a fault of its own, it answers with the error `-32603`, and the document stays as it is.

## The grammar for tree-sitter

- Its name is `cotl`, its scope `source.cotl`, and its files end in `.cotl`. Its root node is `file`.
- It reads the grammar of [Syntax](syntax.md). What that grammar tells by more than the next token, a scanner tells, with tokens of no length: the end of a line that ends an item, a step or a `let` at the head of a value, where the next line that holds something does not go on with the line above; that `each`, `any`, `all`, `count` and `first` are words of the language, before a name and `in`; and that `until` after `wait` is one, where something follows it on its line. Every other word that may be a name is a word of the language where a rule of the grammar has it, and a name elsewhere.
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

## The grammar in the form of TextMate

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

## The copies of the query

- `highlights.scm` is written once. `queries.py` makes of it the query of the extension of Zed and the list of patterns in the mode of Emacs, and of `injections.scm` the one of Zed. A copy is not changed by hand.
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

## The client for VS Code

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
- **A level** is two spaces in a file of cotl, as [`cotl fmt`](formatting.md) writes it. `package.json` sets `editor.tabSize` to 2 and `editor.insertSpaces` for the language, and what a person sets for the language goes before it.

## The extension for Zed

- The folder `zed` holds `extension.toml`, which names the extension `cotl` and its server for the language `cotl`; `languages/cotl/config.toml`, with the ending `.cotl`, the first line of a script, the comment mark, the brackets and a step of two columns; and the queries beside it: `highlights.scm` and `injections.scm`, which are made, and `brackets.scm`, `indents.scm`, `outline.scm` and `overrides.scm`.
- **The code** of the extension, `src/lib.rs`, says one thing, how the server is started. The program is the `cotl` on the path of the project's shell. Its words are those of `lsp.cotl.binary.arguments` in the settings, and else the one word `lsp`. It runs with the environment of the project's shell, and with what `lsp.cotl.binary.env` adds. Where no `cotl` is on that path, the extension says so, and names the setting. Where the settings name a program under `lsp.cotl.binary.path`, Zed does not ask the extension: it starts that program itself, with the arguments of the settings and with none where they give none, so the settings then say `lsp` as well.
- The code depends on the crate `zed_extension_api`, which Zed requires of an extension with code, and Zed compiles it to WebAssembly when it takes the extension. It is a workspace of its own: no part of the tool is built with it.
- **The grammar.** Zed takes a grammar from a Git repository at a commit, and compiles it itself. `extension.toml` names none. `dev.py` writes the extension into a folder with the checkout that it is run from as the repository, at its commit, and Zed's "install dev extension" takes that folder.
- **The outline** has the functions, the declared records, the actions, the rules by their events, and the kept values. **The indentation** is a step further in between two brackets.
- Zed asks for no semantic tokens unless its setting `semantic_tokens` says so. Without it the grammar colours the text, and the server gives the rest.

## The syntax for Vim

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

## The mode for Emacs

- `emacs/cotl-ts-mode.el` is one file. It gives the major mode `cotl-ts-mode`, for Emacs 29.1 or later with the parser of the grammar for tree-sitter compiled where Emacs looks for parsers, and takes the files that end in `.cotl` and the scripts of `cotl`.
- The colours are the patterns of the query, in the faces and the features of the table above. The list is made by `queries.py`, between two lines of the file that say so. A text with values has a function of the mode in the place of its face, which gives the face of a text to what stands around the values: in Emacs a face that is given to a node lies on everything inside it, and a value in a text is no text.
- A line stands a step further in than the bracket that holds it, by `cotl-ts-mode-indent-offset`, which is 2. The functions, the declared records, the actions and the rules of a file are its items for Imenu and for the moves from one to the next.
- The mode tells Eglot how the server is started, `cotl lsp`, and `M-x eglot` starts it.
