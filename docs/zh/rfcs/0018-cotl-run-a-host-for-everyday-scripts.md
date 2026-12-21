---
title: "cotl run：面向日常脚本的运行宿主"
rfc: 18
status: accepted
created: 2026-11-29
affects:
  - architecture/cotl.md
  - handbook/engineering.md
---

## 摘要

`cotl run` 将 cotl 源文件作为日常脚本直接运行：用户在 shell 中启动脚本，脚本拉起外部程序、读写文件，最终返回退出状态码。它是 [RFC 0017](0017-a-language-for-rules-and-steps.md) 所定义的 cotl 语言的第二个宿主，且未向语言本身增加任何语法特性。其宿主环境（place）开放了该语言的第 3 级（Level 3）能力，因此脚本可以循环执行直至任务完成、按行流式读取文件或子进程输出、批量并发处理多个元素，以及复用项目内的其他 cotl 文件。每份脚本本质上就是一个动作（`action`），命令行传入的词即为其参数。脚本启动的子进程在运行期间直接向终端实时输出；若脚本需要捕获子进程的标准输出文本，则改调另一个专用动作获取字符串。子进程一旦以非 0 状态码退出，所在步骤即告失败；未被任何分支捕获的失败会直接转化为整个脚本的退出状态码。运行期间启动的后台子进程和创建的临时文件，都会随本次运行结束而自动清理。由于源文件遵循 cotl 规范，宿主会在执行第一步之前读完并校验整个文件，配套工具可静态列出脚本可能启动的程序与可能写入的文件，还能在不启动任何外部程序的前提下完成空跑试算（dry run）。各能力包（pack）收录的接口范围，均依据将 40 份日常脚本用 cotl 重写后的实测统计而定。版本 0 暂不支持事件规则与网络能力包，运行平台覆盖 Linux 与 macOS。

## 动机

开发者手边维护的日常脚本，核心逻辑恰恰就是 RFC 0017 所针对的场景：按序调用几个外部程序、做分支判断、失败重试、退出清理。这类脚本以往要么用 shell 编写——每执行到一行才临时解析整门语言的语法，拼错变量或命令名要等到实际跑过去才会暴露；要么用通用编程语言编写——运行前根本无法静态获知它会拉起哪些外部程序。在本 RFC 起草前，我们已经拿这类真实脚本对 cotl 做过一轮系统实测。

- **cotl 语言本身足以胜任日常脚本编写，短板主要出在宿主能力上。** 实验让 agent 仅凭一页语言说明和一页模拟宿主（stand-in host）说明，将 40 份脚本用 cotl 重写了一遍，其中包括 30 份公开的 shell 脚本、Python 脚本与 justfile，以及本仓库自身的 10 份脚本。经过一轮诊断修正后，全部 40 份程序均通过了语法检查器校验。根据 agent 记录的迁移说明，其中 17 份完整还原了原脚本的全部功能，23 份实现了部分功能（详见[用 cotl 重写日常脚本](https://nowa.im/cotty/zh/evidence/2026-11-everyday-scripts-written-in-cotl/)）。
- **最突出的缺失是终端实时输出。** 实验中的模拟宿主总是把子进程的输出全部缓冲起来，等进程结束后才一并返回。这导致 14 个评测单元丢失了子进程运行期间的实时输出，4 个单元丢失了标准输出与标准错误两个流的交错顺序。40 份程序中有 28 份不得不在调用外部程序后再多写一步来打印其输出，其中 17 份甚至专门为此封装了一个辅助动作。
- **其次是命令行与进程控制的边界场景。** 有 8 个评测单元需要返回 0 和 1 以外的退出状态码；6 个单元接收模拟宿主无法表达的命令行选项；6 个单元需要在后台启动子进程并感知其何时退出；还有 6 个单元需要自行指定临时目录的名称或存放位置。
- **极少数核心接口就覆盖了绝大多数需求。** 在模拟宿主提供的接口中，`proc.run` 出现在 40 份程序中的 37 份里，`out.print` 出现在 33 份里，`file.write` 出现在 22 份里。没有任何程序用到网络动作或时钟事件，仅有 2 份程序需要向用户交互提问。
- **大多数脚本接收的命令行参数很少。** 在这些脚本供用户直接调用的 139 个入口动作中，89 个不带任何参数，31 个仅带 1 个参数，19 个带 2 个及以上参数；拥有 2 个及以上必填参数（无默认值）的动作仅有 7 个。
- **资源清理是真实刚需。** 40 份程序中有 10 份使用了 `defer` 来清理临时目录、关闭后台子进程或注销登录状态。
- **若要替代日常小型 Python 脚本，所需能力超出了前 40 份样本展现的范围。** 在另外统计的 119 份解析命令行参数并拉起外部程序的公开 Python 脚本中，37 份包含 `while` 循环：其中 15 份仅用于等待或重试，另有 10 份还会在循环中持续读取陆续到达的数据（新行、消息或子进程退出状态），其余 12 份则是其他通用循环。14 份脚本存在并发执行逻辑。30 份脚本通过修改 `sys.path` 来导入同一项目内的其他代码文件，其中 21 份引入了上级目录。38 份脚本导入了 `hashlib`：其中 31 份调用了 `sha256`，22 份按原始字节读取文件（数据出自同一份实验记录）。

**如果维持现状不提供该宿主**，RFC 0017 的目标 10 就没有对应的运行宿主落地；用 cotl 为 cotty 编写规则的用户，仍不得不换用另一门语言编写配套脚本——agent 也得额外适配那门语言，且运行前没有任何静态检查保障。

本方案同时服务于维护日常工具脚本的开发者与代写脚本的 agent：agent 生成的脚本在真正执行之前，就能完成全文语法与类型检查、列出所有潜在外部副作用，并先行做一轮空跑试算。

## 目标与非目标

目标：

1. 一份 cotl 文件本身就是一条可执行命令：能接收命令行参数、拉起外部程序，并以退出状态码结束，供 shell、构建工具或其他脚本读取判断。
2. 子进程输出的内容在写入时即可实时显示在终端上；脚本仅在确实需要处理程序输出的地方才显式捕获文本。
3. 任何失败都不会被静默忽略：子进程退出状态码只要非 0，所在步骤即告失败；未捕获的失败必定令脚本以非 0 状态码退出。
4. 除非脚本显式声明保留，否则运行期间创建的一切资源（后台子进程、临时文件与临时目录）生命周期均不超过本次运行。
5. 在脚本实际运行前，用户或 agent 就能静态获知它可能启动哪些程序、写入哪些文件，并能在不启动任何外部程序的情况下完成试算。
6. 宿主不向 cotl 语言增加任何新关键字。宿主提供的全部能力均以数据形式声明在能力包中，其他程序同样可以挂载同一套能力包。
7. agent 仅凭语言说明与本宿主说明这两页文档即可编写脚本，并可参照迁移指南将 shell 脚本、justfile 或小型 Python 脚本改写为 cotl。
8. 能力包保持精简：只收录实测脚本真正高频使用的功能，其余需求直接调用外部命令即可完成。
9. 足以承接小型 Python 脚本的常见场景：支持循环运行直至任务完成、按行流式消费输入、批量并发或并行处理集合元素，以及复用项目内的共享代码文件。

非目标：

- **充当交互式或命令解释型 shell。** 宿主绝不把任何命令文本交给 shell 解析，不做分词、引号剥离或通配展开。每条外部命令都是由独立字符串组成的参数列表。
- **构建系统。** 不设构建目标（target），动作之间没有依赖图，也不做产物过期检查。
- **安全沙箱。** 脚本拉起的外部程序拥有与当前用户完全相同的系统权限。本宿主提供的是“事前可预知”，而非“运行时强制拦截”。
- **事件驱动规则。** 版本 0 中脚本执行完单个入口动作即退出。事件监听、`every` 定时触发和跨轮次持久化状态（`keep`）需要常驻运行的宿主支持，详见[开放问题](#开放问题)。
- **自动转译器。** 不提供将 shell 脚本机械转换为 cotl 的程序；脚本迁移由 agent 依据内置指南完成，并由 agent 注明无法等价迁移的差异点。
- **包管理器与脚本仓库。** 脚本仅按相对路径引用本地文件，不支持联网拉取依赖、不支持仅凭包名查找模块，也没有第三方包注册表。

## 先行方案

- **POSIX shell** 默认让子命令直接向终端输出；命令替换 `$( )` 则捕获子命令的标准输出并剥除末尾换行符。除非显式开启 `set -e`，否则失败的命令会被直接放过；退出清理由挂载在 `EXIT` 上的 `trap` 完成（参见 POSIX.1-2024，Shell Command Language）。
- **bash 提供了 `pipefail`**，未开启时管道的退出状态码仅取决于最后一条命令。GitHub Actions 默认使用 `bash -e` 执行步骤脚本，若步骤显式指定了 `bash` 还会一并开启 `-o pipefail`（参见其 Workflow syntax 文档）。在对 1,175 段此类工作流脚本的抽样统计中，81.4% 都是从头到尾顺序直跑的逻辑（详见[其他领域的自动化对语言有何需求](https://nowa.im/cotty/zh/research/experiments/2026-11-what-automation-in-other-fields-needs/)）。
- **Rust 与 Go 将子进程的两种调用模式明确拆开。** Rust 的 `Command::status` 让子进程直接继承父进程的标准流并返回退出状态码，`Command::output` 则捕获其输出内容一并返回；Go 标准库同样拆分为 `Cmd.Run` 与 `Cmd.Output`（参见各自标准库文档）。
- **just** 负责执行 `justfile` 中的 recipe。每个 recipe 按位置顺序接收参数，支持默认值及接收剩余全部参数的变长参数；名称以 `_` 开头的私有 recipe 不会出现在 `just --list` 中；recipe 内的每一行默认交给 `sh` 执行（参见其手册）。
- **Typer** 根据 Python 函数签名自动生成命令行接口：无默认值的参数映射为按位置传入的参数，有默认值的参数映射为按名称传入的选项（参见其文档）。
- **Deno** 默认在不授予文件读写、网络访问和子进程启动权限的情况下运行脚本，各项权限需通过命令行开关单独开启；其手册同时明确指出，一旦允许启动外部子进程，子进程自身的行为便不再受这些权限开关约束。
- **make、xargs 与 GNU parallel** 支持并行运行多条命令。使用 `make -j` 和 `xargs -P` 时，各子进程边运行边直接输出，终端上的行可能相互交错；`make --output-sync` 和 GNU parallel 则会先缓冲每条命令的输出，等该命令结束后再整段写出。当某条命令失败时，未加 `-k` 的 `make` 将停止启动新任务，并等待已在运行的任务结束（参见各自手册）。

## 设计方案

### 脚本即动作

```text
#!/usr/bin/env -S cotl run
# Builds the site and puts it on a server.
action main(server, dry: bool = false) {
  proc.read ["git", "status", "--porcelain"] as changes
  if changes != "" { fail "commit the changes first" }
  proc.run ["make", "build"]
  proc.run ["rsync", "-a", "--delete"] + (if dry then ["--dry-run"] else []) + ["public/", f"{server}:/srv/site/"]
    retry 2 wait 10s
  out.print f"the site is on {server}"
}
```

脚本文件中名为 `main` 的动作即为默认执行入口，其参数列表直接映射为命令行接口（如 `./deploy.cotl web1 --dry`）。文件首行若以 `#!` 开头则视为普通注释，因此脚本赋予可执行权限后可直接按文件名调用。

若文件中未定义 `main`，则整份文件就像 `justfile` 一样充当一组子命令集合：所有名称不以 `_` 开头的动作各是一条子命令，由命令行的第一个词指定要运行哪一个。

### 直接运行程序，或捕获其标准输出

- **`proc.run`** 启动外部程序并等待其结束。子进程直接共享脚本的终端：输出内容实时呈现，且能与用户交互提问。该步骤返回包含子进程退出状态码的记录。
- **`proc.read`** 启动外部程序并捕获其写入标准输出的全部文本。该步骤返回去除末尾换行符后的字符串，行为与 shell 的 `$( )` 一致。

只要子进程以非 0 状态码退出，上述两个动作都会触发步骤失败，从而保证后续步骤仅在前序命令成功时才会继续执行。对于 `grep`、`diff` 这类用特定非 0 状态码表示正常业务结果的程序，可通过 `ok=[0, 1]` 显式声明哪些状态码不算失败。

每条命令都是字符串列表，全程不经过 shell 解析；因此无论变量值内部包含空格还是特殊字符，传给目标程序时永远严格作为单个参数。

### 条件循环、按行流式读取与并发执行

脚本运行在语言的第 3 级（Level 3）宿主环境下——这是 cotty 内部任何宿主环境都未开放的级别：

- **`while` 循环**持续执行循环体直至条件不再成立，适用于持续翻页拉取接口直至返回空页、或在执行过程中不断产生新待办项的任务。
- **按行流式遍历的 `for`** 逐行消费数据流，随到随读，绝不在内存中一次性缓存全部内容：包括按行读文件的 `file.lines(path)`、按行读标准输入的 `script.lines`，以及按行读取以 `output="read"` 启动的后台子进程输出的 `proc.lines(program)`。
- **逐元素批量调用（`each`）** 可对列表中的每个元素执行同一操作，配合 `concurrent N` 或 `parallel N` 即可每次并发处理 N 个元素。使用 `concurrent` 时，各次调用在当前运行实例内交替推进，适合等待外部子进程或定时器的 I/O 密集型场景；使用 `parallel` 时，对当前文件自定义动作的各次调用会脱离主运行实例，分发到机器的多个 CPU 核心上独立并行执行。
- **`use "lib/git.cotl" as git`** 可导入项目内其他 cotl 文件定义的函数与动作。

```text
#!/usr/bin/env -S cotl run
use "lib/pictures.cotl" as pictures

# Makes a small copy of each picture that has none yet, four at a time.
action main(folder = ".", width: int = 800) {
  let todo = [p for p in file.glob(path.join(folder, "*.jpg")) where not file.exists(pictures.small(p))]
  proc.run ["convert", p, "-resize", text(width), pictures.small(p)] each p in todo parallel 4
  out.print f"{len(todo)} pictures made smaller"
}
```

上述 4 个 `convert` 进程在运行期间直接向终端输出，因此它们的输出行可能交错出现。一旦其中某个进程失败，宿主将不再启动后续新任务，并在等待已在运行的进程结束后，以输入列表中位置最靠前的那个失败进程的状态码终止脚本。

在上例中改写为 `concurrent 4` 效果完全相同：无论写哪个修饰词，能力包内置动作均由宿主直接调度，拉起 4 个外部程序本来就是 4 个独立操作系统进程。两者的真正差异体现在调用当前文件内定义的计算密集型动作时：

```text
# Counts the words of each file of a folder, on every core.
action main(folder = ".") {
  _words p each p in file.glob(path.join(folder, "*.txt")) parallel 8 as counts
  out.print f"{sum(counts)} words"
}

action _words(p: text) {
  let n = 0
  for line in file.lines(p) {
    set n += len(split(line, " "))
  }
  return n
}
```

对 `_words` 的每一次调用都会在宿主的工作线程中作为独立的运行实例执行。它除了自身接收的参数外，与主运行实例完全隔离，因此无法读取脚本的标准输入，也无法等待其他步骤启动的后台子进程——若写出此类访问，`cotl check` 会直接报错拦截，并提示改用 `concurrent`。

### 随运行自动清理的资源

无论一次运行是正常完成、因错失败，还是被信号中断，在执行完语言层面的 `defer` 延迟清理步骤之后，宿主都会自动执行以下收尾工作：

- 终止本次运行通过 `proc.start` 启动且仍在运行的后台子进程；
- 删除本次运行通过 `file.temp` 创建的临时文件或临时目录。

若脚本确实需要保留后台进程或临时文件，可在调用处显式指定 `stay=true` 或 `keep=true`。这样一来，`defer` 只需留给那些只有脚本自身业务逻辑才知道该如何回滚的清理操作。

### 退出状态码

- 正常执行完毕时返回状态码 `0`。
- 运行因错终止时：若失败结果携带 `exit_status`，则返回该状态码；若子进程是被信号终止的，则返回 `128 + 信号编号`；其余情况统一返回 `1`。由于 `proc.run` 失败时自带子进程的退出状态码，编写包装脚本时无需额外编写任何状态转发代码，就能原样透传被包装程序的退出码。
- 脚本可通过 `script.fail` 主动指定退出状态码，例如 `script.fail "usage: deploy SERVER" status=2`。
- 状态码 `2` 表示脚本尚未执行任何实质步骤便被拒绝：源文件存在语法/检查错误，或命令行参数不合法。

### 运行前的静态检查与试算

- **执行前先完整解析并校验全文件。** 即便最后一行写错了标识符名称，宿主也会在执行第一步之前直接拦截报错，并给出出错行号与修复提示。
- **`cotl effects`** 静态列出脚本可能启动的每个程序、可能写入或删除的每个文件，同时展示源码中写明的参数字面量；只要源码结构可静态确定上界，还会给出每项操作最多可能执行的次数（位于 `while` 循环或按行流式 `for` 循环内的调用无法静态给出次数上界）。
- **`cotl run --dry`** 针对给定的命令行参数对脚本做一轮完整试算，全程不启动任何外部程序，仅按序打印出本次运行将会发起的每一次动作调用。

### 脚本宿主有意省略的能力

各能力包仅收录前文 40 份实测程序中至少有 3 份用到的功能及其配套基础能力。其余需求只需拉起一个外部程序即可解决：要打包归档就调 `tar`，要抓取网页就调 `curl`。唯一破例收录的是关于脚本自身与宿主机环境的静态事实（fact）——先前的频次统计无法将它们与自定义变量名区分开，而且脚本若不额外拉起外部程序就无从获知这些信息。文件哈希计算与按行流式读取则是依据另一组统计（119 份 Python 脚本）纳入的：在最初的 40 份样本中仅有 2 份计算了哈希，而在那 119 份 Python 脚本中有 38 份导入了 `hashlib`。

## 规范

本节定义 `cotl run` 运行宿主的完整规范：如何加载脚本文件并解析命令行、运行如何推进与收尾、宿主环境（place）配置、内置能力包、宿主错误码，以及为 `cotl` 命令行工具新增的子命令。底层语言、能力包机制、宿主环境模型与基础工具均遵循 [RFC 0017](0017-a-language-for-rules-and-steps.md#规范)。本规范面向脚本编写者、agent 开发者、挂载同一套能力包的其他宿主实现者，以及测试套件。规范性要求使用“必须（must）”“应当（should）”和“可以（may）”表述。

### 稳定性与版本

当前为版本 0。`cotl describe` 会输出各个能力包的版本号。在 `cotl` 正式发布该特性之前，本文档内容尚不作向后兼容承诺。在同一主版本内，除遵循 RFC 0017 对能力包的兼容性约束外，还保证：

- `cotl run` 各命令行选项的语义保持不变；
- 只要入口动作的参数签名不变，从命令行词序列到动作参数的映射规则保持不变；
- 退出状态码的含义保持不变。

### 快速上手

将前文[脚本即动作](#脚本即动作)一节中的 `deploy.cotl` 设为可执行文件后：

```text
$ ./deploy.cotl
usage: deploy.cotl SERVER [--dry]
  Builds the site and puts it on a server.
  SERVER  text
  --dry   bool, false without it
$ echo $?
2
$ cotl effects deploy.cotl --json
{"kind": "effect", "file": "deploy.cotl", "line": 4, "in": "main", "name": "proc.read", "effect": ["starts"], "with": {"command": ["git", "status", "--porcelain"]}, "computed": [], "times": 1}
{"kind": "effect", "file": "deploy.cotl", "line": 6, "in": "main", "name": "proc.run", "effect": ["starts"], "with": {"command": ["make", "build"]}, "computed": [], "times": 1}
{"kind": "effect", "file": "deploy.cotl", "line": 7, "in": "main", "name": "proc.run", "effect": ["starts"], "with": {}, "computed": ["command"], "times": 3}
{"kind": "effect", "file": "deploy.cotl", "line": 9, "in": "main", "name": "out.print", "effect": ["prints"], "with": {}, "computed": ["text"], "times": 1}
{"kind": "summary", "files": 1, "effects": 4, "errors": 0}
$ ./deploy.cotl web1
```

最后一条命令正式执行脚本：`make` 和 `rsync` 在运行过程中直接将进度输出到终端；脚本最终以 `0` 退出，或在某个子程序失败时返回该程序的退出状态码。

### 术语与不变量

| 术语 | 含义 |
|---|---|
| 脚本（Script） | 交由 `cotl run` 执行的 cotl 源文件。 |
| 入口（Entry） | 命令行启动的脚本动作：存在 `main` 时为 `main`，否则为命令行首个词指定的公开动作。 |
| 命令（Command） | 字符串列表：首元素为可执行程序名或路径，后续元素为其参数。 |
| 后台子进程（Started program） | 由 `proc.start` 拉起、与当前脚本并发运行的子进程句柄。 |
| 退出状态码（Status） | 进程退出时返回的整数状态码，取值范围为 `0`–`255`。 |
| 行流（Lines） | 符合 RFC 0017 定义的数据流（stream），元素依次来自文件、标准输入或子进程输出的每一行文本（均不含行尾换行符）。 |

除 RFC 0017 规定的语言级不变量外，本宿主额外保证以下不变量：

1. 宿主绝不将任何文本交给 shell 解释；命令列表中的每个元素均原封不动地作为单个参数传给目标程序。
2. 源文件存在任何语法、类型或检查错误时，脚本绝不执行任何步骤。
3. 只要子进程的退出状态码不在当前步骤 `ok` 参数允许的列表中，该步骤即告失败。
4. 只要运行结束时宿主自身未被强制杀死，无论本次运行以何种方式结束：所有未指定 `stay` 的 `proc.start` 后台子进程（包括仍留在该子进程进程组内的所有后代进程）均已终止，所有未指定 `keep` 的 `file.temp` 临时文件或目录均已删除。
5. 因失败而终止的运行，退出状态码绝不可能为 `0`。
6. `cotl run --dry`、`cotl effects` 与 `cotl check` 绝不实际执行任何外部动作。
7. 单次运行实例在同一时刻只推进一个步骤。带 `concurrent` 的逐元素批量调用在单次运行内交替推进各自步骤，而它们所等待的外部 I/O 则并发进行；带 `parallel` 的调用在执行当前文件的自定义动作时，每次调用都会交由宿主的独立 worker 作为隔离的运行实例并行执行，且其最终语义结果与交替执行完全一致。

### 格式与语义

#### 脚本文件

- 脚本必须是遵循 RFC 0017 语法的 UTF-8 编码文件，连同它通过 `use` 引用的所有文件一起，在 `run` 宿主环境下解析。
- 脚本可以在首行声明自身期望的宿主环境，语法遵循 RFC 0017 关于[在文件首行声明宿主环境](0017-a-language-for-rules-and-steps.md#文件级挂载点声明place)的规定。写 `place run` 等价于不写该行时的默认行为。写 `place "FILE"` 则以脚本所在目录为基准解析相对路径，加载对应的宿主环境定义文件，校验规则与命令行传入 `--place FILE` 完全一致；若首行声明与 `--place` 同时出现，两者必须指向同一个文件。一旦首行声明与 `--place` 冲突、指定了 `serve` 或本宿主不存在的环境名、直接指定了能力包或事件源定义行，或者所指文件无法作为合法宿主环境加载，宿主都会在该行对应位置报告 `not_here` 诊断项，输出到标准错误并以状态码 `2` 退出，不执行任何步骤。
- 在执行任何动作之前，宿主会先完整读取入口文件及其引用的全部文件，并求值验证其中编写的所有内联示例（example）。只要存在静态错误或某条示例断言不成立，宿主便将诊断项输出到标准错误并以状态码 `2` 退出。
- 以 `#!` 开头的首行与普通 `#` 行一样视为注释，且不计入紧随其后的动作的文档说明。
- 由于本宿主环境不挂载任何事件且不支持状态持久化（`keeps: false`），依据 RFC 0017，事件规则与 `keep` 声明在此处均会触发 `not_here` 错误。
- 若文件中定义了动作 `main`，则入口固定为 `main`。否则，入口由文件名之后的第一个命令行词在所有不以 `_` 开头的动作中指定；这类公开动作允许使用步骤起始关键字（如 `stop` 或 `wait`）命名——按 RFC 0017 规定，这类名称虽不能在脚本内部作为步骤直接调用，但可由命令行正常点名启动。若首个词未匹配任何公开动作，或文件名后未传入任何词，宿主会将全部公开动作及其首行注释说明打印到标准错误，并以状态码 `2` 退出；若首个词为 `--help`，则将该列表打印到标准输出，并以状态码 `0` 退出。通过 `use` 导入的其他文件中的动作不作为命令行入口。

#### 命令行解析

`cotl run [--dry [--assume NAME=VALUE …]] [--trace] [--place FILE] [--parallel WAY] FILE [WORD …]`

| 选项 | 作用 |
|---|---|
| `--dry` | 对本次运行做空跑试算，不实际触发任何外部动作：按 `--trace` 的单行格式向标准输出逐行打印本次运行将会发起的每一次调用，行为与对同一入口及参数执行 `cotl try` 一致。每个动作默认返回 `none`，也可通过位于 `FILE` 之前的 `--assume NAME=VALUE` 指定模拟返回值（其中 `VALUE` 采用 cotl 源码字面量写法，`NAME` 为当前宿主环境中的动作名或事实名）；若执行到未带 `else` 分支的 `script.fail`，试算即在该处按失败终止。事实（fact）默认按真实运行读取，但若 `--assume` 指定了同名事实，则无论传入什么参数均返回该假定值；若为流（stream）指定列表，则逐个产出列表元素。与 RFC 0017 示例求值一致，`wait` 不会实际休眠等待。当标准输入不是终端时照常读取；若是终端，则 `script.input` 为空字符串，`script.lines` 为空流。由于未实际启动子进程，遍历 `proc.lines` 的 `for` 循环不会产出任何行。试算过程受 RFC 0017 为静态试算设定的步数与资源上限约束，输出末尾会指明停止位置：失败行号与退出状态码均与真实运行一致。试算期间所有调用均在单线程内顺序完成；单次调用格式化后的文本若超过 64 MiB，则以 `limit` 失败。 |
| `--trace` | 在每次动作调用实际执行前，将其文件位置与完整调用表达式打印到标准错误。格式为 `FILE:LINE: ` 后接源码形式的调用写法：主参数直接写值而不带参数名，其余命名参数写作 `NAME=VALUE`，所有值均按 RFC 0017 字面量格式序列化。若单次调用序列化后超过 64 MiB，参数部分省略为 `…`。 |
| `--place FILE` | 从指定文件加载自定义宿主环境配置，并绑定本宿主内置的能力包。自定义环境的权限与配额只能是默认 `run` 环境的子集，绝不能超出：凡是挂载了 `run` 未开放的接口名、开启了 `keeps`、语言级别更高、`parallel` 并发度更大，或放宽了任意资源上限的配置均会被拒绝，且报错信息会逐项列出所有超出范围的设置。也可在脚本首行用 `place "FILE"` 替代该命令行选项。 |
| `--parallel WAY` | 指定带 `parallel` 的批量调用在执行当前文件的自定义动作时采用何种后端。`threads`（默认）：使用宿主内部的工作线程，最大并发数等于调用处声明的数值；`processes`：使用 `cotl` 工具派生的独立子进程，并发数相同，若某个子进程因崩溃故障异常退出，仅该次调用以 `lost` 失败而主运行可继续处理；`turns`：退化为在主运行实例内交替执行，行为与 `concurrent` 相同。 |

工具自身的选项写在 `FILE` 之前，按工具所有子命令共用的规则解析（见 [RFC 0017](0017-a-language-for-rules-and-steps.md#命令行工具-cotl)）：值取下一个词或写在 `=` 之后；只接受一个值的选项只能出现一次，同一名字的 `--assume` 也只能出现一次；`--` 结束选项；`--help` 或 `-h` 打印 `cotl run` 的用法。`FILE` 之前若出现以 `-` 开头且不属于上表的词，宿主直接报错拒绝，并输出该子命令的用法行。`FILE` 之后的全部词均归脚本所有，并按以下规则解析为入口动作的参数：

1. 从左到右依次扫描所有词。在遇到单独的分隔词 `--` 之前，凡以 `-` 开头的词均视为选项——但单独一个 `-` 以及带负号的数字字面量（如 `-4`、`-0.5`）除外（因为合法参数名绝不以数字开头）。在 `--` 之后的所有词一律不再视为选项。凡被识别为选项的词绝不会回退为第 5 条的位置参数；若它未能匹配任何参数名，直接按第 8 条报错。
2. 长选项 `--NAME` 对应参数 `NAME`，其中选项词里的连字符 `-` 自动映射为参数名里的下划线 `_`。名称仅由单个字母组成的参数，使用短选项 `-N`。不支持短选项合并连写（`-fv` 不会拆解为 `-f` 与 `-v`，而是视为未知选项），也不支持将短选项与参数值紧贴连写（`-j8` 同样视为未知选项）。
3. 非布尔选项从紧随其后的下一个词（无论该词以什么字符开头）取值，或从等号右侧取值（如 `--NAME=VALUE`、`-N=VALUE`）。一旦某个词被当作选项值消费掉，它就只是普通字符串值，不再触发选项解析、`--` 分隔或 `--help`。`bool` 类型的参数不接收外部值：长参数用 `--NAME` 置为 `true`、`--no-NAME` 置为 `false`，单字母参数则用 `-N` 与 `--no-N`；但如果动作签名中恰好显式定义了名为 `no_NAME` 的参数，则 `--no-NAME` 优先绑定到该参数。
4. `list` 类型的参数每次出现同名选项时向列表追加一个元素；其余所有类型的参数选项最多只能出现一次。
5. 无论选项出现在命令行的哪个位置，都先完成选项提取；随后将剩余的所有非选项词，按动作签名的声明顺序依次填入尚未赋值的参数（自动跳过 `bool` 类型参数）。若签名中存在 `list` 类型的位置参数，它会吸收当前位置及之后剩余的全部非选项词。
6. 参数值的类型转换规则：`text` 类型直接使用原词文本；`int` 与 `num` 解析为数值（允许前导 `-`）；`enum` 必须精确匹配枚举允许的字符串之一；`record` 按 JSON 对象解析。
7. 选项中若出现 `--help`（且入口动作自身没有定义名为 `help` 的参数），宿主向标准输出打印用法说明并以状态码 `0` 退出。扫描按从左到右顺序生效：若在遇到 `--help` 之前已经触发了第 8 条的参数错误，则直接报错退出，不会走到后面的 `--help`。
8. 凡遇到未知选项、缺少参数值的选项、重复传入的单值选项、超出参数个数的位置词、类型解析失败的参数值，或缺少默认值的必填参数未获赋值，宿主一律向标准错误打印用法说明并以状态码 `2` 退出，不执行任何步骤。

自动生成的用法说明包含三部分：首行展示脚本名及按命令行语法排列的参数概览，接着输出入口动作上方的注释说明行，最后逐行展示每个参数的类型与默认值。

#### 运行过程与终止清理

- 宿主按 RFC 0017 定义的运行语义，依次执行入口动作中的各个步骤。
- 由于本宿主不会接收底层文件系统或变量变更推送，`wait until` 会每隔 `100 ms` 重新求值一次条件表达式。
- **并发调用项（`concurrent` 与 `parallel` 的共性）。** 在逐元素批量调用中指定 `concurrent N` 或 `parallel N` 时，同一时刻最多有 `N` 个调用项处于活跃状态；且按 RFC 0017 的统计口径，整次运行全局并发活跃数绝不超过宿主环境配置的 `parallel` 上限。无论外部子进程是由批量调用本身直接拉起，还是经由自定义动作间接拉起，运行期间都会直接向脚本的标准输出打印，因此多个子进程的输出行可能交错出现；如需隔离各自输出，可改用 `proc.read` 或通过 `to` 将每个子进程重定向到独立文件。除非显式传入 `input`，否则这类并发子进程默认不绑定标准输入。`within` 超时按每个调用项独立计时。一旦某个调用项失败，后续处理遵循 RFC 0017：立即停止启动尚未开始的元素，等待已在运行的调用项收尾。若运行期间收到中断信号，宿主会将该信号转发给所有调用项正在等待的子进程。
- **跨 worker 隔离并行（`parallel` 调用自定义动作）。** 当带 `parallel` 的批量调用作用于当前文件内定义的动作时，各调用项由独立 worker 执行：默认使用宿主进程内的工作线程，传入 `--parallel processes` 时则使用独立子进程。每当有新调用项到来且当前无空闲 worker 时才按需创建新 worker，因此常驻 worker 数量取决于调用声明与环境上限共同决定的实际峰值并发数，不受宿主机物理 CPU 核心数限制。已创建的 worker 会一直存活至整次脚本运行结束，并直接复用宿主启动时读入内存的源码文本完成脚本装载，既让后续调用免去重复初始化开销，也保证不会二次读取磁盘文件。每个 worker 在执行单个调用项期间都充当独立的微型宿主：自行拉起并等待该调用项的子进程、读取文件与行流、输出打印内容。调用项内部通过 `file.temp` 创建的临时路径，在该调用项结束后移交主运行实例统一托管，随整次运行结束一并清理。传入调用项的参数与传回的返回值（或失败信息）均经深拷贝序列化传递，任意两个线程之间绝不共享可变值对象。若 `parallel` 直接作用于内置能力包动作，则仅有单核耗时可能较长的 `file.write`、`file.copy`、`file.move` 与 `file.remove` 四个文件操作会分发给 worker 并行执行；其余能力包动作仍在主运行循环内按 `concurrent` 模式调度。
- **隔离并行调用的槽位配额。** 宿主环境的 `parallel` 上限由主运行实例及其派生的全部隔离调用项共同分摊。若被并行调用的自定义动作内部（含其直接或间接调用的其他动作）不包含任何 `concurrent` 或 `parallel` 批量调用，则每个调用项仅占用 `1` 个并发槽位；反之，若内部仍含嵌套并发，则每个外层调用项占用 `place.parallel ÷ 外层调用声明并发数`（向下取整，至少为 `1`）的配额，其内部嵌套调用在同一时刻最多也只能并发运行该配额数（例如在本宿主默认上限 `64` 下，外层写 `parallel 8` 时，每个外层调用项内部各自拥有 `8` 个并发槽位）。
- **绑定主运行实例的专属接口（`of_run`）。** 本宿主能力包中将 `script.input`、`script.lines`、`proc.start`、`proc.wait`、`proc.stop` 和 `proc.lines` 标记为 `of_run`：标准输入全局只有一份，后台子进程也仅归启动它的那个运行实例追踪并清理。依据 RFC 0017，由 `parallel` 分发执行的自定义动作禁止访问任何 `of_run` 接口——如需使用相关数据，脚本应先在主运行中读取再通过参数显式传入，或将调用方式改为 `concurrent`。
- **运行结束时对隔离 worker 的清理。** 收到中断信号时，每个活跃 worker 均按与主运行相同的流程终止当前调用项：向其子进程发送信号并给予 `5 s` 退出宽限期，随后执行该调用项自身的 `defer` 步骤，且全过程共享主运行 `15 s` 的 `defer` 总时限；若收到第二次信号则立即强制终止。在多进程 worker 模式下，一旦检测到父宿主进程消失，worker 子进程会自行跑完当前调用项的 `defer` 收尾步骤后立即退出。各 worker 进程直接向标准输出写入：当标准输出连接到管道时，长度不超过 `4,096` 字节的单行保证原子完整写出，超长行则可能与另一 worker 的输出穿插截断。
- **运行正常或失败结束时的自动清理。** 无论运行正常完成还是因错失败，在执行完所有 `defer` 步骤之后，宿主都会按“后启动先终止（LIFO）”的逆序逐一关闭所有未指定 `stay` 且仍在运行的 `proc.start` 后台子进程，随后删除所有未指定 `keep` 的 `file.temp` 临时文件与目录。
- **后台子进程拥有独立的进程组。** `proc.start` 启动的子进程位于新建的独立进程组中：终端直接发出的信号不会波及它，它派生的后代进程除非自行脱离，否则也都留在该进程组内。后台子进程句柄记录的 `pid` 始终是首个程序（即进程组组长）的进程号，使用 `pipe` 管道时同样如此。已退出的后台子进程在脚本显式调用 `proc.stop` 或整次运行结束之前，宿主会一直保留其僵尸句柄而不提前彻底释放，以防操作系统在此期间将该 PID 复用给无关新进程；但同时保留的已退出句柄超过 `64` 个时，宿主会释放最早结束的那一个，此后若再对该句柄调用 `proc.stop` 将不再发送任何信号。相反，`proc.run` 与 `proc.read` 启动的程序留在脚本自身的进程组内：既能直接接收终端信号，也能读取终端输入。
- **终止子进程的信号升级机制。** 终止程序时先发送 `TERM` 信号；若等待 `5 s` 后仍有残留进程未退出，则补发 `KILL` 信号。对于 `proc.start` 启动的后台子进程，这两次信号均发送给整个进程组；对于因达到步骤 `within` 时限而超时的前台步骤，信号仅发送给该步骤自身的程序。
- **宿主无权发信号终止的程序。** 操作系统可能拒绝宿主向目标进程发送信号——例如通过 `sudo` 切换到了其他用户身份运行的子进程，或宿主自身运行在禁止发送任何信号的系统调用过滤规则之下。由于宿主的信号无法终止此类进程，宿主不会无限等待它退出。对此类进程调用 `proc.stop` 会以 `refused` 错误失败：若首个信号即遭系统拒绝则立即失败，否则在 `5 s` 后补发 `KILL` 遭拒时失败。若步骤因 `within` 超时或随整次运行结束而需要终止子进程，宿主在发出 `TERM` 后仍等待 `5 s`，待补发 `KILL` 遭拒后即结束等待：属于 `within` 超时的步骤照常以 `late` 失败。到整次运行收尾阶段，宿主不再阻塞等待此类失控进程，而是针对每个本应终止却仍在运行的进程向标准错误输出一行告警：`FILE: refused: NAME, process NUMBER runs on: the system does not let this host signal it`；若脚本原本即将以状态码 `0` 正常退出，此时退出码会被强制改为 `1`——因为运行拉起的进程仍有残留，返回 `0` 会掩盖这一异常（已自行正常退出的进程不触发此项报错，已不存在的进程视为已终止）。若系统过滤器彻底禁止宿主发送任何信号（导致宿主连探测进程组内是否还有存活成员都无法执行），则只要后台任务直接拉起的顶层程序均已退出，即视为整个后台任务已结束。
- **外部信号处理。** 收到 `INT`、`TERM` 或 `HUP` 信号时，宿主按 RFC 0017 规范终止当前运行。若当前步骤正在等待某个子进程（且操作系统尚未直接向该子进程投递同一信号），宿主会将该信号转发给它，并给予 `5 s` 退出宽限期；超时未退出的进程将被发送 `KILL`，若宽限期内再次收到同类信号则立即发送 `KILL`。对于纯计算而不调用宿主动作的脚本循环，宿主在计量语言步数配额（units）的检查点处响应中断；对于宿主自身执行的耗时操作（如计算大文件哈希、递归通配遍历、递归复制目录），则在内部工作分片之间响应中断。信号到达时运行若正处在某个 `defer` 块中途，则按 RFC 0017 的规定先把该 `defer` 块执行到底：清理步骤正在等待的结果照常等待，由外部进程单独发给宿主进程的信号不会转发给它的子进程。由操作系统直接投递给该子进程的信号则不经过宿主：终端的 `Ctrl+C` 会发给本次运行的所有进程，服务管理器向单元内每个进程发信号时也是如此。子进程若因此退出，对应的清理步骤即告失败，除非有 `else` 接管，否则该 `defer` 块随之终止。照常等待的只有清理步骤发出的调用：信号到达时正在密集计算的清理步骤以 `limit` 失败；宿主当时正为清理步骤执行上述耗时操作的，该步骤同样以 `limit` 失败。进入 `defer` 收尾阶段后共有 `15 s` 执行时限（长于单次 `proc.stop` 默认等待的 `5 s`）；到点仍在等待的子进程按 `within` 超时规则强制终止，若期间再次收到中断信号则立即中止 `defer` 阶段，连同其正在等待的子进程一并终止。随后按上文流程完成最终资源清理。
- **标准输出或标准错误读端关闭。** 当读取脚本标准输出或标准错误的下游进程提前关闭管道时，`out.print` 或 `out.error` 的写入操作会按收到 `PIPE` 信号的方式优雅终止本次运行，而宿主进程自身不会被 `SIGPIPE` 直接杀死：`defer` 步骤依然拥有 `15 s` 收尾时间，随后照常执行运行结束清理。清理步骤向读端已关闭的输出写入时，写入内容直接丢弃，该步骤视为已完成，所在 `defer` 块照常执行到底。
- **阻塞在底层系统调用中的宿主。** 若宿主因打开无人写入的命名管道（FIFO）等原因长期阻塞在不可中断的系统调用中而无法及时处理首个信号，只要在首个信号之后间隔 `2 s` 及以上收到第二个中断信号，宿主便会立即以状态码 `128 + 信号编号` 强制退出，不再执行任何收尾清理。
- **时间显示**一律采用 UTC，本宿主不读取本地时区数据库。
- **被系统直接 `KILL` 杀死的宿主**无法执行上述任何清理步骤。

| 运行结束情形 | 退出状态码 | 标准错误输出 |
|---|---|---|
| 正常执行完毕 | `0` | 无输出。 |
| 正常执行完毕，但因系统拒绝信号导致本应终止的子进程仍在运行 | `1` | 每个残留进程输出一行告警。在下表其他结束情形中若同时存在残留进程，同样在原有输出之后追加该告警行，但不覆盖原有的非 0 退出码。 |
| 因错失败，且失败对象的 `result` 为包含 `1`–`255` 整数 `exit_status` 的记录 | 该 `exit_status` 值 | 输出一行 `FILE:LINE: CODE: MESSAGE`（依次为文件名、失败步骤所在行号、错误码与错误消息）；若错误消息为空字符串则不输出任何内容。 |
| 因 `signal` 错误失败，且 `result` 指明了信号名称 | `128 + 信号编号` | 输出上述错误行；但若信号为 `PIPE` 则不输出任何内容。 |
| 因其他原因失败 | `1` | 输出上述错误行。 |
| 未开始执行：源文件存在静态错误，或命令行参数不合法 | `2` | 输出静态检查诊断项，或输出命令行用法说明。 |
| 被外部信号直接中断结束 | `128 + 信号编号` | 无输出。 |

入口动作 `main` 的返回值（若有）一律忽略不用。

#### 宿主环境（place）

```json
{"place": "run", "level": 3, "packs": ["clock", "env", "file", "files", "proc", "out", "script"],
 "only": ["clock.now", "env", "file.*", "proc.*", "out.*", "script.*"],
 "keeps": false, "parallel": 64, "limits": {"text": 67108864, "list": 1000000}}
```

- `clock`、`env` 与 `file` 为 RFC 0017 定义的标准能力包。本环境不挂载任何事件源。
- 环境语言级别为第 3 级，且不对真实运行设置 `units`（步数上限）与 `calls`（调用次数上限）：脚本要么正常跑完所有步骤，要么遇错停止，要么由用户主动中断。但文件内联示例求值与 `--dry` 空跑试算仍受 RFC 0017 为静态试算规定的配额上限约束。
- 所有不以 `/` 开头的相对路径均以 `script.cwd` 为基准解析。但传给子进程的 `command` 参数列表中的普通参数词不做此类路径改写——它们原样交给目标程序，由目标程序在自身启动目录下自行解析。
- `parallel` 与 `limits` 的具体数值目前为暂定值。单个字符串上限设为 `64 MiB`、单个列表上限设为 `1,000,000` 个元素（RFC 0017 默认值分别为 `1 MiB` 与 `100,000`），原因在于本宿主常将外部程序的整段标准输出作为单个字符串读入内存：例如本仓库 173 次提交的 `git log` 输出约为 `0.2 MiB`；若加上 `-p` 则达到 `73 MB`，超出了单字符串上限，此类大体积输出应改用按行流式读取。这两项放宽后的配额仅适用于无需将状态持久化落盘的一次性运行。

#### proc 能力包

| 名称 | 类别 | 返回值 |
|---|---|---|
| `proc.run` | 动作；主参数为 `command` | `{exit_status}` |
| `proc.read` | 动作；主参数为 `command` | 子进程写入标准输出的文本内容 |
| `proc.start` | 动作；主参数为 `command` | 后台子进程句柄：包含 `pid` 字段的记录 |
| `proc.wait` | 动作；主参数为 `program` | 后台子进程退出后的 `{exit_status}` |
| `proc.stop` | 动作；主参数为 `program` | `{exit_status}`；若由信号终止则返回 `{signal}` |
| `proc.which(name)` | 事实 | 执行同名命令时将会启动的可执行文件路径；未找到时为 `none` |
| `proc.lines(program)` | 事实（流） | 后台子进程写入标准输出的文本行流，随写随读、逐行产出（均不含行尾换行符） |

前三个动作的副作用标记（effect）为 `starts`，`proc.stop` 为 `signals`，`proc.which` 与 `proc.lines` 为 `reads`。

| 参数 | 适用接口 | 类型 | 含义 |
|---|---|---|---|
| `command` | `run`、`read`、`start` | 非空字符串列表 | 目标程序及其参数列表。程序名不含 `/` 时，在传给该子进程的 `PATH` 环境变量中查找；程序名含 `/` 但不以 `/` 开头（相对路径）时，以该子进程的启动目录为基准解析（与 shell 执行 `cd` 后再运行 `./build.sh` 的行为一致，宿主会在启动前将其补全为完整路径）。由操作系统内核直接装载执行的二进制程序，其 `argv[0]` 仍保持调用处书写的原样；而通过首行 shebang（如 `#!/bin/sh`）启动的解释型脚本，则会收到补全后的完整路径，与从 `PATH` 中查找到时一致。 |
| `folder` | `run`、`read`、`start` | 字符串 | 子进程的工作目录；省略时默认为 `script.cwd`。 |
| `env` | `run`、`read`、`start` | 记录（`record`） | 在继承脚本当前环境变量基础上叠加或覆盖的变量；将某键的值设为 `none` 可从子进程环境中移除该变量。 |
| `mask` | `run`、`read`、`start` | 字符串 | 当前步骤新建文件时的权限掩码（umask），写为不超过 `"777"` 的八进制数字字符串（如 `"077"`），表示新建文件需屏蔽掉的权限位——同时作用于重定向参数 `to` 创建的文件以及该步骤子进程（及其派生进程）自行创建的文件。若 `to` 指向的文件原本已存在，则保留原有权限。省略时沿用脚本自身的掩码。 |
| `input` | `run`、`read`、`start` | 字符串 | 作为子进程标准输入传入的文本。省略时：`run` 默认继承脚本自身的标准输入，`read` 与 `start` 默认不提供标准输入；但若脚本源码中任意位置引用了 `script.input` 或 `script.lines`，则 `run` 也默认不提供标准输入。 |
| `pipe` | `run`、`read`、`start` | 命令列表 | 串联在后的管道程序列表：每个程序依次读取前一个程序的标准输出。当前步骤最终显示、捕获或重定向写入文件的输出均取自管道最后一个程序。 |
| `ok` | `run`、`read`、`wait` | 整数列表 | 视为正常结束、不触发失败的退出状态码列表；省略时默认为 `[0]`。 |
| `within` | `run`、`read`、`wait`、`stop` | 时长（`duration`） | 当前步骤的最长等待时间，详见下文说明。 |
| `output` | `run`、`start` | `"show"` 或 `"drop"`（`start` 还支持 `"read"`） | 标准输出的去向：直接输出到脚本标准输出（`"show"`）、丢弃（`"drop"`），或交由宿主管道缓存供 `proc.lines` 按行读取（`"read"`）。省略时默认为 `"show"`。 |
| `to`、`append` | `run`、`start` | 字符串、布尔值 | 将标准输出重定向到指定文件（替代 `output`）。默认覆盖新建文件；指定 `append=true` 时改为追加写入。 |
| `errors` | `run`、`read`、`start` | `"show"`、`"drop"`、`"output"` 或 `"pipe"` | 标准错误的去向。`"output"` 将标准错误按写入先后合并到标准输出流；`"pipe"` 仅用于带 `pipe` 的步骤，将最后一个程序之前各程序的标准错误一并送入下一个程序的标准输入。省略时默认为 `"show"`。 |
| `raw` | `read` | 布尔值 | 设为 `true` 时原样返回子进程写出的全部文本，保留末尾换行符。 |
| `stay` | `start` | 布尔值 | 设为 `true` 时，后台子进程在整次脚本运行结束后继续保留，不被自动终止。 |
| `program` | `wait`、`stop` | 后台子进程句柄 | 本次运行中由 `proc.start` 返回的进程记录；传入其他普通记录会触发 `bad_arguments` 错误。 |
| `signal` | `stop` | 字符串 | 首轮发送的信号名称（如 `"INT"`）；省略时默认为 `"TERM"`。 |

- **`proc.run`**：当子进程退出状态码不在 `ok` 列表中时，以错误码 `exit` 失败，失败对象的 `result` 为 `{exit_status}`。
- **`proc.read`**：退出码不在 `ok` 中时同样以 `exit` 失败，且 `result` 中还会附带 `output` 字段保存已捕获的输出文本。子进程输出必须是合法 UTF-8 文本，否则步骤以 `not_text` 失败；若输出体积超出单字符串上限，宿主将终止该子进程并以 `limit` 失败。
- **使用 `pipe` 管道时**：`input` 作用于管道首个程序，`folder`、`env`、`mask` 与 `errors` 则作用于管道中的每一个程序。指定 `errors="output"` 时，管道内任一程序写入标准错误的内容都会汇入当前步骤的最终输出目标；指定 `errors="pipe"` 时，除最后一个程序外，前面每个程序的标准错误都会按写入顺序与其标准输出合并后送入下一个程序（等价于 shell 中的 `a 2>&1 | b`），而最后一个程序的标准错误仍照常显示。在未指定 `pipe` 的步骤上写 `errors="pipe"` 会以 `bad_arguments` 失败。`within` 对整条管道的总耗时统一计时。只要管道中任意一个程序的退出状态码不在 `ok` 内，整个步骤即告失败，且 `exit_status` 取最后一个失败程序的退出码；但排在末尾之前的上游程序若因收到 `PIPE` 信号而退出，则不视为失败（说明下游程序已读够所需数据提前关闭了读端，例如 `head` 读满指定行数后退出）。
- **`within` 超时语义**：`run` 或 `read` 超时后会终止其子进程并以 `late` 失败；`wait` 超时后仅当前等待步骤以 `late` 失败，后台子进程本身继续运行。`proc.stop` 会先向目标进程组发送指定信号，等待进程组内所有程序及残留子进程退出，最长等待 `within`（省略时默认 `5 s`），超时后向整个进程组补发 `KILL`。
- **`proc.stop` 的幂等与权限拒绝**：对已经退出的后台子进程调用 `proc.stop` 会直接返回其退出信息而不会报错。若操作系统拒绝宿主发送信号，则以 `refused` 失败且目标进程继续运行，具体规则见前文[运行过程与终止清理](#运行过程与终止清理)中关于“宿主无权发信号终止的程序”的说明。
- **`proc.lines` 流式读取**：仅适用于启动时指定了 `output="read"` 的后台子进程，对其他进程句柄调用会以 `not_there` 失败。用 `for` 遍历时，子进程每写出一行即实时取走一行，直至子进程关闭标准输出时循环自然结束；若后续再开启第二个 `for` 循环，会从前一次尚未消费的剩余行继续往下读。若配合 `errors="output"`，则按写入顺序一并产出标准输出与标准错误的行；若配合 `pipe`，则产出管道最后一个程序的行。一旦遇到非 UTF-8 字节序列，`for` 循环以 `bad_input` 失败；单行长度超出字符串上限则以 `limit` 失败。子进程的退出状态码仍需通过 `proc.wait` 获取；提前跳出 `for` 循环不会杀死后台子进程，它会继续运行直至显式调用 `proc.stop` 或整次脚本结束。但需注意：在没有 `for` 循环读取期间，子进程继续写出的数据会积压在内核管道缓冲区中等待下一次读取，一旦内核缓冲区写满，子进程便会阻塞在写系统调用上——因此，若某个后台程序只需在启动初期读取前几行输出、随后还要持续大量打印并保持运行，应改用 `to` 将其输出重定向到文件。`proc.wait` 与 `proc.stop` 会主动丢弃尚未被读取的残留缓冲数据，避免因等待读取方而死锁；在此之后若再遍历 `proc.lines` 将不再产出任何行。
- **被信号杀死的子进程**：使所在步骤以 `signal` 错误码失败，`result` 为 `{signal}`（记录信号名称）。
- **找不到可执行文件或无法启动**：使所在步骤以 `no_program` 错误码失败。若因目标程序不存在而失败，失败对象的 `result` 为 `{exit_status: 127}`（与 shell 找不到命令时的标准退出码一致），因此未捕获该错误的脚本将以状态码 `127` 退出；因其他原因（如指定的启动目录 `folder` 不存在）导致启动失败时，不附带 `result`，未捕获时脚本以状态码 `1` 退出。

#### files 能力包

| 名称 | 类别 | 返回值与行为 |
|---|---|---|
| `file.is_dir(path)` | 事实 | 目标路径是否为已存在的目录。 |
| `file.stat(path)` | 事实 | 返回 `{kind, size, modified, mode}`；路径不存在时返回 `none`。其中 `kind` 为 `"file"`、`"dir"` 或 `"link"`，`modified` 为时间戳，`mode` 为 `"644"` 形式的八进制权限字符串。 |
| `file.glob(pattern)` | 事实 | 按字典序返回所有匹配的路径列表。`*` 与 `?` 仅在单个路径段内匹配，`**` 可跨多级目录匹配；以 `.` 开头的隐藏文件或目录仅在模式对应段同样显式以 `.` 开头时才会匹配。`**` 不会跟随符号链接，也不会进入以 `.` 开头的隐藏目录；写在模式末尾的 `**` 等价于 `**/*`，匹配其下所有非隐藏条目。 |
| `file.lines(path)` | 事实（流） | 逐行流式读取文件内容（不含行尾换行符）。失败错误码与 `file.read` 一致，区别仅在于单字符串长度上限按单行独立计算，而非限制整个文件大小。 |
| `file.sha256(path)` | 事实 | 计算文件原始字节的 SHA-256 摘要，返回 64 位小写十六进制字符串；文件不存在时以 `not_there` 失败。 |
| `file.write` | 动作；主参数为 `path`，另有 `text`、`append`、`mode` | 无返回值，将文本写入目标文件。未指定 `append` 时，先写入同目录下的临时文件再原子重命名替换目标路径，确保任何并发读取方都不会读到写了一半的残缺文件。指定 `mode` 时，文件最终拥有该权限位，且在写入任何正文之前权限就已收紧到位：新建文件会先以仅当前用户可访问的最小权限创建，设置好目标 `mode` 后再写入内容。未指定 `mode` 时，覆盖已有文件保留原权限，新建文件遵循系统默认权限。若 `path` 是符号链接，则写入其指向的真实目标文件。 |
| `file.copy`、`file.move` | 动作；主参数为 `from`，另有 `to` | 无返回值。`to` 必须是复制或移动后的完整目标路径本身，绝不会把已存在的目录自动当作存放容器拼接文件名。当源与目标均为普通文件时，直接替换 `to` 处的已有文件；其他任何 `to` 已存在的情形均以 `io` 失败。复制目录时会递归复制其全部内容。 |
| `file.remove` | 动作；主参数为 `path`，另有 `recursive` | 无返回值。目标路径原本不存在时不视为失败；删除非空目录必须显式指定 `recursive=true`。 |
| `file.mkdir` | 动作；主参数为 `path`，另有 `mode` | 无返回值。自动递归创建缺失的上级目录，目录已存在时不视为失败。指定 `mode`（如 `"700"`）时，本次新建的目标目录具有该权限，且创建瞬间即不超过该权限；本次一并新建的上级目录同样不超过该 `mode` 的开放程度，同时确保当前用户本人拥有写入和进入权限。对于原本就已存在的目录，无论是否传入 `mode` 均保留原有权限不变（因为已有目录中可能存放着非本步骤管理的其他文件，不同于 `file.write` 整文件重建的场景）。未指定 `mode` 时，新建目录遵循系统默认权限。 |
| `file.temp` | 动作；参数为 `dir`、`prefix`、`under`、`keep` | 返回新建临时文件（或当 `dir=true` 时为新建临时目录）的路径。名称以 `prefix` 开头，创建在 `under` 指定的目录下（省略时位于操作系统的标准临时目录中）。除非指定 `keep=true`，否则运行结束时自动删除。 |

上述各事实的副作用标记均为 `reads`，`file.remove` 为 `removes`，其余文件修改动作均为 `writes`。

#### out 与 script 能力包

| 名称 | 类别 | 返回值与行为 |
|---|---|---|
| `out.print` | 动作；主参数为 `text`，另有 `end` | 无返回值。向标准输出写出文本内容，随后写出结尾字符串 `end`（省略时默认为单个换行符）。 |
| `out.error` | 动作；参数同上 | 无返回值。行为同上，目标流改为标准错误。 |
| `script.fail` | 动作；主参数为 `message`，另有 `status` | 无返回值：该动作必定触发失败，其能力包元数据声明 `gives: false`。失败错误码固定为 `failed`，附带传入的错误消息（省略时为空字符串），且 `result` 为 `{exit_status}`——取值即 `status`（`1`–`255` 的整数，省略时默认为 `1`）。该失败标记为不可重试（final），因此外层 `retry` 不会重复执行它；若无 `else` 分支接住该失败，脚本即以该状态码退出。传入范围外的 `status` 会触发 `bad_arguments`。 |
| `script.path`、`script.dir` | 事实 | 当前入口脚本文件的路径，以及它所在的目录路径。 |
| `script.cwd` | 事实 | 启动脚本时所在的初始工作目录。 |
| `script.os`、`script.arch` | 事实 | 操作系统名称（`"linux"` 或 `"macos"`）与 CPU 架构（`"x86_64"` 或 `"aarch64"`）。 |
| `script.terminal` | 事实 | 当前脚本的标准输出是否连接在交互式终端上。 |
| `script.input` | 事实 | 读取直至末尾的完整标准输入文本。宿主在首次求值时一次性读入并缓存，后续再次访问始终返回同一份字符串（但在此之前已被 `script.lines` 消费掉的行不包含在内）。只要脚本源码中出现了 `script.input` 或 `script.lines`，无论实际求值先后，所有未显式指定 `input` 的子进程一律不继承标准输入。 |
| `script.lines` | 事实（流） | 标准输入中尚未被读取的剩余文本行流，随到随读、逐行产出（不含行尾换行符）。一旦读取过 `script.input`，该流将不再产出任何行。 |

- `out.print` 与 `out.error` 可直接接收任意可放入插值字符串中的值类型，并按相同的格式化规则输出。
- `out.print` 与 `out.error` 的副作用标记为 `prints`，`script.input` 与 `script.lines` 为 `reads`，`script.fail` 无外部副作用标记。
- 当本宿主的事实在读取时发生异常，按 RFC 0017 中与 `file.read` 相同的求值错误码机制失败：标准输入包含非法 UTF-8 字节时，`script.input` 以 `bad_input` 失败；总体积超出单字符串上限时以 `limit` 失败。`script.lines` 在读到非法 UTF-8 行或超长单行时按同样规则失败。

#### 宿主错误码

| 错误码 | 触发条件 | 是否不可重试（Final） |
|---|---|---|
| `exit` | 子进程退出状态码不在 `ok` 允许列表中。 | 否 |
| `signal` | 子进程被信号终止。 | 否 |
| `late` | 步骤耗时超出了 `within` 时限。 | 否 |
| `no_program` | 找不到目标程序，或无法启动该程序。 | 是 |
| `not_text` | `proc.read` 捕获的内容不是合法 UTF-8 文本。 | 是 |
| `no_file` | 动作所需读取或操作的文件、目录不存在。 | 是 |
| `io` | 操作系统拒绝了其他文件系统或 I/O 操作，错误消息取自系统底层提示。 | 否 |
| `lost` | 在 `--parallel processes` 模式下，执行调用项的 worker 子进程崩溃异常退出，或写出了宿主无法解析的响应数据。 | 是 |

- `exit`、`signal` 与 `late` 生成的错误消息中仅包含目标程序名，绝不拼接其命令行参数（以防泄露敏感参数）。
- `bad_arguments`、`refused` 与 `limit` 沿用 RFC 0017 的定义。
- **禁止向 shell `-c` 传入带变量插值的命令文本。** 在源码字面量编写的 `command` 或 `pipe` 命令中，若目标程序为 `sh`、`bash`、`zsh`、`dash` 或 `fish`，且带有 `-c` 参数及包含插值表达式的字符串，静态检查阶段会像 cotty 一样直接报 `shell_placeholder` 错误拒绝加载，并在修复提示（`hint`）中给出通过位置参数安全传值的写法：`["sh", "-c", "grep \"$1\" notes", "sh", word]`。

#### 命令行工具扩展

除 RFC 0017 已定义的子命令外，`cotl` 工具新增并扩展以下宿主支持：

| 命令 | 作用 | 退出状态码 |
|---|---|---|
| `cotl run …` | 按上文规范运行脚本。 | 见上文状态码表 |
| `cotl check FILE …`、`cotl effects FILE …`、`cotl try FILE:LINE …` | 未显式传入 `--pack` 与 `--place` 时，若文件首行声明了宿主环境则按首行环境解析，未声明首行的文件默认按 `run` 宿主环境解析。显式传入 `--place run` 时，未声明首行的文件同样按 `run` 解析，而首行声明了其他环境的文件则按 RFC 0017 规则跳过不读。显式传入 `--place FILE` 且未传 `--pack` 时，自动绑定本宿主的内置能力包集合。 | 同 RFC 0017 |
| `cotl describe place [NAME] [--json]` | 打印指定宿主环境及其挂载能力包的全部条目元数据（包含 `place`、`fact`、`action`、`event` 对象）；省略 `NAME` 时默认为 `run`。 | `0`；找不到对应环境名时为 `2` |
| `cotl guide [TOPIC]` | 以 Markdown 格式输出内置指南：可选主题为 `language`、`run`、`moving`，省略时输出全部三篇。 | `0`；主题名未知时为 `2` |

- **内置指南随二进制一并分发**，确保文档始终与当前安装的 `cotl` 版本严格匹配。其中：`language` 用一页篇幅概括 cotl 语法，并完整附上不可用作标识符的保留字列表（早期评测语法形式时提供的两页说明漏掉了保留字表，导致有 3 份生成程序误将保留字用作变量或参数名）；`run` 用一页篇幅概括本宿主的能力包、命令行解析规则与退出状态码；`moving` 说明如何将 shell 脚本、justfile 与小型 Python 脚本改写为 cotl，哪些行为无法直接等价迁移以及应如何注释说明。指南中的所有代码示例均保证能通过 `cotl check`，并由自动化测试逐一校验。
- **`moving` 迁移指南**至少涵盖以下针对 shell 脚本与 Python 脚本的常见写法对照：

| Shell 常见写法 | cotl 等价写法 |
|---|---|
| `x=$(cmd)` | `proc.read ["cmd"] as x` |
| `cmd \|\| true` | `proc.run ["cmd"] else pass` |
| `cmd1 \| cmd2` | `proc.run ["cmd1"] pipe=[["cmd2"]]`，或先用 `proc.read` 捕获文本再用内置字符串/列表函数处理 |
| `cmd > file`、`cmd > /dev/null 2>&1` | `to=file`；`output="drop" errors="drop"` |
| `cmd1 2>&1 \| cmd2` | `proc.run ["cmd1"] pipe=[["cmd2"]] errors="pipe"` |
| `umask 077` | 在子进程会创建文件或使用 `to` 重定向的步骤上指定 `mask="077"`；脚本自身创建目录或文件时直接传权限参数，如 `file.mkdir dir mode="700"` |
| `mkdir -m 700 dir` | `file.mkdir dir mode="700"` |
| `trap 'rm -rf "$tmp"' EXIT`、`mktemp -d` | `file.temp dir=true`（运行结束自动清理）；其余自定义收尾逻辑用 `defer { }` |
| `cmd &`、`wait`、`kill` | `proc.start`、`proc.wait`、`proc.stop` |
| 用 `sleep` 轮询重试的循环 | 在动作调用后附加 `retry N wait D` |
| `set -x` | `cotl run --trace` |
| `$1`、`getopts` | `main` 动作的参数声明 |
| `for f in *.md` | `for f in file.glob("*.md")` |
| `export NAME=value` | 绑定为具名记录变量，在需要该环境变量的调用上通过 `env=` 传入 |
| `cd folder` | 在需要切换目录的调用上通过 `folder=` 指定 |
| `cp a dir/`、`mv a dir/` | `file.copy "a" to=path.join(dir, "a")`（注意 `to` 必须是完整目标文件路径，不能只传目录） |
| `while read -r line; do …; done < file` | `for line in file.lines(file) { }`；读取标准输入则用 `script.lines` |
| `cmd \| while read -r line` | 先 `proc.start ["cmd"] output="read" as p`，再 `for line in proc.lines(p) { }` |
| `while [ … ]`、`until` | `while VALUE { }`；若循环仅用于失败重试或等待条件成立，优先用 `retry` 与 `wait until` |
| `xargs -P 4`，或循环内 `cmd &` 加 `wait` | `proc.run ["cmd", f] each f in files parallel 4` |
| `source lib.sh`、`. lib.sh` | `use "lib.cotl" as lib` |
| `sha256sum file` | `file.sha256(file)` |
| `exit 2` | `script.fail "why" status=2`（语言内置的 `fail "msg"` 固定以状态码 `1` 退出） |

| Python 常见写法 | cotl 等价写法 |
|---|---|
| `subprocess.run([…], check=True)`、`subprocess.check_output([…])` | `proc.run […]`、`proc.read […] as text` |
| `argparse` | `main` 动作的参数声明 |
| `try:` / `except:` 与 `finally:` | 步骤后接 `else { }`（块内通过 `failed` 读取失败详情）；收尾用 `defer { }` |
| `sorted(xs, key=lambda x: x.size)` | `sort(xs, by=x => x.size)` |
| `d[k] = v`、`xs.append(x)`、`n += 1` | `set d[k] = v`、`set xs += [x]`、`set n += 1` |
| `for line in f:`、`for line in sys.stdin:` | `for line in file.lines(path) { }`、`for line in script.lines { }` |
| `pool.map(work, xs)` | `work x each x in xs parallel 4 as results` |
| `ThreadPoolExecutor(8).map(fetch, urls)`、`asyncio.gather(…)` | `fetch u each u in urls concurrent 8 as pages` |
| `sys.path.insert(…)` 配合 `import lib` | `use "../lib/lib.cotl" as lib` |
| 对文件字节流计算 `hashlib.sha256(…)` | `file.sha256(path)` |
| `class` 类定义，以及把函数赋给变量传递 | 不支持：用 `record` 表示结构化数据，直接调用文件顶层定义的函数 |
| `requests`、`urllib` | 版本 0 暂未内置网络包：改用 `proc.read ["curl", "-fsS", url]` |
| `sys.exit(2)`、`parser.error(…)` | `script.fail "why" status=2` |

### 环境探测与回退策略

- 执行 `cotl describe place run --json` 即可查询当前宿主支持的全部接口及各能力包版本号。若脚本依赖更高版本能力包中新增的接口，宿主在加载解析阶段就会直接报未知标识符错误并拒绝运行。
- 首行 shebang 写有 `cotl run` 的脚本在未安装 `cotl` 的机器上直接执行时，由操作系统或调用方 shell 输出标准的找不到解释器错误。
- 在系统 `env` 命令不支持 `-S` 选项的环境中，可将首行指向一个简短的包装脚本，由该脚本转发执行 `cotl run "$@"`。

### 与现有规范及组件的关系

- **RFC 0017。** `cotl run` 严格按照 RFC 0017 的宿主扩展规范构建：新增了 `run` 宿主环境、4 个能力包以及配套 CLI 子命令。关于本 RFC 采纳后对 RFC 0017 原文所作的同步修订，见下文[兼容性与迁移](#兼容性与迁移)。
- **cotty。** `cotl run` 与 cotty 完全解耦，互不依赖。用户在 cotty 规则配置中若想调用 cotl 脚本，通过 `command.run` 像启动普通外部命令一样调用即可。两边的 `else`、`retry`、`defer` 关键字、失败记录结构以及 `shell_placeholder` 静态检查语义完全一致。
- **系统 shell。** cotl 脚本的启动方式与任何普通可执行程序无异：接收命令行参数、读取标准输入、返回退出状态码。它既能启动外部 shell 脚本，也能被外部 shell 脚本无缝调用。

### 示例与测试向量

自带临时测试服务端进程的端到端测试脚本——无论测试最终成功、失败还是被中断，服务端进程都会被自动关闭，临时日志文件也会被自动清理：

```text
# Runs the end-to-end tests against a server of their own.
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

等价改写后的 `justfile` 任务集——运行 `cotl run tasks.cotl` 会列出公开子命令 `check`、`test` 与 `clean`；运行 `cotl run tasks.cotl test parse` 则执行名称包含 `parse` 的测试：

```text
# Formats, lints and tests: what a change must pass.
action check() {
  _cargo ["fmt", "--check"]
  _cargo ["clippy", "--", "-D", "warnings"]
  test
}

# Runs the tests whose names hold the filter.
action test(filter = "") {
  _cargo ["test"] + (if filter != "" then [filter] else [])
}

# Removes what the build made.
action clean() {
  file.remove "target" recursive=true
}

action _cargo(words: list) {
  proc.run ["cargo"] + words env={CARGO_TERM_COLOR: "always"}
}
```

演示允许非 0 状态码（`ok`）、主动指定退出码（`script.fail`），以及静默返回失败而不打印宿主额外错误行（`message: ""`）：

```text
# Prints the lines that still hold a TODO. Its status is 1 when there are some,
# and 2 when it was given no folder.
action main(folder = ".") {
  if not file.is_dir(folder) { script.fail f"{folder} is no folder" status=2 }
  proc.read ["grep", "-rn", "TODO", folder] ok=[0, 1] as found
  if found != "" {
    out.print found
    fail {code: "todo", message: ""}
  }
}
```

事先未知总页数的分页循环：逐页请求接口，直到某一页返回空数组为止：

```text
# Lists the open issues of a repository, by all the pages that the API gives.
action main(repo) {
  let page = 1
  while true {
    proc.read ["gh", "api", f"repos/{repo}/issues?page={page}"] as body
    let issues = json.parse(body)
    if issues == [] { break }
    for i in issues { out.print f"{i.number} {i.title}" }
    set page += 1
  }
}
```

边编译边按行流式筛选构建输出——若脚本中途提前报错退出，后台 `make` 进程会随运行结束被一并终止：

```text
# Runs the build, and prints the lines that tell of an error as the build writes them.
action main() {
  proc.start ["make", "-k"] output="read" errors="output" as build
  let errors = 0
  for line in proc.lines(build) where line matches re"error:" {
    set errors += 1
    out.print line
  }
  proc.wait build ok=[0, 2]
  if errors > 0 { fail f"{errors} lines with an error" }
}
```

按行流式读取标准输入并校验文件 SHA-256 哈希：

```text
# Reads lines of a hash and a path, as sha256sum writes them, and says which files differ.
action main() {
  let wrong = 0
  for line in script.lines where line != "" {
    let parts = split(line, "  ")
    if file.sha256(parts[1]) != parts[0] {
      set wrong += 1
      out.print f"{parts[1]} differs"
    }
  }
  if wrong > 0 { fail {code: "differs", message: ""} }
}
```

针对动作签名 `action main(source, dest = "out", jobs: int = 4, force: bool = false, tag: list = [])` 的命令行解析测试向量：

| 命令行传入词 | 解析后的参数绑定或行为 |
|---|---|
| `a.txt` | `source="a.txt"` |
| `a.txt b` | `source="a.txt" dest="b"` |
| `a.txt --jobs 8 --force` | `source="a.txt" jobs=8 force=true` |
| `--dest=b a.txt` | `source="a.txt" dest="b"` |
| `a.txt --tag x --tag y` | `source="a.txt" tag=["x", "y"]` |
| `a.txt b 2 x y` | `source="a.txt" dest="b" jobs=2 tag=["x", "y"]` |
| `-- --odd` | `source="--odd"` |
| `--no-force a.txt` | `source="a.txt" force=false` |
| `b --source a.txt` | `source="a.txt" dest="b"` |
| `a.txt --jobs -1` | `source="a.txt" jobs=-1` |
| `a.txt b -1` | `source="a.txt" dest="b" jobs=-1` |
| `-1` | `source="-1"` |
| `a.txt --dest --` | `source="a.txt" dest="--"` |
| `a.txt --dest --help` | `source="a.txt" dest="--help"` |
| 未传入任何词 | 打印用法说明，状态码 `2` |
| `a.txt --jobs many` | 打印用法说明，状态码 `2` |
| `a.txt --speed 3` | 打印用法说明，状态码 `2` |
| `-n a.txt` | 打印用法说明，状态码 `2` |
| `a.txt --jobs 2 --jobs 3` | 打印用法说明，状态码 `2` |
| `--help` | 打印用法说明，状态码 `0` |
| `a.txt --help --speed 3` | 打印用法说明，状态码 `0` |
| `a.txt --speed 3 --help` | 打印用法说明，状态码 `2` |

对于单字母参数签名 `action main(f: bool = true, n: int = 1)`，传入 `--no-f -n=5` 解析得到 `f=false n=5`，而紧贴连写的 `-n5` 则输出用法说明并以状态码 `2` 退出。

运行结束行为测试向量：

| 入口动作执行的步骤 | 最终状态与结果 |
|---|---|
| `proc.run ["true"]` | 状态码 `0` |
| `proc.run ["false"]` | 状态码 `1`，标准错误输出一行指明 `false` 失败的信息 |
| `proc.run ["sh", "-c", "exit 7"]` | 状态码 `7` |
| `proc.run ["sh", "-c", "exit 7"] else pass` | 状态码 `0` |
| `proc.run ["sh", "-c", "exit 7"] ok=[0, 7]` | 状态码 `0` |
| `proc.run ["no-such-program"]` | 状态码 `127`，错误码 `no_program` |
| `proc.run ["true"] folder="no/such/folder"` | 状态码 `1`，错误码 `no_program` |
| `proc.run ["no-such-program"] else { script.fail failed.code status=failed.result.exit_status }` | 状态码 `127`，标准错误输出 `no_program` 错误行 |
| `proc.run ["sh", "-c", "echo out; echo err >&2"] pipe=[["tr", "a-z", "A-Z"]] errors="pipe"` | 状态码 `0`，输出 `OUT` 与 `ERR` |
| `proc.run ["true"] errors="pipe"` | 状态码 `1`，错误码 `bad_arguments` |
| `proc.run ["true"] mask="1077"` | 状态码 `1`，错误码 `bad_arguments`（权限掩码不得超过 `"777"`） |
| `fail "no"` | 状态码 `1`，标准错误输出包含 `no` 的错误行 |
| `fail {code: "usage", message: "two files are needed", result: {exit_status: 2}}` | 状态码 `2` |
| `proc.start ["sleep", "100"]`，随后步骤执行完毕 | 状态码 `0`，且 `sleep` 进程已被终止 |
| `proc.start ["sh", "-c", "sleep 100 & wait"]`，随后步骤执行完毕 | 状态码 `0`，且 `sh` 与 `sleep` 进程均已被终止 |
| `file.temp dir=true as d`，随后执行 `fail "no"` | 状态码 `1`，且临时目录已被删除 |
| `wait 10s`，运行 `1 s` 后收到 `INT` 信号 | 状态码 `130` |
| `proc.run ["yes"] pipe=[["head", "-n", "1"]]` | 状态码 `0`（尽管上游 `yes` 被 `PIPE` 信号终止） |
| `proc.run ["sh", "-c", "kill -TERM $$"]` | 状态码 `143`，标准错误输出一行指明 `sh` 被信号终止的信息 |
| `for n in range(50000) { out.print n }`，下游通过管道连接 `head -n 1` | 状态码 `141`，且标准错误无任何输出 |
| `proc.run ["sh", "-c", "exit $1", "sh", text(n)] each n in [0, 3, 5] parallel 3` | 状态码 `3`（取输入列表中位置最靠前的失败元素的退出码） |
| `proc.run ["sleep", "100"] each n in [1, 2] parallel 2`，运行 `1 s` 后收到 `INT` 信号 | 状态码 `130`，且所有 `sleep` 进程均已终止 |
| `proc.start ["yes"] output="read" as y`，再执行 `for line in proc.lines(y) take 2 { out.print line }` | 状态码 `0`，输出两行 `y`，且运行结束后 `yes` 进程已被终止 |
| `for line in script.lines { out.print line }`，标准输入传入 `a`、`b` 两行 | 状态码 `0`，原样输出这两行 |
| `while true { }`，运行 `1 s` 后收到 `INT` 信号 | 状态码 `130` |
| `defer { proc.run ["sh", "-c", "sleep 1; echo cleaned"] }`，再执行 `out.print "body"`，在 `sleep` 运行期间仅向宿主进程发送 `TERM` 信号 | 状态码 `143`，输出 `body` 与 `cleaned` 两行 |

### 已知实现

本仓库中的 `cotl-run` crate，以及提供 `run`、`guide` 与 `describe place` 子命令的命令行工具 `cotl`。

## 备选方案权衡

- **只提供一个总是捕获标准输出的进程动作（如前期评测中的模拟宿主）。** 未采纳：40 个评测单元中有 14 个因此丢失了子进程运行期间的终端实时输出，28 份程序不得不额外多写一步打印输出。
- **合并为单个动作，通过布尔参数切换是否捕获输出。** 未采纳：最常用的两种调用方式仅差一个参数，返回类型却截然不同（一种返回包含状态码的记录，另一种返回字符串），极易混淆。
- **将捕获外部程序输出设计为事实（fact），允许直接嵌入值表达式中。** 未采纳：拉起子进程具有显著的外部副作用，而 RFC 0017 的不变量 1 明确规定纯值求值绝不能启动任何外部程序。
- **像 `justfile` 那样把每行命令文本交给 shell 执行。** 未采纳：嵌入命令中的变量值会被 shell 二次解析，违背了 RFC 0017 的目标 7；同时静态分析工具也无法准确列出 shell 文本将会启动哪些程序。确需调用 shell 的脚本可显式将 `sh` 等写为目标程序。
- **默认允许后台子进程在脚本退出后继续存活（如 shell 默认行为）。** 未作为默认行为采纳：脚本若中途报错退出，极易遗留孤儿后台进程——人们在 shell 中编写 `trap` 正是为了防范这一隐患。确有驻留需求的场景可显式声明 `stay=true`。
- **提供修改后续步骤环境变量或当前工作目录的状态型动作（如 `cd`、`env.set`）。** 40 份评测程序中有 5 份用过模拟宿主的此类接口。未采纳：一旦引入隐式上下文状态，单看某条调用语句便无法确定其完整行为，且会导致 `cotl effects` 静态分析遗漏真实上下文。
- **提供类似 `exec` 的进程替换动作。** 有 5 份评测程序用它来原样透传被包装程序的退出状态。未采纳：不替换进程同样能原样透传退出状态码；一旦替换掉宿主进程本身，运行结束后的资源清理与 `defer` 逻辑就失去了执行载体。
- **直接照搬 cotl 语言内部调用语法来解析命令行（仅首个参数按位置传递，其余参数一律按名称传递）。** 未采纳：40 份程序中有 6 份的入口动作包含 2 个及以上无默认值的必填参数，且 `justfile` 的 recipe 习惯按位置顺序接收多个参数。
- **采用 Typer 风格规则（无默认值的参数按位置传，有默认值的参数只能按名称选项传）。** 未采纳：`justfile` 的 recipe 同样允许按位置顺序给带默认值的参数传值。
- **新增一个不算失败的正常退出步骤或动作（状态码可含 `0`），或直接给语言内置的 `fail` 增加状态码参数。** 均未采纳：前者会制造结束运行的第二条旁路机制——在本设计中，正常结束统一用 `stop` 或 `return`，非 0 退出一律视为失败并经由 `script.fail` 触发，从而确保 `else` 与 `defer` 能用同一套规则拦截处理所有异常退出；后者则会把仅属于脚本宿主的概念硬塞进核心语言关键字中。
- **在版本 0 中直接内置网络请求能力包。** 未采纳：40 份评测程序中没有任何一份用到模拟宿主的网络接口，而且内置 HTTP 客户端必须引入 TLS 底层依赖库，需单独审慎评估。
- **在版本 0 的脚本中支持事件驱动规则（如监听文件变更或每日定时触发）。** 未采纳：40 份程序中仅有 1 份写了规则，且该能力要求宿主常驻运行并维护持久化状态目录。
- **使用频次未达入选门槛的零散接口：** 创建符号链接、修改文件权限（`chmod`）、目录树遍历、向用户交互提问、直接计算字符串哈希。这些功能在 40 份程序中各自最多只出现过 1–2 次（甚至 0 次），在 119 份 Python 脚本中也仅有 5 份把字符串转成字节流传入哈希函数。当前统一交由外部命令完成，后续版本再根据实际使用统计决定是否纳入。
- **让读取子进程行流的事实直接顺带启动子进程，用一个 `for` 循环包办启动与读取。** 未采纳：启动程序属于外部副作用，必须保留为显式动作；先用动作拉起后台程序，再将其输出当作流式事实读取，且 RFC 0017 的 `for` 遍历流与遍历列表语法完全统一。
- **让 `parallel` 的各工作线程直接共享内存中的值对象（如常规多线程语言）。** 值对象内部维护着非线程安全的引用计数，且 `set` 语句计入的步数配额正取决于当时的引用计数状态；若改为原子引用计数，哪怕是从不使用 `parallel` 的单线程脚本，每次读取值也都要承担同步开销。未采纳：各并行调用项作为完全隔离的运行实例执行，跨边界传递的数据一律深拷贝序列化。
- **效仿 Python 进程池，`parallel` 仅支持多进程模式。** 实测将单次调用分发给工作线程耗时 `1.2 µs`，分发给子进程耗时 `3.2 µs`；8 个常驻 worker 在线程模式下占用 `2.2 MiB` 内存，在进程模式下占用 `5.0 MiB`，而纯计算任务本身的耗时完全相同（详见[cotl 多核并行实测](https://nowa.im/cotty/zh/evidence/2026-12-cotl-on-many-cores/)）。因此未将多进程设为默认模式：多线程在调度延迟与内存占用上均更轻量，代价是单个调用项若触发底层崩溃会连带终止整个宿主；需要进程级故障隔离的脚本可显式传入 `--parallel processes`。
- **像 GNU parallel 那样默认缓冲并发子进程的输出，等进程结束后再整段打印。** 未作为默认行为采纳：目标 2 要求子进程输出在产生时即可实时呈现，而且一旦拦截缓冲输出，子进程看到的就不再是终端设备。确需隔离输出的场景可主动使用 `proc.read` 或 `to` 文件重定向。
- **像 cotty 各宿主环境那样对单次脚本运行施加总步数配额上限。** 未采纳：持续跟踪读取日志流的脚本运行时间与行数没有固定上限，设任何固定阈值都会误杀正常任务，且启动脚本的用户随时可以主动中断它。RFC 0017 的静态配额上限仅保留用于示例验证与 `--dry` 空跑试算。

## 兼容性与迁移

- **RFC 0017 的同步修订：** 在本 RFC 获批的同一变更集中，RFC 0017 同步更新了三处表述：原先称 `cotl` 工具自身不包含运行宿主，现补充说明内置了 `cotl run` 宿主；其检查与试算子命令在未显式指定能力包与宿主环境时默认按 `run` 环境解析；其第 9 号开放问题由本 RFC 正式解答，而本宿主向核心语言提出的三项语法需求已自 2026-11-29 起写入 RFC 0017 正文规范。
- **与前期实验模拟宿主的接口差异：**`proc.run` 不再捕获标准输出，捕获输出改用 `proc.read`；`proc.pipe` 改为 `pipe` 命名参数；超时参数 `seconds` 改名为 `within`；`proc.signal` 改名为 `proc.stop`；原先顶层单字命名的环境事实统一归入 `script.*` 命名空间或通过 `env` 读取；移除了 `proc.replace`、`env.set`、`http.*`、`ask.*`、`file.link`、`file.chmod`、`file.walk` 及所有事件源；`file.sha256` 保持不变；后台子进程改为默认随运行结束自动终止。
- **存量 shell 脚本、justfile 与 Python 脚本的迁移：** 由 agent 或开发者参照 `cotl guide moving` 重写，不提供自动化机器转译工具。无法直接等价迁移的逻辑在源码中保留为注释，注明原因与原脚本行号；在可行的情况下，新脚本可在对应环节直接调用原脚本完成该部分操作。
- **长短选项并存问题：** 原脚本若同时为同一参数提供 `-v` 与 `--verbose`，迁移后只能二选一保留其一——当前动作签名语法不支持为单个参数绑定两个名称，详见[开放问题](#开放问题)。

## 安全与隐私

- **脚本拥有与当前用户完全相同的系统权限。** 脚本可以拉起任意外部程序，而外部子进程一旦启动便不受宿主能力范围限制。因此本宿主不充当权限隔离沙箱，并在文档中明确告知这一点。
- **核心安全价值在于“运行前完全透明可预知”。** 执行任何步骤前都会先完整校验整份源码；`cotl effects` 可静态列出脚本可能启动的程序、写入或删除的文件，并明确标出哪些参数由运行时动态计算得出；`cotl run --dry` 则能针对具体命令行展示将要执行的调用序列。无论是审查 agent 新生成的脚本，还是运行从外部获取的脚本，用户都可以先用这些工具审阅行为边界。
- **变量值永远作为单个独立参数传递。** 宿主绝不通过 shell 拼接执行命令；即便脚本作者自己显式调用 `sh -c` 等 shell 并在命令字符串中写入变量插值，静态检查器也会在加载阶段直接报错拦截。
- **以 `-` 开头的动态字符串值仍可能被目标程序解析为命令行选项。** cotty 会拦截由外部程序产出且以 `-` 开头的参数值；但在日常脚本场景下，命令行参数本来就出自当前用户之手，编写包装脚本的核心用途之一正是透传选项。依据开放问题 7 的决议，版本 0 对来自文件或子进程输出的字符串也不做强制拦截，由脚本编写者按需在前面显式加上 `"--"`。
- **环境变量默认向下继承：** 与常规 shell 一致，脚本自身的环境变量会完整传递给它拉起的子进程。
- **`--trace` 会打印包含完整参数的命令**，因此仅在用户显式传入该开关时才启用；默认运行失败时打印的单行错误摘要只包含程序名称，绝不输出具体参数值。
- **临时文件的默认权限：** 通过 `file.temp` 创建的临时文件均采用仅当前用户本人可读写的严格权限创建。
- **显式指定权限的文件绝不会出现短暂的权限过宽窗口。** `file.write` 与 `file.mkdir` 在传入 `mode` 时，保证目标文件或目录在写入任何实际内容之前就已经收紧为指定权限，且 `file.mkdir` 自动补齐的上级新建目录权限也绝不会宽于目标 `mode`。步骤通过 `input` 传给子进程的标准输入文本存放在创建后立即解除目录项链接的匿名文件中，且在该文件短暂拥有路径名的瞬间也仅限当前用户本人打开。步骤级参数 `mask` 同时约束 `to` 重定向新建文件及子进程自行创建文件的权限位，因此涉及敏感数据的脚本只需在对应步骤处就地声明掩码即可。宿主刻意不提供跨步骤持久生效的全局 `umask` 设置——全局掩码会像持久化的当前目录一样引入隐式跨步骤状态，不如由每个步骤明确声明各自的工作目录与权限掩码。

## 局限与风险

- **增加了额外的运行时依赖：** 在系统自带的 `sh` 以及常见的 `make`、`just` 之外又多了一种脚本执行器，在目标机器上运行脚本前需要先安装 `cotl`。
- **两个进程执行动作需要明确区分：** 若用户想获取命令输出文本却误写了 `proc.run`，拿到的将是仅含退出状态码的记录。对此，静态检查器可在检测到代码尝试读取返回值的 `.output` 字段时给出针对性提示。
- **默认终止后台子进程可能出乎部分作者意料：** 原本希望让守护进程在脚本退出后继续驻留后台的用户可能会踩坑。为此，内置指南在介绍 `proc.start` 的开头几行便醒目提示了 `stay=true` 参数。
- **并非所有派生进程都能被百分百清理干净：** 主动脱离了原进程组的后代进程会继续运行；前台步骤 `proc.run` 因达到 `within` 时限而超时被杀时，信号仅发给该直接子进程，它私自拉起的其他子进程同样可能残留。
- **脚本可能陷入死循环：** 在本宿主环境下，除脚本自身逻辑结束、步骤报错失败或用户手动中断外，没有自动熔断循环的步数上限；且 `cotl effects` 对位于循环内部的动作无法给出静态执行次数上界。
- **并发子进程的实时输出行可能相互交错：** 同时并行运行 4 个程序又希望清爽读取各自输出的用户，需要改用 `proc.read` 或通过 `to` 将各进程输出分别写入独立文件。
- **停止消费 `proc.lines` 可能导致后台子进程阻塞挂起：** 当遍历 `proc.lines` 的 `for` 循环提前跳出后，一旦子进程后续输出填满内核管道缓冲区，该子进程就会静默卡死在写操作上而没有任何报错提示。内置指南中会专门说明此类持续输出场景应改用文件重定向。
- **首版功能留白：** 版本 0 不支持向用户交互提问、无内置网络包、同一参数不支持长短选项别名并存、不支持事件驱动规则。这些能力目前要么通过调用外部程序解决，要么列入开放问题留待后续版本演进，但可以预见用户一定会陆续提出这些需求。
- **仅直接处理 UTF-8 文本：**`proc.read` 与 `file.read` 均要求内容为合法 UTF-8 且受单字符串长度上限约束；原始二进制字节流需通过 `pipe` 管道或磁盘文件在外部程序之间直接流转。
- **冷启动耗时略慢于极简 shell：** 启动前需加载宿主能力包元数据、完整解析全文件并求值内联示例，因此冷启动比直接跑轻量 shell 脚本略慢。实测开销数据已记录在下文验证章节中。
- **入选门槛基于单一抽样样本：** 能力包接口“40 份程序中至少出现 3 次”的裁剪线，建立在单一模型依据一页说明重写 40 份脚本的样本之上。

## 验证方案与实测结果

- **基于正式宿主文档重跑 40 个脚本评测单元：** 沿用前期实验方法，将模拟宿主说明替换为本宿主的正式文档，重点统计首次即通过检查的程序数、完整还原原功能的单元数，以及未能实现的功能项列表（预期子进程实时输出、自定义退出码与后台进程生命周期管理应从缺失表中消失）。2026-12-04 已使用两家厂商的 agent 配合三页内置指南完成实测（详见[仅凭内置指南让 agent 重写四十份脚本](https://nowa.im/cotty/zh/evidence/2026-12-the-forty-units-with-the-guide/)）：在生成的全部 80 份程序中，`cotl check` 首次直接通过 73 份，经一轮报错修正后 80 份全部通过。根据 agent 自评记录，22 份完整实现原单元全部功能，57 份实现部分功能，1 份未实现；两家模型的自评尺度差异明显，40 个单元中自评完全等价的分别为 19 份与 3 份。实时输出与退出状态码确实已从缺失列表中彻底消除。仍有 3 个单元将“后台子进程终止与存活状态探测”列为缺失（涉及终止整个进程组及查询进程是否仍在运行）——实际上本宿主已具备相关机制，只是当天使用的指南页面漏写了这两点，现已补齐。由于该轮实验未实际运行生成代码，功能完整性基于 agent 的自述说明。
- **语言语法形式对比评测：** 将本宿主文档与另外两页说明配合，让两家厂商的 agent 用两种候选语法形式分别编写 20 份日常脚本与 20 个自动化单元（详见[两家厂商的 agent 编写两种语法形式的 cotl](https://nowa.im/cotty/zh/evidence/2026-11-two-forms-of-cotl-written-by-agents/)）。当天文档曾将 `file.temp` 的目录参数命名为保留字 `in`（不可用作标识符），现已更名为 `under`。
- **仅凭内置指南迁移 20 份样本外真实脚本并做并排实跑对比：** 由两家厂商的 agent 仅凭内置指南迁移抽样集之外的 20 份 shell 脚本与 justfile，不仅用 `cotl check` 检查，还在沙箱中与原脚本并排实际运行比对。实测结果（详见[二十份真实脚本迁移至 cotl 后的并排实跑对比](https://nowa.im/cotty/zh/evidence/2026-12-twenty-scripts-moved-and-run/)）：全部 40 份生成程序在 `cotl check` 下首次即 100% 零诊断通过。随后在沙箱内针对 229 个测试场景、共 240 条命令行将每份程序与原脚本并排实跑：在其中 208 条命令行上，两家模型生成的程序与原脚本行为完全一致（退出状态码、标准输出、拉起的外部程序及落盘文件分毫不差）。在两家模型各自出现的 32 条行为差异中：分别有 10 条与 9 条源于本宿主既定的设计规则差异（以 `-` 开头的参数词、`--help` 行为、用法错误返回状态码 `2`、无参数启动多动作文件时的行为，以及当时目标程序不存在返回状态码 `1`）；分别有 15 条与 18 条源于当时宿主尚未提供的能力（新建文件权限掩码、`source` 动态加载任意 shell 脚本片段、向用户交互提问、读取 `.env` 环境变量文件、将管道上游程序的标准错误并入管道）；分别有 6 条与 4 条源于原脚本在测试机环境下触发了原作者多半并未预期的偶然副作用；另有各 1 条属于 agent 自身的改写失误。agent 随代码附上的迁移说明准确指出了 32 处差异中的 25 处。换用 2026-12-05 更新后的宿主重测同一批 40 份程序后，两家模型各自的一致通过数均提升至 209/240（找不到目标程序时现已对齐返回 `127`）。由于生成代码时宿主尚未加入 `mask` 参数，那批生成程序均未设置掩码；针对其中那份设置了 `umask 077` 的原脚本，手工为一家模型生成程序的 3 个步骤、另一家模型生成程序的 1 个步骤补上 `mask` 参数后，该脚本 13 条测试命令的一致数立即从原先的 1 条和 4 条跃升至 13 条（全过）和 12 条。
- **规范测试向量全覆盖：** 上文测试向量表中的每一行均对应一条自动化测试用例。针对运行终止清理，测试专门核验所有应清理的进程与临时文件是否确已消失——包括后台子进程自行派生的孙进程、收到 `INT` 与 `TERM` 信号后的清理，以及 `defer` 块内部再次发生失败后的清理。另有测试在 `defer` 块执行中途仅向宿主进程发送 `TERM`：无论清理步骤正在等待子进程、等待后台程序退出，还是各步骤均即时返回，该 `defer` 块都执行到底；再次发送 `TERM` 则连同其子进程一并立即终止；不再发送信号时，子进程在 `15 s` 时限到点后被强制终止。其他测试还核验：发给整个进程组的信号会终止该子进程，清理步骤带 `else` 与不带 `else` 两种写法各测一遍；并发分支中有一支在信号到达时正在密集计算的，清理步骤等待的子进程与其余子进程一并立即终止；清理步骤向读端已关闭的输出写入时内容被丢弃，覆盖普通步骤先写入、清理步骤最先写入，以及另一并发分支当时正处在 `defer` 块中途这三种情形。
- **第 3 级语言特性专项测试：** 覆盖慢速逐行输出的子进程、单行超长输出、混入非法 UTF-8 字节的输出；并发调用下最靠前失败元素的状态选取、其余在途任务的等待收尾与信号转发；隔离并行模式下同一脚本分别用 `threads`、`processes` 与 `turns` 三种后端运行的结果一致性校验；以及对死循环脚本执行 `--dry` 试算时的配额截断。此前为验证 RFC 0017 第 3 级能力而由两家厂商 agent 重写的 37 份 Python 脚本（共 74 份程序），正是基于本宿主说明编写的：检查器首次通过 61 份，一轮修正后全部通过（详见[两家厂商的 agent 在第 3 级语法下用 cotl 重写 Python 脚本](https://nowa.im/cotty/zh/evidence/2026-11-python-scripts-written-in-cotl-at-level-3/)）。当时有 20 份程序的迁移说明反映无法主动指定脚本退出状态码，本规范为此专门新增了 `script.fail`（见开放问题 11）。
- **静态子命令零副作用验证：** 在彻底裁剪掉所有动作执行实现的特殊宿主构建版本下测试 `--dry`、`effects` 与 `check`，从构建层面确保它们绝不可能启动外部操作。
- **命令行参数解析模糊测试：** 从命令行词序列到动作参数的解析逻辑已接入[模糊测试](https://nowa.im/cotty/zh/architecture/fuzzing/)目标，确保除合法参数绑定外唯一可能的其他结果就是正常打印用法说明并退出。
- **脚本冷启动耗时实测与性能预算：** 取一份包含 10 个步骤的基准脚本，在相同逻辑下与 `sh`、`python3`、`dash` 及 `just` 同机对比（详见[cotl run 脚本冷启动与执行开销对比](https://nowa.im/cotty/zh/evidence/2026-12-what-a-script-takes-to-start/)）。当 10 个步骤各自拉起一个外部程序时，`cotl run` 耗时 `1.90 ms`，`sh`（实为 bash）耗时 `2.26 ms`，`python3` 耗时 `13.49 ms`；当不执行启动外部程序的步骤时，三者分别耗时 `0.46 ms`、`0.38 ms` 与 `5.50 ms`。在随后纳入 `dash` 与 `just` 的第二轮同机实测中，同一对基准脚本在 `cotl run` 下耗时 `1.95 ms` 与 `0.42 ms`，在 `dash` 下耗时 `1.64 ms` 与 `0.25 ms`，在 `just` 下耗时 `5.81 ms` 与 `0.58 ms`。自 2026-12-05 起，宿主改为在编译期将能力包直接固化进可执行文件，启动时不再解析任何能力包 JSON：在[编译期预生成能力包的启动耗时收益实测](https://nowa.im/cotty/zh/evidence/2026-12-packs-made-at-build-time/)第 3 轮实测中，10 步拉起外部程序的脚本在 `cotl run`、bash 与 `dash` 下分别耗时 `2.04 ms`、`2.60 ms` 与 `1.74 ms`，不含步骤的空脚本分别耗时 `0.43 ms`、`0.48 ms` 与 `0.29 ms`。由此确立性能预算：在同一台机器的同一轮测试中，无论脚本步骤是否启动外部程序，`cotl run` 总耗时均必须低于执行相同步骤的 bash、`python3` 与 `just`。同时在此如实记录预算范围之外的客观差距：`dash` 在所有测试脚本上均比 `cotl run` 更早结束——在上述记录的四轮测试中，10 步拉起子进程场景快 `0.22`–`0.31 ms`，不拉起子进程的场景快 `0.11`–`0.18 ms`。

## 开放问题

以下问题彼此关联：第 2 题涉及对核心语言（即 RFC 0017）的扩展需求；第 3、4 题原先同样涉及核心语言，现已在 RFC 0017 中落地解答；第 5、6、7 题均围绕“哪些外部数据来源比当前用户更不可信”这一信任边界展开。维护者已于 2026-11-29 按提案拍板敲定了其中四项：后台子进程除非声明 `stay` 否则随运行结束终止；命令行按位置赋给普通参数、按名称赋给选项；版本 0 不设网络能力包；单字母参数直接作为短选项，不支持同一参数绑定两个名称。第 2、6、8、9 题于 2026-11-30 敲定；第 7 题同日附理由暂缓，待统计完成后已于 2026-12-04 敲定；第 10 题关于启动耗时预算是否需要压过 `dash` 于 2026-12-05 敲定；第 13 题同日作出决定后，因随后出炉的全量样本统计数据而重新开启讨论。

1. **允许单个参数同时拥有长短两个名称。** 2026-11-29 已对版本 0 作出决定：单字母参数即短选项，任何参数均不支持绑定两个名称。鉴于最初 40 个单元中有 6 个接收了模拟宿主无法表达的选项（含短选项），该设计留待收集真实用户反馈后再议。在 2026-12-04 基于本宿主的重测中，两家厂商的 agent 均在 40 个单元中的 3 个里将“长选项无法附带短别名”列为缺失功能，并在 `bin` 目录下 10 份 shell 包装脚本中的 5 份和 6 份里将“原样透传整条命令行”列为缺失——这类包装脚本需要把收到的每个词原封不动转发给下游程序，在本宿主下调用者需在以 `-` 开头的透传参数前手动加上 `--`（详见[仅凭内置指南让 agent 重写四十份脚本](https://nowa.im/cotty/zh/evidence/2026-12-the-forty-units-with-the-guide/)）。
2. **在脚本中支持事件规则（`on file.changed`、`every`、`keep`）。** 这需要常驻不退出的宿主进程以及存放持久化状态的目录。2026-11-30 已决定：推迟到后续版本以 `cotl run --stay` 形式支持，排在完成 40 个单元复测之后。
3. **跨文件代码复用。** 2026-11-29 已在 RFC 0017 中决定引入 `use` 语法：最初 10 个 Python 评测单元中有 4 个导入了项目内其他文件的函数，119 份公开 Python 脚本中也有 30 份为此修改了 `sys.path`。
4. **并发执行步骤与流式读取子进程输出。** 2026-11-29 决定将这两项能力正式纳入规范：RFC 0017 定义了逐元素批量调用与流（stream）抽象；同日按提案确定了本宿主的配套语义——并发子进程的输出行允许交错且默认无标准输入，需流式读取输出的子进程通过 `output="read"` 启动并用 `proc.lines` 消费，提供 `file.sha256` 而不提供字符串哈希，且本宿主环境不对真实运行设步数上限。
5. **内置网络能力包。** 2026-11-29 已决定：版本 0 不内置，脚本需要网络请求时直接调用 `curl`。后续版本若要引入网络包则必须支持 TLS，届时需按[工程规范](https://nowa.im/cotty/zh/handbook/engineering/)的依赖引入标准专门评审。
6. **参数级细粒度权限收窄（例如仅允许启动指定程序、仅允许读写指定目录）。** 目前宿主环境（place）已支持裁剪可挂载的接口范围；至于宿主是否还要在运行时检查具体参数值，取决于它究竟想防谁——毕竟一旦允许拉起某个外部子进程，该子进程自身的行为便脱离了宿主管控。2026-11-30 已决定：版本 0 不支持。
7. **以 `-` 开头的动态命令参数。** 在 cotty 中，若外部程序产出的文本以 `-` 开头且前面没有 `--` 分隔，禁止将其作为命令元素传入。在本宿主场景下，来自文件内容、子进程输出或 `file.glob` 的字符串同样比用户手敲的命令行词更不可信；但反过来，确实存在专门从配置文件读取选项并转发给下游命令的脚本。该问题于 2026-11-30 暂缓，等待 `cotl effects` 实现命令列表分析后统计真实数据，在此之前宿主不做拦截。2026-12-04 对两家厂商 agent 重写 40 个单元所得的 80 份程序进行了全量统计（详见[仅凭内置指南让 agent 重写四十份脚本](https://nowa.im/cotty/zh/evidence/2026-12-the-forty-units-with-the-guide/)）：共有 24 份程序在 78 处命令参数位置传入了此类动态文本，经人工按源码分类逐一核查，这 78 处没有一处的本意是传递命令行选项——它们全都是拼接在目录名后的子路径、目录列表输出的文件名、通配匹配出的路径，或是子进程输出的版本号与数字；凡是真正转发选项的程序，选项全都取自命令行参数或参数默认值。2026-12-04 已与 [RFC 0019](0019-cotl-serve-a-host-for-rules.md) 中的同一问题一并拍板：版本 0 不对以 `-` 开头的参数值做运行时拦截。原因在于 cotl 的运行时值并不携带来源污点标记（provenance），宿主无法区分一个字符串究竟来自外部文件还是来自用户命令行参数（而包装脚本必须被允许自由转发用户传入的选项）；若给语言的值系统加上来源标记，则会波及所有宿主。当前做法是由脚本作者按照内置指南规范在动态路径等参数前显式加上 `"--"`，并由 `cotl effects` 静态标出所有动态计算的命令参数。上述统计数据则提前量化了未来倘若引入值来源追踪后的误伤代价：对于这批真实脚本，拦截外部来源的前导 `-` 不会误杀任何合法意图。
8. **向用户交互提问。** 40 份评测程序中有 2 份需要请求用户确认“是/否”。2026-11-30 已决定：在版本 0 之后的下一个版本中引入 `ask.confirm` 与 `ask.text`，接口名与参数与 cotty 保持一致。
9. **Windows 平台支持。** 将命令表示为词列表的模型可直接跨平台复用，但进程组信号、八进制文件权限位及首行 shebang 机制无法直接平移到 Windows。2026-11-30 已决定：不在版本 0 支持范围内。
10. **各项配额常数与冷启动性能预算：** 包括 `parallel` 上限、`limits` 容量、64 层嵌套调用深度、`5 s` 与 `15 s` 信号清理时限、`100 ms` 轮询间隔，以及启动耗时预算。2026-11-29 先确立了定性原则：真实运行不设总步数上限，除单字符串与单列表容量外不设额外内存上限；收到中断信号后 `defer` 阶段的宽限期必须长于单次 `proc.stop` 等待时间，且第二次信号立即终止；`--dry` 试算不实际休眠等待也不读取交互终端。具体启动耗时预算于 2026-12-04 实测后写入验证章节，要求快于 bash、`python3` 与 `just`。2026-12-05 正式决定：不强求在启动耗时上击败 `dash`，并在预算条款处如实写明差距。实测 `dash` 在所有脚本上均领先，无子进程场景下领先 `0.18`–`0.19 ms`。指令级剖析显示，一次冷启动共执行 `1,860,758` 条指令，其中 `1,433,594` 条花在反序列化加载能力包元数据上；此前一次削减了其中 `2,460,883` 条指令的优化节省了 `0.16 ms`——按此比例推算，将能力包预编译固化最多可省约 `0.09 ms`，`dash` 依然更快。2026-12-05 原型实测验证了这一方案（见[编译期预生成能力包的启动耗时收益实测](https://nowa.im/cotty/zh/evidence/2026-12-packs-made-at-build-time/)）：实际节省 `0.12 ms`，使 `cotl run` 在不拉起外部程序的脚本上也一举反超 bash，此时 `dash` 在该场景下仍领先 `0.11`–`0.15 ms`。维护者于同日拍板采纳该改动：此后宿主直接将能力包固化在可执行文件中，正式构建的工具冷启动提速 `0.13`–`0.14 ms`，性能预算随之将 bash 纳入全部脚本的对比基准。剩余耗时均花在 CLI 工具自身初始化以及“执行第一步前先完整解析校验全文件”这一核心设计承诺上，这笔开销物有所值。
11. **主动指定脚本退出状态码的方式。** 2026-11-29 已按提案敲定采用 `script.fail` 动作。在此之前，脚本若想返回特定状态码，只能手动构造 `result` 中嵌套 `exit_status` 的记录传给 `fail` 关键字。在先前第 3 级能力的 74 份生成程序评测中，仅有 2 份写出了这种隐晦写法，多达 20 份在迁移说明中声称“语言无法指定退出状态码”（详见[两家厂商的 agent 在第 3 级语法下用 cotl 重写 Python 脚本](https://nowa.im/cotty/zh/evidence/2026-11-python-scripts-written-in-cotl-at-level-3/)）——因为当时该规则只写在宿主说明的一段散文里，而 agent 习惯去动作接口表中查找退出能力。未采纳仅在指南中补充一行说明的做法，也未采纳给核心语言 `fail` 关键字增加宿主专属参数的方案。通过将能力包元数据中的 `gives` 设为 `false`，按 RFC 0017 规范即可声明该动作必定失败，从而使静态试算也能在遇到它时准确终止。此外，允许入口动作使用 `stop` 或 `wait` 命名也于同一天在 RFC 0017 的开放问题 13 中敲定。
12. **多核并行执行支持。** 2026-12-01 已决定：按 RFC 0017 规范区分逐元素调用上的 `concurrent` 与 `parallel`，本宿主默认用工作线程执行 `parallel` 调用，传入 `--parallel processes` 时改用子进程执行。在一台空闲机器的 8 个核心上实测：8 份纯计算任务并行耗时与单份任务几乎相同；将单次调用分发给线程的调度开销仅 `1.2 µs`；单次工作量不足数微秒的超细粒度调用则使用 `concurrent` 更快（详见[cotl 多核并行实测](https://nowa.im/cotty/zh/evidence/2026-12-cotl-on-many-cores/)）。留待后续演进的事项包括：针对极细粒度任务的批量打包分发（batching），以及尚未实跑验证的 macOS 平台多 worker 表现。
13. **不带命令行参数启动多动作脚本时的默认行为。** 当前规范规定：包含多个公开动作且无 `main` 的脚本在不传任何参数启动时，打印动作列表并以状态码 `2` 退出；而 `justfile` 在此情形下会默认执行文件中的第一个 recipe。在迁移实测的 20 份脚本中，针对唯一一份首个 recipe 会实际执行构建任务的 justfile，两家厂商的 agent 均生成了名为 `default` 的动作——但本宿主在未显式点名时并不会自动运行 `default`。2026-12-05 最初决定维持现状（无参启动只打印列表），依据是那 20 份迁移样本所含的 10 份 justfile 中有 9 份在无参启动时本就是打印帮助列表。然而同日对全量样本库中全部 120 份 justfile 的统计显示（详见[二十份真实脚本迁移至 cotl 后的并排实跑对比](https://nowa.im/cotty/zh/evidence/2026-12-twenty-scripts-moved-and-run/)）：首个 recipe 仅打印列表的有 71 份，而无参启动即直接执行实质任务的有 44 份（其中 38 份直接在首个 recipe 体内编写命令，5 份通过依赖其他 recipe 触发，1 份递归调用 `just`）。鉴于这一全量比例，现将该问题重新开启：是否应允许脚本文件显式声明无参启动时默认执行哪一个动作？在新决议达成前仍维持现行规则——有此类需求的脚本可改写为单 `main` 动作，将其首个参数设为带默认值的子任务名。支持引入默认动作声明的理由是：超过三分之一的真实 justfile 采用这一交互习惯，直接运行脚本的用户预期就是立刻干活；反对理由则是：默认打印列表绝不会产生需要回滚的意外副作用，而无参即直接执行操作可能误触破坏性任务，且会导致“一条命令行究竟启动哪个入口动作”不再仅看命令行即可判定，而必须深入解析脚本内容。

## 实现计划

新增独立 crate `cotl-run`，与 cotl 其余 crate 一样采用 `MIT OR Apache-2.0` 双许可开源，内含 `cotl run` 宿主核心及 4 个配套能力包。除用于管理进程组与发送信号的底层绑定库 `libc` 外，不引入任何其他外部第三方依赖；所有操作系统原生调用均收敛在单一模块内，这也是整个 cotl 工作区所有 crate 中唯一包含 `unsafe` 代码的模块。CLI 工具 `cotl` 同步接入 `run`、`guide` 与 `describe place` 子命令。关于本宿主如何构建在底层执行引擎之上，详见架构文档 [cotl](https://nowa.im/cotty/zh/architecture/cotl/)。本宿主是 cotl 语言首个动工实现的运行宿主，在 RFC 0017 总体路线图中位列第 3 步（紧随解析器与值系统之后，早于 cotty 侧的一切集成工作）。内部按以下顺序分步推进：

1. 以纯数据形式定义 `run` 宿主环境与各能力包元数据，实现 `cotl describe place`。
2. 实现命令行到入口参数的解析映射、自动用法生成，并接入模糊测试目标。
3. 实现 `proc.run` 与 `proc.read`、退出状态码映射及标准错误单行摘要输出。
4. 实现 `files`、`out` 与 `script` 能力包。
5. 实现 `proc.start`、`proc.wait` 与 `proc.stop`，完善运行结束自动清理与信号处理状态机。
6. 实现文件、标准输入与子进程输出的按行流式读取，以及并发批量调用。
7. 实现 `--dry` 空跑试算与 `--trace` 调用追踪。
8. 编写内置指南文档，并完成 40 个脚本评测单元的复测验证。

在上述顺序之外，依据维护者 2026-12-01 的决定，在编写内置指南之前插入实现了基于多线程与多进程的 `parallel` 并行执行后端。

前置阅读建议：[RFC 0017](0017-a-language-for-rules-and-steps.md)、[cotl](https://nowa.im/cotty/zh/architecture/cotl/)，以及[用 cotl 重写日常脚本](https://nowa.im/cotty/zh/evidence/2026-11-everyday-scripts-written-in-cotl/)。

## 修订记录

- 2026-12-01：依据维护者决定，补全实现过程与同行审阅（[cotl](https://nowa.im/cotty/zh/architecture/cotl/)）中暴露出的未尽边界细节。明确步骤等待的子进程在收到信号后享有 `5 s` 退出宽限期，第二次收到同类信号立即发送 `KILL`；纯计算运行在步数配额检查点响应中断，宿主内部耗时操作在分片间隙响应中断；阻塞在底层系统调用中的宿主若在首个信号 `2 s` 及以后收到第二个信号则立即强制退出。明确后台子进程句柄的 `pid` 取首个程序的进程号，已退出的后台进程句柄保留至调用 `proc.stop` 或运行结束（最多保留 64 个），且 `proc.stop` 会等待进程组内所有成员退出。统一失败输出格式为 `FILE:LINE: CODE: MESSAGE`，`--trace` 输出采用源码字面量调用格式。规定 `--place` 自定义环境只能收窄而不能超出 `run`，不带 `--pack` 的 `cotl check --place FILE` 自动加载本宿主能力包。明确模式末尾的 `**` 匹配其下所有非隐藏条目、不跟随符号链接且不进入以 `.` 开头的隐藏目录。时间戳统一按 UTC 格式化。系统调用收敛于唯一含 `unsafe` 的模块。明确 `--dry` 按 `--trace` 格式向标准输出打印调用序列并对齐真实运行的失败行与退出状态码，`--assume` 的 `VALUE` 采用源码字面量写法，且对事实设定的假定值忽略调用参数全局生效。
- 2026-12-01：依据维护者决定，支持在多核上真正并行执行 `parallel` 调用，并为静态试算输出的调用文本设定体积上限（[cotl](https://nowa.im/cotty/zh/architecture/cotl/)、[cotl 多核并行实测](https://nowa.im/cotty/zh/evidence/2026-12-cotl-on-many-cores/)）。逐元素批量调用拆分为在主运行内交替推进的 `concurrent`，以及交由独立 worker（默认工作线程，或通过新增选项 `--parallel` 切换为子进程）隔离执行的 `parallel`。能力包为绑定主运行的专属接口标记 `of_run`，禁止隔离并行调用访问。worker 收到信号时按主运行相同流程终止当前调用项，且生命周期不超过整次运行。新增 `lost` 错误码表示多进程 worker 因崩溃异常退出。`--dry` 不启动独立 worker，且单次调用格式化超过 `64 MiB` 时以 `limit` 失败；`--trace` 对超过 `64 MiB` 的调用参数简写为 `…`。未开启 `--dry` 却传入 `--assume` 假定值时，宿主直接报错拒绝运行。
- 2026-12-02：依据维护者决定，隔离并行模式下同时活跃的 worker 数量改为严格按调用声明值按需扩展（[cotl](https://nowa.im/cotty/zh/architecture/cotl/)、[cotl 多核并行实测](https://nowa.im/cotty/zh/evidence/2026-12-cotl-on-many-cores/)）。此前 worker 总数受限于操作系统分配给进程的物理核心数，导致写有 `parallel 64` 的等待型任务每次只能小批量推进。同时明确每个隔离调用项默认占用环境 `parallel` 配额中的 1 个槽位；若其内部还嵌套了并发调用，则按比例分摊宿主环境的 `parallel` 总槽位。
- 2026-12-04：完成冷启动耗时实测并确立性能预算（[cotl run 脚本冷启动与执行开销对比](https://nowa.im/cotty/zh/evidence/2026-12-what-a-script-takes-to-start/)）。在 `sh`、`python3` 与 `just` 之外补充纳入专为快速启动设计的 `dash`（原测试中的 `sh` 实为 bash）。性能预算按项目统一范式表述为同一机器同一轮测试下的相对对比，并明确适用范围：含子进程调用的脚本快于 bash、`python3` 与 `just`；无子进程调用的脚本快于 `python3` 与 `just`。如实说明 `dash` 在全部脚本上、bash 在无子进程脚本上均快于 `cotl run` 且不在预算承诺内，是否需要进一步压过 `dash` 归入开放问题 10。
- 2026-12-04：由两家厂商的 agent 将样本外的 20 份脚本迁移至 cotl 并与原脚本并排实跑比对，实测结论写入验证章节（[二十份真实脚本迁移至 cotl 后的并排实跑对比](https://nowa.im/cotty/zh/evidence/2026-12-twenty-scripts-moved-and-run/)）。宿主内置指南补充说明了带 `pipe` 时 `errors="output"` 的流向。将实跑暴露出的五项行为差异提交维护者裁决（本版暂未改动规范）：新建文件权限掩码、无参启动多动作文件时的默认动作、找不到目标程序时返回状态码 `127`、将管道上游程序的标准错误送入管道，以及被启动子进程失败导致脚本退出时宿主额外输出到标准错误的那一行摘要。
- 2026-12-04：配合内置指南重跑 40 个评测单元并更新验证章节数据（[仅凭内置指南让 agent 重写四十份脚本](https://nowa.im/cotty/zh/evidence/2026-12-the-forty-units-with-the-guide/)）。开放问题 1 补充了 agent 新指出的命令行表达局限，开放问题 7 补充了动态参数前导 `-` 的全量统计，内置指南补齐了此前遗漏的说明。
- 2026-12-04：依据维护者决定，明确相对程序路径的解析基准并拍板敲定开放问题 7（[cotl](https://nowa.im/cotty/zh/architecture/cotl/)）。此前规范只说明了子进程在哪个工作目录启动，未规定形如 `./build.sh` 的相对可执行路径以何处为基准解析——宿主原先直接把相对路径和目标目录交给底层库，Linux 上虽按子进程目标目录解析，但底层进程库文档指出不同操作系统行为不一。现明确统一以子进程的启动目录为基准，并在启动前由宿主预先拼接补全为完整路径（与 shell 执行 `cd` 后的行为一致，也符合两家厂商 agent 在涉及该场景的唯一评测单元中的写法，见[仅凭内置指南让 agent 重写四十份脚本](https://nowa.im/cotty/zh/evidence/2026-12-the-forty-units-with-the-guide/)）。内核直接执行的二进制程序仍保持原样 `argv[0]`；通过首行 shebang 启动的脚本则收到补全后的完整路径（不同于 shell 在 `cd` 后仍传入相对路径）。同时与 [RFC 0019](0019-cotl-serve-a-host-for-rules.md) 保持一致，版本 0 不拦截以 `-` 开头的动态参数文本。
- 2026-12-05：维护者对 20 份脚本实跑提出的五项议题及“宿主无权发信号终止的残留进程”一并作出裁决并完成代码实现（[二十份真实脚本迁移至 cotl 后的并排实跑对比](https://nowa.im/cotty/zh/evidence/2026-12-twenty-scripts-moved-and-run/)、[cotl](https://nowa.im/cotty/zh/architecture/cotl/)）。权限掩码方面：宿主不设跨步骤驻留的全局掩码，而是在 `proc.run`、`proc.read` 与 `proc.start` 上新增步骤级参数 `mask`（同时约束 `to` 重定向文件与子进程新建文件），并在 `file.mkdir` 上新增 `mode`；已存在的目录保留原权限，随带 `mode` 目标目录一并新建的上级目录权限不超过该 `mode`（这两条规则及 `to` 文件的掩码约束均源自与原版 `umask 077` 脚本并排实跑的比对）；`file.write` 保证在写入正文前先收紧文件权限，承载步骤 `input` 数据的临时文件限制为仅当前用户可访问。找不到目标程序时改为报错 `no_program` 并附带 `exit_status: 127`，使未捕获该错误的脚本与 shell 一致返回 `127`；其他启动失败仍返回 `1`。新增 `errors="pipe"` 将管道末尾之前各程序的标准错误并入下游程序。无参启动多动作文件仍保持打印列表，结合全量统计新列为开放问题 13。保留子进程失败导致脚本退出时宿主在标准错误打印的摘要行。对于因系统拒绝信号而无法终止的子进程，输出单行告警后不再死等：`proc.stop` 以 `refused` 失败，运行收尾不再阻塞等待，且原本将返回 `0` 的运行改为返回 `1`。依据开放问题 10 确认启动耗时预算不要求击败 `dash`，通过首行 shebang 启动的脚本继续接收完整路径。支撑上述裁决的全量样本统计（共 360 份文件）：设置 `umask` 的在 120 份 shell 脚本中有 2 份、120 份 Python 脚本中有 2 份；将标准错误并入管道的在 120 份 shell 脚本中有 6 份、120 份 justfile 中有 1 份；显式返回状态码 `127` 的在全部 360 份文件中有 4 份，且无一例外均用于表示目标程序不存在或无法启动。
- 2026-12-05：随同日 RFC 0017 的修订，支持在脚本首行声明宿主环境（[cotl](https://nowa.im/cotty/zh/architecture/cotl/)）。`place run` 等价于无首行声明时的默认行为，`place "FILE"` 与命令行传入 `--place FILE` 等价；若首行与命令行冲突，或声明了本宿主不支持的目标（`serve` 环境、能力包或事件源定义行），均报 `not_here` 错误并拒绝运行。[脚本文件](#脚本文件)小节、`--place` 选项说明行以及静态检查子命令说明行已同步更新——那三条静态子命令同样按每个文件首行声明的宿主环境解析文件。
- 2026-12-05：实测编译期预生成能力包对冷启动耗时的节省幅度（[编译期预生成能力包的启动耗时收益实测](https://nowa.im/cotty/zh/evidence/2026-12-packs-made-at-build-time/)）。开放问题 10 此前按指令数估算可省 `0.09 ms`，原型实测在所有脚本上均节省 `0.12 ms`，使 `cotl run` 在不启动外部程序的脚本上也快于 bash，而 `dash` 依然保持领先。当时该原型尚未合入，性能预算暂维持不变，是否采纳交由维护者决定。
- 2026-12-05：依据维护者决定，宿主将能力包在工具构建阶段预生成并直接内置于程序中。启动时不再解析能力包 JSON，耗时缩短 `0.13`–`0.14 ms`（见[编译期预生成能力包的启动耗时收益实测](https://nowa.im/cotty/zh/evidence/2026-12-packs-made-at-build-time/)第 3、4 轮）。冷启动性能预算随之扩展为在所有脚本上均要求快于 bash（原先仅在含外部程序调用的脚本上要求快于 bash），`dash` 仍不列入预算门槛。脚本自身行为与命令行交互体验无任何其他变化。
- 2026-12-05：更新已知实现说明，补入已完成的内置指南（`guide`）。
- 2026-12-05：等待服务启动的那个示例改按 `cotl fmt` 的规范格式书写（见尚在讨论中的 [RFC 0021](0021-cotl-fmt-one-layout-for-a-file.md)）：它的 `else` 代码块在续行上打开，块内步骤比该续行多缩进一级。示例的含义不变。
- 2026-12-08：按维护者当天的决定，并配合 [RFC 0017](0017-a-language-for-rules-and-steps.md#执行步骤) 的同日修订，信号在 `defer` 块执行中途到达时，该 `defer` 块会执行到底（见[运行过程与终止清理](#运行过程与终止清理)）。此前宿主会把信号转发给清理步骤正在等待的子进程，该 `defer` 块的剩余步骤也不再执行。现在清理步骤等待的结果照常等待（仍受 `defer` 收尾阶段 `15 s` 总时限约束），由外部进程单独发给宿主进程的信号不再转发给它的子进程。第二次信号仍然立即终止 `defer` 收尾阶段及其子进程。清理步骤向读端已关闭的输出写入时，写入内容直接丢弃，步骤视为已完成；此前这种情况下该 `defer` 块的剩余步骤会被放弃。测试向量表为信号的情形新增一行。
- 2026-12-19：`cotl run` 自身的选项改按工具所有子命令共用的规则解析，与同日修订的 [RFC 0017](0017-a-language-for-rules-and-steps.md#命令行工具-cotl) 一致。值可以写在 `=` 之后。`FILE` 之前以单个 `-` 开头的词会被拒绝，此前它会被当作脚本文件。`FILE` 之前的 `--` 结束选项。同一名字的 `--assume` 只能出现一次，此前两个都会保留。`FILE` 之前的 `--help` 打印该子命令的用法。`cotl effects --json` 的示例按工具的实际输出补上每行的 `computed` 成员，汇总行列出三项计数。维护者于 2026-12-19 决定：针对各接口的 review 中成立的问题在首个发布版本之前修改；本次修订的具体写法尚未经维护者确认。
