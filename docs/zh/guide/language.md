---
title: "一页读完 cotl"
linkTitle: "一页读完 cotl"
weight: 10
description: "浓缩于单页的 cotl 完整语法、数据类型、内置函数、步骤控制流、事件规则与内联示例参考——人类工程师与 AI Agent 均可即读即写。"
---

本页涵盖 `cotl` 语言本身的全部语法与内置函数。具体事实（Fact）、动作（Action）与事件（Event）的名称不在语言内核中，而由运行文件的宿主（Host）提供：[`cotl run`](scripts.md) 与 [`cotl serve`](rules.md) 是官方内置的两个宿主，执行 `cotl describe place run` 可打印指定挂载点开放的全部名称。

`cotl check FILE` 在不执行任何外部操作的前提下读取文件，输出带行号、错误码与修复建议的诊断结果；`cotl check --fix FILE` 自动写入确定性语法修复；`cotl fmt FILE` 将代码排版为全语言唯一的规范格式。

一份 `.cotl` 文件可包含动作（`action`）、纯函数（`fn`）、具名值（`let`）、持久状态（`keep`）、事件规则（`on`）与示例断言（`example`），并可通过 `use` 引入其他文件。注释以 `#` 开头。

保留字（仅可作为记录字段名使用，如 `event.as` 或 `{if: 1}`）：
`and`、`or`、`not`、`in`、`if`、`then`、`else`、`for`、`where`、`let`、`as`、`when`、`gives`、`starts`、`ends`、`matches`、`true`、`false`、`none`、`retry`。

## 两类正交构造

- **值（Value）** 只做纯计算，不产生任何外部副作用：`folder`、`len(xs) > 2`、`lower(name)`。函数与带参事实均使用圆括号调用：`f(a, b)`。
- **步骤（Step）** 调用动作改变外部世界，像命令行一样书写，不加圆括号与逗号：`file.copy from=a to=b`。

值中绝不能调用动作，步骤也绝不能嵌在值内部：先执行步骤并用 `as name` 绑定结果，再在后续表达式中读取 `name`。

## 值与表达式

```text
"支持转义 \n \t \" \\ \u{1F600}"          '原始字符串：不解析反斜杠'
f"内插值 {name} 与 {len(xs) + 1}"        # {{ 与 }} 表示字面花括号
f'<a href="{link}">{title}</a>'          # 双引号原样书写，不解析转义
re"^git\s+push"                          # RE2 正则字面量，用于 matches 与 re.*
x"89 50 4e 47"                           # 字节，每个字节两位十六进制数字
12   0.5   true   false   none   200ms   30s   10m   2h   1d
1_000_000   0xff   0o755   0b1010        # 整数；0755 的值是 755，会有警告
[1, 2, 3]   {name: "a", "a key": 2, (computed_key): 3}   r.name   r["a key"]   xs[0]   xs[-1]
a + b   a - b   a * b   a / b   a % b    # + 亦可拼接字符串、列表或字节；/ 总是返回浮点数 num
a == b   a != b   a < b   a <= b   a > b   a >= b
a and b   a or b   not a                 # a 为真值时 `a or b` 返回 a，否则返回 b
x in xs   x not in xs                    # 列表成员、记录键名或子串判断
t starts "ab"   t ends ".rs"   words starts ["git", "push"]
t matches "*.env"                        # 通配符：* 不跨 /，** 跨目录，? 单字符
t matches re"\bgh\s+pr"                  # 正则子串匹配
a ?? b                                   # 当 a 为 none 或触发 not_there / bad_input 时取 b
if c then a else b

any x in xs where cond      all x in xs where cond      count x in xs where cond
first x in xs where cond                 # 未找到时触发 not_there
[expr for x in xs where cond take n]
{(key): expr for x in xs where cond}      # 逐个生成字段，得到一条记录
```

```cotl
example 7 / 2 gives 3.5
example int(7 / 2) gives 3
example -1 % 5 gives 4
example "ab" + "c" gives "abc"
example [1] + [2] gives [1, 2]
example 90m + 30m gives 2h
example 2h / 30m gives 4.0
example "src/a.rs" matches "src/*.rs" gives true
example "src/x/a.rs" matches "src/**" gives true
example "git push -f" matches re"\bpush\b" gives true
example "" or "none given" gives "none given"
example 1 == 1.0 gives true
example "10" == 10 gives false
example [x * 2 for x in [1, 2, 3] where x != 2] gives [2, 6]
example count x in [1, 2, 3] where x > 1 gives 2
example {(x): len(x) for x in ["a", "bb"]} gives {a: 1, bb: 2}
```

### 多行文本

文本块写在三个引号之间。结尾引号之前的空白是边距，每一行都会去掉它，因此正文可以跟着代码一起缩进，而缩进不进入值。带值的文本块里，多行的值会对齐到花括号所在的位置：

```cotl
# A page with an entry for each name.
fn page(title: text, names: list) =
  let rows = [f'<li class="name">{name}</li>' for name in names]
  f"""
  <h1>{title}</h1>
  <ul>
    {join(rows, "\n")}
  </ul>
  """

example page("Crew", ["ana", "bo"]) gives """
  <h1>Crew</h1>
  <ul>
    <li class="name">ana</li>
    <li class="name">bo</li>
  </ul>
  """
```

- 值的末尾没有换行；在结尾引号前留一个空行，就会多出一个换行。
- `"""` 与 `f"""` 识别双引号的转义序列，行尾的 `\` 表示此处不换行；`'''` 与 `f'''` 原样保留反斜杠。
- `f'…'` 适合书写含有大量双引号的单行文本，如上面的列表项。
- `cotl fmt` 让边距随代码移动，值不变。全部规则见[语法](../reference/syntax.md)。

### 求值失败码与 `??` 运算符

```text
not_there     字段、下标、元素或文件不存在；向不接受 none 的运算传入了 none
bad_input     字符串无法解析为数字、JSON、CSV、TOML 或 RFC 3339 时间
wrong_kind    值的数据类型与运算要求不符
out_of_range  除以 0 或整数越界
refused       宿主拒绝该读取请求
limit         超出步数、调用次数或体积上限
```

`a ?? b` 仅在 `a` 为 `none` 或因缺失/格式问题触发 `not_there`、`bad_input` 时回退至 `b`；类型错误（`wrong_kind`）或资源超限（`limit`）不会被掩盖。

```cotl
example {a: 1}.b ?? 0 gives 0
example int("x") ?? -1 gives -1
example (none ?? 2) + 1 gives 3
example json.parse("{") ?? {} gives {}
```

### 内置函数调用处的内联投影表达式

函数不是一等公民值，因此调用图始终静态透明。内置排序、分组与正则替换函数支持在调用参数位置直接书写 `x => VALUE`：

```cotl
example sort([{n: 2}, {n: 1}], by=x => x.n) gives [{n: 1}, {n: 2}]
example re.replace("v1 v2", re"\d+", m => text(int(m.text) + 1)) gives "v2 v3"
```

### 字节

不是 UTF-8 的内容属于 `bytes` 类型，它与 `text` 不会自动互相转换，要用 `utf8.decode`、`hex.encode` 或 `base64.encode` 等函数转换。签名、图片与二进制格式的写法见[处理二进制数据](bytes.md)。

## 标准内置函数全集

```text
len(x)  kind(x)  bool(x)  text(x, base?, digits?, whole?)  int(x, base?)  num(x)
round(x, digits?)  floor(x)  ceil(x)  abs(x)  pow(x, power)  math.sqrt(x)  math.exp(x)  math.log(x, base?)
math.sin(x)  math.cos(x)  math.atan2(y, x)
bit.and(x, with)  bit.or(x, with)  bit.xor(x, with)  bit.not(x)  bit.left(x, places)  bit.right(x, places)
lower(t)  upper(t)  trim(t)  strip_prefix(t, prefix)  strip_suffix(t, suffix)
split(t, sep?, max?)  join(list, sep?)  lines(t)  replace(t, old, new, exactly?)
find(x, what, from?)
pad(t, width, left?)
slice(x, from, to?)
min(list, by?)  max(list, by?)  clamp(x, low, high)  sum(list)  sort(list, by?, down?)  reverse(list)
unique(list, by?)  flat(list)  range(to)  range(from, to, step?)
random.numbers(count, bound, seed)  random.order(list, seed)
keys(r)  values(r)  merge(r, with)  without(r, names)  entries(r)  group(list, by)
path.name(p)  path.stem(p)  path.ext(p)  path.parent(p)  path.join(p, after?)  path.normal(p)
path.ancestors(p)  path.within(p, root)  path.relative(p, root)
shell.words(t)  shell.calls(t)  shell.seen(t)  shell.flag(c, long, short?)  shell.option(c, long, short?)  shell.options(c, long, short?)
shell.quote(t)
url.encode(t)  url.decode(t)
json.parse(t)  json.text(x, indent?)
csv.parse(t, sep?)  csv.rows(t, sep?)  csv.text(list, columns?, sep?)
toml.parse(t)  toml.text(record)
re.find(t, pattern)  re.all(t, pattern)  re.places(t, pattern)  re.replace(t, pattern, new, exactly?)
utf8.encode(t)  utf8.decode(b, invalid?)  hex.encode(b)  hex.decode(t)  base64.encode(b, url?)  base64.decode(t, url?)
gzip.decode(b, most?)  zlib.decode(b, most?)  zstd.decode(b, most?)
hash.sha256(b)  hash.hmac_sha256(b, key)  hash.same(a, b)
bytes.list(b)  bytes.of(list)  bytes.part(b, from, count)
bytes.int(b, order, signed?)  bytes.of_int(n, size, order, signed?)
time.parse(t)  time.text(time)
```

带 `?` 的参数可以省略。除必填的第一个参数外，其他参数都可以按名称传入：`sort(xs, down=true)`、`replace(t, old="-", new="+")`。

```cotl
example entries({a: 1}) gives [{key: "a", value: 1}]
example path.join(["a", "b", "c.txt"]) gives "a/b/c.txt"
example path.stem("a/b.tar.gz") gives "b.tar"
example path.ext("a/b.tar.gz") gives "gz"
example csv.parse("name,size\n\"a, b\",12\n") gives [{name: "a, b", size: "12"}]
example toml.parse("[tool]\nname = \"x\"").tool.name gives "x"
example text(2.5, digits=2) gives "2.50"
example text(7, whole=3) gives "007"
example text(255, 16) gives "ff"
example pad("ab", 4) + "|" gives "ab  |"
example floor(-2.5) gives -3
example pow(2, 10) gives 1024
example round(pow(64, 1 / 3), 9) gives 4
example math.log(1000, 10) gives 3
example url.encode("a b/c") gives "a%20b%2Fc"
example bit.and(0o755, 0o111) != 0 gives true
example shell.words("git commit -m 'a b'") gives ["git", "commit", "-m", "a b"]
example re.find("v12", re"v(\d+)").groups gives ["12"]
example split(x"61 00 62", x"00") gives [x"61", x"62"]
example bytes.int(x"0102", order="big") gives 258
example hex.encode(utf8.encode("é")) gives "c3a9"
```

## 步骤、失败重试、延迟清理与并发批处理

```text
ACTION [VALUE] [NAME=VALUE ...] [retry N [wait 2s]] [each NAME in LIST ...] [as NAME] [else { STEPS } | else pass]
let NAME = VALUE
set NAME = VALUE   |   set NAME += VALUE   |   set NAME[KEY] = VALUE   |   set NAME.FIELD = VALUE
if VALUE { } else if VALUE { } else { }
for NAME in VALUE [where VALUE] [take N] { }
while VALUE { }                             # 仅 Level 3 允许
wait 10s
wait until VALUE up to 5m [else { STEPS } | else pass]
defer { STEPS }                             # 离开所在代码块时按后进先出顺序必跑
return VALUE   |   stop   |   fail "why"
```

```cotl
action main(tries: int = 2) {
  proc.read ["git", "status", "--porcelain"] as changes
  if changes != "" { fail "commit the changes first" }
  file.temp dir=true as scratch
  defer { out.print f"{scratch} goes with the run" }
  proc.run ["make", "build"] folder=script.dir
    retry tries wait 10s
    else {
      out.error f"the build failed: {failed.code}: {failed.message}"
      fail failed
    }
  proc.read ["git", "describe", "--tags"] as tag else pass
  out.print f"built {tag ?? "without a tag"}"
}
```

按元素批量执行动作支持 `concurrent N`（同一运行内协作式并发等待 I/O）与 `parallel N`（跨多核独立并行）。何时用哪一种，见[并发与多核](concurrency.md)：

```cotl
action main(files: list) {
  proc.run ["gzip", "-k", f] each f in files where f ends ".log" parallel 4
  proc.read ["wc", "-l", f] each f in files concurrent 8 as counts
  out.print f"{len(counts)} files counted"
}
```

## 顶层声明、内联示例断言与事件规则

```text
place serve lines NAME
use "lib/git.cotl" as git
use "lib/report.cotl" as report only ["file.read", "out.*"]
let NAME = VALUE
fn NAME(a, b) = VALUE   |   fn NAME(a, b: int = 3) { STEPS }
keep NAME = VALUE
action NAME(a, b: int = 3, c: "x" | "y" = "x", d: bool = false) { STEPS }
record NAME { FIELD: TYPE, FIELD: TYPE = VALUE }   |   record NAME = RECORD | RECORD   |   record NAME = [TYPE]
example VALUE gives VALUE   |   example VALUE given {folder: "/srv"} gives VALUE
on EVENT ["ASKED"] [held 2m] [every 15m] [mode queue 20] [when VALUE] { STEPS }
on EVENT [when VALUE] => VALUE
```

`use` 之后的 `only` 限定经由被引用文件可以用到哪些事实与动作。取用的内容一旦触及列表之外的名称，`cotl check` 就会指出是哪一个、写在哪里，见[文件](../reference/files.md#only)。

参数名之后可以写类型：`text`、`int`、`num`、`duration`、`time`、`bytes`、`bool`、`list`、`words`（元素全为文本的列表，命令就是这样的列表）、`record`、`[int]`（元素全为整数的列表，其他类型同理）、文件自己的 `record` 声明，或者允许的几个文本，例如 `"x" | "y"`。函数和名称以 `_` 开头的私有动作还可以写 `any`，表示接受任意值。`cotl check` 会沿着变量名、函数、循环、事实与返回值推导类型，在运行之前就报告不可能成功的写法，例如把 `wait 5s` 写成了 `wait 5`。

```cotl
# 纯计算函数内部可使用局部变量与循环，对外无任何副作用。
fn counts(t) {
  let seen = {}
  for w in split(lower(t)) {
    set seen[w] = (seen[w] ?? 0) + 1
  }
  return seen
}
example counts("a b a") gives {a: 2, b: 1}
```

服务的应答等外来数据，在读入时还没有核对过有哪些字段。用 `record` 声明这些字段，再用声明的名称读取，就能在使用之前核对一遍：

```cotl
record release {
  tag_name: text,
  draft: bool,
  body: text = none,
  assets: [asset] = [],
}
record asset { name: text, size: int }

fn size_of(r: release) = sum([a.size for a in r.assets])

example size_of({tag_name: "v1", draft: false, assets: [{name: "a", size: 3}]}) gives 3
example release(json.parse('{"tag_name": "v1", "draft": false, "id": 7}')) gives {tag_name: "v1", draft: false, body: none, assets: []}
example release(json.parse("[1, 2]")) ?? none gives none
```

调用方省略的字段取 `=` 之后的值，没有声明的字段会被去掉，不符合声明的数据以 `bad_input` 失败。此后 `cotl check` 知道有哪些字段，写成 `r.tagname` 在运行之前就会报错，后面跟着 `??` 也一样（见[运行前的类型检查](../reference/types.md)）。声明的写法与读取规则见[用 record 声明记录的字段](../reference/records.md)。数据是几种情形之一时，`record change = added | removed` 会按 `kind` 的文本选用对应的声明来读取，`match c { added => c.path; removed => none }` 为每一种各写一支，漏写时 `cotl check` 会指出（见[几种记录之一与 match](../reference/records.md#几种记录之一与-match)）。

数据的最外层是列表时（许多服务的应答是这样），把元素的类型写在方括号里（见[整体读取的列表](../reference/records.md#整体读取的列表)）：

```cotl
record review { number: int, state: text }
record reviews = [review]

fn reviews_of(out) = reviews(json.parse(out))

example reviews_of('[{"number": 1, "state": "open", "id": 7}]') gives [{number: 1, state: "open"}]
example reviews_of('{"message": "Not Found"}') ?? none gives none
```

服务出错时，往往用一个记录说明原因，而不是返回列表。这样读取时，无论整个数据不是列表，还是其中某一项不符合声明，都以 `bad_input` 失败并指出位置，后面的 `??` 接得住。`[review(r) for r in json.parse(out)]` 则不同：要遍历的不是列表时以 `wrong_kind` 失败，`??` 不处理这种失败。

紧跟在动作或规则之后的 `example` 在读取文件时即自动校验控制流轨迹，不启动任何真实外部命令：

```cotl
place serve lines door

keep is_open = false
keep opened = 0

on door { set is_open = event.state == "open" }

on door held 5m when is_open {
  set opened += 1
  proc.run ["notify-send", f"the door is open: {opened} times now"]
}
example {is_open: true, opened: 2} gives ["proc.run"]
example {is_open: false} gives []
```

把 `gives` 换成 `fails`，例子就写明应当出现的失败：

```cotl
fn half(n: int) {
  if n % 2 != 0 { fail "odd" }
  return int(n / 2)
}
example half(3) fails "odd"
example int("x") fails {code: "bad_input"}
```

## 跨语言惯用写法的自动纠偏

当用户或大模型误写出其他语言的语法时，`cotl check --fix` 会直接给出精准提示并自动修复：

```text
&&  ||  !            ->  and  or  not
null  nil            ->  none
True  False          ->  true  false
elif                 ->  else if
def  function        ->  fn
n += 1               ->  set n += 1
length(xs)           ->  len(xs)
str(x)               ->  text(x)
parseInt(t, 16)      ->  int(t, 16)
JSON.stringify(x)    ->  json.text(x)
[x for x in xs if c] ->  [x for x in xs where c]
sum(x for x in xs)   ->  sum([x for x in xs])
error.message        ->  failed.message   （`else` 之后的代码块中）
```

下列写法只在提示中给出对应的 cotl 写法，由你自行修改：

```text
t.split(",")         ->  split(t, ",")
t.startsWith("a")    ->  t starts "a"
xs.includes(x)       ->  x in xs
xs.map(x => x + 1)   ->  [x + 1 for x in xs]
xs.push(x)           ->  xs + [x]   （在步骤中：set xs += [x]）
min(a, b)            ->  min([a, b])
"{name}"             ->  f"{name}"   （警告）
```
