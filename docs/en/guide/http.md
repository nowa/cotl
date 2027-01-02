---
title: "Serve HTTP"
linkTitle: "Serve HTTP"
weight: 35
description: "Answer requests of HTTP with rules: routes, answers, signatures, work that takes long, tests without a server, and a reverse proxy in front."
---

A service in cotl is a file of rules. The program `cotl-http-server` comes with cotl, takes the requests and hands each to `cotl serve` as an event. A rule says which requests it takes and what the answer is. This page builds a service that deploys a site when its repository asks for it. What each field and option does is in the [reference](../reference/http-server.md).

## A first answer

Write the file of the pack once. It tells `cotl check` and the editor which events there are:

```sh
cotl-http-server --pack > http_server.json
```

Then the rule, in `hooks.cotl`:

```cotl
place serve pack "http_server.json"

on http_server.request "GET /health" => respond(200, text="ok")
```

Start it, and ask:

```sh
cotl serve hooks.cotl -- cotl-http-server 127.0.0.1:8080
```

```sh
curl -i http://127.0.0.1:8080/health
```

What stands after `--` is the source, and the host starts it. Both end with `Ctrl-C`: requests that wait are answered with 503 first.

## Routes

The text after the event says which requests a rule takes: a method and a path. `{name}` stands for one segment, and `{name...}` for all that is left:

```cotl
place serve pack "http_server.json"

on http_server.request "GET /users/me" => respond(200, text="you")
on http_server.request "GET /users/{id}" => respond(200, json={id: event.params.id})
on http_server.request "GET /files/{path...}" => respond(200, text=event.params.path)
```

The order of the rules does not matter here. `GET /users/me` goes to the first, since its path is the more specific one. Where two may take the same request and neither is more specific, the program says so at its start and shows such a request.

A path that no rule asks for is answered with 404, and a method that none takes with 405.

## What a request has

| You want | Write |
|---|---|
| The query `?page=2` | `event.query.page[0]`: a name may come several times, so each has a list |
| A header | `event.headers["x-token"]`, with the name in small letters |
| A body of JSON | `json.parse(event.body)` |
| A body of bytes | The event `http_server.bytes`, where `event.body` is bytes |

Something that is not there is a failure, and the client is answered with 500. Say with `??` what stands in its place:

```cotl
place serve pack "http_server.json"

fn page(request) = int((request.query.page ?? ["1"])[0]) ?? 1

on http_server.request "GET /posts" => respond(200, json={page: page(event)})
```

## Who may ask

Whoever reaches the port can send a request, and so can each page that is open in a browser on the machine. A rule that does something first makes sure who asks. GitHub signs each request of a webhook with a key that both sides know:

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

- **Each rule asks for the signature itself.** The rules for one path are all set off, and an answer of the first holds back no steps of the second.
- **`hash.same`** takes as long for a signature that is nearly right as for any other. `cotl check` warns where a signature is compared with `==`.
- **`mode queue 3`** does one restart at a time and lets three requests wait. A fifth is answered with 503.
- **A text from outside is an argument, never a part of a command.** With `--` before it, it is no option either.

## Work that takes long

A client waits for 30 s at the most, and GitHub for 10. Where the work takes longer, one rule answers and another works. They ask for the same requests:

```cotl
place serve pack "http_server.json"

fn is_known(request) =
  env("TOKEN") != none and hash.same(utf8.encode(request.headers["x-token"] ?? ""), utf8.encode(env("TOKEN")))

on http_server.request "POST /build" => respond(if is_known(event) then 202 else 401)

on http_server.request "POST /build" mode restart when is_known(event) {
  proc.run ["make", "site"] within=10m
}
```

The second has no answer to give, so neither the time of the answer nor a client that goes away ends it. With `mode restart` a new request ends the build that still runs.

## Try it without a server

An event is a record, so a rule can be tried with one that you write. `cotl try` says what the rule would answer and do, and does none of it:

```sh
cotl try hooks.cotl:3 --event '{"method": "GET", "path": "/health", "params": {}, "query": {}, "headers": {}, "body": "", "from": "127.0.0.1"}'
```

An `example` below a rule does the same each time the file is checked. It needs only the fields that the rule reads:

```cotl
place serve pack "http_server.json"

on http_server.request "GET /users/{id}" {
  if event.params.id == "0" { return respond(404) }
  return respond(200, json={id: event.params.id})
}
example {event: {params: {id: "0"}}} gives {answer: "respond", status: 404}
example {event: {params: {id: "7"}}} gives {answer: "respond", status: 200, json: {id: "7"}}
```

## Behind a reverse proxy

`cotl-http-server` has no TLS. A service that others reach stands behind a web server, which has the certificates and speaks HTTP/2 and HTTP/3 with the clients. For Caddy that is the whole file:

```text
hooks.example.com {
  reverse_proxy 127.0.0.1:8080
}
```

For nginx, with connections to the service that are kept:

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

- **`event.from` is then the address of the proxy.** That of the client is in `event.headers["x-forwarded-for"]`, which the line above writes over whatever the client sent.
- **The body has two limits:** nginx takes 1 MiB (`client_max_body_size`), and `cotl-http-server` 8 MiB (`--max-body`).

## As a service of the system

With systemd, in `~/.config/systemd/user/hooks.service`:

```text
[Service]
EnvironmentFile=%h/.config/hooks.env
ExecStart=%h/.local/bin/cotl serve --state %S/hooks %h/hooks/hooks.cotl -- %h/.local/bin/cotl-http-server 127.0.0.1:8080
Restart=on-failure

[Install]
WantedBy=default.target
```

The file `hooks.env` holds `HOOK_KEY=…` and is readable by you alone. `--state` keeps values of `keep` and runs that wait across a restart.

## More than one core

The rules of one `cotl serve` run on one thread. Most services wait for programs and files, and one thread is enough for them. Where it is not, several hosts have the same port:

```sh
cotl serve hooks.cotl -- cotl-http-server --share-port 127.0.0.1:8080
```

Start that line once for each core. The system shares the connections among them, on Linux and on FreeBSD. Each has its own `keep` values and its own `mode`, so a rule that may run only once at a time belongs on a port of its own. [Concurrency and several cores](concurrency.md) has more on this.
