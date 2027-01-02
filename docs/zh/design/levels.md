---
title: "语言的三个级别"
linkTitle: "三个级别"
weight: 10
description: "深入解析 Level 1、Level 2（+ keeps）与 Level 3 的形式化能力边界，以及如何用 cotl run 替代易碎的日常工程脚本。"
---

许多系统被迫同时维护三套互不兼容的语言：用简陋布尔表达式写按键条件，用嵌套 YAML 写事件自动化，再退回 Bash 或 Python 写命令行脚本。`cotl` 则用**同一套正交语法**定义了三个递进的形式化级别，由宿主程序按挂载点（Place）的安全预算精准选用。

## Level 1：纯值层（`E = ∅`，必然结束）

Level 1 挂载点仅接受 `let` 绑定、非递归纯函数 `fn` 与 `example` 断言。任何 `action`、`on` 规则、`keep` 状态或 `while` 循环在读取阶段即被静态拒绝（`not_here`）。

- **数学性质：** 受挂载点步数预算（例如单次按键 `10,000` 步）约束的原始递归计算，不改变外部状态，也不会陷入死循环；它能读取的，只有宿主提供的事实。
- **典型场景：**
  - 快捷键的触发条件，例如 `when = 'cwd starts "/srv/" and "vim" not in job'`，由应用在按键时求值；
  - Agent 工具调用与路由放行判定；
  - 纯数据变换与未来的声明式页面视图函数（`fn view(data, state) = {…}`）。

```cotl
fn is_rust_work(folder, files) =
  folder starts "/srv/" and any f in files where path.ext(f) in ["rs", "toml"]

example is_rust_work("/srv/cotl", ["Cargo.toml", "README.md"]) gives true
example is_rust_work("/tmp/notes", ["todo.txt"]) gives false
```

## Level 2：有界步骤与常驻规则层（`∀P, P↓`，可选 `+ keeps`）

Level 2 在纯值之上开放宿主 `action` 调用、`on` 事件/时钟规则、遍历列表与流的 `for` 循环、`retry N wait D`、`wait until … up to D` 与 `defer { … }`，但**从语法结构上禁止 `while` 以及任何函数或动作间的递归环**。

- **数学性质：** 依据 Meyer 与 Ritchie（1967）的有界循环程序定理，语法结构本身决定了每条执行路径必在有限步内结束；配合宿主的步数与调用次数上限，只要所用的宿主动作都会返回，每次触发就必然结束，**单次事件响应绝不会卡死守护进程**。遍历流的循环在文本中没有这样的界限：它随流结束，最迟在步数达到上限时结束，循环期间的等待不使步数重新计算。
- **配 `keeps` 状态持久化：** 在开启了 `keeps` 的挂载点（如 `cotl serve --state FOLDER`）中，`keep NAME = VALUE` 可跨触发轮次保存状态；遇到 `wait`、`held 2m`、`every 15m` 或重试等待时，运行状态以源码坐标的形式写入磁盘，因此等待时间的运行在进程重启后可以继续。哪些运行不会写入，见[保证的边界](_index.md#保证的边界)。
- **典型场景：**
  - `cotl serve` 本机日志监控、目录监控、定时巡检，以及用 [`cotl-http-server`](../reference/http-server.md) 接收 HTTP 请求；
  - 应用中由用户触发的多步动作。

```cotl
place serve lines deploy

keep consecutive_failures = 0

on deploy mode queue 5 when event.branch == "main" {
  proc.run ["make", "verify"] within=3m retry 1 wait 5s else {
    set consecutive_failures += 1
    if consecutive_failures >= 2 {
      proc.run ["notify-send", "--", "deploy", f"failed {consecutive_failures} times"]
    }
    fail failed
  }
  set consecutive_failures = 0
}
```

## Level 3：日常命令与文件编排脚本层（`cotl run`）

当开发者从命令行主动运行脚本（`cotl run script.cotl`）时，往往需要持续读取外部流直到结束，或轮询分页接口直到返回为空。Level 3 为此放开了：

- `while VALUE { … }` 循环；
- 挂载点不设限额时，可以随流一直进行的流式循环（`for line in file.lines(path)`、`proc.lines(p)`、`script.lines`）；
- 递归函数与动作；
- 多核工作线程并发执行（`each x in items parallel N`）。

关键在于，**Level 3 依然严格遵守 `Value ∩ Step = ∅` 与字面具名动作约束**，从而带来传统脚本难以兼得的四项体验：

1. **第 1 步执行前完成全文件查错：** 第 180 行的拼写错误或参数类型不符会在第 1 行触碰磁盘前直接以状态码 `2` 拦截——彻底告别 Bash 部署跑了一半因拼错变量名而留下一半脏现场的事故。
2. **彻底消灭 Shell 引号与拆词炸弹：** `proc.run ["git", "commit", "-m", message]` 直接将参数列表传给操作系统 `execve`。哪怕有人写出 `proc.run ["sh", "-c", f"rm {target}"]`，编译器也会在检查阶段直接报错 `shell_placeholder`，并提示改用安全的位置参数传递。
3. **零样板代码的 CLI 与 `justfile` 双模式：**
   - 定义 `action main(...)` 时，参数列表自动映射为位置参数、`--flag` / `--no-flag` 选项与 `--help` 帮助文档；
   - 不定义 `main` 时，文件中每个公开 `action` 自动成为子命令（`cotl run tasks.cotl` 列出所有任务及注释说明，`cotl run tasks.cotl test --loud` 执行指定任务），用带类型检查与副作用审计的单一文件直接替代 `justfile`。
4. **进程组与临时目录自动兜底回收：** 凡由 `proc.start` 拉起的后台服务（未设 `stay=true`）以及由 `file.temp` 创建的临时文件/目录（未设 `keep=true`），无论脚本正常结束、中途报错还是收到 `SIGINT` / `SIGTERM` / `SIGHUP` 信号，宿主都会先执行 `defer` 块，随后自动终止子进程组并清理临时路径。

## 选型边界：何时用 `cotl`，何时交给通用编程语言

| 任务类型 | 推荐方案 | 原因 |
|---|---|---|
| 构建、发布、备份、CI 与数据迁移脚本（`10–400` 行） | **`cotl run`（Level 3）** | 强类型命令行参数、无引号逃逸隐患、自动回收子进程与临时目录、支持 `cotl effects` 审计与 `--dry-run` 空跑。 |
| 仓库日常多命令任务集 | **`cotl run tasks.cotl`（Level 3）** | 直接替代把每行丢给 `sh` 的 `justfile` / `Makefile`，兼具跨文件复用、`example` 测试与 `parallel N` 并发。 |
| 本机日志盯盘、定时任务与轻量 Webhook 响应守护 | **`cotl serve`（Level 2 + `keeps`）** | 每条规则在结构上必然终止，用 `held` 和 `mode` 控制触发与并发，对时间的等待可以跨越重启。 |
| 应用配置扩展、插件回调、热路径策略与 Agent 护栏 | **嵌入 `cotl`（Level 1 & 2）** | 直接替代内嵌 Lua 与 YAML 字符串模板：约 38 纳秒纯计算、核心零 `unsafe`、只能使用宿主挂载的能力、每次触发在结构上必然终止，并能在运行前列出文件可能请求的宿主操作。 |
| 重度数值算法、二进制协议解析或大型业务服务 | **Rust、Go 或 Python** | 用编译型或通用语言实现核心算法二进制，再由 `cotl` 通过 `proc.run` 或 JSON pack 干净地组合调度。 |
