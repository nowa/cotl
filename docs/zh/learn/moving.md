---
title: "从 Shell、Lua、justfile 或 Python 迁移"
linkTitle: "迁移到 cotl"
weight: 30
description: "将 POSIX Shell 脚本、内嵌 Lua 配置与插件、justfile 以及胶水 Python 脚本改写为 cotl 的完整语法映射表与实践准则。"
---

`cotl` 不做黑盒自动转译器：阅读旧脚本或插件（或交给读取了本页指南的 AI Agent），写出 `.cotl` 文件，用 `cotl check` 与 `cotl effects` 静态核对它会用到哪些宿主操作，再用 `cotl run --dry-run --assume` 或 `cotl try` 空跑验证。

## 底层心智模型的四处改变

- **没有隐式 Shell 层，也没有越权系统后门。** 每条外部命令都是纯粹的字符串列表（`["git", "tag", tag]`），每个元素固定对应一个参数，不会按空格拆词，也不会擅自展开 `*` 或 `~`；内嵌在宿主应用中的扩展同样无法调用 `os.execute`，只能使用宿主显式挂载的能力包动作。
- **步骤失败默认终止运行。** 相当于全脚本默认开启没有例外漏洞的 `set -euo pipefail` 以及处处 `check=True`。允许非零退出码的步骤必须显式写出 `else pass`、`else { … }` 或 `ok=[0, 1]`。
- **未定义名称与错误参数在第 1 步执行前即被静态拦截。**
- **子进程组与临时目录随运行自动回收。** `proc.start` 拉起的进程组与 `file.temp` 创建的路径在退出或收到 `INT` / `TERM` / `HUP` 信号时自动清理，无需手写 `trap`。

## POSIX Shell → `cotl run`

| POSIX Shell 写法 | `cotl` 写法 |
|---|---|
| `x=$(cmd)` | `proc.read ["cmd"] as x` |
| `cmd \|\| true` | `proc.run ["cmd"] else pass` |
| `if cmd; then …; fi`、`$?` | `proc.run ["cmd"] ok=[0, 1] as done`，随后判断 `if done.exit_status == 0 { … }` |
| `cmd1 \| cmd2` | `proc.run ["cmd1"] pipe=[["cmd2"]]` |
| `cmd1 2>&1 \| cmd2` | `proc.run ["cmd1"] pipe=[["cmd2"]] errors="pipe"` |
| `cmd > file`、`cmd >> file` | `proc.run ["cmd"] to=log`、`to=log append=true` |
| `cmd > /dev/null 2>&1` | `proc.run ["cmd"] output="drop" errors="drop"` |
| `trap 'rm -rf "$tmp"' EXIT`、`mktemp -d` | `file.temp dir=true as tmp`（运行结束自动删除）；其余清理由 `defer { … }` 承接 |
| `cmd &`、`wait`、`kill` | `proc.start cmd as p`、`proc.wait p`、`proc.stop p` |
| `kill "$(cat app.pid)"`，并等待它结束 | `proc.stop_pid int(file.read("app.pid"))` |
| `tail --pid="$(cat app.pid)" -f /dev/null` | `proc.wait_pid int(file.read("app.pid"))` |
| 手写 `sleep` 重试循环 | 在调用后直接附加 `retry 5 wait 2s` |
| `timeout 30 cmd` | 在调用后直接附加 `within=30s` |
| `$1`、`getopts`、`shift` | `action main(…)` 的类型化参数列表 |
| `for f in *.md` | `for f in file.glob("*.md") { … }` |
| `case "$x" in start\|stop) …;; *) …;; esac` | `match x { "start" \| "stop" { … }; else { … } }`；按模式判断时写 `if x starts "a" { … }` |
| `export K=V`、`cd dir`、`umask 077` | 在具体调用上传 `env={K: V}`、`folder=dir`、`mask="077"`（无隐式全局污染） |
| `xargs -P 4` | `proc.run ["cmd", f] each f in files parallel 4` |
| `sha256sum file` | `file.sha256(path)` |
| `head -c 8 file`、`tail -c 8 file` | `file.bytes(path, count=8)`、`file.bytes(path, from=-8)` |
| `xxd -p file`、`base64 file`、`base64 -d` | `hex.encode(file.bytes(path))`、`base64.encode(file.bytes(path))`、`base64.decode(t)` |
| `gzip -dc file`、`zstd -dc file` | `gzip.decode(file.bytes(path))`、`zstd.decode(file.bytes(path))` |
| `openssl dgst -sha256 -hmac "$KEY" file` | `hex.encode(file.hmac_sha256(path, key=utf8.encode(secret)))` |
| `jq -r .name file.json` | `json.parse(file.read(path)).name` |
| `cut -d, -f2 file.csv`、`awk -F, …` | `[r[1] for r in csv.rows(file.read(path))]`，带引号的字段也能正确读取 |
| `cmd < file`、`cmd 2> file` | `from=file`；`errors_to=file` |
| `env -i A=1 cmd` | `env={A: "1"} inherit_env=false` |
| `mkdir -m 700 dir` | `file.mkdir dir mode="700"` |
| `set -x` | `cotl run --trace` |
| `export NAME=value` | 用 `let` 定义一个记录，在需要它的调用上写 `env=` |
| `cd folder` | 在需要的调用上写 `folder=` |
| `cp a dir/`、`mv a dir/` | `file.copy "a" to=path.join(dir, "a")`（注意 `to` 必须是完整目标文件路径，不能只传目录） |
| `while read -r line; do …; done < file` | `for line in file.lines(file) { }`；读取标准输入则用 `script.lines` |
| `cmd \| while read -r line` | 先 `proc.start ["cmd"] output="read" as p`，再 `for line in proc.lines(p) { }` |
| 用 `coproc` 或 `mkfifo` 与程序对话 | 先 `proc.start ["cmd"] output="read" input_open=true as p`，再用 `proc.write` 与 `proc.lines` |
| `while [ … ]`、`until` | `while VALUE { }`；若循环仅用于失败重试或等待条件成立，优先用 `retry` 与 `wait until` |
| `source lib.sh`、`. lib.sh` | `use "lib.cotl" as lib` |
| `exit 2` | `script.fail "why" status=2`（语言内置的 `fail "msg"` 固定以状态码 `1` 退出） |
| 最后一行的 `exec cmd "$@"` | `proc.run ["cmd"] + rest else { script.fail status=failed.result.exit_status ?? 1 }`，其中 `rest: words` 是最后一个参数。脚本会等到程序结束，并以程序的状态码退出；程序被信号终止时退出码为 1 |

完整改写对照：

```sh
#!/bin/sh
set -eu
tag=${1:?usage: release.sh TAG}
if [ -n "$(git status --porcelain)" ]; then echo "commit the changes first" >&2; exit 1; fi
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
cargo build --release
for f in target/release/*.so; do cp "$f" "$tmp/"; done
tar -C "$tmp" -czf "release-$tag.tar.gz" .
git tag "$tag" && git push origin "$tag" || echo "the tag was not pushed" >&2
```

```cotl
# Builds the libraries, packs them, and sets the tag.
action main(tag) {
  proc.read ["git", "status", "--porcelain"] as changes
  if changes { fail "commit the changes first" }
  file.temp dir=true as tmp
  proc.run ["cargo", "build", "--release"]
  file.copy f to=path.join(tmp, path.name(f)) each f in file.glob("target/release/*.so")
  proc.run ["tar", "-C", tmp, "-czf", f"release-{tag}.tar.gz", "."]
  proc.run ["git", "tag", tag]
  proc.run ["git", "push", "origin", tag] else {
    out.error "the tag was not pushed"
  }
}
```

## 内嵌 Lua 配置与插件 → `cotl`（Level 1 与 Level 2）

许多终端、编辑器与服务端程序通过内嵌 Lua 提供配置扩展与插件机制，但随之引入两类根源性风险：插件回调一旦进入死循环就会直接卡死宿主主线程，而 `os.execute` / `io.popen` 则让第三方脚本或 AI 生成的 `hook` 拥有运行前无法审计的任意系统权限。将宿主挂载点按需设为 **Level 1**（纯计算，零 I/O，约 38 纳秒返回）与 **Level 2**（仅限宿主 JSON 能力包动作，禁 `while` 与递归保证单次必停，`cotl effects` 运行前列出全部副作用），即可在保留脚本表达力的同时彻底消除上述隐患：

| 内嵌 Lua 写法 | `cotl`（Level 1 & Level 2）写法 |
|---|---|
| 高频热路径判定函数 `function(ctx) return … end` | **Level 1** 纯表达式 `let` 或 `fn`（零 I/O，支持内联 `example` 单测） |
| 事件监听回调 `app.on("line", function(ev) … end)` | **Level 2** 规则 `on log when … { … }`（从语法结构上保证每次触发必停） |
| 越权系统调用 `os.execute(…)` / `io.popen(…)` | 宿主在 JSON Schema `--pack` 中显式声明的白名单动作（运行前可由 `cotl effects` 审计） |
| 手写防抖计时器与状态表 | 规则头部直接声明 `held 2m every 15m` 与 `mode queue 20` |
| 模块级可变变量 `local count = 0` | `keep count = 0` 与 `set count += 1`（开启状态持久化时跨宿主重启自动保留） |
| 阻塞式 `sleep` 或轮询 `while` 循环 | 非阻塞等待 `wait until COND up to 30s` 或 `retry 3 wait 2s` |

下面的回调会在日志中每出现一次错误时发出通知，后面是用 `cotl serve` 规则写出的同一功能：

```lua
local failed = 0

app.on("line", function(ev)
  if ev.line:match("^ERROR") then
    failed = failed + 1
    os.execute("notify-send 'error " .. failed .. "' '" .. ev.line .. "'")
  end
end)
```

```cotl
place serve lines log

keep failed = 0

# 日志中每出现一次错误就发出通知，并说明是第几次。
on log mode queue 20 when event.line starts "ERROR" {
  set failed += 1
  proc.run ["notify-send", "--", f"error {failed}", event.line]
}
```

在回调中，日志行只要含有 `'`，其后的内容就可能被当作命令执行；在规则中，无论这一行含有什么，它都只是一个参数。

## `justfile` → `cotl run`

不包含 `main` 的 `.cotl` 文件天然就是一套多子命令任务集：执行 `cotl run tasks.cotl` 会自动列出全部公开动作及其首行注释，执行 `cotl run tasks.cotl serve --port 9000` 则运行指定子命令；以 `_` 开头的动作作为文件私有辅助步骤隐藏。

```cotl
let image = "site:latest"

# Builds the container image.
action build() {
  proc.run ["docker", "build", "-t", image, "."]
}

# Builds and serves the container on a port.
action serve(port: int = 8000) {
  build
  proc.run ["docker", "run", "--rm", "-p", f"{port}:80", image]
}
```

## 胶水 Python → `cotl run`

| Python 写法 | `cotl` 写法 |
|---|---|
| `subprocess.run([…], check=True)`、`check_output([…])` | `proc.run cmd`、`proc.read cmd as out` |
| `argparse.ArgumentParser()` | `action main(…)` 参数签名 |
| `try: … except: …` 与 `finally:` | 步骤后的 `else { … }`（读取 `failed`）与 `defer { … }` |
| `sorted(xs, key=lambda x: x.size)` | `sort(xs, by=x => x.size)` |
| `match x:`、`case "a" \| "b":`、`case _:` | `match x { "a" \| "b" => 1; else => 2 }`；漏写某一种时，运行之前就会提示 |
| `d.get(k, 0)`、`d.items()` | `d[k] ?? 0`、`entries(d)` |
| `del d[k]` | `set d = without(d, k)` |
| `for line in open(p):` | `for line in file.lines(p) { … }` |
| `csv.DictReader(f)`、`csv.reader(f)` | `csv.parse(file.read(p))`、`csv.rows(file.read(p))`，每个字段都是文本；以制表符分隔时写 `csv.parse(file.read(p), sep="\t")` |
| `csv.DictWriter(f, names)` 及其写入的各行 | `file.write p text=csv.text(xs, columns=["a", "b"])` |
| `s.find(x)`、`s.index(x)`、`xs.index(x)`，以及 JavaScript 的 `s.indexOf(x)` | `find(t, a) ?? none`，找不到时得到 `none` 而不是 -1；或 `find(t, a)`，找不到时失败 |
| `tomllib.load(f)` | `toml.parse(file.read(p))` |
| `ThreadPoolExecutor(4).map(fn, xs)` | `_work x each x in xs parallel 4 as results` |
| `for i, x in enumerate(xs):` | `for i in range(len(xs)) { … xs[i] … }` |
| `for a, b in zip(xs, xs[1:]):` | `for i in range(1, len(xs)) { … xs[i - 1], xs[i] … }` |
| `re.split(r"\s*[,;]\s*", s)` | `split(re.replace(t, re"\s*[,;]\s*", "\u{0}"), "\u{0}")` |
| `s.rstrip("\n")`、`s.rstrip()`、`s.lstrip()` | `strip_suffix(t, "\n")`（只去掉一个）、`re.replace(t, re"\s+$", "")`、`re.replace(t, re"^\s+", "")` |
| `math.floor(x)`、`math.sin(x)`、`math.pi`、`math.hypot(a, b)` | `floor(x)`、`math.sin(x)`、`math.pi`、`math.sqrt(a * a + b * b)` |
| `[f(x) for x in xs if cond]` | `[f(x) for x in xs where cond]` |
| `os.environ.get("K", "d")` | `env("K") ?? "d"` |
| `sys.exit(2)` | `script.fail "why" status=2` |
| `subprocess.run([…], capture_output=True)` | `proc.run […] output="keep" errors="keep" as r`，并在 `ok` 中列出不算失败的状态码 |
| `[sys.executable, other]` | `[script.tool, "run", other]` |
| `argparse` | `main` 动作的参数声明 |
| `d[k] = v`、`xs.append(x)`、`n += 1` | `set d[k] = v`、`set xs += [x]`、`set n += 1` |
| `for line in f:`、`for line in sys.stdin:` | `for line in file.lines(path) { }`、`for line in script.lines { }` |
| `pool.map(work, xs)` | `work x each x in xs parallel 4 as results` |
| `ThreadPoolExecutor(8).map(fetch, urls)`、`asyncio.gather(…)` | `fetch u each u in urls concurrent 8 as pages` |
| `sys.path.insert(…)` 配合 `import lib` | `use "../lib/lib.cotl" as lib` |
| 对文件字节流计算 `hashlib.sha256(…)` | `file.sha256(path)` |
| `open(p, "rb").read()`、`open(p, "wb").write(b)` | `file.bytes(path)`、`file.write path text=b` |
| `sys.stdin.buffer.read()`、`sys.stdout.buffer.write(b)` | `script.bytes`、`out.write b` |
| 由用户在终端输入的 `sys.stdin.read()`，以及 shell 的 `message=$(cat)` | `ask.text "Message" lines=true as message` |
| `subprocess.check_output([…])`，输出不是文本时 | `proc.bytes […] as b` |
| `hmac.compare_digest(a, b)`、`int.from_bytes(b[:4], "big")` | `hash.same(a, b)`、`bytes.int(bytes.part(b, 0, 4), order="big")` |
| `gzip.decompress(b)`、`zlib.decompress(b)` | `gzip.decode(b)`、`zlib.decode(b)` |
| `struct.unpack_from(">I", b, 16)` | `bytes.int(bytes.part(b, 16, 4), order="big")` |
| 用 `@dataclass`、`TypedDict` 或 pydantic 模型写明读入数据的字段 | `record item { name: text, size: int = 0 }`，再用 `item(json.parse(t))` 读取 |
| 带方法的 `class`，以及把函数赋给变量传递 | 不支持：用记录表示结构化数据，直接调用文件顶层定义的函数 |
| `requests.get(url)`、`requests.post(url, json=x)`、`urllib` | `http.get url as got` 与 `http.send url json=x as got`，再读 `got.body` |
