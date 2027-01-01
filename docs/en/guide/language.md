---
title: "cotl on one page"
linkTitle: "cotl on one page"
weight: 10
description: "The complete cotl language reference on a single page, written for both engineers and coding agents—every example is checked by cotl check."
---

This page is the whole of the language. The names of facts, actions, and events are not on it: they come from the program that runs a file, the host. [`cotl run`](scripts.md) and [`cotl serve`](rules.md) are the two built-in hosts of the `cotl` tool, and `cotl describe place run` lists every name mounted at a place.

`cotl check FILE` reads a file and says what is wrong in it, with the line, a code, and often a mechanical fix. `cotl check --fix FILE` puts the fixes of errors into the file; `cotl fmt FILE` writes a file in the single canonical layout of the language.

A file holds actions, functions, named values, kept values, rules, and examples, and may import other files with `use`. Comments begin with `#`.

Reserved words (usable only as field names, as in `event.as` or `{if: 1}`):
`and`, `or`, `not`, `in`, `if`, `then`, `else`, `for`, `where`, `let`, `as`, `when`, `gives`, `starts`, `ends`, `matches`, `true`, `false`, `none`, `retry`.

## Two sorts of thing

- A **value** is computed and changes nothing: `folder`, `len(xs) > 2`, `lower(name)`. Functions and parameterized facts are called with parentheses: `f(a, b)`.
- A **step** acts through an action, written like a command without parentheses or commas: `file.copy from=a to=b`.

A value never uses an action, and a step never stands inside a value. Run the step first, bind its result with `as name`, and use `name` in subsequent values.

## Values

```text
"a text, with \n \t \" \\ \u{1F600}"     'raw text: no backslash escapes'
f"a text with {name} and {len(xs) + 1} inside"     # {{ and }} write literal braces
f'<a href="{link}">{title}</a>'                    # double quotes as they are, and no escapes
re"^git\s+push"                                    # RE2 pattern for matches and re.*
x"89 50 4e 47"                                     # bytes, two hexadecimal digits for each
12   0.5   true   false   none   200ms   30s   10m   2h   1d
1_000_000   0xff   0o755   0b1010          # whole numbers; 0755 is 755, with a warning
[1, 2, 3]   {name: "a", "a key": 2, (computed_key): 3}   r.name   r["a key"]   xs[0]   xs[-1]
a + b   a - b   a * b   a / b   a % b      # + also joins two texts, two lists or bytes; / gives a num
a == b   a != b   a < b   a <= b   a > b   a >= b
a and b   a or b   not a                   # `a or b` evaluates to a when a holds, else b
x in xs   x not in xs                      # list membership, record key, or substring
t starts "ab"   t ends ".rs"   words starts ["git", "push"]
t matches "*.env"                          # glob: * within a segment, ** across /, ? one char
t matches re"\bgh\s+pr"                    # regular expression match anywhere in t
a ?? b                                     # b when a is none or fails with not_there / bad_input
if c then a else b

any x in xs where cond      all x in xs where cond      count x in xs where cond
first x in xs where cond                   # fails with not_there when empty
[expr for x in xs where cond take n]
{(key): expr for x in xs where cond}        # a record, with a field for each
```

```cotl
example 7 / 2 gives 3.5
example int(7 / 2) gives 3
example -1 % 5 gives 4
example "ab" + "c" gives "abc"
example [1] + [2] gives [1, 2]
example 90m + 30m gives 2h
example 2h / 30m gives 4.0
example "src/a.rs" matches "src/*.rs" gives true
example "src/x/a.rs" matches "src/**" gives true
example "git push -f" matches re"\bpush\b" gives true
example "" or "none given" gives "none given"
example 1 == 1.0 gives true
example "10" == 10 gives false
example [x * 2 for x in [1, 2, 3] where x != 2] gives [2, 6]
example count x in [1, 2, 3] where x > 1 gives 2
example {(x): len(x) for x in ["a", "bb"]} gives {a: 1, bb: 2}
```

### Texts of several lines

A text block stands between three quotes. The white space before its last quotes is its margin, which is taken away from each line, so the text stands where the code around it stands and holds none of its indentation. In a block with values, a value of several lines goes to where its braces stand:

```cotl
# A page with an entry for each name.
fn page(title: text, names: list) =
  let rows = [f'<li class="name">{name}</li>' for name in names]
  f"""
  <h1>{title}</h1>
  <ul>
    {join(rows, "\n")}
  </ul>
  """

example page("Crew", ["ana", "bo"]) gives """
  <h1>Crew</h1>
  <ul>
    <li class="name">ana</li>
    <li class="name">bo</li>
  </ul>
  """
```

- The value does not end with a line end. An empty line before the last quotes adds one.
- `"""` and `f"""` read the escapes of double quotes, and a `\` at the end of a line takes the line end away. `'''` and `f'''` take each backslash as it is.
- `f'…'` is for a text of one line that is full of double quotes, as the entries above are.
- `cotl fmt` moves the margin with the code, and the value stays. [Syntax](../reference/syntax.md) has all the rules.

### Failure codes and `??`

```text
not_there     missing field, index, element, or file; none passed where a value is required
bad_input     invalid number, malformed JSON, CSV or TOML, or invalid RFC 3339 timestamp
wrong_kind    incompatible runtime value kind
out_of_range  division by zero or integer overflow
refused       refused by the host
limit         evaluation unit, call, or size limit exceeded
```

`a ?? b` evaluates to `b` when `a` is `none` or fails with `not_there` or `bad_input`, and propagates every other error (`wrong_kind`, `out_of_range`, `limit`).

```cotl
example {a: 1}.b ?? 0 gives 0
example int("x") ?? -1 gives -1
example (none ?? 2) + 1 gives 3
example json.parse("{") ?? {} gives {}
```

### Inline lambdas for built-in higher-order functions

Functions are not first-class values, so call graphs stay static. Built-in collection and regex functions accept inline `x => VALUE` projections directly at the call site:

```cotl
example sort([{n: 2}, {n: 1}], by=x => x.n) gives [{n: 1}, {n: 2}]
example re.replace("v1 v2", re"\d+", m => text(int(m.text) + 1)) gives "v2 v3"
```

### Bytes

What is no UTF-8 is a value of the kind `bytes`, and neither it nor a `text` becomes the other by itself: `utf8.decode`, `hex.encode` and `base64.encode` lead from one to the other. [Work with bytes](bytes.md) has signatures, pictures and binary formats.

## Built-in functions

```text
len(x)  kind(x)  bool(x)  text(x, base?, digits?, whole?)  int(x, base?)  num(x)
round(x, digits?)  floor(x)  ceil(x)  abs(x)  pow(x, power)  math.sqrt(x)  math.exp(x)  math.log(x, base?)
math.sin(x)  math.cos(x)  math.atan2(y, x)
bit.and(x, with)  bit.or(x, with)  bit.xor(x, with)  bit.not(x)  bit.left(x, places)  bit.right(x, places)
lower(t)  upper(t)  trim(t)  strip_prefix(t, prefix)  strip_suffix(t, suffix)
split(t, sep?, max?)  join(list, sep?)  lines(t)  replace(t, old, new, exactly?)
find(x, what, from?)
pad(t, width, left?)
slice(x, from, to?)
min(list, by?)  max(list, by?)  clamp(x, low, high)  sum(list)  sort(list, by?, down?)  reverse(list)
unique(list, by?)  flat(list)  range(to)  range(from, to, step?)
random.numbers(count, bound, seed)  random.order(list, seed)
keys(r)  values(r)  merge(r, with)  without(r, names)  entries(r)  group(list, by)
path.name(p)  path.stem(p)  path.ext(p)  path.parent(p)  path.join(p, after?)  path.normal(p)
path.ancestors(p)  path.within(p, root)  path.relative(p, root)
shell.words(t)  shell.calls(t)  shell.seen(t)  shell.flag(c, long, short?)  shell.option(c, long, short?)  shell.options(c, long, short?)
shell.quote(t)
url.encode(t)  url.decode(t)
json.parse(t)  json.text(x, indent?)
csv.parse(t, sep?)  csv.rows(t, sep?)  csv.text(list, columns?, sep?)
toml.parse(t)  toml.text(record)
re.find(t, pattern)  re.all(t, pattern)  re.places(t, pattern)  re.replace(t, pattern, new, exactly?)
utf8.encode(t)  utf8.decode(b, invalid?)  hex.encode(b)  hex.decode(t)  base64.encode(b, url?)  base64.decode(t, url?)
gzip.decode(b, most?)  zlib.decode(b, most?)  zstd.decode(b, most?)
hash.sha256(b)  hash.hmac_sha256(b, key)  hash.same(a, b)
bytes.list(b)  bytes.of(list)  bytes.part(b, from, count)
bytes.int(b, order, signed?)  bytes.of_int(n, size, order, signed?)
time.parse(t)  time.text(time)
```

A parameter marked `?` may be left out. Every parameter may be given by its name, except a first one that must be given: `sort(xs, down=true)`, `replace(t, old="-", new="+")`.

```cotl
example entries({a: 1}) gives [{key: "a", value: 1}]
example path.join(["a", "b", "c.txt"]) gives "a/b/c.txt"
example path.stem("a/b.tar.gz") gives "b.tar"
example path.ext("a/b.tar.gz") gives "gz"
example csv.parse("name,size\n\"a, b\",12\n") gives [{name: "a, b", size: "12"}]
example toml.parse("[tool]\nname = \"x\"").tool.name gives "x"
example text(2.5, digits=2) gives "2.50"
example text(7, whole=3) gives "007"
example text(255, 16) gives "ff"
example pad("ab", 4) + "|" gives "ab  |"
example floor(-2.5) gives -3
example pow(2, 10) gives 1024
example round(pow(64, 1 / 3), 9) gives 4
example math.log(1000, 10) gives 3
example url.encode("a b/c") gives "a%20b%2Fc"
example bit.and(0o755, 0o111) != 0 gives true
example shell.words("git commit -m 'a b'") gives ["git", "commit", "-m", "a b"]
example re.find("v12", re"v(\d+)").groups gives ["12"]
example split(x"61 00 62", x"00") gives [x"61", x"62"]
example bytes.int(x"0102", order="big") gives 258
example hex.encode(utf8.encode("é")) gives "c3a9"
```

## Steps, retries, cleanup, and batching

```text
ACTION [VALUE] [NAME=VALUE ...] [retry N [wait 2s]] [each NAME in LIST ...] [as NAME] [else { STEPS } | else pass]
let NAME = VALUE
set NAME = VALUE   |   set NAME += VALUE   |   set NAME[KEY] = VALUE   |   set NAME.FIELD = VALUE
if VALUE { } else if VALUE { } else { }
for NAME in VALUE [where VALUE] [take N] { }
while VALUE { }                             # Level 3 only
wait 10s
wait until VALUE up to 5m [else { STEPS } | else pass]
defer { STEPS }                             # LIFO cleanup when leaving the enclosing block
return VALUE   |   stop   |   fail "why"
```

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

Batching across elements supports `concurrent N` (cooperative I/O turns inside one run) and `parallel N` (isolated runs across CPU cores). [Concurrency and several cores](concurrency.md) says when to use which:

```cotl
action main(files: list) {
  proc.run ["gzip", "-k", f] each f in files where f ends ".log" parallel 4
  proc.read ["wc", "-l", f] each f in files concurrent 8 as counts
  out.print f"{len(counts)} files counted"
}
```

## File items, examples, and rules

```text
place serve lines NAME
use "lib/git.cotl" as git
use "lib/report.cotl" as report only ["file.read", "out.*"]
let NAME = VALUE
fn NAME(a, b) = VALUE   |   fn NAME(a, b: int = 3) { STEPS }
keep NAME = VALUE
action NAME(a, b: int = 3, c: "x" | "y" = "x", d: bool = false) { STEPS }
record NAME { FIELD: TYPE, FIELD: TYPE = VALUE }   |   record NAME = RECORD | RECORD   |   record NAME = [TYPE]
example VALUE gives VALUE   |   example VALUE given {folder: "/srv"} gives VALUE
on EVENT ["ASKED"] [held 2m] [every 15m] [mode queue 20] [when VALUE] { STEPS }
on EVENT [when VALUE] => VALUE
```

`only` after a `use` holds the other file to the facts and the actions of the list. When what you take from it reaches another, `cotl check` says which, and where it stands: [Files](../reference/files.md#only).

A parameter may have a type after its name: `text`, `int`, `num`, `duration`, `time`, `bytes`, `bool`, `list`, `words` (a list of texts, as a command is), `record`, `[int]` (a list of ints, and so for each type), a `record` that a file declares, or the texts that it takes, as `"x" | "y"`. A function and an action whose name begins with `_` may take `any`, which is every value. `cotl check` follows the kinds of values through names, functions, loops, facts, and results, and reports a use that cannot work, such as `wait 5` for `wait 5s`, before anything runs.

```cotl
# Counts word frequencies in pure computation.
fn counts(t) {
  let seen = {}
  for w in split(lower(t)) {
    set seen[w] = (seen[w] ?? 0) + 1
  }
  return seen
}
example counts("a b a") gives {a: 2, b: 1}
```

What comes from outside, such as the answer of a service, has fields that nobody has looked at yet. A `record` declares them, and its name reads a value by them, before anything is done with it:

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

A field that is left out has the value after `=`, one that is not declared is dropped, and what does not fit fails with `bad_input`. `cotl check` knows the fields then, so `r.tagname` is an error before anything runs, also where a `??` stands behind it ([Checks before a run](../reference/types.md)). How a declaration is written and read: [Records that a file declares](../reference/records.md). Where such a value is one of several kinds, `record change = added | removed` reads it as the one that its text `kind` names, and `match c { added => c.path; removed => none }` has a part for each: `cotl check` says which one is missing ([One of several records](../reference/records.md#one-of-several-records)).

Where the data is a list as a whole, as the answers of many services are, name the type of its elements in brackets ([A list that is read as a whole](../reference/records.md#a-list-that-is-read-as-a-whole)):

```cotl
record review { number: int, state: text }
record reviews = [review]

fn reviews_of(out) = reviews(json.parse(out))

example reviews_of('[{"number": 1, "state": "open", "id": 7}]') gives [{number: 1, state: "open"}]
example reviews_of('{"message": "Not Found"}') ?? none gives none
```

A service that fails often gives a record that says why, and no list. Read in this way, data that is no list and an element that does not fit both fail with `bad_input`, which says where, and a `??` behind it takes either. `[review(r) for r in json.parse(out)]` is another matter: where it has no list to go through it fails with `wrong_kind`, which no `??` takes.

Action and rule examples verify control-flow traces without executing external commands:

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

With `fails` in place of `gives`, an example names the failure that must come:

```cotl
fn half(n: int) {
  if n % 2 != 0 { fail "odd" }
  return int(n / 2)
}
example half(3) fails "odd"
example int("x") fails {code: "bad_input"}
```

## Mechanical fixes for habits from other languages

`cotl check --fix` automatically repairs foreign syntax habits:

```text
&&  ||  !            ->  and  or  not
null  nil            ->  none
True  False          ->  true  false
elif                 ->  else if
def  function        ->  fn
n += 1               ->  set n += 1
length(xs)           ->  len(xs)
str(x)               ->  text(x)
parseInt(t, 16)      ->  int(t, 16)
JSON.stringify(x)    ->  json.text(x)
[x for x in xs if c] ->  [x for x in xs where c]
sum(x for x in xs)   ->  sum([x for x in xs])
error.message        ->  failed.message   (in the block after `else`)
```

For these it writes what is meant into the hint, and leaves the change to you:

```text
t.split(",")         ->  split(t, ",")
t.startsWith("a")    ->  t starts "a"
xs.includes(x)       ->  x in xs
xs.map(x => x + 1)   ->  [x + 1 for x in xs]
xs.push(x)           ->  xs + [x]   (among the steps: set xs += [x])
min(a, b)            ->  min([a, b])
"{name}"             ->  f"{name}"   (a warning)
```
