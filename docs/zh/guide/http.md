---
title: "编写 HTTP 服务"
linkTitle: "HTTP 服务"
weight: 35
description: "用规则答复 HTTP 请求：路由、应答、签名验证、耗时的工作、不启动服务的测试，以及放在反向代理之后运行。"
---

用 cotl 写的服务就是一个规则文件。随 cotl 提供的 `cotl-http-server` 接收请求，把每个请求作为一个事件交给 `cotl serve`；规则写明它接收哪些请求，以及怎样应答。本页从头写一个服务：代码仓库发来请求时，它部署网站。各个字段与选项的含义见[参考](../reference/http-server.md)。

## 第一个应答

先写出能力包文件，只需要做一次。`cotl check` 与编辑器由它得知有哪些事件：

```sh
cotl-http-server --pack > http_server.json
```

然后在 `hooks.cotl` 中写规则：

```cotl
place serve pack "http_server.json"

on http_server.request "GET /health" => respond(200, text="ok")
```

启动服务，发一个请求：

```sh
cotl serve hooks.cotl -- cotl-http-server 127.0.0.1:8080
```

```sh
curl -i http://127.0.0.1:8080/health
```

`--` 之后是事件源，由宿主启动。按 `Ctrl-C` 时两者一起结束，仍在等待的请求先得到 503。

## 路由

事件名之后的文本写明规则接收哪些请求：方法与路径。`{name}` 对应一段，`{name...}` 对应其余的全部路径：

```cotl
place serve pack "http_server.json"

on http_server.request "GET /users/me" => respond(200, text="you")
on http_server.request "GET /users/{id}" => respond(200, json={id: event.params.id})
on http_server.request "GET /files/{path...}" => respond(200, text=event.params.path)
```

这里规则的先后顺序不影响结果：`GET /users/me` 交给第一条规则，因为它的路径更具体。两条规则能接收同一个请求、又分不出谁更具体时，程序在启动时报错，并写出这样的一个请求。

没有规则接收的路径得到 404，路径符合而方法不符合时得到 405。

## 读取请求

| 需要的内容 | 写法 |
|---|---|
| 查询部分 `?page=2` | `event.query.page[0]`：同一名称可以出现多次，所以每个名称对应一个列表 |
| 请求头 | `event.headers["x-token"]`，名称用小写 |
| JSON 正文 | `json.parse(event.body)` |
| 二进制正文 | 改用事件 `http_server.bytes`，它的 `event.body` 是字节 |

读取不存在的内容是失败，客户端得到 500。用 `??` 写明替代值：

```cotl
place serve pack "http_server.json"

fn page(request) = int((request.query.page ?? ["1"])[0]) ?? 1

on http_server.request "GET /posts" => respond(200, json={page: page(event)})
```

## 验证请求来自谁

能访问端口的人都能发来请求，本机浏览器中打开的任何网页也可以。会产生作用的规则要先确认请求来自谁。GitHub 用双方都知道的密钥为 webhook 的每个请求签名：

```cotl
place serve pack "http_server.json"

# GitHub writes `x-hub-signature-256: sha256=HEX`, the HMAC of the body.
fn signed(request) =
  env("HOOK_KEY") != none and hash.same(
    hash.hmac_sha256(utf8.encode(request.body), key=utf8.encode(env("HOOK_KEY"))),
    hex.decode(strip_prefix(request.headers["x-hub-signature-256"] ?? "", "sha256=")) ?? x"",
  )

on http_server.request "POST /deploy/{service}" when not signed(event) => respond(401)

on http_server.request "POST /deploy/{service}" mode queue 3 when signed(event) {
  if event.params.service not in ["site", "docs"] { return respond(404) }
  proc.run ["systemctl", "--user", "restart", "--", event.params.service] within=15s
  return respond(200, json={restarted: event.params.service})
}
```

- **每条规则各自检查签名。** 接收同一路径的规则都会触发，第一条规则的应答不会阻止第二条规则的步骤。
- **`hash.same`** 比较签名所用的时间不随相同的部分变化。用 `==` 比较签名时，`cotl check` 会发出警告。
- **`mode queue 3`** 每次只重启一个服务，最多三个请求排队，第五个请求得到 503。
- **外来的文本作为参数传递，不会成为命令的一部分。** 前面写上 `--`，它也不会被当作选项。

## 耗时的工作

客户端最多等待 30 s，GitHub 只等 10 s。工作需要更长时间时，由一条规则应答，另一条规则工作，两条规则接收同样的请求：

```cotl
place serve pack "http_server.json"

fn is_known(request) =
  env("TOKEN") != none and hash.same(utf8.encode(request.headers["x-token"] ?? ""), utf8.encode(env("TOKEN")))

on http_server.request "POST /build" => respond(if is_known(event) then 202 else 401)

on http_server.request "POST /build" mode restart when is_known(event) {
  proc.run ["make", "site"] within=10m
}
```

第二条规则不给出应答，所以超过答复时限或客户端断开都不会终止它。`mode restart` 使新的请求终止仍在进行的构建。

## 不启动服务的测试

事件就是一个记录，因此可以自己写一个来试规则。`cotl try` 说明规则会怎样应答、会做什么，但不实际执行：

```sh
cotl try hooks.cotl:3 --event '{"method": "GET", "path": "/health", "params": {}, "query": {}, "headers": {}, "body": "", "from": "127.0.0.1"}'
```

写在规则下面的 `example` 在每次检查文件时都会做同样的事，只需要写出规则读取的字段：

```cotl
place serve pack "http_server.json"

on http_server.request "GET /users/{id}" {
  if event.params.id == "0" { return respond(404) }
  return respond(200, json={id: event.params.id})
}
example {event: {params: {id: "0"}}} gives {answer: "respond", status: 404}
example {event: {params: {id: "7"}}} gives {answer: "respond", status: 200, json: {id: "7"}}
```

## 放在反向代理之后

`cotl-http-server` 不支持 TLS。对外提供服务时，把它放在 Web 服务器之后，由 Web 服务器负责证书，并以 HTTP/2 与 HTTP/3 面向客户端。使用 Caddy 时，完整的配置如下：

```text
hooks.example.com {
  reverse_proxy 127.0.0.1:8080
}
```

使用 nginx 时，可以保留与服务之间的连接：

```text
upstream hooks {
  server 127.0.0.1:8080;
  keepalive 16;
}

server {
  listen 443 ssl;
  http2 on;
  server_name hooks.example.com;
  ssl_certificate     /etc/ssl/hooks.pem;
  ssl_certificate_key /etc/ssl/hooks.key;

  location / {
    proxy_pass http://hooks;
    proxy_http_version 1.1;
    proxy_set_header Connection "";
    proxy_set_header Host $host;
    proxy_set_header X-Forwarded-For $remote_addr;
  }
}
```

- **此时 `event.from` 是代理的地址。** 客户端的地址在 `event.headers["x-forwarded-for"]` 中；上面的配置会覆盖客户端自己写的值。
- **正文有两个上限：** nginx 默认接受 1 MiB（`client_max_body_size`），`cotl-http-server` 默认接受 8 MiB（`--max-body`）。

## 作为系统服务运行

使用 systemd 时，在 `~/.config/systemd/user/hooks.service` 中写：

```text
[Service]
EnvironmentFile=%h/.config/hooks.env
ExecStart=%h/.local/bin/cotl serve --state %S/hooks %h/hooks/hooks.cotl -- %h/.local/bin/cotl-http-server 127.0.0.1:8080
Restart=on-failure

[Install]
WantedBy=default.target
```

`hooks.env` 中写 `HOOK_KEY=…`，只允许自己读取。`--state` 使 `keep` 变量与等待中的运行在重启之后继续有效。

## 使用多个核心

一个 `cotl serve` 的规则在一个线程上运行。多数服务的时间花在等待程序与文件上，一个线程就够用。不够时，可以让多个宿主使用同一个端口：

```sh
cotl serve hooks.cotl -- cotl-http-server --share-port 127.0.0.1:8080
```

每个核心启动一次上面的命令，系统会把连接分给它们；此选项在 Linux 与 FreeBSD 上可用。每个宿主有自己的 `keep` 变量与 `mode`，因此同一时刻只能运行一次的规则应当单独使用一个端口。更多说明见[并发与多核](concurrency.md)。
