---
title: "cotl fmt: one layout for a file"
rfc: 21
status: accepted
created: 2026-12-05
affects:
  - architecture/cotl.md
---

## Summary

The tool `cotl` gains `cotl fmt`, which writes a file of cotl anew in one layout: how far each line stands in, where a space stands between two tokens, where an empty line stays, and how a line ends. The lines stay the author's: no line is joined to another and none is broken, and what stands in quotes or in a comment is not touched. There is nothing to set. A file that the grammar refuses is left as it is. What is written has the tokens and the comments of the file, on the lines on which the file has them, and the tool holds each file to that before it writes it. The server of [RFC 0020](0020-cotl-in-an-editor.md) gives an editor the same layout.

## Motivation

- **Where a text may be written in several ways, it is.** `sort(xs,by=f)` and `sort( xs, by = f )` are one value. A person and an agent who write one file leave it in two layouts, and the difference between two versions of the file then shows spaces beside what was changed. With one layout, a difference is a change of what the file says.
- **An agent writes most files of cotl,** and lays each out as the language that it wrote last is laid out. It runs `cotl check` after each change that it makes. A command that lays the file out is run in the same way, and leaves the agent no rules to remember.
- **The language reads line ends, and some spaces.** A step ends with its line, and a line that begins with `+` goes on with the one above it. `30s` is a duration and `30 s` is not. A tool that lays a text out without the grammar cannot promise that the text says the same afterwards, so the tool of the language does it.
- **The pages of this repository did not agree.** Where the block of an `else` opens on a line that goes on with a call, the guide wrote its steps as deep as that line, and a script of an experiment one level deeper.
- **Without this,** each group that writes rules agrees on a layout of its own or on none, and each editor stands a new line in by its own guess.

## Goals and non-goals

Goals:

1. One layout, and nothing to set. No option of the command changes it, and no file of settings is read.
2. A file says what it said. What is written has the same tokens and the same comments, each on the line on which it stood, and the reader makes the same tree of it. The tool checks the tokens, the comments and the lines of every file before it writes, and writes nothing where the check fails. What is written is itself a file that the language reads: one whose layout would be over the limit of a file is not written.
3. The lines are the author's. Where a line ends is said by who wrote it.
4. Laid out again, a layout is itself, and a file that is in the layout is not written.
5. The layout is a matter of the grammar alone. No place, no pack and no other file is read for it, so a file is laid out where its place is not at hand, and where it names what nothing has.
6. The time and the memory are in proportion to the file. A file of everyday length, up to some thousands of lines, is laid out in less time than another language's tool takes for the same blocks, and a file of any length with less memory.
7. An editor has the same layout from the server, with no other tool.

Non-goals:

- Breaking a long line, or joining two. Where a line ends is read by the language, and a layout that broke lines would need a width, which is a setting.
- Another way to write a token: the kind of quotes of a text, a `;` at the end of a line, round brackets that a value does not need.
- The order of the items of a file.
- Columns. A comment or a value does not stand under the one of the line above.
- A part of a file. The whole file is laid out.
- A fix. `cotl check --fix` puts the fix of an error in.
- Blocks of cotl inside another document. `cotl fmt -` reads the standard input, and a tool for such documents may use it.

## Prior art

- **gofmt** has no option for the layout, and breaks no line: Go has no limit on the length of a line. It stands lines in with tabs. With `-l` it lists the files whose layout differs and writes nothing, with `-w` it writes them, and without a file it reads the standard input (its documentation, and Effective Go).
- **Black** has few options, and one of them is the length of a line, at which it breaks and joins lines. Unless it is run with `--fast`, it checks each file that it changes: the tree of what it wrote is that of the file, and a second pass over what it wrote changes nothing (its documentation, "The Black code style" and its options).
- **rustfmt and Prettier** print a file anew from its tree, break lines at a width, and read their options from a file of settings in the folder (their documentation).
- **A server of the Language Server Protocol** answers `textDocument/formatting` with edits of the document, and says that it does in `documentFormattingProvider` (the specification, version 3.17). What an editor does with it is in [How editors take a language](https://nowa.im/cotty/research/studies/2026-12-how-editors-take-a-language/).

## Proposal

### The lines stay, and the layout is what stands within them

A layout has to say four things: how far a line stands in, where a space stands between two tokens of a line, where an empty line stays, and how a line ends. It does not have to say where a line ends, and here it does not. The author's lines are kept, each with the tokens that it had.

Written so:

```text
action main( tries:int=2 ) {
      proc.run [ "make","build" ] folder = script.dir
   retry tries wait 10s
   else {
   out.error f"the build failed: {failed.message}"
   fail failed }
}
```

it is laid out so:

```text
action main(tries: int = 2) {
  proc.run ["make", "build"] folder=script.dir
    retry tries wait 10s
    else {
      out.error f"the build failed: {failed.message}"
      fail failed }
}
```

That choice keeps the layout simple. It needs no width, so it has no option. A line that the author broke to be read stays broken where they broke it. And what the tool must hold a file to is plain: the same tokens on the same lines.

### The tokens say most of it, and the tree the rest

Between two tokens of a line stands one space or none, and for most pairs the two tokens say which: none before a comma, one after it. Four marks are written in two ways:

| Mark | One way | The other |
|---|---|---|
| `{` and `}` | of a block: `{ stop }` | of a record: `{a: 1}` |
| `-` | a difference: `n - 1` | a sign: `-1` |
| `(` and `[` | begin a value: `not (a)`, `in [1]` | follow one: `f(a)`, `xs[1]` |
| `=` | gives a value to a name: `let a = 1` | to an argument: `by=f` |

The tree of the file says which stands where, and it says where a step and an item begin: a line that begins neither goes on with the one above it. So a file is read by the grammar before it is laid out, and one that the grammar refuses is left as it is. Nothing else is read. A name is not looked for, so the layout needs no place.

### A file is held to what it said

Before the tool gives a layout to anyone, it holds what it wrote against the file, in two ways. It reads what it wrote into tokens, and holds them against those of the file: the same tokens, each written as it was, the same ones at the head of a line, and the same comments. A text block is held by its value and by the way it is written, not by its margin. And it reads both as characters alone, with no reader of the language between: but for spaces, tabs and the ends of lines, each line has the characters that it had. The second holds where the reader itself is at fault, and has left a character out of its tokens. Where either fails, the tool writes nothing and says that the fault is its own. The check costs one reading of the tokens of what was written and one pass over the characters of both, on every file.

That the tree is the same follows from the tokens and the lines, but for what the reader takes from the spaces themselves: at a few places of the grammar it looks at whether two tokens touch, and a comment describes an item where no empty line stands between the two. The layout writes the first as the grammar reads them, and keeps the second. The tests and the fuzzer hold the two trees against one another on every text that they lay out.

### The command, and the editor

`cotl fmt FILE …` writes each file that is not in the layout, and says which it wrote. With `--check` it writes none and says which it would write, with status 1 where there is one: that is the form for a check before a change is taken in. With `-` it reads the standard input and writes the layout on the standard output, for a program that has a text and no file.

In an editor, the server answers `textDocument/formatting` with the same layout, as one edit of the part of the document that changes. [RFC 0020](0020-cotl-in-an-editor.md#the-layout) specifies the message.

## Specification

This specifies the layout of a file of cotl, and the command that writes it. It is implemented by the tool `cotl`. The other side is whoever writes a file and expects the tool to leave it alone: a person, an agent, an editor that stands a new line in, and a program that makes files of cotl.

### Stability and version

Experimental. The layout is of version 0 of the language, and may change while the language is at that version: a change is a revision of this RFC, and a file that was in the layout may then be written once more.

### Quick start

```sh
printf 'action main( n:int=1 ) {\nout.print n+1   # one more\n}\n' | cotl fmt -
```

prints

```text
action main(n: int = 1) {
  out.print n + 1 # one more
}
```

### Terms and invariants

- **A token** is a token of the grammar of [RFC 0017](0017-a-language-for-rules-and-steps.md#the-language-its-text): a word, a number, a duration, a mark, a text in quotes, a pattern. **A text in quotes** is here a text in double or single quotes, a pattern, and a text with values as a whole, from its `f"` to its closing quote, with the values in it.
- **A comment** is from a `#` outside a text in quotes to the end of its line.
- **A bracket** is `(`, `[` or `{`, and the mark that closes it. A `{` is **of a block** where the grammar reads a block or the parts of a `match`, and of a record otherwise.
- **A level** is two spaces.
- **A line begins a step** where its first token is the first token of an item of the file, of a step of a block or of a part of a `match`. A line that begins no step, begins with no `;`, and stands in no bracket of a value, **goes on** with the step above it.
- **An error of the grammar** is an error that the reader finds in the text of a file alone, before a name is looked for. `cotl check` shows other errors under the code `syntax`, which it finds among the names of a file: a name that is given twice is one. They refuse no layout.
- **The limit of a file** is the most that the language reads as one file where no place sets it otherwise: 1,048,576 bytes ([RFC 0017](0017-a-language-for-rules-and-steps.md#the-language-limits)). The layout reads no place, and holds to that number.

1. What is written has the tokens of the file, in their order, each written as it was. Of a text block the margin, the empty lines and the ends of the lines may be written in another way, and its value is the same.
2. It has the comments of the file, each as it was written from its `#` to its last character that is no space, after the same token, and on a line of its own where it had one.
3. Two tokens that follow one another stand on one line in what is written where they stood on one line in the file, and on two where they stood on two.
4. The reader makes the same tree of what is written as of the file, with the same findings.
5. What is written, laid out again, is itself.
6. Nothing but the file is read.
7. A file with an error of the grammar is not written, and neither is a file for which the first three invariants do not hold of what the tool wrote: the tool must check them before it writes.
8. What is written is not over the limit of a file. A file whose layout would be is not written.
9. A file that begins with `#!` is written so that it begins with `#!`: the system reads those two characters where it starts the file.

### Format and semantics

#### The command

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

#### How a line ends

- A line ends as the first line of the file does that ends outside a text in quotes: with a line feed, or with a carriage return and a line feed. Where no line ends outside a text in quotes, a line ends with a line feed. The ends of lines inside a text in quotes are a part of what the text says, and say nothing of the others. Those of a text block are no part of it, and are as the others.
- The last line ends as every line does, and nothing follows it. A file without a token and without a comment is written as nothing.
- No space or tab stands at the end of a line, outside a text in quotes.
- The mark that some editors put at the head of a file of UTF-8 stays where it is.

#### How far a line stands in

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

#### Text blocks

- The value of a text block stays, and only its margin changes. Where the first quotes, or the `f` before them, are the first token of their line, the margin is the indentation of that line. Elsewhere it is one step more than that of the line on which the first quotes stand, wherever the step or the item around them begins.
- Each line of the text and the line of the last quotes begin with the new margin. What stands behind it is kept character by character, white space at the end of a line and tabs included. A line that is an empty line of the value is written empty.
- The lines of the text end as the other lines of the file do: their ends are no part of the value.
- No other text is made a text block.

#### Between two tokens of a line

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

#### Empty lines

- Where the file has one empty line or several, one stays.
- None stays at the head of the file, after a bracket that opens, before a bracket that closes, or at the end of the file.
- One exception keeps what a file says. A comment that begins with `#!` on the first line says what runs the file, and the reader takes it for no part of what describes an item. Such a comment below empty lines at the head of the file keeps one of them, so that it does not become the first line.
- A line of spaces is an empty line.
- The mark U+FEFF at the head of a file stays where it is, and is no part of the first line: the empty lines after it are those of the head of the file.

#### Comments

- A comment after a token stays after it, with one space before its `#`.
- A comment on a line of its own stands as the next line of code stands, and before a bracket that closes, one level in from that bracket.
- What a comment says is not touched, from its `#` on. The spaces, the tabs and a carriage return at its end go; any other character there stays, as a part of what the comment says.
- A comment before the first token of a file stands at no level. So a first line `#!…` stays where the system looks for it.

#### What is not touched

A text in quotes is written as it is, with the line ends and the spaces in it, and so are the values of a text with values. Only the margin of a text block moves with the code ([Text blocks](#text-blocks)). A token is written as it is: no quote is changed, no `;` goes, and no bracket.

#### In an editor

The server of RFC 0020 answers `textDocument/formatting`, as [its specification](0020-cotl-in-an-editor.md#the-layout) says: with the layout of the document as the editor holds it, with no edit for a document that is in the layout or has an error of the grammar, and with nothing of the options that the editor sends.

### Detection and fallback

A tool without the command ends `cotl fmt` with status 2 and its usage, which then names no `fmt`. A server that lays out says so in `documentFormattingProvider`. Where neither is there, a file is left as it was written, and reads the same.

### Relation to existing protocols

`--check` and `-` are what the tools of other languages take for the same two uses. The message of the server is `textDocument/formatting` of the Language Server Protocol.

### Examples and test vectors

Each row is a file of one line, and its layout. The tests of the reader lay out the first column of every row and hold it against the second.

| Written | Laid out |
|---|---|
| `let a=1+2*-3` | `let a = 1 + 2 * -3` |
| `let a = b - - 1` | `let a = b - -1` |
| `let a = [- 1,-b,2-3]` | `let a = [-1, -b, 2 - 3]` |
| `let a = f(- 1)-(- 2)` | `let a = f(-1) - (-2)` |
| `let a = f (1)*(2+3)` | `let a = f(1) * (2 + 3)` |
| `let a = not(b) and(c)` | `let a = not (b) and (c)` |
| `let a = b [0] [1]+[2] [0]` | `let a = b[0][1] + [2][0]` |
| `let a = x in[1]and[2]==[ ]` | `let a = x in [1] and [2] == []` |
| `let a = {b:1,"c" : [ ] , (d) :2}` | `let a = {b: 1, "c": [], (d): 2}` |
| `let a = g(h = 1,i=j=>k)` | `let a = g(h=1, i=j => k)` |
| `let a = f"{ b+1 }" + 'c  d'` | `let a = f"{ b+1 }" + 'c  d'` |
| `fn f( a , b:int=3 )=a+b` | `fn f(a, b: int = 3) = a + b` |
| `fn f(a) {return {a:a}}` | `fn f(a) { return {a: a} }` |
| `action a() {if true {} else {}}` | `action a() { if true {} else {} }` |
| `action a() {b(1);b -1;b c -1;b c=-1}` | `action a() { b (1); b -1; b c - 1; b c=-1 }` |
| `action a() {b[1];b c[1];set c [0] . d=[1]}` | `action a() { b [1]; b c[1]; set c[0].d = [1] }` |
| `on clock.every 5s,clock.at "08:00" when not quiet=>allow( )` | `on clock.every 5s, clock.at "08:00" when not quiet => allow()` |
| `let a = 1   # one` | `let a = 1 # one` |

The example of the proposal is a vector of several lines, and the tests hold it as well.

This file has text blocks, and is in the layout:

```text
action main(names: words) {
  let page = f"""
    <ul>
      {join([f"<li>{name}</li>" for name in names], "\n")}
    </ul>
    """
  out.print page
  file.write "parts.txt" text=join([
    """
    one
      two
    """,
    "three",
  ], "\n")
}

let files = [
  {
    name: "page.html",
    text: f"""
      <p>{len("ab")}</p>
      """,
  },
]
```

### Known implementations

`cotl fmt` and `cotl lsp` of the tool `cotl`, in this repository.

## Alternatives considered

- **Printing the file anew from its tree,** as rustfmt and Prettier do. The tool then says where every line ends, and needs a width for it; each comment has to be given a place in the tree, and one that has none is lost or moved. Keeping the tokens and the lines needs neither, and what the tool promises can be checked token by token. Not chosen.
- **Breaking a line at a width.** It is the one setting that every such tool has, since no width fits everyone. Where a line of cotl ends is read by the language, so each break has to be one that the grammar takes: after an operator, inside a bracket, before a part of a call. That is a piece of its own, and nothing here stands in its way. Put off.
- **Options: the width of a level, tabs.** With an option there are several layouts, and a file is laid out by whoever touched it last. Not chosen.
- **A tab for a level,** as gofmt has it. The guide, the RFCs and the files of this repository are written with two spaces, and a text of cotl is read in pages and in what an agent prints, where the width of a tab is somebody else's. Not chosen.
- **A block as deep as its step,** whatever line it is opened on, as gofmt lays a block out. The `}` of an item then stands at the head of its line always. But the steps of the block stand as deep as the lines of the step that go on above them, and where the head ends and the block begins is seen only at the `{`:

  ```text
  proc.run ["make", "build"] folder=script.dir
    retry tries wait 10s
    else {
    out.error "the build failed"
  }
  ```

  One rule for every bracket, the line on which it was opened, has no such case. An author who wants the `}` at the head of the line puts the `{` of the block on a line of its own, where it stands as its step does. Not chosen; it is the first open question.
- **A comment after code in a column,** under the comments of the lines around it, as gofmt lays them out, or wherever its author put it. The first needs the widths of characters as a screen shows them, and the second is no layout. One space before the `#`. It is the second open question.
- **Laying out a file with an error.** The tokens of such a file can be spaced, but which `{` is of a block is said by the tree, and the tree of such a file is not whole. An editor that lays a file out when it is saved would also write a file that its author is in the middle of. Not chosen.
- **No check of what was written.** The rules were made so that the tokens stay. A fault in them would change what a file says without a word, in every file of a repository at once, and the check costs one reading of the tokens. Not chosen.
- **Holding the trees against one another at every run,** as Black does. The tree has the places of its parts in it, so two trees are compared part by part, by code that follows every kind of node. The tokens and the lines say the same for all but two places of the grammar, and the tests and the fuzzer hold the trees. Not chosen for the tool.
- **The layout as a part of `cotl check`.** `cotl check` writes no file unless `--fix` is given, and a check that a layout is kept is one line for whoever wants it: `cotl fmt --check`. Not chosen.
- **Printing the layout by default,** and writing the file with an option, as gofmt does. The use that is typed most is the one that writes. Not chosen.

## Compatibility and migration

- **A file of cotl** that exists is laid out by one run of the command. It says what it said.
- **A host that keeps its runs.** `cotl serve --state` knows a file of rules by the hash of its bytes, and a run that waits is taken up again only by the file that it was started from ([RFC 0019](0019-cotl-serve-a-host-for-rules.md)). Laying such a file out changes its bytes as any other change does, so the runs of it that wait are ended. A file of rules is laid out before its rules wait, or when their runs may end.
- **The pages of this repository.** Six examples were not in the layout, in the guide and in RFC 0017 and RFC 0018: four blocks that open on a line that goes on, a line that stood in by four spaces, and a line of a record that stood under its bracket. They are written as the tool lays them out, and the tests hold every block of cotl of the guide and of the three RFCs to the layout.
- **The scripts of the experiments** are parts of their records, and stay as they were run.
- **RFC 0020** said that the server formats nothing. It is revised.

## Security and privacy

- The command reads the files that are named and nothing else, and writes those of them that are not in the layout. A file is written as `cotl check --fix` writes one: whole, beside the file, and then in its place, so no reader finds half a file.
- Nothing of a file is run, no program is started, and nothing is sent anywhere.
- A file of any bytes is taken: the reader's bounds hold, a megabyte of text and 64 brackets inside one another, and a file past them is refused as the grammar refuses it. Lines that stand many levels in make a layout longer than its file, up to some sixty times. A layout is written no further once it is over the limit of a file. What the tool holds is the reader's tree of the file and then the tokens of the file and of its layout: 119.4 MiB for the file that cost the most of those that were made for it, where `cotl check` holds 127.2 MiB for the same file ([What the layout of a file takes](https://nowa.im/cotty/evidence/2026-12-what-the-layout-of-a-file-takes/)).
- The command writes the files that are named, and a file that is named is replaced where its folder allows it, whatever the permissions of the file say. That is what `cotl check --fix` does, and what a person who names a file asks for.

## Drawbacks and risks

- **A fault in the layout changes what files say.** It is what the check before each write is for, with the trees held in the tests and by the fuzzer.
- **A layout that nobody chose for themselves.** A column of comments goes, and a line that stood under its bracket stands one level in.
- **Some files look worse.** A block that opens on a line that goes on has its `}` one level in. The tool breaks no line, so it does not put that `{` on a line of its own.
- **An editor that lays out when a file is saved** writes every file that is opened and saved in it, once the server says that it lays out. Zed does so unless it is set otherwise.
- **Three readings of the tokens, one of the tree and a pass over the characters** for each file, where `cotl check` reads the tokens once.
- **A very long file is laid out faster by another language's tool.** A file as long as the language reads one, 25,489 lines of everyday blocks, takes 53.6 ms, where ruff takes 33.9 ms for the same blocks in Python. Up to some thousands of lines the command is ahead.
- **A deep file may have no layout.** A file near the limit whose lines stand many levels in is longer in the layout than a file may be, and is left as it is.

## Verification

- **The rules.** Each row of the tables of the specification has a test of the reader's crate: a text that is written otherwise, and its layout. The vectors of this RFC are read from this page by a test, and held.
- **What a file said.** In a build that checks itself, each text that is laid out is read whole twice, as it was and as it is written: the two trees are the same but for where their parts stand, with the same comments above each item and the same findings, and what was written is itself when it is laid out again. The tests of the layout check themselves so in any build.
- **The check itself.** What the tool holds a file to is tested apart from the layout: a text is held against one with a token more, with another token, with a token on another line, with a line that goes on joined to the line above it, with a character less that is no space, and with a first line `#!` that stands in. Each is refused.
- **More findings than a reading keeps.** A file with more warnings than a reading keeps, and an error behind them, is refused by `cotl fmt`, by `cotl check` and by `cotl run`, with that error; the warnings alone refuse nothing.
- **A layout over the limit.** A text of some thousands of lines that stand sixty levels in is laid out where its layout is within the limit, and left where it is not; the largest file that is read, as deep, is refused without its layout being written out. A layout that only the end of its last line takes over the limit is refused, and so is one that a comment behind the last token takes over it; a layout of one byte less is written.
- **The mark at the head of a file.** Texts with the mark U+FEFF before empty lines, before a comment, before `#!` and before nothing are laid out as the same texts without it are, with the mark before them. The check that holds a layout to its file takes the mark for no part of the first line, and refuses a layout that has the mark where the file has none.
- **The pages.** Each block of cotl of the guide is laid out by the command, and each of RFC 0017, RFC 0018 and RFC 0019 by the reader's crate: all are in the layout.
- **The command.** The tool is started as a person starts it: a file is written once and keeps its permissions, a file in the layout is not written, a link stays a link, `--check` writes nothing, a file with an error is left while the others are laid out, and the standard input is laid out on the standard output. A file that is not there and one that is no text are said while the files around them are laid out; a pipe with a name is read and not written; a file whose name is as long as a name may be is written; and the files are laid out where the standard output takes nothing, which is said, and where its reader has gone away, which is not.
- **Any text.** The target `cotl-text` of [the fuzzer](https://nowa.im/cotty/architecture/fuzzing/#the-targets) lays out each of its inputs with the build that checks itself, and holds beside that: a text is refused where the grammar has an error in it, with those errors and never with none; a layout is found over the limit only for a text that is long enough for it; and a text that loads is loaded as the same instructions after it was laid out.
- **What it takes** is measured on a laptop ([What the layout of a file takes](https://nowa.im/cotty/evidence/2026-12-what-the-layout-of-a-file-takes/)). A file of 433 lines is written anew in 1.50 ms and one of 1,729 lines in 3.90 ms, where ruff takes 4.04 ms and 5.93 ms for the same blocks in Python. A file as long as the language reads one, 25,489 lines, takes 53.6 ms and 50.1 MiB, where ruff takes 33.9 ms and 88.7 MiB. A line more costs 2.1 µs. Of six files that were made to cost the most for their length, the worst takes 94.6 ms and 119.4 MiB, and a file whose layout would be over the limit is found in 36.3 ms.

## Open questions

The three were decided on 2026-12-06, with the acceptance.

1. **A block that is opened on a line that goes on.** Decided, as written: its steps stand one level in from that line, as with every bracket. The other way, a block as deep as its step, is among the alternatives. The guide wrote the other way before this RFC.
2. **A comment after code.** Decided, as written: one space before its `#`.
3. **Breaking a long line.** Decided: no line is broken, which is the first non-goal. The alternatives say what it would take.

## Implementation

In the crate `cotl-core`, a module that lays a text out and holds what it wrote to the text. The tool has the command, and writes a file as `cotl check --fix` does. The crate `cotl-lsp` answers the message. How the layout stands on the reader is in [cotl](https://nowa.im/cotty/architecture/cotl/#the-layout).

1. The layout of a text, with its check.
2. The command.
3. The check of the fuzzer's target.
4. The message of the server, and the editors.

Read first: [RFC 0017](0017-a-language-for-rules-and-steps.md), "Lines", and [cotl](https://nowa.im/cotty/architecture/cotl/).

## Revisions

- 2026-12-06: accepted. A review of the branch that the maintainer passed on recommends the acceptance once two defects of the layout were mended, and the maintainer left the points of that review to be decided with the work on it. The two are mended: the limit of a file is held at the last byte of a layout, and the mark U+FEFF at the head of a file is no part of its first line. The specification says of the mark what the layout does, and the verification names both. The three open questions are decided as they were written.
- 2026-12-19: a file with an error ends the command with the status 2, where it was 1, so that 1 is the answer of `--check` alone. The revision of [RFC 0017](0017-a-language-for-rules-and-steps.md#the-tool) of the same day gives the two statuses one meaning for all commands of the tool. A word of one dash and more was taken for a file: `cotl fmt -c FILE` said that it could not read `-c`, and wrote `FILE` anew. Such a word is refused now before a file is read. The maintainer decided on 2026-12-19 that what a review of the interfaces found to hold is changed before the first release, and has not confirmed the shape of this revision.
- 2026-12-19: a reader of the standard output that has gone away changes the status no longer, which was 1 at the least then. So 1 stays the answer of `--check` alone, as the revision of 2026-12-19 has it, and the revision of [RFC 0017](0017-a-language-for-rules-and-steps.md#the-tool) of the same day says the same of every command of the tool. The maintainer decided on 2026-12-19 that what a review of the interfaces found to hold is changed before the first release, and has not confirmed the shape of this revision.
- 2026-12-20: the rule that shows a block opened on a line that goes on reads `event.command` where it read `event.cmdline`, as the same rule of [RFC 0017](0017-a-language-for-rules-and-steps.md) does since this day. Nothing of the layout changes. The maintainer has not confirmed the shape of this revision.
- 2026-12-28: a line that goes on with an item of a bracket of a value stands one level in from the line on which that item begins ([How far a line stands in](#how-far-a-line-stands-in)). It stood as the items do, so where an element took two lines, the second looked like an element of its own. A step has had this rule since the first text. The nine files of cotl in its own repository stay as they are. The maintainer confirmed this revision on 2026-12-28.
- 2026-12-31: the parts of a `match` stand as the steps of a block do ([Terms and invariants](#terms-and-invariants)). [RFC 0017](0017-a-language-for-rules-and-steps.md#the-language-one-of-several-records) has `match` since this day, and no file could have one before. The maintainer confirmed this revision on 2026-12-31.
- 2027-01-01: The layout of a text block ([Text blocks](#text-blocks)). Only its margin moves, and its value stays. The maintainer confirmed this revision on 2027-01-01.
