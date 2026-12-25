---
title: "快速上手 cotl"
linkTitle: "快速上手"
weight: 10
description: "安装 cotl 单二进制工具，编写第一个日常工程脚本与常驻事件守护，体验运行前静态副作用审计与零副作用空跑。"
---

`cotl` 在 Linux 与 macOS 上通过 Rust stable 工具链直接编译为单个自包含二进制文件（外部依赖仅有系统声明包 `libc`）。

## 1. 安装

```sh
cargo install --git https://github.com/nowa/cotl cotl
cotl version
```

也可以克隆源码在本地编译：

```sh
git clone https://github.com/nowa/cotl
cd cotl
cargo build --release -p cotl
# 编译产物位于 target/release/cotl
```

在完全离线的环境中，随时可通过 `cotl guide` 阅读随二进制内置的四篇指南（`language`、`run`、`serve`、`moving`），或通过 `cotl describe place run` 查看某个挂载点开放的全部事实与动作。

## 2. 编写第一个日常脚本（`release.cotl`）

```cotl
# Builds the pages and copies them to where they are served.
action main(to: text, force: bool = false) {
  proc.read ["git", "status", "--porcelain"] as changed
  if changed != "" and not force {
    script.fail "there are changes that are not committed"
  }
  proc.run ["make", "build"]
  for page in file.glob("public/*.html") {
    file.copy from=page to=path.join(to, served(page))
  }
  out.print f"copied to {to}"
}

# The name under which a page is served: without its ending, except index.html.
fn served(page) =
  if path.stem(page) == "index" then "index.html" else path.stem(page)

example served("public/about.html") gives "about"
example served("public/index.html") gives "index.html"
```

## 3. 静态检查、副作用审计、空跑与正式执行

在真正启动任何一个外部子进程之前，先让源码把一切交代清楚：

```sh
# 1. 静态语法/名称检查并自动验算文件中的两个 example
cotl check release.cotl

# 2. 规范化代码排版
cotl fmt release.cotl

# 3. 静态列出所有可能启动的程序、读写的文件、最大次数，以及参数的来源
cotl effects release.cotl

# 4. 注入模拟返回值，零副作用空跑分支逻辑
cotl run --dry-run --assume proc.read='" M a.md"' release.cotl /srv/site

# 5. 查看由 action main(...) 自动生成的命令行帮助
cotl run release.cotl --help

# 6. 正式运行脚本
cotl run release.cotl /srv/site --force
```

## 4. 运行常驻事件与定时规则（`journal.cotl`）

```cotl
place serve lines journal

# Shows desktop notifications on priority 0..3 journal errors.
on journal mode queue 20 when event.PRIORITY in ["0", "1", "2", "3"] {
  proc.run ["notify-send", "--", event.SYSLOG_IDENTIFIER ?? "journal", event.MESSAGE]
}

# Prints an hourly heartbeat.
on clock.tick 1h {
  out.print f"{clock.now}: watching the journal"
}
```

检查并对接 `journalctl` 实时 JSON 输出流：

```sh
cotl check journal.cotl
cotl serve --state ~/.local/state/journal-rules journal.cotl -- journalctl -f -o json
```
