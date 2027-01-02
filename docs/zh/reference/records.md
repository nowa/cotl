---
title: "用 record 声明记录的字段"
linkTitle: "记录声明"
weight: 35
group: language
description: "文件如何声明记录有哪些字段，以及如何按声明读取一个值。"
---

文件经常读取别人写出的数据：服务的应答、设置、事件带来的内容。文件顶层的 `record` 声明这样一个值有哪些字段，数据在读入时按声明核对一次，此时还没有用它做任何事。

```cotl
# A release of a repository, as the service gives it.
record release {
  tag_name: text,
  draft: bool,
  # The notes. The service may leave them out, or give null.
  body: text = none,
  assets: [asset] = [],
}

record asset { name: text, size: int }

# How many bytes the files of a release have.
fn size_of(r: release) = sum([a.size for a in r.assets])

example release(json.parse('{"tag_name": "v1", "draft": false, "id": 7}')) gives {tag_name: "v1", draft: false, body: none, assets: []}
example size_of(json.parse('{"tag_name": "v1", "draft": false, "assets": [{"name": "a", "size": 3}]}')) gives 3
example release(json.parse('{"tag_name": "v1"}')) fails {code: "bad_input"}
example release(json.parse("[1, 2]")) ?? none gives none
```

- **声明的名称就是函数。** `release(x)` 按声明读取 `x`，返回一个记录，或者失败。它只接受一个值，不写参数名。若照其他语言构造记录的写法写成 `release(draft=true)`，报 `bad_arguments`，并附带改为 `release({draft: true})` 的 `fix`。
- **返回的记录**恰好包含声明的字段，次序与声明相同。它与其他记录没有区别：`kind` 返回 `"record"`；字段相同的记录相等，与由哪个声明读取无关；可以照常用 `set` 修改。
- **字段不存在或为 `none` 时，** 取 `=` 之后的值，与 `x.size ?? 0` 的结果相同。没有写默认值时读取失败；只有字段存在且类型为 `any` 时除外，因为 `any` 接受 `none`。因此读取之后，每个声明的字段都存在；只有写了 `= none` 或类型为 `any` 的字段才可能是 `none`。
- **没有声明的字段**会被去掉。服务以后增加字段，这里的结果不变。被读取的原值不受影响。
- **字段的类型**必须写出，可用的类型与形参相同，接受的值也相同，不做转换：`"3"` 不是 `int`。名称不是标识符的字段加引号书写：`"content-type": text`。同一声明中字段不能重名，加不加引号视为同名，否则报 `syntax`。
- **`=` 之后的默认值**必须直接写出：文本、数字、时长、字节序列、`true`、`false`、`none`，或由它们组成的列表与记录。写名称、函数、运算符或 `f"…"` 报 `syntax`。默认值在加载文件时按类型读取：类型是 `record` 声明时，此时就补齐它自身的默认值，多出没有声明的字段报警告 `no_field`。因此读取的结果只取决于 `x`。
- **用作类型。** 凡是写类型的位置都可以写声明的名称：形参 `r: release`，字段 `owner: person`。这样的形参会按声明读取传入的值，函数或动作内部得到的就是读取的结果，调用方省略的字段也已补齐。不符合声明时与其他形参一样报 `bad_arguments`。
- **`[TYPE]`** 用于形参或字段，表示每个元素都符合该类型的列表：`[int]`、`["open" | "closed"]`、`[release]`。每个元素的读取方式与单个值相同。`list` 表示元素任意的列表，因此 `[any]` 报 `syntax`，并附带改为 `list` 的 `fix`。`[text]` 与 `words` 接受的值相同，但命令行给两者传值的方式不同（见 [命令行解析](run.md#命令行解析)）。
- **失败。** `release(none)` 以 `not_there` 失败。其他不符合声明的情形一律以 `bad_input` 失败：值不是记录、缺少字段、字段或元素的类型不符。因此只要文本里不是一个符合声明的 release，`release(json.parse(t)) ?? none` 就得到 `none`。字段按声明的次序核对，失败信息指出第一处不符合的位置：`` `release`: `assets[3].size` is a text, and takes an int ``。
- **时间、时长与字节序列。** JSON 没有这三种值，因此 `json.parse` 的结果不可能符合类型为 `time`、`duration` 或 `bytes` 的字段。应声明为 `published_at: text`，再用 `time.parse(r.published_at)` 读取；诊断项与失败信息都会这样提示。宿主启动动作时传入的实参不同：它们在任意深度都按类型读取，规则与[值与 JSON 的双向映射](values.md#取值范围文本与-json)一致，因此无论在字段中还是在形参中，RFC 3339 文本得到时间，表示秒数的数字得到时长，base64 文本得到字节序列。
- **声明不能表达的内容。** 声明不写取值范围、长度与模式，这些用 `if r.size < 0 { fail "…" }` 判断。声明没有类型参数，也不能沿用另一个声明的字段。声明不能直接或间接包含自身，否则报 `cycle`；树状数据在继续向下的位置使用类型为 `record` 或 `list` 的字段。
- **名称**与函数名一样属于文件，可以在声明之前使用。其他文件在 `use` 之后以 `lib.release(x)` 与 `r: lib.release` 使用它；以 `_` 开头的仅供本文件使用。名称不能是内置的类型名。后面带点的词不按内置类型名解析：写了 `use "time.cotl" as time` 之后，`time.window` 就是那个文件中的声明。它可以与内置函数同名，此时本文件不再能使用那个函数，与自定义函数同名时的规则相同，因此语言新增内置函数不会使已有文件失效。以后新增的类型名排在文件自身的名称之后查找，也是这个原因。
- **说明**取自声明正上方的注释；字段的说明取自该字段正上方的注释。

## 几种记录之一与 match

外来数据常常是几种情形之一：一次变更可能是新增、删除或改名文件。带 `=` 的 `record` 写明一共有哪几种，`match` 为每一种各写一支。

```cotl
record added { kind: "added", path: text, lines: int = 0 }
record removed { kind: "removed", path: text }
record renamed { kind: "renamed", from: text, to: text }
record change = added | removed | renamed

fn said(c: change) = match c {
  added => f"+ {c.path} ({c.lines})"
  removed => f"- {c.path}"
  renamed => f"{c.from} -> {c.to}"
}

example change({kind: "added", path: "a.txt"}) gives {kind: "added", path: "a.txt", lines: 0}
example said({kind: "removed", path: "a.txt"}) gives "- a.txt"
example change(json.parse('{"kind": "copied"}')) fails {code: "bad_input"}
```

- **可以写的名称**是两个或更多用花括号声明字段的 `record`，可以来自本文件或它 `use` 的文件。名称本身也用 `=` 声明时，报 `syntax`。
- **标签**用来区分各种记录：它是每一种都有的字段，类型是一个或几个写明的文本，且任何一个文本只属于其中一种。有几个这样的字段时，取第一种记录里排在最前的那个。一个也没有时，声明报 `syntax`，信息写明各种记录分别缺什么。标签不能写默认值。
- **收下尚未认识的种类。** 最后一种的标签类型可以写成 `text`：`record other { kind: text }`。标签不属于其他各种的值都按它读取，因此服务可以增加种类；不写它，新的种类会被拒绝。写在它之后的记录永远读不到，在其名称处报警告 `never_equal`。
- **`change(x)`** 先看标签，再按对应的记录读取 `x`，结果与 `added(x)` 相同，除声明的字段外没有别的内容。`change(none)` 以 `not_there` 失败。值不是记录、没有标签、标签不在其中，或字段不符时，以 `bad_input` 失败，信息只针对那一种：`` `change`: `kind` is "copied", and takes "added", "removed" or "renamed" ``。
- **用作类型。** 凡是能写其他 `record` 名称的位置都能写它：`c: change`、`[change]`、字段。
- **对这样的值知道什么：** 它是其中一种。在 `match` 之外，可以读取各种都有的字段；读取只有一部分才有的字段报 `no_field`，`hint` 提示改用 `match`；读取哪一种都没有的字段同样报 `no_field`。

**`match`** 计算一个值，执行第一个相符的分支。用作值时，每一支写 `=> 值`，结果就是该支的值；用作步骤时，每一支写一个块或 `pass`。分支有三种写法：

- **记录：** `added`，或并列几种 `added | renamed`。在这一支里，已知该值是其中之一，因此可以读取它们都有的字段，不能读取别的字段。这要求被判断的是一个名称或它的字段，例如 `c`、`e.change`；在步骤中，`set` 给该名称赋了新值之后不再成立。各支可以按任意次序书写：`other` 一支只接收标签不属于其他各种的值。
- **写明的值：** `"open" | "closed"`、`1 | 28`、`x"01" | x"02"`、`1s`、`true`、`none`，按 `==` 比较，因此 `1` 与 `1.0` 相符。有一支写了 `none` 时，在其他各支里已知该值不是 `none`。写列表、记录、带值的文本或正则报 `syntax`，`hint` 提示改用 `if`。
- **`else`，** 接收前面各支都不相符的值，只能写在最后。

加载时核对以下几点：

- **每个可能的值都有对应的分支。** 缺少时报错误 `missing_case`，`hint` 写明缺哪些值，以及对应的分支怎样开头。它不附带 `fix`：缺的那种怎样处理要由作者决定，自动填入一支只会掩盖问题。以下情况可以不写 `else`，因为取值是封闭的：已知是某个声明的几种记录之一；`bool`；形参或声明字段的类型是写明的几个文本，字段可能为 `none` 时也要写出 `none`。其他情况必须写 `else`。
- **能力包声明的取值**在这里也只用于诊断，不当作已经证实，因此要写 `else`。
- **永远不会执行的分支**报警告 `never_equal`：类型中没有的值、前面已经写过的值，以及各种取值都已写出之后的 `else`。
- **按记录名写分支时，** 被判断的值必须已知是用包含该名称的声明读取的，否则报 `bad_kind`，`hint` 提示先读取：`let c = change(c)`。用 `set` 改过名称内部的某处之后也是如此。
- **两种位置的写法用反时**报 `syntax`。在步骤位置写 `added => index.put c.path`，`fix` 改为 `added { index.put c.path }`；在值的位置写 `added { c.path }`，花括号内是一个值时，`fix` 改为 `added => c.path`，是步骤时只给 `hint`。

`match` 的步数按找到相符分支之前所做的比较计算，被判断的值只计算一次。

## 整体读取的列表

服务返回的数据常常整体就是一个列表，出错时却返回一个记录。`record NAME = [TYPE]` 按类型读取整个列表：

```text
record review { user: text, state: text = "open" }
record reviews = [review]

fn open(answer) = [r.user for r in reviews(answer) ?? [] where r.state == "open"]

example open([{user: "a"}, {user: "b", state: "closed"}]) gives ["a"]
example open({message: "Not Found"}) gives []
example reviews(json.parse('[{"user": 3}]')) fails {code: "bad_input"}
```

- **方括号里的类型**与形参、字段的 `[TYPE]` 相同：`record` 声明、几种记录之一、内置类型、写明的几个文本，或者再套一层列表。写 `[any]` 报 `syntax`，因为它没有说明元素是什么。
- **`reviews(x)`** 依次读取每个元素，返回一个列表。元素的读取方式与 `review(x)` 相同：补齐省略的字段，去掉没有声明的字段。
- **失败的方式与记录相同。** `reviews(none)` 以 `not_there` 失败；值不是列表，或者某个元素不符合类型，以 `bad_input` 失败，信息中指出位置：`` `reviews`: `[3].user` is an int, and takes a text ``。因此 `reviews(x) ?? []` 能处理不是列表的应答。`[review(r) for r in x]` 则不能：把记录当作列表遍历以 `wrong_kind` 失败，这表示程序写错了。
- **用作类型时，** 名称可以出现在写类型的任何位置：形参 `all: reviews`、字段的类型、另一个列表的元素。命令行给这种形参传值的方式与 `[TYPE]` 相同（见 [命令行解析](run.md#命令行解析)）。
- **运行前已知的内容**与 `[TYPE]` 相同：按上面的声明，`reviews(x)[0].usr` 报 `no_field`。
- **不能出现在 `a | b` 中，** 也不能作为 `match` 的一支：这两处判断的是记录的标签，列表没有标签。写了报 `syntax`。
- **不能直接或间接包含自身，** 与记录相同，否则报 `cycle`。
