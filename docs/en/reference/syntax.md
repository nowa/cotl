---
title: "Syntax"
weight: 10
description: "The grammar of cotl, how lines end, how texts, names and numbers are written, and what is refused."
---

```text
file      = [ place ] { item }
place     = "place" ( word | text ) { "pack" text } [ "lines" name ]
item      = use | let | function | kept | action | rule | example | record
use       = "use" text "as" word [ "only" "[" [ text { "," text } [ "," ] ] "]" ]
let       = "let" word "=" value
function  = "fn" word "(" [ param { "," param } [ "," ] ] ")" ( "=" body | block )
kept      = "keep" word "=" value
action    = "action" word "(" [ param { "," param } [ "," ] ] ")" block
param     = word [ ":" type ] [ "=" value ]
type      = "text" | "int" | "num" | "duration" | "time" | "bool" | "bytes" | "list" | "words" | "record" | "any"
          | text { "|" text } | "[" type "]" | [ word "." ] word
record    = "record" word "{" member { "," member } [ "," ] "}"
          | "record" word "=" name "|" name { "|" name }
member    = ( word | text ) ":" type [ "=" written ]
written   = text | [ "-" ] ( number | duration ) | bytes | "true" | "false" | "none"
          | "[" [ written { "," written } [ "," ] ] "]"
          | "{" [ ( word | text ) ":" written { "," ( word | text ) ":" written } [ "," ] ] "}"
rule      = "on" trigger { "," trigger } { modifier } [ "when" value ] ( block | "=>" value )
trigger   = name [ text | number | duration | bytes ]
modifier  = "held" duration | "every" duration
          | "mode" ( "single" | "restart" | "queue" [ number ] | "parallel" [ number ] )
example   = "example" ( value [ "given" assumed ] | assumed ) expected
assumed   = value | "{" [ entry { "," entry } [ "," ] ] "}"
entry     = ( word | text | name "(" fixed { "," fixed } [ "," ] ")" ) ":" value
fixed     = [ word "=" ] written
expected  = ( "gives" | "fails" ) value [ "keeps" value ] | "keeps" value

block     = "{" { step end } "}"
step      = call
          | "let" word "=" value
          | "set" word { "[" value "]" | "." word } ( "=" | "+=" ) value
          | "if" value block { "else" "if" value block } [ "else" block ]
          | "for" word "in" value [ "where" value ] [ "take" value ] block
          | "match" value "{" { arms ( block | "pass" ) end } "}"
          | "while" value block
          | "wait" value
          | "wait" "until" value "up" "to" value [ "else" ( block | "pass" ) ]
          | "defer" block
          | "return" value | "stop" | "break" | "continue" | "fail" value
call      = name [ value ] { word "=" value } [ "retry" value [ "wait" value ] ] [ each ]
            [ "as" word ] [ "else" ( block | "pass" ) ]
each      = "each" word "in" value [ "where" value ] [ "take" value ]
            [ ( "concurrent" | "parallel" ) value ]
end       = line-end | ";"

body      = { "let" word "=" value end } value
value     = "if" value "then" value "else" value | "match" value "{" { arms "=>" value end } "}" | or
arms      = "else" | name { "|" name } | written { "|" written }
or        = and { "or" and }
and       = not { "and" not }
not       = "not" not | test
test      = default [ compare default ]
compare   = "==" | "!=" | "<" | "<=" | ">" | ">=" | "in" | "not" "in" | "starts" | "ends" | "matches"
default   = sum { "??" sum }
sum       = product { ( "+" | "-" ) product }
product   = unary { ( "*" | "/" | "%" ) unary }
unary     = [ "-" ] piece
piece     = atom { "." word | "[" value "]" }
atom      = name
          | name "(" [ argument { "," argument } [ "," ] ] ")"
          | text | ftext | pattern | bytes | number | duration | "true" | "false" | "none"
          | "[" [ value { "," value } [ "," ] ] "]"
          | "[" value "for" word "in" value [ "where" value ] [ "take" value ] "]"
          | "{" [ field { "," field } [ "," ] ] "}"
          | "{" "(" value ")" ":" value "for" word "in" value [ "where" value ] [ "take" value ] "}"
          | ( "any" | "all" | "count" | "first" ) word "in" default [ "where" value ]
          | "(" body ")"
argument  = [ word "=" ] ( value | word "=>" value )
field     = ( word | text | "(" value ")" ) ":" value
name      = word { "." word }
word      = ( letter | "_" ) { letter | digit | "_" }
letter    = "a" … "z" | "A" … "Z"
digit     = "0" … "9"
digits    = digit { [ "_" ] digit }
number    = digits [ "." digits ]
          | "0x" sixteen { [ "_" ] sixteen } | "0o" eight { [ "_" ] eight } | "0b" two { [ "_" ] two }
sixteen   = digit | "a" … "f" | "A" … "F"
eight     = "0" … "7"
two       = "0" | "1"
duration  = digits [ "." digits ] ( "ms" | "s" | "m" | "h" | "d" )
text      = '"' characters '"' | "'" characters "'"
ftext     = "f" '"' characters '"'
pattern   = "re" text
bytes     = "x" '"' { sixteen sixteen } '"'
```

## Lines

- **Lines.** A step, an item and a `let` at the head of a value end at the end of the first line on which they are complete, or at `;`. So a value goes on to the next line where it is not yet complete, after an operator, a comma or a word that needs something after it; inside round, square or curly brackets, where the end of a line means nothing; and where the next line begins with an operator that needs a value before it: `+`, `*`, `/`, `%`, `??`, `and`, `or`, or a comparison other than `not in`. No step, item or value begins with one of those. A line that begins with `-` or with `not` is a new one, since a value may begin with either. A name is written on one line: the word after a dot stands on the line of its dot, and the dot on the line of what it follows, with or without white space between them. So a line that ends with a dot ends a name half written, which is an error at the dot, and the line below it is read as a line of its own; inside brackets the end of a line means nothing between the parts of a name either. An `else` on the next line still belongs to the step before it, and a call goes on over the lines that begin with one of its parts: an argument, which is a name and `=` on one line, with or without a space between them, `retry`, `each` or `as`. A line that begins with `for` is a step of its own, which is why the list of a call has a word of its own. The last `end` of a block may be left out. A comment begins with `#` and ends with its line. A line ends with a line feed, before which a carriage return may stand. Outside a text in quotes, a carriage return that no line feed follows is an error, whose fix is a line feed: an editor shows the end of a line there, and the language has none.
- **A comma after the last one.** Elements of a list, the names of an `only`, fields of a record, arguments and parameters may have a comma after the last of them where the closing bracket stands on a later line. On the same line it is `syntax`, with the `fix` that takes it away.

## Texts and patterns

- **A text in double quotes** reads `\"`, `\\`, `\n`, `\r`, `\t` and `\u{HEX}`, and nothing else.
- **A text in single quotes** is taken as it is. It reads no backslash, and cannot hold a single quote. One that is nothing but `\n`, `\r` and `\t`, as `'\n'` is, is a warning, `raw_escape`, with a hint that names the double quotes. A longer text is not warned of: a text of another language keeps its backslashes, and so does a path of Windows.
- **A text with values** is `f` with a text in double quotes directly after it. It reads the same escapes, and reads `{VALUE}` as the value written as text. `{{` and `}}` are the braces themselves. Between the braces a value is read as anywhere, a text in quotes of either kind included. A list, a record or `none` inside braces fails; `json.text` writes them.
- **A pattern** is `re` with a text directly after it. That text is taken as it is, in either kind of quotes, and a backslash in it keeps the character after it: `\"` does not end `re"…"`, nor `\'` a pattern in single quotes, and the pattern reads each as the quote. Nothing is lost by it, since no pattern ends with a single backslash.
- **A text over several lines.** A text in double or in single quotes, and a text with values, may go on over lines, and then holds the ends of those lines as they are written. A pattern ends on the line on which it begins. A text or a pattern that is not closed is `syntax`, at its first quote.
- **Bytes (`x"…"`)** are written in hexadecimal digits, two for each byte, in either case: `x"89 50 4e 47"`. White space may stand around the bytes, and not between the two digits of one: spaces, tabs and line ends, `\n` or `\r\n`. `x""` is no bytes, and so is one with nothing but white space between the quotes. Any other character between the quotes is `syntax`, and so is a byte of one digit. `cotl fmt` leaves what stands between the quotes as it is.
- **A word that touches a quote.** Only `f` and `x`, each before a double quote, and `re` stand directly before a quote. Any other word there is `syntax`. For a word of the grammar, as in `then"a"`, the finding carries the `fix` that puts a space between the two, since nothing else can be meant. Any other word may be the action of a step whose space is missing, or the beginning of a kind of text that another language has. So `b"hello"` and `r"\d+"` carry no `fix`, and the `hint` names what may have been meant: the space, and `utf8.encode("…")` or `x"…"` for `b"…"`, and single quotes or `re` for `r"…"`. `f'…'` and `x'…'` carry no `fix` either, and their `hint` names the double quotes. With this, a word that a later version reads before a quote, as it reads `f`, changes no file.

## Names and numbers

- **A name** is written with the letters `a` to `z`, small or capital, digits and `_`, and with no other letter: two names that look the same could otherwise be two, and this can be opened later with no file changed. A text and a comment hold any character.
- **A number** without a point is an `int`, of 64 bits with a sign; one with a point is a `num`, of 64 bits. It is written in tens, and a whole one also in sixteens, as `0xff`, in eights, as `0o755`, or in twos, as `0b1010`. A `_` may stand between two digits: `1_000_000`, `0xffff_ffff`. In each base the digits say the size of the number, and its sign stands before it: `0xffff_ffff_ffff_ffff` is past the range of an `int`, and is no other way to write `-1`. A whole number in tens with a 0 before it, as `0755`, is 755, and has the warning `leading_zero`, since a shell and C read it in eights. A duration is a number in tens with its unit directly after it.

## Reserved words

- **Words that are never names:** `and`, `or`, `not`, `in`, `if`, `then`, `else`, `for`, `where`, `let`, `as`, `when`, `gives`, `starts`, `ends`, `matches`, `true`, `false`, `none` and `retry`. After a dot, any word is a name: `event.as`.
- **Words that are read by their place.** Every other word of the grammar is a word of the language only where the grammar puts it, and a name elsewhere: an argument may be named `to`, `set` or `on`, and a fact `mode`. Four places need a rule. At the start of a step, `set`, `wait`, `while`, `return`, `stop`, `break`, `continue`, `fail` and `defer` are the language's, so an action with one of those names cannot be used in a step. A file may still give an action such a name: a key or a command line uses it, and a step of the same file that begins with the word is the language's, with the warning `step_word`. After the arguments of a call, `each` with a name and `in` after it is the language's, and a line that begins so goes on the call above it: nothing else begins so, since `in` is never a name. At the start of a value, `any`, `all`, `count` and `first` begin a search of a list when a word and `in` follow them. `match` is the language's where a name or a written value stands directly behind it, and a `{` behind that value. Where that value is `given`, `fails` or `keeps` and the brackets hold a record, those are the words of an `example`, and `match` is a name: `example match keeps {n: 1}` is an example of an action called `match`. Where `(`, `[`, `{`, `.` or an operator stands directly behind it, or a word that may go on after a value there, as `take`, it is a name. So a function, an action or a name of a file that is called `match` stays what it is. `fails` is a word of the language only after the first value of an `example` or after its `given` record, and a name everywhere else. `keeps` is one only where it may stand in an `example`.

## What is refused, and its fix

These forms of other languages are errors when the file is read. The message names the form that cotl has.

| As other languages have it | In cotl | Code | Mended by `--fix` |
|---|---|---|---|
| `&&`, `\|\|`, `!x` | `and`, `or`, `not x` | `syntax` | yes |
| `null`, `nil`, `None`, `undefined` | `none` | `no_fact` | yes |
| `True`, `False` | `true`, `false` | `no_fact` | yes |
| `def f(x)`, `function f(x)` | `fn f(x)` | `syntax` | yes |
| `{a = 1}` | `{a: 1}` | `syntax` | yes |
| `n += 1` | `set n += 1` | `syntax` | yes |
| `x = 1` | `let x = 1`, `set x = 1` | `syntax` | no |
| `c ? a : b` | `if c then a else b` | `syntax` | no |
| `xs.len()` | `len(xs)` | `no_function` | no |
| `length(xs)`, `str(x)`, `parseInt(t)`, `JSON.parse(t)` | `len(xs)`, `text(x)`, `int(t)`, `json.parse(t)` | `no_function` | yes |
| `t.startsWith("a")`, `contains(xs, x)` | `t starts "a"`, `x in xs` | `no_function` | no |
| `xs.map(x => x + 1)`, `xs.filter(x => x > 1)` | `[x + 1 for x in xs]`, `[x for x in xs where x > 1]` | `no_function` | no |
| `xs.push(x)` | `xs + [x]`, `set xs += [x]` | `no_function`, `no_action` | no |
| `"n: " + 1` | `f"n: {1}"` | `bad_kind` | no |
| `a & b`, `a << 2` | `bit.and(a, b)`, `bit.left(a, 2)` | `syntax` | no |
| `0X1F` | `0x1F` | `syntax` | yes |
| `wait 5` | `wait 5s` | `bad_kind` | no |
| `struct a { }`, `interface a { }` | `record a { }` | `syntax` | yes |
| `x: string`, `x: boolean`, `x: number` | `x: text`, `x: bool`, `x: num` | `syntax` | yes |
| `xs: int[]`, `xs: list[int]` | `xs: [int]` | `syntax` | yes |
| `x?: int`, `x: int?`, `x: int \| null` | `x: int = none` | `syntax` | yes |
| `try { }` | `else { }`, `defer { }` | `syntax` | no |
| `throw "x"`, `raise "x"` | `fail "x"` | `syntax` | no |
| `import "x"` | `use "x.cotl" as x` | `syntax` | no |
| `let r = proc.read ["ls"]` | `proc.read ["ls"] as r` | `no_fact` | no |
| `proc.run "ls -l"` | `proc.run ["ls", "-l"]` | `bad_arguments` | no |
| `["sh", "-c", f"rm {t}"]` | `["sh", "-c", "rm \"$1\"", "sh", t]` | `shell_placeholder` | no |

- **What is not of the language.** A reader must refuse a text that this grammar does not give, with `syntax`. Where the text holds a word or a mark that another language uses for something this one has, the finding must carry the `fix`: `&&` is `and`, `||` is `or`, `!` is `not`, `null` and `nil` are `none`, `elif` is `else if`, `True` and `False` are `true` and `false`, `def` and `function` are `fn`. For what other languages spread into a list or a record, `[0, ...xs]` and `{...r, b: 2}`, also with `..`, `*` and `**`, it carries a `hint` that names `[0] + xs` and `merge(r, {b: 2})`. A list that is built in round brackets, `(x for x in xs)`, or as an argument, `sum(x for x in xs)`, carries the `fix` that writes square ones. Not so as the argument of `any`, `all`, `count` or `first`: a search has no brackets, and the `hint` writes what is meant where the parts say it, `any x in xs where x > 0` for `any(x > 0 for x in xs)`. In a block after `else`, a name that is not there and is `error`, `err`, `e`, `ex` or `exception` carries a `hint` that names `failed`; where one of its fields follows, as in `error.message`, it carries the `fix` that writes `failed` instead. For `try`, `catch` and `finally` it carries a `hint` that names `else` after a step and `defer`. `NAME += VALUE` without `set` before it carries the `fix` that puts `set` there, and so does a name with places after it: `counts[k] += 1` is `set counts[k] += 1`. Another operator before `=` carries the `fix` that writes it out: `n -= 1` is `set n = n - 1`. A `retry` that stands after the `each` or the `as` of its call, and an `each` that stands after the `as`, carry the `fix` that puts them before. A `for` in the place of the `each` of a call carries the `fix` that writes `each`, also where it begins a line of its own and `concurrent`, `parallel` or `as` shows whose it is; a `for` with no block and none of those is read in two ways, as a loop whose `{` is missing and as the list of the call above, and the `hint` names both. An `if` where a `where` stands, in a list or a record that is built, in a search, in a `for` and in the `each` of a call, carries the `fix` that writes `where`. A key in square brackets with one value in them, `{[k]: v}`, carries the `fix` that writes round ones. So does a key that can only be a computed one and has no brackets: one of several words, `{p.id: v}`, an element, `{p[0]: v}`, what a function gives, `{lower(p): v}`, a text with values, `{f"a{k}": v}`, and in a record that is built the name that its `for` gives, `{k: v for k in xs}`. Any other key without round brackets is refused in a record that is built, since it would be the same name for each element. The `hint` then shows both things that may be meant, the brackets and a list of records: `{(name): v for x in xs}` and `[{name: v} for x in xs]`. A comparison that goes on with another, `0 <= x < 10`, carries the `fix` that writes both, `0 <= x and x < 10`, where both are of size and the middle is a name, a place of one or a number; any other is told of with a `hint`, since a middle that is computed would be computed twice. `??` beside `+`, `-`, `*`, `/` or `%` with no bracket between them is refused, and the `hint` has both ways of bracketing: `a + b ?? c` is read in two ways, and one of them loses `a` without a word. A `-` before a value is no such mark. A call with empty brackets, `name()`, carries the `fix` that takes them away. A value that stands after a call's first argument without a name carries the `fix` that puts its name before it, where the action tells which parameter it is: the next one of an action of the file, or the one that a pack's action still needs. A modifier of a rule that stands after its `when` carries the `fix` that puts it before: the grammar keeps one order. A comma with nothing after it, on the line of the bracket that closes a list, a record, the names of an `only`, the arguments of a function or the parameters of a head, is refused as well, and carries the `fix` that takes it away. A `return` with nothing behind it carries the `fix` that writes `return none`, which ends the action alone, and never `stop`, which ends the whole run. The name of a function where a function of the language takes `x => VALUE` carries the `fix` that writes the call, whether it is one of the language, of the file or of a file that is used: `by=len` is `by=x => len(x)`, and `by=lib.rank` is `by=x => lib.rank(x)`. In a declared record, a field that ends its line without a comma, or with `;`, carries the `fix` that writes the comma. `struct` and `interface` before a name and `{` carry the `fix` `record`. Of the types of other languages, `string`, `boolean`, `number` and `float` carry the `fix` `text`, `bool` and `num`. `TYPE[]`, `list[TYPE]` and `list<TYPE>` carry the `fix` `[TYPE]`; and `name?: TYPE`, `TYPE?`, `TYPE | none` and `TYPE | null` the `fix` that writes `= none` after the type, where no other value stands there. For `type NAME = {` the `hint` writes the head of the record. A backslash before the quotes of a text inside the braces of a text with values, as in `f"{join(xs, \", \")}"`, is an error at the first of them, with the `fix` that takes each such backslash of that text away. What follows is read on. Such a text may have an escaped quote of its own, as in `f"{"\""}"`.
- **A text in double quotes that holds the name of something in braces,** as `"{cwd}"`, is a warning, `plain_braces`, whose fix is the `f` before it.
