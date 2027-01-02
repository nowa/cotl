---
title: "命令行"
linkTitle: "命令行"
weight: 105
group: tool
description: "cotl 二进制全部子命令、选项开关、JSON 输出结构与退出状态码的完整参考。"
---

语言检查器、格式化器、副作用分析器、语言服务器以及两个标准运行宿主全部集成在单一二进制 `cotl` 中。

## 子命令详解

### `cotl run`

```text
cotl run [--dry-run [--assume NAME=VALUE]…] [--trace] [--place FILE]
         [--pack FILE]… [--parallel threads|processes|turns]
         [--record FILE | --replay FILE] FILE | - | -e CODE [WORD …]
```

以 Level 3 脚本宿主运行 `FILE`。`FILE` 之前的选项归 `cotl run` 解析，`FILE` 之后的全部参数按 `action main(...)` 签名解析（若无 `main`，则将首个词作为公开子命令名）。

- 在 `FILE` 的位置写 `-` 时从标准输入读取脚本，写 `-e CODE` 时把下一个词当作脚本，见[不经文件运行脚本](run.md#不经文件运行脚本)。
- `--dry-run`：不执行任何真实外部动作，仅推演控制流；配合 `--assume` 注入模拟返回值（按 `cotl` 字面量书写，如 `--assume proc.read='"v1.2"'`）。
- `--trace`：在每次调用宿主动作前向标准错误打印 `FILE:LINE: CALL`。
- `--record FILE`：把本次运行向机器提出的每个请求和得到的应答写入 `FILE`，见[录制与重放](run.md#录制与重放)。
- `--replay FILE`：根据这样的文件把运行重做一遍。重放不对外执行任何操作；脚本后面不能再写参数，参数取自录制文件。
- `--place FILE`：在自定义挂载点 JSON 文件定义的挂载点上运行脚本。它只能挂载 `run` 的一部分能力，但可以[调高资源上限](limits.md#在命令行调整)。
- `--pack FILE`：挂载[由外部程序提供的能力包](run.md#由外部程序提供的能力包)，包文件用 `program` 字段写明程序；有几个包就写几次。

### `cotl serve`

```text
cotl serve [--record FILE | --dry-run [--assume NAME=VALUE]…] [--trace] [--json] [--place FILE]
           [--state FOLDER] [--lines NAME | --pack FILE] FILE …
           [-- PROGRAM [ARGUMENT …]]
```

常驻运行，监听系统时钟与 `--` 后事件源程序 `PROGRAM` 的输出并触发规则。

- `--lines NAME`：将 `PROGRAM` 输出的每一行作为名为 `NAME` 的事件（若为 JSON 对象则直接展开字段，否则放入 `{line: TEXT}`）。
- `--pack FILE`：加载能力包定义，并与 `PROGRAM` 通过双向 JSON-lines 协议收发事件、应答与动作调用。
- `--state FOLDER`：开启状态持久化（`keeps`），将 `keep` 变量与等待中的运行落盘，跨重启自动续跑。

### `cotl check`

```text
cotl check [--json] [--fix] [--place FILE] [--pack FILE]… [--lines NAME] FILE … | - | -e CODE
cotl check [--json] --pack FILE …
```

按文件首行声明的 `place`（或命令行指定挂载点）检查语法、名称与类型，并自动计算所有内联 `example` 断言。加 `--fix` 时最多迭代 8 轮将确定性错误修复写回文件（仅含警告且可正常装载的文件不会被改写）。

退出码：无错误返回 `0`；存在错误返回 `1`。

**`cotl check --pack FILE`** 不带 cotl 文件时只读取能力包，供能力包的作者使用。它逐一列出各 Schema 中可能限制取值、但语言并不校验的关键字（如 `pattern`、`exclusiveMinimum`）及其在能力包中的位置，这些限制须由宿主自行校验。语言会校验哪些关键字，见[能力包与挂载点格式](packs.md)。它还会列出没有读取的字段，并给出可能想写的字段名：把事实的 `type` 写成 `gives` 后，该事实可以是任意值。没有声明 `effect` 的动作也会列出，因为 `cotl effects` 无从说明调用它们会做什么；如果确实不会影响文件之外的任何东西，请写上 `"effect": []`。退出码：能力包均可加载时返回 `0`，列出了内容时也一样；有能力包无法加载时返回 `2`。

**`cotl check --fix` 自动修复流程：** 对命令行点名的每个文件，工具将其中所有带 `fix` 的**错误（error）** 一次性应用替换后重新解析文本（因为修掉外层语法错误后可能暴露出内层被遮蔽的其他错误），如此迭代直至某轮解析不再发现可自动修复的错误，或达到最多 8 轮上限。在同一轮扫描中，若后一条诊断项的源码起始偏移落在前一条已采纳修改区间的结束位置之前（或与前一条起始位置重合），本轮暂跳过后者的修改，留待下一轮重新解析定位后再处理。若采纳某一轮的修改会使文件超出其挂载点允许的长度，则放弃这一轮的修改，因为超长的文件无法读取。全部轮次跑完后，仅当文件内容确实发生了修改时，才通过“新建同权限临时文件写入完整新内容 + 原子重命名替换目标路径（遇符号链接则跟随穿透至真实目标文件）”的方式一次性落盘，且绝不修改未在命令行点名的被引用文件。点名的文件全部读入之后才写入第一个文件，因此某个文件无法读取时命令直接结束，任何文件都不会被改动。**警告（warning）自带的 `fix` 绝不会由 `--fix` 自动写入：** 因为零错误的文件原本就能被宿主正常加载运行，贸然应用警告修复会静默改变既有运行行为（例如为 `"{cwd}"` 自动补上 `f` 会把原本按字面输出的字符串变成读取变量展开）。因此 `--fix` 保证绝不改动任何原本已可正常加载的文件。所有已自动应用的修复会排在剩余未解决诊断项之前先行输出：纯文本模式下将原级别槽位替换为 `fixed`（行列号保持检出该项那一轮的原坐标），`--json` 模式下在原 `finding` 对象上附加 `"fixed": true`；末行汇总在错误与警告数之后追加如 `, 3 fixed`，命令退出码仅取决于修复后仍残留的未解决诊断项。

### `cotl fmt`

```text
cotl fmt [--check] FILE …
cotl fmt [--check] -
```

将文件重写为语言唯一的规范缩进与行内间距排版。`--check` 仅检查不落盘：发现未排版文件退出码为 `1`，语法错误退出码为 `2`。

### `cotl effects`

```text
cotl effects [--json] [--place FILE] [--pack FILE]… [--lines NAME] FILE … | - | -e CODE
cotl effects --since LIST [--json] [--place FILE] [--pack FILE]… [--lines NAME] FILE | - | -e CODE
```

列出文件中每个公开动作和每条规则可能产生的外部影响（`starts`、`writes`、`reads`、`removes`、`prints` 等），不运行任何内容。能力包没有说明某个动作做什么时，对它的调用标为 `effect unknown`。每一项附带源码中写明的参数；能从源码判断时，还会给出一次运行中的最多调用次数（`at most N`）；写在 `defer` 中的调用标有 `deferred`。以 `_` 开头的私有动作，在被公开动作或规则调用时一并列出。每处调用的下方列出它的[来源](#调用的来源)。传入 `--since` 时，将文件[与已批准的清单比较](#与已批准的清单比较)。

退出码：正常返回 `0`；文件含错误时返回 `2`，并在原列表位置输出错误诊断项。传入 `--since` 时，清单与全部正文都相同返回 `0`，任何一项不同返回 `1`，无法比较返回 `2`。

### `cotl try`

```text
cotl try [--json] [--place FILE] [--pack FILE]… [--lines NAME]
         [--event JSON] [--assume NAME=VALUE]… FILE:LINE | FILE:ACTION
cotl try --events EVENTS [--json] [--place FILE] [--pack FILE]… [--lines NAME]
         [--assume NAME=VALUE]… FILE …
```

用给定的事件、事实和动作返回值，推演指定行上的规则或动作，或者指定名称的动作，不执行任何外部动作。依次打印：规则是否触发、条件的求值结果及读取了哪些事实、将发出的每次调用、将更新的 `keep` 持久值，以及最终返回值或失败原因。

`--assume` 中的 `VALUE` 按 cotl 源码字面量语法书写（文本要带引号），同一个 `NAME` 只能给一次；`NAME` 也可以是带实参的一次调用，此时每个调用各给一次，如 `--assume 'file.read("a.txt")="red"' --assume 'file.read("b.txt")="blue"'`，规则与示例相同（见[按实参给定](files.md#内联示例断言example)）。值的位置也可以写 `fails` 与一种失败，如 `--assume 'proc.read=fails "no repository"'`。若 `NAME` 匹配目标动作的形参名则作为调用入参；`NAME` 为 `event_name` 时，指定由哪个事件触发规则，省略时取规则头中的第一个事件名，指定规则没有监听的事件名则按用法错误处理；其他情况视为某个宿主事实或外部动作的模拟返回值（对带参事实设定的模拟值对其余任意调用入参均生效）。`--event` 的 `JSON` 即记录 `event`；能力包声明触发事件的某个字段是时间时，其中的文本会还原为时间。

退出码：推演规则时：触发返回 `0`，未触发返回 `1`（无论触发后步骤最终成败）；推演动作时：正常完成返回 `0`，运行失败返回 `1`；文件含静态错误、指定行既无规则也无动作或没有该名称的动作时返回 `2`。

传入 `--events` 时，向文件中的全部规则播放一组事件，见[按时间播放一组事件](#按时间播放一组事件)。

### `cotl describe`

```text
cotl describe [--json] [function [NAME]]
cotl describe [--json] place [NAME | --place FILE] [--pack FILE]…
cotl describe pack NAME
cotl describe [--json] fact|action|event [NAME] [--place FILE] [--pack FILE]…
cotl describe [--json] [--place FILE] [--pack FILE]… [--lines NAME] FILE …
```

- **语言。** 打印语言版本与全部内置函数，指定 `NAME` 时只打印这一个函数。
- **挂载点。** 打印一个挂载点（`run` 或 `serve`）及其挂载的全部内容。`--place` 与 `--pack` 的含义与 `cotl check` 的同名选项相同。
- **能力包。** 输出工具自带的一个能力包，内容就是 `--pack` 读取的那种文件：只有一个 JSON 对象，带不带 `--json` 都相同。`cotl describe pack clock > clock.json` 得到的文件可以直接使用。它的 `clock` 含有事实 `clock.now`；只挂载 `cotl_rules::clock()` 的宿主没有这个事实，应使用 `cotl_rules::CLOCK`。
- **挂载点中的条目。** 打印挂载点中的一个条目，省略 `NAME` 时打印该类的全部条目。不带选项时查看的是 `run`。
- **文件。** 打印一个文件可供其他文件引用的内容，说明如下。

**`cotl describe FILE`** 按源码顺序列出一个文件中可以被其他文件通过 `use` 引用的名称：动作、函数、`record` 声明和 `let`，以 `_` 开头的除外。规则和 `keep` 持久值不能被引用，从其他文件引用来的名称也不属于这个文件，因此都不列出。每个名称会打印所在行、源码中的声明（含各参数的类型）、可以从源码判断出的返回值类型，以及紧邻其上方的注释。`record` 声明的每个字段占一行，字段的注释写在它的下面。文件按自身的挂载点读取，与 `cotl check` 相同，但不计算其中的 `example`：不求值，不执行动作，也不读取任何事实。首个词为 `function`、`place`、`pack`、`fact`、`action`、`event` 时，描述的是对应的内容；首个词为其他内容时一律视为文件。文件名恰好是这六个词之一时，写作 `./place`。

例如，文件 `lib/version.cotl` 的内容为：

```cotl
# The parts of a version: "v1.2.3" gives [1, 2, 3].
fn parts(tag: text) = [int(part) for part in split(slice(tag, 1), ".")]

# Tags the commit and sends the tag.
action publish(tag: text, remote: text = "origin") {
  proc.run ["git", "tag", tag]
  proc.run ["git", "push", remote, tag]
}
```

`cotl describe lib/version.cotl` 会打印：

```text
lib/version.cotl:2: fn parts(tag: text) gives list
    The parts of a version: "v1.2.3" gives [1, 2, 3].

lib/version.cotl:5: action publish(tag: text, remote: text = "origin")
    Tags the commit and sends the tag.
```

退出码：正常返回 `0`；查无此名，或文件含有错误时返回 `2`，后者在原列表位置输出错误诊断项。

### `cotl guide` 与 `cotl lsp`

- `cotl guide [language | run | serve | moving]`：在终端直接输出内置 Markdown 指南。
- `cotl lsp [--stdio]`：通过标准输入输出启动 Language Server Protocol 服务。

## 按时间播放一组事件

`cotl try --events EVENTS FILE …` 用自己的时钟向文件中的规则依次播放一组事件，不执行任何外部动作。逐个推演事件时看不到的问题，在这里可以看到：两个事件接连到来、`held` 差一秒没有满足、`queue` 已满，或者下一个事件到来时上一次调用还没有结束。

例如，文件 `hall.cotl` 的内容为：

```cotl file=hall.cotl
place serve lines motion

# Lights the hall, and puts the light out three minutes after the last motion.
on motion mode restart {
  proc.run ["light", "on"]
  wait 3m
  proc.run ["light", "off"]
}
```

文件 `hall.jsonl` 的内容为：

```json
{"at": "0s", "action": "proc.run", "takes": "15s"}
{"at": "10s", "event": "motion", "fields": {"room": "hall"}}
{"at": "20s", "event": "motion", "fields": {"room": "hall"}}
{"at": "5m"}
```

`cotl try --events hall.jsonl hall.cotl` 会打印：

```text
10s: motion {room: "hall"}
10s: hall.cotl:4: run 1 begins
10s: hall.cotl:5: proc.run ["light", "on"]
20s: motion {room: "hall"}
20s: hall.cotl:5: run 1 waits no longer for proc.run
20s: hall.cotl:4: run 1 has ended: stopped
20s: hall.cotl:4: run 2 begins
20s: hall.cotl:5: proc.run ["light", "on"]
215s: hall.cotl:7: proc.run ["light", "off"]
230s: hall.cotl:4: run 2 has ended: done
5m: a run used at most 8 of 10,000,000 units, 2 of 10,000 calls
```

**`EVENTS` 的每一行**是一个 JSON 对象。`at` 是这一行生效的时刻，从播放开始算起：可以是按 cotl 源码写法的时长文本，也可以是秒数。各行的时刻不能早于上一行，空行会跳过。除 `at` 之外，一行最多包含下列内容中的一种；什么都不写时，只表示播放要持续到这一刻：

| 该行包含 | 从这一刻起 |
|---|---|
| `event`，可带 `fields` 和 `asked` | 事件到来一次，字段如 `fields` 所写。带 `asked` 时，送给订阅参数等于该值的规则（例如 `on file.changed "notes"`）以及没有订阅参数的规则；不带 `asked` 时，只送给没有订阅参数的规则 |
| `facts`，一个对象 | 其中每个事实取所写的值。键可以是源码中的完整写法，例如 `env("HOME")`；也可以只写事实的名称，对没有单独说明的所有参数生效。数据流的值写成由各元素组成的列表 |
| `action`，可带 `takes`、`gives` 和 `fails` | 此后对该动作的调用耗时 `takes`，然后返回 `gives`，或以 `fails` 中的 `code` 和 `message` 失败。省略 `takes` 时不耗时，省略 `gives` 时返回 `none`。已经发出的调用不受影响 |

**其他行。** [`cotl serve` 的录制文件](serve.md#录制)还包含下列各种行，它们也可以手写：

| 该行包含 | 含义 |
|---|---|
| `ended`，可带 `gives` 或 `fails` | 一次调用在此刻结束。`ended` 写动作名，指该动作最早发起、尚未结束的一次调用，还可以用 `with` 写明全部或部分参数。有这样一行等着的调用，不按 `action` 行处理 |
| `element` 与 `of` | 流的下一个元素在此刻到来。`of` 写事实名，指最早打开、尚未结束的那个流 |
| `no_more`，可带 `fails` | 该事实的流不再有元素。带有 `fails` 时，流以这一失败告终 |
| `clock` | 墙钟从此刻起显示这一时间 |
| `zone`，可带 `from` | 时区从此刻起比 UTC 快这么多秒。带有 `from` 时，指从该时间起、到下一个写明的时间为止。第一行可以在其他内容之外再写 `zone` |
| `end` | 宿主在此刻退出。`"as_they_wait"`：事件源已结束，不再有事件，各次运行继续到结束或进入等待；`"with_defer"`：收到信号，终止各次运行并执行它们的延迟步骤；`"at_once"`：不再等待延迟步骤 |
| `call`（编号）、`action` 与 `with` | 规则在这一时刻发起过这次调用。这一行本身不引起任何动作，`ended` 与 `given_up` 可以用编号指明这次调用。`given_up` 表示运行不再等待它 |
| `cancel`（编号） | 不再需要对某个事件的应答。编号就是该事件 `event` 行中的 `number` |
| `stream`（编号）、`fact` 与 `with` | 规则在这一时刻打开过这个流，`with` 是参数列表。`of` 与 `no_more` 可以用编号指明这个流 |

- **`late`** 可以写在任何一行，表示宿主晚了这么久。在这一行之前的这段时间里到期的内容，都推迟到这一行时一并处理；错过多次也只算一次。`{"at": "9h", "late": "8h"}` 就是机器睡眠 8 小时后的情形。
- **`event`** 可以用 `asks` 代替 `asked`，列出多个值：事件交给订阅参数等于其中任一值的规则，`null` 表示没有订阅参数的规则。旁边写 `"just": true` 时，只交给订阅参数恰好是这些值的规则，录制文件中的每个 `file.changed` 都是如此。`"awaited": false` 表示没有人等待应答。`number` 是该事件的编号，供 `cancel` 行引用。
- **`facts`** 中的值可以写成 `{"$fails": {"code": "…", "message": "…"}}`，表示读取这个事实会失败。带有 `"told": false` 时，值从此刻起改变，但 `wait until` 与 `held` 要到下一次重新求值时才会发现。
- 如果能力包没有声明某个文本是时间还是时长，可以按 [`cotl run --record`](run.md#录制与重放) 的写法写成 `{"$time": "…"}` 与 `{"$duration": "…"}`。能力包声明为字节的字段直接写 base64 文本；在任何字段中都可以写成 `{"$bytes": "…"}`，表示字节。
- 某一行指明的调用或流如果并不存在或已经结束，`cancel` 指明的事件如果不再等待应答，或者 `end` 之后又有事件，该行会被忽略，并在输出中说明。

- **未说明的内容。** 事实取其类型的空值，动作立即返回 `none`。`--assume` 从播放开始就给出某个事实的值或某个动作的返回值。与带实参的 `--assume` 都不相符的调用同样取空值，播放不停止。除了命令行上的文件，不读取机器上的任何内容，也不读取已保存的状态：每个 `keep` 持久值都取声明中的初始值。因此同一组文件在任何机器上的输出都相同。
- **时间。** `clock.now` 与时钟事件都遵循播放的时钟。它从 2026-01-01 00:00 开始，也可以在第一行用 `start` 指定，例如 `"2026-03-01T08:00:00+01:00"`。没有写明别的时区时，时区为 UTC。读取 `clock.now` 的 `wait until` 每 100 毫秒重新求值一次，与 `cotl serve` 相同。
- **同一时刻的先后。** 到某一行的时刻为止应当发生的事，会先于这一行处理：调用结束、等待到期、时钟事件触发。
- **结束。** 播放到最后一行为止。此时仍在进行的运行会连同它们等待的内容一起打印，它们的延迟步骤不会执行。每次运行的步数单位与调用次数上限和 `cotl try` 相同。
- **行内的错误。** 开始播放之前，先按挂载点检查每一行。写了挂载点没有的事件、事实或动作，值的类型与能力包的声明不符，或者写了能力包不允许的字段，都会报错。监听该事件的每条规则都带有订阅参数，而这一行没有写 `asked` 时，同样报错。

**输出**的每一行都以播放开始后经过的时间开头。事件没有触发某条规则时会说明原因：条件及其读取的值；`mode` 不允许再启动时，列出仍在进行的运行；或者事件正在 `queue` 中等待，以及 `queue` 已满。传入 `--json` 时，每行是一个对象，含有以秒计的 `at` 和类别 `kind`：

| `kind` | 含义 | 字段 |
|---|---|---|
| `event` | 事件到来 | `event`、`asked` 或 `asks`、`fields` |
| `facts` | 事实的值改变 | `facts`；`told` 为 `false` 时也写出 |
| `not_set_off` | 事件没有触发某条规则 | `file`、`line` 和原因 `why`：`condition`，附 `when`、`read` 和 `more`；`failed`，附条件的失败信息；`goes_on`、`parallel`、`waits`、`full` 和 `joined`，附仍在进行的运行 `runs`；或 `overtaken`。`joined`：规则正在运行；事件列出的内容与其他等待的事件合并，在这次运行之后触发规则。 |
| `begins` | 一次运行开始；带有 `goes_on` 时，从宿主上次退出时等待的位置继续 | `file`、`line`、`run`、`goes_on` |
| `call` | 运行调用一个动作 | `run`、`do`、`with`、`file`、`line`、`deferred`；播放录制文件时另有 `recorded`，即这次调用在录制中的时刻，没有时为 `null`。只负责打印的调用没有这一字段 |
| `given_up` | 运行不再等待某次调用 | `run`、`do`、`file`、`line` |
| `keeps` | `keep` 持久值改变 | `file`、`name`、`value` |
| `answer` | 需要应答的事件得到应答 | `event`、`answer`；没有规则应答时，`answer` 为 `null`。有规则[没有给出判断](serve.md#事件分发与规则触发)时，还有 `busy`、`failed` 与 `late`，即这些规则的数目 |
| `cancel` | 不再需要对某个事件的应答 | `event` |
| `ended` | 一次运行结束 | `file`、`line`、`run` 和结果 `ended`：`done`、`stopped`，或 `failed`，附失败信息和 `failed_at` |
| `goes_on` | 播放结束时运行仍在进行 | `file`、`line`、`run`、`waits` |
| `clock`、`zone`、`end` | `EVENTS` 中的一行如此说明 | `clock`；`zone` 与 `from`；`end` |
| `passed_over` | `EVENTS` 中的一行没有作用对象 | `events_line`、`why` |
| `let_go` | 按现在的规则，某次等待中的运行无法继续 | `file`、`line`、`why` |
| `not_recorded` | 规则读取了录制文件中没有的事实，只说明一次 | `fact`、`value` |
| `not_made` | 播放结束时，录制中有些调用没有发起 | `calls`，以及 `first`，含 `at` 与 `do` |
| `recording_ends` | 录制文件为什么到此为止 | `over`：`host`、`limit` 或 `unsaid` |
| `replay_differs` | 规则没有改动，播放却与录制不同 | `events_line`、`message` |
| `summary` | 最后一行 | `runs`、`calls`、`failed`、单次运行最多的步数 `units`，以及条件单次求值最多的步数 `condition_units` |

若某一行与 `EVENTS` 中的事件有关，`events_line` 是该事件在文件中的行号。

退出码：播放到最后返回 `0`；其中有运行或条件失败时返回 `1`；文件、`EVENTS` 或命令行有误，或者规则没有改动而播放与录制不同时，返回 `2`。

## 命令行参数的解析

**用文本代替文件。** `cotl check` 与 `cotl effects`（包括带 `--since` 时）可以用 `-` 从标准输入读取一个文件，也可以用 `-e CODE` 把下一个词当作文件内容，与 `cotl run` 相同（见[不经文件运行脚本](run.md#不经文件运行脚本)）。此时不能再列出其他文件。输出中把它写作 `-` 或 `-e`，它所在的目录就是启动命令时的目录。`check --fix` 此时没有可以写回的文件，因此会被拒绝。脚本读取标准输入时，`check` 不作提示，因为它可以用 `cotl run -e` 运行。

所有子命令按同一套规则解析命令行，与[脚本自身参数的解析规则](run.md#命令行解析)一致。选项以 `--` 开头，可以写在文件之前或之后。选项的值取下一个词（无论它以什么开头），也可以用 `=` 写在同一个词里，例如 `--place=FILE`。只接受一个值的选项只能出现一次；`--pack` 每出现一次指定一个能力包。以单个 `-` 开头且不止一个字符的词不会被当作文件：`-h` 等同于 `--help`，`run`、`check` 与 `effects` 的 `-e` 把下一个词当作文件内容，其余一律拒绝；确有这种名字的文件写作 `./-name`，或放在 `--` 之后，`--` 之后的词全部视为文件。`serve` 的 `--` 之后是事件源，即[一个程序及其自身的参数](serve.md#命令行接口)；作为选项值出现的 `--` 不结束选项。`--help` 不接受值。参数不是合法 UTF-8 时，它不可能是工具要读取的任何名字：工具在子命令解析命令行之前即以退出码 `2` 结束。遇到子命令不接受的词时，命令在读取或写入任何文件之前以退出码 `2` 结束，并在错误信息之后附上该子命令的用法行。退出码 `1` 表示命令给出了否定的回答：`check` 发现错误，`cotl fmt --check` 发现文件不符合[规范格式](formatting.md)，`try` 推演出规则不会触发或动作会失败。`serve` 在[事件源未正常结束](serve.md#退出流程与退出码)时以 `1` 退出。退出码 `2` 表示命令无法完成所要求的工作：用法错误、文件无法读取或写入，以及 `effects`、`try`、`fmt`、`run` 或 `serve` 要读取的文件含有错误。标准输出的读取方提前退出时，只是不再输出，别无影响：文件照常写入，退出码不变。标准输出无法写入时，在标准错误上说明原因，并以退出码 `2` 结束。

### 未指定挂载点时

未显式传入 `--pack` 与 `--place` 时，若文件首行声明了宿主环境则按首行环境解析，未声明首行的文件默认按 `run` 宿主环境解析。显式传入 `--place run` 时，未声明首行的文件同样按 `run` 解析，而首行声明了其他环境的文件则跳过不读。显式传入 `--place FILE` 且未传 `--pack` 时，自动绑定本宿主的内置能力包集合。

### 同时给出能力包

传入 `--place run`，或首行写了 `run` 时，`--pack` 与在 `cotl run` 中一样，用于加载[由外部程序提供的能力包](run.md#由外部程序提供的能力包)。传入 `--place serve`，或首行写了 `serve` 时，它指事件源的能力包。只传 `--pack` 而不传 `--place` 时，没有首行声明的文件在仅含这些能力包的环境中读取。

挂载点文件与能力包同时出现时（能力包来自 `--pack` 或首行），这个挂载点文件可能属于别的宿主，也可能属于 `cotl serve` 或 `cotl run`。各命令和语言服务器按以下顺序判断，取第一条符合的：

1. 所读文件的首行写了 `run` 或 `serve`：按该宿主读取。`cotl describe place` 不涉及这一条。
2. 传入了 `--lines`：按 `cotl serve` 读取。
3. 挂载点文件至少列出一个能力包，列出的每个包都在同时给出的能力包之中，并且同时给出的能力包中至少有一个不带 `program`：它是某个宿主自己的挂载点，只含这些包，不挂载 `cotl run` 和 `cotl serve` 自带的任何内容。
4. 挂载点文件开启了 `keeps`，或者只给出一个能力包且包里没有 `program`：等同于 `cotl serve --place FILE --pack FILE`。
5. 其余情况等同于 `cotl run --place FILE --pack FILE …`。因此，只列出带 `program` 的能力包的挂载点文件用于脚本，`cotl effects` 会在其中显示 `starts` 和所启动的程序。

确定宿主之后，该宿主的规则全部适用，所以 `cotl check` 得到的结果与该宿主实际加载时一致。当某个名称因为挂载点被当作 `cotl serve` 的挂载点而缺少时，提示会说明这一点：事件源只提供流式事实。如果挂载点列出的某个能力包没有给出，提示还会写出它的名称和应补上的 `--pack`。

## 命令的输出

**人类可读纯文本输出格式：** 不传 `--json` 时，`cotl effects` 为每处调用输出一行：`FILE:LINE: EFFECTS: USE; in ACTION`，静态已知最大次数时追加 `; at most N`，属于延迟清理调用时追加 `; deferred`，动作所属的能力包由宿主启动外部程序提供时追加 `; program COMMAND`（其中 `USE` 按源码格式打印，参数中只有计算得出的部分以 `…` 占位，写明的部分照原文保留；`COMMAND` 按能力包文件里写的列表原样输出，例如 `["./db-pack"]`）。其下各行列出这处调用的[来源](#调用的来源)。`cotl try` 将每次调用打印为 `FILE:LINE: CALL`，之后输出 `gives VALUE` 或与宿主格式一致的失败行，最后一行是[这次运行的用量](#这次运行的用量)。推演规则时，首行先打印压为单行的规则头部并后缀 `: set off` 或 `: not set off`（若条件求值失败则一并打印失败信息）；若规则带有 `when` 条件，下一行输出 `when CONDITION`——将跨行条件压为语义等价的单行（两个 token 之间的换行或行尾注释替换为一个空格，双引号字符串内的换行转义为 `\n`、回车转义为 `\r`，跨行单引号字符串转为标准单行双引号字面量格式）；随后按首次读取的先后顺序，为条件实际读取过的每个宿主事实（写作 `env("HOME")` 等源码调用形式）和每个文件保留值各输出一行 `read USE = VALUE`，直观展示究竟是哪些数据决定了规则是否触发（因 `and` 短路或中途报错而未曾求值到的部分不会出现；最多列出前 1,000 项，超出部分末尾汇总一行 `read N more`，重复读取按实际发生次数累计）。

**参数中写明的部分：** 对于需要计算的参数，`cotl effects` 保留文件里写明的每一部分，只把计算得出的部分显示为 `…`：`["git", "tag", …]`、`["git", "add"] + …`、`f"{…}/cotl"`、`{PATH: "/usr/bin", TOKEN: …}`。一个名称如果只由一条 `let` 给出，之后没有任何 `set` 改动它，就按这条 `let` 写明的内容显示，被引用文件中的 `let` 也是如此。其他情况都算计算得出，例如函数调用和 `if` 的结果。显示出来的部分在每次运行中都成立，其余部分则不作任何说明：`f"{…}/cotl"` 只表示一段以 `/cotl` 结尾的文本，不表示它就是程序 `cotl`。文本块会为多行的值补上缩进（见[语法](syntax.md)）。这样的值如果全部写明，列出的就是补上缩进之后的文本；只要其中有计算得出的部分，整个值显示为 `…`，因为它在哪里换行要到运行时才知道。每个参数最多展开 64 个部分、保留 1,000 字节文本，超出的部分显示为 `…`。使用 `--json` 时，`shape` 字段按参数名给出一个只含一个字段的记录：`written` 是写明的值；`list` 是列表的各个元素；`record` 是记录的各个字段；`text` 是文本依次拼接的各个部分，计算得出的部分为 `null`；`joined` 是依次相接的多个列表，其中计算得出的部分可以有任意多个元素；`computed` 恒为 `true`，表示完全由计算得出。元素、字段和相接的列表本身也用这种记录表示。

### 调用的来源

一份文件算出的任何内容，都是由运行期间得到的外部输入算出来的：参数、事件、事实的值、动作的回答，以及文件的保留值。`cotl effects` 在每处调用的下方写明这些**来源**。来源由静态分析得出，文件里不需要写任何标注，也没有任何写法能让某个来源不被列出。

```text
deploy.cotl:7: starts: proc.run ["rsync", "-a", "--delete"] + … + ["public/", f"{…}:/srv/site/"]; in main; at most 3
  command from the argument server
  command by the argument dry
  by the answer of proc.read (line 4), the answer of proc.run (line 7)
```

| 行 | 含义 |
|---|---|
| `ARGUMENT from SOURCES` | 参数值由哪些来源算出 |
| `ARGUMENT by SOURCES` | 参数取哪个值由哪些来源决定 |
| `by SOURCES` | 这处调用是否发生、发生几次由哪些来源决定 |

没有来源的行省略。各种来源的写法如下：

| 来源 | 写法 |
|---|---|
| 事实的值 | 按源码写法，例如 `env("HOME")` |
| 某个步骤中动作的回答，包括它是否失败 | `the answer of proc.read (line 4)` |
| 动作的参数 | `the argument server` |
| 触发规则的事件及其名称 | `event`、`event_name` |
| 运行开始时保留值的内容 | `the kept value seen` |
| 来源超过 64 个，或者文件的写法使分析耗时过长 | `anything` |

- **字段：** 文件只用到来源的某个字段时，写出该字段，例如 `mail.read(…).subject`。
- **`from` 和 `by` 都要看：** 文件可以用“发送或不发送”来泄露 secret。这时发送的文本没有任何来源，只有 `by env("TOKEN")` 一行能看出问题。
- **保证的内容：** 列表可以多列实际不起作用的来源，但不会漏掉任何起作用的来源。只要一处调用的各个来源给出相同的内容，这处调用的次数和参数就相同，除非运行失败或触及资源上限。
- **不说明的内容：** 来源只说明用到了哪些输入，不说明对它做了什么处理。被启动的程序自行读取或发送的内容，也不在列表之内。

任何一步失败都会结束运行，因此一处调用之前的每一步也都决定着它是否发生。这类来源按动作统一给出，只出现在 `--json` 的 `fails` 对象中。

**超大共享复合值的输出保护：** 命令行工具格式化打印单次调用或单个返回值的输出上限为 64 MiB。若某个复合值在内部通过多处引用共享同一子结构（构成有向无环图），展开为字面文本后的总长度等于所有分支展开之和，极端情况下可能远超物理内存；`cotl try` 遇到此类超限结果时会在标准错误流打印拒写说明，并以退出码 `2` 终止。

**清单的上限：** 单个文件的清单最多列出 65,536 处调用，写出后最多 64 MiB；同一处调用列在几个动作或规则之下，就计几次。超出任一上限的文件没有清单，在原位置输出错误码为 `limit` 的诊断项，位置指向使清单超限的动作或规则，退出码为 `2`。清单绝不截断，因为只列一部分会让人误以为其余的调用不存在。文件本身仍可照常检查和运行。

### 与已批准的清单比较

读过一份文件的清单并批准运行之后，文件再有改动时，不必从头重读。把 `cotl effects --json FILE` 的输出保存下来，之后用 `cotl effects --since LIST FILE` 只看不同之处：

```text
$ cotl effects --json deploy.cotl > approved.json
  … deploy.cotl is changed …
$ cotl effects --since approved.json deploy.cotl
- deploy.cotl:7: starts: proc.run ["rsync", "-a", "--delete"] + … + ["public/", f"{…}:/srv/site/"]; in main; at most 3
    command from the argument server
    command by the argument dry
    by the answer of proc.read (line 4), the answer of proc.run (line 7)
+ deploy.cotl:7: reads: env("DEPLOY_HOST"); in main; at most 1
    by the answer of proc.read (line 4)
+ deploy.cotl:8: starts: proc.run ["rsync", "-a", "--delete"] + … + ["public/", f"{…}:/srv/site/"]; in main; at most 3
    command from env("DEPLOY_HOST"), the argument server
    command by the argument dry
    by the answer of proc.read (line 4), the answer of proc.run (line 8)
+ deploy.cotl:3: fails: main
    by env("DEPLOY_HOST")
2 added, 1 gone, 0 with other answers, 3 the same; other text: deploy.cotl
```

| 输出行 | 含义 |
|---|---|
| `- FILE:LINE: …` | 减少了这处调用。 |
| `+ FILE:LINE: …` | 增加了这处调用。一处调用只要有任何一项不同，就列为减少一处、增加一处。 |
| `~ FILE:LINE: …` | 调用的写法不变，但传入它或决定它的某个结果或事实改由另一处调用给出。下方只列出含有这类来源的行。 |
| `- FILE:LINE: fails: ACTION`、`+ FILE:LINE: fails: ACTION` | 决定动作是否失败的来源，减少的和增加的各成一项。 |

- **移动位置不算改动。** 文件、行号与列号都不参与比较。一个结果是否相同，要看给出它的那处调用是否相同，包括那处调用自身的来源，并一直追溯到最上游。
- **不替使用者判断改动是否无害。** 来源变少、次数变少的调用同样会列出：少掉的那个来源，可能正是被删掉的一道检查。
- **正文也要比较，** 方法是计算 SHA-256，范围包括文件本身，以及它引用的文件、挂载点文件和能力包文件。`if dry` 与 `if not dry` 的清单是相同的。清单相同而正文不同时，输出中会写明 `the list is the same, and the text is not: a condition, a number or the order of the steps may be another`，退出码为 `1`。
- **改名：** `let`、函数和以 `_` 开头的动作改名，不产生差异。文件中其他动作及其形参、`keep` 的值改名，以及规则头部中的名称改变，都会列出。
- **`LIST`** 必须是 `cotl effects --json` 对单个文件的完整输出。各个文件以相对于被列出文件所在目录的路径来识别，因此随文件一起保存的清单，在任何机器上都有效。生成清单时用过的 `--place`、`--pack` 和 `--lines`，比较时要照样写上。
- **它不做什么：** `cotl run` 不会索要清单。只有文件的编写者无法改写这份清单时，比较的结果才有意义。

### 这次运行的用量

`cotl try` 的最后一行写明，运行用掉了挂载点两项[用量上限](limits.md)中的多少：

```text
used 160 of 10,000,000 units, 2 of 10,000 calls
```

- **步数：** 每次等待过一段时间后，步数都从头计起，因此这一行给出两次等待之间用得最多的一段，上限也是按这一段判断的。
- **挂载点没有设上限时，** 只写数字：`used 403 units, 1 call`。
- **运行达到上限时，** 写的就是上限。之后延迟步骤的用量另计，不包括在内。
- **规则的 `when` 条件** 受同一个步数上限约束，并且不使用动作。它的步数单独写一行，紧跟在读取到的值之后：`used 19 of 10,000,000 units`。条件不成立或求值失败时，也有这一行。
- **使用 `--events` 时，** 整个播放给出两行。`a condition used at most 9 of 10,000,000 units` 是 `when` 条件对一个事件求值时最多用掉的步数，只有在没有任何事件需要对 `when` 求值时才不输出。`a run used at most 160 of 10,000,000 units, 2 of 10,000 calls` 分别取单次运行最多的步数与最多的调用次数，没有启动任何运行时不输出。带 `held` 或 `every` 的运行之后再次检查条件，用量计入该次运行。
- **使用 `--json` 时，** 运行的步数写在 `summary` 行的 `units` 中。该行的 `calls` 是列出的全部调用次数，包括达到上限之后的。条件的步数写在 `value` 行的 `units` 中；使用 `--events` 时写在 `summary` 行的 `condition_units` 中，文本输出里没有条件那一行时，也就没有这个字段。

没有触发的规则不会启动运行，因此没有关于运行的那一行；使用 `--json` 时，`summary` 中的两个数都是 0。

### `--json` 的输出

传入 `--json` 时，每行输出一个以 `kind` 区分类型的 JSON 对象：

| `kind` 值 | 产出命令 | 包含字段 |
|---|---|---|
| `cotl` | `describe`（首行） | `version`（工具版本号）、`language`（语言版本号） |
| `function` | `describe function` | `name`、`params`、`gives`、`description` |
| `action`、`function`、`let` | `describe FILE` | `file`、`line`（名称所在行）、`name`；`params`（`let` 没有此项），其中每个参数含 `name`、`optional`、`type`（函数中未标注类型的参数没有此项）与 `default`（`=` 之后的值，按源码写法）；`gives`（可能返回的值类型，例如 `int or num`；不返回值的动作为 `none`，给正则命名的 `let` 为 `pattern`，无法从源码判断时为 `any`，每次都会失败时省略）；`description`（紧邻其上方的注释行）；动作另有 `schema`，即其参数的 JSON Schema，上限同 `record` |
| `record` | `describe FILE` | `file`、`line`、`name`、`description`；`fields`，每个字段含 `name`、`type`、`optional`、`default` 与 `description`；`=` 之后是几个名称时另有 `one_of`，即这些名称；`=` 之后是方括号时另有 `list_of`，即括号里的类型；`schema`，对应的 JSON Schema，超出[上限](limits.md)时为 `null` |
| `finding` | `check` | `file`、`line`、`column`、`end_line`、`end_column`、`level`（`"error"` 或 `"warning"`）、`code`、`message`、`hint`、`nearest`（未找到符号时最多给出 3 个最相近的可用候选名）、`fix`（可机械修复时的替换文本）、`about`（[错误涉及的内容](#错误涉及的内容)，没有内容时省略）、`failure`（示例不成立，且运行、求值或规则的条件以失败告终时的那个失败：`code`、`message`、`by`，有内容时另有 `about`、`file` 与 `line`，与 `failure` 行相同），以及 `--fix` 实际已写回修改时的 `"fixed": true` |
| `not_read` | 只检查能力包的 `check` | `file`（能力包文件）；`at`（字段所在位置，如 `facts[0].gives`）；`field`（字段名）；有相近的字段名时另有 `near` |
| `not_held` | 只检查能力包的 `check` | `file`（能力包文件）；`at`（关键字所在位置，如 `actions[0].params.properties.width`）；`word`（关键字） |
| `no_effect` | 只检查能力包的 `check` | `file`（能力包文件）；`name`（没有声明 `effect` 的动作） |
| `file` | `effects`（位于一个文件的各处调用之前） | `file`；`role`（命令行上的文件为 `named`，被引用的文件为 `used`，另有 `place` 与 `pack`）；`path`（从命令行上那个文件所在的目录到该文件的相对路径，命令行上的文件自身没有此项）；`sha256`（文件字节的哈希）。生成清单时读取的每个文件各输出一条 |
| `effect` | `effects` | `file`、`line`、`column`、`in`（单行格式化的规则头部或所属动作名）、`said`（这处调用在纯文本清单中的写法）、`name`、`effect`（能力包没有说明该动作做什么时为 `null`）、`program`（动作所属的能力包由宿主启动外部程序提供时，该程序的启动命令，与能力包文件的写法一致）、`with`（静态字面传入的参数）、`computed`（需运行时动态计算的参数名列表）、`shape`（这些参数中有哪些部分写在文件里；一处也没有写明的参数不列出）、`sources`（按参数名给出含 `from` 与 `by` 的记录，两者都是[来源](#调用的来源)列表）、`by`（决定这处调用是否发生的来源列表）；以上两个字段没有来源时省略；`deferred`（当该调用位于 `defer` 内或经由 `defer` 间接到达时为 `true`），以及静态可推导时的单次运行最大调用次数 `times`：`for` 循环外计为 `1`；`for` 循环内取字面 `take` 上限、字面列表长度与字面数字 `range` 长度三者中的最小值，跨多层外围循环连乘，再乘以 `1 + 字面 retry 次数`（调用自带的 `each` 视同外包一层 `for`）。同一动作或规则经由多条分支路径到达同一调用点时合并为一条记录并将各路径次数相加；若其中部分路径位于 `defer` 内，则单独拆分出一条带 `deferred` 的记录。若外围某层 `for` 不具备上述三种静态上界之一、`retry` 次数非字面常数，或调用处于 `while`、流式 `for` 或递归动作内部，则省略 `times` 字段 |
| `fails` | `effects`（位于一个动作或一条规则的各处调用之后） | `file`、`line`、`in`，以及 `from`（决定某个步骤是否以失败结束运行的来源，以及失败消息的来源）。没有这类来源时不输出 |
| `file`、`effect`、`fails` | `effects --since` | 字段与上面相同，只输出有差异的对象，并附加 `since`：`gone`、`added` 或 `other`，后者用于以 `~` 列出的调用和正文有变化的文件 |
| `rule` | `try` 推演规则时（首行） | `rule`（单行规则头部）、`set_off`（布尔值），以及当条件求值报错失败（判定为不成立）时附带的 `code`、`message`、`by` 与 `about` |
| `value` | `try` 推演带 `when` 的规则时（紧接 `rule` 行之后） | `when`（压为单行的条件源码）、`holds`（布尔值）、`read`（记录条件求值过程中实际读取过的各项值：宿主事实以其源码调用形式为键，文件保留值以其变量名为键），以及当实际读取超过前 1,000 项上限时附带的 `more`（统计未列入 `read` 的剩余读取总次数，同一项重复读取两次计为 2），以及条件的步数 `units` |
| `call` | `try` | `do`、`with`、`file`、`line`，以及由直接或间接 `defer` 清理步骤发出的调用所带的 `"deferred": true` |
| `gives` | `try` | `value`（运行最终返回的值） |
| `keeps` | `try` | `name` 与 `value`：运行会更新的 `keep` 持久值，以及更新后的值 |
| `failure` | `try` | `code`、`message`、`by`、`about`（没有内容时省略），以及具有明确源码位置时附带的 `file` 与 `line`（展示运行将如何失败） |
| `summary` | 每个命令的末行 | 前序各类输出行的统计计数：`check` 为 `files`、`errors`、`warnings`，传入 `--fix` 时另有 `fixed`，只检查能力包时为 `packs`、`not_read`、`not_held` 与 `no_effect`；`effects` 为 `files`、`effects`，以及 `errors`（没有列表的文件的错误数），传入 `--since` 时，`effects` 改为各类调用的计数 `added`、`gone`、`other`、`same`，以及正文有变化的文件数 `texts`；`describe` 为 `functions`，描述挂载点时为 `facts`、`actions`、`events`，描述文件时为 `files`、`actions`、`functions`、`records`、`lets`、`errors`；推演动作时含 `action`、`calls` 与 `units`；推演规则时含 `rule`、`calls`、`units`（规则未触发时同样输出），以及原本在真实运行中会发生时间等待的修饰符 `held` 与 `every`（按源码字面格式输出时长）；被推演的文件含错误时为 `errors` |
| `error` | 末行，取代 `summary` | `code`（用法错误为 `bad_arguments`，其余为 `failed`）与 `message`。命令无法完成所要求的工作，以退出码 `2` 结束；传入 `--json` 时由这一行说明原因，标准错误上不再输出。对于用法错误，只要选项中写了 `--json` 就输出这一行，即使命令在读到它之前就已在某个词上结束；参数不是合法 UTF-8 时同样如此 |

### 错误涉及的内容

诊断与失败中的 `message` 是写给人和 agent 看的英文句子。构成这个句子的内容另外放在 `about` 中，供两类宿主使用：以其他语言报告错误的宿主，以及不能显示运行时数据的宿主。

| 字段 | 含义 |
|---|---|
| `why` | 用于 `bad_arguments`，说明哪里不符合要求，宿主据此选择句子：`missing` 表示缺少必需的形参或字段；`unknown` 表示没有这个名称；`twice` 表示重复给出；`kind` 表示类型不符；`one_of` 表示不在 Schema 列出的值之中；`range` 表示值越界；`count` 表示元素个数越界 |
| `name` | 错误涉及的名称，与文件或 Schema 中的写法一致：形参、字段、事实、动作、函数、事件，或挂载点的某项上限；同时缺少多个时给出第一个 |
| `in` | 该名称所属的对象，例如形参所属的动作或函数 |
| `path` | 不符合要求的值位于更深处时，从该名称到这个值的路径：由各级字段名组成的列表，列表元素记为 `[]` |
| `takes` | 该处接受的类型，用 `kind(x)` 返回的名称列出 |
| `given` | 实际给出的值可能具有的类型，同样以列表给出；运行时只有一个 |
| `one_of` | Schema 列出的可选值 |
| `lacks` | `match` 中没有对应分支的值，按分支的写法列出 |
| `least`、`most` | 该处生效的下限与上限，有哪个写哪个；`given` 为 `duration` 时以秒计 |

例如 Schema 规定 `width` 在 0.3 到 1 之间，那么 `column(width=5)` 的 `about` 是 `{"why": "range", "name": "width", "in": "column", "given": ["int"], "least": 0.3, "most": 1}`。

| 错误码 | 包含的字段（已知才写） |
|---|---|
| `bad_arguments` | `why`、`name`、`in`、`path`；`why` 为 `kind` 时另有 `takes` 与 `given`，为 `one_of` 时另有 `one_of`，为 `range` 时另有 `given`、`least` 与 `most`，为 `count` 时另有 `least` 与 `most` |
| `bad_input`，由 `record` 声明读取失败时 | 与 `bad_arguments` 相同 |
| `bad_kind`、`wrong_kind` | 仅由一个值决定时有 `takes` 与 `given`；该值是传给函数的，另有 `name` 与 `in` |
| `not_there` | `name`，仅当字段名写在源码中 |
| `no_fact`、`no_action`、`no_function`、`no_event`、`not_here`、`event_field`、`no_field` | `name`，源码写明所属对象时另有 `in` |
| `limit` | `name`（与挂载点中该上限的名称一致）与 `most` |
| `missing_case` | `lacks`，仅在取值已知时有 |

- **这些字段只来自源码与 Schema，绝不来自运行时数据。** 传入的文本、越界的数值、只有数据中才有的字段名，都不会出现在任何字段里，尽管 `message` 可能会引用它们的开头。因此，即使数据可能是用户复制的内容，宿主也可以显示这些字段并写入日志。
- **失败由谁给出**记录在与错误码并列的 `by` 中：`language` 表示语言规定该步骤失败；`host` 表示宿主对事实或动作的答复；`script` 表示 `fail`，包括 `fail failed`。`by` 为 `script` 时，错误码、消息与结果都可能由数据计算得出，并且没有 `about`。
- **凡是有这些字段的错误，`message` 都由它们写成**，两者因此不会互相矛盾。
- 没有这些字段的错误只有错误码与位置，所有语法错误都是如此。以后的版本可能为某个错误码增加字段，已有字段的含义不变。
- `else` 中的 `failed` 记录不含 `about` 与 `by`：它们是给宿主用的。

## 退出状态码

| 退出码 | 含义 |
|---|---|
| `0` | 成功（静态检查无错误、格式已规范、脚本或空跑正常完成）。 |
| `1` | 检查或运行期失败（`check` 发现错误、`fmt --check` 发现格式差异、`try` 规则未触发或脚本抛出未捕获 `fail`），或 `effects --since` 发现差异。 |
| `2` | 命令行参数错误或运行前装载失败——未对外部环境执行任何操作。 |
| `1..255` | `cotl run` 中外部子进程失败且未被 `else` 捕获时透传该子进程退出码。 |
| `128 + N` | 被 Unix 信号 `N` 终止。 |
