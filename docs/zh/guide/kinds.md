---
title: "处理多种类型的数据"
linkTitle: "多种类型的数据"
weight: 46
description: "数据是几种情形之一时怎样读取，怎样用 match 为每一种各写一支，以及新增一种时怎样得到提示。"
---

服务发来的数据常常共用一个名称，却有好几种：一条消息可能是推送、发布或评论，各有各的字段。本页先声明有哪几种，再为每一种写处理步骤，最后说明服务新增一种时会怎样。

## 声明有哪几种

为每一种写明需要的字段，以及用来区分它们的文本，再给它们起一个共同的名称：

```cotl
record push { event: "push", branch: text, commits: int }
record release { event: "release", tag: text, draft: bool = false }
record comment { event: "comment", author: text, body: text = "" }
record message = push | release | comment

example message(json.parse('{"event": "push", "branch": "main", "commits": 2, "id": 7}')) gives {event: "push", branch: "main", commits: 2}
example message(json.parse('{"event": "push", "branch": "main"}')) fails {code: "bad_input"}
```

`message(x)` 先看 `event`，再按对应的记录读取 `x`，都不符合时失败。读取之后，任何步骤都不必再检查字段是否存在。

## 为每一种各写一支

```cotl
record push { event: "push", branch: text, commits: int }
record release { event: "release", tag: text, draft: bool = false }
record comment { event: "comment", author: text, body: text = "" }
record message = push | release | comment

# One line for a log.
fn line_of(m: message) = match m {
  push => f"{m.commits} new on {m.branch}"
  release => f"{m.tag} is out"
  comment => f"{m.author} says: {m.body}"
}

example line_of({event: "release", tag: "v2"}) gives "v2 is out"

# Tells of each message that stands on a line of the input.
action main() {
  for line in lines(script.input) {
    let m = message(json.parse(line))
    match m {
      push { if m.branch == "main" { out.print line_of(m) } }
      release { if not m.draft { out.print line_of(m) } }
      comment pass
    }
  }
}
```

- 在 `push` 一支里，`m` 具有推送的字段；在这里写 `m.tag`，运行之前就会报错。
- 用作步骤时，每一支写一个块；不需要处理时写 `pass`。
- 处理方式相同的几种可以并在一支：`push | release => …`。

## 新增一种时

把新的记录加进声明，再运行 `cotl check`：

```text
report.cotl:9:25: error missing_case: no part of this `match` has `fork`
    hint: its part is written `fork => VALUE`
```

凡是漏掉它的 `match` 都会逐一列出。最后一支写成 `else` 时则没有提示，因为 `else` 也会接收新的种类。所以应当逐一写出各种，只有在其余各种无论是什么都同样处理时才写 `else`。

服务也可能先发来你还不认识的种类。这时 `message(x)` 会失败，可以用步骤之后的 `else` 或 `??` 处理。如果想直接略过这样的消息，就让最后一种记录接收其他所有文本：

```cotl
record push { event: "push", branch: text }
record other { event: text }
record message = push | other

fn branch_of(m: message) = match m { push => m.branch; other => none }

example branch_of(message(json.parse('{"event": "star", "by": "x"}'))) gives none
```

## 不是记录的值

分支也可以写明具体的值，按 `==` 比较：

```cotl
fn said_of(code: int) = match code {
  0 => "done"
  1 | 2 => "wrong use"
  130 => "stopped by a key"
  else => f"failed with {code}"
}

fn mark(state: "open" | "closed") = match state { "open" => "[ ]"; "closed" => "[x]" }

example said_of(2) gives "wrong use"
example mark("closed") gives "[x]"
```

`int` 可以是任何整数，所以 `said_of` 必须有 `else`。`state` 的类型写明了全部文本，所以 `mark` 不需要；以后类型中多出第三个文本时，这里也会得到提示。

需要正则、范围或大小比较时写 `if`：`match` 用于取值可以逐一列出的选择。

检查器具体核对什么、怎样提示，见[几种记录之一与 match](../reference/records.md#几种记录之一与-match)。
