---
title: "cotl"
description: "一门轻量、可嵌入的脚本与自动化语言，面向日常脚本、常驻规则与 Agent 工作流，在运行前即可静态看清每一步外部副作用。"
---

**cotl**（读作 “cottle”）是一门基于 `MIT OR Apache-2.0` 双许可开源的轻量、可嵌入脚本与自动化语言，面向日常脚本、常驻规则与 Agent 工作流，在执行第一步之前即可静态看清每一步外部副作用。

`cotl` 最初为多 agent 跨机终端宿主 [cotty](https://nowa.im/cotty/) 而打造，但语言内核在设计之初便与具体宿主彻底解耦，可独立运行于 Linux、macOS 与 WebAssembly。

## 核心公理

1. **纯值计算与外部步骤严格正交（`Value ∩ Step = ∅`）。** 值（`let`、`fn`、`when`）只做计算、不产生任何副作用；步骤调用宿主动作（`action`），且动作名必须在源码中字面写明、绝不由运行期计算得出。
2. **三级递进的能力挂载点（`L1 ⊂ L2 ⊂ L3`）。**
   - **Level 1（纯值层）：** 仅允许纯表达式与无副作用函数 `fn`，没有副作用，并且必然在挂载点给定的步数内结束。
   - **Level 2（有界步骤与常驻规则层）：** 允许调用宿主动作、`retry`、`defer` 与 `on` 事件规则，但从语法上禁止 `while`、无界流循环与递归——依据 Meyer–Ritchie 有界循环定理，每次触发从语法结构上必然终止；开启 `keeps` 后，等待中的运行状态作为纯数据坐标落盘，宿主重启后无缝续跑。
   - **Level 3（日常工程脚本层 · `cotl run`）：** 面向开发者手动启动的脚本放开 `while`、流式逐行读取（`file.lines`、`proc.lines`、`script.lines`）与多核并行 `parallel N`，同时完整保留运行前全文件静态检查、`cotl effects` 副作用清单与 `--dry-run --assume` 空跑预演。
3. **单二进制工具链，一页纸读完。** 整门语言浓缩在[单页语言规范](guide/language.md)中，人类工程师与编程 agent 均可快速掌握；单个 `cotl` 二进制完整内置 `run`、`serve`、`check --fix`、`fmt`、`effects`、`try` 与 `lsp`。
