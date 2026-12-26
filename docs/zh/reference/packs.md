---
title: "能力包与挂载点格式"
weight: 90
description: "宿主用来声明事实、动作、事件与挂载点的 JSON 格式。"
---

## 能力包（pack）规范

能力包以单个 JSON 对象描述宿主对外提供的接口契约，只声明“有哪些能力”，不涉及宿主内部如何实现：

```json
{
  "pack": "guard",
  "version": 1,
  "facts": [
    {"name": "branch", "type": {"type": "string"}, "description": "The branch of the folder the agent works in."}
  ],
  "actions": [
    {"name": "log.add", "description": "Adds a line to the log.", "main": "text", "effect": ["writes"],
     "params": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}}
  ],
  "events": [
    {"name": "tool.use", "description": "An agent is about to use a tool.", "within": 0.05,
     "fields": {"type": "object", "properties": {"tool": {"type": "string"}, "command": {"type": "string"}}},
     "answers": [
       {"name": "deny", "main": "text",
        "params": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}},
       {"name": "allow"}
     ],
     "combine": ["deny", "allow"]}
  ]
}
```

| 所属层级 | 字段名 | 含义说明 |
|---|---|---|
| 能力包顶层 | `pack`、`version` | 能力包名称（单个标识符词），以及整数版本号（每当包内条目语义发生变更时由宿主递增）。 |
| | `program` | 执行包内动作的程序，写成启动命令（字符串列表）。只有会启动该程序的宿主才使用它，例如 [`cotl run`](run.md#由外部程序提供的能力包)；其他宿主忽略这个字段。 |
| 事实（fact） | `name`、`description` | 名称（可带点号）与一句说明。名称以 `.*` 结尾时声明的是一族事实，详见下文。 |
| | `type` | 事实返回值的类型定义，采用 JSON Schema（draft 2020-12）。 |
| | `params` | 若为带参事实，用 object 类型的 JSON Schema 声明其参数结构。 |
| | `effect` | 外部副作用标签列表，详见下文。 |
| | `stream` | 设为 `true` 时表示该事实为逐项产出元素的流式数据源，专供第 3 级的 `for` 循环消费。 |
| | `of_run` | 设为 `true` 时表示该事实绑定于单次运行实例，不可跨运行共享，详见下文。 |
| 动作（action） | `name`、`description`、`params` | 名称、用途说明，以及参数对象的 JSON Schema。 |
| | `main` | 主参数名称；调用时允许置于首位并省略参数名。 |
| | `gives` | 动作返回值的 JSON Schema；省略时表示可返回任意值；设为布尔值 `false` 时表示该动作必定失败（见下文）。 |
| | `effect` | 外部副作用标签列表，详见下文。 |
| | `of_run` | 设为 `true` 时表示该动作绑定于单次运行实例，与上述事实同理。 |
| 事件（event） | `name`、`description`、`fields` | 名称、触发时机说明，以及事件负载对象 `event` 的 JSON Schema。 |
| | `asked_for` | 规则在 `on 事件名` 后允许紧跟的静态筛选字面量的 JSON Schema；省略表示不接受筛选参数。 |
| | `answers` | 事件支持的应答定义列表，每项含 `name` 以及与动作相同的可选 `params` 和 `main`。应答自身的参数绝不可命名为 `answer`（因为构造出的记录固定占用 `answer` 字段存放应答名称）；省略该字段表示事件不接受应答。 |
| | `combine` | 多条规则同时给出应答时的合并策略：设为 `"first"` 表示直接取按序首条应答规则的结果；设为应答名称优先级列表（如 `["deny", "allow"]`）表示列表中最靠前的应答类型胜出（同类型有多条规则给出时取其中最靠前的规则）。采用优先级列表时，一旦已有某条规则给出了排在列表首位的最高优应答，宿主即可立即拍板合并结果，无需继续等待其余较慢的规则跑完（此时以截至当下已给出该最高优应答的首条规则为准）。 |
| | `within` | 宿主等待规则返回应答的超时秒数；超时仍未给出结果的运行按无应答处理。省略表示宿主一直等待直至规则运行结束。 |

- **`effect` 副作用标签：** 由宿主自定义的一组描述词（如 `"starts"`、`"writes"`、`"reads"`），用于标明调用某事实或动作会对文件外部产生何种读取或变更。静态检查器的 `effects` 命令会原样汇总列出所有命中带标签条目的调用，语言核心本身不对标签词汇预设固定语义。事实或动作的单个参数也可以声明 `effect`，写在该参数的 Schema 中，与 `type` 并列，表示只有传入该参数时才会产生的副作用。调用处只要写了该参数，无论取值如何，这次调用的标签就先列条目自身的，再按参数声明的先后列出各参数的，重复的只列一次。例如对于 [`cotl run`](standard-packs.md#proc-能力包) 的动作，`cotl effects` 为 `proc.run ["make"] to="log.txt"` 列出 `starts` 与 `writes`，为 `proc.run ["make"]` 只列出 `starts`。该字段只对参数本身有效，写在更深层的 Schema 中会被忽略。
- **必定失败的动作（`gives: false`）：** 在 JSON Schema 中 `false` 代表没有任何值能通过校验，借此声明“永不正常返回、调用必以不可恢复（`final: true`）失败告终”的终止型动作（如主动退出脚本）。在校验 `example` 或运行 `try` 干跑推演时，遇到此类动作（且后方未跟 `else`）会立即以失败结束运行，同时将该动作正常记入已调用动作列表；若后方跟有 `else` 块，块内捕获到的 `failed` 固定为 `{code: "failed", message: MESSAGE, final: true}`，其中 `MESSAGE` 取传入该动作主参数的字符串值（无主参数或主参数非字符串时为空串 `""`）。
- **`of_run` 运行独占标记：** 标明仅归属当前单次运行、其他并发实例无法共享的资源（例如脚本唯一的标准输入流，或由当前运行派生的子进程句柄）。如[执行步骤](steps.md)所述，通过 `parallel` 隔离并行调用的文件自定义动作严禁直接或间接触碰此类条目。
- **成族的事实：** 名称以 `.*` 结尾的条目（如 `var.*`）声明一族事实，把 `*` 换成任意一个标识符单词得到的名称都是这一族的成员。文件中直接写 `var.file` 或 `var.in_editor`，宿主收到的查询名称与文件中的写法完全一致。条目的其余字段对全族成员一律适用，因此同族事实的类型相同。`*` 只能是名称的最后一段，前面至少要有一个单词；只有事实可以成族，动作与事件不行。名称等于 `*` 之前部分的事实（如 `var.*` 之外的 `var`）是另一项独立的事实。
- **纯枚举 Schema 的类型推导：** 若某条目的 JSON Schema 仅通过 `enum` 或 `const` 列举合法值而省略了 `type` 字段，解析器直接按所列字面值的类型推导其静态类型——例如 `{"enum": ["linux", "macos"]}` 自动识别为永不为 `none` 的 `text` 类型。
- **没有列出字段的对象：** 若一个对象的 Schema 没有 `properties`（或其为空），也没有 `additionalProperties`，那么它作为值的类型时表示任意记录，适用于事实的值、参数、列表元素、记录字段、动作的返回值以及事件的 `fields`；作为事实、动作或应答的 `params` 时，则表示不接受任何参数。列出了 `properties` 的对象不接受其他字段，除非写有不为 `false` 的 `additionalProperties`；`additionalProperties` 为 `false` 时，只接受已列出的字段。检查器与宿主按同一规则校验记录。
- **Schema 中会被读取的关键字**有 `type`、`properties`、`required`、`additionalProperties`、`items`、`enum`、`const`、`anyOf`、`oneOf`、`minimum`、`maximum`、`minItems`、`maxItems`、`format` 与 `description`；参数的 Schema 还会读取 `effect`，它不是 JSON Schema 的关键字。`anyOf` 与 `oneOf` 的各个分支只读取 `type`。
- **取值范围。** `minimum` 与 `maximum` 规定数值的下限和上限，`minItems` 与 `maxItems` 规定列表元素个数的下限和上限，均包含边界值。校验的时机与类型相同：字面量越界，加载文件时报 `bad_arguments`；计算得出的值越界，调用时以 `bad_arguments` 失败。`int` 与 `num` 按数值精确比较，`duration` 按秒数比较。范围只约束对应类型的值：参数同时接受 `integer` 与 `string` 时，`minimum` 只约束数值。`minimum` 或 `maximum` 不是数值、`minItems` 或 `maxItems` 不是非负整数，或者下限大于上限时，能力包无法加载。
- **不校验的关键字。** 其余关键字一律忽略，违反它们的值仍会交给宿主，由宿主自行校验。为避免作者误以为这些限制已经生效，`cotl check --pack FILE` 在不带 cotl 文件时会逐一列出它们及其在能力包中的位置：`exclusiveMinimum`、`multipleOf`、`minLength`、`pattern`、`uniqueItems`、`not`、`$ref` 等关键字，语言不认识的 `format`，写成 Schema 的 `additionalProperties`，`anyOf`、`oneOf` 分支中 `type` 以外的关键字，以及因同一 Schema 中另有关键字而不读取的关键字：与 `type` 并列的 `anyOf` 或 `oneOf`、与 `anyOf` 并列的 `oneOf`、与 `enum` 并列的 `const`。`title`、`default`、`examples`、`deprecated`、`readOnly`、`writeOnly`、`$comment`、`$schema`、`$id` 以及以 `x-` 开头的名称不限制取值，不会列出。检查 cotl 文件时不提示这些关键字，因为文件的作者通常不是能力包的作者。
- **前向兼容忽略未知字段：** 解析器遇到不认识的额外 JSON 字段时必须静默忽略。
- **跨包命名唯一性：** 同一挂载点同时挂载的多个能力包之间绝不允许出现重名条目；能力包自身的 `pack` 名称不作为包内条目名称的前缀。一族事实占有它的全部成员名称：同一能力包内的其他事实不得使用其中任何一个，其他能力包中出现这样的名称同样视为重名。
- **应答、带参事实与内置函数的命名：** 同一挂载点上的应答与带参事实不得同名。宿主不应让二者与内置函数同名，也不应声明会包含内置函数名称的带参事实族，如 `json.*`：宿主的名称优先，该挂载点上的文件会因此用不到那个内置函数。

## 挂载点（place）规范

挂载点同样以单个 JSON 对象定义：

```json
{"place": "guard", "level": 1, "packs": ["guard"], "only": ["branch", "tool.use"], "units": 10000}
```

| 字段名 | 含义说明 |
|---|---|
| `place` | 挂载点名称（单个标识符词）。 |
| `level` | 开放的语言语法级别：`1`、`2` 或 `3`。 |
| `packs` | 挂载的能力包名称列表（语言内置函数在所有挂载点始终可用）。 |
| `only` | 白名单过滤所挂载能力包中实际暴露的条目名，每项可为精确名称或带 `.*` 后缀的前缀通配（如 `pane.*`）；省略时暴露包内全部条目。一族事实只能整族挂载：`var.*` 会挂载这一族，以及其余所有以 `var.` 开头的条目；更短的前缀通配同理。若 `only` 中的某一项只对应族内的个别名称（如 `var.file`），又匹配不到任何已挂载的条目，这样的写法会被拒绝。 |
| `keeps` | 布尔值，声明该挂载点是否支持 `keep` 保留值，以及是否在宿主重启后恢复等待中的运行。 |
| `units`、`calls` | 对应[资源与执行上限](limits.md)中的步数与调用次数配额。第 3 级挂载点可省略其中任一项或两项，省略即代表不设该项上限。 |
| `parallel` | 单次运行内所有 `each` 批量调用（合并统计 `concurrent` 与 `parallel`）允许同时在途执行的最大并发度；省略时默认为 `1`（即串行执行）。 |
| `limits` | 按需覆盖前四项默认上限的对象，可包含 `text`（字节）、`file`（字节）、`list` 与 `depth`；若开启了状态持久化，还可包含 `kept`（字节）以覆盖单文件持久化总容量上限。 |

- **第 1 级** 仅开放纯值求值；用于解析完整文件时，仅允许顶层 `let`、`fn`、`example` 以及使用 `=>` 且不带修饰符的纯表达式规则，出现其他任何结构在加载时一律报 `not_here` 错误。
- **第 2 级** 进一步开放全部执行步骤与完整规则，仅禁止第 3 级专属特性。
- **第 3 级** 开放全部语言特性，包括 `while` 循环、流式 `for` 循环，以及函数与动作的递归调用。在低于第 3 级的挂载点使用这三项特性时，加载文件阶段即直接报错：前两项报 `not_here`，递归调用报 `cycle`。
- 未挂载任何事件的挂载点禁止编写 `on` 规则；未开启持久化（`keeps: false`）的挂载点禁止编写 `keep` 声明——无论引用什么名称，加载时一律报 `not_here`。
- 引用宿主能力包中存在、但未被当前挂载点挂载（或被 `only` 过滤排除）的名称时，加载阶段报 `not_here` 并指明当前挂载点名称。
- 宿主还可在运行时根据具体传入的参数值动态拒绝某次事实读取或动作调用，此时以 `refused` 错误码失败。

## 宿主职责要求

任何接入 cotl 的合规宿主都必须做到：

1. 严格按照本规范解析各挂载点的文件，仅在文件零错误且全部内联示例断言通过时予以加载生效；
2. 对所挂载的每个事实正确返回求值结果或标准失败，对每个动作执行操作并返回结果或携带错误码与说明的失败（凡相同调用重试必败者须标记 `final: true`），并按声明的字段结构派发事件；
3. 在开放第 2 级的挂载点准确维护 `held`、`every` 与 `wait` 的计时状态；若挂载点开启了 `keeps`，须将等待中的运行及保留值持久化落盘，确保宿主重启后可找回恢复；
4. 强制执行全部资源与步数上限，且仅在真正触及这些配额上限时才返回专属错误码 `limit`；
5. 收集同一事件下各触发规则返回的应答，严格按能力包声明的 `combine` 策略合并，并据此执行最终决策；
6. 记录每一次条件求值失败及每一次运行的最终退出状态，供用户随时查询排障；
7. 主动中止正在运行的任务时，在宿主声明的宽限时长内优先执行完该运行已注册的 `defer` 延迟清理步骤；
8. 若开启多核隔离执行 `parallel` 批量调用，须将每次调用作为同一挂载点、加载同一组文件的独立运行实例执行，仅向其传入调用实参而不共享主运行上下文，在结束后将其返回值或失败传回主运行，并在主运行被中止时同步终止所有关联子实例。

有的宿主按动作头启动动作，例如 [`cotl run`](run.md#命令行解析) 用命令行上的词启动。这样的宿主可以把自己对动作头的要求交给检查器：文件中凡是它无法启动的动作，都会得到告警 `unfit_head`，告警会指出是哪个形参以及原因。
