---
title: "cotty 终端宿主与自定义嵌入指南"
linkTitle: "cotty 与嵌入集成"
weight: 30
description: "了解 cotty 如何跨按键热路径与多 Agent 编排挂载 cotl，以及如何将 cotl 嵌入你自己的应用程序。"
---

[cotty](https://nowa.im/cotty/) 是一款集极速原生终端、跨机会话多路复用与可编程会话内核于一体的现代终端宿主，也是 `cotl` 诞生的摇篮。它直观展示了同一门语言如何通过不同挂载点（Place）同时满足苛刻的实时热路径与灵活的多步自动化。

## `cotty` 如何分级挂载 `cotl`

在 `cotty` 的用户配置目录中，`cotl` 同时工作在两个级别上：

1. **按键热路径上的 Level 1（键位绑定中的 `when` 条件）：**
   - 直接读取会话内核预先同步并缓存在客户端本地的事实（`cwd`、`job`、`program`、`state`、`alt_screen`、`panes`、`zoomed`、`var.*`）。
   - 由于 Level 1 从语法上禁止外部动作、等待与无界循环，**每次按键归属均在设备本地数十纳秒内完成判定**——不拉起子进程、不等待网络往返，绝不可能卡死键盘输入。
2. **自定义交互动作与跨会话规则中的 Level 2（`actions/*.cotl`、`rules/*.cotl`）：**
   - 自由组合键盘模态选择器（`ask.pick`、`ask.text`）、窗口分屏与浮动窗格动作（`tab.new`、`pane.split`、`popup.open`）以及多 Agent 阻塞提醒规则（`on agent held 2m …`）。
   - 在启用任何迁移配置或由 Agent 自动生成的规则前，`cotty config effects` 直接调用 `cotl-core` 的静态副作用分析器，向用户完整列出该配置可能启动的外部程序、注入的终端输入与读取的文件。

想进一步了解 `cotty` 的单次解析 QUIC 状态同步、命令级记录归档与多 Agent 协作原语，欢迎访问 [cotty 官方网站 ↗](https://nowa.im/cotty/)。

## 将 `cotl` 嵌入自有项目的两种方式

### 方式一：通过 `cotl serve --pack` 零耦合接入（`v0` 首选）

无论你的宿主程序采用 Go、Python、TypeScript、C++ 还是 Rust 编写，只要编写一份描述自身业务事件与动作的 `pack.json`，并通过标准输入输出与 `cotl serve --pack pack.json` 收发单页纸即可读懂的 JSON-lines 消息，你的用户与 AI Agent 就能立刻获得开箱即用的 `cotl check --fix`、`cotl fmt`、`cotl effects`、`cotl try` 以及 `cotl lsp --pack pack.json` 编辑器智能提示。

### 方式二：在 Rust 或 WebAssembly 中直接链接 `cotl-core`

由于 `cotl-core` 采用 `MIT OR Apache-2.0` 双许可开源、全面禁用 `unsafe` 且零第三方依赖，Rust 应用（包括本站首页的浏览器 WebAssembly 试炼场）可直接将其作为纯内存状态机嵌入：

1. 使用 `Place::from_json` 与 `Pack::from_json` 加载挂载点与能力包（或在 `build.rs` 中通过 `cotl_core::ready` 预生成零解析开销的 Rust 构造代码）；
2. 构建 `Host::new(place, packs)` 并通过 `cotl_core::load` 编译用户源码；
3. 按需调用静态副作用提取（`loaded.effects(&host)`）、Level 1 纯值极速求值（`loaded.compute(name, &mut facts, &zone)`）或非阻塞推进 Level 2/3 状态机（`run.go(reply, &mut facts, &zone)`）。

*（注：在 `0.x` 演进阶段，`cotl-core` 的内部 Rust 接口暂不承诺跨预发布版本冻结；语言语法与协议的每次修订均完整记录于 [RFC 0017](../rfcs/0017-a-language-for-rules-and-steps.md)。）*
