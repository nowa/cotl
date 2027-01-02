---
title: "Pack and place format"
weight: 90
group: tool
description: "The JSON with which a host declares its facts, actions, events and places."
---

## Packs

A pack is a JSON object. It says what a host has, and nothing of how the host does it.

```json
{
  "pack": "guard",
  "version": 1,
  "facts": [
    {"name": "branch", "type": {"type": "string"}, "description": "The branch of the folder the agent works in."}
  ],
  "actions": [
    {"name": "log.add", "description": "Adds a line to the log.", "main": "text", "effect": ["writes"],
     "params": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}}
  ],
  "events": [
    {"name": "tool.use", "description": "An agent is about to use a tool.", "within": 0.05,
     "fields": {"type": "object", "properties": {"tool": {"type": "string"}, "command": {"type": "string"}}},
     "answers": [
       {"name": "deny", "main": "text",
        "params": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}},
       {"name": "allow"}
     ],
     "combine": ["deny", "allow"]}
  ]
}
```

| Of | Field | Meaning |
|---|---|---|
| A pack | `pack`, `version` | Its name, a word, and a number that the host raises when an entry changes its meaning. |
| | `program` | The command of the program that does the actions of the pack, a list of texts, for a host that starts it, as [`cotl run`](run.md#packs-from-a-program) does. Another host passes it over. |
| A fact | `name`, `description` | Its name, with dots where wanted, and what it says. A name that ends with `.*` is a family of facts: see below. |
| | `type` | A JSON Schema, draft 2020-12, of its value. |
| | `params` | For a fact with arguments, a JSON Schema of them: an object. |
| | `effect` | See below. |
| | `stream` | With `true`, the fact gives its elements one at a time, to a `for` among steps. |
| | `of_run` | With `true`, the fact is of one run, and no other run can have it. See below. |
| | `of_file` | With `true`, the value of the fact depends on the file that the use is written in, and the host is given the name of that file. Only for a fact without arguments that is no stream. |
| An action | `name`, `description`, `params` | Its name, what it does, and a JSON Schema of the object of its arguments. |
| | `main` | The argument that may be written first without its name. |
| | `gives` | A JSON Schema of what it gives. Without it, anything. With `false`, the action always fails: see below. |
| | `effect` | See below. |
| | `of_run` | With `true`, the action is of one run, as the fact above. |
| | `waits` | With `false`, the host does the action at once, and no run waits for it. Without it, a run may wait at a use. See below. |
| An event | `name`, `description`, `fields` | Its name and when it comes; `fields` is a JSON Schema of the object. |
| | `asked_for` | A JSON Schema of the written value that a rule may put after the event's name. Without it, none. |
| | `answers` | The answers it takes, each with `name`, and with `params` and `main` as an action has them. No parameter of an answer is named `answer`: an answer is a record with its name in that field. Without it, the event takes none. |
| | `combine` | How the answers of several rules are joined: `"first"`, the first rule's; or a list of the answers' names, in which the one that stands earliest wins, and among rules that give that one, the first. With a list, a host may join the answers once a rule has given the answer that stands first in it, before the other rules have answered: the first is then the first of the rules that have given it by then. |
| | `within` | The seconds for which the host waits for answers. A run that has not answered by then answers nothing. Without it, the host waits. |
| | `gathers` | The name of one of its `fields`, a list, where the event says what has changed since the last one. Where a run of the rule goes on, what it lists waits for the end of it. See below. |

- **`effect`** is a list of words of the host's that say what a use does or reads outside the file. A checker lists every use of a name that has one. It gives the words no meaning. A parameter of a fact or of an action may have an `effect` too, a field of its schema beside its `type`, for what only a use with that argument does. A use that writes the argument, whatever its value, has the words of the entry and then those of its arguments, in the order of the parameters and each word once. So `cotl effects` lists `proc.run ["make"] to="log.txt"` of [`cotl run`](standard-packs.md#the-pack-proc) with `starts` and `writes`, and `proc.run ["make"]` with `starts` alone. Only a parameter itself has the field: in a schema further inside it is passed over.
- **An action whose pack does not say what it does.** An action does something, so its pack should have an `effect` for it: `[]` where a use does nothing outside the file, as one that only waits. Where the field is not there, nobody knows what a use does, and the list says so: `cotl effects` lists the use with `effect unknown` in the place of the words, also where a parameter has some. A pack whose `program` the host starts is the exception: each of its actions is listed with `starts`, since a use starts that program. `cotl check --pack FILE` without a file of cotl names each such action. A fact only reads, and one whose pack has no `effect` for it is in no list.
- **An action whose `gives` is `false`,** the schema that no value fits, never ends as done: every use of it fails, and the failure is final. An example and a run that is worked out end at such a use, as failed, where no `else` follows it. The use stands in the list of the actions that are used. In an `else` after it, `failed` is there `{code: "failed", message: MESSAGE, final: true}`, where the message is the text of the action's main argument, and empty where it has none or that is no text.
- **`of_run`** marks what a run has and no other run can have, as the one standard input of a script and a program that the run started. No action of the file that a call with `parallel` uses reaches it, by [The language: steps](steps.md).
- **`waits`** as `false` says of an action that the host has done it when the use returns, as one that only prints a line, so that no other run and no other event comes in between. The words of its `effect` say nothing of that. An action that a program does, or the source of the events, is asked for over a pipe: a run may always wait for it, and the field says nothing there.
- **`gathers`** is for an event that comes when things have changed, and lists them in the named field. Where the `mode` of a rule would pass such an event over because of a run that goes on, the event waits, and the later ones of the same name are joined to it. The rule is then set off once, as soon as the `mode` lets it and behind what waited before: the named field has the elements of all, each once and in the order in which they came, and the other fields are those of the last event.
  - Events are joined by their name alone, and not by what a rule asks them for. So no other field of such an event should depend on that.
  - Past the N of `queue N` and of `parallel N`, one event waits for each name, however many come. Until that one has set the rule off, each later event of its name is joined to it and has no run of its own, also where the queue has room again.
  - With `restart`, the elements that the ended run had are joined as well. Where an event of another name ended the run, they wait until no run of the rule goes on, and then have a run of their own. As long as events of another name keep coming before that, they stay waiting.
  - The `when` is worked out for each event as it comes, and one for which it does not hold is not joined. It is not worked out again for the joined one, which may have more elements than a `when` over the field allowed.
  - As many elements wait as a list may have at the place. The host passes over those past that, and says so once for each event that waits.
  - As the events in a `queue`, those that are joined are not kept when the host ends.
  - An event that takes answers cannot have the field, since each of its askers waits for an answer of its own.
- **A family of facts** is an entry whose name ends with `.*`, as `var.*`. It is every name that has one word in place of the `*`: a file reads `var.file` or `var.in_editor`, and the host is asked for the name as the file writes it. What the entry says holds of each of them, so they have one type. The `*` is the last word of the name and stands after one word or more, and only a fact is a family. A fact of the words before the `*`, as `var` beside `var.*`, is a fact of its own.
- A schema that names its values with `enum` or `const` and writes no `type` has the types of those values: a fact of `{"enum": ["linux", "macos"]}` is a text, and never `none`.
- **An object that names no fields.** An object whose schema has no `properties`, or empty ones, and no `additionalProperties` is any record where it is the type of a value: of a fact, an argument, an element, a field, what an action gives, and the `fields` of an event. As the `params` of a fact, an action or an answer it says that there are no arguments. An object that names `properties` takes no other field unless it has an `additionalProperties` that is not `false`, and one with `additionalProperties` as `false` takes none but those. A checker and a host hold a record to its type alike.
- **What is read of a schema** is `type`, `properties`, `required`, `additionalProperties`, `items`, `enum`, `const`, `anyOf`, `oneOf`, `minimum`, `maximum`, `minItems`, `maxItems`, `format` and `description`, and of a parameter also `effect`, which is no word of JSON Schema. Of an alternative in `anyOf` or `oneOf` only the `type` is read.
- **A bound.** `minimum` and `maximum` are the least and the greatest number that is taken, and `minItems` and `maxItems` the least and the greatest count of the elements of a list; what stands in a bound is taken itself. A bound is held where the type is: a written value outside it is `bad_arguments` when the file is read, and a computed one fails with `bad_arguments` at the use. An `int` and a `num` are compared by their value, exactly, and a `duration` by its seconds. A bound says nothing of a value of another type: where a parameter takes an `integer` or a `string`, its `minimum` holds the number alone. A pack is not read where `minimum` or `maximum` is no number, where `minItems` or `maxItems` is no whole number from 0, and where the least is above the greatest.
- **An address.** A parameter that is a string with `"format": "uri"` is an address, which the `hosts` of a place bound. Without `hosts` one that is written wrong has the warning `bad_uri` ([Places](#places)).
- **A word that is not held.** Any other word of a schema is passed over, and a value that it forbids is handed to the host, which holds its arguments to it itself. So that nobody takes such a word for held, `cotl check --pack FILE` without a file of cotl lists each of them with its place in the pack, as `exclusiveMinimum`, `multipleOf`, `minLength`, `pattern`, `uniqueItems`, `not` or `$ref`, a `format` that the language does not know, a schema as `additionalProperties`, every word beside the `type` of an alternative, and a word in whose place another is read: `anyOf` or `oneOf` beside `type`, `oneOf` beside `anyOf`, and `const` beside `enum`. `title`, `default`, `examples`, `deprecated`, `readOnly`, `writeOnly`, `$comment`, `$schema`, `$id` and a name that begins with `x-` forbid nothing, and are not listed. The check of a file of cotl says nothing of such words: the person who wrote the file did not write the pack.
- A reader ignores a field it does not know: a pack may say what only its host or a later version reads. So that its author sees a name that is written wrongly, `cotl check --pack FILE` without a file of cotl lists each field that is not read of the pack, a fact, an action, an event and an answer, with its place, and with the name that was probably meant, where there is one. A name that begins with `x-`, `$schema` and `$comment` are not listed.
- The names of two packs that a place mounts must not meet. A pack's name is not part of the names in it. A family has each of its names: no other fact of its pack has one of them, and a name of another pack that is one of them meets it.
- An answer and a fact with arguments that one place mounts must not have the same name. A host should give neither the name of a function of the language, and should have no family with arguments that holds one, as `json.*` would: the host's name comes first, and the files of that place lose the function.

### A fact or an action

What a host only reads can be a fact, or an action with `"effect": ["reads"]`. What decides is whether the host has it at hand, and not whether the use changes anything.

- **A fact is given at once.** It stands in a value or a condition, and the run stands still until the host has given it. No `retry` asks for it again, and in a `let`, an `if` or the `when` of a rule no `else` takes its failure. In a `when`, a slow fact holds up the answers of the other rules as well. A dry run reads facts as a run does, while it uses no action. So a fact is for what the host can give at once on its own machine: a state that it holds in memory, a variable of the environment, a small file of settings.
- **A stream** is the one fact that a run waits for: a `for` waits for each element. It is for a large input that comes piece by piece, as the lines of a file.
- **An action may take its time.** The host begins it, and answers when it is done; other runs go on meanwhile. Whoever writes the file can put `retry`, `wait` and `else` after it, and use it for several elements at a time with `each … concurrent N`. So a read is an action where it goes to another program or over a network, where it may block or take long, and where it needs a limit of time or another try, also if it changes nothing: a query of a database, a request to a service. The limit of time is a parameter of the action, as `within` of [`proc.run`](standard-packs.md#the-pack-proc) is.

No action stands in a condition. Where the `when` of a rule needs such data, there are three ways: the event brings it in a field; the host keeps a copy, refreshes it beside the runs, and gives the copy as a fact; or the steps use the action first, and an `if` decides.

For the same reason a pack whose actions another program does gives a file no facts but streams: [`cotl run`](run.md#packs-from-a-program) mounts its actions and its streams, and [`cotl serve`](serve.md#the-place) its events as well. A value never waits for another program, and a `for` over a stream is a step, which may.

## Places

A place is a JSON object:

```json
{"place": "guard", "level": 1, "packs": ["guard"], "only": ["branch", "tool.use"], "units": 10000}
```

| Field | Meaning |
|---|---|
| `place` | Its name, a word. |
| `level` | 1, 2 or 3. |
| `packs` | The packs that are mounted, by name. The functions are always there. |
| `only` | The names of those packs that are mounted, each a name or a beginning with `*` after it, as `pane.*`. Without it, all. A family of facts is mounted whole: `var.*` mounts it with every other name that begins with `var.`, and a shorter beginning does so as well. A name of `only` that is one name of a family, as `var.file`, and fits nothing that is mounted, is refused. |
| `keeps` | Whether the place takes `keep`, and keeps the runs that wait for when the host starts again. |
| `waits` | Whether a run of the place may wait for a time or for a change. Without it, it may. |
| `hosts` | The hosts that may be reached, each a text. A parameter that a pack declares with `"format": "uri"` takes the addresses of these alone. Without it, those of any host. See below. |
| `units`, `calls` | The limits of work of [The language: limits](limits.md). A place of level 3 may leave either out, and then has no such limit. |
| `parallel` | The most uses of calls for each element that go on at a time in a run, with `concurrent` and with `parallel` together. Without it, 1: the uses follow one another. |
| `limits` | The limits of a text, of a file, of a list, and of functions, actions and `let`s inside one another, where the place sets them [otherwise than the defaults](limits.md#setting-the-limits), lower or higher: an object with any of `text` and `file`, in bytes, `list` and `depth`. It may also have `kept`, in bytes, for what a place that keeps holds for one file. |

- **Level 1** takes a value. Of a file it takes `let`, `fn`, `example`, and the rules that have `=>` and no modifier. Anything else is an error when the file is read, `not_here`.
- **Level 2** takes steps as well: everything but what is of level 3.
- **Level 3** takes everything: `while`, and a function or an action that reaches itself. At a level below, each of the two is an error when the file is read: `not_here` for the first, and `cycle` for the second.
- A place that mounts no event takes no rule, and a place that does not keep takes no `keep`. Each is `not_here` there, whatever it names.
- **A place whose runs do not wait.** With `"waits": false`, `wait`, `wait until`, the modifiers `held` and `every` of a rule, and the `wait` of a `retry` are `not_here` when the file is read, and so they are in the files that it uses. A `retry` without `wait` tries again at once, and stays. A run then asks its host for no time. It still stops at an action of a pack until the host answers, and is kept meanwhile where the place keeps. This is for a host whose runs have no time to wait, as a game or a filter. It is another thing than the `"waits": false` of an action of a pack, which says that no run waits for that action.
- **The hosts that may be reached.** Where a place has `hosts`, a parameter that a pack declares with `"format": "uri"` takes only an address whose host is in the list; of a parameter that is a list, each element with that format is held to it. Without `hosts` there is the warning below and nothing else.
  - **An entry** is the name of a host or its IP address, and may have a port: `"api.example.com"`, `"127.0.0.1:11434"`, `"[::1]:8080"`. Without a port it takes the default port of the scheme alone, 80 for `http` and 443 for `https`, and `"127.0.0.1:*"` takes any. A port is a decimal number from 1 to 65535, in an address as well. `"*.example.com"` takes the names below that domain, at any depth, and not `example.com` itself: where both are meant, both are written. `*` stands nowhere else. A place with an entry of another form is not read.
  - **An address** begins with `http://` or `https://`. Capital and small letters are the same in the scheme and in the host. The name of a host has the ASCII letters, digits, `-`, `.` and `_`, and does not end with `.`. In square brackets stands an IPv6 address and nothing else: no `%` with a zone behind it. Capital and small hexadecimal digits are the same there. An address is not taken where `user@` stands before the host, or where it has a backslash, white space, a control character or a character outside ASCII: programs read different hosts out of these. The texts are compared. No name is looked up, and no address is worked out: `127.1` and `127.0.0.1` are two hosts.
  - **A host that is known is held to the list as the file is read.** Of a written text that is the whole address. Of one that is put together it is so where the host, with its port where one is written, and the `/`, `?` or `#` behind it stand before the first part that is computed, as in `f"https://api.example.com/repos/{repo}"` and `f"http://127.0.0.1:11434/api/{name}"`. A host that is not in the list is `not_here`, with the entries of `hosts` in the `hint`, and an address that is not taken is `bad_arguments`. The host of `f"https://api.example.com{path}"` is not known then: it may be `api.example.com.example.net`. The argument alone is looked at: an address that begins with what a `let` holds is held to the list in the run.
  - **Every other is held to it in the run,** before the host of the file begins the action or reads the fact. The use fails with `refused` where the host is not in the list, and its message names the host and nothing else of the address. It fails with `bad_arguments` where the address is not taken.
  - **The warning `bad_uri` where there is no `hosts`.** The checker has it for a written address that does not begin with `SCHEME:`, as `"api.example.com/a"`, for one with a port behind that colon, as `"localhost:8080/a"`, and for one that begins with `http://` or `https://` and is not taken. The `hint` says what is missing or too much. Of an address that is put together it goes by what is known before the first part that is computed. An address of another scheme has no warning: a pack may take one as `s3://`. The file is read as before.
  - **`hosts` bounds the addresses that go through such a parameter, and nothing else.** A host that goes on to another address while it does an action, as by a redirect, holds each of them to the same rule. Where a program goes that an action starts is not bounded. So a place that is to bound the network gives no action that starts any program.
- A name of a pack that the place does not mount is `not_here`, with the place's name.
- A host may refuse a use of a fact or of an action by its arguments. The use then fails with `refused`.

## What a host does

A host of cotl must:

1. read the files of a place by this specification, and load a file only if it has no error;
2. give each fact it mounts a value or a failure, do each action and give what it gave or a failure with a code and a message, marked final where the same call would fail again, and offer each event with its fields;
3. where it takes level 2, keep the time of `held`, `every` and `wait`, unless the place has `"waits": false`, and, at a place that keeps, keep the runs that wait and the kept values where it will find them when it starts again;
4. hold every value and every run to the limits, and give a failure with the code `limit` for those alone;
5. take the answers of the rules of an event, join them as the pack says, and act on what is left;
6. keep, for the person to see, each condition that failed and how each run ended;
7. where it ends a run, do the run's deferred steps first, within a time that it states;
8. where it does the uses of a call with `parallel` apart, do each as a run of its own at the same place, with the same files and with nothing of the run that asked but the arguments, give that run what the use gave or its failure, and end each when it ends the run. At a place that sets `units` or `calls` such a run draws on what the run that asked has left, and gets no amount of its own.

A host that begins actions by their heads, as [`cotl run`](run.md#the-command-line) does from the words of a command line, may give the checker its rule for a head. An action of the file that the host could not begin is then the warning `unfit_head`, or an error of that code where the host says so. It says of the parameter why.
