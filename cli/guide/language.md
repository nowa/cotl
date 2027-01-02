# cotl on one page

This page is the whole of the language. The names of facts, actions and events are not on it:
they come from the program that runs a file, the host. `cotl guide run` and `cotl guide serve`
are the pages of the two hosts of this tool, and `cotl describe place run` lists every name
of one.

`cotl check FILE` reads a file and says what is wrong in it, with the line, a code and often
the fix. A name that neither this page nor the host's has, and that the file does not give, is
an error there, before anything runs. `cotl check --fix FILE` puts the fixes of the errors
into the file and reads it again; the fix of a warning it leaves to the writer, since a file
with warnings alone runs, and the fix would change what it does. `cotl fmt FILE` writes a
file in the one layout of the language: how far each line stands in, and the spaces within
it. The lines stay as they were written, and so the file says what it said.

A block of these pages that is marked `cotl` is a whole file that `cotl check FILE` accepts,
with no option. After the mark, `file=NAME` is the name under which the page speaks of the
file. A block marked `text` shows forms, a command line, or what the tool prints.

A file holds actions, functions, named values, kept values, rules and examples, and may use
other files. Comments begin with `#`.

These words are never names: `and`, `or`, `not`, `in`, `if`, `then`, `else`, `for`, `where`,
`let`, `as`, `when`, `gives`, `starts`, `ends`, `matches`, `true`, `false`, `none`, `retry`.
Only a field may be called so: `event.as`, `{if: 1}`. A name is letters `a` to `z` and `A` to
`Z`, digits and `_`.

## Two sorts of thing

- A **value** is computed and changes nothing: `folder`, `len(xs) > 2`, `lower(name)`.
  A function, and a fact that takes arguments, is called with brackets: `f(a, b)`.
- A **step** does something through an action. An action is written as a command, without
  brackets and without commas: `file.copy from=a to=b`.

A value never uses an action, and a step never stands inside a value. So an action cannot be
called inside an argument, an `if` or a `let`: do the step, name what it gave with `as`, and
use that name.

## Values

```text
"a text, with \n \t \" \\ \u{1F600}"     'taken as it is: no backslash is read'
f"a text with {name} and {len(xs) + 1} inside"     # only a text with f before it reads { }; {{ is a brace
f'<a b="{name}"/>'                                 # the same, and no backslash is read
re"^git\s+push"                                    # a pattern, for matches and the functions re.*
re"key=\"\w+\""                                   # `\"` is a quote in it
x"89 50 4e 47"                                    # bytes, two hexadecimal digits for each
12   0.5   true   false   none   200ms   30s   10m   2h   1d
1_000_000   0xff   0o755   0b1010            # whole numbers; 0755 is 755, with a warning
[1, 2, 3]   {name: "a", "a key": 2, (computed_key): 3}   r.name   r["a key"]   xs[0]   xs[-1]
a + b   a - b   a * b   a / b   a % b      # + also joins two texts, two lists or bytes; / gives a num
a == b   a != b   a < b   a <= b   a > b   a >= b
a and b   a or b   not a                   # `a or b` is a when a holds, else b
x in xs   x not in xs    # an element of a list, a key of a record, a part of a text
t starts "ab"   t ends ".rs"   words starts ["git", "push"]
t matches "*.env"        # a pattern with stars: * is any run without /, ** any run, ? one character but /
t matches re"\bgh\s+pr"  # a pattern found anywhere in t
t matches gh              # the same, where the file has `let gh = re"\bgh\s+pr"`
a ?? b                   # b when a is none, or when the data has not got what a asks for
if c then a else b

any x in xs where cond      all x in xs where cond      count x in xs where cond
first x in xs where cond    # the first such x; it fails when there is none
[expr for x in xs where cond take n]    # a new list; `where cond` and `take n` may be left out
                                        # one `where` to a `for`: join two conditions with `and`
{(key): expr for x in xs where cond}    # a new record, with a field for each: the key always in ( )
flat([[[x, y] for y in b] for x in a])  # the pairs of two lists: there is one `for` in a list
```

- A value holds when it is not `none`, `false`, 0, an empty text, an empty list or an empty
  record.
- An `int` and a `num` are two kinds that compare by their size: `1 == 1.0`. A text is never
  equal to a number. `/` of two numbers always gives a `num`: write `int(a / b)` for a whole
  one. `%` has the sign of what it divides by.
- A time less a time is a duration. A time or a duration may be moved by a duration, and a
  duration multiplied or divided by a number.
- Bytes and a text are two kinds, and neither becomes the other by itself: `x"41" == "A"` is
  `false`, with the warning `never_equal`. `utf8.encode(t)` gives the bytes of a text and
  `utf8.decode(b)` the text of bytes. `b[0]` is an `int` from 0 to 255.
- A text in braces of an `f"…"`, `text(x)` and `join` write a value in one way: a whole `num`
  with its point, `3.0`, a duration as `90m`, a time as RFC 3339. A list, a record and `none`
  are not written so: `json.text(x)` writes them.
- What stands in those braces is written as anywhere else, the quotes of a text included:
  `f"{join(xs, ", ")}"`, with no backslash.
- Only `f` and `re` touch a quote: after any other word stands a space, as in `return "a"`.
  There is no `r"…"` and no `b"…"`: a text in single quotes is taken as it is.
- A pattern is RE2's, with the flags `(?i)`, `(?m)` and `(?s)`, and with `\pL`, a letter,
  `\pN`, a number, and `\pZ`, a space of any script, as its classes of Unicode. `\s`, `\d`
  and `\w` go by ASCII: `[\s\pZ]` takes U+3000 as well, as `split` and `trim` do. It is no
  value: it stands on the right of `matches` or as an argument of `re.find`, `re.all`,
  `re.places` and `re.replace`, written there or under the name that a `let` of the file gives it. It has no
  group that looks ahead or behind, as `(?!…)` and `(?<=…)`, and no `\1`: match more widely
  and test what was found with `where`, or take a part as a group.
- There is no method on a value: it is `split(t, ",")`, never `t.split(",")`.

```cotl
example 7 / 2 gives 3.5
example int(7 / 2) gives 3
example -1 % 5 gives 4
example "ab" + "c" gives "abc"
example [1] + [2] gives [1, 2]
example 90m + 30m gives 2h
example 2h / 30m gives 4.0
example "b" in "abc" gives true
example "k" in {k: 1} gives true
example [1, 2, 3][-1] gives 3
example "src/a.rs" matches "src/*.rs" gives true
example "src/x/a.rs" matches "src/*.rs" gives false
example "src/x/a.rs" matches "src/**" gives true
example "git push -f" matches re"\bpush\b" gives true
example "" or "none given" gives "none given"
example 0 and 5 gives 0
example 1 == 1.0 gives true
example "10" == 10 gives false
example f"{1 + 1} of {3.0}" gives "2 of 3.0"
example f"{1 < 2}" gives "true"
example [x * 2 for x in [1, 2, 3] where x != 2] gives [2, 6]
example {(x): len(x) for x in ["a", "bb"]} gives {a: 1, bb: 2}
example flat([[f"{x}{y}" for y in [1, 2]] for x in ["a", "b"]]) gives ["a1", "a2", "b1", "b2"]
example count x in [1, 2, 3] where x > 1 gives 2
example first x in [1, 2, 3] where x > 1 gives 2
example if 1 > 2 then "a" else "b" gives "b"
```

### Lines

A value goes on to the next line only where it is not complete: after an operator or a comma,
inside brackets of any kind, and where the next line begins with `+`, `*`, `/`, `%`, `??`,
`and`, `or` or a comparison. A line that begins with `-` or `not` is a new one. A name with
dots is written on one line: a line that ends with a dot is an error at the dot. A comma may
stand after the last element, field, argument or parameter where its bracket closes on a later
line, and nowhere else. The value of a function, and a value in round brackets, may begin with
names for its parts, each on its own line:

```cotl
fn total(rows) =
  let paid = [r for r in rows where r.paid]
  sum([r.amount for r in paid])

example total([{paid: true, amount: 2}, {paid: false, amount: 5}]) gives 2
```

A text of several lines is a text block, between three quotes. The blanks before its last quotes
are its margin, and each line loses them, so the block stands in as the code around it does:

```cotl
fn page(title: text, rows: list) = f"""
  <h1 class="top">{title}</h1>
    {join(rows, "\n")}
  """

example page("Crew", ["ana", "bo"]) gives "<h1 class=\"top\">Crew</h1>\n  ana\n  bo"
```

- The text begins on the line after the first quotes, and the last quotes stand on a line of their
  own. The rest of the value may follow them: `""" + "b"`.
- A value of several lines stands where its braces stand, as `{join(rows, "\n")}` does above. A
  value in braces is written on one line: give a long one a name with `let`.
- The value has no line end at its end. An empty line before the last quotes adds one.
- `"""` and `f"""` read escapes, and a `\` at the end of a line joins the next one to it. `'''` and
  `f'''` take every backslash as it is, and so does `f'…'`: `f'<a b="{c}"/>'`.
- A text between single or double quotes may go on over lines too, and holds their ends and their
  blanks as they are written.

### What fails, and `??`

A value that cannot be computed **fails**, with a code:

```text
not_there     a field, a place or an element that is not there; a part of none; none given to
              an operation or a function that takes none; a file that is not there
bad_input     a text that a function could not read: as a number, JSON, CSV, TOML or a time
wrong_kind    a kind of value that the operation or the function does not take
out_of_range  a division by 0; a number past its range; a base that is not from 2 to 36
refused       the host refused it
limit         a limit was reached
```

`a ?? b` gives `b` where `a` is `none`, and where `a` fails with `not_there` or `bad_input`:
the data has not got what was asked for. Every other failure is still a failure. So `??` is
for a field that may be missing and a text that may be no number, and it hides no mistake of
kind. Beside `+`, `-`, `*`, `/` or `%` it needs brackets: `(a ?? 0) + 1`, or `a ?? (b + 1)`.
Write it right behind what may be missing. `(first r in json.parse(t) where r.ok) ?? none` is
`none` for broken JSON as well: `let rows = json.parse(t)` on a line of its own tells of it.

`cotl check` follows the kinds of values through names, functions, loops, facts and what actions
give, and tells of a use that no kind of the value fits, before anything runs: `wait 5` for
`wait 5s`, `xs.length` for `len(xs)`, `for` over a text, `"n: " + 3` for `f"n: {3}"`. It is
`bad_kind`, or `bad_arguments` for an argument. A value that may fit is passed. An element that
a list has for certain is looked at too: `let cmd = ["head", 3]` before `proc.run cmd` is told.

The `when` of a rule that fails does not hold, and the host says so. An `if` and a `where`
are no such conditions: where their value fails, the step or the value fails with it. Write
`??` where the data may lack what is asked: `if (r.count ?? 0) > 2`.

```cotl
example {a: 1}.b ?? 0 gives 0
example {a: {b: none}}.a.b.c ?? "x" gives "x"
example int("x") ?? -1 gives -1
example (none ?? 2) + 1 gives 3
example json.parse("{") ?? {} gives {}
```

### A function given to a function

A function is no value: no name holds one. Where a function of the list below takes one, it is
written in its place as `NAME => VALUE`, the value for each thing that it is handed under that
name:

```cotl
example sort([{n: 2}, {n: 1}], by=x => x.n) gives [{n: 1}, {n: 2}]
example sort(["b", "a"], down=true) gives ["b", "a"]
example sort(sort([{n: "b", k: 1}, {n: "a", k: 1}], by="n"), by="k")[0].n gives "a"
example max([{n: 2}, {n: 5}], by="n") gives {n: 5}
example re.replace("v1 v2", re"\d+", m => text(int(m.text) + 1)) gives "v2 v3"
```

## Functions that are always there

```text
len(x)  kind(x)  bool(x)  text(x, base?, digits?, whole?)  int(x, base?)  num(x)
round(x, digits?)  floor(x)  ceil(x)  abs(x)
pow(x, power)            # x at a power, which may be a num
math.sqrt(x)  math.exp(x)  math.log(x, base?)    # each a num; `math.log(x)` is the natural one
math.sin(x)  math.cos(x)  math.atan2(y, x)       # angles in radians; `math.pi` is a value: deg * math.pi / 180
bit.and(x, with)  bit.or(x, with)  bit.xor(x, with)  bit.not(x)     # of the 64 bits of an int
bit.left(x, places)      # from 0 to 63; bits past the highest are gone
bit.right(x, places)     # the sign stays
lower(t)  upper(t)  trim(t)  strip_prefix(t, prefix)  strip_suffix(t, suffix)
split(t, sep?, max?)  lines(t)
join(list, sep?)         # `sep` is "" where it is left out; [] gives ""
replace(t, old, new, exactly?)     # exactly=1 changes the one place there is, and fails with
                                   # `bad_input` where there is none or more than one
find(x, what, from?)     # fails with not_there, places from the start of x
slice(x, from, to?)      # a part of a text, of bytes or of a list; a place past an end is that end,
                         # and one below 0 counts from the end
pad(t, width, left?)     # t with spaces behind it to so many characters, or before it
clamp(x, low, high)      # x, and `low` or `high` where it is past one of them
min(list, by?)  max(list, by?)  sum(list)  sort(list, by?, down?)  reverse(list)
unique(list, by?)  flat(list)
range(to)  range(from, to, step?)   # `to` is left out; a step may be below 0
random.numbers(count, bound, seed)  # ints from 0 up to bound; the same seed gives the same
random.order(list, seed)            # slice(random.order(xs, seed), 0, 3) picks three
keys(r)  values(r)       # in the order of the fields, which json.parse keeps
merge(r, with)           # a field of `with` wins
without(r, names)        # r without a field, or without each of a list of names
entries(r)               # a list of {key, value}, to go through a record
group(list, by)          # a list of {key, items}
                         # `by` is the name of a field, as "user.id", or x => VALUE
path.name(p)  path.stem(p)  path.ext(p)  path.parent(p)  path.join(p, after?)  path.normal(p)
path.ancestors(p)        # the folders above p, the nearest first
path.within(p, root)  path.relative(p, root)
shell.words(t)           # one command line as its words, with the quotes read
shell.calls(t)           # a command line as a list of {program, words, text, input}; it fails
                         # unless t is only plain calls joined by && || ; |, each `input` the
                         # text of <<'E' or <<< as the program gets it, or none
shell.seen(t)            # the same for the calls that are found in t, however t is built, with
                         # each `input` as it is written: to refuse, not to let through. It fails with
                         # `limit` alone. The lines of a here-document, and what `echo` and
                         # `printf` write, are calls only where a shell may run them
shell.flag(call, long, short?)     # whether an option of a call is given, as --force, or f in -rf
shell.option(call, long, short?)   # its value, as main in --base main or --base=main, or none
shell.options(call, long, short?)  # every value of an option that is given several times
shell.quote(t)           # t as one word for a shell: "it's" is 'it'\''s'
url.encode(t)            # t as one part of an address: "a b/c" is a%20b%2Fc
url.decode(t)            # and back; a `+` stays a `+`
utf8.encode(t)  utf8.decode(b, invalid?)    # a text as bytes, and back; invalid="replace"
                         # has U+FFFD for what is no UTF-8, which fails otherwise
hex.encode(b)  hex.decode(t)       # bytes as lower-case hexadecimal digits, and back
base64.encode(b, url?)  base64.decode(t, url?)      # url=true has - and _, and writes no =
gzip.decode(b, most?)  zlib.decode(b, most?)  zstd.decode(b, most?)    # what was compressed;
                         # above `most` bytes it is out_of_range; no function compresses
hash.sha256(b)  hash.hmac_sha256(b, key)    # 32 bytes, from bytes
hash.same(a, b)          # whether two signatures are the same; never compare them with ==
bytes.list(b)  bytes.of(list)      # bytes as a list of ints from 0 to 255, and back
bytes.part(b, from, count)         # just so many bytes, or bad_input; slice gives what there is
bytes.int(b, order, signed?)       # 1 to 8 bytes as an int; order is "big" or "little"
bytes.of_int(n, size, order, signed?)       # and back, as so many bytes
json.parse(t)  json.text(x, indent?)
csv.parse(t, sep?)       # the rows as records, with the names of the first row; all are texts
csv.rows(t, sep?)        # the rows as lists, the first row as every other
csv.text(list, columns?, sep?)     # from records or lists; `columns` picks and orders the fields
toml.parse(t)  toml.text(record)   # a record from TOML, and back, without its comments
re.find(t, pattern)      # {text, groups} of the first match; it fails when there is none,
                         # and `re.find(t, pattern) ?? none` gives `none`
re.all(t, pattern)       # a list of those
re.places(t, pattern)    # the same with from and to, the places that slice(t, m.from, m.to) takes
re.replace(t, pattern, new, exactly?)   # new is a text, or m => VALUE, with m as {text, groups}
time.parse(t)  time.text(time)      # a time from a text of RFC 3339, and back
```

- `sort` keeps the order of elements that are equal. So for two keys, sort by the lesser one
  first and by the greater one last.
- An argument marked `?` may be left out. Each may be given by its name but a first one that
  must be given, which stands first: `sort(xs, down=true)`, `replace(t, old="-", new="+")`.
- `kind(x)` is `"none"`, `"bool"`, `"int"`, `"num"`, `"text"`, `"duration"`, `"time"`, `"bytes"`,
  `"list"` or `"record"`.
- `text(x)` takes no `none`, no list and no record. `int` and `num` fail with `bad_input` on a
  text that is no number, and `int` cuts a `num` at its point.
- With a `base` from 2 to 36, `text` writes an `int` in the digits of that base and `int` reads
  a text of them: the digits and a sign, and nothing else, so `int("0xff", 16)` fails.
- `text(x, digits=2)` writes a number with so many digits after its point, rounded:
  `text(3.5, digits=2)` is `"3.50"`, where `round(3.5, 2)` is 3.5. `text(n, whole=2)` puts
  zeros before it: `"07"`. `pad` puts spaces: for a column of numbers,
  `pad(text(n), 6, left=true)`.
- `floor` and `ceil` give an `int`, as `round` does without `digits`. `pow` of two `int`s is an
  `int` where the power is not below 0. Everything else is a `num`, the nearest to the
  result. 1 / 3 is no exact `num`, so `pow(64, 1 / 3)` is 3.9999999999999996: `round` it where
  a whole number is meant.
- `split(t)` without `sep` splits at runs of white space. `lines("")` is `[]`. `max` is the
  most parts, and the last has the rest: `split(line, "=", max=2)` cuts at the first `=`.
- `len`, `slice`, `split`, `join`, `in`, `starts`, `ends` and `+` take bytes too, and then all
  that stands beside them is bytes: `split(b, x"0d0a")`, `join(parts, x"")`. `split` of bytes
  and `join` with bytes need their `sep`. To go through bytes there is `bytes.list(b)`.
- `json.text` fails on bytes, since JSON has none: give it `base64.encode(b)`.
- `min` and `max` fail on an empty list, and `first` when it finds nothing: both with
  `not_there`, which `??` takes. `sum([])` is 0.
- A time has the fields `year`, `month`, `day`, `hour`, `minute`, `second` and `weekday`, 1
  for Monday.
- `path.join` takes two paths, or a list of paths where there are more:
  `path.join([root, "profiles", name])`. A path that begins at `/` stands in place of those
  before it.
- `cotl describe function NAME` says more of one.

```cotl
example text(255, 16) gives "ff"
example text(2.5, digits=2) gives "2.50"
example text(7, whole=3) gives "007"
example pad("ab", 4) + "|" gives "ab  |"
example int("ff", 16) gives 255
example floor(-2.5) gives -3
example ceil(2.1) gives 3
example pow(2, 10) gives 1024
example pow(2, -1) gives 0.5
example pow(2, 0.5) gives 1.4142135623730951
example split("a,b", ",") gives ["a", "b"]
example join(["a", 1], "-") gives "a-1"
example slice([1, 2, 3], 1) gives [2, 3]
example slice("abcdef", 0, 2) gives "ab"
example range(3) gives [0, 1, 2]
example entries({a: 1}) gives [{key: "a", value: 1}]
example group([{k: "x", n: 1}, {k: "x", n: 2}], "k") gives [{key: "x", items: [{k: "x", n: 1}, {k: "x", n: 2}]}]
example path.join("a", "b.txt") gives "a/b.txt"
example path.join(["a", "b", "c.txt"]) gives "a/b/c.txt"
example path.stem("a/b.tar.gz") gives "b.tar"
example path.ext("a/b.tar.gz") gives "gz"
example shell.words("git commit -m 'a b'") gives ["git", "commit", "-m", "a b"]
example hex.encode(hash.sha256(utf8.encode("abc"))) starts "ba7816bf" gives true
example bytes.int(bytes.part(x"89 00 00 01 02", 1, 4), "big") gives 258
example split(x"61 00 62", x"00") gives [x"61", x"62"]
example json.text({a: [1, none]}) gives "{\"a\": [1, null]}"
example csv.parse("name,size\n\"a, b\",12\n") gives [{name: "a, b", size: "12"}]
example csv.text([{a: 1, b: none}], columns=["b", "a"]) gives "b,a\n,1\n"
example toml.parse("[tool]\nname = \"x\"").tool.name gives "x"
example re.find("v12", re"v(\d+)").groups gives ["12"]
example max([]) ?? 0 gives 0
```

## Steps

```text
ACTION [VALUE] [NAME=VALUE ...] [retry N [wait 2s]] [each NAME in LIST ...] [as NAME] [else { STEPS } | else pass]
let NAME = VALUE                    # a new name for a value, to the end of its block
set NAME = VALUE                    # a new value for a name that let, as or keep gave
set NAME += VALUE                   # set NAME = NAME + VALUE: a number added, a text or a list with more at its end
set NAME[KEY] = VALUE               # a new value at one place of a list or a record; also set NAME.FIELD = VALUE
if VALUE { } else if VALUE { } else { }
for NAME in VALUE [where VALUE] [take N] { }      # break ends the for, continue its turn
while VALUE { }                     # for as long as the value holds; break and continue as in a for
wait 10s
wait until VALUE up to 5m [else { STEPS } | else pass]   # fails with "timeout" at the limit
defer { STEPS }                     # put off until the block it stands in is left
return VALUE                        # ends the action as done, and gives the value
return none                         # the same with nothing to give: `return` alone is an error
stop                                # ends the whole run as done
fail "why"                          # ends the run as failed
```

- A block is the steps between `{` and `}`. A step ends at the end of its line, or at `;`.
- An action takes its arguments by name. The one argument that the host's page writes first,
  without `=`, may be written without its name, first: `out.print "done"`. An argument is a
  whole value: `out.print a + b` prints one text.
- A call may go on over lines that begin with one of its parts: an argument (`NAME=`),
  `retry`, `each` or `as`. An `else` may also begin a line.
- The parts of a call stand in one order: arguments, `retry`, `each`, `as`, `else`.
- `as NAME` names what the action gave, to the end of its block.
- `let` and `as` always give a new name. In a block inside, `let total = total + n` leaves the
  `total` outside as it was: `set total += n` changes it. For what an action gives, write
  `page n as next`, and then `set got = next`. `cotl check` warns of it with the code `shadowed`.
- `return none` ends the action that it stands in, and what used it goes on. `stop` ends the
  whole run, and so what used the action too.
- At the start of a step, `set`, `wait`, `while`, `return`, `stop`, `break`, `continue`, `fail`
  and `defer` are the language's words, so an action with such a name cannot be used in a step.
- `set` changes its name and nothing else: a value that was given to another name or to a call
  before stays as it was. A parameter is not set: give it a new name with `let`.
  `set seen[k] = v` adds the field `k` to a record that has none, and fails for a place of a
  list that is not there. `set seen[k] += 1` fails when `k` is not there. Only `+=` is written
  so: for another operator write `set n = n - 1`.
- `for` goes through a list that is there, which is computed once. With `take N` it ends after
  N turns. `while` is for work whose end no list gives: pages that are asked for until one
  comes empty. A number of tries is written with `retry`, and a wait for something with
  `wait until … up to`.
- **A for over lines.** A fact that the host's page marks as a stream gives its elements one at
  a time, as they come, and the whole is never held: `for line in file.lines(path) { }`. Such
  a fact stands only there, after the `in` of a `for` among steps: not in a value, not in a
  `fn`, not in a `defer`.

```cotl
action main(folder = ".") {
  let sizes = {}
  for name in file.list(folder) where name ends ".log" {
    let size = file.stat(path.join(folder, name)).size
    if size == 0 { continue }
    set sizes[name] = size
  }
  for entry in entries(sizes) {
    out.print f"{entry.key}: {entry.value} bytes"
  }
}
```

### A step that fails

- A step that fails ends the run, as failed, unless `else` follows it. Inside `else { }` the
  failure is the record `failed`, with `code`, `message`, `result`, what the action gave if it
  gave anything, and `final`, whether the same call would fail again. `else pass` goes on, and
  the name of `as` is then `none`. No `else` takes a failure with the code `limit`.
- `retry N` uses the action again when it fails, up to N more times, and `wait D` lets that
  time pass before each of them. Then `else` has its turn. N is any value that gives a whole
  number of 0 or more. A failure that is final is not tried again.
- `fail` takes a text, or a record with `code` and `message`: `fail failed` inside an `else`
  passes the failure on as it came.
- `defer { }` is written right after the step that it undoes. Its steps are done when the
  block is left, however it is left: at its end, by `break`, `continue`, `return`, `stop` or
  `fail`, or when a step fails. Of several, the last is done first. Inside it there is no
  `wait`, no `return`, no `stop` and no other `defer`.
- There is no `try` and no `catch`: `else` after the step, and `defer`.

```cotl
action main(tries: int = 2) {
  proc.read ["git", "status", "--porcelain"] as changes
  if changes != "" { fail "commit the changes first" }
  file.temp dir=true as scratch
  defer { out.print f"{scratch} goes with the run" }
  proc.run ["make", "build"] folder=script.dir
    retry tries wait 10s
    else {
      out.error f"the build failed: {failed.code}: {failed.message}"
      fail failed
    }
  proc.read ["git", "describe", "--tags"] as tag else pass
  out.print f"built {tag ?? "without a tag"}"
}
```

### A call for each element

`ACTION ARGUMENTS each X in LIST` uses the action once for each element, and the arguments may
read `X`. `where VALUE` and `take N` may follow the list, and then `concurrent N` or
`parallel N`: N uses go on at a time. Without either, they follow one another. `as NAME` names
the list of what the uses gave, in the order of the list. A `retry` before the `each` is of
each use. The `each` may begin a line of its own, after the call.

- `concurrent N` is for uses that wait: for a program, for the network. The uses are of the
  run and take turns at their steps.
- `parallel N` is for uses that compute. A use of an action of the file is then apart from the
  run: it has its arguments and nothing else of the run, and may be done on another core. Such
  an action reaches nothing that the host's page marks as of the run, as the standard input
  and a started program. Where it must, write `concurrent`.
- When a use fails, no further use begins, those that go on are awaited, and the step fails
  with the failure of the first element in the list that failed.
- A line that begins with `for` is a loop of its own, with a block. What has several steps for
  each element is an action of the file, used with `each`.

```cotl
action main(files: list) {
  proc.run ["gzip", "-k", f] each f in files where f ends ".log" parallel 4
  proc.read ["wc", "-l", f]
    each f in files concurrent 8
    as counts
  _report f each f in files
  out.print f"{len(counts)} files counted"
}

action _report(log) {
  out.print f"{log}: {file.stat(log).size} bytes"
}
```

## The other things a file may hold

```text
place serve lines NAME              # where the file is read, for a file that is no script: its first line
use "lib/git.cotl" as git           # another file of cotl: its functions as git.root(), its named values as
                                    # git.main, and its actions as git.tag "v2"
use "lib/log.cotl" as log only ["out.*"]             # the same, and what is taken reaches these alone
let NAME = VALUE                    # a named value of the file
fn NAME(a, b) = VALUE               # a function of yours: one value
fn NAME(a, b: int = 3) { STEPS }    # or steps that only compute, with return
keep NAME = VALUE                   # a value that the host keeps between runs; set NAME = ...
action NAME(a, b: int = 3, c: "x" | "y" = "x", d: bool = false) { STEPS }
record NAME { a: text, b: [int] = [] }               # the fields of a record that comes from outside
record NAME = A | B                 # one of these records, told apart by a written text in each
record NAME = [TYPE]                # a list that is read as a whole
example VALUE gives VALUE           # checked when the file is read
example VALUE given {folder: "/srv"} gives VALUE     # the same, with facts given
```

- `place` says where the file is read, and so which names it has. It is the first line of the
  file that is neither empty nor a comment, and has that line to itself. `place run` is a
  script, and a file without the line is read as one, so a script needs none. A file of rules
  says `place serve` with its source after it: `lines NAME`, or `pack "FILE"`, by a path from
  the folder of the file. `place "FILE"` names the file of a place. With the line, `cotl
  check FILE` and an editor read the file where its host does. A command line that says
  otherwise than the line is an error of the file, `not_here`: neither wins. Only the place
  that a line names as `run` or `serve` may be narrowed, by the file of `--place`.
- `use` stands at the head of the file, after `place` and before its other items. Its path is taken from the
  folder of the file, and may lead above it with `..`. A name of the other file that begins
  with `_` is not taken. The other file is read with its examples: an error in it, and an
  example of it that does not hold, is an error of the file that uses it.
  `cotl describe FILE` lists what a file gives, each name with its parameters and the
  comment above it, and runs nothing. With `--json` an action and a declared record have
  their JSON Schema as `schema`.
- `only ["file.read", "out.*"]` after a `use` holds what this file takes from the other: it
  reaches the facts and the actions of the list and no other, also through the files that the
  other uses. An element is a name, or a beginning with `*` after it, and `only []` allows
  none. What reaches more is `not_here` when the file is read, and the `hint` has the list
  that allows it: widen it if that is what you mean.
- A `fn` gives a value and changes nothing. After `=` it is one value. With a block it is the
  steps that only compute: `let`, `set` of its own names, `if`, `for`, `while`, `break`,
  `continue`, `return` and `fail`. It uses no action and waits for nothing. What does one of
  those is an action. A parameter of a `fn` without a type takes any value.
- An action of yours is used like the host's: its first parameter may be written without its
  name, the others by name, as `NAME 1 b=2`. An action whose name begins with `_` is the
  file's own: nothing outside the file can use it. The comment lines directly above an action
  are its description. It gives what `return` gives.
- The types of a parameter are `text` (for an action, when none is written), `int`, `num`,
  `duration`, `time`, `bytes`, `bool`, `list`, `words`, `record`, texts with `|` between them,
  `[TYPE]`, a list of that type, or a `record` that a file declares. Each
  takes its own kind alone, but `num` takes an `int` too: `5m` is no `num`, and a time is no
  `text`. `any` takes every value, in a `fn` and in an action whose name begins with `_`.
  `words` is a list whose elements are all texts, as a command is. One
  with `=` may be left out, and one whose value after `=` is `none` also takes `none`. Ask
  before such a one is used, `if tag != none { … }`, or give a value in its place,
  `tag ?? "latest"`: `cotl check` warns, `may_be_none`, where the first use does not take
  `none`. In `action main(limit = 5m)` the type is still `text`: write `limit: duration = 5m`.
- A comparison with a value that the other side never has is the warning `never_equal`, as
  `file.stat(p).kind == "folder"`: the finding names the values that there are, here `"file"`,
  `"dir"` and `"link"`.
- `keep` is for a host that keeps, and is an error elsewhere. Its value is written alone: it
  names no fact and nothing of the file.

```cotl
# The number of times that each word stands in a text.
fn counts(t) {
  let seen = {}
  for w in split(lower(t)) {
    set seen[w] = (seen[w] ?? 0) + 1
  }
  return seen
}
example counts("a b a") gives {a: 2, b: 1}
```

### Records that a file declares

Declare the fields of what comes from outside, and read it once, before it is used:

```cotl
record release {
  tag_name: text,
  draft: bool,
  body: text = none,
  assets: [asset] = [],
}
record asset { name: text, size: int }

fn size_of(r: release) = sum([a.size for a in r.assets])

example size_of({tag_name: "v1", draft: false, assets: [{name: "a", size: 3}]}) gives 3
example release(json.parse('{"tag_name": "v1", "draft": false, "id": 7}')) gives {tag_name: "v1", draft: false, body: none, assets: []}
example release(json.parse("[1, 2]")) ?? none gives none
```

- `release(x)` reads a value: it gives a record with the declared fields and no others, or
  fails with `bad_input`, and with `not_there` for `none`. It takes the record itself:
  `release({draft: true})`, and no `release(draft=true)`.
- A field that is left out or `none` has the value after `=`, also in the records inside. Without
  one the reading fails. A field that is not declared is dropped, so a service may add one.
- Nothing is converted: `"3"` is no `int`. JSON has no times: declare `at: text`, and use
  `time.parse(r.at)`.
- The name is a type too: `r: release` in a head reads the argument, so what is inside has
  every field. A file that has a `use` of this one writes `lib.release`.
- `cotl check` knows the fields then. One that is not declared is an error where it is read,
  `no_field`, also before a `??`. `??` behind a field that is always there is `never_none`.
- A record cannot contain itself, and has no methods. What it says of numbers is their kind:
  ask for a range with an `if` and `fail`.

Data that is a list as a whole is read by the type of its elements in brackets. What is no list
then fails with `bad_input` too, and a `??` takes it. `[review(r) for r in json.parse(out)]`
fails with `wrong_kind` there, which no `??` takes:

```cotl
record review { number: int, state: text }
record reviews = [review]

fn reviews_of(out) = reviews(json.parse(out))

example reviews_of('[{"number": 1, "state": "open", "id": 7}]') gives [{number: 1, state: "open"}]
example reviews_of('{"message": "Not Found"}') ?? none gives none
```

Where a value is one of several kinds, declare each, and name them behind a `=`:

```cotl
record added { kind: "added", path: text }
record removed { kind: "removed", path: text }
record renamed { kind: "renamed", from: text, to: text }
record change = added | removed | renamed

fn said(c: change) = match c {
  added => f"+ {c.path}"
  removed => f"- {c.path}"
  renamed => f"{c.from} -> {c.to}"
}

example said(json.parse('{"kind": "removed", "path": "a.txt"}')) gives "- a.txt"
example change(json.parse('{"kind": "copied"}')) fails {code: "bad_input"}
```

- A field that each has, whose type is a text written out, says which one it is. The value is
  read as that record. A text that none has fails, so a new kind is not taken for another.
- As the last one, `record other { kind: text }` takes every text that the others do not have.
- `match` takes the first part that fits. In a part the fields of its record can be read, and
  outside only those that all have, as `c.kind`. `added | removed => c.path` is one part for two.
- Among steps a part has a block, or `pass`: `match c { added { index.put c.path }; else pass }`.
- `cotl check` says `missing_case` where a kind has no part. Name the kinds, and leave `else`
  out: then a kind that is added later is told at every `match`.
- A part may have written values too: `match n { 0 => "none"; 1 | 2 => "few"; else => "many" }`.
  They are held against the value as with `==`. A `bool`, and a parameter or a field whose type
  is texts as `"open" | "closed"`, need no `else` where each value has its part. For a pattern
  or a range write `if`.
- A part names a record only where the value was read by the declaration: `match change(x) { … }`,
  or `let c = change(x)` before it.

### Examples

An example is checked when the file is read, and a file with one that does not hold is not
run. `example VALUE gives VALUE` computes both and compares them. After an action or a rule, an
example with a record gives what the run is given, each under its name: the arguments, the
facts, what an action gives, and `event` for a rule. Then it says what must follow: a list is
the host's actions that are used, in order, and any other value is what the run returns. An
action of the file is not in that list, and what it uses is. An element of the list is the name
of an action as a text, or a record with the name and the arguments that must be as written:
`{"proc.run": {folder: "/srv/app"}}`. An argument that it does not write is not compared, and
`none` stands for one that the call did not give. No action is used in an example, and no time
is waited. Where a parameter or a kept value is called `file`, what
`file.exists` gives is written whole: `"file.exists": true`.

For one call of a fact or an action, and not for all, write its arguments behind the name:
`{file.read("a.txt"): "red", file.read("b.txt"): "blue"}`, `{proc.read(["git", "status"]): ""}`.
They are written values, and one that is not written is not compared. The name alone is for
every other call. Without it, a call that fits none of them makes the example fail, which no
`??`, `else` or `retry` takes.

A time that an example reads and does not give, as `clock.now`, is the first moment of 1970, and
`cotl check` warns of it: `given {"clock.now": time.parse("2026-05-01T08:00:00Z")}` gives one.

A fact or an action fails where `fails` and a failure stand in the place of its value:
`{"proc.read": fails "no repository"}`, `{file.read("a.txt"): fails {code: "not_there"}}`. So an
`else`, a `retry` and what reads `failed` have examples too. Each try fails in the same way.

With `fails` in the place of `gives`, the value or the run must fail as is said. After it
stands what stands after `fail`: a text for `fail "TEXT"`, or a record, of which the fields
that are written are compared. For a failure of the language or of the host write the code
alone, `fails {code: "bad_input"}`: the message may change.

An example of a rule or an action may end with `keeps {NAME: VALUE}`, after `gives VALUE` or
`fails FAILURE` or by itself: the kept values of the file as they must be after the run, each
equal as a whole. Those that are not written are not compared.

```cotl
# A half that is whole.
fn half(n: int) {
  if n % 2 != 0 { fail "odd" }
  return int(n / 2)
}
example half(4) gives 2
example half(3) fails "odd"
example int("x") fails {code: "bad_input"}

# Says whether the folder is a crate.
action is_crate(folder) { return file.exists(path.join(folder, "Cargo.toml")) }
example {folder: "/srv/app", file: {exists: true}} gives true

# The notes of a folder, where it has some.
fn notes(folder) = file.read(path.join(folder, "NOTES")) ?? "none"
example notes("/srv") given {"file.read": fails {code: "not_there"}} gives "none"

# Builds what the folder holds.
action build(folder) {
  proc.read ["git", "rev-parse", "HEAD"] folder=folder as commit
  proc.run ["make", f"COMMIT={commit}"] folder=folder
}
example {folder: "/srv/app", proc: {read: "abc"}} gives ["proc.read", {"proc.run": {command: ["make", "COMMIT=abc"]}}]
```

## Rules

A rule says what sets it off, when it applies, and what follows. A host that has events lists
them on its page; what an event carries is read under the name `event`, and the name of the
event that came as `event_name`, for a rule on several. A file of rules says its place in its
first line.

```text
on EVENT ["ASKED FOR"] [, EVENT ...] [held 2m] [every 15m] [mode restart] [when VALUE] { STEPS }
on EVENT [when VALUE] => VALUE      # a rule that answers its event with one of the event's answers
```

- The modifiers stand before `when`, and `when` before the block or `=>`.
- A `when` that fails does not hold: a rule that reads a field which is not there is not set
  off.
- `held D` lets the rule wait until its `when` has held for that long, and `every D` does the
  steps again for as long as it holds. Both need a `when`, which is worked out again when a
  fact or a kept value that it reads changes. The event stays what it was: `held 5m when
  event.state == "open"` goes on after the door is closed. Read a fact, or keep the newest
  state in a rule of its own, as below.
- `mode` says what happens when the rule is set off while a run of it goes on: `single`
  (nothing), `restart` (that run is ended and a new one begins), `queue N` (the new
  run waits its turn, and N may wait), `parallel N` (N go on beside one another). Past N, the
  new event is dropped, and those that wait stay. So `queue 1` does the work once more for many
  events where the run reads anew how things stand; where the newest event itself is wanted,
  write `restart`. Without a `mode` a rule is `single`, and one for an event that takes an
  answer is `parallel 64`, so that each has its own.
- An event that takes an answer names its answers on the host's page. In a rule each is
  written as a function is, `deny("why")`. A rule answers with `=>` or with `return`; a run
  that ends without `return` has answered nothing.
- Several rules of one event are each set off, in the order of the names of their files and of
  their lines. A later one does not wait for the end of an earlier one: what must follow one
  another is one rule.

```cotl
place serve lines door

keep is_open = false
keep opened = 0

on door { set is_open = event.state == "open" }

on door held 5m when is_open {
  set opened += 1
  proc.run ["notify-send", f"the door is open: {opened} times now"]
}
example {is_open: true, opened: 2} gives ["proc.run"]
example {is_open: false} gives []
```

## Levels

A place of a host takes the language at a level. At level 3, which `cotl run` has, every form
of this page is there. Whether a place has events and whether it keeps is its own: `cotl run`
has neither, so a rule and a `keep` are errors there. At level 2, which `cotl serve` has
unless its place says 3, every run ends by its form: there is no `while`, and no
function or action that reaches itself, by any chain. A `for` over a stream ends with the
stream, and at the latest at the limit of units: there a `wait` does not begin the units anew
while a run goes through a stream. A host may also set limits on the work of a run and on the number of its calls, and other limits than the
defaults for the size of a text, of a list and of a file.

## Words of other languages

The checker refuses these, and its finding says what to write. The last is a warning, since
such a text may be meant as it stands:

```text
&&  ||  !            and  or  not
null  nil            none
True  False          true  false
elif                 else if
def  function        fn
n += 1               set n += 1
n -= 1               set n = n - 1
name()               name               # a fact or an action without arguments has no brackets
t.split(",")         split(t, ",")
length(xs)           len(xs)
str(x)               text(x)
parseInt(t)          int(t)
JSON.stringify(x)    json.text(x)
t.startsWith("a")    t starts "a"
xs.includes(x)       x in xs
xs.map(x => x + 1)   [x + 1 for x in xs]
xs.push(x)           xs + [x]           # among the steps: set xs += [x]
min(a, b)            min([a, b])
0 <= x < 10          0 <= x and x < 10
{[k]: v}             {(k): v}
[x for x in xs if c] [x for x in xs where c]
sum(x for x in xs)   sum([x for x in xs])
any(x > 0 for x in xs)   any x in xs where x > 0
[0, ...xs]           [0] + xs
{...r, b: 2}         merge(r, {b: 2})
error.message        failed.message     # in the block after `else`
try / catch          else { } after the step, and defer { }
b"hello"             utf8.encode("hello")
"{name}"             f"{name}"          # a text reads { } only with f before it
```
