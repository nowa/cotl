---
title: "宿主架构与声明式能力包"
linkTitle: "宿主与能力包"
weight: 40
description: "解析 cotl 如何通过纯 JSON 声明的能力包（Packs）与挂载点（Places）实现语言内核与宿主环境的彻底解耦。"
---

与自带庞大全局 I/O 标准库的传统脚本语言不同，`cotl` 语言内核本身**不包含任何隐式系统调用或宿主全局变量**。负责加载和执行 `.cotl` 文件的程序称为**宿主（Host）**，宿主完全通过纯 JSON 数据声明两件事：

1. **能力包（Packs）：** 带 JSON Schema 类型的只读**事实（Facts）**、标注了副作用类别（`starts`、`writes`、`reads`、`removes`、`types`、`asks`）的外部**动作（Actions）**，以及支持类型化应答与合并策略的**事件（Events）**。
2. **挂载点（Places）：** 指定在该位置挂载哪些能力包与名称白名单（`only`）、采用哪一语言级别（Level `1`、`2` 或 `3`）、是否开启跨重启持久化（`keeps`），以及单次求值步数、调用次数与并发度上限。

由于能力包与挂载点在静态分析期完全是纯数据，**同一个 `cotl` 工具无需链接宿主二进制，即可对任意宿主的 `.cotl` 文件执行静态检查、格式化、副作用穷举、空跑推演与编辑器 LSP 智能补全**——无论是 `cotl run`、`cotl serve`、[cotty](https://nowa.im/cotty/)，还是你自己的宿主程序。

## 官方标准能力包一览

| 能力包 | 所属 Crate | 默认挂载于 | 提供的核心事实、动作与事件 |
|---|---|---|---|
| `clock` | `cotl-std` | `run`、`serve`、`cotty` | `clock.now` 当前时刻事实；`clock.tick` 周期事件与 `clock.at` 每日定点事件。 |
| `env` | `cotl-std` | `run`、`serve`、`cotty` | `env(name)` 只读环境变量查询。 |
| `file` | `cotl-std` | `run`、`serve` | `file.exists`、`file.read`、`file.list`。 |
| `files` | `cotl-run` | `run`、`serve` | `file.is_dir`、`file.stat`、`file.glob`、`file.lines`、`file.sha256`；写入与管理动作 `file.write`、`file.copy`、`file.move`、`file.remove`、`file.mkdir`、`file.temp`。 |
| `proc` | `cotl-run` | `run`、`serve` | `proc.which`、`proc.lines`；进程编排动作 `proc.run`、`proc.read`、`proc.start`、`proc.wait`、`proc.stop`。 |
| `out` | `cotl-run` | `run`、`serve` | 标准输出 `out.print` 与标准错误输出 `out.error`。 |
| `script` | `cotl-run` | `run`（`serve` 挂载路径与平台子集） | `script.path`、`script.dir`、`script.cwd`、`script.os`、`script.arch`、`script.terminal`、`script.input`、`script.lines`、`script.fail`。 |
