---
title: "版本"
linkTitle: "版本"
weight: 50
description: "cotl 各版本的变化。"
---

cotl 尚未发布第一个稳定版。每个版本对应[仓库](https://github.com/nowa/cotl)中的一次提交，`cotl version` 会打印当前安装的版本。第 1 版之前哪些内容仍可能变化，见[兼容性](compatibility.md)。

## 0.1.0-alpha.33

2026 年 12 月 25 日。

### 修复

- **调用不再等待不可能到来的应答。** 在 `cotl serve` 中，事件源的应答超出挂载点上限，或者应答所在的行超过单个文本的上限、不是 UTF-8 时，那次调用会一直等下去；现在它会以 `limit` 或 `not_text` 失败。能力包的程序或遵循协议的事件源已经退出、而它启动的进程仍占着输出时，等待中的调用会立即以 `refused` 失败。
- **一行无效内容只影响一次调用。** 此前，能力包的程序写出一行过长或不是文本的内容，会让所有正在等待的调用失败；现在宿主会从这一行的开头读取调用编号。
- **只含程序能力包的挂载点，`cotl effects` 会显示 `starts`。** 如果环境文件只列出带 `program` 的能力包，现在按 `cotl run` 读取。此前，清单在这种情况下既不显示每次调用都要启动程序，也不显示启动哪个程序。规则见[命令行](../reference/cli.md)。

## 0.1.0-alpha.32

2026 年 12 月 25 日。

### 修复

- **用 `each` 和 `concurrent` 或 `parallel` 调用另一个文件的动作。** 从第二个元素起，这次调用的参数和 `where` 条件可能按另一个文件的指令计算，结果是传入错误的值，或者出现从程序文本看不出原因的失败。现在始终按发起调用的文件计算。从第一个公开版本起，各版本都有这个缺陷。

## 0.1.0-alpha.31

2026 年 12 月 25 日。

### 工具新增

- **`cotl effects` 保留参数中写明的每一部分。** `proc.run ["git", "tag", tag]` 现在显示为 `proc.run ["git", "tag", …]`；此前只显示 `proc.run …`，看不出启动的是哪个程序。文本、列表、记录以及用 `+` 相接的内容都会保留写明的部分；只由一条 `let` 给出的名称，按这条 `let` 写明的内容显示。使用 `--json` 时，新增的 `shape` 字段给出同样的内容，供程序读取。规则见[命令行](../reference/cli.md)。

## 0.1.0-alpha.30

2026 年 12 月 25 日。

### 语言新增

- **`use` 之后的 `only`。** `use "report.cotl" as report only ["file.read", "out.*"]` 限定当前文件经由另一个文件可以用到哪些事实与动作。加载文件时，取用的内容连同它触及的一切都按列表检查；触及列表之外的名称就报 `not_here`，并写明是哪一个、位于何处。因此，某个库在新版本中开始启动程序时，不会再悄无声息。规则见[文件](../reference/files.md#only)。

## 0.1.0-alpha.28

2026 年 12 月 25 日。

### 修复

- **`cotl effects` 会列出形参默认值中的读取。** 调用时省略参数，`fn load(path, text = file.read(path))` 就会读取文件，`action main(key = env("KEY"))` 就会读取环境变量，此前这两处都没有列出。

## 0.1.0-alpha.27

2026 年 12 月 25 日。

### 工具新增

- **由外部程序提供的能力包。** 脚本可以使用外部程序提供的动作，程序遵循 `cotl serve` 的协议：首行 `place run pack "db.json"` 指定能力包，包文件写明程序。首次调用时启动程序，运行结束时一并结束，因此整个脚本可以共用一个数据库连接。规则见[由外部程序提供的能力包](../reference/run.md#由外部程序提供的能力包)。
- **`cotl run --pack FILE`** 在命令行上指定这类能力包；`cotl effects` 会在每处相关调用后列出所启动的程序。

### 变更

- **`--place FILE` 可以收窄以 `place run` 或 `place serve` 开头的文件。** 此前会报错。
- **经由符号链接运行的脚本**，首行写明的文件改为在脚本真正所在的目录中查找，与 `use` 一致。

## 0.1.0-alpha.25

2026 年 12 月 25 日。

### 工具新增

- **`cotl describe FILE`** 列出一个文件可供其他文件引用的动作、函数和 `let`，包括参数、可能的返回值类型和上方的注释，不运行文件中的任何内容。加上 `--json` 可供程序读取。

## 0.1.0-alpha.24

2026 年 12 月 25 日。

### 语言新增

- **其他进制的数字。** 整数可以写成 `0xff`、`0o755`、`0b1010`，相邻两位数字之间可以用 `_` 隔开，例如 `1_000_000`。
- **位运算。** `bit.and`、`bit.or`、`bit.xor`、`bit.not`、`bit.left`、`bit.right` 处理 `int` 的 64 个二进制位；`bit.left` 移出最高位的部分会被舍弃。
- **`leading_zero` 警告。** 用于 `0755` 这样的数字：它的值是 755，与 shell 的读法不同。

## 0.1.0-alpha.23

2026 年 12 月 25 日。

### 语言新增

- **CSV。** `csv.parse(t)` 以第一行为字段名，把每行读成记录；`csv.rows(t)` 把每行读成列表；`csv.text(list, columns=[…])` 把记录或列表写成 CSV。读到的字段都是文本，可用 `sep` 指定其他分隔符；某行的字段数不对时报错，并指出是哪一行。
- **TOML。** `toml.parse(t)` 把 TOML 1.1.0 文本读成记录，`toml.text(record)` 把记录写成 TOML，写出的内容也能由只支持 TOML 1.0.0 的程序读取。

## 0.1.0-alpha.21

2026 年 12 月 25 日。

### 变更

- **列表元素的类型在运行前检查。** 先写 `let cmd = ["echo", [1, 2]]`，再写 `proc.run cmd`，读取文件时就会报错；此前要到执行这一步时才失败。
- **`shell.seen` 会以 `limit` 失败：** 文本中由 shell 执行的内容嵌套超过 8 层时不再继续解析。此前它会直接漏掉更深处的调用，而且不作提示。

### 修复

- `shell.seen` 能找到更多调用：位于 `"${x%'"'}"` 或 `case` 分支的 `)` 之后的调用，反引号中嵌套的反引号里的调用，文本调用了 shell 时由 `echo` 与 `printf` 输出的命令，以及由 `trap` 稍后执行的命令。此前，拒绝 `git push -f` 的规则会放过这些写法。

## 0.1.0-alpha.16

2026 年 12 月 25 日。

### 变更

- **`--dry` 改名为 `--dry-run`，** `cotl run` 与 `cotl serve` 均已更改，工具不再接受旧名称。
- **运行前能发现更多错误。** `cotl check` 会沿着变量、函数、循环、事实和返回值推断类型，并报告不可能成立的用法，例如把 `wait 5s` 写成 `wait 5`。以前这样的文件可以加载，执行到那一行才失败。

### 语言新增

- 类型 `words`，表示元素全是文本的列表。它作为动作的最后一个参数时，会接收命令行上剩下的所有词，包括以短横线开头的词。
- `{(key): value for x in xs}`，由列表生成记录。
- 函数 `floor`、`ceil`、`pow`、`pad` 与 `shell.quote`；`text` 增加 `digits` 与 `whole` 参数，`int` 可以指定进制。
- 内置函数的参数除必填的首个参数外，都可以按名称传入：`replace(t, old="-", new="+")`。
- `event_name`，在监听多个事件的规则中说明触发它的是哪一个事件。

### 宿主新增

- `proc.run` 增加 `from`、`errors_to`、`inherit_env`，以及 `output="keep"` 与 `errors="keep"`。
- `proc.write` 向以 `input_open=true` 启动的程序写入内容，`proc.lines` 增加 `idle` 参数。
- 事实 `script.tool`，以及 `file.stat` 的 `follow` 参数。
- `cotl serve --dry-run` 支持 `--assume`。

### 修复

- `shell.seen` 能够找到 here-document 之后的调用。

## 0.1.0-alpha.1

2026 年 12 月 21 日。首个公开版本，包括语言本身、`cotl run`、`cotl serve`、`cotl check`、`cotl fmt`、`cotl effects`、`cotl try`、`cotl lsp`，以及对 Neovim、VS Code、Zed、Vim 和 Emacs 的支持。
