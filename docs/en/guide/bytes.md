---
title: "Work with bytes"
linkTitle: "Work with bytes"
weight: 47
description: "How a file of cotl reads, checks and writes what is no text: signatures, pictures, binary formats and the output of programs."
---

A `text` is always UTF-8. A picture, an archive, a signature or a message of a binary protocol is not, and is a value of another kind, `bytes`. A file writes some as `x"89 50 4e 47"`, two hexadecimal digits for each byte, with spaces wherever they help the eye.

## Text or bytes

The name that reads says which of the two it gives, and never decides it by what it finds:

| From | As a text | As bytes |
|---|---|---|
| A file | `file.read(path)` | `file.bytes(path)`, and a part of it with `from=` and `count=` |
| A program | `proc.read ["cmd"] as t` | `proc.bytes ["cmd"] as b` |
| The standard input | `script.input` | `script.bytes` |

What writes takes either: `file.write path text=b`, `input=b` of a program that is started, and `proc.write p text=b`. `out.print` writes a text, and `out.write b` writes bytes as they are.

Neither kind becomes the other by itself, since only you know which encoding is meant. Name it:

| Between bytes and | There | Back |
|---|---|---|
| The text that they are | `utf8.decode(b)` | `utf8.encode(t)` |
| Hexadecimal digits | `hex.encode(b)` | `hex.decode(t)` |
| Base64 | `base64.encode(b)`, and with `url=true` that of addresses | `base64.decode(t)`, `url=true` |
| What was compressed |  | `gzip.decode(b)`, `zlib.decode(b)`, `zstd.decode(b)` |
| A whole number | `bytes.int(b, order="big")` | `bytes.of_int(n, 4, order="big")` |
| A list of numbers from 0 to 255 | `bytes.list(b)` | `bytes.of(list)` |

What reads fails with `bad_input` where the text or the bytes are none of that encoding, so `?? x""` gives a value in its place.

## Check a signature

A service signs what it sends with a key that both sides know. The signature is of the bytes that came, so compute it before the body is read as JSON:

```cotl
# Whether the header, as `sha256=…`, is the signature of the body under this secret.
fn is_signed(body: bytes, header: text, secret: text) =
  header starts "sha256=" and hash.same(
    hash.hmac_sha256(body, key=utf8.encode(secret)),
    hex.decode(strip_prefix(header, "sha256=")) ?? x"",
  )

let BODY = utf8.encode("{\"id\": 7}")

example is_signed(BODY, "sha256=562bbf422ae72a60078c14ec5b216efa4bc1708051c2af4bd495ed3b0c2009c6", "secret") gives true
example is_signed(BODY, "562bbf422ae72a60078c14ec5b216efa4bc1708051c2af4bd495ed3b0c2009c6", "secret") gives false
example is_signed(BODY, "sha256=00", "secret") gives false
example is_signed(BODY, "", "secret") gives false
```

Compare with `hash.same`, and not with `==`. A plain comparison stops at the first byte that differs, and who may try often enough learns from its time how much was right. `cotl check` warns with `compared_signature` where a signature stands beside `==`. For the hash of a file that you download, `==` is right: nothing about it is secret.

A file may be larger than one value. `file.hmac_sha256` and `file.sha256` read it in pieces and do not hold it, and `count` leaves out a signature that stands at the end:

```cotl
# Checks a file whose last 32 bytes are the signature of all before them.
action main(path: text, key_file: text) {
  let size = file.stat(path).size
  if size < 32 { fail "the signature does not fit" }
  let signed = file.hmac_sha256(path, key=file.bytes(key_file), count=size - 32)
  if not hash.same(signed, file.bytes(path, from=-32)) { fail "the signature does not fit" }
}
```

## Take a format apart

A binary format says at which place a field stands and how long it is. `bytes.part` takes it out, and `bytes.int` reads a number, whose order of bytes you always name. Where the data is too short `bytes.part` fails with `bad_input`, so a file that was cut off is not read as wrong numbers.

```cotl
let PNG = x"89504e47 0d0a1a0a"

# The width and the height of a picture, by the first 24 bytes of its file.
fn size_of(head: bytes) {
  if not (head starts PNG) { fail "this is no PNG" }
  return {
    width: bytes.int(bytes.part(head, 16, 4), order="big"),
    height: bytes.int(bytes.part(head, 20, 4), order="big"),
  }
}

action main(files: list) {
  for f in files {
    let size = size_of(file.bytes(f, count=24))
    out.print f"{f}: {size.width} x {size.height}"
  }
}
```

`count=24` reads no more than is needed, however large the picture is. What stands at the end of a file is had with `from`: `file.bytes(f, from=-12)` gives its last twelve bytes.

Where each part says how long the next one is, go on with what is left:

```cotl
# Prints the parts of a file in which each has its length before it, in four bytes.
action main(path: text) {
  let rest = file.bytes(path)
  while len(rest) > 0 {
    let size = bytes.int(bytes.part(rest, 0, 4), order="big")
    out.print hex.encode(bytes.part(rest, 4, size))
    set rest = slice(rest, 4 + size)
  }
}
```

`bytes.part`, and `slice` of bytes, count one unit each and copy nothing worth the name, so this loop takes time in proportion to the file, also where the parts are many.

## Read what was compressed

A log that was put away is gzip mostly, what a browser or a service sends is gzip or zstd, and the data inside a PNG or a PDF is zlib. Each has a function that gives the bytes:

```cotl
# Prints the lines of a log, compressed with gzip, that hold a word.
action main(path: text, word: text) {
  let log = utf8.decode(gzip.decode(file.bytes(path)))
  out.print line each line in lines(log) where word in line
}
```

The data says how long the result is, and a few hundred bytes may give tens of millions. Nothing that you read can fill the memory: a result is no larger than a value may be. Where the data comes from someone else, say with `most` how much you expect, and what to do with more:

```cotl
# At most 1 MiB, however much the body would give.
fn content(body: bytes) = utf8.decode(gzip.decode(body, most=1048576))

example content(x"1f8b08000000000002ffcbc80400ac2a93d802000000") gives "hi"
```

What is larger than one value is read from the program that decompresses, line by line: start it with `proc.start ["gzip", "-dc", path] output="read"`, and go through `proc.lines`.

## Put one together

`+` joins two pieces, and `join` with `x""` a list of them. The parts of the example above are written so:

```cotl
fn framed(part: bytes) = bytes.of_int(len(part), 4, order="big") + part

example framed(x"0a0b") gives x"00000002 0a0b"

action main(out: text, files: list) {
  file.write out text=join([framed(file.bytes(f)) for f in files], x"")
}
```

## Hand bytes on

- **JSON, TOML and CSV have no bytes.** `json.text` fails with `wrong_kind` where it meets some, for who reads the JSON has to know what stands there. Write `base64.encode(b)` or `hex.encode(b)`, and read it back with the same name.
- **A program of a pack, and the source of `cotl serve`,** speak in JSON too. The pack says of a field or a parameter that it is bytes, with `{"type": "string", "contentEncoding": "base64"}`. The lines have base64 then, and the file has bytes: [the protocol](../reference/serve.md#the-protocol). A program that says `"bytes": true` in its `hello` can write them behind the line as they are. That saves the more time, the more bytes there are.
- **A parameter of `main`** cannot be `bytes`, for a word of a command line could be digits, base64 or a path. Take the path as a text, and read it with `file.bytes`.
- **A stream has lines of text alone.** Bytes that are too many for one value go from program to program through `pipe`, or from file to file, or are read a part at a time with `file.bytes(path, from=at, count=1048576)`.

One value of bytes has at most the bytes that a text may have: 64 MiB with `cotl run` and `cotl serve`.
