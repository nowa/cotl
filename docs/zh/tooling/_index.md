---
title: "编辑器集成与开发工具链"
linkTitle: "工具链与编辑器"
weight: 50
description: "单二进制内置语言服务器（cotl lsp）、唯一规范格式化器（cotl fmt）、Tree-sitter 与 TextMate 语法定义，以及 Neovim、VS Code、Zed、Vim、Emacs 开箱配置。"
---

单个 `cotl` 二进制文件即包含完整的开发与审计工具链，无需安装第三方 Linter、格式化插件或独立的语言服务器包。

## 内置研发命令一览

| 命令 | 作用 |
|---|---|
| `cotl check [--fix] [--json] FILE …` | 解析文件，按首行声明的 `place` 校验所有名称与类型，验算内联 `example` 示例断言，并通过 `--fix` 自动写入确定性错误修复。 |
| `cotl fmt [--check] FILE …` | 将代码重写为全语言唯一的规范缩进与行内间距格式（[RFC 0021](../rfcs/0021-cotl-fmt-one-layout-for-a-file.md)），亦支持 `-` 读写标准输入输出。 |
| `cotl effects [--json] FILE …` | 静态穷举所有具有外部副作用的调用（`starts`、`writes`、`reads`、`removes`、`prints`），连同字面参数与最大执行次数上界。 |
| `cotl try [--assume K=V]… FILE:LINE` | 在给定假设事实、事件或动作返回值的前提下空跑指定行上的动作或规则，打印完整调用轨迹而不触发任何真实操作。 |
| `cotl lsp` | 通过标准输入输出运行 Language Server Protocol 语言服务器（[RFC 0020](../rfcs/0020-cotl-in-an-editor.md)）。 |

## `cotl lsp` 提供的能力

- **实时静态诊断与一键 Quick Fix**：边写边给出 `cotl check` 的诊断结果、相近名称拼写建议以及一键语法修复。
- **按标识符实际语义高亮着色**：根据编译器名称解析结果区分宿主事实、宿主动作、文件自定义动作、纯函数、`let` 常量、`keep` 持久状态、事件、参数与记录字段。
- **悬停文档提示（Hover）**：展示内置函数、宿主事实、动作与事件的参数签名、推断类型与能力包说明。
- **上下文感知补全**：针对当前挂载点支持的事实、动作、内置函数、具名参数与 `place` 声明提供精准补全。
- **跳转定义、查找引用与跨文件重命名**：穿透 `use "…" as …` 模块引用图，在多文件间精确定位与安全重命名符号。
- **保存即格式化**：直接复用 `cotl fmt` 排版引擎。

## 五大编辑器接入指南（`editors/`）

仓库的 `editors/` 目录内置了经过实机自动化验证的编辑器配置、Tree-sitter 语法包（`editors/tree-sitter-cotl`）与 TextMate 语法文件（`editors/vscode/syntaxes/cotl.tmLanguage.json`）：

### 1. Neovim（0.11+）

当 `cotl` 位于 `PATH` 中时，在 `init.lua` 中加入以下配置（无语言服务器时亦可编译 `editors/tree-sitter-cotl` 提供语法树高亮）：

```lua
vim.filetype.add({ extension = { cotl = "cotl" } })
vim.lsp.config("cotl", { cmd = { "cotl", "lsp" }, filetypes = { "cotl" }, root_markers = { ".git" } })
vim.lsp.enable("cotl")
```

### 2. VS Code

将 `editors/vscode` 复制或软链接到 `~/.vscode/extensions/cotl`（零 `node_modules`，无需构建）并重启 VS Code。扩展会自动识别 `.cotl` 文件，加载 `syntaxes/cotl.tmLanguage.json` 着色，并在 `PATH` 中存在 `cotl` 时自动拉起 `cotl lsp`。

### 3. Zed

执行 `cotl run editors/zed/dev.cotl FOLDER` 生成指向当前本地仓库的扩展目录，随后在 Zed 中运行 **zed: install dev extension** 选择该目录，即可自动编译 `tree-sitter-cotl` 并启用 `cotl lsp`。

### 4. Vim

在 `vimrc` 中加入 `set runtimepath+=/path/to/cotl/editors/vim`（或将其下的 `ftdetect/`、`syntax/` 与 `ftplugin/` 复制到 `~/.vim/`），并在 LSP 客户端插件中将 `cotl` 文件类型关联至 `["cotl", "lsp"]`。

### 5. Emacs（29.1+，启用 Tree-sitter 与内置 `eglot`）

将 `libtree-sitter-cotl.so` 编译至 `~/.emacs.d/tree-sitter/`，并在 `init.el` 中加载 `editors/emacs/cotl-ts-mode.el`：

```elisp
(load "/path/to/cotl/editors/emacs/cotl-ts-mode.el")
(add-hook 'cotl-ts-mode-hook #'eglot-ensure)
```
