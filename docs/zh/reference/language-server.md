---
title: "语言服务器"
weight: 140
group: tool
description: "`cotl lsp` 支持哪些请求，以及不启动它时编辑器所用的语法文件。"
---

## 命令行参数

`cotl lsp` 不接受文件名参数，也没有专有命令行选项。兼容部分客户端习惯附带的 `--stdio` 参数（直接接受但不产生额外作用）。传入任何其他参数均会遭拒，向标准错误打印用法说明并以退出码 2 终止。

## 消息帧与错误处理

- 每条消息由头部与正文组成，遵循标准 LSP 帧格式：`Content-Length: N`、一个空行，随后是 `N` 字节的 UTF-8 编码 JSON 正文。头部中的其他字段一律忽略。若消息头未包含有效的长度字段，则忽略该头并在标准错误输出一行提示。
- 正文长度超过 16 MiB 的消息会被读完并丢弃，同时在标准错误输出一行提示。若正文不是合法 JSON 或不是 JSON 对象，返回错误码 `-32700`（`id` 为 `null`）；若既不是合法请求、通知也不是响应，返回错误码 `-32600`（`id` 为 `null`）。消息的 `id` 必须为数值或字符串，`method` 必须为字符串：若 `id` 类型非法，返回 `-32600` 且 `id` 置为 `null`；若 `method` 类型非法，返回 `-32600` 并保留原消息的 `id`。
- 服务端不支持的请求方法统一返回错误码 `-32601`；不识别的通知（notification）直接忽略。
- 在收到 `initialize` 之前发来的任何请求均返回错误码 `-32002`。重复发送的第二个 `initialize` 请求，以及在 `shutdown` 之后发来的任何请求，均返回错误码 `-32600`。在 `initialize` 之前或 `shutdown` 之后收到的通知一律忽略（`exit` 除外）。
- 缺少必要参数（如未指定目标文档、范围、位置或新名称）的请求返回错误码 `-32602`。若响应消息体积超出单条消息上限，返回错误码 `-32603`。
- 无法按请求完成的重命名返回错误码 `-32803`，其消息用一句话说明原因。
- `shutdown` 请求返回结果 `null`。`exit` 通知使服务端退出：若此前已完成 `shutdown`，退出码为 0；否则退出码为 1。当标准输入到达文件末尾（EOF）时服务端同样退出，退出码为 1。
- 服务端在标准输出上除协议消息外不写入任何其他字节。

## 服务端能力声明与位置编码

对 `initialize` 请求的响应如下：

```json
{
  "capabilities": {
    "positionEncoding": "utf-16",
    "textDocumentSync": { "openClose": true, "change": 1 },
    "codeActionProvider": { "codeActionKinds": ["quickfix"] },
    "hoverProvider": true,
    "completionProvider": { "triggerCharacters": ["."] },
    "semanticTokensProvider": {
      "legend": {
        "tokenTypes": ["comment", "string", "regexp", "number", "operator", "keyword", "function", "method", "variable", "parameter", "property", "event", "namespace", "type"],
        "tokenModifiers": ["declaration", "readonly", "defaultLibrary"]
      },
      "full": true
    },
    "definitionProvider": true,
    "referencesProvider": true,
    "renameProvider": { "prepareProvider": true },
    "documentFormattingProvider": true,
    "workspace": { "workspaceFolders": { "supported": true, "changeNotifications": true } }
  },
  "serverInfo": { "name": "cotl", "version": "VERSION" }
}
```

源码位置以从 0 起算的行号与行内 UTF-16 代码单元（code unit）偏移量表示，所有 LSP 客户端均支持该编码。换行符支持 `\n`（LF）、`\r\n`（CRLF）或单独的 `\r`（CR）。服务端绝不返回超出当前行尾的列偏移：落在 `\r` 与紧随其后的 `\n` 之间的位置视为该行行尾。客户端传入的位置若超出某行行尾，按该行行尾处理；若落在多单元字符内部，按该字符起始位置处理；若行号超出末行，按全文末尾处理。

## 文档生命周期与同步

- `textDocument/didOpen` 注册打开的文档及初始文本，`textDocument/didChange` 全量替换文档文本，`textDocument/didClose` 关闭文档。文档关闭后，服务端向该 URI 发布空诊断列表以清除已有诊断。
- 处理文档变更时，服务端取 `contentChanges` 数组中最后一个未携带 `range` 字段的条目作为最新全文；凡是带有 `range` 的增量变更条目一律忽略，因为服务端已声明采用全量文档同步（`change: 1`）。
- 针对未打开文档发起的任何查询请求均返回空结果：无快速修复、无语义 token、悬停提示与跳转到定义返回 `null`、代码补全无候选项、查找引用无结果；对它发起的重命名会被拒绝。
- **编辑器已打开的工作区目录**取自 `initialize` 的 `workspaceFolders`；该字段未给出列表时，取 `rootUri` 指向的那一个目录。`workspace/didChangeWorkspaceFolders` 通知用于增删目录。URI 的 scheme 不是 `file`、或者指明了 `localhost` 以外主机的目录一律忽略；同一个目录被列出两次，只算一个。
- 当文档 URI 的 scheme 为 `file` 时，其文件路径确定了所在目录：文档通过 `use` 引用的文件以及首行声明的挂载点/能力包文件均相对于该目录查找。其他 scheme 的文档没有所属目录，上述关联外部文件均视为不存在。
- 文档引用的其他文件默认从磁盘读取；但如果被引用的文件本身也是编辑器中已打开的文档，则直接读取编辑器内存中的当前文本。
- **服务端为文档从磁盘读取的范围**：不超过 16 MiB 的普通文件，这也是单条消息里一份文档本身的上限。适用于文档通过 `use` 引入的文件，以及首行声明的挂载点定义文件与能力包文件。目录、管道和设备一律不打开：读管道会一直等到有人往里写，设备则可能没有尽头。点名这类对象的那一行，诊断项的原因写作 `it is no file`；点名超长文件的那一行，则说明该文件超过了服务端读取单个文件的上限。
- 每次打开文档或修改文本后，服务端都会重新解析该文档并附带文档版本号发布最新诊断；同时，所有通过 `use` 引用了该变更文档的其他已打开文档也会一并重新解析并更新诊断。若同一份文档在待处理队列中积压了多次变更，服务端仅解析最新的一次。

## 诊断信息（Diagnostics）

服务端通过 `textDocument/publishDiagnostics` 推送诊断，每条检查发现的问题对应一条 LSP 诊断：

| 诊断字段 | 数据来源与映射规则 |
|---|---|
| `range` | 问题在源码中的起始位置至结束位置 |
| `severity` | 错误（error）为 `1`，警告（warning）为 `2` |
| `code` | 问题错误码，如 `no_action` |
| `source` | 固定为 `cotl` |
| `message` | 问题主消息；若问题附带提示或相近候选名，则各自另起一行追加：`hint: ` 加提示内容，`nearest: ` 加以英文逗号分隔的最相近名称列表 |

文档按首行声明的挂载点进行解析（见[文件级挂载点声明](files.md#文件级挂载点声明place)），未声明挂载点时默认按 `run` 解析。若首行指定了工具无法识别或加载的挂载点及能力包，同样作为该文档的诊断项返回，行为与 `cotl check` 一致。

## 快速修复（Code Action）

客户端请求 `textDocument/codeAction` 时，凡是附带修复方案（fix）且源码区间与请求区间存在交集或相接的诊断项，服务端都会为其返回一项对应的操作：

| 操作字段 | 取值说明 |
|---|---|
| `title` | `fix: ` 拼接修复替换文本；当替换文本为空（即直接删去原片段）时为 `fix: take it out`；当替换文本仅为一个换行符时为 `fix: a line feed` |
| `kind` | `quickfix` |
| `diagnostics` | 关联的该条诊断对象 |
| `isPreferred` | 针对错误（error）的修复设为 `true` |
| `edit` | `changes` 映射，包含针对当前文档 URI 的单次编辑：替换区间为该诊断项的范围，新文本为修复文本 |

诊断项 `missing_case` 不附带 fix，因为缺的那种怎样处理要由作者决定。它写明了缺哪些值时，对应的操作会在 `match` 的最后一支之后写出这些分支的开头；右花括号单独占一行时，每一支也各占一行。用作值时写成 `renamed =>`，补上内容之前仍会报错；用作步骤时写成 `renamed { }`。`title` 为 ``add the part `renamed` `` 或 `add the 3 parts that are missing`，`isPreferred` 为 `false`。

## 语义 token（Semantic Tokens）

`textDocument/semanticTokens/full` 按源码顺序返回文档的全部语义标记，每项按 LSP 规范编码为五个整数。跨越多行的标记（例如多行字符串）会按行切分，每一行各自作为一个独立的 token 返回。

| 前端解析器识别出的语法/语义元素 | Token 类型（Type） | 修饰符（Modifiers） |
|---|---|---|
| 注释 | `comment` | |
| 字符串字面量；对于插值字符串，为其引号及其中非插值的纯文本部分 | `string` | |
| 正则表达式字面量 | `regexp` | |
| 数值、时长字面量 | `number` | |
| 运算符，如 `+`、`==`、`??` 与 `=>` | `operator` | |
| 语言关键字（仅在被解析为关键字的语法位置） | `keyword` | |
| 语言内置函数 | `function` | `defaultLibrary` |
| 当前文件或所引入文件中定义的函数、声明的记录；事件的响应函数（answer） | `function` | 在定义处带 `declaration` |
| 宿主动作 | `method` | `defaultLibrary` |
| 当前文件或所引入文件中定义的动作 | `method` | 在定义处带 `declaration` |
| 宿主事实（fact）；内置上下文变量 `event` 与 `failed` | `variable` | `readonly`、`defaultLibrary` |
| 文件中的 `let` 常量 | `variable` | `readonly`；在定义处带 `declaration` |
| `keep` 状态变量；步骤或表达式中绑定的局部变量 | `variable` | 在定义处带 `declaration` |
| 形式参数；调用处显式书写的具名实参名（如 `within=`） | `parameter` | 在签名头部带 `declaration` |
| 标识符后的字段名；记录（record）的键名 | `property` | |
| 规则头部的事件名；`lines` 后声明的事件名 | `event` | |
| 当前文件为 `use` 引入文件绑定的别名；挂载点名称 | `namespace` | 在 `as` 后带 `declaration` |
| 参数的类型，以及声明的记录中字段的类型 | `type` | |

前端解析器未能查找到的未知标识符不生成 token；括号、逗号与单独的 `=` 号也不生成 token。若文档包含语法错误，服务端仅返回成功解析部分的语义标记。

## 悬停提示（Hover）

`textDocument/hover` 根据请求位置处的语法元素返回对应说明：

- 语言内置函数：返回 `cotl describe function NAME` 打印的内容。
- 宿主的事实、动作或事件：返回 `cotl describe place` 为该条目打印的内容。对于[成族的事实](packs.md#能力包pack规范)中的名称（如 `var.file`），返回为这一族打印的内容。
- 当前文件中定义的函数、动作、`let` 常量或 `keep` 状态变量：返回源码中书写的声明签名头部，以及紧邻其上方的注释行。声明的记录（包括把它的名称用作类型之处）返回源码中的整段声明与这些注释行。
- 其他任何内容：返回 `null`。

响应对象包含 Markdown 格式的 `contents` 字段以及该标识符所在的 `range`。首行声明签名以围栏代码块包裹（摘自当前文件的声明标注为 `cotl`，其余标注为 `text`），注释或说明文本紧随代码块之后。

## 代码补全（Completion）

`textDocument/completion` 根据请求位置前方紧邻的上下文返回候选名称：

- 位于“标识符 + 点号”（如 `proc.`）之后时：返回宿主名称中以该前缀开头的下一级词段，去重后每项出现一次（如 `run`、`read`、`start`）。成族的事实对任何单词都有对应的名称，因此不为 `*` 的位置提供候选：`*` 之前的各段照常列出，类别为后接点号的前缀词段；在 `var.` 之后，`var.*` 这一族不提供任何候选项。
- 其他位置：返回宿主名称的首段词、语言内置函数、当前文档定义的函数、声明的记录、动作、`let` 常量与 `keep` 状态变量、为所引入文件绑定的模块别名，以及包裹当前位置的函数、动作或规则体内位于该位置上方的局部绑定名。

每个补全项包含 `label`、`kind`，若该名称本身已是完整符号，还在 `detail` 中附带其声明签名。`kind` 采用 LSP 标准分类：动作为 `Method`，函数为 `Function`，宿主事实与步骤局部变量为 `Variable`，事件为 `Event`，`let` 常量为 `Constant`，后接点号的前缀词段与引入文件别名为 `Module`。编辑器客户端负责根据用户已键入的前缀筛选候选项。

## 跳转到定义（Definition）

`textDocument/definition` 针对请求位置返回一个位置对象（location），即某份文本的 URI 与该名称定义处的范围；没有可跳转的定义时返回 `null`。

| 请求位置上是 | 返回的位置 |
|---|---|
| 当前文档定义的函数、声明的记录（含用作类型之处）、动作、`let` 常量或持久状态变量 | 定义它的那一项里的名称 |
| 参数，或调用当前文档的函数、动作时写下的具名实参名 | 声明头部里的该参数 |
| 示例所给记录里的键名（带不带引号均可），且它指向某个参数或持久状态变量 | 声明头部里的该参数，或该持久状态变量的名称 |
| 步骤或表达式内的局部绑定名 | 它的绑定处：`let` 之后、循环或查找表达式里、`as` 之后，或 `=>` 之前 |
| 当前文档为所引入文件起的模块别名 | `as` 之后的那个名称 |
| 被引入文件的函数、声明的记录（含用作类型之处）、动作或 `let` 常量，例如 `ver.parse` 里的 `parse` | 它在那份文件里的名称 |
| 调用被引入文件的函数、动作时写下的具名实参名 | 那份文件声明头部里的该参数 |
| `use` 语句里的路径 | 该路径所指文件的开头 |
| 名称的定义处本身 | 该处 |
| 其他任何内容：宿主或语言内置的名称、语言关键字、字段、解析不到的名称 | `null` |

- 请求位置落在名称内部、紧贴它的第一个字符之前，或紧跟它的最后一个字符之后，都算落在该名称上。
- 同一个块里对同一名称绑定两次时，每处引用指向它之前最近的一次绑定。文件把同一个名称定义两次属于该文件的错误，此时以第一次定义为准。
- **示例所给的记录**，其键名指向它赋值的对象。紧跟在某个动作之后的示例，其字面量记录里的键名指向该动作的同名参数。对任何示例，键名若不指向这样的参数，则指向文件中同名的持久状态变量。带引号的键名同样如此，前提是引号之间只有这个名称本身：此时名称即引号之间的那一段。其余键名都是字段；不是直接写在示例所给位置上的记录，其键名也一律是字段。
- 被引入的文件按当前文档读取它的方式读取：相对于文档所在目录查找；若它本身是已打开的文档，则以编辑器内存中的文本为准。它的 URI 取该文档的 URI，否则为 `file://` 加上该文件的路径：文件位于编辑器已打开的某个目录之下时，取编辑器所给目录名之下的路径，否则取工具识别该文件所用的名称。读不到的文件返回 `null`。
- 磁盘上的文件按编辑器持有它的样子定位：文件开头的 U+FEFF（BOM）不算作它的字符。
- 被引入文件中以 `_` 开头的名称归该文件私有，返回 `null`。

## 查找引用（References）

`textDocument/references` 针对请求位置返回与该处名称指向同一定义的全部位置：结果是一个列表，请求位置上不是文件定义的名称时为空列表。除非 `context.includeDeclaration` 为 `false`，定义处本身也在其中。

- **在定义该名称的文本里，** 指向它的每一处，包括示例所给记录里的键名。
- **在其他文本里，** 前提是引入该文本的文件能够引用这个名称：不以 `_` 开头的函数、声明的记录、动作或 `let` 常量，以及这类函数或动作声明头部的参数。这些文本包括其他已打开的文档，以及编辑器已打开工作区目录中文件名以 `.cotl` 结尾的文件。只有当某份文本的 `use` 语句引入的正是定义该名称的文件时，才会在其中查找。
- **目录的遍历方式。** 自顶向下逐层遍历，每个目录先于它的子目录。名称以点号开头的条目一律跳过。指向目录的符号链接不进入。指向文件的符号链接按它所指的文件读取，经多条路径到达的同一份文件只读一次。文件一律以编辑器所给目录名之下的路径命名，不论这条路径中途经过哪些符号链接。名称不是合法 UTF-8 的条目照样计数，但不会据此读到任何文件。带有 `CACHEDIR.TAG` 文件（不超过 4,096 字节，且其开头符合 Cache Directory Tagging Specification 规定的签名）从而声明自己是缓存的目录不进入，cargo 的 `target` 目录即属此类；名为 `node_modules` 的目录同样不进入。编辑器直接打开的目录不受这两条限制。目录中的文件按其自身首行声明的挂载点读取，与它作为文档打开时一致，而不是按定义该名称的文本所在的挂载点读取。超过自身挂载点单文件上限的文件在该挂载点下本就报错，无论是否打开，其中都找不到任何名称。同一请求内，首行声明同一挂载点（按名称，或按首行点名的文件）的各个文件共用一次构建的结果，不论各自以何种路径写出。单次请求最多查看 100,000 个目录条目，最多读取 16 MiB 的 cotl 文件，最多构建 32 个挂载点；单个文件的字节数超过单次请求的读取总量时直接跳过。超出时，响应仍包含已找到的结果，并在响应之前由服务端发出类型为 2（警告）的 `window/showMessage`，说明此范围之外的文件未被查看。
- 位于这些目录之外的文件即使引入了该文件，也不在查找范围内；目录里指向这类文件的符号链接，算作目录内的文件。编辑器未打开任何目录时，查找范围仅限已打开的文档。
- 位置按文本分组排列：定义该名称的文本在前，随后是已打开的文档，再后是按发现顺序排列的目录内文件；同一文本内按出现顺序排列。

## 重命名（Rename）

`textDocument/prepareRename` 针对请求位置作答：该处是文件定义的名称时，返回它的 `range`，并以其文本作为 `placeholder`；否则返回 `null`。

`textDocument/rename` 携带 `newName`，针对请求位置返回一组编辑，把新名称写到该名称的[每一处引用](#查找引用references)（含定义处）：结果为 `changes`，按每份文本的 URI 给出编辑列表，每条编辑即一处的范围与新名称。新名称与原名称相同时，返回空的编辑集合。

以下情况请求被拒绝，返回错误码 `-32803`：

| 情形 | 消息 |
|---|---|
| 请求位置上不是文件定义的名称 | `no name that a file gives stands there` |
| 新名称不是由字母 a 到 z、数字与 `_` 组成且不以数字开头的单个词 | `` `NEW` is no name: `` 及名称的书写规则 |
| 定义该名称的文本，或引入了它的某份文本，含有前端解析器放弃解析的片段 | 说明 FILE 存在语法错误期间不做任何重命名 |
| 将被改动的某份文本会超过单个文件的字节数上限 | `` `NEW` cannot be the name: with it, FILE is longer than the `` N `` bytes that are read of a file `` |
| 将被改动的某份文本的语义标记会发生变化 | `` `NEW` cannot be the name: with it, FILE:LINE:COLUMN reads in another way `` |
| 将被改动的某份文本会多出一条原先没有的诊断项 | `` `NEW` cannot be the name: FILE:LINE:COLUMN: `` 及第一条这样的诊断项的消息 |
| 将被改动的某份文本会少掉一条原有的诊断项 | `` `NEW` cannot be the name: with it, this is found no more at FILE:LINE:COLUMN: `` 及第一条这样的诊断项的消息 |
| 有一处会指向别的定义：在定义该名称的文本里，原先并不指向它的某一处；在引入了该文本的某份文本里，指向该文件内某个定义的某一处 | `` `NEW` cannot be the name: with it, FILE:LINE:COLUMN names something else `` |

- **作答前先按改名后的样子重读文本。** 对每份将被改动的文本，服务端求出新文本的语义标记，并与现有文本的语义标记逐一比对（位置按其之前的编辑平移）：数量相同、类别相同、每个名称指向的定义处相同。它还按 `cotl check` 的方式求出新文本的诊断项（文本引入的文件若也被改动，则换用其新文本），并以同样方式比对：数量相同，错误码、严重级别与位置逐条对应，先后顺序不论。因此以下新名称都会被拒绝：在某一处会被读成语言关键字的；在某处与其定义处之间已被另一个绑定占用的；会让宿主或语言内置的名称被误认作它的；以及文件里已经定义过的。少掉一条诊断项与多出一条同样构成拒绝的理由：原先不成立的示例改名后成立了，说明这份文件算出的结果变了。
- **谁指向它，以及引入该文件的文本指向什么。** 在定义该名称的新文本里，指向它的位置恰好是被改写的那些位置，不多不少：一个带引号的键名如果原本就写着新名称，改名后就会指向它。在引入了该文本的每份文本里，无论是否被改动，指向该文件内某个定义的每一处，改名后仍指向同一个定义。所以，如果某份文本原先向该文件索取新名称而落空，改名后却会得到被改名的那一项，重命名就会被拒绝，哪怕这份文本一个字都不用改。
- **含有被放弃解析片段的文本**会使重命名被拒绝，只要它是定义该名称的文本，或者引入了它：那一段里的名称会保持原样，而里面到底有没有这个名称，无从得知。
- **看不到的部分。** 已打开目录之外用到该名称的文件仍保留旧名称，`cotl check` 会在那份文件上报出。目录内容超出单次查看上限时，服务端与查找引用时一样发出警告。定义该名称的文件不在编辑器已打开的任何目录之下，而该名称又可能被引入它的文件引用时，服务端没有为它遍历任何目录：此时在返回编辑之前发出类型为 2 的 `window/showMessage`，说明只改写了已打开的文档。带转义写法的带引号键名，以及计算得出的记录，都无法判定它们指向什么。
- `FILE` 为文本名称的最后一段；行号与列号均从 1 起算：按改名后的文本计，而对会少掉的诊断项，按现有文本计。新名称超过 80 个字符时，消息里只显示前 80 个。

## 格式化（Formatting）

`textDocument/formatting` 的响应是把文档改写为 [`cotl fmt` 规范格式](formatting.md)所需的编辑：一个只含一条编辑的列表，或一个空列表。

- **这条编辑**覆盖文档中发生变化的那些行。其范围从文档与格式化结果第一个不相同的行的行首开始，到最后一个不相同的行之后那一行的行首（或文档末尾）结束，其文本是格式化结果位于这两处之间的各行。因此范围的两端都不会落在行内，也不会落在回车与换行符之间。
- **空列表**用于以下情形：文档已符合规范格式、文档有语法错误，或文档未打开。错误的具体内容见该文档的诊断项。
- 不读取 `options`：这套格式没有可配置项。
- 不格式化文档的局部，也不在输入过程中格式化：`textDocument/rangeFormatting` 与 `textDocument/onTypeFormatting` 不予应答。
- 若文档的格式化结果会超过文件大小上限，服务端以错误码 `-32803` 应答，并在消息中说明原因，文档保持原样：该文档的诊断项对此无话可说。
- 若服务端发现自己写出的内容与文档的含义不一致（这是服务端自身的缺陷），则以错误码 `-32603` 应答，文档保持原样。

## tree-sitter 语法定义

- 语法名称为 `cotl`，根作用域为 `source.cotl`，对应文件后缀为 `.cotl`，语法树根节点为 `file`。
- 完整解析[语法](syntax.md)一页所定义的文法。凡是单靠向前看一个词元无法判定的上下文结构，均由外部词法扫描器（scanner）发出零长度词元辅助判定：终结顶层声明项、步骤或值头部 `let` 绑定的行尾（即下一个非空行不再延续上一行表达式的位置）；在标识符与 `in` 之前作为语言关键字解析的 `each`、`any`、`all`、`count` 与 `first`；以及位于 `wait` 之后且同行后续仍有内容时作为语言关键字解析的 `until`。其余所有可兼作标识符的词，在语法规则命中的位置解析为语言关键字，在其他位置解析为普通标识符。
- 凡是前端解析器判定符合语法的源码文本，均可生成无错误节点的语法树；唯一例外是包含空字符 `U+0000` 的文本——tree-sitter 生成的词法分析器会将 `U+0000` 当作输入结束符处理。
- 查询文件 `highlights.scm` 使用 Neovim 识别的标准捕获名（captures）标注语法树节点：

  | 捕获名（Capture） | 标注对象 |
  |---|---|
  | `@comment` | 注释 |
  | `@string`、`@string.escape`、`@string.regexp` | 普通字符串与插值字符串；字符串内的转义序列（含 `{{` 与 `}}`）；正则表达式字面量 |
  | `@number`、`@boolean`、`@constant.builtin` | 数值与时长；`true` 与 `false`；`none` |
  | `@keyword`，以及 `@keyword.function`、`@keyword.import`、`@keyword.conditional`、`@keyword.repeat`、`@keyword.return`、`@keyword.exception`、`@keyword.operator` | 按职责细分的语言关键字 |
  | `@operator`、`@punctuation.bracket`、`@punctuation.delimiter`、`@punctuation.special` | 运算符；括号；逗号、点号、冒号与分号；插值字符串中内嵌表达式的花括号 |
  | `@function`、`@function.call` | 函数或动作定义处的名称；步骤开头的调用名称与函数调用处的函数名 |
  | `@variable`、`@variable.parameter`、`@property` | 普通标识符；形式参数与具名实参名；标识符后的字段名与记录键名 |
  | `@type.builtin`、`@type`、`@type.definition` | 参数或字段的类型：依次为语言自身的类型、声明的记录；以及声明记录之处的名称 |
  | `@module`、`@label` | 引入文件的模块别名与挂载点名称；规则头部的事件名与 `lines` 后的事件名 |

- 在合法语法文本中，被捕获为各类 keyword、`@boolean` 或 `@constant.builtin` 的词，与前端解析器标记为语言关键字的位置完全吻合；`@type.builtin`（类型）、`@comment`（注释）以及 `@string.regexp`（正则表达式）也与前端解析器的标记一一对应。
- 静态语法规则不感知宿主挂载点：凡是位于步骤起始处的名称均视为调用，后接圆括号的名称均视为函数；宿主环境中是否真实存在该动作或函数，交由语言服务器判定。
- 注入查询文件 `injections.scm` 在编辑器装有 `regex` 语法规则时，将正则表达式字面量的内容交由 `regex` 语法高亮处理。

## TextMate 语法定义

- 单个 JSON 文件 `cotl.tmLanguage.json`，根作用域为 `source.cotl`。其匹配规则采用 Oniguruma 正则语法编写（所有支持 TextMate 语法格式的编辑器均使用该引擎）。
- 作用域（Scope）映射如下：

  | 作用域名称（Scope） | 标注对象 |
  |---|---|
  | `comment.line.number-sign.cotl` | 注释 |
  | `string.quoted.double.cotl`、`string.quoted.single.cotl`、`string.interpolated.cotl` | 双引号字符串、单引号字符串与插值字符串 |
  | `constant.character.escape.cotl`、`invalid.illegal.escape.cotl` | 字符串中的合法转义序列，以及后接非法转义字符的反斜杠 |
  | `meta.embedded.line.cotl`，配对 `punctuation.section.embedded.begin.cotl` 与 `…end.cotl` | 插值字符串内的表达式及其起止花括号 |
  | `string.regexp.cotl` | 正则表达式字面量 |
  | `constant.numeric.cotl`、`constant.language.cotl` | 数值与时长；`true`、`false` 与 `none` |
  | `keyword.control.cotl`、`keyword.other.cotl`、`keyword.operator.word.cotl` | 语言关键字：步骤控制与分支选择关键字；顶层条目、规则与绑定关键字；比较运算关键字 |
  | `keyword.operator.cotl` | 运算符符号 |
  | `storage.type.function.cotl`、`entity.name.function.cotl` | 名称前的 `fn` 与 `action` 关键字及所定义的名称；同时包含函数调用处的函数名 |
  | `entity.name.namespace.cotl` | 挂载点名称 |
  | `support.type.cotl`、`entity.name.type.cotl` | 参数或字段的类型：前者为语言自身的类型，后者为声明的记录；声明之处的名称同为后者，它前面的 `record` 为 `storage.type.cotl` |

- 绝不可用作标识符的保留关键字，除紧跟在点号之后或紧邻记录键名冒号之前外，在其余任何位置均标记为语言关键字。依赖语法上下文的关键字则仅在单行特征足以判别时标记为关键字：位于行首且后接对应声明体内容的顶层条目起始词；位于行首或 `{`、`;` 之后且后方不接点号的步骤起始词；`wait` 之后的 `until`；后接标识符与 `in` 的 `each`、`any`、`all`、`count` 与 `first`；后接表达式值的 `take`、`concurrent` 与 `parallel`；同行 `retry` 之后的 `wait`；`place` 声明行上的 `pack` 与 `lines`；以及函数或动作形参列表中的类型名。若上述词后接 `=` 进行赋值或站在冒号之前，则识别为普通名称。
- TextMate 引擎逐行扫描，因此当判定一个词所需的内容在另一行时，结果会与解析器不同。以 `take`、`concurrent` 或 `parallel` 加表达式值开头的行，都会被当作 `each` 表达式的跨行子句着色，即便上方并没有 `each`、该行实际是一次普通调用。按位置判定的关键字，若用来判定它的内容在下一行，就按普通名称着色；从下一行才开始的形参列表，其中的类型也认不出。点号位于上一行行尾时，下一行的首个词按它在别处的含义着色，而在括号内部它其实是名称。步骤中以 `example` 加一个值开头的行会被当作一条示例；`given` 只有与 `example` 同在一行时才算关键字。
- 在校验脚本所覆盖的其余全部测试文本中，该语法文件标记的关键字、类型、注释与正则表达式均与前端解析器的标记结果完全一致。
- `vscode` 目录按 VS Code 语法扩展的标准结构存放该文件：包含注册语言及关联后缀的 `package.json`，以及定义注释符号和括号配对的 `language-configuration.json`。LSP 客户端位于同一目录中。

## 高亮查询文件的派生副本

- `highlights.scm` 只手写维护一份源文件。`queries.py` 脚本从它自动生成 Zed 扩展所用的高亮查询文件以及 Emacs 主模式中的高亮规则列表，并从 `injections.scm` 生成 Zed 的注入查询文件。派生副本禁止手工修改。
- 当两条模式同时匹配同一语法树节点时，排在后面的模式优先生效：Neovim、Zed 与 Emacs 均遵循这一语义（Emacs 规则按模式顺序逐条附带 `:override t`）。
- 生成 Zed 查询文件时，对三处捕获名做了转换：剔除 `@spell`；将 `@string.regexp` 改为 `@string.regex`；将 `@module` 改为双捕获 `@variable @namespace`（同一节点带有两个捕获名时，若主题支持右侧名称则优先采用右侧，否则回退至左侧）。对于带点号的细分捕获名，若当前主题未定义子名称，Zed 会自动回退匹配点号前的主名称，因此其余捕获名保持原样。
- 生成 Emacs 高亮规则时，每个捕获名对应一个内置 face，每条模式归属到相应的语法特性（feature），由 Emacs 的高亮等级（level）控制启用范围：

  | 捕获名（Capture） | Emacs Face | 所属特性（Feature） | 等级（Level） |
  |---|---|---|---:|
  | `@comment` | `font-lock-comment-face` | `comment` | 1 |
  | `@function` | `font-lock-function-name-face` | `definition` | 1 |
  | `@keyword` 及所有 `@keyword.…` | `font-lock-keyword-face` | `keyword` | 2 |
  | `@string`；`@string.regexp` | `font-lock-string-face`；`font-lock-regexp-face` | `string` | 2 |
  | `@type.builtin` | `font-lock-type-face` | `type` | 2 |
  | `@boolean`、`@constant.builtin`、`@module`、`@label` | `font-lock-constant-face` | `constant` | 3 |
  | `@string.escape` | `font-lock-escape-face` | `escape-sequence` | 3 |
  | `@number` | `font-lock-number-face` | `number` | 3 |
  | `@punctuation.special` | `font-lock-misc-punctuation-face` | `string-interpolation` | 3 |
  | `@punctuation.bracket`；`@punctuation.delimiter` | `font-lock-bracket-face`；`font-lock-delimiter-face` | `bracket`；`delimiter` | 4 |
  | `@function.call` | `font-lock-function-call-face` | `function` | 4 |
  | `@operator` | `font-lock-operator-face` | `operator` | 4 |
  | `@property` | `font-lock-property-use-face` | `property` | 4 |
  | `@variable`；`@variable.parameter` | `font-lock-variable-use-face`；`font-lock-variable-name-face` | `variable` | 4 |

  `@spell` 同样剔除。

## VS Code 客户端扩展

- `vscode` 目录本身就是一个可直接加载的扩展：包含 `package.json`、首次打开 cotl 文件时由 VS Code 激活的入口文件 `extension.js`，以及实现 LSP 客户端逻辑的 `client.js`。代码仅调用 `vscode` 模块与 Node.js 标准库，不依赖任何外部包，也无需任何打包构建步骤——目录即扩展。`package.json` 按扩展商店对发布者标识仅允许字母、数字与连字符的格式要求，将发布者标识符设为 `nowazhu`，并将项目维护者列为作者。
- **可执行程序路径**由 `cotl.path` 配置项指定，未配置时默认查找系统 `PATH` 上的 `cotl`；配置值不是字符串或为空字符串时，同样视为未配置。客户端仅传入单个子命令参数 `lsp` 启动进程，且工作目录为编辑器自身运行所在的位置，而非当前打开的工作区目录。该配置项的作用域设为 `machine`：仅允许在用户本机或远程主机级别设置，工作区目录无权覆盖。
- **文档同步。** 对于语言类型为 `cotl` 且属于本地磁盘文件或尚未保存的新建缓冲区的打开文档（即 URI scheme 为 `file` 或 `untitled`），客户端向服务端同步其打开事件、携带完整文本的每次编辑变更，以及关闭事件。保存文件不会改变内存文本，因此不向服务端发送通知。服务端启动完成之前就已关闭的文档，不再告知服务端。属于其他 scheme 的文档（例如编辑器差异对比视图中展示的旧版本一侧）不予介入，向编辑器注册的各项语言功能也仅绑定在这两个 scheme 上。
- **诊断展示**严格对齐文档当前版本号：若收到针对旧版本的过期诊断，客户端直接丢弃。每条诊断保留原有的范围、严重级别、错误码，并将来源标记为 `cotl`。
- **向编辑器注册的功能**严格依据服务端握手时声明的能力：使用服务端返回的 token 类型与修饰符图例注册语义 token 提供器，注册悬停提示，按服务端指定的触发字符注册代码补全，将修复建议注册为 Quick Fix（携带对应编辑操作，且按服务端标记设置首选修复），并注册跳转到定义、查找引用、重命名与文档格式化。
- **已打开的工作区目录**在服务端启动时告知服务端，此后每次增删也随即告知。
- **服务端拒绝的重命名**按服务端给出的原话展示给用户，服务端通过 `window/showMessage` 发来的提示同样如此。
- **语义 token 刷新：** 文档本身发生修改时，编辑器会自动重新请求语义 token；若客户端收到了针对某个“已请求过语义 token 的当前版本”的新一轮诊断推送，说明该文档通过 `use` 引用的外部关联文件发生了变更，此时客户端会主动通知编辑器使当前语义 token 失效并重新拉取。
- 若编辑器已取消某次请求，随后才抵达的服务端响应将被直接丢弃，不再交付给编辑器。
- **服务端意外退出恢复：** 若语言服务器自行异常退出，客户端会自动重启进程并重新同步所有已打开文档，在 3 分钟窗口内最多自动重试 4 次。超出上限后仅弹出一次错误提示，后续可由用户执行 `cotl.restart` 命令（`"cotl: Restart the server"`）手动重启。若目标可执行文件根本无法启动，客户端仅报错一次（指明 `cotl.path` 配置项名称）且不再重试；配置值是非法的可执行文件路径时（例如其中含有零字节），按同样的方式处理。一旦用户修改了该配置项，客户端会立即尝试启动新配置指定的程序。服务端返回不符合协议格式的非法报文时（例如本应是对象的位置上是 `null`），客户端向它发送 SIGTERM，2 s 后仍未退出则发送 SIGKILL，并按服务端自行退出处理。
- **同一时刻只变更一次服务端进程：** 上一次变更尚未完成时到来的重启请求排队等候，因此任何时刻至多只有一个服务端进程在运行，客户端也不会遗漏自己启动的任何进程。扩展停用之后，不再启动任何服务端进程。
- **服务端的标准错误输出**按行写入编辑器的 `cotl` 输出面板，服务端每次退出的方式也写入其中。最后一行不以换行符结尾时，在服务端关闭标准错误输出时写入。
- **退出清理：** 扩展停用时，客户端依次发送 `shutdown` 与 `exit`；若服务端在 2 s 后仍未退出，客户端向它发送 SIGTERM；再过 2 s 仍未退出，则以进程无法忽略的 SIGKILL 终止它。
- 该扩展在未受信任的工作区（Untrusted Workspace）中同样保持启用：因为打开文件不会执行任何代码，且工作区目录无法篡改可执行程序路径。当编辑器连接远程主机（Remote）时，扩展随源码文件运行在远程主机一侧。在文件不位于磁盘上的虚拟工作区（Virtual Workspace）中，这些文件的文本仅由语法规则着色，客户端不向服务端同步它们；尚未保存过的新文档（`untitled`）仍照常同步。`package.json` 把对这类工作区的支持声明为 `limited`，并附上一句由编辑器展示的说明。
- **缩进：** cotl 文件的一级缩进是两个空格，与 [`cotl fmt`](formatting.md) 的输出一致。`package.json` 为这门语言把 `editor.tabSize` 设为 2 并开启 `editor.insertSpaces`；用户自己为这门语言做的设置优先。

## Zed 编辑器扩展

- `zed` 目录包含：注册 `cotl` 扩展名及其语言服务器的 `extension.toml`；定义 `.cotl` 文件后缀、脚本首行识别规则、注释符号、括号配对与 2 列缩进宽度的 `languages/cotl/config.toml`；以及同级目录下的六个查询文件——由脚本生成的 `highlights.scm` 与 `injections.scm`，加上手写的 `brackets.scm`、`indents.scm`、`outline.scm` 与 `overrides.scm`。
- **扩展代码** `src/lib.rs` 只负责一件事：声明如何启动语言服务器。可执行文件取项目关联 shell 的 `PATH` 中的 `cotl`；命令行参数优先读取设置中的 `lsp.cotl.binary.arguments`，未设置时默认为单个参数 `lsp`；环境变量继承项目 shell 的环境，并叠加 `lsp.cotl.binary.env` 中配置的键值。若该 `PATH` 中找不到 `cotl`，扩展会报错说明并提示对应的配置项名称。而当用户在设置中通过 `lsp.cotl.binary.path` 显式指定了可执行文件路径时，Zed 不会调用扩展代码，而是直接自行启动该程序（传入设置中配置的参数，未配置参数时则不传任何参数），因此这种情况下设置中也必须一并写明参数 `lsp`。
- 扩展代码依赖 Zed 官方要求带代码扩展必须引用的 `zed_extension_api` crate，由 Zed 在加载扩展时编译为 WebAssembly。该目录作为独立的 Cargo workspace 存在，不与 `cotl` 工具本体的任何模块混合构建。
- **语法加载。** Zed 要求从指定 Git 仓库的特定提交拉取并自行编译 tree-sitter 语法。仓库内的 `extension.toml` 默认不硬编码远程仓库地址；辅助脚本 `dev.py` 会将扩展输出到一个临时目录，自动把当前工作副本（checkout）及其所在提交写入配置作为语法源仓库，随后即可通过 Zed 的 `"install dev extension"` 直接加载该目录。
- **代码大纲（Outline）** 列出文件中的函数、声明的记录、动作、按监听事件归类的规则以及 `keep` 状态变量。**自动缩进** 在成对括号之间向内缩进一级。
- Zed 默认不请求语义 token，除非用户在设置中显式开启 `semantic_tokens`。未开启时，源码着色由 tree-sitter 语法规则完成，诊断、修复、悬停与补全则由语言服务器提供。

## Vim 语法高亮文件

- `vim` 目录遵循 Vim 标准运行时目录结构：`ftdetect/cotl.vim` 根据 `.cotl` 后缀或脚本首行（shebang）识别文件类型，`syntax/cotl.vim` 定义语法高亮规则，`ftplugin/cotl.vim` 配置注释格式，并把一级缩进设为两个空格；`g:cotl_recommended_style` 为 0 时，缩进保持用户在别处的设置。Neovim 可直接复用同一套文件。
- 该语法文件基于 Vim 原生正则规则实现了与 TextMate 语法完全一致的着色范围：注释、普通与插值字符串、正则表达式、数值、不可用作标识符的保留关键字，以及单行上下文足以分辨的上下文关键字。由于它同样按行匹配，与解析器不同的地方也和前文所述完全一致。
- 内部语法组均链接至所有 Vim 配色方案通用的标准高亮组：

  | 标准高亮组（Group） | 标注对象 |
  |---|---|
  | `Comment` | 注释 |
  | `String` | 普通字符串、插值字符串与正则表达式字面量 |
  | `SpecialChar`、`Error` | 字符串中的合法转义序列，以及后接非法转义字符的反斜杠 |
  | `Special` | 插值字符串中内嵌表达式的花括号 |
  | `Number`、`Constant` | 数值与时长；`true`、`false` 与 `none` |
  | `Statement`、`Keyword` | 语言关键字：步骤控制与分支选择关键字；顶层条目、规则与绑定关键字 |
  | `Operator` | 比较运算关键字与运算符符号 |
  | `Function` | `fn` 与 `action` 后的定义名称，以及函数调用处的函数名 |
  | `Identifier` | 挂载点名称 |
  | `Type` | 参数或字段的类型，以及声明的记录的名称 |

- 除上述单行扫描导致的唯一例外样本外，在校验测试集的全部文本中，该语法文件标记的关键字、类型、注释与正则表达式均与前端解析器的标记结果完全一致。
- Vim 本身未内置 LSP 客户端；用户只需在任意第三方 LSP 客户端插件中为 `cotl` 文件类型配置启动命令 `cotl lsp` 即可。

## Emacs 主模式（Major Mode）

- `emacs/cotl-ts-mode.el` 为单文件实现，提供主模式 `cotl-ts-mode`，适用于 Emacs 29.1 及更高版本（需将 tree-sitter 语法分析器编译放置到 Emacs 搜索语法分析器的路径下），自动关联 `.cotl` 后缀文件以及 `cotl` 脚本。
- 语法高亮规则复用上表列出的 face 与 feature 映射，对应的规则列表由 `queries.py` 自动生成并嵌入文件内标明起止边界的两行注释之间。对于带插值表达式的字符串节点，规则将原本填写固定 face 的位置替换为该主模式提供的一个自定义函数，仅对插值表达式两侧的字面文本片段赋予字符串 face——因为在 Emacs 中，直接赋给父节点的 face 会覆盖其内部所有子节点，而插值表达式本身并不是字符串字面量。
- 括号内的代码行相对外层括号向内缩进一级，缩进量由 `cotl-ts-mode-indent-offset` 控制（默认值为 `2`）。文件中的函数、声明的记录、动作与规则注册为 Imenu 结构化索引条目，同时支持按顶层条目快速前后跳转。
- 该模式向内置 LSP 客户端 Eglot 注册了语言服务器启动命令 `cotl lsp`，执行 `M-x eglot` 即可拉起服务。
