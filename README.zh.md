# cotl

cotl（读作“cottle”）是一门介于纯数据与通用编程语言之间的语言，用来编写这两者之间的逻辑：启动外部程序的日常脚本，带分支、重试与清理的执行步骤，以及由事件和时间触发的规则。这些逻辑用纯数据表达不了。通用语言能表达，但没有办法在运行前判断脚本是否会终止、可能启动或修改什么，以及进程在等待期间退出后脚本会怎样。cotl 的设计目标是让源码自己把这些交代清楚，既面向阅读文件的用户，也面向编写文件的 agent。

具体靠以下几点做到：

- **两类语句。** 值只做计算，不产生任何副作用。步骤调用动作，动作名必须在源码中写明，不能由计算得出。因此一份文件可以在运行之前完整分析：工具会核对每个名称，计算文件中写下的示例，列出它可能启动的程序和可能写入的文件，还能空跑一遍而不执行任何操作。
- **三个级别。** 挂载点可以只接受值；也可以同时接受步骤，此时禁止无界循环和递归，每次运行都能从语法结构上保证终止；面向用户手动启动的脚本的那一级，还允许一直循环到任务完成为止。
- **时间由宿主管理。** 规则把事件与一组步骤关联起来。处于等待中的规则只是宿主保存的一份数据，宿主重启后会接着执行。
- **语言本身不包含任何宿主的内容。** 运行文件的程序称为宿主。宿主用数据声明文件可以读取哪些事实、调用哪些动作、监听哪些事件。因此同一个工具就能检查、空跑并列出任意宿主的文件的副作用；agent 为一个宿主学会这门语言之后，也能为其他宿主编写文件。
- **整门语言只占一页。** 指南随工具分发，语言部分占一页，每个宿主各占一页。它既写给用户，也写给从未见过 cotl 的 agent：其中每个示例都是能通过 `cotl check` 的文件。

本仓库包含这门语言、两个独立宿主、[cotl.dev](https://cotl.dev/zh/) 的 WebAssembly 试炼场引擎，以及一个命令行工具 `cotl`（诞生于 [cotty](https://nowa.im/cotty/)）：

- `cotl run` 把文件作为脚本运行，由用户在 shell 中启动。凡是用 shell 脚本、justfile 或简短 Python 脚本的场合都可以用它，现在就能日常使用。
- `cotl serve` 常驻运行，接收时钟事件以及由它启动的一个程序产生的事件，并据此触发文件中的规则。

[官方网站与在线试炼场 (cotl.dev)](https://cotl.dev/zh/) · [English](README.md) · [诞生于 cotty](https://nowa.im/cotty/)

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

`cotl effects` 列出文件可能启动、写入、删除和读取的内容：

```text
$ cotl effects release.cotl
release.cotl:3: starts: proc.read ["git", "status", "--porcelain"]; in main; at most 1
release.cotl:7: starts: proc.run ["make", "build"]; in main; at most 1
release.cotl:8: reads: file.glob("public/*.html"); in main; at most 1
release.cotl:9: writes: file.copy … to=…; in main
release.cotl:11: prints: out.print …; in main; at most 1
```

`cotl run --dry` 空跑一遍，不执行任何操作。每次调用都会打印出来，调用的返回值取自 `--assume` 给定的值：

```text
$ cotl run --dry --assume proc.read='" M a.md"' release.cotl /srv/site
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
| `cotl run FILE [WORD …]` | 运行脚本。加 `--dry` 时只空跑、不执行任何操作；加 `--trace` 时在执行每次调用之前先将其打印出来。 |
| `cotl serve FILE … [-- PROGRAM …]` | 常驻运行，根据时钟和该程序输出的行触发文件中的规则。 |
| `cotl check FILE …` | 读取文件并打印发现的问题。加 `--fix` 时把错误的修复直接写入文件。 |
| `cotl fmt FILE …` | 把文件重写为语言唯一的规范格式：每行的缩进和行内的空格。换行位置仍由作者决定。加 `--check` 时不写入任何内容，只列出不符合规范格式的文件。 |
| `cotl effects FILE …` | 列出每一处有副作用的调用：文件可能启动、写入、删除和读取的内容。 |
| `cotl try FILE:LINE` | 空跑指定行上的动作或规则，不执行任何操作。 |
| `cotl describe` | 打印语言版本及其内置函数；`cotl describe place run` 打印一个挂载点及其挂载的全部名称。 |
| `cotl guide` | 打印指南：语言部分一页，每个宿主各一页，另有一页讲解如何迁移 shell 脚本、justfile 或简短的 Python 脚本。 |
| `cotl lsp` | 通过 Language Server Protocol 与编辑器通信：边写边给出 `cotl check` 的诊断项及其修复、每个名称的语义、文件所定义名称的定义处与引用、跨文件重命名，以及 `cotl fmt` 的规范格式。 |

`cotl help` 打印用法说明，`cotl help COMMAND` 或 `cotl COMMAND --help` 打印单个子命令的用法；`cotl version` 打印工具的版本号。选项的值取下一个词，也可以写在 `=` 之后，例如 `--place=FILE`；遇到子命令不接受的词时，命令在读取或写入任何文件之前即结束。编辑器如何接入语言服务器，以及在没有语言服务器时为文件着色的两套语法定义，见 [editors](editors/README.zh.md)。

## 构建

使用 Rust 的 stable toolchain，在仓库根目录执行：

```sh
cargo build --release -p cotl
```

构建产物是 `target/release/cotl`。它面向 Linux 构建，测试在 macOS 上也能通过。外部 crate 只有 `libc` 一个，用于进程组及向进程组发送信号。编译出工具后，本仓库自身的工程任务与全站校验套件均直接由 cotl 驱动（`cotl run tasks.cotl` 与 `cotl run tasks.cotl verify`）。

## crate 一览

| Crate | 内容 |
|---|---|
| `cotl-core` | 语言本身：读取源码并给出诊断项的解析器、运行文件的引擎与参考解释器，以及宿主所需的接口。它不接触文件、时钟和线程，也不含 `unsafe`。 |
| `cotl-std` | 标准能力包：`clock`、`env` 和 `file`。 |
| `cotl-run` | 两个宿主 `cotl run` 与 `cotl serve`，连同各自的挂载点和能力包。 |
| `cotl-lsp` | `cotl lsp` 的语言服务器，不含管道读写部分。 |
| `cotl-made` | 按语法生成的 cotl 文件，供测试和 fuzzer 使用。 |
| `cotl-wasm` | [cotl.dev](https://cotl.dev/zh/) 的 WebAssembly 静态分析与空跑引擎，零 `unsafe` 代码块。 |
| `cotl` | 命令行工具。 |

## 设计文档

- 语言：[RFC 0017](docs/zh/rfcs/0017-a-language-for-rules-and-steps.md)。
- `cotl run`：[RFC 0018](docs/zh/rfcs/0018-cotl-run-a-host-for-everyday-scripts.md)。
- `cotl serve`：[RFC 0019](docs/zh/rfcs/0019-cotl-serve-a-host-for-rules.md)。
- `cotl lsp` 与编辑器：[RFC 0020](docs/zh/rfcs/0020-cotl-in-an-editor.md)。
- `cotl fmt`：[RFC 0021](docs/zh/rfcs/0021-cotl-fmt-one-layout-for-a-file.md)。
- 实现方式：[架构与 Crate 组织](docs/zh/docs/architecture.md)。

`cotl run` 已按 RFC 0018 完整实现，`cotl serve` 已按 RFC 0019 对版本 0 的规定实现，`cotl lsp` 已按 RFC 0020 实现，`cotl fmt` 已按 RFC 0021 实现。语言目前处于版本 0：文件的写法仍可能变化，每次变化都会在对应 RFC 的修订记录中留下一行。

## 许可证

MIT 或 Apache-2.0，任选其一：[LICENSE-MIT](LICENSE-MIT) 与 [LICENSE-APACHE](LICENSE-APACHE)。
