---
title: "cotl run：日常脚本与项目任务集宿主"
linkTitle: "cotl run（日常脚本）"
weight: 10
description: "cotl run 宿主完整参考：命令行参数自动映射、子进程组管理、流式逐行读取、原子文件操作与多核并行执行。"
---

`cotl run FILE [WORD …]` 以 Level 3 宿主运行 `.cotl` 文件，直接承担日常命令行工程脚本与仓库多命令任务集职责（[RFC 0018](../rfcs/0018-cotl-run-a-host-for-everyday-scripts.md)）。

```cotl
#!/usr/bin/env -S cotl run
# Greets each name, so many times.
action main(names: list, times: int = 1, loud: bool = false) {
  for name in names {
    let line = if loud then upper(f"hello, {name}") else f"hello, {name}"
    for n in range(times) { out.print line }
  }
}
```

## 入口动作与命令行参数映射

- **单入口脚本（定义 `action main`）：** 命令行上的位置词与 `--name value` / `--flag` / `--no-flag` 选项按声明类型（`text`、`int`、`num`、`duration`、`time`、`bool`、`list`、`words`、`record` 或 `"a" | "b"` 枚举）直接绑定至 `main` 参数，传入 `--help` 自动输出基于签名与注释生成的用法说明。
- **原样转交给其他程序的参数：** 最后一个参数声明为 `words` 时，会原样接收余下的所有词，以短横线开头的也不例外：`action test(args: words = []) { proc.run ["cargo", "test"] + args }`。
- **多子命令任务集（省略 `main`）：** 文件内所有不以 `_` 开头的动作自动成为子命令。`cotl run tasks.cotl` 列出全部子命令及首行说明，`cotl run tasks.cotl check` 执行指定任务。
- **自动兜底清理：** 无论脚本正常退出、失败中止还是收到 `INT` / `TERM` / `HUP` 信号，宿主均会依次执行未出栈的 `defer` 块（15 秒宽限期）、终止所有未设 `stay=true` 的 `proc.start` 子进程组，并删除所有未设 `keep=true` 的 `file.temp` 临时文件与目录。

## 挂载的只读事实（Facts）

```text
script.path       -> text          # 脚本文件自身路径
script.dir        -> text          # 脚本文件所在目录
script.cwd        -> text          # 启动 cotl run 时的当前工作目录
script.tool       -> text          # 运行该脚本的 cotl 自身路径
script.os         -> "linux" | "macos"
script.arch       -> "x86_64" | "aarch64"
script.terminal   -> bool          # 标准输出是否连接终端
script.input      -> text          # 读取至 EOF 的完整标准输入文本
script.lines      -> stream<text>  # 标准输入逐行流（仅用于 `for line in script.lines`）
env(name)         -> text | none
clock.now         -> time
file.exists(path) -> bool
file.is_dir(path) -> bool
file.read(path)   -> text
file.lines(path)  -> stream<text>
file.list(path)   -> list<text>
file.glob(pat)    -> list<text>
file.stat(path, follow?) -> {kind, size, modified, mode} | none
file.sha256(path) -> text          # 64 位小写十六进制哈希
proc.which(name)  -> text | none
proc.lines(program, idle?) -> stream<text | none>  # `proc.start … output="read"` 子进程实时输出行流
```

## 挂载的外部动作（Actions）

```text
proc.run command [folder=] [mask=] [env=] [inherit_env=] [input=] [from=] [pipe=] [ok=] [within=]
                 [output=] [to=] [errors_to=] [append=] [errors=] [raw=]
proc.read command [folder=] [mask=] [env=] [inherit_env=] [input=] [from=] [pipe=] [ok=] [within=]
                  [errors_to=] [append=] [errors=] [raw=]
proc.start command [folder=] [mask=] [env=] [inherit_env=] [input=] [from=] [input_open=] [pipe=]
                   [output=] [to=] [errors_to=] [append=] [errors=] [stay=]
proc.write program [text=] [close=] [within=]
proc.wait program [ok=] [within=]
proc.stop program [within=] [signal=]
file.write path text= [append=] [mode=]
file.copy from to=
file.move from to=
file.remove path [recursive=]
file.mkdir path [mode=]
file.temp [dir=] [prefix=] [under=] [keep=]
out.print text [end=]
out.error text [end=]
script.fail [message] [status=]
```

## 典型实战示例

### 自带服务启停与日志清理的端到端测试脚本

```cotl
# Starts a local server, waits for /health, runs tests, and cleans up automatically.
action main(port: int = 8080) {
  file.temp prefix="e2e-" as log
  proc.start ["./server", "--port", text(port)] to=log errors="output"
  proc.run ["curl", "-fsS", "-o", "/dev/null", f"http://localhost:{port}/health"] errors="drop"
    retry 20 wait 250ms else {
      out.error file.read(log)
      fail "the server did not come up"
    }
  proc.run ["npm", "test"] env={BASE_URL: f"http://localhost:{port}"}
}
```

### 仓库日常开发多子命令任务集（`tasks.cotl`）

```cotl
# Formats, lints, and runs the test suite.
action check() {
  _cargo ["fmt", "--check"]
  _cargo ["clippy", "--", "-D", "warnings"]
  test
}

# Runs tests matching an optional filter.
action test(filter = "") {
  _cargo ["test"] + (if filter != "" then [filter] else [])
}

# Removes build artifacts.
action clean() {
  file.remove "target" recursive=true
}

action _cargo(words: list) {
  proc.run ["cargo"] + words folder=script.dir
}
```
