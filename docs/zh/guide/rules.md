---
title: "编写规则"
linkTitle: "编写规则"
weight: 30
description: "以 Level 2 结构性必停保证运行定时规则、日志流监听与双向 JSON-lines 外部事件源，并支持状态与等待现场跨重启恢复。"
---

`cotl serve FILE … [-- PROGRAM …]` 作为常驻的 Level 2 规则守护进程运行。每次事件触发的规则均受语法结构与步数/调用配额（`10,000,000` 步、`10,000` 次调用）双重保护而必然结束；单条规则运行失败只会打印一行诊断，绝不波及宿主或其他正在运行的规则。

## 1. 纯文本或 JSON 行流事件源（`place serve lines NAME`）

任何按行向标准输出打印内容的现成程序（如 `journalctl -f -o json`、`inotifywait -m`）无需任何改造即可作为事件源：JSON 对象行自动展开为 `event` 的字段，普通文本行映射为 `{line: TEXT}`：

```cotl
place serve lines journal

# Shows desktop alerts for priority 0..3 journal entries (up to 20 queued).
on journal mode queue 20 when event.PRIORITY in ["0", "1", "2", "3"] {
  proc.run ["notify-send", "--", event.SYSLOG_IDENTIFIER ?? "journal", event.MESSAGE]
}

# Logs an hourly heartbeat.
on clock.tick 1h {
  out.print f"{clock.now}: watching the journal"
}
```

```sh
cotl check journal.cotl
cotl serve --state ~/.local/state/journal journal.cotl -- journalctl -f -o json
```

## 2. 时钟事件、文件变化与跨重启状态持久化（`--state FOLDER`）

- `on clock.tick 5m`：自启动起每满 `5m` 触发一次。
- `on clock.at "08:30"`：每天按系统本地时区在 `08:30` 定点触发。
- `on file.changed "src/**/*.rs"`：符合模式的文件新建、写入、改名或删除时触发。`event.paths` 列出这些路径，保存一次只触发一次。它不需要在 `--` 之后另接程序，见[文件变化](../reference/serve.md#文件变化)。
- 指定 `--state FOLDER` 后，`keep NAME = VALUE` 持久状态以及停留在 `wait`、`wait until`、`held` 或 `every` 中的运行续体会自动原子落盘，宿主重启后原地恢复计时。

```cotl
place serve lines build

keep failures = 0

on build mode restart {
  proc.run ["make", "site"] within=5m else {
    set failures += 1
    if failures >= 3 { proc.run ["notify-send", f"the build failed {failures} times"] }
    fail failed
  }
  set failures = 0
}
example {event: {branch: "main"}, failures: 2} gives ["proc.run"] keeps {failures: 0}
```

## 3. 双向应答事件源与自定义协议（`--pack FILE`）

处理 HTTP 请求可以直接使用随 cotl 提供的事件源，见[编写 HTTP 服务](http.md)。要接入消息队列或自己的程序，只需提供一份声明了事件、应答与自定义动作的 JSON 能力包，并让你的程序通过标准输入输出按 6 种 JSON-lines 消息通信：

```json
{
  "pack": "hooks",
  "version": 1,
  "actions": [
    {"name": "http.send", "description": "Streams a status line.",
     "main": "text", "effect": ["sends"],
     "params": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}}
  ],
  "events": [
    {"name": "http.get", "description": "HTTP GET request.", "asked_for": {"type": "string"},
     "fields": {"type": "object"}, "within": 10,
     "answers": [{"name": "respond", "main": "status",
                  "params": {"type": "object", "properties": {"status": {"type": "integer"}, "text": {"type": "string"}}, "required": ["status"]}}],
     "combine": "first"}
  ]
}
```

事件源程序与 `cotl serve` 的交互消息流一目了然：

```text
source -> {"kind": "hello", "protocol": 0, "pack": "hooks", "version": 1}
host   -> {"kind": "watches", "watches": [{"watch": 1, "name": "http.get", "asked": "/health"}]}
source -> {"kind": "event", "event": 7, "name": "http.get", "watches": [1], "fields": {"path": "/health"}}
host   -> {"kind": "answer", "event": 7, "answer": "respond", "with": {"status": 200, "text": "ok"}}
```

## 4. 在运行之前试一试规则

`cotl try FILE:LINE --event JSON` 会说明一个事件是否触发该行的规则，以及规则将执行什么。`cotl try --events EVENTS FILE` 按时间播放一组事件，不需要接上事件源，也不需要等待，见[规则与时间](testing.md#规则与时间)。

## 5. 同时处理多个请求，以及使用多个核心

既要等待又要应答的规则需要写明 `mode`；规则占满一个核心的服务可以拆成多个宿主。两者的做法和注意事项见[并发与多核](concurrency.md)。
