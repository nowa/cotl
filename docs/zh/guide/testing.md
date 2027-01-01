---
title: "测试与空跑"
linkTitle: "测试"
weight: 40
description: "写在文件里的示例、文件可能执行的操作清单，以及不产生任何副作用的空跑。"
---

cotl 文件可以在运行之前完成测试，方法有三种：写在文件里的示例、文件可能执行的操作清单，以及用指定的值空跑一遍。本页统一使用下面这个脚本 `release.cotl`：

```cotl
# Puts the tag of a version on the commit that is checked out.
action main(version: text) {
  if not (version matches re"^\d+\.\d+\.\d+$") {
    script.fail f"{version} is no version"
  }
  proc.read ["git", "status", "--porcelain"] as changed
  if changed != "" { script.fail "there are changes that are not committed" }
  proc.run ["git", "tag", tag(version)]
  out.print f"tagged {tag(version)}"
}
example {version: "1.4.0", proc: {read: ""}} gives ["proc.read", "proc.run", "out.print"]
example {version: "1.4.0", proc: {read: " M a.md"}} gives ["proc.read", "script.fail"]

# The name of the tag of a version.
fn tag(version) = f"v{version}"

example tag("1.4.0") gives "v1.4.0"
```

## 写在文件里的示例

`example` 是紧挨着被测代码的测试，有两种形式：

- **测试函数：** `example VALUE gives VALUE`，两边都会求值，结果必须相等。
- **测试动作或规则：** 在它的正下方写 `example RECORD gives …`。记录中给出参数、事件，以及事实和动作的返回值，例如 `proc: {read: ""}` 就是 `proc.read` 的返回值。`gives` 后面写列表时，表示依次用到的动作：可以只写动作名，也可以连同必须相符的参数一起写，例如 `{"proc.run": {folder: "/srv/app"}}`。写其他值时，表示该动作返回的值。其后还可以用 `keeps {failures: 0}` 写明运行结束后文件的[保留值](../reference/files.md#内联示例断言example)。

示例不会真正执行任何动作，也不会实际等待。只要有一个示例不成立，文件就不会运行，因此示例不会与代码脱节。此时 `cotl check release.cotl` 会同时给出两个值：

```text
release.cotl:17:1: error bad_example: the example gives "v1.4.0", and not "1.4.0"
```

### 两次读取给不同的值

同一个事实或动作用到多次、每次要给不同的值时，在名称后面写出实参：

```cotl
# The greeting of a language, and the one of English where the language has none.
fn greeting(language) =
  let own = file.read(f"text/{language}.txt") ?? ""
  if own == "" then file.read("text/en.txt") else own

example greeting("fr") given {
  file.read("text/fr.txt"): "",
  file.read("text/en.txt"): "Hello",
} gives "Hello"
```

只写名称的值适用于其余所有调用，因此 `{"file.read": "", file.read("text/en.txt"): "Hello"}` 也可以。没有写出的参数不比较：`proc.read(["git", "status"]): ""` 适用于任何目录中的这次调用。

只给了几次调用的值、又出现与它们都不相符的调用时，示例不成立，并指出是哪次调用。`??` 与 `else` 都不处理这种情况，因此漏写的假定不会被当作文件不存在。规则见[按实参给定](../reference/files.md#内联示例断言example)。

### 测试失败时的行为

`else` 里的步骤、`retry` 的次数同样是代码，而且往往是从没有运行过的代码。在值的位置写 `fails` 与一种失败，就能测试它们：

```cotl
# 推送标签，最多三次；没有成功时说明原因。
action push(name) {
  proc.run ["git", "push", "origin", name] retry 2 wait 5s else {
    out.print f"{name}: {failed.message}"
    return false
  }
  return true
}
example {name: "v1", "proc.run": fails "no network"} gives ["proc.run", "proc.run", "proc.run", "out.print"]
example {name: "v1", "proc.run": fails {code: "exit", final: true}} gives false
```

`fails` 之后写的内容与 `fail` 相同：一个字符串，或者带有 `code`、`message`、`result`、`final` 的记录，只写需要的字段。`"file.read": fails {code: "not_there"}` 表示文件不存在，`??` 会处理这种失败。每一次尝试都以同样的方式失败。只让某一次调用失败时，在名称后面写出实参：`file.read("a.txt"): fails {code: "not_there"}`。

## 文件可能执行的操作

`cotl effects` 不运行文件，只列出其中每一处会读取或改变外部环境的动作调用：

```text
release.cotl:6: starts: proc.read ["git", "status", "--porcelain"]; in main; at most 1
release.cotl:8: starts: proc.run ["git", "tag", …]; in main; at most 1
  command from the argument version
release.cotl:9: prints: out.print f"tagged {…}"; in main; at most 1
  text from the argument version
```

写在文件里的内容会原样显示，运行时才能算出的部分显示为 `…`：这里能看出启动的程序是 `git`，标签名则要到运行时才知道。每处调用的下方列出它的[来源](../reference/cli.md#调用的来源)：`from` 表示参数由什么算出，`by` 表示参数取哪个值、或者这处调用是否发生由什么决定。因此，发送文件夹名称的文件和发送 `env("TOKEN")` 的文件，清单是不同的。运行别人或 agent 写的文件之前，先看一遍这份清单。

看过之后把清单保存下来，文件更新时就只需要看不同之处：

```sh
cotl effects --json release.cotl > release.approved.json
cotl effects --since release.approved.json release.cotl
```

清单与全部正文都相同时，第二条命令的退出码为 0，任何一项不同时为 1。见[与已批准的清单比较](../reference/cli.md#与已批准的清单比较)。

## 空跑

`cotl run --dry-run` 用真实参数走完整个脚本，但只打印每次调用，不实际执行。`--assume` 用来指定某个动作或事实的返回值：

```sh
cotl run --dry-run --assume proc.read='" M a.md"' release.cotl 1.4.0
```

```text
release.cotl:6: proc.read ["git", "status", "--porcelain"]
release.cotl:7: script.fail "there are changes that are not committed"
release.cotl:7: failed: there are changes that are not committed
```

退出状态与真实运行一致，这里是 1。`--assume` 也可以只指定一次调用，例如 `--assume 'file.read("a.txt")="red"'`；运行用到其他 `file.read` 调用、又没有为它们指定值时，空跑在那里停止，状态码为 2。也可以像示例那样指定一次失败：`--assume 'proc.read=fails "no repository"'`。只想推演文件中的某一个动作时，使用 `cotl try release.cotl:main`；要推演某一行上的动作或规则，使用 `cotl try FILE:LINE`，并用 `--event JSON` 给出规则的事件。`cotl serve --dry-run` 会监听真实事件，但只打印规则将要执行的调用。

## 规则与时间

两个事件接连到来，`held` 差一秒没有满足，或者下一个事件到来时上一次调用还没有结束：规则的问题大多出在时间和先后上。`cotl try --events` 用自己的时钟向文件中的规则播放一组事件，三分钟的等待不需要真的等：

```sh
cotl try --events hall.jsonl hall.cotl
```

`hall.jsonl` 的每一行写明何时生效，以及一个事件、某个事实的值，或者一次调用的耗时和返回值：

```json
{"at": "0s", "action": "proc.run", "takes": "15s"}
{"at": "10s", "event": "motion", "fields": {"room": "hall"}}
{"at": "5m"}
```

输出按时间列出每次运行的开始和结束、每次调用、每个改变的持久值，并说明事件为什么没有触发某条规则。完整说明见[按时间播放一组事件](../reference/cli.md#按时间播放一组事件)。

## 事后重现同一次运行

有的失败只出现在另一台机器上，或者一个月才在夜里出现一次；等到第二天早上去查，磁盘空间可能已经恢复了。这类脚本可以在运行时录下它得到的应答：

```sh
cotl run --record last.rec release.cotl 1.4.0
```

之后在自己的机器上执行 `cotl run --replay last.rec release.cotl`，就能把那次运行重做一遍：每个程序、每个文件都给出当时的应答，不对外执行任何操作，也不会真的等待，最后在同一行以同样的状态结束。想看某个值，就在那里加一行 `out.print`；写好了修复，也可以拿改过的脚本来重放。只要脚本请求的内容与录制一致，重放就会继续；一旦请求了别的内容，重放以状态码 2 结束，并指出差别：

```text
release.cotl:6: not_recorded: the script calls proc.read ["git", "status", "--porcelain", "--untracked-files=no"], and the recording has proc.read ["git", "status", "--porcelain"] here (release.cotl:6)
```

因此，重放能确认修复后的脚本走了另一条路，但不能确认这条路走得通，后者仍要实际运行一次。录制文件包含脚本读到的全部内容，包括密码，只有你本人可以打开。完整规则见[录制与重放](../reference/run.md#录制与重放)。

规则在无人值守时出错，也可以这样查。宿主录下规则所依据的一切，再由 `cotl try --events` 播放：

```sh
cotl serve --record night.jsonl hall.cotl -- ./motion
cotl try --events night.jsonl hall.cotl
```

规则没有改动时，每次运行、每次调用都照原样重现，并带有时刻，以及事件没有触发某条规则的原因。改过规则之后再播放，看到的是新规则在同样情形下的做法，录制中没有的调用会逐一标出。遇到不同之处播放不会停下，因为其余规则的表现仍然有参考价值。录制文件与上文手写的事件文件是同一种格式：只留下有关的几行，再删去首行的 `files`，就可以与规则一起保存，用作测试。完整规则见[录制](../reference/serve.md#录制)。

## 离限额还有多远

每个挂载点都限制一次运行的[步数与调用次数](../reference/limits.md)，具体数值由宿主设定。短数据试不出问题，真实数据变长后才会超限，所以要用预期中最大的数据来测。

`place.json` 中的挂载点把一次运行限制在 100,000 步。下面是 `build.cotl`，第二个示例是预期中最长的输出，用表达式生成，不必写出全文：

```cotl
place "place.json" pack "build.json"

# Says how many errors a build has printed.
on build.ended {
  let wrong = [line for line in lines(event.output) where line starts "error"]
  if len(wrong) > 0 { out.print f"{len(wrong)} errors, the first: {wrong[0]}" }
}

example {event: {output: "ok\nerror: no file"}} gives ["out.print"]
# The longest output that a build is to have.
example {event: {output: join(["ok" for _n in range(10000)], "\n")}} gives none
```

示例按这个挂载点的限额求值，超限就不成立。以后有人改了规则，或者宿主调低了限额，`cotl check` 会在加载之前报告。把 10000 改成 30000：

```text
build.cotl:11:1: error bad_example: the example of the rule `on build.ended` fails with `limit`: the work passed the limit of 100000 units, and was to give none
```

这里写 `gives none`，不写 `gives []`：列表只说明依次用了哪些动作，运行中途失败时也可能成立。

规则带有 `when` 时，这两种写法都发现不了条件超限。条件求值失败和条件不成立一样，都算没有触发，结果也都是 `none`。这时要让最大的事件使条件成立，并写出预期的动作，例如 `errors.cotl`：

```cotl
place "place.json" pack "build.json"

on build.ended when len([line for line in lines(event.output) where line starts "error"]) > 0 {
  out.print "the build has errors"
}
example {event: {output: f"{join(["ok" for _n in range(10000)], "\n")}\nerror: no file"}} gives ["out.print"]
```

也可以把条件写成函数，单独给它写示例。

想知道具体用了多少，就用 `cotl try`。用 `cotl serve --record` 录下一天的真实事件，再播放一遍，最后两行就是这一天里条件单次求值和单次运行最多的用量：

```sh
cotl try --events day.jsonl errors.cotl | tail -n 2
```

```text
10m: a condition used at most 40,950 of 100,000 units
10m: a run used at most 472 of 100,000 units, 1 of 50 calls
```

步数与机器快慢无关，在自己的机器上得到的数字，在别处也一样。离限额太近时：

- **先缩短，再遍历。** 只需要开头时，用 `slice(event.output, 0, 4000)` 截短以后再拆成行。
- **避免在循环里查找列表。** `x in list` 会从头查起，两个各有 1,000 个元素的列表逐一比对，就要约 500,000 步。
- **先判断便宜的条件。** `and` 左边不成立时，右边不会求值。

## 在持续集成中使用

```sh
cotl fmt --check *.cotl
cotl check *.cotl
```

只要有文件需要修改，这两条命令就以状态 1 退出。`cotl check --json` 会把每个问题打印为一行 JSON 对象。
