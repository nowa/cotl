---
title: "cotl-http-server"
weight: 135
group: tool
description: "The source that hands requests of HTTP to rules: its events, what a rule asks for, answers, limits and the command line."
---

`cotl-http-server` is a source that comes with cotl. It takes requests of HTTP, hands each to `cotl serve` as an event, and sends the client what the rules answered. Its pack is `http_server`. The host itself still listens on no port.

[Serve HTTP](../guide/http.md) goes through a whole service, from the first answer to a reverse proxy.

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

## The program

- **The command line** is `cotl-http-server [OPTION …] ADDRESS:PORT`. The address is always written: an IP address and a port, as `127.0.0.1:8080` or `[::1]:8080`. With the port `0` the system chooses one. The program takes connections only once it has the address and has found nothing wrong with what the rules ask for, and then writes one line on its standard error, `cotl-http-server: listening on ADDRESS:PORT`. Where the command line does not fit, the address cannot be had or a rule asks for something that is wrong, it says why and ends with status 2, and the host ends with it.
- **`--pack`** writes the file of the pack on the standard output and ends. With `place serve pack "http_server.json"` in the first line of a file of rules, `cotl check`, an editor and the host all read it. The `version` of the pack is raised only where something that is there changes its meaning.
- **The version of HTTP.** The program takes requests of HTTP/1.1 and HTTP/1.0. It has no TLS, no HTTP/2 and no WebSocket. A service that others reach should stand behind a reverse proxy, which has TLS, the certificates, and HTTP/2 and HTTP/3 towards the clients. HTTP/1.0 is taken because some proxies speak it to what is behind them unless they are told otherwise, as nginx did before 1.29.7.
- **Connections.** A connection of HTTP/1.1 is kept for the next request, and one of HTTP/1.0 is closed after its answer. The requests of one connection are done one after another: the next is read once the answer to the one before has been sent. An answer has a `content-length`, but for those with 204 and 304, and is never chunked. To a request with `expect: 100-continue` the program sends `100 Continue` once it has decided to read the body.

## The events

The two differ in the type of `body` alone:

| Event | `body` |
|---|---|
| `http_server.request` | A text. Where the body is not UTF-8, the program answers 400 itself and there is no event. A character set in `content-type` is not looked at |
| `http_server.bytes` | Bytes, whatever they are |

| Field | Meaning |
|---|---|
| `method` | The method, as `"GET"`, in the letters that the request has |
| `path` | The path, decoded. It begins with `/` and has nothing of the query |
| `params` | A record: the text that stands for each `{name}` of what the rule asks for |
| `query` | A record: for each name of the query a list of texts, since a name may come several times. `?a=1&a=2&b` is `{a: ["1", "2"], b: [""]}`, and a `+` is a space |
| `headers` | A record: the headers, with names in small letters. The values of a name that comes several times are joined with `, `, those of `cookie` with `; ` |
| `body` | The body, empty where there is none |
| `from` | The IP address of the other side, without a port. Behind a reverse proxy it is that of the proxy |

## What a rule asks for

What a rule asks for says which requests it takes, as `"METHOD PATH"`, for example `"GET /users/{id}"`. Without a method it takes any. It cannot be left out: that is an error at the start.

- A method has capital letters, digits, `-` and `_`. A path begins with `/`, and its segments stand between slashes. A segment is written decoded, as `/价格`, and has no `%`, `?`, `#` or control character. `/users` and `/users/` are two paths.
- `{name}` is a whole segment, and stands for one that is not empty. `{name...}` is the last segment, and stands for all that is left of the path, which may be nothing: `"/files/{path...}"` takes `/files/` and `/files/a/b`, and not `/files`. The name is written as that of a variable, and stands once in what one rule asks for.
- **A request goes to one of them alone.** Of those whose method and path fit, it is the one whose path is more specific, and of two with the same path the one that names a method. A path is more specific than another where every path that fits it fits the other, and not the other way round: `/users/me` is more specific than `/users/{id}`, and that more than `/users/{rest...}`.
- **Where nothing decides, it is an error.** Where two may take the same request and the rule above does not say which does, the program ends at its start and shows a request that fits both. `"GET /posts/{id}"` and `"GET /{kind}/latest"` both fit `GET /posts/latest`. So it is where the same is asked of `http_server.request` and of `http_server.bytes`, since a body has one of the two types.
- **Several rules may ask for the same, letter for letter.** They have the same event, and the first answer in the order of the files and the lines counts (`combine` is `"first"`). The answer of one rule does not hold back the steps of another ([Events and rules](serve.md#events-and-rules)). So where the first answers 401, the second still says the same condition in its own `when`, as above.
- **A wide path is no check in front of the others.** `"/api/{rest...}"` has only the requests that nothing more specific takes, and does not see those of the others first. What every request is held to is a `fn` that the `when` of each rule uses.
- **`HEAD`** is looked for among what names `HEAD`, and where none of it fits, as a `GET` would be. The rule still has `"HEAD"` in `event.method`. The program writes the `content-length` as ever and sends no body.

## How a path is decoded

A path is split at each `/`, and each segment is decoded then. These requests are answered with 400 and go to no rule: one with a `%` without two hexadecimal digits behind it; one that is not UTF-8 once it is decoded, or has a NUL; one with a `%2F` in its path, in capital or small letters; one with a segment that is `.` or `..` once it is decoded; and one where a value of `params` begins with `/`. The first two hold for the query as well, where a `%2F` is decoded as ever. So the value of a `{name}` has no `/`, and a value of `params` behind the name of a folder leads nowhere outside that folder, but for symbolic links. Where the value of a `{name}` goes into an address, it goes through `url.encode`, since it may still have a `?`, a `#` or a `%`.

## The answer

The answer is `respond(status, text=, json=, bytes=, headers=)`:

- `status` is a whole number from 200 to 599. At most one of `text`, `json` and `bytes` is given, and without any the body is empty. 204, 205 and 304 have no body.
- Without a `content-type`, it is `text/plain; charset=utf-8` for `text`, `application/json` for `json` and `application/octet-stream` for `bytes`.
- A value of `headers` is a text, or a list of texts for a name that has several lines, as `{"set-cookie": ["a=1", "b=2"]}`. The program writes `connection`, `content-length`, `date` and `transfer-encoding`, and they cannot be given.
- Where an answer does not hold to this, or a header has a name or a value that may not stand there, as one with a line break, the client is answered with 500, and the program says why on its standard error.
- A run has ended once it has answered. To answer first and work afterwards takes two rules that ask for the same: the one that answers stands first, and the one that works does not answer. Neither the time of the answer nor a client that goes away ends the second.

## The status where nothing was answered

| What happened | Status |
|---|---|
| No path that a rule asks for fits | 404 |
| A path fits and the method does not | 405, with the methods that do in `allow`, and `HEAD` among them where `GET` is |
| The host handed the event to no rule (`refused`), as where it is ending | 503 |
| The `when` or the run of a rule failed (`failed`) | 500 |
| The time of the answer is over, or the host ended before the rule did (`late`) | 504 |
| A rule did not run because of its `mode` (`busy`), as where `mode queue 3` is full | 503 |
| None of these: a rule saw the event and gave no answer | 404 |

- Of several, the one that stands first counts. Where a rule answered, its answer does.
- The body is the phrase of the status and nothing of what failed. The host says that on its standard error.
- A `when` that reads a header which is not there fails, and the client is answered with 500 and not with 401 or 404. What a request may lack has a `??`, as `request.headers["x-signature"] ?? ""` above.

## The time of the answer

The time of the answer is counted by the program, from when it hands the event to the host, with the time in a `queue`. The events of the pack have no `within`. When it is over, the client is answered with 504 and the program sends the host a `cancel`. It sends one as well where the client closes the connection before it was answered, also where it closes its sending side alone.

## Limits

Each limit has an option. A size is a number of bytes, or has `KiB` or `MiB` behind it. A time is written as a duration of cotl:

| Limit | Option | Default | Past it |
|---|---|---|---|
| The line of the request and its headers | `--max-head` | 32 KiB | 431, and the connection is closed |
| The body of one request | `--max-body` | 8 MiB | 413, and the connection is closed without the rest being read |
| All bodies that the program holds, with the answers that are not sent | `--max-held` | 256 MiB | A new request is answered with 503 |
| Open connections | `--max-connections` | 1,000 | No further one is taken, and the system lets them wait |
| The time to read a head | `--head-within` | `10s` | The connection is closed |
| The time to read a body | `--body-within` | `60s` | 408, and the connection is closed |
| The time of the answer | `--answer-within` | `30s` | 504 |
| The time in which a client reads nothing | `--write-within` | `60s` | The connection is closed |
| The time between two requests | `--idle` | `75s` | The connection is closed |

### The length of an event

The whole line of an `event`, and the bytes that go with it, are each within what the host says under `limits` in its `watches` ([The protocol](serve.md#the-protocol)). A request that would be longer is answered with 413, the connection is closed, and nothing of it goes to the host. That bound holds beside `--max-body`, so the program follows a `--place` that lowers or raises `limits.text`. Where the host names no bound, it is 64 MiB.

## Requests that are not well formed

Where two programs read two different requests in the same bytes, one may get past what the proxy checks. So these are answered with 400, the connection is closed, and nothing is guessed: one with a `content-length` and a `transfer-encoding`; one with several `content-length`, or with one that is no decimal number; one whose `transfer-encoding` is not `chunked`, or that has one in HTTP/1.0; one of HTTP/1.1 without a `host`, or with several; one with white space between the name of a header and the colon; one with a header that goes on in the next line; one with a line that does not end with CRLF; and one with a control character in the line of the request or in a header. `CONNECT` and `OPTIONS *` have no path and are answered with 400 as well.

## The end

When the standard input of the program is closed, or at `TERM` or `INT`, it takes no more connections, answers 503 to the requests that still wait, sends the answers that it has for 3 s at the most, and ends with status 0.

## Several processes

The rules of one host run on one thread, and calls with `parallel` use the other processors. Where one host is not enough, several are started:

- With `--share-port` several `cotl-http-server` of one user have the same address and port, and the system shares new connections among them. It is there on Linux and FreeBSD. macOS does not promise to share them so, and the option ends the program with status 2 there.
- Each host has its own kept values and its own `mode`, and knows nothing of the others: `mode single` holds for the runs of one host. Where a key should always go to the same host, give each host a port of its own and let the reverse proxy choose by the key.
