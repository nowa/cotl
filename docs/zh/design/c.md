---
title: "在 C 程序中使用 cotl"
linkTitle: "C 接口"
weight: 45
description: "C 接口：一个头文件和一个库，让 C 程序以及任何能调用 C 函数的语言在进程内使用 cotl，包括宿主、登记函数、文件、运行与规则。"
---

`cotl.h` 与对应的库让非 Rust 程序也能嵌入 cotl。程序为[挂载点](embedding.md)上的每个事实和动作登记一个函数，加载文件，并在自己的进程内执行运行。文件的含义与在其他宿主中相同：能使用什么、检查什么、怎样计数与限制，都由语言规定。

如果程序可以启动子进程，规则也不需要查询事实，用 [`cotl serve`](../reference/serve.md) 更省事，而且它的缺陷不会影响你的程序。

## 获取库

从 0.2.4 起，每个[版本](https://github.com/nowa/cotl/releases)都为 Linux、macOS 与 Windows 提供压缩包 `cotl-c-VERSION-TARGET`，内含 `cotl.h`、动态库、静态库与许可证，解压到任何文件夹都可以使用。编译器通过 `pkg-config` 找到其中的库，程序运行时按 `rpath` 找到它：

```sh
export PKG_CONFIG_PATH=FOLDER/lib/pkgconfig
cc program.c $(pkg-config --cflags --libs cotl) -Wl,-rpath,FOLDER/lib
```

动态库在 Linux 上是 `libcotl.so.0.2`，在 macOS 上是 `libcotl.0.2.dylib`，因此程序可以使用同一条版本线中的任何版本，不会误用其他版本线。使用 Visual Studio 时，头文件在 `FOLDER\include`，链接 `FOLDER\lib\cotl.dll.lib`，并把 `FOLDER\bin\cotl.dll` 放在程序旁边。链接静态库（`libcotl.a` 或 `cotl_static.lib`）的程序要定义 `COTL_STATIC`。

其他系统可以运行 `cargo build --release -p cotl-c`，从源码构建。

头文件适用于 C11、C++11 及以上，每个函数的用途都写在其中。

## 第一个程序

一个游戏有生命值，脚本把它作为事实读取，用动作修改：

```c
#include "cotl.h"
#include <stdio.h>

typedef struct { int64_t hp; } game;

static int hp(const cotl_call *call, const cotl_value *args, size_t count, cotl_value *out) {
    (void)args, (void)count;
    *out = cotl_int(((game *)call->user)->hp);
    return COTL_DONE;
}

static int hp_add(const cotl_call *call, const cotl_value *args, size_t count, cotl_value *out) {
    game *g = (game *)call->user;
    (void)count;
    if (args[0].i > 100) {
        return cotl_failure("too_much", 8, "at most 100 at a time", 21, 1, out);
    }
    g->hp += args[0].i;
    *out = cotl_int(g->hp);
    return COTL_DONE;
}

static const char PLACE[] =
    "{\"place\": \"card\", \"level\": 2, \"packs\": [\"game\"], \"units\": 100000, \"calls\": 100}";
static const char PACK[] =
    "{\"pack\": \"game\", \"version\": 1,"
    " \"facts\": [{\"name\": \"hp\", \"type\": {\"type\": \"integer\"}}],"
    " \"actions\": [{\"name\": \"hp.add\", \"main\": \"n\", \"effect\": [\"writes\"],"
    "   \"params\": {\"type\": \"object\", \"properties\": {\"n\": {\"type\": \"integer\"}},"
    "     \"required\": [\"n\"]}}]}";
static const char CARD[] = "action play() {\n  hp.add 3\n  if hp < 10 { hp.add 2 }\n  return hp\n}\n";

int main(void) {
    cotl_host *host = NULL;
    cotl_file *file = NULL;
    cotl_run *run = NULL;
    cotl_value out = cotl_none();
    game g = {4};

    int is = cotl_host_new(PLACE, sizeof(PLACE) - 1, &host, &out);
    if (is == COTL_DONE) is = cotl_host_pack(host, PACK, sizeof(PACK) - 1, &out);
    if (is == COTL_DONE) is = cotl_host_fn(host, "hp", 2, hp, NULL, &out);
    if (is == COTL_DONE) is = cotl_host_fn(host, "hp.add", 6, hp_add, NULL, &out);
    if (is == COTL_DONE) is = cotl_host_ready(host, &out);
    if (is == COTL_DONE) {
        is = cotl_file_load(host, "card.cotl", 9, CARD, sizeof(CARD) - 1, NULL, NULL, &file, &out);
    }
    if (is == COTL_DONE) {
        cotl_drop(&out);
        is = cotl_run_start(file, "play", 4, NULL, &run, &out);
    }
    if (is == COTL_DONE) is = cotl_run_go(run, &g, 0, COTL_NOTHING, NULL, &out);
    if (is == COTL_DONE) {
        printf("%d\n", (int)out.i);
    } else {
        cotl_value json = cotl_none();
        size_t len = 0;
        const char *said;
        cotl_to_json(host, &out, &json);
        said = cotl_text_of(&json, &len);
        fprintf(stderr, "%.*s\n", (int)len, said ? said : "");
        cotl_drop(&json);
    }
    cotl_drop(&out);
    cotl_run_free(run);
    cotl_file_free(file);
    cotl_host_free(host);
    return is;
}
```

程序输出 `9`。这里的挂载点与能力包，和 `cotl check --place place.json --pack pack.json` 以及编辑器读取的是[同一份数据](../reference/packs.md)，因此应当把它们保存为文件，再把文本交给库。

## 函数的返回值

每个函数返回一个编号，并把相应的内容写入 `out`。同一编号在所有地方含义相同：

| 编号 | `out` 的内容 |
|---|---|
| `COTL_DONE` | 函数的结果 |
| `COTL_FAILED` | 失败，含 `code`、`message`、`by`、`file` 与 `line` |
| `COTL_FINDINGS` | 文件的错误，与 `cotl check --json` 列出的相同 |
| `COTL_MISUSE` | 对库的错误用法：没有执行任何操作 |
| `COTL_FAULT` | 库自身的缺陷：所涉及的对象只能释放 |

文件的诊断应当展示给编写文件的人；错误用法说明你的程序有缺陷，应当写入日志。

## 值

`cotl_value` 是一个 16 字节的结构。`none`、`bool`、`int`、`num`、`duration` 与 `time` 直接写在结构中，不需要调用函数。文本、`bytes`、列表与记录由库持有，归属只有两条规则：

1. **经 `const` 指针得到的是借用。** 传给你的函数的参数，在函数返回之前有效。
2. **写入 `out` 的内容归得到它的一方，** 用完后用 `cotl_drop` 释放。

借用的文本不能直接交出，应当用 `cotl_clone(&args[0], out)` 另建一个值。`*out = args[0]` 是错误用法，库能够识别并指出。

## 为事实与动作登记函数

- **参数** 按能力包声明的次序排列，每个参数一个值，省略的是 `none`。`cotl_call_given` 用来区分省略与写明的 `none`；`cotl_call_named` 以记录的形式给出全部参数。
- **事实** 必须立即给出值。动作可以返回 `COTL_LATER`：运行以 `COTL_NEEDS_CALL` 停下，等 `cotl_run_go` 带来结果后继续。没有登记函数的动作一律稍后完成。
- **失败** 用 `cotl_failure` 给出，`code` 由你决定。文件可以用 `else` 处理它；失败不是最终的时，也可以用 `retry` 重试。
- **自己的数据** 有两处：`call->user` 属于这次运行，`call->fn_user` 属于这个函数。
- **登记的函数不得抛出异常，也不得用 `longjmp` 离开。**

## 等待中的运行

`cotl_run_go` 一直执行到运行结束，或者需要某件事为止，并说明需要什么：稍后完成的动作、一段时间、事实的改变，或流的下一个元素。每个请求都有编号 `cotl_need_id`，答复时一并传回。因此运行可以像其他事件一样在你的事件循环中等待，不占用线程。

`cotl_run_save` 把等待中的运行写成一段文本，`cotl_run_resume` 从这段文本恢复，可以在另一个进程中，也可以使用更新版本的库。文件已经改变时不能恢复。正在读取流，或正在并发执行一组调用的运行不能保存，函数会说明原因。

## 执行规则

`cotl_rules` 执行一组文件中的[规则](../reference/rules.md)：运行何时开始、等待、结束和恢复都由它决定。你的程序告知发生了什么以及当时的时间，再用 `cotl_rules_next` 逐一取出要做的事。每件事是一个记录，`kind` 说明种类：

| `kind` | 要做的事 |
|---|---|
| `keep` | 保存 `file` 的状态 `state`，然后再取下一件 |
| `call` | 用参数 `with` 完成动作 `do`，再用 `cotl_rules_answer` 按编号 `call` 告知结果 |
| `answer` | 把应答交给发出事件 `event` 的一方 |
| `open`、`next`、`close` | 开始一个流，按编号 `call` 给出它的下一个元素，以及不再需要它 |
| `give_up` | 编号为 `call` 的调用不再需要结果 |
| `began`、`ended`、`condition_failed`、`not_set_off`、`circles`、`overfull`、`let_go` | 告知维护规则的人 |

登记的函数同样用于规则，所以只有稍后完成的动作才以 `call` 出现。有新的事情发生时，以及到了 `cotl_rules_wake` 给出的时间，再回来继续。

规则要使用[时钟](../reference/rules.md)事件时，把 `cotl_clock_pack` 给出的能力包交给宿主环境。它只有 `clock.at` 与 `clock.tick` 两个事件，由 `cotl_rules` 自己触发。规则还要读取 `clock.now` 时，改用 `cotl describe pack clock` 打印的能力包，并为这个事实登记函数。

`cotl_rules_end` 结束各次运行，或者把已保存的运行留给下次启动。此时延迟步骤可能仍在等待某个动作，应当照常取出要做的事并告知结果，直到 `cotl_rules_over` 表明已全部结束。

## 线程与上限

准备就绪的宿主可以由多个线程同时使用。文件、运行与规则只能在创建它们的线程中使用，在其他线程中使用时会返回错误用法。单个值不记录自己属于哪个线程，库无法发现这类误用：要交给另一个线程的内容，请先写成 JSON。`cotl_stop` 可以从任何线程中止正在进行的计算，例如在用户按下某个键时。一次运行能做多少，由挂载点的 [`units` 与 `calls`](../reference/limits.md#调整上限) 规定。

登记的函数可以加载文件，也可以执行其他运行，但不能继续推进或释放正在调用它的那次运行。

## 其他语言

所有函数都用指针传递值，文本都带长度，也没有必须使用的宏，所以能读取头文件的工具可以直接生成绑定。有的语言不能在运行时创建 C 函数指针，可以为所有名称登记同一个函数，再用 `fn_user` 区分。
