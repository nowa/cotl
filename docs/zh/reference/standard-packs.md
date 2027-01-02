---
title: "标准能力包"
weight: 100
group: tool
description: "`clock`、`env`、`file`、`files`、`proc`、`out` 与 `script`：每个事实和动作的行为与失败方式。"
---

## 标准能力包

| 能力包 | 条目名 | 类别 | 功能与返回值 |
|---|---|---|---|
| `clock` | `clock.now` | 事实 | 返回当前系统时刻（`time`）。 |
| | `clock.at` | 事件（静态筛选参数为 `"08:30"` 形式的每日时间文本） | 每天到达指定本地时刻时触发，负载含字段 `time`。 |
| | `clock.tick` | 事件（静态筛选参数为时长 `duration`） | 每隔指定时长周期性触发一次，负载含字段 `time`。 |
| `env` | `env(name)` | 事实（带 `reads` 副作用标签） | 读取宿主进程的指定环境变量值，未设置时返回 `none`。 |
| | `env.names` | 事实（带 `reads` 副作用标签） | 返回宿主进程的全部环境变量名，顺序与 `sort` 的结果相同，不含变量的值。 |
| `file` | `file.exists(path)` | 事实（带 `reads` 副作用标签） | 返回指定路径的文件或目录是否存在（`bool`）。 |
| | `file.read(path, invalid?)` | 事实（带 `reads` 副作用标签） | 读取文本文件的完整内容（受单字符串最大长度上限约束）。 |
| | `file.list(path)` | 事实（带 `reads` 副作用标签） | 返回指定目录下直接子项的名称列表，顺序与 `sort` 的结果相同。 |

- 每个标准能力包均由各宿主自主决定是否挂载。宿主还可对 `file` 限定允许访问的根目录范围，或对 `env` 限定允许读取的变量名白名单；越界访问在运行时以 `refused` 失败。此时 `env.names` 只给出白名单内的变量名。
- `env.names` 不列出非 UTF-8 的变量名。变量的值仍须按名称读取，例如 `env("HOME")`，因此 `cotl effects` 照样能列出文件读取了哪些变量。
- `file.read` 在目标文件不存在时报 `not_there`，文件内容非合法 UTF-8 时报 `bad_input`，文件大小超出单字符串上限时报 `limit`；`file.list` 在目标目录不存在时报 `not_there`；操作系统权限拒绝读取时统一报 `refused`。
- 指定 `invalid="replace"` 时，`file.read` 用 U+FFFD 代替不合法的字节：一个开了头却不完整的字符换成一个，其余每个坏字节各换成一个。文本长度上限按替换后的文本计算。`invalid="fail"` 与省略它相同。
- 宿主停机未运行期间错过的 `clock` 定时点，在宿主重启后不做补触发。
- 第 0 版标准库**不包含**任何启动外部进程、写入文件或访问网络的标准能力包；需要此类能力的宿主应自行定义专属动作（例如 `cotl run` 提供的下列能力包）。

## proc 能力包

| 名称 | 类别 | 返回值 |
|---|---|---|
| `proc.run` | 动作；主参数为 `command` | `{exit_status}`；使用 `"keep"` 时另有 `output`、`errors` 或两者 |
| `proc.read` | 动作；主参数为 `command` | 子进程写入标准输出的文本内容 |
| `proc.bytes` | 动作；主参数为 `command` | 子进程写入标准输出的字节，原样返回 |
| `proc.start` | 动作；主参数为 `command` | 后台子进程句柄：包含 `pid` 字段的记录 |
| `proc.write` | 动作；主参数为 `program` | 无返回值。向后台子进程的标准输入写入文本或字节 |
| `proc.wait` | 动作；主参数为 `program` | 后台子进程退出后的 `{exit_status}`；指定 `output="keep"` 时还有 `output` |
| `proc.stop` | 动作；主参数为 `program` | `{exit_status}`；若由信号终止则返回 `{signal}`；指定 `output="keep"` 时还有 `output` |
| `proc.stop_pid` | 动作；主参数为 `pid`，整数 | `{}` |
| `proc.wait_pid` | 动作；主参数为 `pid`，整数 | `{}` |
| `proc.which(name)` | 事实 | 执行同名命令时将会启动的可执行文件路径；未找到时为 `none` |
| `proc.lines(program, idle?, raw?)` | 事实（流） | 后台子进程写入标准输出的文本行流，随写随读、逐行产出，不含行尾；指定 `raw=true` 时带行尾；指定 `idle` 时还会产出 `none` |

前四个动作的副作用标记（effect）为 `starts`，`proc.write` 为 `feeds`，`proc.stop` 与 `proc.stop_pid` 为 `signals`，`proc.which` 与 `proc.lines` 为 `reads`。指定文件的参数另有自己的标记：`from` 为 `reads`，`to` 与 `errors_to` 为 `writes`。

| 参数 | 适用接口 | 类型 | 含义 |
|---|---|---|---|
| `command` | `run`、`read`、`bytes`、`start` | 非空字符串列表 | 目标程序及其参数列表。程序名不含 `/` 时，在传给该子进程的 `PATH` 环境变量中查找；程序名含 `/` 但不以 `/` 开头（相对路径）时，以该子进程的启动目录为基准解析（与 shell 执行 `cd` 后再运行 `./build.sh` 的行为一致，宿主会在启动前将其补全为完整路径）。由操作系统内核直接装载执行的二进制程序，其 `argv[0]` 仍保持调用处书写的原样；而通过首行 shebang（如 `#!/bin/sh`）启动的解释型脚本，则会收到补全后的完整路径，与从 `PATH` 中查找到时一致。 |
| `folder` | `run`、`read`、`bytes`、`start` | 字符串 | 子进程的工作目录；省略时默认为 `script.cwd`。 |
| `env` | `run`、`read`、`bytes`、`start` | 记录（`record`） | 在继承脚本当前环境变量基础上叠加或覆盖的变量；将某键的值设为 `none` 可从子进程环境中移除该变量。 |
| `inherit_env` | `run`、`read`、`bytes`、`start` | 布尔值 | 设为 `false` 时，子进程只得到 `env` 中列出的变量。省略时为 `true`。 |
| `mask` | `run`、`read`、`bytes`、`start` | 字符串 | 当前步骤新建文件时的权限掩码（umask），写为不超过 `"777"` 的八进制数字字符串（如 `"077"`），表示新建文件需屏蔽掉的权限位——同时作用于重定向参数 `to` 与 `errors_to` 创建的文件，以及该步骤子进程（及其派生进程）自行创建的文件。若 `to` 或 `errors_to` 指向的文件原本已存在，则保留原有权限。省略时沿用脚本自身的掩码。 |
| `input` | `run`、`read`、`bytes`、`start` | 字符串，或原样写入的字节 | 传给子进程标准输入的内容。省略时：`run` 默认继承脚本自身的标准输入，其余动作默认不提供标准输入；但若脚本源码中任意位置引用了 `script.input`、`script.bytes` 或 `script.lines`，则 `run` 也默认不提供标准输入；脚本本身[从标准输入读取](run.md#不经文件运行脚本)时同样如此。 |
| `from` | `run`、`read`、`bytes`、`start` | 字符串 | 用作标准输入的文件（替代 `input`）。文件不存在时，步骤在启动任何程序之前以 `no_file` 失败。 |
| `input_open` | `start` | 布尔值 | 设为 `true` 时标准输入保持打开，由脚本通过 `proc.write` 写入（替代 `input` 与 `from`）。 |
| `pipe` | `run`、`read`、`bytes`、`start` | 命令列表 | 串联在后的管道程序列表：每个程序依次读取前一个程序的标准输出。当前步骤最终显示、捕获或重定向写入文件的输出均取自管道最后一个程序。 |
| `ok` | `run`、`read`、`bytes`、`wait` | 整数列表 | 视为正常结束、不触发失败的退出状态码列表；省略时默认为 `[0]`。 |
| `within` | `run`、`read`、`bytes`、`write`、`wait`、`stop`、`stop_pid`、`wait_pid` | 时长（`duration`） | 当前步骤的最长等待时间，详见下文说明。 |
| `output` | `run`、`start`、`wait`、`stop` | `"show"` 或 `"drop"`（`run` 还支持 `"keep"`，`start` 还支持 `"read"`）；`wait` 与 `stop` 只支持 `"keep"` | 标准输出的去向：直接输出到脚本标准输出（`"show"`）、丢弃（`"drop"`）、放进步骤的返回值（`"keep"`），或交由宿主管道缓存供 `proc.lines` 按行读取（`"read"`）。省略时默认为 `"show"`。用于 `wait` 与 `stop` 时的含义见下文。 |
| `to` | `run`、`start` | 字符串 | 将标准输出重定向到指定文件（替代 `output`）。默认覆盖新建文件；指定 `append=true` 时改为追加写入。 |
| `errors_to` | `run`、`read`、`bytes`、`start` | 字符串 | 将标准错误重定向到指定文件（替代 `errors`），新建与追加的规则与 `to` 相同。 |
| `append` | `run`、`read`、`bytes`、`start` | 布尔值 | 设为 `true` 时，向 `to` 与 `errors_to` 指定的文件追加写入，而不是覆盖新建。 |
| `errors` | `run`、`read`、`bytes`、`start` | `"show"`、`"drop"`、`"output"` 或 `"pipe"`（`run`、`read` 与 `bytes` 还支持 `"keep"`） | 标准错误的去向。`"output"` 将标准错误按写入先后合并到标准输出流；`"keep"` 不显示标准错误，而是交给脚本，详见下文；`"pipe"` 仅用于带 `pipe` 的步骤，将最后一个程序之前各程序的标准错误一并送入下一个程序的标准输入。省略时默认为 `"show"`。 |
| `invalid` | `run`、`read`、`start` | `"fail"` 或 `"replace"` | 输出中含有不是 UTF-8 的字节时如何处理，默认为 `"fail"`。`run` 只有在指定 `output="keep"` 时、`start` 只有在指定 `output="read"` 时才接受该参数。 |
| `raw` | `run`、`read`、`wait`、`stop` | 布尔值 | 设为 `true` 时，步骤返回的文本均保持子进程写出的原样，保留末尾换行符。`run`、`wait` 与 `stop` 只有在使用 `"keep"` 时才接受该参数。 |
| `stay` | `start` | 布尔值 | 设为 `true` 时，后台子进程在整次脚本运行结束后继续保留，不被自动终止。 |
| `program` | `write`、`wait`、`stop` | 后台子进程句柄 | 本次运行中由 `proc.start` 返回的进程记录；传入其他普通记录会触发 `bad_arguments` 错误。 |
| `pid` | `stop_pid`、`wait_pid` | 整数 | 进程号，取值从 2 到 2,147,483,647。 |
| `text` | `write` | 字符串 | 要写入的内容，原样写入，不会自动补换行符。 |
| `close` | `write` | 布尔值 | 设为 `true` 时，写完文本后关闭标准输入，子进程随即读到输入末尾。 |
| `signal` | `stop`、`stop_pid` | 字符串 | 首轮发送的信号名称（如 `"INT"`）；省略时默认为 `"TERM"`。 |

- **`proc.run`**：当子进程退出状态码不在 `ok` 列表中时，以错误码 `exit` 失败，失败对象的 `result` 为 `{exit_status}`。
- **`proc.read`**：退出码不在 `ok` 中时同样以 `exit` 失败，且 `result` 中还会附带 `output` 字段保存已捕获的输出文本。子进程输出必须是合法 UTF-8 文本，否则步骤以 `not_text` 失败；若输出体积超出单字符串上限，宿主将终止该子进程并以 `limit` 失败。
- **`proc.bytes`**：参数与 `proc.read` 相同，但没有 `raw` 与 `invalid`：输出不去掉末尾换行，也不要求是文本。失败时 `result` 中的 `output` 是已读到的字节；`errors="keep"` 保留的标准错误仍是文本。
- **保留输出**：指定 `output="keep"` 时，`proc.run` 的返回值中除 `exit_status` 外还有 `output`，即标准输出的文本；指定 `errors="keep"` 时还有 `errors`，即标准错误的文本。没有要求保留的字段不会出现在返回值中。两段文本都与 `proc.read` 一样去掉末尾换行符，除非指定 `raw=true`。`output` 必须是合法 UTF-8 文本，否则步骤以 `not_text` 失败，除非指定了 `invalid="replace"`；`errors` 中不合法的字节按 `invalid="replace"` 的规则换成 U+FFFD，因为这段文本是给人看的，程序正常完成工作后，不应因此让步骤失败。任一文本超出单字符串上限时，宿主会终止该程序，步骤以 `limit` 失败。步骤失败时，已经保留的内容以同样的字段名放进失败对象的 `result`，以 `signal` 或 `late` 失败时也是如此。与 `errors="output"` 同时使用时，`output` 包含两者的内容。
- **不是 UTF-8 的字节。** 指定 `invalid="replace"` 时，不合法的字节以 U+FFFD 代替，步骤或事实不再因此失败：一个开了头却不完整的字符换成一个，其余每个坏字节各换成一个。因此字节 `61 ff ff 62` 得到 `a`、两个 U+FFFD 和 `b`，`61 e4 b8 62` 得到 `a`、一个 U+FFFD 和 `b`。结果与字节分几段到达无关。可以使用它的有 `proc.read`、指定了 `output="keep"` 的 `proc.run`、指定了 `output="read"` 的 `proc.start`、`file.read` 与 `file.lines`。文本长度上限按替换后的文本计算。省略它，或写 `invalid="fail"` 时，按各处所述失败。`script.input` 与 `script.lines` 没有这个参数，仍按原样失败。
- **`proc.read` 使用 `errors="keep"`**：与 `proc.run` 一致，不显示标准错误。步骤失败时，标准错误的文本以 `errors` 字段放进失败对象的 `result`，与 `output` 并列；步骤成功时只返回标准输出的文本，标准错误的内容不再保留。成功时也需要这部分内容的脚本，应改用 `proc.run` 并同时保留两者。
- **`proc.start` 不支持保留**：后台子进程的标准错误若无人读取，管道写满后程序就会停住。可改用 `errors_to`，或 `output="read" errors="output"`。
- **同一去向只能指定一种方式**：`input`、`from` 与 `input_open=true` 三者只能选一；`output` 与 `to`、`errors` 与 `errors_to` 也各只能选一，否则步骤以 `bad_arguments` 失败。`to` 与 `errors_to` 指向同一个文件时（无论路径写法是否相同）同样以 `bad_arguments` 失败，因为两者会互相覆盖。要把两者按写入顺序放进同一个文件，应写 `to=PATH errors="output"`。
- **`from`** 把文件本身交给子进程，因此不受文件大小限制，内容也不必是文本。若它是命名管道，步骤会等到有程序打开它写入为止，这段时间计入 `within`。
- **使用 `inherit_env=false` 时**，不含 `/` 的程序名仍按原规则在子进程得到的 `PATH` 中查找。`env` 中没有 `PATH` 时，只在系统默认的 `/bin` 与 `/usr/bin` 中查找，与 `env -i` 一致，不会改用脚本自身的 `PATH`。需要沿用时写 `env={PATH: env("PATH")}`。
- **使用 `pipe` 管道时**：`input`、`from` 以及 `proc.write` 写入的内容作用于管道首个程序，`folder`、`env`、`inherit_env`、`mask`、`errors` 与 `errors_to` 则作用于管道中的每一个程序；`errors="keep"` 按写入顺序保留所有程序的标准错误。指定 `errors="output"` 时，管道内任一程序写入标准错误的内容都会汇入当前步骤的最终输出目标；指定 `errors="pipe"` 时，除最后一个程序外，前面每个程序的标准错误都会按写入顺序与其标准输出合并后送入下一个程序（等价于 shell 中的 `a 2>&1 | b`），而最后一个程序的标准错误仍照常显示。在未指定 `pipe` 的步骤上写 `errors="pipe"` 会以 `bad_arguments` 失败。`within` 对整条管道的总耗时统一计时。只要管道中任意一个程序的退出状态码不在 `ok` 内，整个步骤即告失败，且 `exit_status` 取最后一个失败程序的退出码；但排在末尾之前的上游程序若因收到 `PIPE` 信号而退出，则不视为失败（说明下游程序已读够所需数据提前关闭了读端，例如 `head` 读满指定行数后退出）。
- **`within` 超时语义**：`run` 或 `read` 超时后会终止其程序及这些程序启动的[全部子孙进程](run.md#运行过程与终止清理)，并以 `late` 失败；`wait` 超时后仅当前等待步骤以 `late` 失败，后台子进程本身继续运行。`proc.stop` 会先向目标进程组发送指定信号，等待进程组内所有程序及残留子进程退出，最长等待 `within`（省略时默认 `5 s`），超时后向整个进程组补发 `KILL`。
- **`proc.stop` 的幂等与权限拒绝**：对已经退出的后台子进程调用 `proc.stop` 会直接返回其退出信息而不会报错。若操作系统拒绝宿主发送信号，则以 `refused` 失败且目标进程继续运行，具体规则见前文[运行过程与终止清理](run.md#运行过程与终止清理)中关于“宿主无权发信号终止的程序”的说明。
- **`proc.stop_pid` 按进程号停止程序**，用于不是由本次运行启动的程序，例如把进程号写进文件的服务。它只停这一个进程，不涉及其进程组，也不涉及它启动的程序。`signal`、`within` 与补发 `KILL` 的规则与 `proc.stop` 相同；系统拒绝发送信号时以 `refused` 失败。步骤开始时，宿主先确定该进程的身份，此后只向同一个进程发送信号，因此进程号在等待期间被重用也不会误停；在步骤开始之前发生的重用无法察觉。进程不存在，或已经结束而尚未被其父进程回收时，步骤立即完成。返回值是空记录，因为结束状态只有父进程能得到。小于 2 的整数、大于 2,147,483,647 的整数，以及宿主自身的进程号，以 `bad_arguments` 失败。它可以用在 `defer` 中，副作用标记为 `signals`。
- **`proc.wait_pid` 按进程号等待程序结束**，用于不是由本次运行启动的程序。它不发送信号，那个进程是否受影响只取决于它自己。省略 `within` 时一直等待；超过 `within` 时以 `late` 失败，进程继续运行，所以 `within=0s` 用来询问它是否仍在运行。进程的认定、立即完成的情形、空记录的返回值与以 `bad_arguments` 失败的进程号，都与 `proc.stop_pid` 相同：步骤开始时确定是哪一个进程，等待期间进程号被重用也不会改等另一个。系统不允许查看该进程时以 `io` 失败。它可以用在 `defer` 中，没有副作用标记。
- **`proc.lines` 流式读取**：仅适用于启动时指定了 `output="read"` 的后台子进程，对其他进程句柄调用会以 `not_there` 失败。用 `for` 遍历时，子进程每写出一行即实时取走一行，直至子进程关闭标准输出时循环自然结束；若后续再开启第二个 `for` 循环，会从前一次尚未消费的剩余行继续往下读。若配合 `errors="output"`，则按写入顺序一并产出标准输出与标准错误的行；若配合 `pipe`，则产出管道最后一个程序的行。一旦遇到非 UTF-8 字节序列，`for` 循环以 `bad_input` 失败；单行长度超出字符串上限则以 `limit` 失败。子进程的退出状态码仍需通过 `proc.wait` 获取；提前跳出 `for` 循环不会杀死后台子进程，它会继续运行直至显式调用 `proc.stop` 或整次脚本结束。指定 `idle=1s` 时，`for` 每等待满这段时间而没有收到完整的一行，就产出一个 `none`。计时从 `for` 开始等待时算起，循环体执行的时间不计入，已经到达的行优先产出。只到达一部分的行会留在缓冲区中，等该行完整或子进程关闭标准输出后再产出。`idle` 为零或负数时以 `bad_arguments` 失败。`take` 把 `none` 计为一个元素，而 `where line != none` 会滤掉它，因此应在循环体内判断 `none`。但需注意：在没有 `for` 循环读取期间，子进程继续写出的数据会积压在内核管道缓冲区中等待下一次读取，一旦内核缓冲区写满，子进程便会阻塞在写系统调用上——因此，若某个后台程序只需在启动初期读取前几行输出、随后还要持续大量打印并保持运行，应改用 `to` 将其输出重定向到文件。`proc.wait` 不会取走任何行：等待期间，宿主会继续读取子进程写出的内容，避免子进程因为没有读取方而阻塞，并把读到的内容留给 `for`，正在遍历的循环可以接着取，之后才开始的循环也可以取到。第一次 `proc.wait` 之后，只要没有 `for` 正在遍历，宿主也会这样读取。宿主只保留完整的行，总量以字符串上限为限，其后的内容丢弃。`proc.wait` 不会因此失败：`for` 先产出已保留的行，只有继续读到已丢弃的内容时才以 `limit` 失败。`proc.stop` 会丢弃尚未读取的内容，除非指定 `output="keep"`；之后的 `for` 不再产出任何行。
- **带行尾的行：** 指定 `raw=true` 时，`proc.lines`、`file.lines` 与 `script.lines` 产出的每一行都带着自己原来的行尾，即 `\n` 或 `\r\n`；如果内容不以行尾结束，最后一行就没有行尾。因此，把所有行依次连接起来就是原文。字符串上限按带行尾的整行计算。
- **程序结束时余下的输出：** 指定 `output="keep"` 时，`proc.stop` 与 `proc.wait` 的返回值中还有 `output`，即程序写入标准输出而尚未被 `for` 取走的全部文本，没有则为空字符串；此后的 `for` 不再产出任何行。与 `proc.run` 一样，末尾的换行符会去掉，除非指定 `raw=true`。
  - 该参数只用于以 `output="read"` 启动的程序，否则以 `bad_arguments` 失败。
  - 不是合法 UTF-8 的文本以 `not_text` 失败，除非启动时指定了 `invalid="replace"`。
  - 文本超出字符串上限，或此前已有内容因超出上限而丢弃时，以 `limit` 失败，绝不返回其中一部分。
  - 因这两种原因失败时，程序都已经结束，失败对象的 `result` 说明它如何结束。`proc.wait` 以 `exit` 或 `signal` 失败时，`result` 中也有 `output`；以 `late` 失败时程序仍在运行，不取走任何内容。
  - `defer` 中不能遍历流，但可以这样取得程序收到信号后写出的内容。
- **`proc.write` 写入标准输入**：把 `text` 写入以 `input_open=true` 启动的后台子进程的标准输入。系统收下全部文本后步骤即完成，这并不表示子进程已经读取。系统缓冲区写满后，步骤会等待子进程读取；超过 `within` 则以 `late` 失败，此时可能已写入部分文本。子进程已经退出或已关闭标准输入时，步骤以 `io` 失败，可以用 `else` 处理，不会像脚本自身的输出无人读取时那样结束整次运行。`proc.write p close=true` 只关闭标准输入，不写入内容。既没有 `text` 也没有 `close=true`，或目标进程的标准输入没有打开、已经关闭时，均以 `bad_arguments` 失败。
- **未关闭的标准输入**：`proc.wait` 与 `proc.stop` 会先关闭仍处于打开状态的标准输入。脚本在等待期间不会再写入，而 `sort` 这类程序要读到输入末尾才会结束。即使 `proc.wait` 以 `late` 失败，标准输入也保持关闭。如果只想看看程序有没有新输出、之后还要继续写入，应改用带 `idle` 的 `proc.lines`。整次运行结束时，所有仍打开的标准输入都会关闭。
- **被信号杀死的子进程**：使所在步骤以 `signal` 错误码失败，`result` 为 `{signal}`（记录信号名称）。
- **找不到可执行文件或无法启动**：使所在步骤以 `no_program` 错误码失败。若因目标程序不存在而失败，失败对象的 `result` 为 `{exit_status: 127}`（与 shell 找不到命令时的标准退出码一致），因此未捕获该错误的脚本将以状态码 `127` 退出；因其他原因（如指定的启动目录 `folder` 不存在）导致启动失败时，不附带 `result`，未捕获时脚本以状态码 `1` 退出。

## files 能力包

| 名称 | 类别 | 返回值与行为 |
|---|---|---|
| `file.is_dir(path)` | 事实 | 目标路径是否为已存在的目录。 |
| `file.stat(path, follow?)` | 事实 | 返回 `{kind, size, modified, mode}`；路径不存在时返回 `none`。其中 `kind` 为 `"file"`、`"dir"` 或 `"link"`，`modified` 为时间戳，`mode` 为 `"644"` 形式的八进制权限字符串。路径是符号链接时，返回链接自身的信息；指定 `follow=true` 时，返回链接最终指向的目标的信息，目标不存在则返回 `none`。 |
| `file.glob(pattern)` | 事实 | 按字典序返回所有匹配的路径列表。`*` 与 `?` 仅在单个路径段内匹配，`**` 可跨多级目录匹配；以 `.` 开头的隐藏文件或目录仅在模式对应段同样显式以 `.` 开头时才会匹配。`**` 不会跟随符号链接，也不会进入以 `.` 开头的隐藏目录；写在模式末尾的 `**` 等价于 `**/*`，匹配其下所有非隐藏条目。 |
| `file.lines(path, invalid?, raw?)` | 事实（流） | 逐行流式读取文件内容，不含行尾；指定 `raw=true` 时带行尾。失败错误码与 `file.read` 一致，区别仅在于单字符串长度上限按单行独立计算，而非限制整个文件大小。 |
| `file.bytes(path, from?, count?)` | 事实 | 文件的字节。`from` 是起始位置，规则与 `slice` 相同：负数从末尾倒数，超出文件的位置取文件的端点，因此 `from` 在文件末尾之后时得到 `x""`。`count` 是最多读取的字节数，文件不够长时得到剩余部分；负数以 `bad_arguments` 失败。上限只计实际读取的字节数，因此可以从很大的文件里读取一小段。`from` 只能用于普通文件，否则以 `bad_input` 失败。其余失败与 `file.read` 相同。 |
| `file.sha256(path, from?, count?)` | 事实 | 计算文件原始字节的 SHA-256 摘要，返回 64 位小写十六进制字符串。`from` 与 `count` 指定其中一段，规则与 `file.bytes` 相同，`count` 可以超过单个值的上限。文件不存在时以 `not_there` 失败；`from`、`count` 有误时的失败与 `file.bytes` 相同。 |
| `file.hmac_sha256(path, key, from?, count?)` | 事实 | 计算文件内容的 HMAC-SHA-256，返回 32 个字节，与 `hash.hmac_sha256(file.bytes(path), key)` 的结果相同，但文件可以是任意大小。`key` 是字节序列。`from`、`count` 与失败情形同 `file.sha256`；失败信息中不会出现 `key`。 |
| `file.write` | 动作；主参数为 `path`，另有 `text`、`append`、`mode` | 无返回值，将文本写入目标文件。`text` 也接受字节，原样写入。未指定 `append` 时，先写入同目录下的临时文件再原子重命名替换目标路径，确保任何并发读取方都不会读到写了一半的残缺文件。指定 `mode` 时，文件最终拥有该权限位，且在写入任何正文之前权限就已收紧到位：新建文件会先以仅当前用户可访问的最小权限创建，设置好目标 `mode` 后再写入内容。未指定 `mode` 时，覆盖已有文件保留原权限，新建文件遵循系统默认权限。若 `path` 是符号链接，则写入其指向的真实目标文件。 |
| `file.copy`、`file.move` | 动作；主参数为 `from`，另有 `to` | 无返回值。`to` 必须是复制或移动后的完整目标路径本身，绝不会把已存在的目录自动当作存放容器拼接文件名。当源与目标均为普通文件时，直接替换 `to` 处的已有文件；其他任何 `to` 已存在的情形均以 `io` 失败。复制目录时会递归复制其全部内容，其中的符号链接仍复制为符号链接。`from` 本身是符号链接时，`file.copy` 跟随链接，复制它指向的文件或目录；`file.move` 移动的则是链接本身。文件不能复制或移动到它自身（同一路径，或同一文件的另一个硬链接），目录不能复制到它自身内部的路径：这些情形均以 `io` 失败，且不改动任何文件。 |
| `file.remove` | 动作；主参数为 `path`，另有 `recursive` | 无返回值。目标路径原本不存在时不视为失败；删除非空目录必须显式指定 `recursive=true`。 |
| `file.mkdir` | 动作；主参数为 `path`，另有 `mode` | 无返回值。自动递归创建缺失的上级目录，目录已存在时不视为失败。指定 `mode`（如 `"700"`）时，本次新建的目标目录具有该权限，且创建瞬间即不超过该权限；本次一并新建的上级目录同样不超过该 `mode` 的开放程度，同时确保当前用户本人拥有写入和进入权限。对于原本就已存在的目录，无论是否传入 `mode` 均保留原有权限不变（因为已有目录中可能存放着非本步骤管理的其他文件，不同于 `file.write` 整文件重建的场景）。未指定 `mode` 时，新建目录遵循系统默认权限。 |
| `file.temp` | 动作；参数为 `dir`、`prefix`、`under`、`keep` | 返回新建临时文件（或当 `dir=true` 时为新建临时目录）的路径。名称以 `prefix` 开头，创建在 `under` 指定的目录下（省略时位于操作系统的标准临时目录中）。除非指定 `keep=true`，否则运行结束时自动删除。 |

`file.sha256` 与 `file.hmac_sha256` 都分段读取，不把内容留在内存里，段与段之间可以响应信号。签名常常附在所签内容的末尾，用 `count` 把它排除在外：

```cotl
action main(path: text, key_file: text) {
  let size = file.stat(path).size
  if size < 32 { fail "the signature does not fit" }
  let signed = file.hmac_sha256(path, key=file.bytes(key_file), count=size - 32)
  if not hash.same(signed, file.bytes(path, from=-32)) { fail "the signature does not fit" }
}
```

上述各事实的副作用标记均为 `reads`，`file.remove` 为 `removes`，其余文件修改动作均为 `writes`。

## out 与 script 能力包

| 名称 | 类别 | 返回值与行为 |
|---|---|---|
| `out.print` | 动作；主参数为 `text`，另有 `end` | 无返回值。向标准输出写出文本内容，随后写出结尾字符串 `end`（省略时默认为单个换行符）。 |
| `out.error` | 动作；参数同上 | 无返回值。行为同上，目标流改为标准错误。 |
| `out.write` | 动作；主参数为 `data`，只接受字节 | 无返回值。把字节原样写到标准输出，不加换行。 |
| `script.fail` | 动作；主参数为 `message`，另有 `status` | 无返回值：该动作必定触发失败，其能力包元数据声明 `gives: false`。失败错误码固定为 `failed`，附带传入的错误消息（省略时为空字符串），且 `result` 为 `{exit_status}`——取值即 `status`（`1`–`255` 的整数，省略时默认为 `1`）。该失败标记为不可重试（final），因此外层 `retry` 不会重复执行它；若无 `else` 分支接住该失败，脚本即以该状态码退出。传入范围外的 `status` 会触发 `bad_arguments`。 |
| `script.path`、`script.dir` | 事实 | 当前入口脚本文件的路径，以及它所在的目录路径。[不经文件运行的脚本](run.md#不经文件运行脚本)以启动时的目录为所在目录，它没有路径，`script.path` 以 `not_there` 失败。 |
| `script.here` | 事实 | 写着这个名称的文件所在的目录，即该文件中 `use` 的相对路径开始的地方。在脚本自身的文件里与 `script.dir` 相同，在用 `use` 引入的文件里是那个文件所在的目录。引入的文件据此读取自己旁边的文件：`file.read(path.join(script.here, "table.txt"))`。 |
| `script.tool` | 事实 | 运行该脚本的程序（即 `cotl`）的路径，取运行开始时的值。`[script.tool, "run", PATH]` 可用同一个 `cotl` 启动另一个脚本，不受 `PATH` 环境变量影响。 |
| `script.cwd` | 事实 | 启动脚本时所在的初始工作目录。 |
| `script.os`、`script.arch` | 事实 | 操作系统名称（`"linux"` 或 `"macos"`）与 CPU 架构（`"x86_64"` 或 `"aarch64"`）。 |
| `script.terminal` | 事实 | 当前脚本的标准输出是否连接在交互式终端上。 |
| `script.input` | 事实 | 读取直至末尾的完整标准输入文本。宿主在首次求值时一次性读入并缓存，后续再次访问始终返回同一份字符串（但在此之前已被 `script.lines` 消费掉的行不包含在内）。只要脚本源码中出现了 `script.input`、`script.bytes` 或 `script.lines`，无论实际求值先后，凡是没有用 `input`、`from` 或 `input_open=true` 指定输入的子进程，一律不继承标准输入。 |
| `script.bytes` | 事实 | 整个标准输入的字节。与 `script.input` 读取同一份输入，两者都可以使用；`script.input` 因输入不是 UTF-8 而失败后，仍可以用它取得字节。此前由 `script.lines` 取走的内容不包含在内。 |
| `script.lines(idle?, raw?)` | 事实（流） | 标准输入中尚未读取的行，随到随读、逐行产出，不含行尾；`idle` 与 `raw` 的含义与 `proc.lines` 相同。一旦读取过 `script.input` 或 `script.bytes`，该流将不再产出任何行。 |

- `out.print` 与 `out.error` 可直接接收任意可放入插值字符串中的值类型，并按相同的格式化规则输出。字节不在其中，要用 `out.write` 写出。
- `out.print`、`out.error` 与 `out.write` 的副作用标记为 `prints`，`script.input`、`script.bytes` 与 `script.lines` 为 `reads`，`script.fail` 无外部副作用标记。
- 当本宿主的事实在读取时发生异常，按与 `file.read` 相同的[求值错误码](values.md)机制失败：标准输入包含非法 UTF-8 字节时，`script.input` 以 `bad_input` 失败；总体积超出单字符串上限时以 `limit` 失败。`script.lines` 在读到非法 UTF-8 行或超长单行时按同样规则失败。

## ask 能力包

| 名称 | 类别 | 返回值 |
|---|---|---|
| `ask.confirm` | 动作；主参数为 `title` | 无。用户答“否”时以 `cancelled` 失败 |
| `ask.text` | 动作；主参数为 `title`，可选参数 `initial`、`lines` | 用户输入的文本：默认一行，`lines=true` 时可以有多行 |

```cotl
action clean(folder, yes: bool = false) {
  if not yes { ask.confirm f"Delete everything in {folder}?" }
  file.remove folder recursive=true
}
```

- **在终端上提问。** 宿主把问题写到运行脚本的终端，也从那里读取回答，既不占用标准输入，也不写标准输出。因此，脚本的输入或输出接在管道上时照样可以提问。
- **没有终端时以 `not_there` 失败，** 绝不视为同意，例如在定时任务、CI 或不提供终端的 agent 命令工具中。agent 的命令工具若提供了终端，问题会一直等到有人回答或脚本被终止。需要无人值守的脚本，应像上例一样自己声明参数。宿主没有对所有问题一律回答“是”的选项：那会让脚本中的每一处确认都失去作用。
- **`ask.confirm`** 显示 `TITLE [y/N] `。`y` 和 `yes` 为“是”，`n`、`no` 和空行为“否”，不区分大小写；其他回答会再问一次。
- **`ask.text`** 显示 `TITLE: `，有 `initial` 时显示 `TITLE [INITIAL]: `，此时空行表示采用 `initial`；没有 `initial` 时，空行返回空字符串。返回的文本不含行尾。用户输入的内容会显示在屏幕上，因此不要用它询问密码。宿主不改动终端的任何设置；如果某个被强行终止的程序使终端停留在按 Enter 无法结束一行的状态，用 `stty sane` 恢复即可。
- **多行输入**写作 `ask.text "What changed?" lines=true as message`。提示为 `TITLE (Ctrl+D ends):`，有 `initial` 时为 `TITLE [INITIAL] (Ctrl+D ends):`，回答从下一行开始。按 Enter 换行，在一行的开头按 Ctrl+D 结束输入；如果这一行已有内容，要连按两次，这一行也算在回答中。各行之间用换行符连接，末尾只去掉一个行尾，因此中间的空行和非空行之后多出的空行都会保留。只输入空行时采用 `initial`；没有 `initial` 则返回空字符串。什么都没有输入就按 Ctrl+D，表示取消。`initial` 中的换行显示为 `\n`，规则见下面关于控制字符的一条。
- **一行最长多少由系统决定。** 在终端上输入时，Linux 每行最多交给程序 4095 字节，其余部分丢失。macOS 每行最多接受 1023 字节，之后输入的内容全部丢失，连 Enter 也不起作用，要先删掉几个字符才能继续。粘贴的文本也一样。更长的文本请从文件或标准输入读取，或让用户在编辑器中写好（见[让用户写一段长文本](../guide/scripts.md#让用户写一段长文本)）。
- **取消。** 尚未输入任何内容就按 Ctrl+D，两者都以 `cancelled` 失败；`ask.confirm` 重新提问之后，在行首按 Ctrl+D 也是如此。`lines=true` 时，在后面各行的行首按 Ctrl+D 是结束输入。这是最终的失败，`retry` 不会因此再问一次。Ctrl+C 照旧终止脚本。
- **`title` 与 `initial` 中的控制字符，** 包括换行符，以及改变文字方向的字符，都以转义形式显示，例如 `\u{1b}`。这样，拼入其中的文本无法伪造提示或操纵终端。要显示多行内容，先用 `out.print`。
- **一次只问一个问题。** 并发的步骤同时提问时，依次进行。提前键入的行依次回答后续的问题，每行回答一个；多行提问时则读到 Ctrl+D 为止。两个动作都标为 `of_run`，因此带 `parallel` 的调用所使用的动作不能提问。
- **试运行**不提问，照常打印这次调用；`ask.text` 的返回值可用 `--assume` 指定，多行回答中的换行写作 `\n`。**录制**会记下回答，包括用户输入的文本；重放时不再提问。
- 两者的 `effect` 都是 `asks`。`cotl serve` 没有这个能力包，因为它运行时没有可以回答的人。

## http 能力包

| 名称 | 类别 | 返回值 |
|---|---|---|
| `http.get` | 动作；主参数为 `url` | `{status, url, headers, body}`，`body` 是文本 |
| `http.bytes` | 动作；主参数为 `url` | 与 `http.get` 相同，`body` 是字节 |
| `http.send` | 动作；主参数为 `url` | 与 `http.get` 相同 |
| `http.save` | 动作；主参数为 `url` | `{status, url, headers, size}`，内容写入文件 `to` |

| 参数 | 适用动作 | 类型 | 说明 |
|---|---|---|---|
| `url` | 全部 | 字符串，`"format": "uri"` | 网址，写法见[挂载点](packs.md#挂载点place规范)的 `hosts`；挂载点没有写 `hosts` 时也是如此。 |
| `headers` | 全部 | 记录 | 请求头，值是文本；值为 `none` 时视为没有写这一项。 |
| `method` | `send`、`save` | `"POST"`、`"PUT"`、`"PATCH"` 或 `"DELETE"` | 省略时为 `POST`；`http.save` 没有正文时为 `GET`。 |
| `body` | `send`、`save` | 文本或字节 | 正文，原样发送。 |
| `json` | `send`、`save` | 任意值 | 正文，写成 `json.text` 给出的文本。不能与 `body` 同用。 |
| `ok` | 全部 | 整数列表 | 除 200 至 299 之外，还有哪些状态码不算失败。 |
| `most` | 全部 | 整数 | 应答正文最多多少字节，不能为负数，超过时以 `out_of_range` 失败。省略时，`http.save` 没有上限，其余受单个值的上限约束，超过时以 `limit` 失败。 |
| `within` | 全部 | 时长 | 整个步骤最多用时，从查找主机到收完应答，包括所有重定向。省略时为 60 秒，`http.save` 为 10 分钟。 |
| `invalid` | `get`、`send` | `"replace"` | 正文中不是 UTF-8 的部分替换为 U+FFFD。省略时以 `not_text` 失败。 |
| `to` | `save` | 字符串 | 目标文件。 |
| `sha256` | `save` | 字符串 | 内容应有的 SHA-256，64 个十六进制数字，大小写均可。 |
| `mode` | `save` | 字符串 | 文件的权限位，与 `file.write` 的 `mode` 相同。 |

- **效果。** `http.get` 与 `http.bytes` 为 `fetches`，`http.send` 为 `sends`，`http.save` 为 `fetches` 与 `writes`，写了 `body`、`json` 或 `method` 时另有 `sends`。网址的参数也可能把内容带出去，所以应当看清单中网址的来源，而不只看标签。
- **文本与字节是两个动作。** 结果的类型不随参数变化，因此把文本交给 `gzip.decode`，或把字节交给 `json.parse`，在加载时就会报错。发送之后得到的字节用 `http.save` 存成文件。
- **请求头。** 名称不区分大小写，同一个名称写两次以 `bad_arguments` 失败。`host`、`connection`、`content-length`、`expect`、`keep-alive`、`proxy-authorization`、`proxy-connection`、`te`、`trailer`、`transfer-encoding` 与 `upgrade` 由宿主决定，写了同样失败。名称不是合法的头名称，或者值中有回车、换行或制表符以外的其他控制字符时也是如此。没有写 `user-agent` 时为 `cotl/VERSION`。没有写 `content-type` 时，`json` 为 `application/json`，文本为 `text/plain; charset=utf-8`，字节为 `application/octet-stream`。
- **应答头。** 名称一律为小写。同名的头按出现的顺序用 `, ` 连接；只有 `set-cookie` 用换行连接，因为它的值可能含有逗号：`lines(got.headers["set-cookie"] ?? "")` 得到每一个。值中不是 UTF-8 的部分替换为 U+FFFD。
- **压缩。** 请求不要求压缩，应答也不解压。自己写了 `accept-encoding` 时，用 `http.bytes` 取得内容，再交给 `gzip.decode` 或 `zstd.decode`。
- **失败的应答。** 状态码不算成功时，步骤以 `http_status` 失败。`failed.result` 有 `status`、`url`、`headers` 与 `body`；四个动作的 `body` 都是文本，取正文的前 64 KiB，不是 UTF-8 的部分替换为 U+FFFD。
- **重定向。** 没有正文且 `method` 为 `GET` 的请求，遇到 301、302、303、307 与 308 时跟随 `location`，最多 10 次；再多时以 `http_status` 失败。状态码写在 `ok` 中时不跟随，由文件自己读取 `got.headers.location`；应答没有 `location` 时也不跟随，按状态码判断。结果的 `url` 是最后一个网址。其他请求不跟随，3xx 按 `ok` 判断。
  - 相对的 `location` 先按前一个网址补全。补全后的网址按 `url` 的写法核对，挂载点写有 `hosts` 时再按它核对；不符合时步骤以 `refused` 失败，不发出请求，消息只写出主机名。
  - 协议、主机、端口中任何一项与前一个网址不同时，此后 `headers` 中只继续发送 `accept`、`accept-encoding`、`accept-language` 与 `user-agent`，即使之后又回到原来的主机。`authorization` 与 `cookie` 因此不会发给新的主机，写在 `x-api-key` 等其他头里的密钥也不会。从 `https` 转到同一主机的 `http` 也算不同。没有写端口时，按协议的默认端口比较，因此 `https://example.com` 与 `https://example.com:443` 相同。
  - 全部请求共用一个 `within`，不重新计时。
- **核对在发出请求之前。** 网址、请求头、`method`、`sha256` 或 `most` 不合规定时，步骤以 `bad_arguments` 失败，不发出任何请求。
- **连接会保留并复用。** 一次请求完成后，连接留给宿主之后的请求使用，只用于协议、主机、端口与代理都相同的请求。复用只影响速度，`parallel` 的各次调用各自建立连接。保留的连接可能已被对方关闭，因此：
  - 没有正文且 `method` 为 `GET` 的请求，如果用的是保留的连接，并且在收到应答的任何一个字节之前连接就断开，宿主换一个新连接重发一次。
  - 其他情况一律不重发，步骤以 `unreachable` 失败：新建的连接断开、应答已经到了一部分、请求带有正文，或者 `method` 不是 `GET`。这时对方是否已经处理了请求，宿主无从知道；是否再做一次由文件决定，例如写 `retry`。
- **`http.save`。** 内容先写入与目标同目录的临时文件，全部写完、并与 `sha256` 核对之后，再改名为目标文件。失败、到时或运行被停止时删除临时文件，目标文件保持原样。与 `sha256` 不符时以 `bad_input` 失败。
- **不包含：** HTTP/2、`HEAD` 请求、cookie 的存取、表单与多部分正文、WebSocket、逐段到达的应答、客户端证书，以及 SOCKS 代理。

下载一个仓库最新发布的源代码。设置了 `GITHUB_TOKEN` 时用它请求；两个网址的主机都是写明的，因此令牌只发往 `api.github.com`：

```cotl
# Downloads the source of the newest release of a repository.
action main(repo: text, to: text = "release.tar.gz") {
  let api = f"https://api.github.com/repos/{repo}"
  let token = env("GITHUB_TOKEN")
  let auth = {authorization: if token == none then none else f"Bearer {token}"}
  http.get f"{api}/releases/latest" headers=auth within=20s retry 2 wait 5s as got else {
    fail f"no release of {repo}: {failed.message}"
  }
  let tag = json.parse(got.body).tag_name
  http.save f"{api}/tarball/{url.encode(tag)}" to=to headers=auth as saved
  out.print f"{tag}: {saved.size} bytes"
}

example {repo: "o/r", "http.get": {body: '{"tag_name": "v1"}'}, "http.save": {size: 9}} gives ["http.get", {"http.save": {url: "https://api.github.com/repos/o/r/tarball/v1"}}, {"out.print": {text: "v1: 9 bytes"}}]
example {repo: "o/r", "http.get": fails "api.github.com answered 404"} fails "no release of o/r: api.github.com answered 404"
```

- **协议与证书。** 宿主自己发送请求，不启动其他程序：HTTP/1.1，`https` 使用 TLS 1.2 或 1.3。证书总是要核对，不能关闭。受信任的根证书取自系统：在 Linux 上是系统的证书文件；在 macOS 上取自钥匙串，包括系统自带的根证书，以及用户或管理员添加并设为对 SSL 信任的证书，其中被用户或管理员设为不信任的除外。只对某个主机、某个程序或某种密钥用途信任的证书不算。设置了环境变量 `SSL_CERT_FILE` 时，只用它所指的 PEM 文件。一张根证书也没有找到时，`https` 的请求以 `unreachable` 失败，消息说明可以设置 `SSL_CERT_FILE`。
- **代理** 由环境变量指定，写作 `http://HOST:PORT`，可以带 `USER:PASSWORD@`；没有写端口时为 80。
  - `http` 的请求只读取小写的 `http_proxy`：CGI 程序的 `HTTP_PROXY` 来自请求的 `Proxy` 头，可以由对方填写。`https` 的请求读取 `https_proxy`，没有时读取 `HTTPS_PROXY`，经 `CONNECT` 到达目标，代理因此看不到内容。
  - `no_proxy`，没有时 `NO_PROXY`，列出不经代理的主机，以逗号分隔：主机名包括它的各级子域，也可以写 IP 地址、`10.0.0.0/8` 这样的地址段，或表示全部的 `*`。`localhost`、`127.0.0.0/8` 与 `[::1]` 总是不经代理。
  - `hosts` 核对的是要访问的主机，不是代理：代理由运行脚本的人指定。

## 宿主错误码

| 错误码 | 触发条件 | 是否不可重试（Final） |
|---|---|---|
| `exit` | 子进程退出状态码不在 `ok` 允许列表中。 | 否 |
| `signal` | 子进程被信号终止。 | 否 |
| `late` | 步骤耗时超出了 `within` 时限。 | 否 |
| `no_program` | 找不到目标程序，或无法启动该程序。 | 是 |
| `not_text` | `proc.read` 捕获的，或 `proc.run`、`proc.wait`、`proc.stop` 保留的标准输出不是合法 UTF-8 文本，或能力包程序写出的某一行不是。 | 是 |
| `no_file` | 动作所需读取或操作的文件、目录不存在。 | 是 |
| `io` | 操作系统拒绝了其他文件系统或 I/O 操作，错误消息取自系统底层提示。 | 否 |
| `cancelled` | 用户对 `ask.confirm` 回答“否”，或按 Ctrl+D 取消了提问。 | 是 |
| `lost` | 在 `--parallel processes` 模式下，执行调用项的 worker 子进程崩溃异常退出，或写出了宿主无法解析的响应数据。 | 是 |
| `http_status` | 应答的状态码不算成功。 | 否 |
| `unreachable` | 没有得到完整的应答：找不到主机、连接不上、代理不转接、证书不被接受、应答不符合 HTTP/1.1，或连接中途断开。 | 否 |

- `exit`、`signal` 与 `late` 生成的错误消息中仅包含目标程序名，绝不拼接其命令行参数（以防泄露敏感参数）。
- `http_status`、`unreachable`，以及因主机不在 `hosts` 中而得到的 `refused`，消息只写出主机，不写网址的其余部分和任何头：那里可能有密钥。
- `bad_arguments`、`refused` 与 `limit` 的含义见[步骤与动作](steps.md)。
- **禁止向 shell `-c` 传入带变量插值的命令文本。** 在源码字面量编写的 `command` 或 `pipe` 命令中，若目标程序为 `sh`、`bash`、`zsh`、`dash` 或 `fish`，且带有 `-c` 参数及包含插值表达式的字符串，静态检查阶段会直接报 `shell_placeholder` 错误拒绝加载，并在修复提示（`hint`）中给出通过位置参数安全传值的写法：`["sh", "-c", "grep \"$1\" notes", "sh", word]`。
