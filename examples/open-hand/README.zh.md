# 明牌

*先看清，再出牌。* · [English](README.md)

一款十二关的解谜纸牌游戏，也是一个内嵌 cotl 的完整程序。每一关有几摞积木、几张牌和几点力气，把积木全部敲空即可过关，而每关只有一种解法。

每张牌都是一个 cotl 文件。把牌举到一摞积木上方，就能看到它打在这里的结果：游戏已经在桌面的副本上把这个文件真正运行了一遍。把牌翻过来，背面就是它的源码，可以改一个数字，也可以整张重写，然后试跑一局。

## 开始玩

需要 [Rust](https://rustup.rs)（含编译目标 `wasm32-unknown-unknown`）和 [cotl](https://cotl.dev/zh/learn/)：

```text
$ cotl run build.cotl page
$ xdg-open target/open-hand.html
```

生成的网页只有一个文件，不需要服务器，也不从别处加载任何内容。

## 它展示了怎样内嵌 cotl

| 游戏里 | cotl 提供的能力 | 代码位置 |
|---|---|---|
| 牌可以读取桌面，可以敲、加、抽牌、退力气、掷骰子、请玩家选一摞，除此之外什么也做不了。 | 程序以两个 JSON 文件声明提供哪些事实与动作 | `rules/src/pack.json`、`rules/src/place.json` |
| 出牌之前就能看到结果，每一摞、每一种选择都有。 | 在桌面副本上执行同一次运行，所有改动都经过程序提供的动作 | `Game::preview` |
| 牌请你再选一摞时会停下来等。此时关掉网页，回来还能接着打。 | `Run::written` 把等待中的运行转成一个值，`Loaded::resume` 从这个值继续 | `card.rs` 的 `go_on` |
| 停不下来的牌整张不算数，也不扣力气。 | 挂载点的 `units` 与 `calls`；超出后以错误码 `limit` 失败，程序丢弃副本 | `card.rs` 的 `drive` |
| “大礼”的正面有一件事没有说。改过的牌会列出它能做的每件事。 | `Loaded::effects` 无需运行，即可列出文件能用到的每一处动作 | `Card::reach` |
| 改牌时写错了，立刻指出在哪一行。 | `cotl_core::load` 给出每个问题的位置，多数还附有改法 | `Card::read` |
| 骰子在每台机器上点数一致，解法可以用链接重演。 | 文件自身没有时钟，也没有随机数，读到的一切都来自程序 | `random.rs` |

## 目录

| 目录 | 内容 |
|---|---|
| `cards/` | 牌，每张一个 cotl 文件 |
| `levels/` | 关卡：积木高度、力气、手牌、牌堆与骰子的种子 |
| `rules/` | Rust 编写的规则，不读写文件，不访问时钟与网络 |
| `wasm/` | 供网页调用的规则：三个函数，以 JSON 交换数据 |
| `web/` | 网页。游戏的任何结果都不由它决定 |
| `cli/` | 不带网页的版本：`check` 穷举每一关的全部走法；`talk` 逐行读取 JSON 提问并逐行作答 |

`cotl run build.cotl check` 运行全部测试，并穷举每一关的走法，确认只有一种解法（互不影响的牌换个先后，仍算同一种）。

## 写一张自己的牌

一张牌要有一个名为 `play` 的动作，唯一的形参是出牌所在的那摞积木。`let cost` 写明所需的力气，省略时为 1。

```cotl
let cost = 2

action play(stack) {
  defer { refund 1 }
  knock 4 at=stack
  pick other_than=stack as next
  knock 2 at=next
}
```

把文件放进 `cards/`，在某一关的 `hand` 里写上它的名字，再到 `web/words.js` 补上它的文字与图案。然后运行 `cotl run build.cotl check`，就能知道这一关有几种解法。

单独检查一张牌时，要指明游戏提供了什么；`cotl effects` 会列出它能做的每件事：

```text
$ cotl check --place rules/src/place.json --pack rules/src/pack.json cards/chain.cotl
$ cotl effects --place rules/src/place.json --pack rules/src/pack.json cards/chain.cotl
```
