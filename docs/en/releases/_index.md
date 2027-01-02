---
title: "Releases"
linkTitle: "Releases"
weight: 50
description: "What changed in cotl, version by version."
---

Every version is a commit of the [repository](https://github.com/nowa/cotl), and `cotl version` prints the one that you have. What stays the same from version to version, and what may still change, is on the page [Compatibility](compatibility.md).

## 0.2.9-alpha.2

3 January 2027.

### New in the tool

- **`--place FILE` on the command line may raise the limits** of `cotl run` and `cotl serve` ([From the command line](../reference/limits.md#from-the-command-line)): how long a text and a list may be, how long a file, how deep calls go, and how much is kept. Until now it could only lower them, and who had larger data had to build a host of their own. `cotl describe place run --json | head -1` writes a place to begin with. The first line of a script or of a file of rules, `place "FILE"`, still raises none, and the message says now who does.

## 0.2.8

3 January 2027.

Rules answer requests of HTTP. Scripts and rules written for 0.2.7 need no change, and neither do hosts in Rust or in C, nor sources.

### New in the tool

- **`cotl-http-server`** ([Serve HTTP](../guide/http.md), [reference](../reference/http-server.md)) comes with cotl, in the same archive. `cotl serve` starts it, and each request is an event for the rules: `on http_server.request "GET /users/{id}" => respond(200, json={id: event.params.id})`. `cotl check` looks at such a rule before the service starts, and `cotl try` says what it would answer. The program has no TLS and stands behind a reverse proxy.
- **A source that writes bytes as they are hears how long a line may be** ([The protocol](../reference/serve.md#the-protocol)), and so does the program of a pack.

### New in the hosts

- **In Rust,** `cotl-http` reads the requests of a client and writes the head of an answer.

### Mended

- **A file may end with a carriage return on the line where a text block begins** ([Texts of several lines](../guide/language.md#texts-of-several-lines)). Such a file ended the program of the host, in the versions since 0.2.3.

The entries of the versions below have each change in full.

## 0.2.8-alpha.4

3 January 2027.

### Mended

- **A file may end with a carriage return on the line where a text block begins.** `let a = """` with that character behind it, as the last one of the file, ended the program of the host, and a file could do that to any host since 0.2.3. It is told of now as anything else that stands behind the first quotes ([Texts of several lines](../guide/language.md#texts-of-several-lines)).

## 0.2.8-alpha.2

2 January 2027.

### New in the tool

- **Rules answer requests of HTTP** ([Serve HTTP](../guide/http.md), [reference](../reference/http-server.md)). `cotl-http-server` comes with cotl, in the same archive: `cotl serve hooks.cotl -- cotl-http-server 127.0.0.1:8080` takes requests of HTTP/1.1 and hands each to the rules as an event of the pack `http_server`. Until now such a service began with a listener that you had to write. A rule names the requests that it takes, as `on http_server.request "GET /users/{id}"`, and `cotl check` looks at it before the service starts. Where two rules could take the same request and nothing says which does, the program ends at its start and shows that request.
- **The host still listens on no port.** The program stands behind a reverse proxy, which has TLS. Whatever a connection may send or take has a bound.

### New in the hosts

- **In Rust,** `cotl_http::server` reads the requests of a client as their bytes come, and writes the head of an answer.

## 0.2.8-alpha.1

2 January 2027.

### New in the tool

- **A source that writes bytes as they are hears how long a line may be** ([The protocol](../reference/serve.md#the-protocol)): `"limits": {"text": 67108864}` in `watches`. A longer line ends such a source, since nobody knows what follows it, and until now a source had to know by itself what a `--place` had changed. So does the program of a pack in `cotl run`.

## 0.2.7

3 January 2027.

A script and a rule ask over the network without another program. Scripts written for 0.2.6 need no change, and neither do hosts in Rust or in C, nor sources.

### New in the language

- **A place says which hosts may be reached** ([Places](../reference/packs.md#places)), as `"hosts": ["api.example.com", "*.example.org"]`. `cotl check` holds each address that is written to the list, and the run each one that is computed, before the action begins.

### New in the tool

- **The pack `http`** ([The pack http](../reference/standard-packs.md#the-pack-http)): `http.get`, `http.bytes`, `http.send` and `http.save`, for HTTP and HTTPS, in `cotl run` and in `cotl serve`. The host sends the requests itself: no key stands among the arguments of a program, a connection is used again, and a failure has a code. A pack of your own with that name goes before it.
- **The warning `bad_uri`** tells of a written address that lacks its `https://`.

### New in the hosts

- **In Rust,** `Place::reaches` holds an address to the hosts of a place ([Embedding](../design/embedding.md)), and the crate `cotl-http` reads and writes HTTP/1.1 as bytes.

### Changed

- **`cargo install cotl` needs a C compiler,** for the library of `https`. `--no-default-features` builds the tool without `https` and without that library.
- **A script starts about 9 microseconds later,** since the program is larger. One that asks for nothing over the network reads no certificates and sets no memory aside for them.

The entries of the versions below have each change in full.

## 0.2.7-alpha.3

2 January 2027.

### New in the hosts

- **The pack `http`** ([The pack http](../reference/standard-packs.md#the-pack-http)). `http.get`, `http.bytes`, `http.send` and `http.save` are there in `cotl run` and in `cotl serve`. The host sends the requests itself, and a place bounds them with `hosts`. A pack of your own that is named `http`, or that has one of these names, goes before it, so a file that used yours runs as before.

### Changed

- **The tool has crates from outside for `https`:** `rustls` and `ring`. So `cargo install cotl` needs a C compiler. `--no-default-features` builds the tool without `https`, and without either.
- **A script starts later by about 9 microseconds** on the machine on which it was measured: the system has more addresses to fill in as it loads the larger program. A script that asks for nothing over the network reads no certificates and takes no more memory.

## 0.2.7-alpha.2

2 January 2027.

### New in the hosts

- **In Rust,** the crate `cotl-http` writes the head of a request of HTTP/1.1 and reads an answer as its bytes come. The pack for the network is built on it.

## 0.2.7-alpha.1

2 January 2027.

### New in the language

- **A place may say which hosts may be reached** ([Places](../reference/packs.md#places)), as `"hosts": ["api.example.com", "*.example.org", "127.0.0.1:*"]`. A pack says with `"format": "uri"` which of its parameters are addresses, and each of these is held to the list: as the file is read where the host is known by then, and in the run otherwise, before the action begins.
- **The warning `bad_uri`.** At a place without `hosts`, `cotl check` tells of a written address that lacks its `https://`.

### New in the hosts

- **In Rust,** `Place::reaches` holds an address to the same rule, for a host that follows a redirect ([Embedding](../design/embedding.md)).

## 0.2.6

2 January 2027.

`cotl serve` uses several cores, a source can send bytes and streams, and compressed data is read without another program. Scripts written for 0.2.5 need no change, and neither do hosts in Rust or in C, nor sources.

### New in the language

- **`gzip.decode`, `zlib.decode` and `zstd.decode`** read what was compressed, as a log that was put away or the body of a request ([Functions](../reference/functions.md)). The result stays within the limits of the place, and `most` says how much a file takes.
- **A `for` over a stream at level 2** ([Steps](../reference/steps.md)). A rule of `cotl serve` can go through the lines of a file, or through what a program writes while it runs, one after the other.

### New in the tool

- **A source can write bytes as they are** ([The protocol](../reference/serve.md#the-protocol)), behind the line of the message and with no base64. So can the program of a pack in `cotl run`. A source says so in its `hello`; one that does not works as before.
- **A source can give a stream** ([The protocol](../reference/serve.md#the-protocol)). A large result comes one element after the other, and the slower side sets the pace.
- **`proc.wait_pid`** waits for the end of a program that the run did not start, by its number ([The pack proc](../reference/standard-packs.md#the-pack-proc)).

### New in the hosts

- **`cotl serve` does the uses of a call with `parallel` on several cores** ([The place](../reference/serve.md#the-place)), and goes on with other events meanwhile. A run and its uses have one amount together, as they had in turns.
- **In Rust,** `Run::apart_within_limits` and `Setup::apart` do the same for a program that has cotl inside ([Embedding](../design/embedding.md#rules)).

### Changed

- **What the uses of a call with `parallel` are given, and what they give,** counts at a place with limits as what a host hands a run does.
- **`base64.encode` and `base64.decode` take less time.** What they give stays as it was.

### Mended

- **A key that looks like a failure** ([Examples](../reference/files.md#examples)), as `"fails note"`, is a key as any other again in what an example is given. In 0.2.4 and 0.2.5 such an example could be told as wrong.
- **A call that outlasts its host** is never done at once, where a host in Rust has both `RuleFacts::act` and `RuleFacts::outlasts`.
- **C:** a field that says nothing is left out of what `cotl_rules_next` gives, as `cotl.h` says. That was not so for the `gives` of a run that gave nothing.
- **Several bars in a part of a `match`,** as `1 ||| 2`: the fix that `cotl check` and the editor offer puts one `|` in their place.

The entries of the versions below have each change in full.

## 0.2.6-alpha.8

2 January 2027.

### Mended

- **A key that looks like a failure** ([Examples](../reference/files.md#examples)). In what an example is given, a text such as `"fails note"` is a key as any other again, as up to 0.2.3. In 0.2.4 and 0.2.5 it was taken for the failure of `note`, so that an example which had held could be told as wrong. `--assume 'fails NAME=VALUE'` is refused, and a failure is given as `--assume 'NAME=fails VALUE'`.
- **A call that outlasts its host** is never done at once, where a host in Rust has both `RuleFacts::act` and `RuleFacts::outlasts`. The second is asked first. Before, the call could be done without the state that holds its run.
- **What a rule gives to a program in C.** As `cotl.h` says, a field that says nothing is not there: `gives` is left out of an `ended` where the run gave nothing, and was `none` there.
- **Several bars in a part of a `match`,** as `1 ||| 2`, are told as one mistake, and its fix puts one `|` in their place. Before, the fix of `cotl check` and of the editor left `||` where three or more stood together.

## 0.2.6-alpha.7

2 January 2027.

### New in the tool

- **A source can give streams** ([The protocol](../reference/serve.md#the-protocol)). A fact of its pack with `"stream": true` stands after the `in` of a `for` in a rule, and the host asks the source for one element after the other, so that neither holds more than it needs. `cotl run` does the same with the program of a pack ([Packs from a program](../reference/run.md#packs-from-a-program)). The other facts of such a pack are not there, as before.

## 0.2.6-alpha.6

2 January 2027.

### New in the language

- **A `for` over a stream at level 2** ([The language: steps](../reference/steps.md)). A rule of `cotl serve` can go through the lines of a file, and through those of a program that it started. While a run goes through a stream, no wait begins its units anew, so that it ends at its limit at the latest. At level 3 all is as it was. A host that gives a run no streams takes them out of its place with `only`, as before.

## 0.2.6-alpha.5

2 January 2027.

### New in the tool

- **A source can write bytes as they are** ([The protocol](../reference/serve.md#the-protocol)). It says `"bytes": true` in its `hello`, and the bytes of an event or of what a call gives follow the line with no base64. The host writes its bytes to such a source in the same way. So does `cotl run` with the program of a pack. A source that does not say it reads and writes what it did.

## 0.2.6-alpha.4

2 January 2027.

### New in the tool

- **`proc.wait_pid`** waits for the end of a process by its number, for a program that the run did not start ([The pack proc](../reference/standard-packs.md#the-pack-proc)). It sends no signal. Past `within` it fails with `late` and the process runs on, so `within=0s` asks whether it still runs.
- **A hint for a program and its number.** Where `proc.wait` is given a number, or `proc.wait_pid` a started program, `cotl check` names the other action.

## 0.2.6-alpha.3

2 January 2027.

### New in the language

- **`gzip.decode`, `zlib.decode` and `zstd.decode`** read what was compressed, as a log that was put away, the body of a request or the inside of a PNG ([Functions](../reference/functions.md)). The result stays within the limits of the place, and `most` says how much a file takes. No other program is needed for it, so a host without child processes has them too. No function compresses.

## 0.2.6-alpha.2

2 January 2027.

### Changed

- **`base64.encode` and `base64.decode` take less time.** They take four digits of the text at once, by tables. What they give and what they refuse stays as it was. An event of a source, a call of it and a run that is put away have their bytes in base64, and are read and written quicker too.

## 0.2.6-alpha.1

2 January 2027.

### New in the hosts

- **`cotl serve` does the uses of a call with `parallel` on other cores** ([The place](../reference/serve.md#the-place)), and goes on with other events meanwhile. Until now they took turns in the run, since the place limits what a run may count. A run and its uses now have that one amount together. So they count what they count in turns, and pass a limit where those do ([Steps](../reference/steps.md)).
- **In Rust** `Run::apart_within_limits` and `Setup::apart` do the same for a program that carries cotl ([Embedding](../design/embedding.md#rules)). Without them nothing changes.

### Changed

- What the uses of a call with `parallel` are given, and what they give, counts at a place with limits as what a host hands a run does, also where they take turns.

## 0.2.5

2 January 2027.

A list that comes from outside can be read as a whole, the check names an assignment that changes nothing outside, and a host in Rust writes a run that waits down as a text. Scripts written for 0.2.4 need no change, and neither do hosts in Rust or in C.

### New in the language

- **A list that is read as a whole** ([Records that a file declares](../reference/records.md#a-list-that-is-read-as-a-whole)): `record reviews = [review]`. `reviews(json.parse(out)) ?? []` takes an answer that is no list as well as one whose elements do not fit, and the name is a type: `all: reviews`.

### New in the tool

- **A warning where a `let` or an `as` leaves the name outside as it was** ([Names and new values](../reference/steps.md#names-and-new-values)). `let total = total + n` in a `for` gives a new name that ends with the turn. `cotl check` and the editors say `shadowed`, with `set` as the `fix` where that may stand. Files that had no finding before may have this one.

### New in the hosts

- **A place may say that its runs do not wait** ([Places](../reference/packs.md#places)): `"waits": false`. `wait`, `wait until`, `held`, `every` and the `wait` of a `retry` are then `not_here` as a file is read.
- **In Rust, a run that waits is put away as a text** ([Inside a Rust program](../design/embedding.md#inside-a-rust-program)): `Run::save` gives it, and `Loaded::resume_saved` makes the run again. The text says by itself whether the files are still the same, and a later version reads it.
- **More names in Rust:** `Waiting::Time` has the whole `time` of the wait, `ResumeError::code` says why a run is not taken up again, `ParamType::NamedList` is the type of a parameter that takes a list with a name, and `PublicName::list_of` is the type of its elements.

### Changed

- **A file is loaded and a script begins with less work.**
- **An example that does not hold says whose it is,** as ``the example of `tag` uses …``.
- **The page on cotl inside a Rust program has what each `Needs` asks for and what answers it,** how a run is kept over a restart, when the units begin anew, and how a program tells a limit from a failure of the file ([Embedding](../design/embedding.md#inside-a-rust-program)).
- **In C,** `cotl_run_save` writes the same text as `Run::save`. `cotl_run_resume` still reads those of 0.2.4.

The entries of the versions below have each change in full.

## 0.2.5-alpha.7

2 January 2027.

### Changed

- **`cotl help run` and `cotl help try` show an `--assume` for each of two calls,** and say what comes of a call that has none. They said that an `--assume` is given once for a name, which has not been all of it since 0.2.3.
- **The reference says that `\s`, `\d` and `\w` of a pattern go by ASCII** ([Values](../reference/values.md)), while `split` and `trim` go by the white space of Unicode: `[\s\pZ]` takes the ideographic space (U+3000) as well. Nothing that a file does changes.

## 0.2.5-alpha.6

2 January 2027.

### Changed

- **A file is loaded and a script begins with less work.** Where each line of a file begins was worked out five times as it was loaded, mostly for findings that there were none of. It is done once now.

## 0.2.5-alpha.5

2 January 2027.

### Changed

- **An example that does not hold says whose it is:** ``the example of `tag` uses …``, or ``the rule `on build` is not set off …``. An example belongs to what stands above it, which may be another action than its writer had in mind ([Files](../reference/files.md#examples)).
- **The page on cotl inside a Rust program has what each `Needs` asks for and what answers it,** how a run is kept over a restart, when the units begin anew, and how a program tells a limit from a failure of the file ([Embedding](../design/embedding.md#inside-a-rust-program)).

## 0.2.5-alpha.4

2 January 2027.

### New in the hosts

- **In Rust, a run that waits is put away as a text** ([Inside a Rust program](../design/embedding.md#inside-a-rust-program)): `Run::save` gives it, and `Loaded::resume_saved` makes the run again. The text says by itself whether the files are still the same, and a later version reads it. With `Run::written` a host had to see to both.
- `Waiting::Time` has the whole `time` of the wait, and `ResumeError::code` tells a text that is no run from a run that the files no longer go on with.

### Changed

- **In C,** `cotl_run_save` writes the same text. `cotl_run_resume` still reads those of 0.2.4. To load a file computes no SHA-256 of it any more.

## 0.2.5-alpha.3

2 January 2027.

### New in the hosts

- **A place may say that its runs do not wait** ([Places](../reference/packs.md#places)): `"waits": false`. `wait`, `wait until`, `held`, `every` and the `wait` of a `retry` are then `not_here` as a file is read. A host without a clock for its runs, as a game, refused a wait only when a run asked for it.

## 0.2.5-alpha.2

2 January 2027.

### New in the tool

- **A warning where a `let` or an `as` leaves the name outside as it was** ([Names and new values](../reference/steps.md#names-and-new-values)). `let total = total + n` in a `for` gives a new name that ends with the turn, and a `while got.more` whose steps give a new `got` never ends. `cotl check` and the editors say `shadowed`, with `set` as the `fix` where that may stand, which an editor puts in for you.

## 0.2.5-alpha.1

1 January 2027.

### New in the language

- **A list that is read as a whole** ([Records that a file declares](../reference/records.md#a-list-that-is-read-as-a-whole)): `record reviews = [review]`. `reviews(json.parse(out)) ?? []` takes an answer that is no list as well as one whose elements do not fit, and the name is a type: `all: reviews`. It took a record around the list before.

### New in the hosts

- **In Rust,** `ParamType::NamedList` is the type of a parameter with such a name, with the type of the elements, and `PublicName::list_of` the one of a declaration. `cotl describe --json` has it as `list_of`.

## 0.2.4

2 January 2027.

A program in C, or in any language that can call a C function, can have cotl inside. An example can say that a fact or an action fails, and a host may do an action at once. Scripts written for 0.2.3 need no change, and neither do hosts in Rust.

### New in the language

- **An example may say that a fact or an action fails** ([Test and dry-run](../guide/testing.md#what-happens-when-something-fails)): `{"proc.read": fails "no repository"}`. What stands in an `else`, a `retry` and the fields of `failed` can have an example so. `--assume` takes the same, as `--assume 'proc.read=fails "no repository"'`.

### New in the tool

- **A warning where an example reads a time that it does not give** ([Files, places and examples](../reference/files.md#examples)). `cotl check` and the editors say `fact_not_given`, with what to write: the time is in 1970 otherwise, and a comparison that is the wrong way round holds. Files that had no finding before may have this one.

### New in the hosts

- **cotl can be inside a program in C,** and in any language that can call a C function ([cotl in a C program](../design/c.md)). The library `libcotl` has one header, `cotl.h`: it loads files, computes their values, does runs that wait for their host, writes a run down and takes it up again, and does rules. What a file means is the same as in every other host. Each release from this one on has the library as an archive, `cotl-c-VERSION-TARGET`, for Linux and macOS, each on both processors, and for Windows on x86_64.
- **A host may do an action at once** ([Inside a Rust program](../design/embedding.md#inside-a-rust-program)). `Facts::act`, and `RuleFacts::act` for rules, is asked for each use of an action before the run stops for it. With a result the run goes on in place. What a file means and what is counted is the same both ways.
- **A whole program with cotl inside, to read and to play** ([A whole program to read](../design/embedding.md#a-whole-program-to-read)): Open Hand, a card puzzle whose cards are files of cotl. It shows what a card will do before it is played, by running it on a copy of the table.
- **In Rust,** `Loaded::compute_until` takes the word that `Run::stop_at` takes, so that the computing of a value can be stopped. `Rules::not_kept_and_refused` is as `Rules::not_kept`, for a host that does nothing behind a state which it could not keep.

### Mended

- **The `fix` of a text block on one line takes its mistake away.** Where another quote stood right behind, the `fix` made three quotes again, and the same mistake was told once more. Such a place has no `fix` now ([Texts of several lines](../guide/language.md#texts-of-several-lines)).

The entries of the versions below have each change in full.

## 0.2.4-alpha.7

2 January 2027.

### Mended

- **The `fix` of a text block on one line takes its mistake away.** For three quotes with nothing between them and the last three, `cotl check` gives `""`. Where another quote stood right behind, that made three again, and the same mistake was told once more. Such a place has no `fix` now ([Texts of several lines](../guide/language.md#texts-of-several-lines)).

## 0.2.4-alpha.6

1 January 2027.

### New in the hosts

- **A whole program with cotl inside, to read and to play** ([A whole program to read](../design/embedding.md#a-whole-program-to-read)): Open Hand, a card puzzle whose cards are files of cotl. It shows what a card will do before it is played, by running it on a copy of the table.

## 0.2.4-alpha.5

1 January 2027.

### New in the hosts

- **Each release has the library for programs in C** ([cotl in a C program](../design/c.md#the-library)): an archive `cotl-c-VERSION-TARGET` for Linux and macOS, each on both processors, and for Windows on x86_64, with `cotl.h` and the shared and the static library. Those for Linux and macOS have a `cotl.pc` for `pkg-config` as well.

## 0.2.4-alpha.4

1 January 2027.

### New in the tool

- **A warning where an example reads a time that it does not give** ([Files, places and examples](../reference/files.md#examples)). `cotl check` and the editors say `fact_not_given`, with what to write: the time is in 1970 otherwise, and a comparison that is the wrong way round holds.

## 0.2.4-alpha.3

1 January 2027.

### New in the language

- **An example may say that a fact or an action fails** ([Test and dry-run](../guide/testing.md#what-happens-when-something-fails)): `{"proc.read": fails "no repository"}`. What stands in an `else`, a `retry` and the fields of `failed` can have an example so. `--assume` takes the same, as `--assume 'proc.read=fails "no repository"'`.

## 0.2.4-alpha.2

1 January 2027.

### New in the hosts

- **cotl can be inside a program in C,** and in any language that can call a C function ([cotl in a C program](../design/c.md)). The library `libcotl` has one header, `cotl.h`: it loads files, computes their values, does runs that wait for their host, writes a run down and takes it up again, and does rules. The functions of the program serve facts, actions and events. What a file means is the same as in every other host.
- **In Rust,** `Rules::not_kept_and_refused` is as `Rules::not_kept`, for a host that does nothing behind a state which it could not keep: each call behind it is taken back, and its step fails with `refused`.

## 0.2.4-alpha.1

1 January 2027.

### New in the hosts

- **A host may do an action at once** ([Inside a Rust program](../design/embedding.md#inside-a-rust-program)). `Facts::act`, and `RuleFacts::act` for rules, is asked for each use of an action before the run stops for it. With a result the run goes on in place, and with `None`, which is what it gives by itself, it stops as before. What a file means and what is counted is the same both ways.
- **A value of a file can be stopped while it is computed:** `Loaded::compute_until` takes the word that `Run::stop_at` takes.

## 0.2.3

2 January 2027.

A text of several lines stands in as the code around it does, an example gives each of two reads a value of its own, and an example that does not hold says why the run failed. Scripts written for 0.2.2 need no change, and neither do hosts in Rust.

### New in the language

- **A text of several lines is a text block,** between `"""` or `'''`, and with values between `f"""` or `f'''` ([Texts of several lines](../guide/language.md#texts-of-several-lines)). The white space before its last quotes is taken away from each line, and a value of several lines goes to where its braces stand. `f'…'` is a text with values on one line that takes its backslashes as they are, for what is full of double quotes.
- **An example may give each call of a fact or an action a value of its own:** `given {file.read("a.txt"): "red", file.read("b.txt"): "blue"}` ([Two reads with two values](../guide/testing.md#two-reads-with-two-values)). `--assume` takes the same, as `--assume 'file.read("a.txt")="red"'`.
- **`re.places` gives the matches of a pattern with their places:** `{text, groups, from, to}` for each, and `slice(t, m.from, m.to)` is `m.text` ([Functions](../reference/functions.md)).

### New in the tool

- **`script.here` is the folder of the file in which it is written,** so that a file that others take with `use` reads what lies beside it ([The packs out and script](../reference/standard-packs.md#the-packs-out-and-script)).
- **`cotl fmt` moves the margin of a text block with the code around it,** and the value stays ([Text blocks](../reference/formatting.md#text-blocks)).

### New in the hosts

- **A fact of a pack may be `of_file`:** its value depends on the file that the use is written in ([Packs](../reference/packs.md)).

### Changed

- **An example that does not hold says why the run failed,** with the line, and so for the condition of a rule ([Files](../reference/files.md#examples)). It only said that the run used other actions than the example names.
- **A quote with a backslash in the braces of a text is told of where it stands,** once, with a fix. Each text behind it could have a finding of its own.
- **A fact or an action that an example gives a value twice is an error.** One of the two was taken, and nothing said so.
- **Three quotes side by side always begin a text block.** `"""x"""` was an error before, and is one still, with the fix `"x"`.
- **The page on limits says which of them a host may set,** and has the numbers of `cotl run` and `cotl serve` ([Limits](../reference/limits.md)). The guide says how to read data that is a list as a whole.

### Mended

- **A call with `concurrent` or `parallel` tries again as often as its `retry` says.** Ten thousand tries that failed at once ended the program of the host. A file could do that to any host since 0.1.0.
- **A run that waits is taken up again as deep as its place lets it stand.** Where a place had raised `limits.depth`, a run that waited more than 64 actions deep was lost at the next start of the host.
- `file.read` and the other facts that read a file ask what it is of the file that they have opened, and no longer of its path, at which another may stand by then.
- **In Rust,** `Run::spent` of a run that counts on from one of a place with more calls gave a wrong number, or panicked in a debug build.

The entries of the versions below have each change in full.

## 0.2.3-alpha.10

1 January 2027.

### Changed

- **The guide says how to read data that is a list as a whole** ([cotl on one page](../guide/language.md)): inside a record with a field for the list, so that an answer that is no list fails with `bad_input`, which `??` takes.

## 0.2.3-alpha.9

1 January 2027.

### Changed

- **An example that does not hold says why the run failed** ([Files](../reference/files.md#examples)). It only said that the run used other actions than the example names. Now the failure stands behind that, with its line, and with its file where that is another one. So does the failure of a rule's condition, which was not told either. In `cotl check --json`, and in `Finding` for a program that has cotl inside, it has a field of its own, `failure`.

## 0.2.3-alpha.8

1 January 2027.

### Mended

- **A run that waits is taken up again as deep as its place lets it stand.** Where a place had raised `limits.depth`, a run that waited with its actions more than 64 deep inside one another was written down, and was lost at the next start of the host. Where a place had lowered it, a run that stood deeper was taken up all the same.

## 0.2.3-alpha.7

1 January 2027.

### Changed

- **The page on limits says which of them a host may set.** The sizes of a text, of a list and of a file, how deep functions stand inside one another, and what a place keeps are defaults, which a place may lower or raise ([Limits](../reference/limits.md)). The page also has the numbers of `cotl run` and `cotl serve`. Nothing changes in what a host takes: the text had said of two of them that they could only be lowered.

## 0.2.3-alpha.6

1 January 2027.

### Mended

- **A call with `concurrent` or `parallel` tries again as often as its `retry` says.** Where each try failed at once, every one took room on the stack beside the one before it, and ten thousand of them ended the program of the host. A file could do that to any host since 0.1.0.

## 0.2.3-alpha.5

1 January 2027.

### New in the language

- **`re.places` gives the matches of a pattern with their places:** `{text, groups, from, to}` for each, and `slice(t, m.from, m.to)` is `m.text` ([Functions](../reference/functions.md)). Where the same text matched more than once, `re.all` did not say where.

## 0.2.3-alpha.4

1 January 2027.

### New in the tool

- **`script.here` is the folder of the file in which it is written.** A file that others take with `use` reads what lies beside it: `file.read(path.join(script.here, "table.txt"))`. `script.dir` is the folder of the script that runs, in every file of it ([The packs out and script](../reference/standard-packs.md#the-packs-out-and-script)).

### New in hosts

- **A fact of a pack may be `of_file`:** its value depends on the file that the use is written in ([Packs](../reference/packs.md)). In Rust a host gives it by `Facts::fact_of_file`, or `RuleFacts::fact_of_file`, which are handed the name of the file. A host that has neither gives each file the same value.

## 0.2.3-alpha.3

1 January 2027.

### New in the language

- **A text of several lines is a text block,** between `"""` or `'''`, and with values between `f"""` or `f'''` ([Texts of several lines](../guide/language.md#texts-of-several-lines)). The white space before its last quotes is taken away from each line, so the text stands in as the code around it does, and holds none of its indentation. A value of several lines goes to where its braces stand. To write an HTML page, an SVG or a configuration file, each line was an element of a list that `join` put together, or the text began at the left edge of the file.
- **`f'…'`** is a text with values that takes its backslashes as they are, for what is full of double quotes: `f'<a href="{link}"/>'`. A `\n`, `\r` or `\t` in one is a warning, `raw_escape`.

### New in the tool

- **`cotl fmt` moves the margin of a text block with the code around it,** and the value stays ([Text blocks](../reference/formatting.md#text-blocks)).
- `cotl effects` says a value that a text block indents with that white space in it, where all of the value is written.
- The colours of the editors and of this site know text blocks.

### Changed

- Three quotes side by side always begin a text block. `"""x"""` was three texts, which the grammar refused, and is now told of with the fix `"x"`.

## 0.2.3-alpha.2

1 January 2027.

### Changed

- **A quote with a backslash in the braces of a text is told of where it stands.** Of `f"names: {join(names, \", \")}"` the finding was "a text with values is not closed", at the head of the text, and what came behind it could be read as if it stood in quotes: one cause had a finding for each text that followed. There is now one finding, at the first of the backslashes. It says that what stands in the braces is written as anywhere else, and its fix takes all of them away.

### Mended

- **`join` takes the room for its text at once.** A list of 14 short texts is joined with a third fewer instructions than before.
- `file.read` and the other facts that read a file ask what it is of the file that they have opened, and no longer of its path, at which another may stand by then.
- **In Rust,** `Run::spent` of a run that counts on from one of a place with more calls says that it has used none. It gave a wrong number, or panicked in a debug build.

## 0.2.3-alpha.1

1 January 2027.

### New in the language

- **An example may give each call of a fact or an action a value of its own:** `given {file.read("a.txt"): "red", file.read("b.txt"): "blue"}` ([Two reads with two values](../guide/testing.md#two-reads-with-two-values)). A name had one value, so code that read two files was given the same text twice. The name alone gives a value for every other call. Without it, a call that fits none of them makes the example fail, and neither `??` nor `else` takes that.

### New in the tool

- **An `--assume` may be for one call as well,** as `--assume 'file.read("a.txt")="red"'`, in `cotl try`, `cotl run --dry-run`, `cotl serve --dry-run` and the [playground](../playground/_index.md). At another call for which nothing is assumed, what is worked out ends with status 2, and nothing is read from the machine.

### Changed

- **A fact or an action that an example gives a value twice is an error.** Of `{"file.read": "a", "file.read": "b"}` and of `{file: {read: "a"}, "file.read": "b"}` one value was taken, and nothing said so.
- **`shell.seen` takes 11% fewer instructions,** as the baseline of the performance counts them: a word of a command that goes on no further line is not copied before it is looked at.

## 0.2.2

1 January 2027.

`cotl try` says how near a run and a condition came to the limits of their place, data that is cut off fails where it is read, and a signal ends a script that waits at a pipe. Scripts written for 0.2.1 need no change, and neither do hosts in Rust.

### New in the language

- **`bytes.part(b, from, count)` takes a part of some bytes that has to be there as a whole** ([Work with bytes](../guide/bytes.md#take-a-format-apart)). Where the data is cut off it fails with `bad_input`. Of such data `slice` gives what is left, and `bytes.int` may read it as another number.

### New in the tool

- **`cotl try` says what a run counted toward the limits of its place,** as `used 160 of 10,000,000 units, 2 of 10,000 calls`, and what the `when` of a rule counted ([What a run counted](../reference/cli.md#what-a-run-counted)). With `--events` both are the most of the whole play.
- **Three pieces of advice in the guides:** [how to find out how near the limits are](../guide/testing.md#how-near-the-limits-are), [how to let a person write a long text](../guide/scripts.md#let-a-person-write-a-long-text), and [how to do something before and after some steps](../guide/scripts.md#do-something-before-and-after-some-steps).

### New in the hosts

- **In Rust** `Run::spent`, `Tried::spent` and `Rules::most_spent` say what a run counted, `Loaded::look`, `Condition::spent` and `Rules::most_looked` what a condition did, and `Place::units` and `Place::calls` the limits.

### Mended

- **A signal ends a run that reads a pipe at once.** A script that got TERM, INT or HUP while it waited at a pipe ended only when a program had written into the pipe and closed it, or had opened it. Now its deferred steps are done at once, as anywhere else.
- **On macOS the lines of a pipe with a name come to their end.** `file.lines` of such a pipe, and `script.lines` with one as the standard input, went on waiting after the last program that wrote into it had closed it.
- **A standard input that other programs read as well is read to its end.** `script.lines` could take it for ended too early, and `script.input` could fail.
- **`cotl try FILE:LINE` of a rule counts the name of the event,** as a real run does. It counted one unit less.

The entries of the versions below have each change in full.

## 0.2.2-alpha.7

1 January 2027.

### New in the tool

- The guide on scripts says [how to do something before and after some steps](../guide/scripts.md#do-something-before-and-after-some-steps), as to mount a disk image and detach it again. Why an action takes no block of steps is among the [decisions](../design/decisions.md#the-shape-of-the-language).

## 0.2.2-alpha.6

1 January 2027.

### New in the tool

- The guide on scripts says [how a person writes a long text](../guide/scripts.md#let-a-person-write-a-long-text): the script opens their editor, and reads the file that they wrote.

## 0.2.2-alpha.5

1 January 2027.

### New in the language

- **`bytes.part(b, from, count)` takes a part of some bytes that has to be there as a whole** ([Work with bytes](../guide/bytes.md#take-a-format-apart)). Of data that was cut off `slice` gives what is left, and `bytes.int` reads three bytes as readily as four, so a length that was cut off was read as another number. `bytes.part` fails with `bad_input` there.

## 0.2.2-alpha.4

1 January 2027.

### New in the tool

- **`cotl try` says what the `when` of a rule counted.** A condition is computed for each event and has the same limit as a run, and nothing said how near it came. The line `used 19 of 10,000,000 units` now stands after what the condition read, also where it does not hold. `cotl try --events` ends with `a condition used at most …` for the whole play, before the line of the runs. With `--json` they are `units` of the line `value` and `condition_units` of the line `summary`.
- The guide on testing says [how to find out how near the limits are](../guide/testing.md#how-near-the-limits-are), and the page on embedding how to [choose the limits of a place](../design/embedding.md#the-limits-of-a-place).

### New in the hosts

- **In Rust** `Loaded::look` gives what `Loaded::holds` gives and the units of the condition, `Rules::most_looked` the most of all conditions, and `Condition` has `spent`.

## 0.2.2-alpha.2

1 January 2027.

### Mended

- **A signal ends a run that reads a pipe at once.** `file.read`, `file.bytes`, `file.sha256` and `file.hmac_sha256` of a pipe waited until something had written into it and closed it, and `file.lines` until something had opened it. A script that got TERM, INT or HUP meanwhile ended only then, and now it ends as it does anywhere else, with its deferred steps. This is so with `cotl serve` too, and for a path such as `/dev/fd/3`. It is so as well where several uses in threads, or several programs, read one pipe: one of them took what came, and a `file.lines` of another then held the run until the pipe was closed. Its deferred steps came only then, and after 15 s not at all.
- **On macOS the lines of a pipe with a name come to their end.** `file.lines` of such a pipe, and `script.lines` with one as the standard input, went on waiting when the last program that wrote into it had closed it, so the loop never ended.
- **A standard input that other programs read as well is read to its end.** Where the program that started the script had made the reads of the input ones that do not wait, and another had taken what came, `script.lines` took that for the end, and `script.input` failed.

## 0.2.2-alpha.1

1 January 2027.

### New in the tool

- **`cotl try` ends with what the run counted toward the limits of its place,** as `used 160 of 10,000,000 units, 2 of 10,000 calls`. With `--events` it is the most that one run of the play came to. With `--json` the line `summary` has the units in `units` ([What a run counted](../reference/cli.md#what-a-run-counted)).

### New in the hosts

- **In Rust, `Run::spent`, `Rules::most_spent` and `Tried::spent`** say the same, and `Place::units` and `Place::calls` the limits.

### Mended

- **`cotl try FILE:LINE` of a rule counts the name of the event.** It counted one unit less than a real run does, where no `--assume event_name=…` gave the name.

## 0.2.1

1 January 2027.

Data of several kinds is handled kind by kind with `match`, and loops and actions take much less. Scripts written for 0.2.0 need no change, and neither do hosts in Rust.

### New in the language

- **`record NAME = A | B` names the records that a value may be, and `match` has a part for each** ([Handle data of several kinds](../guide/kinds.md)). In `added => …` the fields of `added` can be read, and in no other part. `cotl check` names a kind that has no part. A part may also have written values, as `"open" | "closed"`. A name `match` that a file has stays what it is.
- **`find(x, what, from?)`** gives the place where a part of a text or of bytes, or an element of a list, stands first ([Built-in functions](../reference/functions.md)).
- **`math.sin`, `math.cos`, `math.atan2` and `math.pi`.** Each result is the `num` nearest to the exact one, so it is the same at every host.

### New in the tool

- **An editor begins the parts that a `match` has not** ([Language server](../reference/language-server.md#fixes)), and colours both new forms. `cotl check --json` names what is missing in `lacks`.
- **`cotl describe FILE` shows which records a value may be.**
- **`cotl check` knows how other languages write a calculation,** as `Math.floor(x)`, and says what to write here.
- **The guide has two pages more:** [Handle data of several kinds](../guide/kinds.md) and [Calculate with numbers](../guide/numbers.md).

### New in the hosts

- **`ask.text` takes several lines** with `lines=true` ([Standard packs](../reference/standard-packs.md)).
- **`file.hmac_sha256(path, key, from?, count?)`** signs a file of any size, or a part of it. `file.sha256` takes `from` and `count` too.

### Changed

- **Loops and actions take less.** These are the instructions for a turn of a loop that does only what is named:

  | In the loop | 0.2.0 | 0.2.1 |
  |---|---:|---:|
  | One addition, over a `range` | 193 | 66 |
  | Three uses of a function whose head names no type | 1,489 | 738 |
  | An action of the file that never waits | 4,668 | 463 |
  | An action of the host | 2,987 | 1,159 |

  The entries below say when each holds. What a loop gives, counts and fails with is as before.
- **A file takes 6% to 13% less memory while it is read.**

### Mended

- **A deferred step that is done after a run has reached its limit of units reads each name as it was at the step that reached it.** It could read what one more `set` had given.
- **What a host writes down of a run that waits has the names that the steps after the wait may read, and no others.** A name of a block that has ended was written too, and a host that takes up a run with a changed text was refused where the text had lost such a name.

The entries of the versions below have each change in full.

## 0.2.1-alpha.16

1 January 2027.

### Mended

- **A function whose head names no type may use another one again without a wrong result.** 0.2.1-alpha.14 and 0.2.1-alpha.15 compile a function once more for the kinds that a use gives. Where that function used one that takes nothing, or that names the type of all that it takes, and what this one gives became known only later, it was compiled with what was known half way. With `fn f(n) = g()`, `fn g() = h(1)`, `fn h(x) = k(x)` and `fn k(y) = y == 1`, a use `f(1)` in one part of an `if` could give `1` and not `true`, and other files failed with an error of the engine. 0.2.0 and the releases before it do not have this defect.

## 0.2.1-alpha.15

1 January 2027.

### Changed

- **An action of the host costs half as much in a loop.** Where nothing in a `for` or a `while` waits but uses of the host's actions without `each`, `retry` and `else`, the loop stops at a use and goes on in the same place once the host has answered. A turn with one such use takes 1,159 instructions instead of 2,337. What a run does, counts and fails with is as before.

### Mended

- **A deferred step that is done after a run has reached its limit of units reads each name as it was at the step that reached it.** A loop or an `if` in which nothing waits could do one more `set` of an int, a bool or a whole value before it saw the limit, and a `defer` before the loop then read what that `set` had given.
- **What a host writes down of a run that waits has the names that the steps after the wait may read, and no others.** A name that an earlier turn of a loop had given, or a block that has ended, was written too. A host that takes up a run with a changed text was refused where the text had lost such a name.

## 0.2.1-alpha.14

31 December 2026.

### Changed

- **A function whose head names no type is as cheap as one with types.** Where a use gives an `int` or a `bool` to a parameter that takes any value, the function is compiled once more with that known, and uses that give the same share it. In `fn add(a, b) = a + b` the numbers of `add(sum, 1)` stay plain numbers. A turn of a loop with three such uses takes 738 instructions instead of 1,489. A function has four such versions at the most, and one with more than 16 parameters has none. What is checked, counted and told of a function does not depend on who uses it, as before.
- **A file is read with fewer instructions,** 2% to 5% fewer in the two measures of it. The checker and the engine both follow each value from where it is written to where it is read, and that is gone through once for both. It also takes 6% to 16% less memory while it is read.

## 0.2.1-alpha.13

31 December 2026.

### Changed

- **An action of the host costs a fifth less in a loop.** A turn that uses one takes 2,337 instructions instead of 2,944. The line of the step is looked for once. From its third use on, a step no longer holds its arguments to the schema of the action where the file shows that they fit whatever the data is, as an `int` for a parameter of the type `integer`. All others are looked at as before, also the value of a fact, whose type is only what the pack says. What a run does, counts, fails with and writes down is as before.

## 0.2.1-alpha.12

31 December 2026.

### Changed

- **An action of the file that never waits costs as much as a function.** That holds where neither it nor an action that it uses calls the host, waits, defers a step or ends the run with `stop`, and where the step uses it without `each`, `retry` and `else`. A turn of a loop that uses such an action takes 463 instructions instead of 4,623, as many as with a function. What a run does, counts and fails with is as before.

## 0.2.1-alpha.11

31 December 2026.

### New in the tool

- **A page of the guide, [Calculate with numbers](../guide/numbers.md),** has the calculations that the language leaves to a file: angles in degrees, values between two others, curves, means and quantiles, and sums of money. The tables on moving from Python have five rows more.

## 0.2.1-alpha.10

31 December 2026.

### New in the language

- **`math.sin`, `math.cos`, `math.atan2` and `math.pi`** ([Built-in functions](../reference/functions.md)). Angles are in radians, and each result is the `num` nearest to the exact one, so it is the same at every host.

### New in the tool

- **`cotl check` knows how other languages write a calculation.** `Math.floor(x)`, `math.tan(x)` or `Math.PI` is told as before, and now with what to write here, which `cotl check --fix` puts in where it means the same.

## 0.2.1-alpha.9

31 December 2026.

### New in the tool

- **An editor begins the parts that a `match` has not** ([Language server](../reference/language-server.md#fixes)): an action writes them behind the last one, and leaves what each does to you. `cotl check --json` names what is missing in `lacks`.
- **The colours of an editor know `match` and `record NAME = A | B`:** the names of records in them stand out as types do.
- **A page of the guide, [Handle data of several kinds](../guide/kinds.md),** goes from the kinds of a message to a `match`, and to what happens when the service adds one.

## 0.2.1-alpha.8

31 December 2026.

### New in the language

- **`match` has a part for each of the values that there may be** ([One of several records](../reference/records.md#one-of-several-records)). In the part `added => …` of `match c { … }` the fields of `added` can be read, and in no other. `cotl check` names a kind that has no part, so data that gains a kind is no longer taken for the one of a last `else`. A part may also have written values, as `"open" | "closed"` or `1 | 28`. A name `match` that a file has stays what it is.

### Changed

- **Where a value is one of several records, `no_field` names `match`** for a field that only some of them have.

## 0.2.1-alpha.6

31 December 2026.

### New in the language

- **`record NAME = A | B` names the kinds of a value that is one of several** ([One of several records](../reference/records.md#one-of-several-records)). A text that is written out in each of them, such as `kind: "added"`, tells them apart, and the value is read as the one that it names. A kind that no record has fails, and is not taken for another.

### New in the tool

- **`cotl describe FILE` shows such a record with the names of its kinds.** `--json` gives them in `one_of`, and a schema with `oneOf`.

## 0.2.1-alpha.5

31 December 2026.

### New in the hosts

- **`file.hmac_sha256(path, key, from?, count?)`** signs a file of any size, or a part of it, as `hash.hmac_sha256` signs a value, and gives 32 bytes. A signature that stands at the end of a file is left out by `count`. `file.sha256` takes `from` and `count` too ([Standard packs](../reference/standard-packs.md)). The checker warns with `compared_signature` where such a signature is compared with `==`.

## 0.2.1-alpha.3

31 December 2026.

### New in the tool

- **`ask.text` takes several lines** with `lines=true`. Ctrl+D at the beginning of a line ends the answer, and before anything was typed it takes the question back. With a question for one line, the rest of a pasted text answered the questions that came next. See [The standard packs](../reference/standard-packs.md).

## 0.2.1-alpha.2

31 December 2026.

### New in the language

- **`find(x, what, from?)`** gives the place where `what` stands first: a part of a text or of bytes, or an element of a list. `from` says from where on it is sought, and the place is counted from the start of `x`. It fails with `not_there` where there is none, and `find(x, what) ?? none` gives `none`. A place had to be worked out as `len(split(t, mark, max=2)[0])` before. A file that has a `find` of its own keeps it. See [Functions](../reference/functions.md).

## 0.2.1-alpha.1

31 December 2026.

### Changed

- **A loop over a `range` counts its numbers, and makes no list of them.** That holds for `for`, for lists and records that are built, for `any`, `all`, `count` and `first`, and for `each`, where the `range` is written at the loop. A turn of `for i in range(n)` that adds to a sum takes 66 instructions instead of 193, as many as the same loop with `while`. What a loop gives, what it counts and its limits are as before: more numbers than a list may have are still a failure.

## 0.2.0

31 December 2026.

There is a new kind of value, `bytes`; a file can say which fields a record has; and a script can be run without a file. Most scripts written for 0.1 need no change. Read "Changed" first if you have a rule for an event with answers that names no `mode`, a pack of your own, or a host in Rust. [From 0.1 to 0.2](compatibility.md#from-01-to-02) goes through it item by item.

### New in the language

- **`bytes`, a kind of value beside `text`** ([Work with bytes](../guide/bytes.md)). `x"89 50 4e 47"` writes four of them, and `slice`, `split`, `join`, `in`, `starts`, `ends` and `+` take them as they take texts. Thirteen functions are for UTF-8, hexadecimal digits, base64, SHA-256, HMAC and the integers in bytes. So a rule can hold the signature of a webhook against its body with no other program.
- **`record` says which fields a record has** ([Records that a file declares](../reference/records.md)): after `record release { tag_name: text, body: text = none }`, `release(json.parse(t))` reads a value by it, and so does the parameter of `fn notes(r: release)`. What does not fit fails before anything is done with it, with its place: `assets[3].size`.
- **A type may be a list of a type:** `[text]`, `["open" | "closed"]`, `[release]`.
- **`replace` and `re.replace` take `exactly`,** the number of places that there must be. With any other number they fail, and nothing is replaced ([Functions](../reference/functions.md)).
- **`clamp(x, low, high)`** holds `x` between two ends, **`math.exp(x)`** gives *e* at a power, and **`pow`** takes a power that is no whole number.
- **`shell.calls` and `shell.seen` give the `input` that a command line itself writes:** the lines of a here-document, or the word behind `<<<`. A rule can so judge the code of `cotl run - <<'E'`, and not its words alone.

### New in the tool

- **A script can be run without a file** ([A script without a file](../reference/run.md#a-script-without-a-file)): `cotl run -` reads it from the standard input, and `cotl run -e CODE` takes the next word for it. `cotl check` and `cotl effects` take one in the same two ways.
- **`cotl check` knows the fields that are declared:** a name that is misspelled, and a `??` behind a field that is always there, are told before any run ([Checks before a run](../reference/types.md)).
- **`cotl describe FILE` shows the records of a file,** and with `--json` a JSON Schema, from which another tool can write the arguments. Editors colour declared records, show them, lead to them, offer them and rename them.
- **An option of `cotl run` may be given more than once:** `--id 3 --id 4` for `ids: [int]`.
- **`cotl check --fix` gives a `defer` the brackets that it lacks.**

### New in the hosts

- **Scripts read and write bytes** ([Standard packs](../reference/standard-packs.md)): `file.bytes` gives a file or a part of it, `proc.bytes` the output of a program, `script.bytes` the standard input, and `out.write` writes to the standard output. The actions that write a file, or write to a program, take bytes too.
- **Bytes go between `cotl serve` and a program:** a pack says so with `"contentEncoding": "base64"`. They are a text in base64 on the lines of the protocol, and bytes in a file ([Pack and place format](../reference/packs.md)).

### Changed

- **A rule for an event with answers that names no `mode` has `parallel 64`** ([Rules](../reference/rules.md)). It had `single`, so the second of two requests that came together had no answer of it, and a rule that denies let it through. Write `mode single` where events are meant to be passed over.
- **`pow` of a `num` gives the `num` nearest to the exact result,** so the last digits may be others than before: `pow(1.1, 10)` was 2.593742460100002 and is 2.5937424601000023.
- **`shell.calls` takes a here-document and `<<<`** whose whole text is written. It failed on every one. A rule that looks at the program and the words alone now lets such a call through: have it look at `input` too. A carriage return outside quotes is a part of its word, and was read as a blank.
- **A word of a command line for an `int` is a whole number** ([The command line](../reference/run.md#the-command-line)). `1.9` became `1` without a word, and is an error with the usage now, with status 2. `2.0` and `1e3` are taken.
- **`cotl check` tells of more:** more is known of a value before a run, so a file that would have failed at each run has an error now.
- **Where a pack writes `"contentEncoding": "base64"` on a string,** a file has `bytes` there, and no longer the text in base64.
- **The folder of `--state` has a new form.** One of 0.1 is read, and is written on in the new form. A `cotl serve` of 0.1 refuses the new form and changes nothing in it.
- **`math.log` is some forty times as fast** and gives the same bits, and what a host keeps is written sooner after a run has changed it.
- **A host in Rust** needs a few changes, each with what takes its place in [From 0.1 to 0.2](compatibility.md#from-01-to-02).

### Mended

- **A call for each of many elements, whose uses all wait, takes time in proportion to their number.** Where a host lets the time pass by itself, twice the elements took four times as long. With `cotl run` it is not to be seen.
- **`int(text)` goes by the digits of the text.** One with a point or an exponent was read as a `num` first, so past 2^53 the last digits could be others.

The entries of the versions below have each change in full.

## 0.2.0-alpha.29

31 December 2026.

### Changed

- **A host in Rust is given the name of an action as an `Arc<str>`,** in `Call`, `Needs::Call`, `Waiting::Call`, `Output::Call` and `Output::Awaits`. It was a `String`, made anew for each call. A call of an action with one argument takes about 9% fewer instructions. Write `&*action` where `action.as_str()` was ([From 0.1 to 0.2](compatibility.md#from-01-to-02)).

## 0.2.0-alpha.28

31 December 2026.

### Changed

- **The guide inside cotl says three things more,** which agents that wrote programs with nothing but it were not sure of: that a `bool` in a text is `true` or `false`, that the value after `=` is taken in the records inside a record as well, and that `join` of an empty list is an empty text.
- **The [roadmap](roadmap.md) says what comes with 0.2.0 and what comes in the versions after it.**

## 0.2.0-alpha.27

31 December 2026.

### Changed

- **A message names 12 of the texts that a type has, and says how many more there are.** It named every one, which for a type of thousands is a message of thousands. `one_of` in the parts of an error has all of them, as before.

### Mended

- **A type of very many texts takes no more time than one of a few.** `"a" | "b" | …` was gone through for each value, and no unit was counted for that: with tens of thousands of texts a run took seconds that its bound did not see.

## 0.2.0-alpha.26

31 December 2026.

### Changed

- **A word of a command line for an `int` is a whole number.** `1.9` became `1`, and `-0.5` became `0`, without a word. Each is now an error with the usage, and the script ends with status 2. `2.0` and `1e3` are whole, and are taken. See [From 0.1 to 0.2](compatibility.md#from-01-to-02).

### Mended

- **`int(text)` goes by the digits of the text.** Where a text has a point or an exponent, it was read as a `num` first: `int("9007199254740993.0")` gave `9007199254740992`, and `int("-9223372036854775809")` the least `int`. The first gives what is written now, and the second fails with `bad_input`, as a number past the greatest `int` does.

## 0.2.0-alpha.25

31 December 2026.

### Changed

- **The values after `=` in the declared records of a file have a bound together:** 1,000,000 elements and fields, as their types read them. Each is also held to the limit of a list and of a record, as the same value in a `let` is, and what passes one is told with `limit` at the value. See [Limits](../reference/limits.md).
- **`cotl describe --json` writes at most 16 MiB of JSON Schemas for a file.** A record or an action whose schema would pass that, or stands deeper than JSON is read, has `null` in its place.

### Mended

- **`cotl check` no longer refuses some programs that are right:** a value that may be `none`, for a field that takes `none`, and a written record in which a field stands twice or beside one with a computed name.
- **A file with more than 65,000 different types is checked.** `cotl check` ended with an error of its own there.
- **`cotl check --fix` mends a field that is written wrongly in two ways.** `x: int?` at the end of a line without its comma becomes `x: int = none,`.
- **`cotl describe FILE` puts the name of a field in quotes where the file needs them,** and is quick for a file of thousands of records.

## 0.2.0-alpha.22

31 December 2026.

### Mended

- **A call for each of many elements, whose uses all wait, takes time in proportion to their number.** At each wait the run went through all that the uses before had given. It is seen where a host lets the time pass by itself, as a game or a test does: twice the elements took four times as long there. With `cotl run` the waits themselves take far longer.
- **Parts of bytes are counted before a wait that stands beside them.** Where one use of a call with `concurrent` waited, a part of more than 64 bytes that another use held was counted after the wait, among units that begin anew there. It counts before the wait now, as in the use that waits. In a run that made such parts, the lists, records and texts that the other uses hold are then taken as held by the host too: the next change of one in place counts as a copy of it. In any other run nothing changes for them.
- **What a run returns or fails with is counted at that step.** Parts of bytes in it were counted after the last deferred step. A limit that they pass is now told with the line of the `return` or the `fail`, and the deferred steps have the tenth that they have after any limit. They count there also where a deferred step fails and its failure takes the place of what was returned.

## 0.2.0-alpha.21

31 December 2026.

### New in the tool

- **`cotl describe FILE` shows the records that the file declares,** each with its fields, their types, what they are without a value, and their comments. With `--json`, a line for a record and one for an action have a `schema`, a JSON Schema of what it takes, for a tool that writes such a value.
- **The language server and the files for editors know declared records:** their names are coloured, shown with all fields under the pointer, led to, offered and written anew.

### New in the hosts

- **`cotl run` fills a parameter of the type `[TYPE]` with one word for each element:** `--id 3 --id 4` for `ids: [int]`. A word that does not fit is told with the way the script is called and ends it with status 2, before a step has run.

## 0.2.0-alpha.20

31 December 2026.

### New in the tool

- **`cotl check` knows the fields of a declared record.** `r.tagname`, where `r` was read as a `release`, is the error `no_field` and names the nearest field, before any run and also where a `??` stands behind it. A `??` behind a field that is always there is the warning `never_none`. A record that is written out for such a parameter is held to the declaration field by field. See [Kinds that are known ahead](../reference/types.md).

### Changed

- **More is known of some values, so more is told.** What `json.parse` gives holds no time, no duration and no bytes, at any depth. `min(xs)`, `max(xs)` and the parameter of a function in `by=` are elements of their list. A file whose value never could fit has an error now where it failed at each run.

## 0.2.0-alpha.19

31 December 2026.

### New in the language

- **A file can say which fields a record has:** `record release { tag_name: text, body: text = none }`. `release(json.parse(t))` then reads a value by it, and so does a parameter, `fn notes(r: release)`. A field that is left out gets the value after its `=`, one that is not declared is dropped, and what does not fit fails before anything is done with it, with its place: `assets[3].size`. See [Records that a file declares](../reference/records.md).
- **A type may be a list of a type:** `[text]`, `["open" | "closed"]`, `[release]`, for a parameter as for a field.

## 0.2.0-alpha.17

30 December 2026.

### New in the tool

- **A `defer` without its brackets is given them.** `defer file.remove p` is refused as before, and the finding now shows `defer { STEP }`. `cotl check --fix` puts the brackets in.

## 0.2.0-alpha.16

30 December 2026.

### New in the tool

- **`cotl describe function first` names the form of the language,** `first x in xs where x > 1`, and so for `any`, `all`, `count`, `starts`, `ends` and `matches`, which other languages have as functions.
- **The built-in guide says five things more:** that a text in quotes may go on over lines, that `??` stands right behind what may be missing, in which order `keys` gives the names, how a quote stands in a pattern, and what `slice`, `range` and `join` do with a place below 0, a step below 0 and no `sep`.

## 0.2.0-alpha.15

30 December 2026.

### Changed

- **A rule for an event with answers that names no `mode` has `parallel 64`.** It had `single`, so the second of two requests that came together had no answer of it, and a rule that denies let it through. The warning `no_mode`, which told of such rules, is gone. Write `mode single` where events are meant to be passed over. See [Rules](../reference/rules.md).

## 0.2.0-alpha.14

30 December 2026.

### New in the language

- **`math.exp(x)`** gives *e* at a power, and **`pow` takes a `power` that is a `num`:** `pow(1.02, 0.5)` is the growth of half a year at 2% a year. See [Functions](../reference/functions.md).

### Changed

- **`pow` of a `num` gives the `num` nearest to the exact result,** as `math.sqrt` and `math.log` do. It was multiplied out and rounded at each step, so the last digits may be others than before: `pow(1.1, 10)` was 2.593742460100002 and is 2.5937424601000023. Such a `pow`, and a `math.exp`, count 100 units ([Limits](../reference/limits.md)). `pow` of two `int`s with a power not below 0 is as it was.

## 0.2.0-alpha.13

30 December 2026.

### New in the language

- **`clamp(x, low, high)`** gives `x` where it is from `low` to `high`, and else the nearer of the two. It takes numbers, texts, durations and times. `min([high, max([low, x])])` did the same, and was easily written the wrong way round, which gives one of the ends for every `x` and does not fail. `clamp(x, 3, 2)` is an error when the file is read. A file that has a `clamp` of its own keeps it.

## 0.2.0-alpha.12

30 December 2026.

### New in the language

- **`replace` and `re.replace` take `exactly`**, the number of places that there must be: `replace(t, old, new, exactly=1)` changes the one place there is, and fails with `bad_input` where there is none or more than one. The message says how many there are. See [Functions](../reference/functions.md).

## 0.2.0-alpha.11

30 December 2026.

### New in the language

- **`shell.calls` and `shell.seen` give the `input` of a call** that the command line itself writes: the lines of a here-document, or the word behind `<<<`. `shell.calls` gives what the program gets, and fails where the text does not say all of it. `shell.seen` gives it as it is written. A rule can so judge the code of `cotl run - <<'E'`, and not its words alone. See [Functions](../reference/functions.md).

### Changed

- **`shell.calls` takes a here-document and `<<<`** whose whole text is written. It failed on every one. A rule that looks at the program and the words alone now lets such a call through, as it has always let through `echo … | sh`.
- **A carriage return outside quotes is a part of its word** for `shell.calls`, as for a shell: `ls` with one behind it is another program. It was read as a blank. On the character 0 the function fails.

### Mended

- **`shell.seen` finds the calls behind `$[1 << 2]` and `a[1 << 2]=x`.** It took the `<<` for the beginning of a here-document, and bash reads arithmetic there.
- **`shell.seen` finds a call behind a carriage return within a line.** Where one stood in the word behind `<<<` or `>`, its rest was taken for the program, and the program for an argument.

## 0.2.0-alpha.10

30 December 2026.

### New in the tool

- **A script can be given without a file.** `cotl run - [WORD …]` reads it from the standard input, and `cotl run -e CODE [WORD …]` takes the next word for it and leaves the standard input to the script. Either is a whole file of the language, whose folder is the one in which the command was started. A script that came out of the standard input and reads it is refused before anything is done. See [A script without a file](../reference/run.md#a-script-without-a-file).
- **`cotl check` and `cotl effects`** take one text in the same two ways, also with `--since`.

## 0.2.0-alpha.8

30 December 2026.

### New in the hosts

- **`file.bytes(path, from?, count?)`** gives the bytes of a file, or a part of them: `file.bytes(p, count=8)` the first eight and `file.bytes(p, from=-8)` the last. The limit is of what is read, so a short part of a file of any size can be had.
- **`proc.bytes`** runs a program and gives the bytes of its standard output as they are. It takes what `proc.read` takes but for `raw` and `invalid`.
- **`script.bytes`** gives the bytes of the standard input, and **`out.write`** writes bytes to the standard output with nothing behind them.
- **`file.write`,** the `input` of a step that starts a program, and the `text` of `proc.write` take bytes beside a text, and write them as they are.

### Changed

- **`main` with a parameter of type `bytes` is an error** when the file is read, for a word of a command line might be meant as digits, as base64 or as the path of a file. Another action with one is told of by the warning `unfit_head`, and no command line starts it.
- **For hosts in Rust:** an `UnfitHead` may be an error, by `UnfitHead::as_error`. `cotl_run::is_free` is asked with the host, for a given pack may have an `out.write` of its own.

## 0.2.0-alpha.7

30 December 2026.

### New in the hosts

- **Bytes go to a program and come from it.** A pack says so with `{"type": "string", "contentEncoding": "base64"}`, in the fields of an event, in what is asked for, in the arguments of an action, in what it gives and in an answer. On the lines of the protocol they are a text in base64, and in a file they are bytes. A text there that is no base64 does not stay a text: the call that gave it fails with `bad_input`, and an event that has it is refused.
- **A pack of a program that says of one place that it takes both a text and bytes is refused** when it is read, for the program could not tell them apart.
- **`cotl try --events`** takes bytes in base64 where the pack says that there are some, and as `{"$bytes": "iVBORw=="}` in every field. `--json` writes them so, in `cotl effects` and in `cotl try`.

### Changed

- **The folder of `--state` has the form `cotl state 2`,** for what is kept may be bytes. A folder of the forms before is read, and is written on in the new one. An older `cotl serve` refuses the new one, and changes nothing in it.
- **For hosts in Rust:** `Schema::read_wire` and `Event::read_wire` are in the place of `with_times`. They have the bytes back beside the times, and may fail. `Schema::to_wire` and `Event::answer_to_wire` are the other way, `Pack::for_wire` finds the place that takes both, `Value::to_json_marked` writes bytes that `Value::to_json` refuses, and `Output::Answer` has the `name` of the event. A state of `cotl-rules` that holds bytes is in a form of its own, which an earlier version refuses by its number.

## 0.2.0-alpha.6

30 December 2026.

### New in the language

- **`bytes`, a kind of value beside `text`** ([Values](../reference/values.md)). `x"89 50 4e 47"` writes four of them, `b[0]` is an `int`, and `slice`, `split`, `join`, `in`, `starts`, `ends` and `+` take them as they take texts. Bytes and a text are never the same and neither becomes the other by itself: `utf8.encode` and `utf8.decode` go from one to the other. A parameter may have the type `bytes`.
- **Thirteen functions for them** ([Functions](../reference/functions.md)): `utf8.encode` and `utf8.decode`, `hex.encode` and `hex.decode`, `base64.encode` and `base64.decode`, `hash.sha256`, `hash.hmac_sha256` and `hash.same`, `bytes.list` and `bytes.of`, `bytes.int` and `bytes.of_int`. So a rule can hold the signature of a webhook against its body with no other program.
- **The checker warns of a signature that is compared with `==`,** `compared_signature` ([Checks before a run](../reference/types.md)): `hash.same` takes the same time wherever the two differ, and `==` does not. And it warns of bytes that are compared with a text, `never_equal`.

### New in the hosts

- **`cotl-core` has the kind `bytes` for a program with the language in it** ([The language in your own program](../design/embedding.md)): `Value::Bytes`, `Kind::Bytes`, `ParamType::Bytes` and `Kinds::BYTES`. A program that matches every case of `Value` or `Kind` needs one more.

## 0.2.0-alpha.5

30 December 2026.

### Changed

- **What a host keeps is written sooner** ([State](../reference/serve.md#state)). When a run had set a kept value, the host copied all the kept values of the file before it wrote them, and it copies none of them now. The files of the state are the same.

## 0.2.0-alpha.4

30 December 2026.

### Changed

- **`math.log` is some forty times as fast,** and gives the same bits ([Functions](../reference/functions.md)). A logarithm still counts 100 units.

## 0.1.2

30 December 2026.

Scripts, rules and hosts that were written for 0.1.0 or 0.1.1 need no change. If you have 0.1.1, take this version soon: 0.1.1 can end a script in its middle without a word, which is the first item under "Mended".

### New in the language

- **`without(r, names)`** gives a record without the fields of these names ([Functions](../reference/functions.md)): `set sessions = without(sessions, id)`.
- **A fact of which every argument may be left out is read by its name alone as well** ([Values](../reference/values.md)): `script.lines` is `script.lines()`.

### New in the tool

- **A script can ask the person at the terminal** ([The pack ask](../reference/standard-packs.md#the-pack-ask)): `ask.confirm "Delete it?"` for a yes, and `ask.text "Name" as name` for a line. It works where the input or the output of the script is a pipe. Where there is no terminal, the step fails and never counts as a yes.
- **Lines with their ends.** With `raw=true`, `file.lines`, `script.lines` and `proc.lines` give each line as it came ([Standard packs](../reference/standard-packs.md)). `script.lines` takes `idle` too, and then says when no line came for so long.
- **A script that is interrupted has the last output of its program:** with `output="keep"`, `proc.stop` and `proc.wait` give the text that was not taken yet.

### New in the hosts

- **A rule can be set off by files that change** ([Files that change](../reference/serve.md#files-that-change)): `on file.changed "src/**/*.rs" { … }`, with the paths in `event.paths`. It works alike on Linux and macOS and takes no other program. What changes while a run of the rule goes on is gathered, and sets it off once when the run has ended.
- **A source may cancel an event** where nobody waits for the answer any more, and the line of an answer says how many rules gave no judgement ([The protocol](../reference/serve.md#the-protocol)). A source that goes ahead without an answer can now tell "no rule was against it" from "no rule looked".
- **A pack may say of an event that it `gathers`,** so that such events wait and are joined while a run goes on ([Packs](../reference/packs.md)). `cotl-rules` has a few names more for all this ([The language in your own program](../design/embedding.md#rules)).

### Changed

- **An empty script starts with a quarter fewer instructions,** since `cotl run` makes only the facts and actions that a script names.
- **A file is loaded with about a tenth fewer instructions,** and one of many examples with about half.

### Mended

- **A script no longer ends by itself after exactly 999 lines.** In 0.1.1, where one use of a `concurrent` call waited for a call with `parallel` and another went through 999 lines meanwhile, the script ended with status 143 and without a word, and the steps after the call were not done.
- **With `mode restart`, an older event no longer runs after a newer one,** in a program that hosts the rules with `cotl-rules`.
- **An answer that is larger than a line may be is no longer let go without a word:** its rule counts as `failed`.
- **A recording of `cotl serve --record` that has no room for a fact ends as the pages say.** It had a line that is no JSON, and nothing of it could be played.

The entries below have each change.

## 0.1.2-alpha.12

30 December 2026.

### New in the hosts

- **What changes while a run of its rule goes on is no longer passed over by `file.changed`** ([Files that change](../reference/serve.md#files-that-change)). The paths are gathered, and set the rule off once when the run has ended. With `mode restart`, the next run has those of the run that it ended as well. Before, a rule that worked on one file while another was saved never heard of the second.
- **The host names a rule that seems to set itself off:** where five runs in a row were set off by the same paths, each of which changed while the run before went on.
- **A pack may say of an event that it `gathers`** ([Packs](../reference/packs.md)), so the events of a source of your own can wait in the same way. `cotl try --events` says `joined` of an event that waits so. `cotl-core` has `Event::gathers`, and `cotl-rules` has `WhyNot::Joined`, `Output::Circles` and `Output::Overfull` ([The language in your own program](../design/embedding.md#rules)).

### Mended

- **With `mode queue`, an event has the place that a run leaves** also where a program that hosts the rules with `cotl-rules` tells the end of the run and the event before it asks for the next output. Where the queue was full, such an event was passed over. `cotl serve` and `cotl try` ask for the output after each of the two.

## 0.1.2-alpha.11

30 December 2026.

### Mended

- **With `mode restart`, an older event no longer runs after a newer one** in a program that hosts the rules with `cotl-rules`. Where the program told the end of a run and the next event before it asked for the next output, the newer event began a run, and the older one, whose place it had taken, had a run of its own behind it. `cotl serve` and `cotl try` ask for the output after each of the two.

## 0.1.2-alpha.10

30 December 2026.

### Mended

- **`file.changed` on macOS leaves files for the runs of its rules.** Where the system lets the host have fewer files open than it would watch, the host watches fewer, and says so. It went on until none was left, and then no rule could start a program.
- **A folder of many names takes no more of the host than a fifth of its time** for `file.changed`, however often something in it changes. A single look of more than 2.5 s is the exception, since the host waits 10 s at the most. A file that was removed and is still written to makes the host look at nothing.
- **What leaves a folder makes room at once** for what came with it, where the host watches as many files as it may. It said that there were too many, and left the new ones out.
- **Where the system watches nothing more, the message names the bound** that is reached, as `fs.inotify.max_user_watches`, and not a disk that is full.
- **The folder in which the host works is watched again** once it can be seen again, as the message says.
- **A pipe or a device that fits a pattern is not opened** on macOS. The host counted as a reader of the pipe there.

## 0.1.2-alpha.9

30 December 2026.

### New in the hosts

- **`Output::Answer` has the `number` of its event** ([The language in your own program](../design/embedding.md#rules)), which tells two events apart that the source calls alike.

### Mended

- **A script could end by itself after exactly 999 lines.** Where one use of a `concurrent` call waited for a call with `parallel` and another went through 999 lines meanwhile, the script ended with status 143 and without a word, and the steps after the call were not done. This came with 0.1.1.
- **A recording of `cotl serve --record` can be played where the source calls events alike and cancels several of them.** The second `cancel` was written with the number 0, and `cotl try --events` then refused the whole recording.
- **Facts for which a recording has no room end it** as the pages say, with `"over": "limit"`. They were written as a line that is no JSON, and nothing of the recording could be played.
- **A play of a recording ends once nobody reads it,** as `| head -1`, also where the rules are those of the recording. A recording of many events of one moment is played in time in proportion to its lines.
- **`invalid="replace"` goes through a long file that is not UTF-8** in time in proportion to its bytes, also where line ends are rare in a part of it.

## 0.1.2-alpha.8

30 December 2026.

### Changed

- **A file is read and checked with fewer instructions:** about a tenth fewer to load one and for each change in an editor, about half for a file of examples, and a little less memory.

## 0.1.2-alpha.7

30 December 2026.

### New in the language

- **`without(r, names)`** gives a record without the fields of these names ([Functions](../reference/functions.md)): `set sessions = without(sessions, id)`. `names` is one name or a list of names, and one that the record does not have is no error. `cotl check` tells who writes `r.delete(k)`, `remove(r, k)` or `d.pop(k)` of it.

## 0.1.2-alpha.6

30 December 2026.

### New in the hosts

- **A rule can be set off by files that change** ([Files that change](../reference/serve.md#files-that-change)): `on file.changed "src/**/*.rs" { … }`, with the paths in `event.paths`. It works alike on Linux and macOS and takes no other program, and one saving of an editor is one event. A script that is to stay and act at a change is a file of rules now, run by `cotl serve FILE`; `cotl run --stay`, which was planned, is not made.

## 0.1.2-alpha.5

30 December 2026.

### New in the tool

- **A script can ask the person at the terminal** ([The pack ask](../reference/standard-packs.md#the-pack-ask)): `ask.confirm "Delete it?"` for a yes, and `ask.text "Name" initial="main" as name` for a line. It asks the terminal itself, so it works where the input or the output of the script is a pipe. Where there is no terminal, as in CI, the step fails and never counts as a yes. A pack of your own that is called `ask`, or that has one of these names, is used in its place.

## 0.1.2-alpha.4

30 December 2026.

### New in the language

- **A fact of which every argument may be left out is read by its name alone as well** ([Values](../reference/values.md)): `script.lines` is `script.lines()`. So a pack may give a fact an argument that is optional, and the files that name the fact stay as they are.

### New in the tool

- **Lines with their ends.** With `raw=true`, `file.lines`, `script.lines` and `proc.lines` give each line as it came, with `\n` or `\r\n` ([Standard packs](../reference/standard-packs.md)). A script that passes an output on line by line writes it as it was, and no longer loses a `\r` or adds a line end to the last line.
- **`script.lines(idle=1s)`** is given `none` where no line came for so long, as `proc.lines` is.
- **`proc.stop` and `proc.wait` give what is left of an output** with `output="keep"`: the text that the program wrote and no `for` took, whole or not at all. So a script that is interrupted has what its program writes after the signal, in a `defer`.

### Changed

- **The list of `cotl effects`** writes a fact that is given nothing by its name alone. Of a pack that has such a fact with optional arguments, it wrote empty brackets behind it.

## 0.1.2-alpha.2

30 December 2026.

### Changed

- **A script pays for what it uses of the standard packs, and not for what they hold.** `cotl run` makes a fact or an action when a script names it, and an empty script starts with a quarter fewer instructions. Until now each start made all of them, so each addition to a pack made every script start a little later.

## 0.1.2-alpha.1

30 December 2026.

### New in the hosts

- **A source of `cotl serve` may cancel an event,** `{"kind": "cancel", "event": 9}`, where nobody waits for the answer any more, as where the client that asked has gone ([Events and rules](../reference/serve.md#events-and-rules)). The host answers with nothing at once, and ends the runs of the rules that may answer. Until now the program that such a rule had started went on to its end and took a place of the rule's `mode`. A rule that works for itself, as one that deploys, goes on.
- **The line of an answer says who gave no judgement** ([The protocol](../reference/serve.md#the-protocol)): `busy`, `failed` and `late` are how many rules did not get to say anything, and `"refused": true` stands where no rule had the event. A source that goes ahead without an answer can now tell "no rule was against it" from "no rule looked".
- **`cotl-rules` has `Rules::cancel`, `Rules::awaits_answer` and `Missed`** ([The rules in your program](../design/embedding.md#rules)).

### New in the tool

- **A recording has the cancels as well,** and `cotl try --events` plays them, also in files that are written by hand. Beside each answer it says the counts ([Events played by their times](../reference/cli.md#events-played-by-their-times)).

### Mended

- **An answer that is larger than a line may be** was let go without a word, and looked as if no rule had said anything. Its rule now counts as `failed`.

## 0.1.1

30 December 2026.

Scripts, rules and hosts that were written for 0.1.0 need no change.

### New in the language

- **An example may say what must fail, and what is kept** ([Examples](../reference/files.md#examples)): `example half(3) fails "odd"`, and `keeps {washing: true}` behind what a rule gives.
- **`random.numbers` and `random.order`** draw numbers and an order from a seed ([Functions](../reference/functions.md)). The same seed gives the same everywhere, so a test that failed can be run again as it was.
- **`env.names`** gives the names of the environment variables without their values.

### New in the tool

- **Rules can be tried over time.** `cotl try --events` plays a row of events by a clock of its own: ten hours of events take a moment, and each run and call has its time ([Events played by their times](../reference/cli.md#events-played-by-their-times)).
- **What rules did can be written down and looked at.** `cotl serve --record` writes all that they went by, and `cotl try --events` plays it, also with rules that were changed since ([Recording](../reference/serve.md#recording)).
- **`cotl check` has two new warnings.** `never_equal`: a comparison never holds, as `kind == "folder"` where the value is `"dir"`. `no_mode`: a rule that answers may wait, and leaves another event without its answer meanwhile. A file with a warning runs as before, and the status of the check stays 0.
- **`cotl check --pack`** lists the fields of a pack that are not read, as one whose name is written wrongly.

### New in the hosts

- **`cotl-rules` starts an action of a file and stops one run,** says why an event did not set off a rule, and gives its state as a record ([The language in your own program](../design/embedding.md#rules)).
- **`Facts::next_element`** hands over the elements of a stream that are at hand, and a pack may say `"waits": false` of an action that no run waits for.

### Changed

- **`cotl run` goes through the lines of a file or a program faster.**
- **Every `wait until` and every `held` look again at one moment,** so rules that wait for the same thing see it together.

### Mended

- **A program that had just started is not sent `TERM` twice when it is stopped,** but for the rare case that the entry of [0.1.1-alpha.5](#011-alpha5) names. One that ends at once at the second signal left its work undone.
- **On macOS stopping works in a sandbox that hides the list of processes.**
- **A long stream leaves the other uses of a `concurrent` call their turns.**

The entries below have each change.

## 0.1.1-alpha.18

29 December 2026.

### New in the tool

- **`cotl check` warns of a rule that answers, may wait and names no `mode`,** `no_mode` ([Rules](../reference/rules.md)). While such a rule waits, another event has no answer of it: of two edits at once, a rule that asks `git` for the branch denied one and let the other through. `mode parallel 64` in the head gives each event a run of its own, and `mode single` says that events are meant to be passed over. From 0.2.0 on `parallel` is to be the default of such a rule.

### New in the hosts

- **A pack may say of an action that no run waits for it,** `"waits": false` ([Packs](../reference/packs.md)), as of `out.print`. The new warning leaves such an action out, so a rule may write a line before it answers and needs no `mode` for that. For an action that a program or a source does, the field says nothing.

## 0.1.1-alpha.17

29 December 2026.

### New in the language

- **An example may say what is kept after the run** ([Examples](../reference/files.md#examples)): `example {event: {to: "on"}} gives ["light.set"] keeps {washing: true}`. Each kept value that is written must be equal as a whole to what the run leaves, also where the run failed or the rule was not set off. Examples could give a kept value, and not see that a rule set it wrongly.

## 0.1.1-alpha.16

29 December 2026.

### Mended

- **`cotl try --events` ends once nobody reads what it prints.** With `| head -1` behind it, the play of a long recording was worked out to its end, unseen.
- **A script that was changed finds `env.names` in its recording, wherever it reads it,** as it finds `env`. `cotl run --replay` stopped there with `not_recorded`.
- **A program that has been running for a while is not sent `TERM` twice where the system does not tell the last number of a process,** as where `/proc` is cut down.
- **On macOS a program that may not see the processes of the system stops others as before.** In such a sandbox `proc.stop` of a program that had ended already failed with `refused`, and each `KILL` took a tenth of a second longer.

## 0.1.1-alpha.15

29 December 2026.

### New in the language

- **An example may say the failure that must come** ([Examples](../reference/files.md#examples)): `example half(3) fails "odd"`, `example port("x") fails {code: "bad_input"}`. What stands after `fails` is what `fail` takes, and of a record only the fields that are written are compared. Examples could hold only what a function takes, and not what it refuses.

## 0.1.1-alpha.14

29 December 2026.

### New in the tool

- **`cotl check` warns of a comparison that never holds** ([Checks before a run](../reference/types.md)). `file.stat(p).kind == "folder"` passed the check, ran without an error, and skipped every folder, since the value is `"dir"`. Where a pack, the head of an action or the function `kind` says which values or which kinds the other side can have, and the written one is none of them, that is the warning `never_equal`. It names those values, and has a `fix` where one is close in its letters.

## 0.1.1-alpha.13

29 December 2026.

### New in the hosts

- **`Facts::next_element` gives the next element of a stream that is at hand** ([Inside a Rust program](../design/embedding.md#inside-a-rust-program)). A run took each element by a need and an answer of its own. A host that does not have the method is asked as before.

### Changed

- **`cotl run` goes through the lines of a file or a program faster.** Whether bytes are a text is looked at for many lines together, and a loop whose steps wait for nothing takes one line after another.

### Mended

- **A long stream leaves the uses beside it their turns.** Where one use of a `concurrent` call went through a large file, a `wait` of another went on only after the last line, and so did a program that had ended.

## 0.1.1-alpha.11

29 December 2026.

### New in the tool

- **`cotl serve --record FILE` writes down all that rules go by,** and `cotl try --events FILE` plays it ([Recording](../reference/serve.md#recording)). With the same rules each run and each call comes as it did. With rules that were changed the play shows what they do in the same situation, and marks each call that the recording does not have. When rules did something wrong while nobody watched, a few lines on the standard error were all that was left.
- **A line of `EVENTS` may say more** ([Events played by their times](../reference/cli.md#events-played-by-their-times)): when a call ends, the next element of a stream, a host that comes late, a clock and a zone that change, and the end of the host.

### New in the hosts

- **`cotl-rules` gives a state as a record, and takes one,** with `State::to_record`, `State::from_record` and `State::from_bytes`. `State::renamed` gives the files in it other names, and `Rules::awaits` says of every run what it waits for.

### Changed

- **Every `wait until` and every `held` look again at one moment.** Each had a time of its own, 100 ms after its last look, so two rules that waited for the same file saw it one after the other. The first look may now come sooner than 100 ms after the wait began.

## 0.1.1-alpha.10

29 December 2026.

### New in the language

- **`random.numbers(count, bound, seed)` and `random.order(list, seed)`** give numbers and an order that a seed draws ([Functions](../reference/functions.md)). The same seed gives the same on every machine and in every version, so a test that failed can be run again as it was. `slice(random.order(xs, seed), 0, 3)` picks three. For another result each time, work the seed out from `clock.now` and print it. Neither function is for a password or a key.

## 0.1.1-alpha.8

29 December 2026.

### New in the tool

- **`cotl check --pack FILE` lists the fields of a pack that are not read** ([The command line](../reference/cli.md)). A field whose name was written wrongly was passed over without a word: a fact whose `type` was written as `gives` could be any value. Each line has the place of the field and the name that was probably meant. What is read stays as it is, and no pack is refused.

### New in the hosts

- **`Pack::not_read` gives the same list** to a program that has cotl in it.

## 0.1.1-alpha.5

29 December 2026.

### Mended

- **On Linux a program that is stopped is not sent `TERM` a second time when it has it already.** cotl sends the signal by itself to a process that was being started as the group was told, since the signal may pass over it. It took processes that had the signal for such ones, so workers that had just begun got it twice. A program that ends at once at a second `TERM` left its work undone. One that was being started in just that moment, and takes more than a tenth of a second to end, may still get it twice.
- **On macOS a list of processes that the system refuses is no empty list.** Under a sandbox that lets a program list none, what cotl could not see counted as ended.

## 0.1.1-alpha.4

29 December 2026.

### New in the tool

- **`cotl try --events EVENTS FILE …` plays a row of events to rules by a clock of its own** ([Events played by their times](../reference/cli.md#events-played-by-their-times)). Each line of `EVENTS` says when it counts, and an event, the value of a fact, or how long a call takes and what it gives. The output has each run, call and kept value with its time, and says why an event did not set off a rule. Until now only one event at a time could be tried, and what depends on time and order was seen only with a real source.

### New in the hosts

- **`cotl-rules` says why an event did not set off a rule,** where the host asks for it with `Setup::says_why_not`: the condition with what it read, the runs that go on, or a full `queue` ([The language in your own program](../design/embedding.md#rules)). `Rules::awaited` says what a run waits for, and `State::values` gives the kept values that were set.

## 0.1.1-alpha.3

29 December 2026.

### New in the hosts

- **`cotl-rules` starts an action of a file, and stops one run** ([The language in your own program](../design/embedding.md#rules)). `Rules::start` begins a run of an action, with its arguments and a name that the host gives the run. The run waits, is kept and goes on after a start as that of a rule does. `Output::Ended` has what it gave, and `Output::Began` has the name of the run, by which the host knows it again after a start. `Rules::stop` ends one run with its deferred steps, also that of a rule. Until now only an event could begin a run, and only all runs could be ended, together.

## 0.1.1-alpha.1

29 December 2026.

### New in the language

- **`env.names` gives the names of the environment variables, without their values.** Until now a script that wanted only the names had to run `env`. Every value then came into the script, a secret among them, and a value of several lines looked like several variables. A value is still read by its name, `env("HOME")`, so `cotl effects` lists which variables a file reads. A program that has cotl inside it and gives a file only some of the variables has to leave the others out of `env.names` as well.

### Mended

- **A name that the place does not mount is told as that,** also where the first part of it is a fact that takes an argument. `env.names` at a place that mounts `env` alone was told as a fact without its argument.

## 0.1.0

29 December 2026.

The first stable release of cotl, a language for scripts, for rules that keep running, and for programs that run what others wrote. What a cotl program may do stands in its text, so it can be read, listed and judged before anything runs.

- **Programs to download,** for Linux and macOS, on x86-64 and on ARM: [Learn](../learn/_index.md) says how to install one. `cargo install cotl` builds the same tool from [crates.io](https://crates.io/crates/cotl).
- **An interface that stays.** A program that is built with `cotl-core`, `cotl-rules` or `cotl-std` is built with every later `0.1.x` as well, without a change to it. The formats that other programs read and write stay too: packs, the protocol of `cotl serve`, kept state, recordings and the lines of `--json` ([Compatibility](compatibility.md)).
- **A language that may still change.** It is at version 0. A later release may change what a file means, and this page then says so.

The version before this one on crates.io was [0.1.0-alpha.86](#010-alpha86). Since then the language gained functions for square roots, logarithms and addresses, a comma after the last element of a list over several lines, and examples that say what an action is given. `proc.stop_pid` ends a program by its number, `invalid="replace"` reads bytes that are no UTF-8, and `cotl check` warns of a `held` whose condition nothing can end, and of a `stop` that ends more than its own action. A stop now ends what the program was just starting, on macOS as well. `cotl fmt` sets the lines of an element over several lines further in, so a file may be written once more. The entries below have each change.

What comes next is on the [Roadmap](roadmap.md).

## 0.1.0-alpha.106

29 December 2026.

### Mended

- **`cotl check` of a file with many `held` rules takes the time of reading it.** Since alpha.102 each such rule read again all the functions that its `when` uses. A file of 558 KB, with 4,000 rules that use one function of 4,000 lines, took half a minute where we measured it, and an editor waited as long at each change. Each function is read once now, and the same file took a tenth of a second.
- **The mode for Emacs indents in Emacs 29 too.** It used a function that Emacs has since 30.1, so each indentation failed in Emacs 29, from which on the mode is said to work. A line that begins inside a text keeps its spaces, in every version of Emacs: they are of the text, and were changed.
- **On macOS a step that is ended while a program starts another one is ended at once.** cotl stops the programs of a step before it ends them, so that none starts more. macOS loses a signal that comes while a process becomes another program, and cotl then waited a second for it. It sends the signal again now.

## 0.1.0-alpha.103

29 December 2026.

### Mended

- **On macOS, a started program that had ended by itself no longer fails the run.** `proc.start` with a program that ended before the run did was told as one that runs on, with `refused: … the system does not let this host signal it`, and the run ended with the status 1. `proc.stop` of such a program failed with `refused` as well. macOS has one answer for a group that has ended and for a process of another user, and cotl tells the two apart now.
- **A stop ends also what the program is starting at that moment** ([Programs](../reference/run.md)). A signal to a group of processes may pass over one that is being started just then. This was seen again and again on macOS, and seldom on Linux, on a busy machine. So `proc.stop`, and the end of a run, waited the whole `within`, 5 seconds without it. On macOS KILL passed over it as well, and it ran on after the run. Such a process is sent the signal by itself now, and on macOS KILL is sent until nothing of the group runs.

## 0.1.0-alpha.102

28 December 2026.

These come from a measurement in which agents that did not know cotl wrote fifty automations of other people anew.

### New in the language

- **A pattern has `\pZ`,** a space or another separator of any script ([Values](../reference/values.md)), beside `\pL` and `\pN`.
- **A text in double quotes reads `\r`** ([Syntax](../reference/syntax.md)). A text that is written out has it too, where it had `\u{d}`.

### New in the tool

- **The warning `held_fixed`:** a rule with `held` whose `when` reads the event alone, so that nothing can end it ([Rules](../reference/rules.md)).
- **A word of the language that is taken for a name** is told at each place of the file, and `cotl check --fix` gives all of them one name, as `starts_`. The places after the first were told as a missing value. `true`, `false`, `none`, `not` and `if` get no such fix: a place that means the name reads as the value.

### Mended

- **Two of our own examples** held a rule on what the event said: that of [Your first rule](../learn/first-rule.md) and that of the guide. They told of a door that had been closed again. Both keep the newest state now.
- **A `held` and a `wait until` look again as soon as a rule sets a kept value that they may read** ([Rules](../reference/rules.md)). `cotl serve` looked every 100 ms, and missed a value that changed and changed back in between. A program with `cotl-rules` that gives no interval never looked, so that a `held` that had been over for minutes did its steps.

## 0.1.0-alpha.101

28 December 2026.

### New in the language

- **An example may say what an action is given** ([Examples](../reference/files.md#examples)). In the list after `gives`, `{"light.set": {on: true}}` stands for a use of `light.set` with `on` as written. An argument that is not written is not compared, and `none` stands for one that the call did not give. The names alone go on as before.

### Mended

- **A list after `gives` that can never hold is told as such:** a name that is no action of the place, with the nearest ones, and an element that names no call, with the way to write it. It was told as the difference of two lists.
- **A record that an example gives is held at every depth,** as its page says. The records inside a list had to be equal in every field.

## 0.1.0-alpha.100

28 December 2026.

### New in the tool

- **`proc.stop_pid`** ends a process by its number, for a program that the run did not start, as a service that writes its number into a file ([The pack proc](../reference/standard-packs.md#the-pack-proc)). It sends TERM, waits, and sends KILL after `within`, and it may stand in a `defer`. It holds to the process that had the number when the step began. It ends that one alone, where `proc.stop` ends the whole group of a started program.
- **A hint for a program and its number.** Where `proc.stop` is given a number, or `proc.stop_pid` a started program, `cotl check` names the other action. Where a parameter of a pack takes an int and is given a text, it names `int(t)`.

## 0.1.0-alpha.98

28 December 2026.

### Changed

- **A script begins and ends with less.** An empty script takes 13.8% fewer instructions and 5.2% less heap than before.

### New in the hosts

- **`cotl_run::run_and_exit`** runs a script and ends the process with its status, without giving its memory back piece by piece. `cotl_run::run` is as it was, for a process that runs one script after another.

## 0.1.0-alpha.97

28 December 2026.

### Mended

- **What stands before `and` or `or` is let go where the function after it fails.** Where that function, or one that it uses, holds no values but whole numbers and bools and ends with `fail "…"`, the engine kept the value on the left until its place was used again. No value and no condition was computed wrongly. But a list, a record or a text that was kept so counted as a whole when it was changed later, and not as what was added: a run that went on past the failure could come to its limit of units too early.

## 0.1.0-alpha.96

28 December 2026.

### New in the tool

- **`cotl describe pack NAME`** prints a pack of the tool as the file that `--pack` reads ([Command line](../reference/cli.md#cotl-describe)). A host of its own that mounts the clock beside its own pack gives both files to `cotl check`. A file whose name is `pack` is now written `./pack`.

### New in the hosts

- **`cotl_rules::CLOCK`** is the pack of `cotl_rules::clock()` as JSON, for a host that hands its packs to those who write its rules.

### Mended

- **A hint says why a fact of a pack is not there.** A place that lists more packs than were given is read as one of `cotl serve`, whose source gives no facts. `cotl check` said that the place had only some names of the pack. It now names the pack that is wanting, with its `--pack`.
- **`cotl describe place`** listed the pack of a source twice where the place lists it too.

## 0.1.0-alpha.94

28 December 2026.

### Mended

- **A call that is `lost` is not made again.** After a start, a host says `lost` of a call where nobody can tell whether it was done. That failure is final, as [Rules](../reference/rules.md) says: it was so only where the host had marked it as final itself, and a `retry` made the call a second time otherwise.
- **The names of calls that outlast a host** are checked when a state is read. A run whose ticket the state did not give, or that has the ticket of another run, is let go with the reason: the answer to one call could have gone to the other. The last ticket that a state can count leaves a state that is read again, and the call after it fails with `limit`.
- **The entry of [alpha.81](#010-alpha81)** names all that `Waiting` is no longer.

## 0.1.0-alpha.93

28 December 2026.

### New in the language

- **An example of a rule writes the answer as the rule does** ([Files](../reference/files.md)): `gives deny("not here")` says the same as `gives {answer: "deny", text: "not here"}`.

### Changed

- **One finding for a type that a head leaves out.** A parameter of an action that names no type is a text. Where each use of the action in its file gives it a value of one other kind, as far as the check knows, `cotl check` tells it once, at the parameter, and `--fix` writes the type. Each use was an error of its own before, without a fix. Where the uses differ, it is told at each of them as before.
- **A folder that is missing is named.** `file.copy`, `file.move` and `file.write` said that the target was not there. They name the folder in which it was to lie, and `file.mkdir`, which makes it. The code stays `no_file`.

## 0.1.0-alpha.92

28 December 2026.

### New in the language

- **A comma after the last one** ([Syntax](../reference/syntax.md)). Where the bracket closes on a later line, the last element, field, argument or parameter may have a comma after it, so that one more line changes no other. On the line of the bracket it is an error as before, with its fix. `cotl fmt` neither puts one in nor takes one away.

## 0.1.0-alpha.91

28 December 2026.

### Changed

- **`cotl fmt` shows which lines are one element** ([Formatting rules](../reference/formatting.md#how-far-a-line-stands-in)). In a bracket of a value, a line that goes on with an element, a field, an argument or a parameter stands one level in from the line on which that one begins. It stood as the next element does. A file with such a line is laid out anew, and `cotl fmt --check` names it until then.

### Mended

- **The mode for Emacs** indents a line that goes on as `cotl fmt` does. It stood a step too far in where the value began on an earlier line than its last part.

## 0.1.0-alpha.90

28 December 2026.

### New in the tool

- **`cotl check` warns, `stops_caller`,** of a `stop` that ends more than its own action ([Steps](../reference/steps.md)). An action that has nothing to do and says `stop` ends what used it as well, and the steps after the use are not done. `return none` ends the action alone. A use in another file is not looked at.

## 0.1.0-alpha.89

28 December 2026.

### New in the tool

- **`invalid="replace"`** gives U+FFFD for bytes that are no UTF-8, where the step or the fact would fail for them ([The standard packs](../reference/standard-packs.md)). `proc.run`, `proc.read`, `proc.start`, `file.read` and `file.lines` take it. One such byte in the output of a program, or in a log, lost a script the whole text or the rest of the lines.

### New in the hosts

- **`cotl_std::replaced`** makes a text of bytes in the same way, for a program that reads files line by line itself. `Standard::fact` takes the new argument of `file.read`.

### Changed

- **`errors="keep"`** follows the same rule. A character that was begun and not completed is one U+FFFD, and was one for each of its bytes.

## 0.1.0-alpha.88

28 December 2026.

### New in the language

- **`math.sqrt(x)` and `math.log(x, base?)`** give a square root and a logarithm, the natural one where no base is given ([Functions](../reference/functions.md)). Each result is the `num` nearest to the exact one, on every machine: `math.log(1000, 10)` is 3.0. A logarithm counts 100 units ([Limits](../reference/limits.md)).

## 0.1.0-alpha.87

28 December 2026.

### New in the language

- **`url.encode(t)` and `url.decode(t)`** write a text as one part of an address, and read it back ([Functions](../reference/functions.md)). `url.encode("a b/c")` is `"a%20b%2Fc"`.

## 0.1.0-alpha.86

28 December 2026.

This version is on [crates.io](https://crates.io/crates/cotl), where the one before it was 0.1.0-alpha.79. What changed since then is in the entries below. This one changes the version that the pages name, and nothing else.

## 0.1.0-alpha.85

28 December 2026.

### Mended

- **A run that is more than a place keeps gives no ticket.** Where a run waited for a call that outlasts its host, and the place kept too little for it, the run failed, as it should. The state of its file was written all the same, in the form that no earlier version reads. Now nothing is written.
- **The entry of [alpha.78](#010-alpha78)** has a table of every name of `cotl_core` that moved.

## 0.1.0-alpha.84

28 December 2026.

### Mended

- **What ends with a step never stays stopped.** While `cotl run` ends a step, it stops the programs that the step started, so that none starts another one meanwhile. Where the system told it nothing more of them just then, as when it had as many files open as it may, they stayed stopped for good. Now each of them goes on with the signal that ends it.
- **A step does not wait twice for what it may not end.** A process that a step started and that runs as another user, as with `sudo`, was waited for 5 seconds after `TERM` and 5 more after `KILL`. The second wait is gone.
- **In a sandbox with the `/proc` of another one,** where processes have other numbers than for `cotl run`, a step ends its own programs and looks for no others. It could take other processes for its own, and took a second longer.

## 0.1.0-alpha.83

28 December 2026.

### Changed

- **The text of a pattern has a size as well:** at least one for each whole 16 bytes ([Values](../reference/values.md)). A class in square brackets counted as one, however long it was, while each use of a very large one could read all of it again. A pattern of 160,016 bytes or more is now a `syntax` error. A match with a long class counts more units than before: one with 48 bytes counts three times its text and not once.

### Mended

- **`re.all` and `re.replace` count the character that they pass over behind an empty match.** Such a match has looked at nothing yet, so a pattern like `b?` went through a whole text and counted its size once. A file that uses such a pattern on long texts reaches the limit of its place sooner.
- **A class holds the room of its ranges and no more.** A class with many ranges that join to a few kept the room of them all, and could push other patterns of the file out.

## 0.1.0-alpha.82

28 December 2026.

### New in the hosts

- **`cotl-rules` keeps a run that waits for a call which outlasts your program** ([The language in your own program](../design/embedding.md#rules)). Say so of a call with `RuleFacts::outlasts`. `Output::Call` then has a `ticket`, which is the name of the call, and the state that holds the run comes before it. After a start, `Output::Awaits` says each call that a run still waits for. A program that says nothing of its calls has what it had, and so has `cotl serve`.

### Changed

- **A state that gave a ticket** is written in a form that no earlier version reads. It is never empty, so that its count goes on and no two calls have the same ticket. Every other state is written as before.

## 0.1.0-alpha.81

28 December 2026.

### New in the hosts

- **A run that waits for the answer to a call can go on after its host is started again,** as one that asked a person does ([Rules](../reference/rules.md)). `Run::written` gives such a run at each call that stands alone, and `Run::waits` then says `Waiting::Call` with the action, its arguments and its line. The run does not ask for the call a second time. This is for a host that can find out later what became of a call; `cotl run` and `cotl serve` do as before.

### Changed

- **`Waiting`** has a third case, so a `match` on it needs an arm more. It is no longer `Copy`, `PartialEq` or `Eq`, nor `Send` or `Sync`, since it holds the arguments of a call. `Run::written` gives a run at a call where it gave `None`: a host that keeps runs only where they wait for a time looks at `Run::waits` first.
- **What was written of a run** is held to the packs when the run goes on. One whose call has arguments that its action does not take any more is refused by `Loaded::resume`: until now a run that waited between two tries went on with them. The units that a run counted since it last waited count on as well. Runs that a version before this one wrote are let go.

## 0.1.0-alpha.79

28 December 2026.

### Changed

- **`proc.wait` takes no line away from `proc.lines`.** It let go of all that no `for` had taken yet, so a loop that asked with `proc.wait p within=0s` whether its program still runs ended early, without a failure. What the program writes during the wait is kept for the `for` now, as much as a text may hold. Only a `for` that goes on past that fails, with `limit`.
- **A step that is ended ends all that its programs started.** At its `within`, and at the end of the run, a `proc.run` or a `proc.read` ended its own programs alone, and what those had started ran on. What a program left in the background, with its own parent gone, still runs on ([The run and its end](../reference/run.md#the-run-and-its-end)).

## 0.1.0-alpha.78

28 December 2026.

The list of public names that 0.1.0 promises ([Compatibility](compatibility.md#the-rust-interface)). Files of cotl are read and run as before. A host that has the language built in changes once more:

### New in the hosts

- **What a host does with a value** has methods: `Value::written` gives it as a file writes one, `Value::shown` as `f"{x}"` shows it, and `Time::fields` gives the year, the month and the rest in a zone. `read_literal` reads a value that is written whole, and computes nothing. `is_word` says whether a text may be a name.
- **`Nearest`** finds the names that are nearest to a wrong one, with a bound of its work. `load_with` takes one for many files. They stand for `nearest`, `nearest_within`, `NEAR_WORK` and `load_within` of `cotl_core::tools`.

### Changed

- **`Schema::refuses`** gives a `Misfit`: the sentence, and `about` with the parts that it is made of. What takes the value is a `Taker`: `Taker::Parameter { name: "to", of: "log.add" }`.
- **Names and places in a file** are `Arc<str>` where they were `Rc<str>`, so they go to other threads. `Effect::shapes` is a method.
- **`Setup::new`** takes the zone itself, as `Ahead(0)`. An `Rc` or an `Arc` of a zone is a zone too.
- **`Host::with_head_rule`** takes a closure, which may hold what it needs.
- **`Level`, `By` and `Step`** may grow: a `match` on one has an arm for the rest.
- **What only the tools of cotl use** is in `cotl_core::tools`: what puts fixes in, as `fixed_all`; what works a rule or an action out, as `try_action`; `public` with `PublicName`; `told_json`, `more_than`, `of_run`, `of_source`, `never_gives`, `from_program`, `with_source`, `with_program`, `end_at_units`, `stopped_at`, `NOT_ASKED` and `MODE_WITHOUT_NUMBER`. If your host needs one of them, open an issue: a name may be promised with any version.

Every name of `cotl_core` that moved or went:

| Before | Now |
|---|---|
| `Failure::from_value` | `tools::failure_of` |
| `Effect::as_value`, `Shape::as_value` | `tools::effect_as_value`, `tools::shape_as_value` |
| `Source::as_value`, `Source::all_as_value` | `tools::sources_as_value` |
| `Finding::fixed_all`, `fixed_line`, `fixed_through`, `to_json_fixed` | functions of the same names in `tools`, which take first what the method was called on |
| `Loaded::event_on`, `no_event_on`, `own_actions`, `public`, `try_action`, `try_named` | functions of the same names in `tools`, which take first what the method was called on |
| `Host::from_program`, `more_than`, `never_gives`, `of_run`, `of_source`, `told_json` | functions of the same names in `tools`, which take first what the method was called on |
| `Run::end_at_units`, `stopped_at` | functions of the same names in `tools`, which take first what the method was called on |
| `Place::with_program`, `with_source` | functions of the same names in `tools`, which take first what the method was called on |
| `Fixed`, `PublicKind`, `PublicName`, `PublicParam`, `NOT_ASKED`, `MODE_WITHOUT_NUMBER` | the same names in `tools` |
| `Action`, `Answer`, `Combine`, `Fact` | the same names in `ready` |
| `Finding::FIX_ROUNDS` | gone |
| `HeadRule` | gone: `Host::with_head_rule` takes a closure |
| `tools::is_word` | `is_word` |
| `tools::written_value` | `read_literal` |
| `tools::nearest`, `nearest_within`, `NEAR_WORK` | `Nearest` |
| `tools::load_within` | `load_with` |

## 0.1.0-alpha.77

28 December 2026.

### New in the language

- **`cotl check` warns where a parameter that may be left out is used as if it were given.** With `= none` in a head, `action tag(name: text = none) { proc.run ["git", "tag", name] }` passed the check, and failed as it ran, and only for a caller that left `name` out. It is the warning `may_be_none` now, at the first place that reads the parameter, where that place does not take `none`: an argument, an operation, `f"…"`, a `for`. A place that asks, as `if name != none { … }`, or gives a value instead, as `name ?? "latest"`, is told nothing, and neither is one whose failure a `??` or the `else` of its step takes. The page [Checks before a run](../reference/types.md) has the rule. In Rust it is `Code::MayBeNone`.

## 0.1.0-alpha.76

28 December 2026.

### Changed

- **A match counts the size of its pattern once at least.** An empty text, and a match that ends where the text begins, counted nothing for the pattern, however large it was: `"" matches re"(a{1000}){9}"` is nine thousand steps of a pattern. They count the size of the pattern once now, for patterns with stars too. A file that matches such texts reaches the limit of its place sooner. See [Limits](../reference/limits.md).

### New in the hosts

- **A pattern takes memory from its first use on.** When a file is loaded its patterns are read and checked, and nothing is made of them. What their uses make has the bound of 16 MiB for a file that alpha.74 brought for a part of it. Where that is full, all but the pattern in use let go of what they have, and make it again when they are used.

## 0.1.0-alpha.74

27 December 2026.

### New in the hosts

- **A debug build of your program no longer checks the language.** Each value was computed twice there, by the engine and by the reference, and a difference ended the program with a message that showed the data. Only the tests of cotl do that now: they turn on the feature `checks` of `cotl-core`.
- **What patterns learn of the texts is bounded for a file.** The patterns of a file, with those of the files that it uses, keep up to 16 MiB together. Each had a bound of its own, and a file has room for tens of thousands. A pattern without room is matched as before alpha.68, with the same answers and the same units.

## 0.1.0-alpha.73

27 December 2026.

### Mended

- **A condition that fails inside a function names the step that failed.** Since alpha.67 `on … when is_new(event)` named the line of the condition where a step of `is_new` failed, and a program that has the language built in ended there in a build that checks itself.
- **A match that passes the units of its place counts the same each time.** Since alpha.68 a pattern that was asked before could count a few units more past the limit than one that was not. What a limit refuses is as before.

## 0.1.0-alpha.72

27 December 2026.

### Changed

- **A value outside the bounds of an action is said where it is computed as well.** The failure of `script.fail "no" status=n` ends with `is from 1 to 255, and this is 300`, as `cotl check` says it of a value that is written. It said `and this is more`. A list has its count: `has 1 or more elements, and this has none`. The parts that a program reads of the error have the bounds and not the value, as before.

## 0.1.0-alpha.71

27 December 2026.

### Changed

- **Loops, conditions and texts take fewer instructions:** 40% fewer for a loop that adds up numbers, 21% for texts that are put together, 14% for a list that grows by one element at a time, and 8% for a condition with `and`. These figures and those of the four versions before are of the [performance baseline](https://github.com/nowa/cotl/blob/main/bench/README.md).

## 0.1.0-alpha.70

27 December 2026.

### Changed

- **Records that are made at one place hold their names together:** the records of one literal, the objects of a list of JSON, the rows of `csv.parse`, and what `entries`, `group` and `re.all` give. To make and group them takes 34% fewer instructions, and `sort` by a number 33%.

## 0.1.0-alpha.69

27 December 2026.

### Changed

- **`json.parse`** reads a text straight into values. It takes 60% fewer instructions and 22% less memory at its peak.

## 0.1.0-alpha.68

27 December 2026.

### Changed

- **`t matches re"…"`** keeps what it learned of the pattern from one text to the next. For a pattern that is asked of many lines it takes 81% fewer instructions. The first 512 bytes are matched as before.

## 0.1.0-alpha.67

27 December 2026.

### Changed

- **The condition of a rule is computed without a run of its own.** An event that sets off one rule among 1,000 takes 84% fewer instructions, and one among 100 takes 70% fewer.

## 0.1.0-alpha.66

27 December 2026.

### Mended

- **`cotl check --fix`** makes `json.text(x)` of `JSON.stringify(x)`, and leaves `JSON.stringify(x, 2)` to you: its second argument chooses the members, and that of `json.text` is the `indent`. The finding has the parameters of `json.text` as its hint.

## 0.1.0-alpha.65

27 December 2026.

The Rust interface as it is to stay from 0.1.0 on ([Compatibility](compatibility.md#the-rust-interface)). A host that has the language built in changes once more:

### Changed

- **What only the tools of cotl use** is in the module `cotl_core::tools`, which is not promised: `marks`, `function_named`, `nearest`, `closing_brace`, `shell_code`, `written_value`, `Work` and others.
- **`cotl_rules::Setup` and `Occurrence`** are made with `Setup::new(host, zone, files, states)` and `Occurrence::new(name, fields)`. What not every host needs is said with a method: `look_every`, `stop_at` and `worked_out`, and `id`, `awaited` and `for_rules`.
- **What may grow** is marked `#[non_exhaustive]`. A `match` on `FailureCode`, `SourceKind`, `ParamType` and the like has an arm for the rest, and a request, an output or a wait is matched with `..`. `Limits` is no longer written out: `let mut limits = Limits::default();` and then its fields.

### New in the hosts

- **`Run::stop_at`** and `Setup::stop_at` take an `Arc<AtomicBool>` as well as a `&'static AtomicBool`, so a host ends one of several runs with a flag of its own.
- **`UnfitHead::new` and `DataError::new`,** for a host that refuses the head of an action or a pack itself.

## 0.1.0-alpha.62

27 December 2026.

### Mended

- **`cotl effects --since`** takes time in proportion to the kept list, also for one that was written to keep the comparison busy. With `--json` it prints JSON as well where a line of the kept list has a space at its end.
- **A time in the fields of an event** may have space round it, as in an argument and for `time.parse`. It stayed a text, and the condition of the rule failed.
- **`Value::from_json`** holds the names of members to the limit of a text, as its documentation says.
- **`cotl check --pack`** says of a pack with a `program` what `cotl effects` lists for an action without `effect`: `starts` where the host starts that program.
- **The playground** knows what each action of its place `cotty` does, and lists none of them with `effect unknown`.

## 0.1.0-alpha.61

27 December 2026.

### New in the tool

- **The names that other languages have for functions.** `length(xs)`, `str(x)`, `parseInt(t, 16)`, `JSON.stringify(x)` and their like are mended by `cotl check --fix`. For `t.startsWith("a")`, `contains(xs, x)`, `xs.map(x => x + 1)` and `xs.push(x)` the finding writes the form of cotl with the names of the text: `t starts "a"`, `x in xs`, `[x + 1 for x in xs]`, `xs + [x]`. A list that is asked for its `length` as the text runs names `len(x)`.

## 0.1.0-alpha.60

27 December 2026.

### Changed

- **For a program that has the rules built in:** `Setup::states` gives a `Result`, so that a host can say that it has a state and cannot read it, and the rules do not start with nothing in its place. Two rule files of one name are refused. `Why::ALL` and `By::ALL` are slices.

### Mended

- **A wait goes by the clock as it is.** A run that a host took up from its state waited for as long as the clock had been wrong where that was set after the start, as on a machine that has its time from the network.
- **Deferred steps do not hold a host whose source has ended.** They have 15 seconds, as at a signal.
- **The package of `cotl-core`** holds the cases that its own tests read, so that they run from it.

## 0.1.0-alpha.59

27 December 2026.

### New in the tool

- **Three more habits of other languages are known.** `(x for x in xs)` and `sum(x for x in xs)` get their square brackets by `cotl check --fix`, and `error.message` in the block after `else` is `failed.message`. For `[0, ...xs]`, `{...r, b: 2}` and `any(x > 0 for x in xs)` the finding says what to write.

## 0.1.0-alpha.58

27 December 2026.

### New in the hosts

- **Values and JSON in a program.** `Value::from_json`, `Value::to_json`, the same of `Record`, `Time::parse` and `Time::text` read and write what `json.parse`, `json.text`, `time.parse` and `time.text` do, each with limits. `with_times` of an event or of a schema makes the texts times again that the pack calls so. See [Values and JSON](../design/embedding.md#values-and-json).
- **Packs by their names.** `cotl_std::clock()`, `env()` and `file()` give one pack each, and `cotl_rules::clock()` the two events of the clock alone, for a program that gives no `clock.now`.

### Mended

- **A time that a source says is a time.** Where the pack says of a field that it is one, the check let `event.at.hour` pass, and the run failed there, since the host handed over the text. The same held for what an action of a source gives, for a program that gives a script its actions (`cotl run --pack`), and for `cotl try --event`.

## 0.1.0-alpha.57

27 December 2026.

### Changed

- **An action whose pack does not say what it does is in the list.** `cotl effects` left out each use of an action whose pack has no `effect` for it, so that a program that asks for permission by the list asked for too little. Such a use is listed with `effect unknown`, and `effect` is `null` with `--json`. An action that does nothing outside the file has `"effect": []`.
- **For a program that has the language built in:** `Effect::effect` is an `Option`, and `None` says that it is not known what the use does.

### New in the tool

- **`cotl check --pack FILE`** names each action of a pack that has no `effect`. A host in Rust has them from `Pack::without_effect`.

## 0.1.0-alpha.56

27 December 2026.

### New in the hosts

- **What an update of a file changes in what it may do.** `cotl_core::changes` compares the lists of two files and gives each use that is gone or added, each that takes an answer from another use, and what makes an action fail now or no longer. It compares as `cotl effects --since` does, and both have one code for it. See [An update that the user approves](../design/embedding.md#an-update-that-the-user-approves).

### Mended

- **`at most -1`** stood in the list behind a use in loops whose turns together are more than a whole number holds. The count is left out there.

## 0.1.0-alpha.55

27 December 2026.

### New in the hosts

- **An error says what it is about in parts.** A finding and a failure have `about`: the name, what has it, the kinds that are taken and that was given, the bounds, and `why`, which says what does not fit. So a program says an error in its own language without taking the English sentence apart. The parts are of the file and of the schemas alone, never of the data. `cotl check`, `cotl try` and `cotl serve` print them with `--json`. See [What an error is about](../reference/cli.md#what-an-error-is-about).
- **A failure says who gave it:** the language, the host, or the script with a `fail`. It is `by` in `--json` and in `Failure`.

## 0.1.0-alpha.54

26 December 2026.

### Changed

- **`cotl serve` is made with `cotl-rules`.** A rule means the same there and in a program that has the crate built in, since one code sets it off.
- **The time that the machine slept counts for every wait.** An `every 1h` on a laptop came late by the time that its lid was closed. What was due several times meanwhile comes once.
- **What a source says is taken in the order in which it was said.** Where the end of a call and an event that sets the rule off again came together, the run was ended before it was told that its call was done. It goes on first now.
- **The folder of `--state` has a new form,** `cotl state 1`. A folder of the form before is read, and is written on in the new one. An older `cotl serve` then refuses it, and changes nothing there.

### Mended

- **A run that failed while it was being ended is told of.** Where a deferred step failed in a run that was ended, by `restart` or as the host ended, the standard error said nothing.

## 0.1.0-alpha.53

26 December 2026.

### New in the hosts

- **Rules in a program of your own.** The new crate `cotl-rules` sets off rules inside a Rust program that has `cotl-core` built in: events and their answers, `held`, `every`, `wait`, `wait until` and `mode`, the events of the clock, and a state with the kept values and the runs that wait. It reads no clock and no file, and starts no thread: the program tells it what came, and it says what is to be done. See [Embed cotl in your program](../design/embedding.md#rules).

### Changed

- **For a program that has `cotl-run` built in:** `sha256_of` is `cotl_core::sha256` now.

## 0.1.0-alpha.52

26 December 2026.

### New in the language

- **A range of a schema is held.** `minimum` and `maximum` of a number, and `minItems` and `maxItems` of a list, are held to like a type: a value that is written outside one is `bad_arguments` when the file is read, and a computed one fails with it at the use. A duration counts as its seconds. A pack whose range has no value in it is not read. See [Pack and place format](../reference/packs.md).
- **The packs of `cotl run` have such ranges.** `proc.run []` and `script.fail "no" status=300` passed the check and failed when the script came to them; both are errors of the file now.

### New in the tool

- **`cotl check --pack FILE`** without a file of cotl reads packs alone, and lists each word of their schemas that may forbid a value and is not held, as `pattern`. A host in Rust has the list from `Pack::not_held`.
- **`cotl describe`** says the range of a parameter: `an int from 1 to 255`, `a list of 1 or more texts`.

### New in the hosts

- **On crates.io.** The tool and the crates that it is made of are published there, as `cotl`, `cotl-core`, `cotl-std`, `cotl-run` and `cotl-lsp`. The first version there is 0.1.0-alpha.50.

### Changed

- **For a program that has `cotl-core` or `cotl-run` built in:** `Options` of `cotl-run` has one `mode` in place of `dry`, `record` and `replay`, and a pattern that a `let` names is of the kind `PublicKind::Pattern`.

### Mended

- **A written number is held to an `enum`** by its size, as a computed one was: `1.0` is taken for `1`, and a number with a point or below zero that the `enum` does not name is an error when the file is read.

## 0.1.0-alpha.49

26 December 2026.

### Changed

- **`cotl effects --since` does not compare the words of a source.** It compares its kind, its name and its field, and a fact by its use as the list writes it. So a list stays good when a later version of cotl says `the answer of` otherwise.

### Mended

- **A value that is given on the command line is one value.** `--assume 'NAME=1'` took an `fn`, an `example` or a `let` that names a pattern on the lines behind the value, and left them out without a word. Each is an error now, as another `let` was.
- **A replay tells a recording that cannot be read from one that was cut.** An error of the disk in the middle of the file ended the replay as if the run had been killed there.
- **A replay names the pack that is missing.** With several packs in the recording and one of them left out, it named the last one, whichever it was.

## 0.1.0-alpha.48

26 December 2026.

### Changed

- **`split` looks at its arguments in their order.** Where `sep` and `max` are both wrong while a script runs, the failure tells of `sep`.
- **`min(a, b)` is told also with a comment between the values.** The finding that the brackets of a list are missing was left out there where the kinds of the two decide.

## 0.1.0-alpha.47

26 December 2026.

### Mended

- **A line of a recording has a bound, 256 MiB.** `out.print x` with `--record` did not end where the parts of `x` are held more than once: 35 times `set x = [x, x]` makes a value of a few kilobytes that no memory holds once it is written. The recording ends there now, a line on the standard error says so, and the run goes on. A replay read a line of any length, and reads none that is longer now.
- **What `cotl run --replay` says of a recording has no control characters.** The names and the paths of a recording were printed as they are, so a file from somebody else could change the colours or the title of a terminal. What the script itself prints is printed as in the run.

## 0.1.0-alpha.46

26 December 2026.

### Mended

- **`min(1, 2)` was not told of beside another error.** Since alpha.43 a call of `min` or `max` without the brackets of a list was one error in place of two, but only in a file that had no other error. Where the text shows that the brackets are missing, it is told at once again, as `min("a", "b")` and `max(xs, 5)` do.
- **The hint of `never_none` asked for brackets that were there.** `t == (clock.now ?? t)` has the hint and the fix of alpha.42 again, `or`. In `first x in xs where (on ?? true)` the fix changed nothing, and is gone.

## 0.1.0-alpha.45

26 December 2026.

### New in the tool

- **`cotl run --record FILE` writes down what a run asks of the machine and what it is answered, and `cotl run --replay FILE` does the run again from that.** A replay prints what the run printed, fails where it failed and ends with its status, on another machine and without starting a program, writing a file or waiting. The script may be changed for it: a line that prints a value may be put in anywhere, and where the script asks for something that the run did not ask, the replay ends with status 2 and says what. The file has every fact and every answer that the script got, so only the person can open it. See [A recording and its replay](../reference/run.md#a-recording-and-its-replay).

## 0.1.0-alpha.44

26 December 2026.

### New in the language

- **A pattern may have a name.** `let word = re"[a-z]+"` among the items of a file, and then `t matches word` or `re.find(t, word)`, also as `lib.word` from another file. The name is no value: it stands where a pattern may.
- **`any` is a type of a parameter,** for a function and for an action whose name begins with `_`: `action _log(x: any)`. An action that is called from outside the file names what it takes, and one without a type is a text, as before.
- **`split(t, sep?, max?)` takes the most parts.** `split("a=b=c", "=", max=2)` is `["a", "b=c"]`. `max` counts the parts and not the cuts, so the 1 of Python is an error whose fix is 2.
- **`strip_prefix(t, prefix)` and `strip_suffix(t, suffix)`** take one end off a text, once, and give a text that has not got it as it is.

## 0.1.0-alpha.43

26 December 2026.

### New in the tool

- **`cotl try FILE:ACTION` works out the action of that name,** also one that begins with `_`. A line changes with each edit above it, and a name does not. `FILE:LINE` stays, and a rule has only its line.
- **`cotl check` warns of a `??` that is never taken** after a value that is written and after a parameter that always has a value, as `never_none`. `first x in xs where x > 0 ?? 0` is read as `x > (0 ?? 0)` and fails where no element fits. The warning has a fix, `(first x in xs where x > 0) ?? 0`.
- **`min(a, b)` is one error in place of two,** and its fix is `min([a, b])`.
- **A name that the place does not mount is told with its pack.** `file.is_dir` is of the pack `files`, and a place with the pack `file` alone does not have it.

## 0.1.0-alpha.42

26 December 2026.

### New in the tool

- **`cotl effects --since LIST FILE` prints what a new version of a file may do otherwise.** `LIST` is what `cotl effects --json FILE` printed when the file was approved. A use that is gone has `-` before it, one that is added has `+`, and `~` marks a use that is written the same and takes the answer of another use. A line that moved, or another name of a `let`, changes nothing. The texts of the files are compared too, so a condition that was turned round does not go by unsaid. The status is 0 where nothing differs, 1 where something does, and 2 where the two could not be compared. See [A list that was approved](../reference/cli.md#a-list-that-was-approved).
- **`cotl effects --json` names the files that a list was made from,** each in an object `file` with its hash. An `effect` has the words of its use in `said`, and it and each source with a place have a `column`, which tells two uses on one line apart.

## 0.1.0-alpha.40

26 December 2026.

### Mended

- **`cotl effects` left out a source where a `??` stands before it.** `??` takes a failure that says that something is not there, and no other: `(1 / q) ?? 0` fails where `q` is 0. The list took each failure on the left side of a `??` for one that is taken. So `q` was missing from `fails`, and from the `by` of a use in an `else` that such a failure leads to. The list now names it. It may name a source behind a `??` that ends no run, as the text does not say which failure a value ends with.
- **`cotl effects` left out what `sort` and `unique` compare,** where `by` names a field of a field, as `by="user.id"`. It names the source of that field now.
- **A long chain of `??` made the list slow.** The time grew with the square of the length of the chain, and now grows with the length.

## 0.1.0-alpha.39

26 December 2026.

### Mended

- **The list of `cotl effects` has a bound.** It has each use once for each action that reaches it, so a file of 68 KB could ask for 2.7 million uses, and a program that asked for the list held them all. The list of one file now has 65,536 uses and 64 MiB at most. A file that asks for more has no list, and never a part of one: an error with the code `limit` stands in its place, and the status is 2. The file itself runs as before. [Limits](../reference/limits.md) has the rule. In Rust, `Loaded::effects` and `Loaded::listed` give a `Result`, and the playground says that the file has no list.

## 0.1.0-alpha.37

26 December 2026.

### New in the tool

- **`cotl effects` says where a use comes from.** Below each use, `from` names what an argument is computed from, and `by` what decides which value it has or whether the use is made: an argument, an event, `env("TOKEN")`, the answer of a step. Before, all of this was `…`, so a file that sends the name of a folder and one that sends a secret could have the same list. A file needs nothing written for it, and cannot hold a source back. With `--json` a use has `sources` and `by`, and an object `fails` says what may end the run with a failure. [Where a use comes from](../reference/cli.md#where-a-use-comes-from) has the rules. The playground shows the lines too.

### Mended

- **`cotl effects` lists a file with a very long chain.** A value of tens of thousands of parts, joined by an operator as `+`, ended the tool with an overflow of its stack.

## 0.1.0-alpha.35

26 December 2026.

### Mended

- **A message writes a long word in short.** Where the data held a very long name or word, the message of `toml.parse`, `toml.text`, `csv.parse`, `csv.text`, `shell.calls`, of `r[name]` and of a `set` of a field that is not there wrote all of it. It now writes the first 100 characters and `…`.

## 0.1.0-alpha.34

25 December 2026.

### Mended

- **A run counts the same at every host.** What `set` counts for a value that the run shares turned on whether the host still held a value that it had given or was asked with. Such a value now counts as held by the host until the run changes it, so its first change counts the whole of it. A run that was written down at a wait and made again counts what one counts that went on. [Limits](../reference/limits.md) has the rule.

## 0.1.0-alpha.33

25 December 2026.

### Mended

- **A call no longer waits for an answer that cannot come.** `cotl serve` left a call waiting where the answer of the source passed a limit of the place, or where its line was longer than a text may be or no UTF-8. The call now fails with `limit` or `not_text`. And where the program of a pack, or a source that speaks the protocol, ends while something that it started still holds its output, its calls fail with `refused` at once.
- **One bad line fails one call.** A line of a pack's program that is too long or no text failed every use that waited. The number of the call is now read from the beginning of the line.
- **`cotl effects` says `starts` at a place of packs from programs.** Where the file of a place lists nothing but packs that have a `program`, it is now read as `cotl run` reads it. The list left out there that each use starts a program, and which one. [The command line](../reference/cli.md) has the rules.

## 0.1.0-alpha.32

25 December 2026.

### Mended

- **An action of another file with `each` and `concurrent` or `parallel`.** From the second element on, the arguments and the `where` of the call could be computed by the instructions of the other file: the call was then given a wrong value, or failed for no reason that the text shows. They are computed by those of the file that has the call. The fault was in each version since the first public one.

## 0.1.0-alpha.31

25 December 2026.

### New in the tool

- **`cotl effects` says each part of an argument that the text writes.** `proc.run ["git", "tag", tag]` is listed as `proc.run ["git", "tag", …]`, where it was `proc.run …` and did not say which program is started. A text, a list, a record and what `+` joins keep their written parts, and a name that one `let` gives is said as what the `let` writes. With `--json` the field `shape` has the same for a program to read. [The command line](../reference/cli.md) has the rules.

## 0.1.0-alpha.30

25 December 2026.

### New in the language

- **`only` after a `use`.** `use "report.cotl" as report only ["file.read", "out.*"]` says which facts and actions the file reaches through the other. What it takes is held to the list when the file is read, with everything that it reaches, and `not_here` says which name is outside the list and where it stands. So a library that begins to start programs in a new version no longer does so without a word. [Files](../reference/files.md#only) has the rules.

## 0.1.0-alpha.28

25 December 2026.

### Mended

- **`cotl effects` lists what the value after the `=` of a parameter reads.** `fn load(path, text = file.read(path))` and `action main(key = env("KEY"))` read a file and a variable where the argument is left out, and neither was in the list.

## 0.1.0-alpha.27

25 December 2026.

### New in the tool

- **Packs from a program.** A script may use the actions of a program that speaks the protocol of `cotl serve`: `place run pack "db.json"` names the pack, and the file of the pack names the program. The first use starts it, and it ends with the run. So one connection to a database serves a whole script. [Packs from a program](../reference/run.md#packs-from-a-program) has the rules.
- **`cotl run --pack FILE`** names such a pack on the command line, and `cotl effects` prints the program with each use of one of its actions.

### Changed

- **`--place FILE` narrows a file that begins with `place run` or `place serve`.** It was an error before.
- **A script that a link leads to** finds the files that its first line names in the folder of the script itself, as it finds those of its `use`.

## 0.1.0-alpha.25

25 December 2026.

### New in the tool

- **`cotl describe FILE`** lists what a file gives to a file that uses it: its actions, functions and `let`s, with their parameters, what each may give, and the comment above it. Nothing of the file runs. `--json` prints the same for a program.

## 0.1.0-alpha.24

25 December 2026.

### New in the language

- **Numbers in other bases.** `0xff`, `0o755` and `0b1010` are whole numbers, and `_` may stand between digits: `1_000_000`.
- **Bits.** `bit.and`, `bit.or`, `bit.xor`, `bit.not`, `bit.left` and `bit.right` work on the 64 bits of an `int`. A bit that `bit.left` moves past the highest is gone.
- **The warning `leading_zero`** for a number such as `0755`, which is 755 and not what a shell reads.

## 0.1.0-alpha.23

25 December 2026.

### New in the language

- **CSV.** `csv.parse(t)` gives the rows as records, with the names of the first row, and `csv.rows(t)` gives them as lists. `csv.text(list, columns=[…])` writes either. Every field that is read is a text, `sep` sets another character between the fields, and a row with too few or too many fields fails with its line.
- **TOML.** `toml.parse(t)` reads TOML 1.1.0 into a record, and `toml.text(record)` writes one, in a form that readers of TOML 1.0.0 take as well.

## 0.1.0-alpha.21

25 December 2026.

### Changed

- **The elements of a list are checked before a run.** `let cmd = ["echo", [1, 2]]` and then `proc.run cmd` is an error when the file is read. It failed at the step before.
- **`shell.seen` fails with `limit`** for a text with more than 8 texts inside one another that a shell runs. It passed over the calls that lay deeper.

### Mended

- `shell.seen` finds more of the calls that a text holds: those behind `"${x%'"'}"` and behind the `)` of a `case`, those in backticks within backticks, what `echo` and `printf` write where the text calls a shell, and what `trap` runs later. A rule that refuses `git push -f` let these through.

## 0.1.0-alpha.16

25 December 2026.

### Changed

- **`--dry` is now `--dry-run`,** for `cotl run` and `cotl serve`. The tool refuses the old name.
- **More is refused before a run.** `cotl check` follows the kinds of values through names, functions, loops, facts and results, and reports a use that cannot work, such as `wait 5` for `wait 5s`. A file with such a mistake was loaded before, and failed when it came to that line.

### New in the language

- `words`, a type for a list of texts. As the last parameter of an action it takes every word that is left on the command line, also those that begin with a dash.
- `{(key): value for x in xs}` builds a record from a list.
- `floor`, `ceil`, `pow`, `pad` and `shell.quote`; `digits` and `whole` for `text`, and a base for `int`.
- Every parameter of a built-in function but a first one that must be given may be given by its name: `replace(t, old="-", new="+")`.
- `event_name` says which event set off a rule that names several.

### New in the hosts

- `proc.run` takes `from`, `errors_to`, `inherit_env`, and `output="keep"` with `errors="keep"`.
- `proc.write` writes to a program that was started with `input_open=true`, and `proc.lines` takes `idle`.
- `script.tool`, and `follow` for `file.stat`.
- `cotl serve --dry-run` takes `--assume`.

### Mended

- `shell.seen` finds the calls behind a here-document.

## 0.1.0-alpha.1

21 December 2026. The first public version: the language, `cotl run`, `cotl serve`, `cotl check`, `cotl fmt`, `cotl effects`, `cotl try`, `cotl lsp`, and support for Neovim, VS Code, Zed, Vim and Emacs.
