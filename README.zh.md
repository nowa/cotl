# cotl — 先看清，再运行

**cotl**（读作 “cottle”）是一门轻量、可嵌入的开源编程语言（`MIT OR Apache-2.0`），面向日常命令行脚本、常驻事件守护与应用内嵌扩展。它让你在批准一段不是自己写的程序之前，先看清它可能做什么。

整门语言建立在一条规则上：**要做什么，必须明写在代码里；拿什么去做，才可以计算。** 其他特点都由此而来：

- **先看清（`Value ∩ Step = ∅`）。** 值（`let`、`fn`、`when`、`example`）只做计算，不产生任何副作用；步骤调用宿主动作（`action`），动作名必须在源码中字面写明，不能在运行时拼接。调用图因此在加载时就已封闭，`cotl` 能在运行前核对所有名称、验算内联单测，并列出文件可能读取、修改或启动的每项宿主操作（`cotl effects`）；`--dry-run --assume` 还能走一遍真实分支，而不执行任何动作。如果脚本会启动别的程序，清单会写明，但看不到那个程序内部做什么。
- **一套语法，三级能力边界（`L1 ⊂ L2 ⊂ L3`）。** 第 1 级仅开放纯表达式，求一个条件约 38 纳秒；第 2 级开放动作与事件规则，同时禁止 `while` 与递归，每次触发在结构上必然终止；第 3 级（`cotl run`）用来写日常脚本，完整放开 `while`、流式逐行读取与 `parallel N` 多核并发。
- **时间由宿主接管，等待可以跨越重启。** 使用 `--state` 时，正在等待时间的第 2 级规则（`held 2m`、`every 15m`、`wait`）会以源码坐标和变量值的形式写入磁盘，服务升级或机器重启后继续等待。
- **没给的，就用不了，任意宿主轻松嵌入。** 宿主通过纯 JSON Schema 能力包（`--pack`）声明允许读取的事实、调用的动作与监听的事件，语言本身不带任何宿主全局变量；单一 `cotl` 二进制即可为任意宿主提供检查、格式化、空跑、操作清单与 `cotl lsp` 语言服务。
- **整门语言仅占一页。** 内置离线指南（`cotl guide`）一页讲完核心语法，人类工程师与零样本 AI Agent（实测 `40/40` 通过率）几分钟即可写出安全可审计的代码。

本仓库包含语言核心引擎、两个独立宿主（`cotl run` 与 `cotl serve`）、驱动 [cotl.dev](https://cotl.dev/zh/) 的 WebAssembly + `cotl-lsp` 在线 IDE 引擎、五大编辑器接入包，以及完全用 `cotl` 自身编写并驱动 CI 的自举工程脚本（`tasks.cotl`、`tools/verify.cotl`、`editors/queries.cotl`）——最初诞生于 [cotty](https://nowa.im/cotty/)：

- `cotl run` 运行日常命令行脚本与项目多子命令任务集，替代易碎的 Shell 脚本、`justfile` 与 50–400 行胶水 Python 脚本。
- `cotl serve` 常驻监听时钟、`journalctl` 行流或自定义 JSON 行协议，执行结构上必然终止、等待可以跨越重启的事件与定时规则。
- `cotl-core` 可直接嵌入各类宿主应用（Level 1 与 Level 2，零 `unsafe`，求值快于 Lua 5.4 与 Python 7–27%），以 JSON Schema 能力包（文件只能使用宿主挂载的能力）与运行前的宿主操作清单，替代黑盒内嵌 Lua 配置、插件回调及 YAML 字符串模板。

[官方网站与 IDE Playground (cotl.dev)](https://cotl.dev/zh/) · [English](README.md) · [设计系统规范](DESIGN.md) · [诞生于 cotty](https://nowa.im/cotty/)

## 脚本示例

```cotl file=release.cotl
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

# The name under which a page is served: without its ending, but for the first page.
fn served(page) =
  if path.stem(page) == "index" then "index.html" else path.stem(page)

example served("public/about.html") gives "about"
example served("public/index.html") gives "index.html"
```

命令行参数就是 `main` 的参数，`main` 的声明就是用法说明：

```text
$ cotl run release.cotl /srv/site --force
$ cotl run release.cotl --help
usage: release.cotl TO [--force]
  Builds the pages and copies them to where they are served.
  TO       text
  --force  bool, false without it
```

## 运行之前的检查

`cotl check` 读取文件并报告其中的问题，每个诊断项都带有行号和错误码，多数还附带修复建议。文件中的两个示例也在此时计算。

```text
$ cotl check release.cotl
ok: 1 file
```

`cotl effects` 列出文件可能启动、写入、删除和读取的内容。每处调用的下方写明参数由什么算出（`from`），以及它是否发生由什么决定（`by`）：

```text
$ cotl effects release.cotl
release.cotl:3: starts: proc.read ["git", "status", "--porcelain"]; in main; at most 1
release.cotl:7: starts: proc.run ["make", "build"]; in main; at most 1
release.cotl:8: reads: file.glob("public/*.html"); in main; at most 1
release.cotl:9: writes: file.copy … to=…; in main
  from from file.glob("public/*.html")
  to from file.glob("public/*.html"), the argument to
  by file.glob("public/*.html")
release.cotl:11: prints: out.print f"copied to {…}"; in main; at most 1
  text from the argument to
```

`cotl run --dry-run` 空跑一遍，不执行任何操作。每次调用都会打印出来，调用的返回值取自 `--assume` 给定的值：

```text
$ cotl run --dry-run --assume proc.read='" M a.md"' release.cotl /srv/site
release.cotl:3: proc.read ["git", "status", "--porcelain"]
release.cotl:5: script.fail "there are changes that are not committed"
release.cotl:5: failed: there are changes that are not committed
```

## 规则示例

```cotl file=journal.cotl
place serve lines journal

# Shows an error of the journal on the desktop. Twenty may wait, and what comes past that is
# passed over.
on journal mode queue 20 when event.PRIORITY in ["0", "1", "2", "3"] {
  proc.run ["notify-send", "--", event.SYSLOG_IDENTIFIER ?? "journal", event.MESSAGE]
}

# Says each hour that the host is there.
on clock.tick 1h {
  out.print f"{clock.now}: watching the journal"
}
```

首行声明文件在哪里读取：挂载点 `serve`，事件源的各行作为名为 `journal` 的事件。`--` 之后的程序就是事件源，它每输出一行就产生一个事件。

```text
$ cotl check journal.cotl
$ cotl serve journal.cotl -- journalctl -f -o json
```

## 命令行工具

| 命令 | 作用 |
|---|---|
| `cotl run FILE [WORD …]` | 运行脚本。加 `--dry-run` 时只空跑、不执行任何操作；加 `--trace` 时在执行每次调用之前先将其打印出来。 |
| `cotl serve FILE … [-- PROGRAM …]` | 常驻运行，根据时钟和该程序输出的行触发文件中的规则。 |
| `cotl check FILE …` | 读取文件并打印发现的问题。加 `--fix` 时把错误的修复直接写入文件。 |
| `cotl fmt FILE …` | 把文件重写为语言唯一的规范格式：每行的缩进和行内的空格。换行位置仍由作者决定。加 `--check` 时不写入任何内容，只列出不符合规范格式的文件。 |
| `cotl effects FILE …` | 列出每一处有副作用的调用：文件可能启动、写入、删除和读取的内容，以及每处调用的来源。 |
| `cotl try FILE:LINE` | 空跑指定行上的动作或规则，不执行任何操作。 |
| `cotl try --events EVENTS FILE` | 用自己的时钟，按时间向规则播放一组事件。 |
| `cotl describe` | 打印语言版本及其内置函数；`cotl describe place run` 打印一个挂载点及其挂载的全部名称。 |
| `cotl guide` | 打印指南：语言部分一页，每个宿主各一页，另有一页讲解如何迁移 shell 脚本、justfile 或简短的 Python 脚本。 |
| `cotl lsp` | 通过 Language Server Protocol 与编辑器通信：边写边给出 `cotl check` 的诊断项及其修复、每个名称的语义、文件所定义名称的定义处与引用、跨文件重命名，以及 `cotl fmt` 的规范格式。 |

`cotl help` 打印用法说明，`cotl help COMMAND` 或 `cotl COMMAND --help` 打印单个子命令的用法；`cotl version` 打印工具的版本号。选项的值取下一个词，也可以写在 `=` 之后，例如 `--place=FILE`；遇到子命令不接受的词时，命令在读取或写入任何文件之前即结束。编辑器如何接入语言服务器，以及在没有语言服务器时为文件着色的两套语法定义，见 [editors](editors/README.zh.md)。

## 安装与构建

每个[正式版本](https://github.com/nowa/cotl/releases)都附带 Linux 与 macOS 的程序，也可以用 `cargo install cotl` 从 crates.io 编译安装，步骤见[入门](docs/zh/learn/_index.md)。要从源码构建，请使用 Rust 的 stable toolchain，在仓库根目录执行：

```sh
cargo build --release -p cotl
```

构建产物是 `target/release/cotl`。测试在 Linux 与 macOS 上运行。外部 crate 有三个：`libc` 用于进程组及向进程组发送信号，`rustls` 与 `ring` 用于 `https`。`ring` 含有 C 与汇编代码，所以编译需要 C 编译器；加上 `--no-default-features` 时不需要，编译出的工具不支持 `https`。编译出工具后，本仓库自身的工程任务与全站校验套件均直接由 cotl 驱动（`cotl run tasks.cotl` 与 `cotl run tasks.cotl verify`）。

## crate 一览

| Crate | 内容 |
|---|---|
| `cotl-core` | 语言本身：读取源码并给出诊断项的解析器、运行文件的引擎与参考解释器，以及宿主所需的接口。它不接触文件、时钟和线程，也不含 `unsafe`。 |
| `cotl-std` | 标准能力包：`clock`、`env` 和 `file`。 |
| `cotl-rules` | 供其他程序内嵌的规则调度器：负责事件、等待、应答与状态保存，不接触时钟、文件和线程。 |
| `cotl-c` | C 接口：头文件 `cotl.h`，以及动态库和静态库，供不用 Rust 编写的程序使用。 |
| `cotl-http` | 以字节形式读写 HTTP/1.1，供客户端与服务端共用。它不建立连接，也不含 `unsafe`。 |
| `cotl-http-server` | 把 HTTP 请求交给 `cotl serve` 的规则的程序。 |
| `cotl-run` | 两个宿主 `cotl run` 与 `cotl serve`，连同各自的挂载点和能力包。 |
| `cotl-lsp` | `cotl lsp` 的语言服务器，不含管道读写部分。 |
| `cotl-made` | 按语法生成的 cotl 文件，供测试和 fuzzer 使用。 |
| `cotl-wasm` | [cotl.dev](https://cotl.dev/zh/) 的 WebAssembly 静态分析与空跑引擎，零 `unsafe` 代码块。 |
| `cotl` | 命令行工具。 |

## 文档

| 部分 | 内容 |
|---|---|
| [入门](docs/zh/learn/_index.md) | 第一个脚本、第一条规则，以及如何改写其他语言的脚本。 |
| [指南](docs/zh/guide/_index.md) | 一页读完的语言概览、脚本、规则、测试与编辑器。 |
| [参考](docs/zh/reference/_index.md) | 全部语法、函数、步骤、事实与动作，命令行和能力包。 |
| [设计](docs/zh/design/_index.md) | 语言为何如此设计、如何实现、应用如何嵌入。 |
| [版本](docs/zh/releases/_index.md) | 每个版本改了什么，接下来还要做什么。 |

语言目前处于版本 0：文件的写法仍可能变化，每次变化都会写进[版本说明](docs/zh/releases/_index.md)。

## 许可证

MIT 或 Apache-2.0，任选其一：[LICENSE-MIT](LICENSE-MIT) 与 [LICENSE-APACHE](LICENSE-APACHE)。
