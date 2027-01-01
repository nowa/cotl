# cotl 的性能基线

本目录测量语言各部分的开销，并把每次改动与已记录的基线比较。它不作为 crate 发布。

## 测量项

| 分组 | 测量项 | 单位 |
|---|---|---|
| 启动 | `start_empty`、`start_ten`、`start_lines`：用 `cotl run` 运行没有任何步骤的脚本、启动十个程序的脚本，以及逐行读完一个 20,000 行文件的脚本 | 整个进程 |
| 程序 | `cond`、`sum_of`、`fib`、`words`、`append`、`join_of`、`fields`、`records`、`order`、`pattern`、`texts`、`json_read`、`json_write`、`shell_seen`、`times`：[programs.cotl](src/programs.cotl) 中的各个 `let`；`axis`、`halved`、`circle`：[numbers.cotl](src/numbers.cotl) 中的三个 `let`；`ranged`：遍历 `range` 的循环，即 [loops.cotl](src/loops.cotl) 中的 `let`；`untyped`：循环调用未标注参数类型的函数，即 [functions.cotl](src/functions.cotl) 中的 `let`；`kinds`：读取三种记录并用 `match` 分别处理，即 [kinds.cotl](src/kinds.cotl) 中的 `let` | 一次循环、一次调用或一个元素 |
| 字节 | `frames`、`digest`、`base64_both`、`gzip_decode`、`zstd_decode`：[bytes.cotl](src/bytes.cotl) 中的 `let`，输入为 512 KiB 的字节流；后两项的输入是由 zlib 与 zstd 压缩的一页文本，原文 64 KiB | `frames` 为一帧，其余为 1 KiB，解压按原文计 |
| 动作 | `action`：循环体中调用一次宿主动作，运行为此停下；`action_at_once`：同样的循环，由宿主当场执行；`action_in_c`：宿主改用 C 编写，经由 `libcotl.so` 调用；`own_action`：循环体中调用一次文件自己的 action，该 action 不会等待 | 一次循环 |
| 读取 | 对 1,800 行的文件执行 `load`、`format`、`effects`、`examples`，以及构建 `cotl run` 所用 place 的 `host` | 一行；`examples` 为一个示例，`host` 为一次构建 |
| 规则 | `rules_1`、`rules_100`、`rules_1000`：一个事件在相应数量的规则中触发其中一条；`rules_load`：读取 1,000 条规则；`kept`：一个事件修改持久表 1,000 条记录中的一条，直到生成宿主要写入的字节 | 一个事件；`rules_load` 为一条规则 |
| 编辑器 | `edit`：在 1,800 行文件的中部修改一处，直到得到诊断；`complete`：再加一次补全 | 一次修改 |

每个测量项记录两个数值：

- **`instructions`**：每个单位在用户态执行的指令数，由 Cachegrind 统计。测量项按设定轮数运行一次、再以零轮运行一次，两者之差除以单位数，因此准备工作不计入。启动类测量项统计整个进程，由 Callgrind 计数，只有 C 库的一个函数除外，原因见下文。
- **`heap`**：运行一轮时进程堆内存的峰值字节数，由 DHAT 统计，包含测量项所处理的数据。

无论机器空闲还是繁忙，这两个数值都一致，所以检查使用它们，而不使用耗时。

## 检查

`cotl run tasks.cotl bench` 把二进制文件构建到 `target/bench`，统计每一项，并与 [baseline.json](baseline.json) 比较。需要 Valgrind 和 `getconf`。如果再给出另一个这样的构建所在的目录，还会与它逐项比较。GitHub 给出的是改动的起点：对 pull request 是目标分支，对推送是分支在推送之前的提交。

文件为每个计数记录一个**历史最好值**，也就是它在所有版本中的最小值。出现以下任何一种情况，检查就会失败：

- **某个计数比历史最好值多 2% 以上。** 无论变慢分散在多少个版本里，总共只有这 2% 的余量。
- **一次改动让某个计数增加 0.5% 以上，而没有说明原因。** 同一份代码两次构建的差别不到这个数的一半；检出目录的路径等长时，不超过 0.05%。频繁申请和释放小块内存的项目，即使代码做的事完全一样，计数也可能随堆的状态变化更多：`shell_seen` 曾因此相差 0.64%。要判断是不是这个原因，在 `GLIBC_TUNABLES` 中加上 `glibc.malloc.mxfast=0`（关闭 C 库的快速空闲链）再数一次。原因写在 `said` 中：`{"version": "0.1.0-alpha.95", "count": "format instructions", "why": "…"}`。含有多个提交的改动按整体比较，说明可以写在其中任何一个版本下。历史最好值不变。
- **全部指令数的平均值，或全部堆内存的平均值，比历史最好值多 0.5% 以上。** 这能发现每一项都只慢一点的情况。
- **某个计数比历史最好值少 10% 以上。** 要么是改动让它变快却没有执行 `keep`，要么是程序的一部分不再被计入。检查因此不会由于少计而通过。

任务最后会输出本次的计数。[bench.cotl](bench.cotl) 有四个动作可以把它们写入文件，输入都是存有这一行的文件：

- **`keep COUNTS`** 只写入比历史最好值更小的计数。让某一项变快的改动应当执行它，否则以后同样幅度的变慢不会被发现。它不会调高任何值。
- **`raise COUNT --counts COUNTS --version VERSION --why …`** 调高一个计数的历史最好值。理由是否成立由维护者决定，并保留在 `raised` 中。
- **`measures COUNTS`** 用于新增或删除测量项：新增的以这次的计数作为历史最好值，已删除的去掉记录，其余不变。
- **`move OLD --new NEW --why …`** 用于更换编译器、C 库、Valgrind 或计数方式，它们也会改变计数。`by` 与任务实际使用的工具不同时，检查会失败。`OLD` 和 `NEW` 是同一份源码分别用旧工具和新工具得到的计数。每个历史最好值与这份源码的差距保持不变，`moved` 记录从哪一套工具换到哪一套。

与源码无关的因素都保持不变：

- **哈希表的密钥**在这种构建中是固定的（`--cfg fuzzing`）。供人使用的程序每次启动都重新生成密钥，`cond` 的计数会因此在两次运行之间相差 0.3%。
- **C 库的函数**一律使用基础版，与处理器型号无关。AVX2 版在文本靠近内存页末尾时要多执行一些指令，而每次构建都会重新安排文本的位置。
- **进程的映射表**不计入启动。Rust 启动时向 C 库询问栈的位置，`pthread_getattr_np` 为此读取这张表，约占空脚本启动指令数的五分之一，每行约 4,300 条。数据段是否多占一行，取决于它的最后一页从哪里开始，因此与启动无关的改动也可能让启动的计数增加 1%。
- **目录、名称和环境变量**都相同：程序会先复制到同一个目录中，使用等长的名称，再从那里启动。

在其他机器上，请改为比较两个构建。两个构建都要设置 `RUSTFLAGS="--cfg fuzzing"`。每个参数是一个目录，其中包含 `cotl` 和 `cotl-bench` 两个二进制文件：

```sh
cotl run bench/bench.cotl compare OLD/target/bench/release target/bench/release
```

## 耗时

```sh
cotl run bench/bench.cotl times target/release
cotl run bench/bench.cotl times OLD/target/release target/release
```

该命令在固定的一个处理器核心上测量所有项目的耗时，并让各个构建轮流运行。如果已安装相应程序，还会测量用 Python（[reference.py](reference.py)）和 Lua（[reference.lua](reference.lua)）编写的相同程序，并把启动耗时与 `bash`、`dash` 比较。请在空闲的机器上运行，输出的第一行会显示机器负载。

程序类测量项的目标是不慢于 Python 和 Lua 中较快的一个。

[English](README.md)
