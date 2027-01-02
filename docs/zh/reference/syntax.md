---
title: "语法"
weight: 10
group: language
description: "cotl 的完整文法：行与步骤怎样结束，文本、名称和数字怎样书写，哪些写法会被拒绝。"
---

```text
file      = [ place ] { item }
place     = "place" ( word | text ) { "pack" text } [ "lines" name ]
item      = use | let | function | kept | action | rule | example | record
use       = "use" text "as" word [ "only" "[" [ text { "," text } [ "," ] ] "]" ]
let       = "let" word "=" value
function  = "fn" word "(" [ param { "," param } [ "," ] ] ")" ( "=" body | block )
kept      = "keep" word "=" value
action    = "action" word "(" [ param { "," param } [ "," ] ] ")" block
param     = word [ ":" type ] [ "=" value ]
type      = "text" | "int" | "num" | "duration" | "time" | "bool" | "bytes" | "list" | "words" | "record" | "any"
          | text { "|" text } | "[" type "]" | [ word "." ] word
record    = "record" word "{" member { "," member } [ "," ] "}"
          | "record" word "=" name "|" name { "|" name }
          | "record" word "=" "[" type "]"
member    = ( word | text ) ":" type [ "=" written ]
written   = text | [ "-" ] ( number | duration ) | bytes | "true" | "false" | "none"
          | "[" [ written { "," written } [ "," ] ] "]"
          | "{" [ ( word | text ) ":" written { "," ( word | text ) ":" written } [ "," ] ] "}"
rule      = "on" trigger { "," trigger } { modifier } [ "when" value ] ( block | "=>" value )
trigger   = name [ text | number | duration | bytes ]
modifier  = "held" duration | "every" duration
          | "mode" ( "single" | "restart" | "queue" [ number ] | "parallel" [ number ] )
example   = "example" ( value [ "given" assumed ] | assumed ) expected
assumed   = value | "{" [ entry { "," entry } [ "," ] ] "}"
entry     = ( word | text | name "(" fixed { "," fixed } [ "," ] ")" ) ":" outcome
outcome   = value | "fails" value | "{" [ inner { "," inner } [ "," ] ] "}"
inner     = ( word | text ) ":" outcome
fixed     = [ word "=" ] written
expected  = ( "gives" | "fails" ) value [ "keeps" value ] | "keeps" value

block     = "{" { step end } "}"
step      = call
          | "let" word "=" value
          | "set" word { "[" value "]" | "." word } ( "=" | "+=" ) value
          | "if" value block { "else" "if" value block } [ "else" block ]
          | "for" word "in" value [ "where" value ] [ "take" value ] block
          | "match" value "{" { arms ( block | "pass" ) end } "}"
          | "while" value block
          | "wait" value
          | "wait" "until" value "up" "to" value [ "else" ( block | "pass" ) ]
          | "defer" block
          | "return" value | "stop" | "break" | "continue" | "fail" value
call      = name [ value ] { word "=" value } [ "retry" value [ "wait" value ] ] [ each ]
            [ "as" word ] [ "else" ( block | "pass" ) ]
each      = "each" word "in" value [ "where" value ] [ "take" value ]
            [ ( "concurrent" | "parallel" ) value ]
end       = line-end | ";"

body      = { "let" word "=" value end } value
value     = "if" value "then" value "else" value | "match" value "{" { arms "=>" value end } "}" | or
arms      = "else" | name { "|" name } | written { "|" written }
or        = and { "or" and }
and       = not { "and" not }
not       = "not" not | test
test      = default [ compare default ]
compare   = "==" | "!=" | "<" | "<=" | ">" | ">=" | "in" | "not" "in" | "starts" | "ends" | "matches"
default   = sum { "??" sum }
sum       = product { ( "+" | "-" ) product }
product   = unary { ( "*" | "/" | "%" ) unary }
unary     = [ "-" ] piece
piece     = atom { "." word | "[" value "]" }
atom      = name
          | name "(" [ argument { "," argument } [ "," ] ] ")"
          | text | ftext | pattern | bytes | number | duration | "true" | "false" | "none"
          | "[" [ value { "," value } [ "," ] ] "]"
          | "[" value "for" word "in" value [ "where" value ] [ "take" value ] "]"
          | "{" [ field { "," field } [ "," ] ] "}"
          | "{" "(" value ")" ":" value "for" word "in" value [ "where" value ] [ "take" value ] "}"
          | ( "any" | "all" | "count" | "first" ) word "in" default [ "where" value ]
          | "(" body ")"
argument  = [ word "=" ] ( value | word "=>" value )
field     = ( word | text | "(" value ")" ) ":" value
name      = word { "." word }
word      = ( letter | "_" ) { letter | digit | "_" }
letter    = "a" … "z" | "A" … "Z"
digit     = "0" … "9"
digits    = digit { [ "_" ] digit }
number    = digits [ "." digits ]
          | "0x" sixteen { [ "_" ] sixteen } | "0o" eight { [ "_" ] eight } | "0b" two { [ "_" ] two }
sixteen   = digit | "a" … "f" | "A" … "F"
eight     = "0" … "7"
two       = "0" | "1"
duration  = digits [ "." digits ] ( "ms" | "s" | "m" | "h" | "d" )
text      = '"' characters '"' | "'" characters "'"
          | '"""' line-end characters '"""' | "'''" line-end characters "'''"
ftext     = "f" text
pattern   = "re" text
bytes     = "x" '"' { sixteen sixteen } '"'
```

## 行与换行

- **换行与语句边界。** 步骤、顶层声明项以及值表达式前导的 `let` 绑定，均在语法结构首次完整的行尾或显式分号 `;` 处结束。因此，值表达式在以下情形会自动跨行延续：行尾停在二元运算符、逗号或需要后续成分的关键字之后（即表达式尚未完整）；位于圆括号、方括号或花括号内部（括号内换行视为普通空白）；或者下一行以必须接左操作数的中缀运算符开头——包括 `+`、`*`、`/`、`%`、`??`、`and`、`or` 以及除 `not in` 之外的比较运算符（任何步骤、顶层声明或独立值表达式都不会以这些符号打头）。反之，以 `-` 或 `not` 开头的新行一律视为新语句，因为值表达式本身可以由二者作为一元前缀起始。带点的名称必须写在同一行内：点号之后的词与点号同行，点号也与它前面的成分同行，中间可以有空白，也可以没有。因此，以点号结尾的行意味着名称没有写完，解析器在点号处报错，并把下一行当作独立的一行来解析；在括号内部，名称各部分之间的换行同样视为普通空白。换到下一行书写的 `else` 仍归属上一行的步骤；动作调用若在后续行以命名参数（标识符加同一行上的 `=`，中间可有或无空格）、`retry`、`each` 或 `as` 开头，也自动视为同一调用的续行。以 `for` 开头的行始终解析为独立的循环步骤，正因如此，动作调用上的逐元素批量子句专门采用独立关键字 `each`。代码块末尾最后一个语句后的分隔符 `end` 可以省略。注释以 `#` 起始直至行尾。行以换行符结束，换行符之前可以有一个回车符。在引号字符串之外，其后不跟换行符的回车符属于语法错误，其 `fix` 为换行符：编辑器会在此处显示换行，而语言并不把它当作行尾。
- **末尾的逗号。** 闭合括号位于后面的行时，列表的最后一个元素、`only` 的最后一个名称、记录的最后一个字段、最后一个实参或形参之后可以有逗号。与闭合括号在同一行时属于 `syntax` 错误，`fix` 是删去它。

## 文本与模式

- **双引号字符串** 仅解析 `\"`、`\\`、`\n`、`\r`、`\t` 与 `\u{HEX}` 六种转义序列，不支持其他转义。
- **单引号字符串** 为原样字面字符串，不解析反斜杠转义，且内部不能包含单引号。若单引号字符串的内容完全由字面 `\n`、`\r` 或 `\t` 组成（如 `'\n'`），检查器会报 `raw_escape` 警告并附带改用双引号的 `hint`；包含更多字符的长字符串则不告警，以便直接书写正则表达式、其他语言代码片段或 Windows 路径。
- **插值字符串（`f"..."` 与 `f'...'`）** 由前缀字母 `f` 紧贴引号字符串构成，并将 `{VALUE}` 展开为表达式对应的文本形式；字面花括号写作 `{{` 与 `}}`。`f"..."` 支持与双引号字符串相同的转义序列；`f'...'` 与单引号字符串一样原样保留反斜杠，花括号之外不能包含单引号，适合书写 SVG、XML 与 JSON 等含有大量双引号的内容。花括号内部按完整值表达式语法解析，可自由嵌套单双引号字符串。若花括号内求值结果为列表、记录或 `none`，运行时将报错失败（需序列化复合结构时应显式调用 `json.text`）。`f'...'` 花括号之外的文字里有 `\n`、`\r` 或 `\t`，且其后不是字母、数字或下划线时，检查器报 `raw_escape` 警告；花括号里的值不在此列，`f'a: {join(xs, "\n")}'` 没有警告。`hint` 写明两种改法：要换行或制表符，用 `f"..."`；要反斜杠与字母本身，用 `f"...\\n..."` 或文本块 `f'''`。
- **正则字面量（`re"..."` / `re'...'`）** 由前缀 `re` 紧贴单引号或双引号字符串构成。引号内文本按原样交给正则引擎，仅用反斜杠保护紧随其后的引号字符：`\"` 不会提前闭合 `re"…"`，`\'` 也不会提前闭合单引号正则，二者在正则引擎中均还原为对应引号字符本身。由于合法正则表达式不可能以孤立反斜杠结尾，这一规则不会损失任何表达能力。
- **文本块（`"""`、`'''`、`f"""` 与 `f'''`）** 用于书写多行内容，代码的缩进不进入值。连续三个引号总是文本块的开头。反斜杠、转义序列与花括号的读法，与同种引号的单行写法相同，但没有 `raw_escape` 警告。
  - **边界。** 开头的三个引号之后、行尾之前只能有空格与制表符，正文从下一行开始。结尾的三个引号之前，同一行上只能有空格与制表符；其后可以接着写表达式的其余部分。正文的其他位置出现同样的三个引号，如 `hello"""`，是 `syntax` 错误，附带把它移到下一行的 `fix`，缩进取正文各行共有的空白；`hint` 写明要在正文里写三个双引号时用 `\"""`。
  - **边距。** 结尾引号之前的空白是边距。正文每一行都以它开头，空格与制表符逐个相同，不换算制表符的宽度；边距不属于值。缺少边距的行报 `syntax` 错误，位置指向该行。只含空白的行不受此约束，在值里是空行。
  - **值** 由去掉边距后的各行以 `\n` 连接而成，无论文件的行尾是 `\n` 还是 `\r\n`。最后一行之后没有换行；要让值以换行结尾，在结尾引号前留一个空行。没有正文时，值是 `""`。
  - **行尾未转义的 `\`** 在双引号的文本块里表示值在此处不换行：下一行去掉边距后直接接上。它必须紧贴行尾，其后有空格或制表符时是 `syntax` 错误，`fix` 是删去这些空白。行尾的 `\\` 是一个反斜杠，换行照常保留。正文的最后一行不能以这样的 `\` 结尾，`fix` 是删去它。
  - **花括号里的值** 须在一行内写完，较长的值先用 `let` 命名。
  - **多行的值按所在位置对齐。** 设某个 `{VALUE}` 之前，从值的这一行开头起只写了空格与制表符。这里的“一行”指去掉边距、接上以 `\` 结尾的前一行之后的结果。此时展开的文本按 `\n` 分成各段：第一段原样写出；从第二段起，每个不为空的段前面补上同样的空白，空的段不补。所以值中间的空行与值末尾的换行，都不会带来行尾空白。补上的空白与其他写出的文本一样，计入步数与文本长度上限。
  - **写错时。** 在同一行内结束的 `"""x"""`，当 `x` 不含 `"` 与 `\` 时，附带改为 `"x"` 的 `fix`。正文紧跟在开头引号之后时，附带另起一行的 `hint`。
- **多行字符串。** 普通单双引号字符串与插值字符串均允许直接跨越多行，行尾换行符与各行的缩进按源码原样保留；不需要保留缩进时使用文本块。正则字面量则必须在起始行内闭合。未闭合的字符串或正则字面量在起始引号处报 `syntax` 错误。
- **字节字面量（`x"…"`）** 用十六进制数字写出字节，两位一个字节，大小写均可：`x"89 50 4e 47"`。字节前后与字节之间都可以有空白，即空格、制表符与换行（`\n` 或 `\r\n`），同一字节的两位数字之间不可以。`x""` 是空的字节序列，引号内只有空白时也是。引号内有其他字符，或某个字节只有一位数字时，报 `syntax` 错误。`cotl fmt` 不改动引号内的内容。
- **单词与引号之间须留空格。** 只有 `f` 与 `re`（后接任意一种引号）以及 `x`（后接双引号）可以紧贴引号，其他单词紧贴引号时一律报 `syntax`。语言自身的关键字紧贴引号只可能是漏了空格，因此附带补一个空格的 `fix`，如 `then"a"` 改为 `then "a"`。其余单词有两种可能：调用动作时漏了空格，或者误用了其他语言的字符串前缀。因此 `b"hello"` 与 `r"\d+"` 没有 `fix`，由 `hint` 列出改法：补一个空格；`b"…"` 还可以写成 `utf8.encode("…")` 或 `x"…"`，`r"…"` 可以改用单引号或 `re`。`x'…'` 也没有 `fix`，由 `hint` 提示改用双引号。`re` 与 `x` 之后不能是三个引号。这样，日后的版本若让新的前缀像 `f` 一样紧贴引号，不会影响任何已有文件。

## 名称与数字

- **标识符名称** 仅允许使用大小写英文字母 `a`–`z`、十进制数字与下划线 `_`，不允许其他字符——这避免了视觉近似的同形异义字符混淆，且日后若有需要可无损放宽而不会破坏既有文件。字符串字面量与注释内部可包含任意 Unicode 字符。
- **数值与时长。** 不含小数点的是 64 位有符号整数 `int`，含小数点的是 64 位浮点数 `num`。数字用十进制书写；整数还可以写成十六进制（`0xff`）、八进制（`0o755`）或二进制（`0b1010`）。相邻两位数字之间可以用 `_` 隔开，例如 `1_000_000`、`0xffff_ffff`。无论用哪种进制，写出的数字都表示大小，正负号另写在前面：`0xffff_ffff_ffff_ffff` 超出 `int` 的范围，不能用来表示 `-1`。以 0 开头的十进制整数（如 `0755`）仍是 755，但会得到 `leading_zero` 警告，因为 shell 和 C 会把它读成八进制。时长由十进制数字紧跟单位（`ms`、`s`、`m`、`h`、`d`）构成。

## 保留字

- **全局保留字（绝不可用作标识符）：** `and`、`or`、`not`、`in`、`if`、`then`、`else`、`for`、`where`、`let`、`as`、`when`、`gives`、`starts`、`ends`、`matches`、`true`、`false`、`none` 与 `retry`。但紧跟在点号 `.` 之后的任何词都视为字段名（如 `event.as`）。
- **上下文关键字（按语法位置识别）。** 语法中的其余词汇仅在对应语法槽位充当关键字，在其他位置均可正常用作标识符（例如参数可命名为 `to`、`set` 或 `on`，宿主事实可命名为 `mode`）。有四处上下文边界由以下消歧规则固定：第一，在步骤起始位置，`set`、`wait`、`while`、`return`、`stop`、`break`、`continue`、`fail` 与 `defer` 固定识别为语言内置步骤关键字，因此同名的自定义动作无法在步骤中直接调用；不过文件仍可定义这些名称的动作供快捷键绑定或命令行调用，若同一文件内出现了以该词开头的步骤，则按语言关键字解析并触发 `step_word` 警告。第二，在动作调用的参数列表之后，若出现 `each` 后跟标识符与 `in`，则固定识别为该调用的逐元素批量子句（即使另起一行也会续接到上一行的调用上；由于 `in` 是全局保留字，不存在其他语法结构会以此打头）。第三，在值表达式起始位置，若 `any`、`all`、`count` 或 `first` 后紧跟标识符与 `in`，则固定识别为列表检索表达式。第四，`match` 之后紧接一个名称或写明的值，且该值之后是 `{` 时，它才是关键字。若这个值写作 `given`、`fails` 或 `keeps`，花括号里又是一条记录，那么它们是 `example` 的关键字，`match` 是名称：`example match keeps {n: 1}` 是动作 `match` 的一条示例。紧接着的是 `(`、`[`、`{`、`.`、运算符，或该位置上可以跟在值之后的词（例如 `take`）时，它是名称。因此文件里名叫 `match` 的函数、动作或名称不受影响。`fails` 只在 `example` 的第一个值或 `given` 的记录之后是关键字，`keeps` 只在 `example` 中它可以出现的位置上是关键字，二者在其他位置都可以用作名称。

## 被拒绝的写法与修复建议

下列来自其他语言的写法在读取文件时就会报错，错误信息会说明 cotl 中的写法。

| 其他语言的写法 | cotl 的写法 | 错误码 | `--fix` 能否改正 |
|---|---|---|---|
| `&&`、`\|\|`、`!x` | `and`、`or`、`not x` | `syntax` | 能 |
| `null`、`nil`、`None`、`undefined` | `none` | `no_fact` | 能 |
| `True`、`False` | `true`、`false` | `no_fact` | 能 |
| `def f(x)`、`function f(x)` | `fn f(x)` | `syntax` | 能 |
| `{a = 1}` | `{a: 1}` | `syntax` | 能 |
| `n += 1` | `set n += 1` | `syntax` | 能 |
| `x = 1` | `let x = 1`、`set x = 1` | `syntax` | 否 |
| `c ? a : b` | `if c then a else b` | `syntax` | 否 |
| `xs.len()` | `len(xs)` | `no_function` | 否 |
| `length(xs)`、`str(x)`、`parseInt(t)`、`JSON.parse(t)` | `len(xs)`、`text(x)`、`int(t)`、`json.parse(t)` | `no_function` | 能 |
| `t.startsWith("a")`、`contains(xs, x)` | `t starts "a"`、`x in xs` | `no_function` | 否 |
| `xs.map(x => x + 1)`、`xs.filter(x => x > 1)` | `[x + 1 for x in xs]`、`[x for x in xs where x > 1]` | `no_function` | 否 |
| `xs.push(x)` | `xs + [x]`、`set xs += [x]` | `no_function`、`no_action` | 否 |
| `"n: " + 1` | `f"n: {1}"` | `bad_kind` | 否 |
| `a & b`、`a << 2` | `bit.and(a, b)`、`bit.left(a, 2)` | `syntax` | 否 |
| `0X1F` | `0x1F` | `syntax` | 能 |
| `wait 5` | `wait 5s` | `bad_kind` | 否 |
| `struct a { }`、`interface a { }` | `record a { }` | `syntax` | 能 |
| `x: string`、`x: boolean`、`x: number` | `x: text`、`x: bool`、`x: num` | `syntax` | 能 |
| `xs: int[]`、`xs: list[int]` | `xs: [int]` | `syntax` | 能 |
| `x?: int`、`x: int?`、`x: int \| null` | `x: int = none` | `syntax` | 能 |
| `try { }` | `else { }`、`defer { }` | `syntax` | 否 |
| `throw "x"`、`raise "x"` | `fail "x"` | `syntax` | 否 |
| `import "x"` | `use "x.cotl" as x` | `syntax` | 否 |
| `let r = proc.read ["ls"]` | `proc.read ["ls"] as r` | `no_fact` | 否 |
| `proc.run "ls -l"` | `proc.run ["ls", "-l"]` | `bad_arguments` | 否 |
| `["sh", "-c", f"rm {t}"]` | `["sh", "-c", "rm \"$1\"", "sh", t]` | `shell_placeholder` | 否 |

- **外来语法报错与机械自动修复（`fix` / `hint`）。** 解析器遇到不符合上述语法的文本时，必须以 `syntax` 错误拒绝加载。若用户误写了其他主流语言表达同类语义的关键字或符号，诊断项必须直接附带可机械替换的 `fix`：`&&` 改为 `and`，`||` 改为 `or`，`!` 改为 `not`，`null` 与 `nil` 改为 `none`，`elif` 改为 `else if`，`True` 与 `False` 改为 `true` 与 `false`，`def` 与 `function` 改为 `fn`。遇到其他语言在列表或记录中展开的写法，如 `[0, ...xs]` 与 `{...r, b: 2}`（包括用 `..`、`*` 和 `**` 的写法），附带提示改用 `[0] + xs` 与 `merge(r, {b: 2})` 的 `hint`。列表推导误用圆括号 `(x for x in xs)`，或直接写成函数实参 `sum(x for x in xs)` 时，附带改为方括号的 `fix`。作为 `any`、`all`、`count`、`first` 的实参时除外：列表检索不带括号，因此只给出 `hint`，并在能从原文确定本意时写出对应的检索，例如将 `any(x > 0 for x in xs)` 提示为 `any x in xs where x > 0`。在 `else` 之后的代码块中，如果 `error`、`err`、`e`、`ex` 或 `exception` 是一个不存在的名称，附带提示改用 `failed` 的 `hint`；其后若跟着 `failed` 的字段，如 `error.message`，则附带直接改写为 `failed` 的 `fix`。遇到 `try`、`catch` 与 `finally` 时，附带提示改用步骤后 `else` 与 `defer` 的 `hint`。遇到漏写前置 `set` 的增量赋值 `NAME += VALUE`（含带下标或字段路径的左值，如 `counts[k] += 1`），附带补上 `set` 的 `fix`（即 `set counts[k] += 1`）；遇到其他复合赋值运算符（如 `n -= 1`），附带展开为完整赋值的 `fix`（即 `set n = n - 1`）。动作调用中若将 `retry` 写在了 `each` 或 `as` 之后，或将 `each` 写在了 `as` 之后，附带调整为标准语序的 `fix`。在动作调用的 `each` 槽位误写 `for`（包括另起一行书写但后接 `concurrent`、`parallel` 或 `as` 从而能明确归属上一行调用的情形），附带将 `for` 改为 `each` 的 `fix`；若某行 `for` 既缺少 `{` 代码块，又没有上述后续标记，则存在“漏写 `{` 的独立循环”与“上一行调用的批量子句”两种可能，诊断 `hint` 会同时列出这两种改法。在列表推导、记录推导、列表检索、`for` 循环及调用的 `each` 子句中将过滤条件 `where` 误写为 `if` 时，附带改为 `where` 的 `fix`。记录字面量中将动态计算键写成单元素方括号 `{[k]: v}` 时，附带改为圆括号 `{(k): v}` 的 `fix`。键只可能是计算得出、却漏写了圆括号时，同样附带补上圆括号的 `fix`：由多个单词组成的键 `{p.id: v}`，取元素 `{p[0]: v}`，函数调用 `{lower(p): v}`，带内插的文本 `{f"a{k}": v}`，以及在记录推导中直接写 `for` 所绑定的名称 `{k: v for k in xs}`。记录推导中其他不带圆括号的键一律拒绝，因为它对每个元素都是同一个字段名；这时 `hint` 同时给出两种可能的本意，即补上圆括号的 `{(name): v for x in xs}`，与由记录组成的列表 `[{name: v} for x in xs]`。链式大小比较（如 `0 <= x < 10`）当两侧均为大小比较运算符且中间项为简单标识符、标识符上的字段/下标路径或数字字面量时，附带展开为 `0 <= x and x < 10` 的 `fix`；其他复杂中间表达式则仅给出 `hint`（因为直接展开会导致含计算开销的中间表达式被求值两次）。将 `??` 与算术运算符 `+`、`-`、`*`、`/`、`%` 无括号混写时直接拒绝，并在 `hint` 中同时展示两种加括号方式——例如 `a + b ?? c` 存在两种优先级理解，其中 `(a + b) ?? c` 会在 `b` 缺失时悄无声息地把 `a` 一并丢弃（值前的一元负号 `-` 不受此限）。无参动作调用误带空括号 `name()` 时，附带删去空括号的 `fix`。动作调用在首个位置参数之后继续传入未写参数名的位置参数时，只要能根据动作签名确定目标形参（文件自定义动作取按序下一个形参，能力包动作取唯一尚未传入的必填形参），即附带补全参数名前缀的 `fix`。规则修饰符误写在 `when` 之后时，附带移至 `when` 之前的 `fix`（语法强制单一固定顺序）。列表、记录、`only` 的名称列表、函数实参列表或声明形参列表在与闭合括号同一行处留有尾随逗号时，同样拒绝并附带删去尾逗号的 `fix`。单独写 `return` 而不带值时，附带改为 `return none` 的 `fix`：它只结束当前动作；不得改为 `stop`，因为 `stop` 结束的是整次运行。在内置函数需要 `x => VALUE` 的位置直接写函数名时，附带写成调用形式的 `fix`，内置函数、文件自定义函数和 `use` 引入的函数都是如此：`by=len` 改为 `by=x => len(x)`，`by=lib.rank` 改为 `by=x => lib.rank(x)`。在 `record` 声明中，字段换行而没有写逗号，或写成了 `;`，附带改为逗号的 `fix`。名称与 `{` 之前的 `struct` 与 `interface` 附带改为 `record` 的 `fix`。其他语言的类型名 `string`、`boolean`、`number`、`float` 附带改为 `text`、`bool`、`num` 的 `fix`；`TYPE[]`、`list[TYPE]`、`list<TYPE>` 附带改为 `[TYPE]` 的 `fix`；`name?: TYPE`、`TYPE?`、`TYPE | none`、`TYPE | null` 在没有写默认值时，附带在类型之后补上 `= none` 的 `fix`。遇到 `type NAME = {`，`hint` 给出对应的 `record` 开头。插值字符串的花括号内，包裹字符串的引号之前写了反斜杠时，如 `f"{join(xs, \", \")}"`，在第一个反斜杠处报错，并附带去掉这段文本花括号内全部此类反斜杠的 `fix`；其后的内容照常解析。花括号内的字符串自身可以照常转义引号，如 `f"{"\""}"`。
- **双引号普通字符串内疑似漏写 `f` 的花括号：** 若普通双引号字符串内含形如 `"{cwd}"` 的合法标识符花括号，检查器会发出 `plain_braces` 警告，附带在引号前补上 `f` 的 `fix`。
