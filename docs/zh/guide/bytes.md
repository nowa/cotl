---
title: "处理二进制数据"
linkTitle: "处理二进制数据"
weight: 47
description: "怎样读取、校验和写出不是文本的内容：签名、图片、二进制格式，以及程序的原始输出。"
---

`text` 一定是 UTF-8 文本。图片、压缩包、签名和二进制协议的消息不是文本，它们是另一种值：`bytes`。在文件里写作 `x"89 50 4e 47"`，每个字节两位十六进制数字，可以随意用空格分组。

## 文本还是字节

用哪个名称读取，就得到哪种值，不会因内容不同而改变：

| 来源 | 得到文本 | 得到字节 |
|---|---|---|
| 文件 | `file.read(path)` | `file.bytes(path)`；加 `from=` 与 `count=` 只读其中一段 |
| 程序 | `proc.read ["cmd"] as t` | `proc.bytes ["cmd"] as b` |
| 标准输入 | `script.input` | `script.bytes` |

写出时两种都接受：`file.write path text=b`、启动程序时的 `input=b`、`proc.write p text=b`。`out.print` 只写文本，`out.write b` 把字节原样写出。

两种值不会自动互相转换，因为只有你知道用的是哪种编码。转换时要写明：

| 字节与什么转换 | 转过去 | 转回来 |
|---|---|---|
| 它所表示的文本 | `utf8.decode(b)` | `utf8.encode(t)` |
| 十六进制数字 | `hex.encode(b)` | `hex.decode(t)` |
| Base64 | `base64.encode(b)`；网址中的写法加 `url=true` | `base64.decode(t)`，同样可加 `url=true` |
| 压缩的数据 |  | `gzip.decode(b)`、`zlib.decode(b)`、`zstd.decode(b)` |
| 整数 | `bytes.int(b, order="big")` | `bytes.of_int(n, 4, order="big")` |
| 由 0 到 255 的整数组成的列表 | `bytes.list(b)` | `bytes.of(list)` |

解码时内容不符合该编码，以 `bad_input` 失败，因此可以用 `?? x""` 给出替代值。

## 校验签名

对方用双方都知道的密钥为它发送的内容签名。签名针对收到的原始字节，所以要在把正文解析为 JSON 之前计算：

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

比较签名要用 `hash.same`，不要用 `==`。普通比较在第一个不同的字节处停止，攻击者反复尝试，就能从耗时得知猜对了多少。`cotl check` 发现签名出现在 `==` 一侧时，给出告警 `compared_signature`。校验下载文件的哈希时用 `==` 没有问题，因为它不是机密。

文件可能大到一个值放不下。`file.hmac_sha256` 与 `file.sha256` 分段读取文件，不把内容留在内存里；签名附在文件末尾时，用 `count` 把它排除在外：

```cotl
# Checks a file whose last 32 bytes are the signature of all before them.
action main(path: text, key_file: text) {
  let size = file.stat(path).size
  if size < 32 { fail "the signature does not fit" }
  let signed = file.hmac_sha256(path, key=file.bytes(key_file), count=size - 32)
  if not hash.same(signed, file.bytes(path, from=-32)) { fail "the signature does not fit" }
}
```

## 解析二进制格式

二进制格式规定每个字段的位置和长度。用 `bytes.part` 取出一段，用 `bytes.int` 读取其中的整数；字节序必须写明。数据不够时 `bytes.part` 以 `bad_input` 失败，被截断的文件不会读出错误的数。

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

`count=24` 只读取需要的部分，与图片大小无关。要取文件末尾的内容，用 `from`：`file.bytes(f, from=-12)` 返回最后 12 个字节。

如果每一段前面写着这一段的长度，就反复处理剩余部分：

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

`bytes.part` 与用于字节的 `slice` 固定计 1 步，也基本不复制内容，因此即使分成很多段，这个循环的耗时也只与文件大小成正比。

## 读取压缩的数据

归档的日志大多是 gzip，浏览器与服务发来的内容是 gzip 或 zstd，PNG 与 PDF 内部的数据是 zlib。每种格式都有一个函数，给出压缩前的字节：

```cotl
# Prints the lines of a log, compressed with gzip, that hold a word.
action main(path: text, word: text) {
  let log = utf8.decode(gzip.decode(file.bytes(path)))
  out.print line each line in lines(log) where word in line
}
```

结果有多长由数据决定，几百个字节可以解出几千万个字节。读取的数据不会因此占满内存：结果不能超过一个值的上限。数据来自他人时，用 `most` 写明预期的上限，并决定超过时怎么办：

```cotl
# At most 1 MiB, however much the body would give.
fn content(body: bytes) = utf8.decode(gzip.decode(body, most=1048576))

example content(x"1f8b08000000000002ffcbc80400ac2a93d802000000") gives "hi"
```

一个值放不下的内容，可以从解压程序逐行读取：用 `proc.start ["gzip", "-dc", path] output="read"` 启动它，再遍历 `proc.lines`。

## 拼接字节

`+` 连接两段字节，`join` 配合 `x""` 连接一个列表。上例读取的文件可以这样写出：

```cotl
fn framed(part: bytes) = bytes.of_int(len(part), 4, order="big") + part

example framed(x"0a0b") gives x"00000002 0a0b"

action main(out: text, files: list) {
  file.write out text=join([framed(file.bytes(f)) for f in files], x"")
}
```

## 把字节交给别人

- **JSON、TOML 与 CSV 没有字节类型。** `json.text` 遇到字节以 `wrong_kind` 失败，因为读取 JSON 的一方必须知道那里是什么编码。请写 `base64.encode(b)` 或 `hex.encode(b)`，读回时用对应的函数。
- **能力包的程序与 `cotl serve` 的事件源**也用 JSON 通信。在能力包中用 `{"type": "string", "contentEncoding": "base64"}` 声明某个字段或参数是字节，协议行里就是 base64 文本，而文件里得到的是字节，见[交互协议](../reference/serve.md#交互协议)。程序在 `hello` 中写 `"bytes": true` 之后，可以把字节原样写在报文行后面；字节越多，省下的时间越多。
- **`main` 的参数**不能是 `bytes`，因为命令行上的词可能是十六进制数字、base64 或路径。请用文本接收路径，再用 `file.bytes` 读取。
- **流只产出文本行。** 大到一个值放不下的内容，可以用 `pipe` 在程序之间传递，可以写入文件，也可以用 `file.bytes(path, from=at, count=1048576)` 分段读取。

一个字节值的长度上限与文本相同：在 `cotl run` 与 `cotl serve` 中为 64 MiB。
