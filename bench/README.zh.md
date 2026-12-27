# cotl 的性能基线

本目录测量语言各部分的开销，并把每次改动与已记录的基线比较。它不作为 crate 发布。

## 测量项

| 分组 | 测量项 | 单位 |
|---|---|---|
| 启动 | `start_empty`、`start_ten`：用 `cotl run` 运行没有任何步骤的脚本，以及启动十个程序的脚本 | 整个进程 |
| 程序 | `cond`、`sum_of`、`fib`、`words`、`append`、`join_of`、`fields`、`records`、`order`、`pattern`、`texts`、`json_read`、`json_write`、`shell_seen`、`times`：[programs.cotl](src/programs.cotl) 中的各个 `let` | 一次循环、一次调用或一个元素 |
| 动作 | `action`：循环体中调用一次宿主动作 | 一次循环 |
| 读取 | 对 1,800 行的文件执行 `load`、`format`、`effects`、`examples`，以及构建 `cotl run` 所用 place 的 `host` | 一行；`examples` 为一个示例，`host` 为一次构建 |
| 规则 | `rules_1`、`rules_100`、`rules_1000`：一个事件在相应数量的规则中触发其中一条；`rules_load`：读取 1,000 条规则 | 一个事件；`rules_load` 为一条规则 |
| 编辑器 | `edit`：在 1,800 行文件的中部修改一处，直到得到诊断；`complete`：再加一次补全 | 一次修改 |

每个测量项记录两个数值：

- **`instructions`**：每个单位在用户态执行的指令数，由 Cachegrind 统计。测量项按设定轮数运行一次、再以零轮运行一次，两者之差除以单位数，因此准备工作不计入。启动类测量项统计整个进程。
- **`heap`**：运行一轮时进程堆内存的峰值字节数，由 DHAT 统计，包含测量项所处理的数据。

无论机器空闲还是繁忙，这两个数值都一致，所以检查使用它们，而不使用耗时。

## 检查

`cotl run tasks.cotl bench` 构建 release 二进制文件，统计所有测量项，并与 [baseline.json](baseline.json) 比较。运行它需要 Valgrind 和 `getconf`。任何数值超出基线 2% 以上，检查即失败。GitHub 对每个 pull request 都运行这项检查。

- **数值必须上升时**，在同一个 pull request 中更新基线并写明原因，由维护者判断理由是否成立。
- **数值下降时**检查通过，并输出新基线。此时也应更新基线文件，否则以后同等幅度的退化不会被发现。
- **编译器、C 库和 Valgrind** 的版本也会影响数值。基线记录了统计时的版本，即 GitHub 检查环境中的版本；版本不一致时检查失败，并输出可直接提交的新基线。

在其他机器上，请改为比较两个构建。每个参数是一个目录，其中包含 `cotl` 和 `cotl-bench` 两个二进制文件：

```sh
cotl run bench/bench.cotl compare OLD/target/release target/release
```

## 耗时

```sh
cotl run bench/bench.cotl times target/release
cotl run bench/bench.cotl times OLD/target/release target/release
```

该命令在固定的一个处理器核心上测量所有项目的耗时，并让各个构建轮流运行。如果已安装相应程序，还会测量用 Python（[reference.py](reference.py)）和 Lua（[reference.lua](reference.lua)）编写的相同程序，并把启动耗时与 `bash`、`dash` 比较。请在空闲的机器上运行，输出的第一行会显示机器负载。

程序类测量项的目标是不慢于 Python 和 Lua 中较快的一个。

[English](README.md)
