---
title: "嵌入到自己的程序"
linkTitle: "嵌入"
weight: 40
description: "宿主怎样声明文件可以读取、执行和监听什么，以及让自己的程序支持脚本与规则的三种方式。"
---

语言本身没有任何输入输出。运行文件的程序称为**宿主**，由它声明文件可以读取、执行和监听什么，而且声明的形式就是数据：

1. **能力包**列出文件可以读取的事实、可以调用的动作，以及能触发规则的事件。每一项都有类型，每个动作还会标明它涉及的副作用：`starts`、`writes`、`reads`、`removes` 等。
2. **挂载点**规定文件能使用哪些能力包和名称、适用语言的哪一级、运行能否跨重启继续，以及一次运行最多能消耗多少资源。

由于两者都是数据，同一个 `cotl` 就能为所有宿主的文件做检查、排版、空跑和副作用清单，也能为它们提供编辑器支持。两者的格式见[能力包与挂载点格式](../reference/packs.md)。

## 与你的程序并行运行，不限语言

为程序的事件和动作编写一份能力包，再启动 `cotl serve --pack pack.json rules.cotl -- your-program`。双方每行交换一个 JSON 对象，消息格式见 [`cotl serve`](../reference/serve.md#交互协议)。这样你的用户就能使用：

- `cotl check --pack pack.json rules.cotl` 与 `cotl lsp --pack pack.json`，它们了解能力包中的名称和类型；
- `cotl effects` 与 `cotl try`，用来查看一条规则可能做什么、实际会做什么；
- `--state`，让运行在重启后继续。

用这种方式时，你的程序提供的事实只能是流，因为求值从不等待外部程序。规则需要的数据由事件的字段带来，或者通过你提供的只读动作取得，见[事实还是动作](../reference/packs.md#事实还是动作)。

每次修改能力包后，运行不带文件的 `cotl check --pack pack.json`：它会列出各 Schema 中语言不校验的关键字（如 `pattern`），这些限制需要由你的程序自行校验。它会列出没有读取的字段，其中可能有写错的名称。它还会列出没有声明 `effect` 的动作：在文件的副作用清单中，对它们的调用会标为未知。

这种方式不需要编写 Rust，规则失败也不会影响你的程序。

## 在 Rust 程序内部使用

`cotl-core` 负责读取、检查和求值。它没有依赖，不使用 `unsafe`，自身也不执行任何外部操作：运行中的每个动作都会交给你的代码执行，再由你的代码交回结果。只需要启动动作并等待其答复的程序，用这一个 crate 就够了；要运行规则，再加上 [`cotl-rules`](#运行规则)。自己程序的挂载点大多采用第 2 级：除了可能不会结束的步骤以外，其余步骤都可以使用。

1. 用 `Place::from_json` 和 `Pack::from_json` 创建 `Place` 与 `Pack`，或在构建时用 `cotl_core::ready` 预先生成 Rust 代码；`Pack::not_held` 给出需要由你的代码自行校验的关键字，`Pack::not_read` 给出没有读取的字段，`Pack::without_effect` 给出没有说明自己做什么的动作；
2. 用它们创建 `Host`，再用 `cotl_core::load` 读取文件。`load` 不计算文件里的示例；`loaded.examples` 才会计算，并对每个不成立的示例给出一条诊断项。用户或 agent 交来新文件时，应当调用它；
3. 用 `loaded.compute` 求值，用 `loaded.listed` 列出副作用及其来源（只需要副作用时用 `loaded.effects`），或用 `run.go` 逐步推进一次运行。清单超出[上限](../reference/limits.md)的文件没有清单，这两个方法会改为返回一条诊断项；要求先看清单再运行的宿主，应把它展示给用户。

`run.go` 的返回值说明运行需要什么；把答复与其中的编号一起传给下一次 `run.go`：

| `Needs::…` | 你的程序要做的事 | 答复 |
|---|---|---|
| `Call` | 用给出的实参执行动作。 | `Reply::Gave` 附上结果，或 `Reply::Failed`。 |
| `Wait` | 等待 `time` 这段时间。 | `Reply::Go`。 |
| `Until` | 留意运行所读取的事实与期限 `limit`。 | 每当有事实改变时答复 `Reply::Go`，运行会重新求值；从这一步第一次提出请求算起，期限已到时答复 `Reply::AtLimit`。 |
| `Next`、`Close` | 给出流的下一个元素，或关闭流。 | `Reply::Gave` 或 `Reply::Ended`；`Reply::Go`。 |
| `Done`、`Failed`、`Stopped` | 运行已经结束。 | 不需要答复。 |

- **没有时间可等的程序，** 例如游戏或过滤器，在挂载点写明 [`"waits": false`](../reference/packs.md#挂载点place规范)。文件中若有等待，读取时就会报错，`Wait` 与 `Until` 也就不会出现。
- **挂载点的 `units` 在等过一段时间之后重新计数，** 即 `Wait` 或 `Until` 之后。对 `Call` 的答复不会让它重新计数：从不等待的运行，无论使用多少个动作，总共只有这么多步数。`calls` 限制的是整次运行。
- **达到上限的运行** 以错误码为 `limit` 的失败结束。文件中的 `else` 接不住它，文件自己也给不出这个错误码，因此你的程序可以把它与文件有意给出的失败区分开来。
- **`"effect": []` 的动作不在副作用清单里。** 如果你的程序要用这份清单说明一个文件能用到哪些动作，就给每个动作写上自己的标签，例如 `"effect": ["plays"]`。
- **文件可以访问哪些主机，** 由挂载点的 [`hosts`](../reference/packs.md#挂载点place规范) 限定；带 `"format": "uri"` 的参数在动作交给你的代码之前已经核对过。你的代码如果还要转向其他网址，例如跟随重定向，应当先调用 `place.reaches(address)`：它给出该动作应有的失败。

运行会在求值的过程中查询事实：`Facts::fact` 必须直接返回结果，在它返回之前，这次运行和同一线程里的其他工作都停在原处。动作则以 `Needs::Call` 交给你的代码，得到结果后再通过 `run.go` 交回。因此，只把程序在本地能立即给出的值做成事实；凡是跨进程、跨网络或可能耗时的读取，即使不改变任何状态，也做成带 `"effect": ["reads"]` 的动作。划分的方法见[事实还是动作](../reference/packs.md#事实还是动作)。如果你的程序当场完成某个动作，例如只在内存中设置一个值，可以在能力包中为它写明 `"waits": false`。

这样的动作也不必让运行停下。运行在停下之前，会先就每次动作调用询问 `Facts::act`：返回结果或失败时，运行在同一次 `run.go` 中继续；返回 `None` 时，照常以 `Needs::Call` 停下。两种方式下，文件的含义相同，计入的步数与调用次数也相同。同一个动作可以这次当场完成，下次不当场完成，例如答案只是有时在缓存中。一次运行可能这样连续使用许多动作而不交还控制权：程序还有其他工作时，每隔若干次返回一次 `None`，或在挂载点设置 `units`。

对流的 `for` 循环通过 `Needs::Next` 逐个请求元素。如果下一个元素已经在程序手里（例如已经读入的一行），可以由 `Facts::next_element` 直接给出，运行不必再回到你的主循环。返回 `None` 时，运行照旧发出请求。流可能一直都有下一个元素，因此程序若还在等待别的事情，应当每隔若干个元素返回一次 `None`。

等待中的运行可以在程序重启后继续。`run.save()` 把它写成一段文本，`loaded.resume_saved` 从这段文本恢复运行，可以在另一个进程中，也可以使用更新版本的 cotl。文件或它引入的文件在此期间改变了，就不能恢复：错误会说明原因，你的程序应当放弃这次运行。

- **把只有你的程序知道的内容与文本一起保存。** 等待一段时间的，保存到期的时刻；等待一次调用的，保存你在开始调用之前为它指定的标识。先把文本与标识写入磁盘，再开始调用；重启之后，按标识查出调用的结果。
- **`run.waits()` 说明运行在等待什么，** 并给出答复 `run.go` 时要用的编号。这个编号与保存之前不同，要从这里重新读取。运行不会再次请求这次调用：调用尚未开始的，现在开始；无法判断是否执行过的，返回错误码为 `lost` 的最终失败。
- **有的运行不能保存，** `save` 会说明是哪一种：正在读取流、正在同时执行多次调用，或者等待的是延迟步骤发出的调用。如果答复可能要等上几天，例如由人来决定，应当在提问之前先调用 `save`。

各步骤的先后次序见[规则](../reference/rules.md)。

### 运行规则

`cotl-core` 能判断规则的条件是否成立，也会说明一次运行需要什么；至于运行何时开始、等待、结束和恢复，则由 [`cotl-rules`](https://crates.io/crates/cotl-rules) 负责。这样 `held`、`every`、`wait` 与 `mode` 在你的程序里的含义，就与在其他宿主中完全一致。它只依赖 `cotl-core`，不读取时钟，也不读写文件：

1. 用规则文件、`Host`、时区以及之前保存的状态创建 `Rules`；
2. 发生任何事情时告诉它，并附上当时的时间：`event`、`call_ended`、`next_element`、`facts_changed`；没有别的事情时，用 `time_passed` 告知时间；
3. 反复调用 `next_output` 取出要做的事，直到取完为止，并按次序逐件完成：保存状态、开始调用、交付应答；当场就完成的调用，先用 `call_ended` 告知结果，再取下一件，或者在 `RuleFacts::act` 中完成，这样它不会作为输出出现；
4. 有新的事情发生时再回来，最迟不晚于 `wake_at` 给出的时间；
5. 退出时调用 `end`：可以让已保存的运行留待下次启动，也可以终止所有运行并执行其延迟步骤。

有些调用等待的时间可能比程序本身的运行时间还长，例如向用户提问。如果你的程序日后能够查出这次调用的结果，就在 `RuleFacts::outlasts` 中说明；每次调用之前都会询问这一项。这样的调用会带有票号 `ticket`，也就是它的标识，并排在保存了该运行的状态之后。开始调用之前，先记录票号和规则所在的文件；告知 `call_ended` 之前，先记录答复。重启之后，对于仍有运行在等待的每次调用，`next_output` 会在第一次取完之前给出 `Output::Awaits`：按票号查找，尚未开始的现在开始。你为已加载的文件记录过、但到这时仍未出现的票号，说明对应的运行已经不在。

你的程序也可以自己启动文件中的动作，无论文件里有没有规则：例如运行一段由 agent 编写、经人放行的程序，或者替别人等待某件事。`Rules::start` 接受文件、动作、实参，以及你为这次运行取的名称，返回运行的编号。这次运行与规则的运行一样，可以等待、保存，并在程序重启后继续；`Output::Ended` 带有它用 `return` 给出的值。运行的编号在程序每次启动时重新计数，因此 `Output::Began` 会给出你取的名称，对重启后继续的运行也是如此。同时进行的运行数量由你限制。`Rules::stop` 终止一次运行，规则的运行也可以，终止时会执行其延迟步骤。

事件可以是一个问题，例如 agent 能否执行某条命令。`Output::Answer` 在应答之外，用 `missed` 说明有多少条规则没有给出判断：规则正忙、执行失败，或者没有按时完成。如果你的程序在没有应答时照常放行，就应当检查这一项，因为这时没有应答并不表示没有规则反对。`number` 是所应答事件的编号，按到达顺序从 1 开始，你给两个事件取了同一名称时可以用它区分。提问的一方离开后，用 `Rules::cancel` 取消这个事件：它立即得到空应答，只为这个应答而做的事也随即停止。

如果要向用户展示规则如何处理各个事件，可以用 `Setup::says_why_not` 要求同时告知没有触发的规则：`Output::NotSetOff` 说明某个事件没有触发哪条规则及其原因，即条件及其读取的值、仍在进行的运行，或已满的 `queue`。`Rules::awaited` 给出一次运行正在等待什么，`State::values` 给出已设置过的持久值。时间全部由你告知，因此自行设定时钟的程序可以立即播放完一小时的事件，[`cotl try --events`](../reference/cli.md#按时间播放一组事件) 就是这样实现的。

`Output::Circles` 表示一条规则有五次运行由相同的元素触发，而且后一次的事件总是在前一次运行期间到来，规则可能在触发自己。`Output::Overfull` 表示等待的事件已达到列表允许的长度，其余元素被忽略。宿主把它们告诉维护规则的人即可，不需要做别的处理。

文件始终是创建 `Rules` 时传入的那些。程序运行期间收到新的程序时，为它另建一个 `Rules`，文件名不要与其他文件重复；把文件的文本与状态一起保存，等它的运行全部结束后，再一并丢弃。

带 `parallel` 的调用默认在所属的运行内轮流执行，你的程序也可以把它们放到其他线程上。用 `Setup::apart` 说明一次运行最多同时执行多少次这样的调用，之后 `Output::Use` 会逐个交出：把其中的 `of` 传给一条已在同一挂载点加载了同一文件的线程，用 `Loaded::start_apart` 在那里建立运行，并像其他运行一样执行到结束，再用 `use_ended` 告知结果；值以 `Sent` 的形式在线程之间传递。`Output::EndUse` 表示所属的运行正在终止，这次调用也要结束。所有这些调用的用量一并计入所属运行的限额。不使用 `cotl-rules` 的程序，用 `Run::apart_within_limits` 说明同样的事，并收到 `Needs::Use`。

求值条件或表达式时，它会向你查询所需的事实。传入你的 `Facts` 即可；如果同一个事实对不同的规则有不同的值，就实现 `RuleFacts`，它会告诉你是哪条规则、哪次运行在查询。

时钟事件 `clock.at` 与 `clock.tick` 由该 crate 自己触发，挂载能力包 `cotl_rules::clock()` 即可使用。`cotl_std::clock()` 还带有事实 `clock.now`，它的值要由你的 `Facts` 提供，可以借助 [`cotl-std`](https://crates.io/crates/cotl-std) 的 `Standard::fact`。

`Standard` 会给出全部环境变量，以及当前进程有权读取的全部文件。如果宿主只允许文件读取部分变量，名单要由宿主自己把关，而且要管住两个事实：`env` 遇到名单外的名称时拒绝，`env.names` 的结果中也要去掉这些名称。

状态总是先于依赖它的调用和应答给出，因此只要按次序执行，程序即使被强制终止，也不会丢失已经承诺的内容。经过的时间包含机器休眠的时间：Linux 上用 `CLOCK_BOOTTIME`，macOS 上用 `mach_continuous_time`。

### 为挂载点设定限额

一份文件最多能用多少资源，由你的程序决定。文本、列表和文件的大小有[默认上限](../reference/limits.md)，挂载点可以调低，也可以调高；一次运行的步数与调用次数则完全由挂载点设定。各个字段见[调整上限](../reference/limits.md#调整上限)。

- **步数衡量工作量，不是时间。** 每次按键都要求值的条件，先定下可以接受的时间，在你支持的最慢的机器上量出它相当于多少步，再据此设 `units`。
- **动作的限额从真实数据来。** 录下一段时间的事件，用 `cotl try --events` 播放，在单次运行最多的用量之上留出几倍余量。
- **`calls` 单独设。** 它限制的是对外的影响，例如一条规则最多发出多少条消息；`cotl effects` 已经写明大多数调用最多执行几次。
- **限额不要事后调低。** 已经能运行的规则会因此失败。必须调低时，先用录下的事件播放一遍。

### 值与 JSON

`Value::from_json` 与 `Record::from_json` 读取 JSON 文本，规则与 `json.parse` 相同；`to_json` 写出 JSON，规则与 `json.text` 相同。两者都要传入上限：一个值可以多次引用同一个列表，在内存中很小，写成文本却极长。`from_json` 的上限针对其中每个文本、名称、列表和对象，不针对整段文本，而整段文本会先读完：读取他人发来的文本之前，请先检查它的长度。

JSON 没有时间和字节类型。能力包会声明某处文本是哪一种：`format` 为 `date-time` 时是时间，`contentEncoding` 为 `base64` 时是用 base64 写成的字节。`read_wire` 把它们还原，`cotl serve` 处理事件源的内容时也是这样做的：

```rust
let limits = host.place().limits();
let fields = Record::from_json(text, limits)?;
let event = host.event_named("build.done").expect("an event of the place");
let fields = event.read_wire(fields)?;
```

动作的返回值用 `host.gives("build.start")` 取得 Schema，事实用 `host.fact_type("build.last")`，再调用 `schema.read_wire(value)` 即可。无法识别为时间的文本仍是文本；不是合法 base64 的文本则以 `bad_input` 失败，由你的程序拒收事件或让调用失败，因为接受字节的地方几乎都接受文本，放过它，规则就会带着错误的内容继续执行。时长在 JSON 中是秒数，读回后仍是数字。单个时间用 `Time::parse` 读取，用 `Time::text` 写出；`Time::fields` 给出它在某个时区下的年份、小时等字段。

反方向时，用 `host.params("cam.show")` 取得参数的 Schema，再用 `schema.to_wire(&value)` 把其中的字节换成 base64 文本。应答用 `event.answer_to_wire(&answer)`，事件名在 `Output::Answer` 中。Schema 没有声明的位置含有字节时，`to_json` 失败。`to_json_marked` 则写成 `{"$bytes": "iVBORw=="}`，适合给人或工具阅读的清单与日志。你自己实现的动作直接收到 `Value::Bytes`，不需要这些转换。

文本与字节在 JSON 中都是文本，因此通过 JSON 通信的能力包要为两者各设一个参数。`pack.for_wire()` 指出哪一处同时接受两者，`cotl` 不读取由外部程序提供的这种能力包。

向用户展示一个值时，`value.written()` 给出它在文件中的写法，`value.shown(&zone)` 给出它在 `f"{x}"` 中的显示形式。对文件计算得出的值，可以用 `written_most` 限制写出的字节数。`read_literal` 读取写全的字面值，不做任何计算，适合读取设置里的默认值；需要求值的表达式用 `read_value`。

如果值不是来自 cotl 文件，而是来自表单或命令行，可以用 `schema.refuses(&value, Taker::Parameter { name: "to", of: "log.add" })` 检查它是否符合能力包对该参数的要求。

### 用自己的语言报告错误

`Finding` 与 `Failure` 除了错误码和一句英文说明，还带有 `about`，即构成这句说明的[各个部分](../reference/cli.md#错误涉及的内容)，例如形参名、接受的类型和上下限。你的程序可以根据错误码与 `about.why()` 选择自己的句子，再把这些部分填进去。这些部分不含运行时收到的任何数据，因此即使 `message` 不宜显示（它可能引用数据中文本的开头），它们也可以显示并写入日志。

遇到你自己的名称写错的情况，例如设置文件中的名称，可以用 `Nearest` 查找相近的名称。它采用与检查器相同的判断标准，并自带工作量上限。一次读取多段文本时，请共用同一个 `Nearest`，并把它也传给 `load_with`。

`Failure::by` 说明失败由谁给出。值为 `By::Script` 时，失败来自文件中的 `fail`，其错误码与消息都可能由数据计算得出。

### 文件更新后请用户再次批准

用户批准过一个文件，文件更新后不必再从头读一遍清单。保存批准过的源码，连同 `use` 引用的文件，这些文件两次读取时要用同样的名称；再用当前的宿主读取新旧两份源码，展示差异：

```rust
let before = approved.listed(&host, "rules.cotl")?;
let now = update.listed(&host, "rules.cotl")?;
let changes = cotl_core::changes(&before, &now);
if changes.is_empty() {
    // The same list: neither a use nor what makes an action fail is another.
}
for change in &changes.uses {
    // `Gone`, `Added` or `Other`, with the use, its arguments and its sources.
}
for change in &changes.fails {
    // `Gone` or `Added`: what decides whether this action or rule fails.
}
```

比较的规则与 [`cotl effects --since`](../reference/cli.md#与已批准的清单比较) 相同。如果清单没有差异而源码不同，也应当告诉用户：条件、数值或步骤的次序可能变了。

两份源码用同一个宿主读取时，差异中看不到能力包自身的变化。你自己的能力包改了什么，应由你的程序告诉用户。文件如果自带能力包（例如插件），应把能力包与源码一起保存，并分别用各自的能力包创建宿主来读取：这样，能力包把 `reads` 改成 `starts` 就会成为一处差异。

### 版本

本站的 Playground 就是这样一个程序，只是编译成了 WebAssembly。[`cotl-core`](https://crates.io/crates/cotl-core) 与 `cotl-rules` 都已发布到 crates.io。它们的接口在 `0.2.x` 期间保持兼容，manifest 中写 `cotl-core = "0.2"` 即可，具体范围见[兼容性](../releases/compatibility.md#rust-接口)。

### 完整的示例程序

[明牌](https://github.com/nowa/cotl/tree/main/examples/open-hand)是一款解谜纸牌游戏，每张牌都是一个 cotl 文件，由约 2,000 行 Rust 代码和一个浏览器网页组成。本页介绍的做法都能在其中找到：自带能力包与挂载点；出牌前在状态副本上运行一次，让玩家先看到结果；牌等待玩家选择时，运行状态随存档一起保存；停不下来的牌超出限额后，不留下任何改动。

## 在 C 或其他语言的程序内部使用

`cotl.h` 与对应的库让非 Rust 程序获得同样的能力：为每个事实和动作登记函数，加载文件，让运行在自己的事件循环中等待，以及执行规则。[在 C 程序中使用 cotl](c.md) 从一个完整的程序讲起。

## 现有的宿主

| 宿主 | 运行什么 | 级别 |
|---|---|---|
| [`cotl run`](../reference/run.md) | 脚本与任务 | 3 |
| [`cotl serve`](../reference/serve.md) | 响应时钟与程序事件的规则 | 2 |
| [cotty](https://nowa.im/cotty/) | 终端中的按键条件与用户自定义动作 | 1 与 2 |
