---
title: "Formatting rules"
weight: 150
group: tool
description: "The one layout that cotl fmt gives a file."
---

## The command

```text
cotl fmt [--check] FILE … | -
```

- Each file is read and laid out. A file that is in the layout is not written. Another is written whole: a new file beside it, with the same permissions, which then takes its name. A link is followed. So the folder of the file is what must take the write, and another name of the same file, a hard link, keeps the text as it was. What is no plain file, a pipe or a device, is read and not written. For each file that is written, a line `FILE: laid out` is printed.
- With `--check` no file is written, and the line is `FILE: not in the layout`.
- A file with an error of the grammar is not written. Its errors are printed as `cotl check` prints them, and the other files are still laid out.
- A file whose layout would be over the limit of a file is not written. The line `FILE: error: the layout of the file is over the limit of 1048576 bytes: its lines stand many levels in` says so, and the file counts as one with errors.
- A file that cannot be read or written, and one in which the tool found a fault in what it wrote, is said on the standard error, and the files after it are still laid out.
- The last line counts: `ok: 2 files` where no file was written, has an error or failed, and otherwise as `4 files: 1 laid out, 1 with errors, 1 failed`, with the parts that are not 0.
- With `-` in the place of the files, the standard input is read and its layout is written on the standard output. The errors of a text that is refused go to the standard error, and so does the line of `--check`: the output is the layout or nothing.
- The status is 0; 1 with `--check` where a file is not in the layout; and 2 for a wrong use, for a file that has an error, for a file that cannot be read or written, where the tool found a fault in what it wrote, and where the standard output cannot be written. So 1 is the answer of `--check` alone, and 2 says that a file was not laid out.
- A word that begins with `-` and is no option of the command is refused before a file is read, so an option that was written wrongly writes no file. `-` alone is the standard input, and a file whose name begins with `-` is written `./-name` or stands after `--`.
- A reader of the standard output that has gone away ends what is printed, and nothing else: the files are laid out all the same, and the status is the one that the command ends with otherwise.
- A warning of the grammar refuses nothing. An error with a fix is an error: `cotl check --fix` puts it in first.

## The words of this page

- **A token** is a word, a number, a duration, a mark, a text in quotes or a pattern, as [Syntax](syntax.md) has them. **A text in quotes** is on this page a text in double or single quotes, a pattern, and a text with values as a whole, from its `f"` to its closing quote, with the values in it.
- **A comment** is from a `#` outside a text in quotes to the end of its line.
- **A bracket** is `(`, `[` or `{`, and the mark that closes it. A `{` is **of a block** where the grammar reads a block or the parts of a `match`, and of a record otherwise.
- **A level** is two spaces.
- **A line begins a step** where its first token is the first token of an item of the file, of a step of a block or of a part of a `match`. A line that begins no step, begins with no `;`, and stands in no bracket of a value, **goes on** with the step above it.
- **An error of the grammar** is an error that the reader finds in the text of a file alone, before a name is looked for. `cotl check` shows other errors under the code `syntax`, which it finds among the names of a file: a name that is given twice is one. They refuse no layout.

## How a line ends

- A line ends as the first line of the file does that ends outside a text in quotes: with a line feed, or with a carriage return and a line feed. Where no line ends outside a text in quotes, a line ends with a line feed. The ends of lines inside a text in quotes are a part of what the text says, and say nothing of the others. Those of a text block are no part of it, and are as the others.
- The last line ends as every line does, and nothing follows it. A file without a token and without a comment is written as nothing.
- No space or tab stands at the end of a line, outside a text in quotes.
- The mark that some editors put at the head of a file of UTF-8 stays where it is.

## How far a line stands in

A line stands in by levels, with spaces. The level of a line is said by its first token, and by the brackets that are open where it begins:

| A line that | stands |
|---|---|
| begins with a bracket that closes | as the line on which that bracket was opened |
| goes on with an item of a bracket of a value: an element, a field, an argument, a parameter, a `let` at the head of a value, the value after it, or the `for`, the `where` or the `take` of a list or a record that is made | one level in from the line on which that item begins |
| stands in a bracket of a value: `(`, `[`, or the `{` of a record | one level in from the line on which the bracket was opened |
| begins a step, or begins with the `{` of a block | at the level of its block: one level in from the line on which the block was opened, and at no level outside every block |
| begins with `;` | at the level of its block, as a step does |
| begins with `else` after the `}` of a block | as the line on which that block was opened |
| goes on with a step | one level in from the level of its block |

Of the brackets that are open, the innermost says how a line stands in. The `for`, the `where` and the `take` of a list or a record that is made are no continuation of its element, and stand as the element does:

```text
let wide = [
  name + ": "
    + join(
      parts[name],
      ", "
    )
  for name in names
  where len(name) > 3
    and name != "main"
]
```

A block that is opened on a line that goes on holds its steps one level in from that line, as every bracket does:

```text
on command when not quiet and (event.exit_status ?? 1) != 0
  and event.command starts "cargo test" {
    notice.show text="tests failed"
  }
```

## Text blocks

- The value of a text block stays, and only its margin changes. Where the first quotes, or the `f` before them, are the first token of their line, the margin is the indentation of that line. Elsewhere it is one step more than that of the line on which the first quotes stand, wherever the step or the item around them begins.
- Each line of the text and the line of the last quotes begin with the new margin. What stands behind it is kept character by character, white space at the end of a line and tabs included. A line that is an empty line of the value is written empty.
- The lines of the text end as the other lines of the file do: their ends are no part of the value.
- No other text is made a text block.

## Between two tokens of a line

One space stands between two tokens of a line, and none in these places. The first row that fits says it.

| Between | stands |
|---|---|
| a token and `,`, `;`, `:` or `.` after it; `.` and the token after it | nothing |
| a token and `)` or `]` after it | nothing |
| a token and the `}` of a record after it; `{` and `}` with nothing between them | nothing |
| `,`, `;` or `:` and the token after it | a space |
| `(` or `[` and the token after it; the `{` of a record and the token after it | nothing |
| a `-` that is a sign and the token after it | nothing |
| the name of an argument, its `=`, and the token after that | nothing |
| a word and a `(` at which no value begins: the brackets of a call and of parameters | nothing |
| a token and a `[` at which no value begins: a place of a value | nothing |

- A `-` is a sign where a value begins with it, and where it follows a mark that closes no bracket.
- An argument is given by its name in a call of a step, `folder=script.dir`, and in the brackets of a function, `sort(xs, by=f)`. The `=` of a `let`, a `set`, a `keep`, a function and a parameter has a space on each side.
- A step that uses an action with one value in round brackets, written `out.print(1)`, is laid out as `out.print (1)`: a value begins at that bracket.

## Empty lines

- Where the file has one empty line or several, one stays.
- None stays at the head of the file, after a bracket that opens, before a bracket that closes, or at the end of the file.
- One exception keeps what a file says. A comment that begins with `#!` on the first line says what runs the file, and the reader takes it for no part of what describes an item. Such a comment below empty lines at the head of the file keeps one of them, so that it does not become the first line.
- A line of spaces is an empty line.
- The mark U+FEFF at the head of a file stays where it is, and is no part of the first line: the empty lines after it are those of the head of the file.

## Comments

- A comment after a token stays after it, with one space before its `#`.
- A comment on a line of its own stands as the next line of code stands, and before a bracket that closes, one level in from that bracket.
- What a comment says is not touched, from its `#` on. The spaces, the tabs and a carriage return at its end go; any other character there stays, as a part of what the comment says.
- A comment before the first token of a file stands at no level. So a first line `#!…` stays where the system looks for it.

## What is not touched

A text in quotes is written as it is, with the line ends and the spaces in it, and so are the values of a text with values. Only the margin of a text block moves with the code ([Text blocks](#text-blocks)). A token is written as it is: no quote is changed, no `;` goes, and no bracket.

## In an editor

`cotl lsp` answers `textDocument/formatting`, as [Language server](language-server.md#the-layout) says: with the layout of the document as the editor holds it, with no edit for a document that is in the layout or has an error of the grammar, and with nothing of the options that the editor sends.
