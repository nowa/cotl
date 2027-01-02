---
title: "cotl-http-server"
weight: 135
group: tool
description: "把 HTTP 请求交给规则的事件源：事件字段、订阅参数、应答、各项上限与命令行。"
---

`cotl-http-server` 是随 cotl 提供的事件源程序。它接收 HTTP 请求，把每个请求作为一个事件交给 `cotl serve`，再把规则的应答发回客户端。它的能力包名为 `http_server`。宿主自身仍不监听任何端口。

[编写 HTTP 服务](../guide/http.md)从第一个应答开始，一直讲到放在反向代理之后运行。

```cotl
place serve pack "http_server.json"

# Whether the body was signed with the key of this machine. The header is `x-signature: sha256=HEX`.
# Without it, or with one that is no hexadecimal text, this is false and does not fail.
fn signed(request) =
  env("HOOK_KEY") != none and hash.same(
    hash.hmac_sha256(utf8.encode(request.body), key=utf8.encode(env("HOOK_KEY"))),
    hex.decode(strip_prefix(request.headers["x-signature"] ?? "", "sha256=")) ?? x"",
  )

on http_server.request "GET /health" => respond(200, text="ok")

on http_server.request "POST /deploy/{service}" when not signed(event) => respond(401)

# This rule asks for the signature itself: the one above answers, but it holds back no steps.
on http_server.request "POST /deploy/{service}" mode queue 3 when signed(event) {
  if event.params.service not in ["site", "docs"] { return respond(404) }
  proc.run ["systemctl", "--user", "restart", "--", event.params.service] within=15s
  return respond(200, json={restarted: event.params.service})
}
```

```sh
cotl-http-server --pack > http_server.json
cotl check hooks.cotl
cotl serve hooks.cotl -- cotl-http-server 127.0.0.1:8080
```

## 程序

- **命令行** 是 `cotl-http-server [OPTION …] ADDRESS:PORT`。地址必须写明，是 IP 地址与端口，例如 `127.0.0.1:8080` 或 `[::1]:8080`；端口写 `0` 时由系统选择。程序确认能使用这个地址、且规则的订阅参数都合规之后才开始接受连接，并在标准错误中写一行 `cotl-http-server: listening on ADDRESS:PORT`。命令行不合规、地址不能使用或订阅参数有错误时，程序说明原因，以退出码 2 结束，宿主随之结束。
- **`--pack`** 把能力包文件写到标准输出，然后结束。规则文件首行写 `place serve pack "http_server.json"` 后，`cotl check`、编辑器与宿主都读取它。能力包的 `version` 只在已有内容的含义改变时提高。
- **协议版本。** 程序接受 HTTP/1.1 与 HTTP/1.0 的请求，不支持 TLS、HTTP/2 与 WebSocket。对外提供服务时，应当放在反向代理之后，由代理负责 TLS、证书以及面向客户端的 HTTP/2 与 HTTP/3。接受 HTTP/1.0，是因为部分代理默认以它连接后端，例如 1.29.7 之前的 nginx。
- **连接。** HTTP/1.1 的连接在应答之后保留，供下一个请求使用；HTTP/1.0 的连接在应答之后关闭。同一连接上的请求逐个处理，前一个应答发完后才读取下一个。除 204 与 304 外，应答总是带有 `content-length`；不使用分块编码。请求带有 `expect: 100-continue` 时，程序在决定读取正文后先发出 `100 Continue`。

## 事件

两种事件只有 `body` 的类型不同：

| 事件 | `body` |
|---|---|
| `http_server.request` | 文本。正文不是合法的 UTF-8 时，程序直接答复 400，不产生事件。不看 `content-type` 中的字符集 |
| `http_server.bytes` | 字节，内容不限 |

| 字段 | 含义 |
|---|---|
| `method` | 请求的方法，例如 `"GET"`。区分大小写，与请求中写的相同 |
| `path` | 解码后的路径，以 `/` 开头，不含查询部分 |
| `params` | 记录：订阅参数中每个 `{name}` 对应的文本 |
| `query` | 记录：查询部分的每个名称对应一个文本列表，因为同一名称可以出现多次。`?a=1&a=2&b` 得到 `{a: ["1", "2"], b: [""]}`；`+` 读作空格 |
| `headers` | 记录：请求头，名称一律小写。同一名称出现多次时，值以 `, ` 相连，`cookie` 以 `; ` 相连 |
| `body` | 正文；没有正文时为空 |
| `from` | 对方的 IP 地址，不含端口。经过反向代理时，它是代理的地址 |

## 订阅参数

订阅参数说明规则接收哪些请求，写作 `"METHOD PATH"`，例如 `"GET /users/{id}"`；省略方法时接收任何方法。订阅参数不能省略，省略时启动报错。

- 方法由大写字母、数字、`-` 与 `_` 组成。路径以 `/` 开头，按 `/` 分段。段中写解码后的文字，例如 `/价格`，不能出现 `%`、`?`、`#` 与控制字符。`/users` 与 `/users/` 是两个路径。
- `{name}` 占据一整段，对应一个不为空的段。`{name...}` 只能是最后一段，对应其余的全部路径，可以为空：`"/files/{path...}"` 接收 `/files/` 与 `/files/a/b`，不接收 `/files`。名称的写法与变量名相同，同一个订阅参数中不能重复。
- **一个请求只交给一个订阅参数。** 在方法与路径都符合的订阅参数中，取路径更具体的一个；路径相同时，写明方法的优先于省略方法的。如果符合甲的路径都符合乙，反之则不然，甲就比乙更具体：`/users/me` 比 `/users/{id}` 具体，`/users/{id}` 比 `/users/{rest...}` 具体。
- **分不出先后是错误。** 两个订阅参数能接收同一个请求，而上一条不能决定交给哪一个时，程序在启动时报错，并写出一个两者都符合的请求。例如 `"GET /posts/{id}"` 与 `"GET /{kind}/latest"` 都符合 `GET /posts/latest`。同一个订阅参数同时用于 `http_server.request` 与 `http_server.bytes` 也是如此，因为正文只能是其中一种类型。
- **文字完全相同的订阅参数可以用于多条规则。** 它们收到同一个事件，按文件与行的顺序取第一个应答（`combine` 为 `"first"`）。一条规则的应答不会阻止另一条规则的步骤（见[事件分发与规则触发](serve.md#事件分发与规则触发)），因此前一条规则答复 401 时，后一条规则仍须在自己的 `when` 中写明同样的条件，如上例所示。
- **范围宽的订阅参数不是前置检查。** `"/api/{rest...}"` 只收到没有更具体的规则接收的请求，不会在其他规则之前先看到所有请求。对所有请求都要做的检查写成一个 `fn`，由每条规则的 `when` 使用。
- **`HEAD`** 请求先在写明 `HEAD` 的订阅参数中选择；没有符合的，按 `GET` 请求选择。规则看到的 `event.method` 仍是 `"HEAD"`，程序照常写出 `content-length`，不发送正文。

## 路径的解码

路径先按 `/` 分段，再逐段解码。下列请求得到 400，不交给任何规则：`%` 之后不是两位十六进制数字；解码后不是合法的 UTF-8，或者含有 NUL；路径中有 `%2F`，不论大小写；某一段解码后是 `.` 或 `..`；`params` 中的某个值以 `/` 开头。前两种情况对查询部分同样适用，查询部分中的 `%2F` 照常解码。因此 `{name}` 的值不含 `/`；`params` 中的值接在一个目录之后，不会指向这个目录之外，符号链接除外。把 `{name}` 的值写进网址时使用 `url.encode`，因为其中仍可能有 `?`、`#` 或 `%`。

## 应答

应答是 `respond(status, text=, json=, bytes=, headers=)`：

- `status` 是 200 至 599 的整数。`text`、`json` 与 `bytes` 最多写一个，都不写时正文为空；204、205 与 304 不能带正文。
- 没有指定 `content-type` 时，`text` 是 `text/plain; charset=utf-8`，`json` 是 `application/json`，`bytes` 是 `application/octet-stream`。
- `headers` 的值是文本；同一名称要写多行时是文本列表，例如 `{"set-cookie": ["a=1", "b=2"]}`。`connection`、`content-length`、`date` 与 `transfer-encoding` 由程序写出，不能指定。
- 应答不符合这些规则，或者某个头的名称或值不合规（例如含有换行）时，客户端得到 500，程序在标准错误中说明原因。
- 规则答复之后，这次运行就结束了。需要先答复、再继续处理时，写成同一订阅参数的两条规则：答复的一条写在前面，处理的一条不应答。后者不受答复时限与客户端断开的影响。

## 没有应答时的状态码

| 情况 | 状态码 |
|---|---|
| 没有订阅参数的路径符合 | 404 |
| 有订阅参数的路径符合，但方法都不符合 | 405，`allow` 列出可用的方法；有 `GET` 时也列出 `HEAD` |
| 宿主没有把事件交给规则（`refused`），例如正在退出 | 503 |
| 规则的 `when` 或运行失败（`failed`） | 500 |
| 超过答复的时限，或者宿主退出时规则尚未结束（`late`） | 504 |
| 规则因 `mode` 没有运行（`busy`），例如 `mode queue 3` 已经排满 | 503 |
| 以上都不是：规则看到了事件，没有给出应答 | 404 |

- 几种情况同时出现时，取表中靠前的一种。有规则应答时，以应答为准。
- 正文只有状态码的标准短语，不含失败的原因；原因由宿主写到标准错误。
- `when` 读取不存在的请求头时会失败，客户端得到 500，而不是 401 或 404。请求可能缺少的内容用 `??` 给出替代值，如上例的 `request.headers["x-signature"] ?? ""`。

## 答复的时限

答复的时限由程序计算，从事件交给宿主时开始，包括在 `queue` 中等待的时间；能力包的事件不写 `within`。超过时限时，客户端得到 504，程序向宿主发送 `cancel`。客户端在得到应答之前断开连接时，同样发送 `cancel`；只关闭发送方向也视为断开。

## 上限

每一项上限都可以用选项调整。大小写作字节数，或带 `KiB`、`MiB`；时间的写法与 cotl 的时长相同：

| 上限 | 选项 | 默认值 | 超过时 |
|---|---|---|---|
| 请求行与请求头合计 | `--max-head` | 32 KiB | 431，关闭连接 |
| 一个请求的正文 | `--max-body` | 8 MiB | 413，关闭连接，不读取其余部分 |
| 程序保存的全部正文与尚未发完的应答 | `--max-held` | 256 MiB | 新的请求得到 503 |
| 同时打开的连接 | `--max-connections` | 1,000 | 暂不接受新连接，由系统排队 |
| 读完请求头的时间 | `--head-within` | `10s` | 关闭连接 |
| 读完正文的时间 | `--body-within` | `60s` | 408，关闭连接 |
| 规则答复的时间 | `--answer-within` | `30s` | 504 |
| 客户端没有读取任何数据的时间 | `--write-within` | `60s` | 关闭连接 |
| 两个请求之间的空闲时间 | `--idle` | `75s` | 关闭连接 |

### 事件的长度

一个 `event` 的整行 JSON，以及随它传送的字节，都不超过宿主在 `watches` 的 `limits` 中写明的上限（见[交互协议](serve.md#交互协议)）。超过时，程序直接答复 413 并关闭连接，不向宿主发送。这个上限与 `--max-body` 同时有效，所以用 `--place` 调低或调高 `limits.text` 之后，程序随之调整。宿主没有写明上限时，按 64 MiB 计算。

## 不合规的请求

两个程序对同一段数据读出不同的请求，就可能让请求绕过代理的检查。因此下列请求一律得到 400 并关闭连接，不作猜测：同时有 `content-length` 与 `transfer-encoding`；`content-length` 出现多次，或者不是十进制数；`transfer-encoding` 不是 `chunked`，或者出现在 HTTP/1.0 的请求中；HTTP/1.1 的请求没有 `host`，或者有多个；请求头的名称与冒号之间有空白；请求头折行；行不以 CRLF 结束；请求行或请求头中有控制字符。`CONNECT` 与 `OPTIONS *` 没有路径，也得到 400。

## 程序的结束

标准输入关闭，或者收到 `TERM` 或 `INT` 时，程序不再接受连接，仍在等待应答的请求得到 503，已经得到的应答最多再用 3 s 发完，然后以退出码 0 结束。

## 多个进程

一个宿主的规则在一个线程上运行，`parallel` 调用使用其他核心。一个宿主不够时，可以启动多个：

- `--share-port` 让同一用户的多个 `cotl-http-server` 使用同一个地址与端口，由系统把新连接分给它们。此选项在 Linux 与 FreeBSD 上可用；macOS 不保证这样分配，因此在 macOS 上使用时以退出码 2 结束。
- 每个宿主有自己的 `keep` 变量与 `mode`，互不相通：`mode single` 只限制一个宿主之内的运行。需要让同一个键总是交给同一个宿主时，让各宿主使用不同的端口，由反向代理按键分配。
