---
title: "快速上手 cotl"
linkTitle: "快速上手"
weight: 10
description: "安装 cotl 单二进制工具，编写第一个日常工程脚本与常驻事件守护，体验运行前静态副作用审计与零副作用空跑。"
---

`cotl` 只有一个二进制文件，支持 Linux 与 macOS，不需要另装其他组件。

## 1. 安装

每个[正式版本](https://github.com/nowa/cotl/releases)都提供四种系统的程序。把 `target` 改成你的系统对应的值：

```sh
version=0.2.8
target=x86_64-unknown-linux-gnu
from=https://github.com/nowa/cotl/releases/download/v$version
curl -fLO "$from/cotl-$version-$target.tar.gz"
tar -xzf "cotl-$version-$target.tar.gz"
sudo install -m 755 "cotl-$version-$target/cotl" /usr/local/bin/cotl
cotl version
```

| 系统 | `target` |
|---|---|
| x86-64 上的 Linux，glibc 2.35 或更新 | `x86_64-unknown-linux-gnu` |
| ARM 上的 Linux，glibc 2.35 或更新 | `aarch64-unknown-linux-gnu` |
| Apple 芯片上的 macOS | `aarch64-apple-darwin` |
| Intel 芯片上的 macOS | `x86_64-apple-darwin` |

压缩包中还有 [`cotl-http-server`](../guide/http.md)，它把 HTTP 请求交给规则处理；需要时用同样的方法安装。

各压缩包的校验和写在同一处的 `SHA256SUMS` 文件中。macOS 版的程序在 macOS 15 上试运行过，但没有注册开发者的签名：用 `curl` 下载的可以直接运行，用浏览器下载的会先被系统拦下，需要手动允许。

如果装有 Rust 1.100 或更新版本，也可以用 Cargo 从 [crates.io](https://crates.io/crates/cotl) 编译安装，不使用 glibc 的 Linux 也适用。编译需要 C 编译器，例如 GCC 或 Clang，因为 TLS 库含有 C 与汇编代码：

```sh
cargo install cotl cotl-http-server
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
