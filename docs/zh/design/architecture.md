---
title: "编译器与虚拟机"
linkTitle: "执行引擎"
weight: 30
description: "解析 cotl-core 如何一次读取生成扁平可执行 IR、推导静态类型、运行 20 字节定长寄存器字节码并与参考解释器双轨校验，以及跨重启持久化等待续体。"
---

`cotl` 由七个职责分明的 Rust crate（`cotl-core`、`cotl-std`、`cotl-rules`、`cotl-run`、`cotl-lsp`、`cotl-made` 与 `cotl`）以及驱动本站试炼场的 `cotl-wasm`、维护[性能基线](https://github.com/nowa/cotl/blob/main/bench/README.zh.md)的 `cotl-bench` 和守住 [Rust 接口承诺](../releases/compatibility.md#rust-接口)的 `cotl-compat` 组成。`cotl-core`、`cotl-rules` 与 `cotl-lsp` 全面禁用 `unsafe` 且不执行任何操作系统 I/O。

## 单次读取，五路同源投影

每份源码文件由手写递归下降解析器（最大嵌套深度 `64`，文件上限 `1 MiB`）单遍读取，并结合当前挂载点的能力包完成名称绑定、`fn` / `action` / `use` 调用环检测、挂载级别校验（Level 1 / 2 / 3）与不动点静态类型推导（`int`、`bool`、`num` 或通用 `Value`），直接生成扁平的**可执行中间表示（Form IR）**。

所有工具子命令均从同一份 Form IR 投影得出，从根源上杜绝不同环节对同一标识符产生分歧：

1. **`cotl check`** 静态诊断与内联 **`example`** 验算；
2. **`cotl effects`** 静态分析文件可能请求的宿主操作及其输入来源，给出保守上界；
3. **`cotl try`** 与 **`--dry-run --assume`** 零副作用控制流推演；
4. **`cotl lsp`** 语义高亮、悬停类型、查找引用与跨文件重命名；
5. **20 字节寄存器字节码引擎（`Engine`）**与**树遍历参考解释器（`Reference`）**。

## 定长 20 字节指令与拆箱寄存器槽位

每个纯表达式（`let`、`fn`、参数默认值）以及每个不发生等待的步骤都会被编译为一段连续的**指令序列（Row）**，每条指令固定占 20 字节（1 个操作码加 4 个 32 位操作数）。

- **双寄存器文件：** 静态推导为 `int` 或 `bool` 的变量直接在无堆分配的原生长整型槽位数组中运算（全程开启整数溢出检查）；其余值存放在 16 字节 `Value` 槽位中（字符串、列表与记录通过无环引用计数共享内存，且在唯一持有者 `strong_count == 1` 执行局部 `set` 时自动原地修改免复制）。
- **脱离原生调用栈的堆上续体（`Run`）：** 指令序列内部绝不阻塞。每当遇到宿主外部调用或时间等待（`wait`），引擎立即交出仅保存词法变量绑定与代码块游标的纯数据结构，不占用半点 C/Rust 原生机器栈帧。
- **锚定源码语法的确定性步数记账：** 步数配额（unit）严格按[资源上限](../reference/limits.md)对源码语法节点的定义计费，绝不随字节码优化器融合或消除指令而波动，确保同一份文件在不同引擎版本下的配额消耗分毫不差。

## 双解释器等价性与差分模糊测试（`Engine ≡ Reference`）

在高性能字节码引擎旁，`cotl-core` 始终并排保留了一套紧贴规范条文编写的树遍历参考解释器 `Reference`：

1. 在 cotl 自身的测试（开启 `cotl-core` 的 `checks` feature）与覆盖率引导的差分模糊测试中，每一份输入均由字节码引擎与参考解释器双轨执行；
2. 两者必须产出完全一致的值或失败码、以完全相同的顺序向宿主请求事实与动作，并记下完全相等的步数；
3. 在开启步数记账与溢出检查的前提下，这套零 `unsafe` 的纯安全 Rust 引擎在 7 项基准程序中的 6 项上快于 CPython 3.14 与 Lua 5.4 中的较快者达 **7% 至 27%**。

## 锚定源码坐标的跨重启等待持久化（`keeps`）

当开启 `--state FOLDER` 的 Level 2 宿主在 `wait`、`wait until`、`held`、`every` 或重试间隔处挂起运行时，`Run::written` 导出的并非内部字节码偏移，而是**源码文本坐标** `(行号, 列号, 变量绑定表, 文件 SHA-256)`。即便宿主升级了新版 `cotl` 二进制、内部指令编码发生变化，重启后 `Loaded::resume` 只要核对源码哈希一致，就能精确恢复等待现场。

## 工作区 Crate 一览

| Crate | 职责 | `unsafe` | 外部依赖 |
|---|---|---|---|
| `cotl-core` | 词法/语法分析、诊断与自动修复、`cotl fmt` 排版、Form IR、静态类型推导、`effects`、`examples`、20 字节虚拟机与参考解释器 | 全面禁止（`0`） | `0` |
| `cotl-std` | 标准能力包（`clock`、`env`、`file`）JSON 定义与只读事实实现 | 全面禁止（`0`） | `0` |
| `cotl-lsp` | 与传输管道解耦的 Language Server Protocol 核心状态机 | 全面禁止（`0`） | `0` |
| `cotl-rules` | 供宿主内嵌的规则调度器：事件、`held`、`every`、`mode`、应答合并与带版本号的状态 | 全面禁止（`0`） | `0` |
| `cotl-run` | `cotl run`（Level 3）与 `cotl serve`（Level 2）宿主、进程组与信号多路复用、`--state` 落盘恢复 | 仅 1 个底层 `sys` 模块 | `libc` |
| `cotl-made` | 按语法生成测试样本的生成器，供属性测试与差分模糊测试使用 | 全面禁止（`0`） | `0` |
| `cotl-wasm` | 驱动 `cotl.dev` 浏览器试炼场的零 `unsafe` 线性内存桥接层 | `0` 处 `unsafe` 块 | `0` |
| `cotl-bench` | 性能基线的测量程序：统计各类程序、文件、规则与编辑操作的指令数和堆内存，并与已记录的基线比较；不发布 | 全面禁止（`0`） | `0` |
| `cotl-compat` | 按某个版本编写、此后不再改动的宿主程序，每个兼容版本都必须能编译并运行它们；不发布 | 全面禁止（`0`） | `0` |
| `cotl` | 统一命令行工具（`run`、`serve`、`check`、`fmt`、`effects`、`try`、`describe`、`guide`、`lsp`） | 全面禁止（`0`） | 经 `cotl-run` |
