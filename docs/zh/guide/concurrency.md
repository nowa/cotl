---
title: "并发与多核"
linkTitle: "并发与多核"
weight: 45
description: "脚本与服务中哪些工作可以同时进行，哪些会用上多个 CPU 核心，以及怎样把一个服务分到多个核心上。"
---

一次运行同一时刻只执行一个步骤，两次运行也绝不会同时读写同一个值，因此 cotl 没有线程和锁需要你来编写。文件只说明哪些工作可以同时进行，其余由运行它的程序负责：

| 你的情况 | 写法 | 效果 |
|---|---|---|
| 脚本主要在等待程序、文件或时间 | 批量调用加 `each X in LIST concurrent N` | 各次调用在同一次运行内轮流执行，它们等待的事情同时进行。 |
| 脚本自身的计算量大 | 把计算写成文件中的动作，用 `each X in LIST parallel N` 调用 | 每次调用都是一次独立的运行，各占一个核心。 |
| 规则需要等待程序或调用 | `mode parallel N` 或 `mode queue N` | 各次运行在一条线程上轮流执行，它们等待的事情同时进行。 |
| 某条规则含有耗时的计算 | 把计算写成文件中的动作，用 `each X in LIST parallel N` 调用 | 各次调用在其他核心上执行，其他运行照常推进。 |
| 计算量超过规则的步数上限 | 由规则启动一个脚本 | 规则等待期间由脚本计算，脚本没有这个上限。 |
| 所有规则加起来占满了一个核心 | 启动多个 `cotl serve`，各自处理一部分事件 | 每个进程各用一个核心。 |

## 脚本中的并发

```cotl
# Counts the errors in each log of a folder, and packs the logs that have any.

action _errors(log: text) {
  let found = 0
  for line in file.lines(log) where "ERROR" in line { set found += 1 }
  return {log: log, found: found}
}

action main(folder: text, cores: int = 4) {
  _errors f each f in file.glob(path.join(folder, "*.log")) parallel cores as counts
  let bad = [c.log for c in counts where c.found > 0]
  proc.run ["gzip", "-k", f] each f in bad concurrent 8
  out.print f"{len(bad)} of {len(counts)} logs have errors"
}
```

- **按每次调用做什么来选择。** 以等待为主的用 `concurrent`，由 cotl 自身计算的用 `parallel`。对于 `proc.run` 这类能力包动作，两者效果相同，因为启动的程序本来就是独立进程。
- **`parallel` 的各次调用不共享任何数据。** 它只得到入参，只交回返回值或失败。它不能读标准输入，也不能操作其他步骤启动的程序，`cotl check` 会在运行之前指出这类用法。让每次调用返回自己的结果，等批量调用结束后再汇总，就像上面的 `main` 那样。
- **结果与谁先完成无关。** 返回的列表保持元素原来的顺序；有多次调用失败时，该步骤以其中最靠前的元素的失败结束。
- **每一份工作要足够大。** 把一次调用交给一个核心约需一微秒，所以每一份的耗时应当远大于此：按文件拆分，而不是按行；一次处理一千个数，而不是一个。
- **根据工作性质确定 N。** 计算任务的 N 超过核心数就不再有收益；启动程序或发送请求时，N 取决于对方能承受多少。一个脚本最多同时进行 64 次调用。

## 应答请求的规则

`cotl serve` 在一条线程上接收事件，并执行所有规则的步骤。某次运行在等待程序、事件源的动作或时间时，其他运行照常推进，所以一个宿主可以同时等待几百件事。要让服务正确而且及时，请养成三个习惯。下面的例子使用[编写规则](rules.md)中的能力包 `hooks.json`。

**需要应答的规则同时处理 64 个请求。** 规则头没有写 `mode` 时就是如此，因此上一次运行仍在等待时到来的请求也会得到应答。写 `mode parallel N` 可以指定别的数目。写 `mode single` 时，这样的请求不会触发规则，只会得到空的应答。对于负责拦截的规则，这等于放行：两个编辑同时到来，而规则要先用 `git` 查询分支时，只有一个会被拒绝，另一个会通过。超出 64 个的请求同样会被略过。应答中的 `busy` 是略过这次请求的规则数；先提问再行动的程序，应当把不为 0 的 `busy` 视为“未作判断”，而不是“允许”。

```cotl
place serve pack "hooks.json"

# At most 64 reports are made at a time.
on http.get "/report" mode parallel 64 {
  proc.read ["make-report", "--", event.id] within=8s as report else {
    return respond(503, text="the report is not ready")
  }
  return respond(200, text=report)
}
```

**在等待结束之后，用一条 `set` 完成对持久值的读取和修改。** 某次运行等待期间，其他运行可能已经改过这个值。如果先用 `let` 存下旧值，等待之后再写回去，就会覆盖其他运行的修改：

```cotl
place serve pack "hooks.json"

keep sent = 0

on http.get "/send" mode parallel 64 {
  # Not `let before = sent` here and `set sent = before + 1` below: of five requests at once,
  # that would count one.
  proc.run ["send-mail", "--", event.to]
  set sent += 1
  return respond(200, text=f"{sent} sent")
}
```

**不要在这条线程上做耗时的计算。** 某次运行在计算时，其他运行都要等到它开始等待或者结束。宿主环境的步数上限限定了这段时间的长度。计算量大的部分应当写成文件中的动作，用 `parallel` 调用，只有一个元素时也是如此。这些调用在其他线程上执行，其他运行照常推进：

```cotl
place serve pack "hooks.json"

on http.get "/sizes" mode parallel 4 {
  _lines f each f in file.glob(path.join(event.folder, "*.log")) parallel 8 as counts
  return respond(200, text=f"{sum(counts)} 行")
}

action _lines(f: text) {
  return len(lines(file.read(f)))
}
```

这些调用与所属的运行共用一份步数上限，因此只能让应答更早给出，不能容纳更多的计算。计算量超过上限时，交给由规则启动的脚本：

```cotl
place serve pack "hooks.json"

on http.get "/errors" mode parallel 4 {
  proc.read [script.tool, "run", f"{script.dir}/errors.cotl", event.folder] within=8s as said
  return respond(200, text=said)
}
```

## 把服务分到多个核心上

先看瓶颈在哪里。如果宿主的 CPU 占用远低于一个核心，时间就花在规则所等待的事情上，增加宿主没有帮助。如果宿主已经占满一个核心，就启动多个宿主，把事件分给它们。每个宿主都是独立的进程，彼此不共享数据，也不需要锁。

怎样划分事件，取决于规则保存了什么：

- **不保存任何值，或者保存的值与其他请求无关：** 怎样划分都可以。可以由负载均衡器分发请求，也可以让每个事件源都用 `SO_REUSEPORT` 打开同一个端口，由系统分配连接。
- **按用户、房间或连接保存了值：** 同一个键的所有事件必须交给同一个宿主。由前端程序接收请求，计算键的哈希，再转交给对应的宿主。如果改为轮流分发，四个宿主就会各自只统计到某个用户的一部分操作。

前端程序可以为每个宿主监听一个 socket，并在其上使用[事件源协议](../reference/serve.md#交互协议)通信。这样，每个宿主的事件源就只是一条通往该 socket 的连接：

```sh
for k in 0 1 2 3; do
  cotl serve --state "state/$k" rules.cotl -- nc -U "run/$k.sock" &
done
```

一个宿主变成多个之后，下列各处会有所不同：

| 部分 | 有多个宿主时 |
|---|---|
| `--state` | 每个宿主使用自己的目录。第二个宿主如果使用同一个目录，会以状态码 2 结束。 |
| `on clock.tick`、`on clock.at` | 每个宿主都会各执行一次。请把这类规则单独放在一个文件里，只交给一个宿主运行。 |
| `mode queue 20`、`mode parallel 8` | 这个数字只约束一个宿主。四个宿主合计最多可以有 32 次运行同时进行。 |
| 顺序 | 同一个宿主按事件到达的顺序处理。不同宿主之间没有先后保证。 |
| `--record` | 每个宿主写出自己的录制文件，可以单独播放。两个宿主之间的先后关系不会出现在任何一份录制中。 |
| 宿主的数量 | 它决定每个键归哪个宿主。改变数量后，一些键会换到别的宿主，而那里没有之前为它保存的值。因此一开始就应当启动比目前所需更多的宿主：空闲的宿主自身占用的内存不到 1 MB，也不消耗 CPU。 |

## 在自己的程序中

用 `cotl-rules` 触发规则的 Rust 程序也按同样的方式划分：每条线程一个 `Rules`，各自处理一部分事件，并有自己的状态。`Host` 包含宿主环境与能力包，只需创建一次，再为每条线程克隆一份。`Rules` 以及它的运行和值始终留在创建它们的线程上。参见[嵌入](../design/embedding.md)。

## 只能使用一个核心的部分

有两件事不会因为核心增多而变快：一次运行自身的各个步骤（带 `parallel` 的调用除外），以及读写同一个持久值的所有事件。正因如此，规则的行为才容易推断，录制也才能准确地重现。

有时一个值需要承受的修改超出了一个核心的能力，例如所有请求共用的限流计数，或者交易所的订单簿。这样的值不要放在规则里，应当交给数据库，或者由你自己的程序通过[能力包](../reference/packs.md)提供，再由规则用动作去请求。这样，规则负责说明允许什么、按什么顺序进行，而真正需要全部核心的那一件事由该程序完成。
