# cotl-http-server

Takes requests of HTTP/1.1 and hands each to the rules of [cotl](https://cotl.dev), which answer it. It comes with each release of `cotl`, and Cargo builds it with `cargo install cotl-http-server`.

```text
# hooks.cotl
place serve pack "http_server.json"

on http_server.request "GET /health" => respond(200, text="ok")
on http_server.request "GET /users/{id}" => respond(200, json={id: event.params.id})
```

```sh
cotl-http-server --pack > http_server.json
cotl serve hooks.cotl -- cotl-http-server 127.0.0.1:8080
```

[Serve HTTP](https://cotl.dev/guide/http/) goes through a whole service, and [the reference](https://cotl.dev/reference/http-server/) has every field, option and limit.

- It is a program beside `cotl serve`, which starts it: the host of the rules listens on no port. The two speak lines of JSON, [the protocol](https://cotl.dev/reference/serve/#the-protocol) that a source of your own may speak as well.
- It has no TLS, no HTTP/2 and no WebSocket. A service that others reach stands behind a reverse proxy.
- It runs on one thread. What a connection may send has a bound, and so has every time that it may take.
- It is for Linux, macOS and FreeBSD. Its crates are `cotl-core`, `cotl-http` and `libc`.
