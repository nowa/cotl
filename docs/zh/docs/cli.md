---
title: "cotl 命令行工具手册"
linkTitle: "命令行手册"
weight: 20
description: "cotl 二进制全部子命令、选项开关、JSON 输出结构与退出状态码的完整参考。"
---

语言检查器、格式化器、副作用分析器、语言服务器以及两个标准运行宿主全部集成在单一二进制 `cotl` 中。

## 子命令详解

### `cotl run`

```text
cotl run [--dry-run [--assume NAME=VALUE]…] [--trace] [--place FILE]
         [--parallel threads|processes|turns] FILE [WORD …]
```

以 Level 3 脚本宿主运行 `FILE`（[RFC 0018](../rfcs/0018-cotl-run-a-host-for-everyday-scripts.md)）。`FILE` 之前的选项归 `cotl run` 解析，`FILE` 之后的全部参数按 `action main(...)` 签名解析（若无 `main`，则将首个词作为公开子命令名）。

- `--dry-run`：不执行任何真实外部动作，仅推演控制流；配合 `--assume` 注入模拟返回值（按 `cotl` 字面量书写，如 `--assume proc.read='"v1.2"'`）。
- `--trace`：在每次调用宿主动作前向标准错误打印 `FILE:LINE: CALL`。
- `--place FILE`：使用自定义挂载点 JSON 文件收紧脚本允许访问的能力子集。

### `cotl serve`

```text
cotl serve [--dry-run [--assume NAME=VALUE]…] [--trace] [--json] [--place FILE]
           [--state FOLDER] [--lines NAME | --pack FILE] FILE …
           [-- PROGRAM [ARGUMENT …]]
```

常驻运行，监听系统时钟与 `--` 后事件源程序 `PROGRAM` 的输出并触发规则（[RFC 0019](../rfcs/0019-cotl-serve-a-host-for-rules.md)）。

- `--lines NAME`：将 `PROGRAM` 输出的每一行作为名为 `NAME` 的事件（若为 JSON 对象则直接展开字段，否则放入 `{line: TEXT}`）。
- `--pack FILE`：加载能力包定义，并与 `PROGRAM` 通过双向 JSON-lines 协议收发事件、应答与动作调用。
- `--state FOLDER`：开启状态持久化（`keeps`），将 `keep` 变量与等待中的运行落盘，跨重启自动续跑。

### `cotl check`

```text
cotl check [--json] [--fix] [--place FILE] [--pack FILE]… [--lines NAME] FILE …
```

按文件首行声明的 `place`（或命令行指定挂载点）检查语法、名称与类型，并自动计算所有内联 `example` 断言。加 `--fix` 时最多迭代 8 轮将确定性错误修复写回文件（仅含警告且可正常装载的文件不会被改写）。

### `cotl fmt`

```text
cotl fmt [--check] FILE …
cotl fmt [--check] -
```

将文件重写为语言唯一的规范缩进与行内间距排版（[RFC 0021](../rfcs/0021-cotl-fmt-one-layout-for-a-file.md)）。`--check` 仅检查不落盘：发现未排版文件退出码为 `1`，语法错误退出码为 `2`。

### `cotl effects`

```text
cotl effects [--json] [--place FILE] [--pack FILE]… [--lines NAME] FILE …
```

静态列出文件中每个公开动作与每条规则可能触达的全部外部副作用（`starts`、`writes`、`reads`、`removes`、`prints` 等），附带源码字面参数、单轮最大调用次数（`at most N`）及 `deferred` 标记。

### `cotl try`

```text
cotl try [--json] [--place FILE] [--pack FILE]… [--lines NAME]
         [--event JSON] [--assume NAME=VALUE]… FILE:LINE
```

针对指定行上的单个动作或规则进行零副作用沙箱推演，完整打印规则是否触发、`when` 条件读取了哪些事实、将依次发起哪些调用、更新了哪些 `keep` 变量以及最终返回值或错误。

### `cotl describe`、`cotl guide`、`cotl lsp`

- `cotl describe [--json] [function [NAME] | place [run | serve] | fact NAME | action NAME | event NAME]`：输出语言版本、内置函数签名或挂载点详情。
- `cotl guide [language | run | serve | moving]`：在终端直接输出内置 Markdown 指南。
- `cotl lsp`：通过标准输入输出启动 Language Server Protocol 服务（[RFC 0020](../rfcs/0020-cotl-in-an-editor.md)）。

## 退出状态码

| 退出码 | 含义 |
|---|---|
| `0` | 成功（静态检查无错误、格式已规范、脚本或空跑正常完成）。 |
| `1` | 检查或运行期失败（`check` 发现错误、`fmt --check` 发现格式差异、`try` 规则未触发或脚本抛出未捕获 `fail`）。 |
| `2` | 命令行参数错误或运行前装载失败——未对外部环境执行任何操作。 |
| `1..255` | `cotl run` 中外部子进程失败且未被 `else` 捕获时透传该子进程退出码。 |
| `128 + N` | 被 Unix 信号 `N` 终止。 |
