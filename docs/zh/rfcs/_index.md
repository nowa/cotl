---
title: "RFC 正式规范"
linkTitle: "RFCs"
weight: 60
description: "cotl 语言内核、cotl run 日常脚本宿主、cotl serve 规则宿主、编辑器 LSP 集成与唯一规范排版的完整技术规范。"
---

`cotl` 的每一条语法产生式、求值语义、资源上限与进程间协议均由公开 RFC 严格定义（编号沿用 [cotty](https://nowa.im/cotty/) 工程提案序列，与代码一同按 `MIT OR Apache-2.0` 双许可开源）。

工作区中的自动化一致性测试在每次执行 `cargo test` 时，都会直接读取本目录各篇 RFC 原文中的全部 `cotl` 代码块与测试向量表进行逐项核验，从机制上杜绝文档规范与引擎实现脱节。
