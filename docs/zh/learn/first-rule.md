---
title: "编写第一条规则"
linkTitle: "第一条规则"
weight: 20
description: "编写一条响应其他程序输出的规则，在不启动该程序的情况下测试它，再让它常驻运行。"
---

脚本运行一次就结束，规则则一直驻留：它指定一个事件，事件每到来一次，步骤就执行一次。本页为一个输出室内温度的程序编写规则。

## 1. 编写规则

将以下内容保存为 `heat.cotl`：

```cotl
place serve lines temperature

# The newest temperature: it is still there when the event is over.
keep celsius = 0

on temperature { set celsius = event.celsius }

# Says it once when it has been hot for five minutes.
on temperature held 5m when celsius > 80 {
  out.print f"it is {celsius} degrees"
}
example {celsius: 84} gives [{"out.print": {text: "it is 84 degrees"}}]
example {celsius: 61} gives []
```

- `place serve lines temperature` 声明文件在哪里运行：由 `cotl serve` 运行，其他程序输出的每一行都是一个名为 `temperature` 的事件。
- `keep celsius = 0` 声明一个保留值，它在事件之间一直存在。每收到一次温度，第一条规则就更新它。
- `held 5m` 表示条件持续成立五分钟后才执行步骤，不需要自己写计时器。这段时间内温度一旦降下来，条件就不再成立，不会输出任何内容。
- 条件读取的是保留值，而不是 `event.celsius`。事件的内容不会再变，只看事件的条件永远不会失效，`cotl check` 会对此给出警告。
- 两行 `example` 写明了两种温度各应产生什么结果，每次读取文件时都会检查。

## 2. 不启动其他程序就能检查

```sh
cotl check heat.cotl
cotl try --event '{"celsius": 84}' --assume celsius=84 heat.cotl:9
```

`cotl check` 读取文件并检查两个示例。`cotl try` 针对一个事件推演第 9 行的规则，`celsius` 取 `--assume` 给出的值，并打印它会执行的操作：

```text
on temperature: set off
when celsius > 80
read celsius = 84
used 4 of 10,000,000 units
heat.cotl:10: out.print "it is 84 degrees"
gives none
used 7 of 10,000,000 units, 1 of 10,000 calls
```

推演时不会真正输出这句话，也不会实际等待。

## 3. 运行规则

`--` 之后的程序每行输出一个 JSON 对象，例如 `{"celsius": 84}`：

```sh
cotl serve --state ~/.local/state/heat heat.cotl -- ./temperatures
```

`--state` 之后的目录保存保留值，也保存这五分钟的进度：重启后会接着计时。

## 接下来读什么

- [编写规则](../guide/rules.md)：时钟事件、保留值，以及可以接收应答的事件源。
- [测试与空跑](../guide/testing.md)：示例、`cotl try` 与 `cotl effects`。
- [规则与事件](../reference/rules.md)：规则中每个关键字的行为。
