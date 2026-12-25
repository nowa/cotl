---
title: "编写第一条规则"
linkTitle: "第一条规则"
weight: 20
description: "编写一条响应其他程序输出的规则，在不启动该程序的情况下测试它，再让它常驻运行。"
---

脚本运行一次就结束，规则则一直驻留：它指定一个事件，事件每到来一次，步骤就执行一次。本页为一个输出机器温度的程序编写规则。

## 1. 编写规则

将以下内容保存为 `heat.cotl`：

```cotl
place serve lines temperature

# Says it once when a machine has been hot for five minutes.
on temperature held 5m when event.celsius > 80 {
  out.print f"{event.host} is at {event.celsius} degrees"
}
example {event: {host: "web-1", celsius: 84}} gives ["out.print"]
example {event: {host: "web-1", celsius: 61}} gives []
```

- `place serve lines temperature` 声明文件在哪里运行：由 `cotl serve` 运行，其他程序输出的每一行都是一个名为 `temperature` 的事件。
- `held 5m` 表示条件持续成立五分钟后才执行步骤，不需要自己写计时器或变量。
- 两行 `example` 写明了两种事件各应产生什么结果，每次读取文件时都会检查。

## 2. 不启动其他程序就能检查

```sh
cotl check heat.cotl
cotl try --event '{"host": "web-1", "celsius": 84}' heat.cotl:4
```

`cotl check` 读取文件并检查两个示例。`cotl try` 针对一个事件推演这条规则，并打印它会执行的操作：

```text
on temperature: set off
when event.celsius > 80
heat.cotl:5: out.print "web-1 is at 84 degrees"
gives none
```

推演时不会真正输出这句话，也不会实际等待。

## 3. 运行规则

`--` 之后的程序每行输出一个 JSON 对象，例如 `{"host": "web-1", "celsius": 84}`：

```sh
cotl serve heat.cotl -- ./temperatures
```

如果希望重启后继续计算这五分钟，就指定一个状态目录：`cotl serve --state ~/.local/state/heat heat.cotl -- ./temperatures`。

## 接下来读什么

- [编写规则](../guide/rules.md)：时钟事件、保留值，以及可以接收应答的事件源。
- [测试与空跑](../guide/testing.md)：示例、`cotl try` 与 `cotl effects`。
- [规则与事件](../reference/rules.md)：规则中每个关键字的行为。
