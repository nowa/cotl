---
title: "编写脚本"
linkTitle: "编写脚本"
weight: 20
description: "cotl run 宿主完整参考：命令行参数自动映射、子进程组管理、流式逐行读取、原子文件操作与多核并行执行。"
---

`cotl run FILE [WORD …]` 以 Level 3 宿主运行 `.cotl` 文件，直接承担日常命令行工程脚本与仓库多命令任务集职责。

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

- **单入口脚本（定义 `action main`）：** 命令行上的位置词与 `--name value` / `--flag` / `--no-flag` 选项按声明类型（`text`、`int`、`num`、`duration`、`time`、`bool`、`list`、`words`、`record`、`[int]` 这样指定元素类型的列表、[文件声明的记录](../reference/records.md)或 `"a" | "b"` 枚举）直接绑定至 `main` 参数，传入 `--help` 自动输出基于签名与注释生成的用法说明。
- **原样转交给其他程序的参数：** 最后一个参数声明为 `words` 时，会原样接收余下的所有词，以短横线开头的也不例外：`action test(args: words = []) { proc.run ["cargo", "test"] + args }`。
- **多子命令任务集（省略 `main`）：** 文件内所有不以 `_` 开头的动作自动成为子命令。`cotl run tasks.cotl` 列出全部子命令及首行说明，`cotl run tasks.cotl check` 执行指定任务。
- **自动兜底清理：** 无论脚本正常退出、失败中止还是收到 `INT` / `TERM` / `HUP` 信号，宿主均会依次执行未出栈的 `defer` 块（15 秒宽限期）、终止所有未设 `stay=true` 的 `proc.start` 子进程组，并删除所有未设 `keep=true` 的 `file.temp` 临时文件与目录。

## 不建文件直接运行

只用一次的程序不必先存成文件。`cotl run -` 从标准输入读取脚本，在 shell 中用 `<<'E'` 就能把正文写在命令里：

```sh
cotl run - notes.md <<'E'
# Puts the title in the place of the first line.
action main(file) {
  let lines = split(file.read(file), "\n")
  file.write file text=join(["# Notes"] + slice(lines, 1), "\n")
}
E
```

`<<` 后面的词要加引号，这样 shell 不会改动正文。`-` 之后的词是脚本的参数，因此来自别处的值应当作为参数传入，不要拼进程序。

脚本要读取标准输入时，用 `-e` 把脚本写成下一个词：

```sh
git diff --name-only | cotl run -e 'action main() {
  for file in script.lines { if file ends ".md" { out.print file } }
}'
```

运行之前可以像检查文件一样检查它：`cotl check -` 与 `cotl effects -` 读取同样的文本。其余规则见[参考](../reference/run.md#不经文件运行脚本)。

## 让用户写一段长文本

在终端上输入时，系统限制一行的长度，macOS 只有 1023 字节。要用户写较长的内容，就打开用户常用的编辑器，再读取写好的文件：

```cotl
# Takes a text of any length from the editor of the person, and prints it.
action main() {
  let editor = shell.words(env("EDITOR") ?? "")
  file.temp prefix="text-" as draft
  proc.run (if editor == [] then ["vi"] else editor) + [draft]
  out.print file.read(draft)
}
```

编辑器使用脚本所在的终端，退出后脚本才继续。编辑器以非 0 状态退出时，脚本在那一步失败。`file.temp` 创建的文件在运行结束时自动删除。

## 挂载的只读事实（Facts）

```text
script.path       -> text          # 脚本文件自身路径
script.dir        -> text          # 脚本文件所在目录
script.here       -> text          # 写着这个名称的文件所在目录，用 `use` 引入的文件据此找到自己旁边的文件
script.cwd        -> text          # 启动 cotl run 时的当前工作目录
script.tool       -> text          # 运行该脚本的 cotl 自身路径
script.os         -> "linux" | "macos"
script.arch       -> "x86_64" | "aarch64"
script.terminal   -> bool          # 标准输出是否连接终端
script.input      -> text          # 读取至 EOF 的完整标准输入文本
script.bytes      -> bytes         # 同一份输入的字节
script.lines(idle?, raw?) -> stream<text | none>  # 标准输入逐行流（仅用于 `for line in script.lines`）
env(name)         -> text | none
clock.now         -> time
file.exists(path) -> bool
file.is_dir(path) -> bool
file.read(path)   -> text
file.lines(path, raw?) -> stream<text>  # `raw=true` 保留行尾
file.list(path)   -> list<text>
file.glob(pat)    -> list<text>
file.stat(path, follow?) -> {kind, size, modified, mode} | none
file.bytes(path, from?, count?) -> bytes  # `from=-8` 表示从末尾倒数
file.sha256(path, from?, count?) -> text  # 64 位小写十六进制哈希
file.hmac_sha256(path, key, from?, count?) -> bytes  # 32 个字节，文件可以是任意大小
proc.which(name)  -> text | none
proc.lines(program, idle?, raw?) -> stream<text | none>  # `proc.start … output="read"` 子进程实时输出行流
```

## 挂载的外部动作（Actions）

```text
proc.run command [folder=] [mask=] [env=] [inherit_env=] [input=] [from=] [pipe=] [ok=] [within=]
                 [output=] [to=] [errors_to=] [append=] [errors=] [raw=]
proc.read command [folder=] [mask=] [env=] [inherit_env=] [input=] [from=] [pipe=] [ok=] [within=]
                  [errors_to=] [append=] [errors=] [raw=]
proc.bytes command [folder=] [mask=] [env=] [inherit_env=] [input=] [from=] [pipe=] [ok=] [within=]
                   [errors_to=] [append=] [errors=]
proc.start command [folder=] [mask=] [env=] [inherit_env=] [input=] [from=] [input_open=] [pipe=]
                   [output=] [to=] [errors_to=] [append=] [errors=] [stay=]
proc.write program [text=] [close=] [within=]
proc.wait program [ok=] [within=] [output=] [raw=]
proc.stop program [within=] [signal=] [output=] [raw=]
proc.stop_pid pid [within=] [signal=]
proc.wait_pid pid [within=]
file.write path text= [append=] [mode=]
file.copy from to=
file.move from to=
file.remove path [recursive=]
file.mkdir path [mode=]
file.temp [dir=] [prefix=] [under=] [keep=]
out.print text [end=]
out.error text [end=]
out.write data                     # 原样写出字节
script.fail [message] [status=]
ask.confirm title                  # y or yes at the terminal; a no fails with `cancelled`
ask.text title [initial=] [lines=] # a line, or several, that the person types at the terminal
http.get url [headers=] [ok=] [most=] [within=] [invalid=]
http.bytes url [headers=] [ok=] [most=] [within=]
http.send url [method=] [body=] [json=] [headers=] [ok=] [most=] [within=] [invalid=]
http.save url to= [sha256=] [mode=] [method=] [body=] [json=] [headers=] [ok=] [most=] [within=]
```

图片、签名等不是文本的内容，用读写 `bytes` 的名称处理，见[处理二进制数据](bytes.md)。

## 访问网络

```cotl
# Prints the titles of the open issues of a repository.
action main(repo: text) {
  let token = env("GITHUB_TOKEN")
  let auth = {authorization: if token == none then none else f"Bearer {token}"}
  http.get f"https://api.github.com/repos/{repo}/issues?per_page=20" headers=auth within=10s as got
  for issue in json.parse(got.body) { out.print f"#{issue.number} {issue.title}" }
}

example {repo: "o/r", "http.get": {body: '[{"number": 7, "title": "A bug"}]'}} gives ["http.get", {"out.print": {text: "#7 A bug"}}]
```

`http.get` 返回文本，`http.bytes` 返回字节，`http.send` 发送正文，`http.save` 把应答写入文件。状态码不在 200 至 299 之间时，步骤以 `http_status` 失败；没有得到完整的应答时以 `unreachable` 失败。`retry`、`else` 与其他动作的用法相同，也可以用 `ok=[404]` 接受某些状态码。重定向、代理、证书与各个参数见 [http 能力包](../reference/standard-packs.md#http-能力包)。

## 使用自己程序提供的动作

有些工作需要整个脚本共用一个连接，例如访问数据库。把它写成一个程序，脚本就能像使用 `cotl run` 自带的动作一样使用它提供的动作。

`db.json` 说明这个程序提供哪些动作，以及怎样启动它：

```json
{"pack": "db", "version": 1, "program": ["python3", "./db.py"],
 "actions": [{"name": "db.query", "main": "sql", "effect": ["reads"],
   "params": {"type": "object", "required": ["sql"],
     "properties": {"sql": {"type": "string"}, "values": {"type": "array"}}},
   "gives": {"type": "array"}}]}
```

同一目录下的 `db.py` 逐行读写 JSON：先发送 `hello`，之后逐一应答每个 `call`：

```python
"""为脚本维持一个 SQLite 数据库连接。"""
import json
import sqlite3
import sys


def say(**line):
    print(json.dumps(line), flush=True)


say(kind="hello", protocol=0, pack="db", version=1)
db = sqlite3.connect("orders.db")
db.row_factory = sqlite3.Row
for line in sys.stdin:
    asked = json.loads(line)
    if asked["kind"] != "call":  # 第一行是宿主关注的事件，这里用不到
        continue
    use = asked["with"]
    try:
        rows = db.execute(use["sql"], use.get("values", [])).fetchall()
        say(kind="done", call=asked["call"], gives=[dict(row) for row in rows])
    except sqlite3.Error as error:
        say(kind="failed", call=asked["call"], code="db_error", message=str(error))
```

脚本在首行写明能力包文件：

```cotl
place run pack "db.json"

# 打印某位客户的订单。
action main(customer) {
  db.query "select id, total from orders where customer = ?" values=[customer] as orders
  for order in orders { out.print f"{order.id}: {order.total}" }
}
```

程序在第一次执行 `db.query` 时启动，在运行的最后一个步骤之后结束。`cotl check` 不启动程序，只按 `db.json` 检查每处调用；`cotl effects` 会列出将要启动的程序。程序报告的失败就是该步骤的失败，所以 `else` 与 `retry` 的用法和其他动作相同。

也可以用 `cotl run --pack db.json FILE` 在命令行上指定能力包。完整规则见[由外部程序提供的能力包](../reference/run.md#由外部程序提供的能力包)，每种消息的格式见[交互协议](../reference/serve.md#交互协议)。

## 在一段步骤前后各做一件事

有些事要成对做：磁盘映像先挂载，用完再卸载；服务先暂停，做完再恢复。把前后两件事各写成一个动作，中间的步骤仍然写在原处：

```cotl
# Mounts a disk image for reading, and gives the folder where it is mounted.
action _mounts(image: text) {
  file.temp dir=true prefix="image-" as folder
  proc.run ["hdiutil", "attach", "-quiet", "-readonly", "-nobrowse", "-mountpoint", folder, image]
  return folder
}

action _unmounts(folder: text) {
  proc.run ["hdiutil", "detach", "-quiet", folder]
}

# Prints the files that one disk image has and the one before it had not.
action main(before: text, after: text) {
  _mounts before as old
  defer { _unmounts old }
  _mounts after as new
  defer { _unmounts new }
  for name in file.list(new) where name not in file.list(old) { out.print name }
}
```

- **`defer` 紧跟在取得资源的那一步之后，写在下一行。** 那一步失败时，运行还没有走到 `defer`，不会去撤销没有做过的事。那一步成功后，无论运行正常结束、失败还是收到信号，`defer` 都会执行。
- **在前一个动作里，取得资源之后不要再有可能失败的步骤。** 如果在那里失败，映像已经挂载，而调用处的 `defer` 还没有走到。
- **`file.temp` 创建的文件和 `proc.start` 启动的程序不需要 `defer`。** 运行结束时会自动删除和终止。只有需要提前清理时才自己写。

中间的步骤得到的结果，后面的步骤照常可以使用。动作为什么不能接收一段步骤，见[取舍](../design/decisions.md#语言形态)。

## 典型实战示例

### 自带服务启停与日志清理的端到端测试脚本

```cotl
# Starts a local server, waits for /health, runs tests, and cleans up automatically.
action main(port: int = 8080) {
  file.temp prefix="e2e-" as log
  proc.start ["./server", "--port", text(port)] to=log errors="output"
  http.get f"http://localhost:{port}/health" retry 20 wait 250ms else {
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
