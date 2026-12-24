# cotl 的编辑器支持

编辑器为 cotl 文件提供的功能来自以下几处：

| 功能 | 来源 | 适用对象 |
|---|---|---|
| 边写边显示 `cotl check` 的诊断项及其修复、每个名称的语义、宿主名称的说明、挂载点提供的名称、文件所定义名称的定义处与引用、重命名，以及 `cotl fmt` 的规范格式 | `cotl lsp`，即命令行工具内置的 Language Server Protocol 语言服务器 | 带有该协议客户端的编辑器 |
| 基于语法树的着色，无需语言服务器 | `tree-sitter-cotl/`，tree-sitter 语法定义 | Neovim，以及其他支持这类语法定义的编辑器 |
| 基于正则模式的着色，既无需语言服务器，也不构建语法树 | `vscode/syntaxes/cotl.tmLanguage.json`，TextMate 格式的语法定义 | VS Code，以及支持该格式的编辑器和网页 |
| 同样的着色，按 Vim 的语法规则编写 | `vim/syntax/cotl.vim` | Vim，以及未安装 parser 的 Neovim |

语言服务器使用命令行工具的解析器，并按文件自身声明的挂载点读取文件。因此它知道 `proc.run` 是宿主的动作，也知道 `mode` 在一份文件里是参数，在另一份文件里却是语言的关键字。语法定义只看文本：没有语言服务器时由它们负责着色；两者都有时，编辑器把语言服务器的结果叠加在语法定义的着色之上。

以下五款编辑器各有所需的接入文件：Neovim、VS Code、Zed、Vim 和 Emacs，下文按此顺序说明。每一款都在只含本目录文件的空 home 目录下实际运行过。各款验证了哪些功能，见对应小节和[自动化检查](#自动化检查)；后四款的验证过程记录在 [cotl 在四款编辑器中的实机验证](https://nowa.im/cotty/zh/evidence/2026-12-cotl-in-four-editors/)中。

各项功能的应答内容与命名由 [RFC 0020](../docs/zh/rfcs/0020-cotl-in-an-editor.md) 规定。

[English](README.md)

## Neovim

`cotl` 位于 `PATH` 中时，在 `init.lua` 中加入：

```lua
vim.filetype.add({ extension = { cotl = 'cotl' } })
vim.lsp.config('cotl', { cmd = { 'cotl', 'lsp' }, filetypes = { 'cotl' }, root_markers = { '.git' } })
vim.lsp.enable('cotl')
```

`root_markers` 指定工作区目录：文件所在位置向上最近的、含有 `.git` 的目录。语言服务器在该目录的文件中查找名称的引用，因此重命名能改到未打开的文件。没有工作区目录时，重命名只能改到已打开的文件，仍保留旧名称的文件会由 `cotl check` 报出诊断项。

`:lua vim.lsp.buf.format()` 把缓冲区重写为 `cotl fmt` 的规范格式。格式由语言服务器给出，与缓冲区的 tab 设置无关。

如需语法定义的着色，先把 parser 编译到 Neovim 查找 parser 的目录，把 query 文件复制到对应位置，再为 cotl 文件启用高亮：

```sh
site=~/.local/share/nvim/site
mkdir -p $site/parser $site/queries/cotl
cc -shared -fPIC -O2 -I tree-sitter-cotl/src \
  tree-sitter-cotl/src/parser.c tree-sitter-cotl/src/scanner.c -o $site/parser/cotl.so
cp tree-sitter-cotl/queries/*.scm $site/queries/cotl/
```

```lua
vim.api.nvim_create_autocmd('FileType', {
  pattern = 'cotl',
  callback = function() vim.treesitter.start() end,
})
```

以上配置已在 Neovim 0.12 上原样验证，所用的 home 目录不含其他任何内容。自动化检查用前三行配置启动 Neovim，并针对一个名称依次请求：定义处、引用、一次被语言服务器拒绝的重命名，以及一次成功的重命名（未打开的文件也一并改到）。随后在设置为使用 tab 的缓冲区里，请求格式化一份不符合规范格式的文件。

## VS Code

`vscode/` 目录本身就是一个扩展，无需构建：把它复制到 VS Code 存放用户扩展的目录，再重启 VS Code。

```sh
cp -r vscode ~/.vscode/extensions/cotl
```

Code - OSS 构建版的扩展目录是 `~/.vscode-oss/extensions`。

- 以 `.cotl` 结尾的文件具备语法定义的着色、注释符号和括号配对。
- `cotl` 位于 `PATH` 中时，首次打开这类文件，扩展就会启动 `cotl lsp`。程序不在 `PATH` 中时，用设置项 `cotl.path` 指定它的路径。该设置项只能在用户设置或远程机器设置中配置，工作区设置无法配置它。
- “Go to Definition”“Find All References”与“Rename Symbol”均由语言服务器应答。重命名被语言服务器拒绝时，原样显示语言服务器给出的原因。
- “Format Document”由语言服务器应答，把文件重写为 `cotl fmt` 的规范格式，与编辑器的 tab 和空格设置无关。
- 命令“cotl: Restart the server”重启语言服务器。语言服务器在协议之外输出的内容及其退出方式，显示在名为 `cotl` 的输出面板中。

客户端是 `client.js`，只依赖 Node 和 VS Code 自带的接口，扩展不含 `node_modules`。它的测试在 Node 下运行，用替身模拟编辑器，与命令行工具的语言服务器实际通信：

```text
$ node vscode/test.js PATH-OF-COTL
```

该扩展已按上述安装方式在 VS Code 1.138 中验证。编辑器在复制到的目录中找到了扩展；`inside.js` 由编辑器在 extension host 中启动，逐项检查扩展对 cotl 文件的支持：语言服务器的诊断项、通过上述命令重启语言服务器、悬停提示、补全、语义 token、应用一项修复、被引入文件中名称的定义处与引用、一次重命名、文件的格式化、注释切换，以及语法定义的着色。

## Zed

Zed 以扩展的形式接入一门语言，扩展的语法定义则取自某个 Git 仓库的指定提交。`zed/` 目录就是这个扩展，只缺声明语法定义来源的那一张表。语法定义在当前 checkout 中提交之后，执行下面的命令即可把扩展写入指定目录，并以当前 checkout 作为语法定义的仓库：

```text
$ cotl run zed/dev.cotl FOLDER
```

在 Zed 中执行“zed: install dev extension”并选择该目录。随后 Zed 会自行编译语法定义和扩展代码，这需要通过 rustup 安装的 Rust；它还会下载 crate `zed_extension_api` 以及编译语法定义所需的工具。

- `cotl` 位于项目 shell 的 `PATH` 中时，在用户信任的项目里，Zed 会为以 `.cotl` 结尾的文件启动 `cotl lsp`。也可以在设置中指定其他程序，此时必须同时写明参数：设置中指定的程序由 Zed 直接启动，只带设置中给出的参数。

  ```json
  { "lsp": { "cotl": { "binary": { "path": "/path/of/cotl", "arguments": ["lsp"] } } } }
  ```

- 只有在设置中开启之后，Zed 才向语言服务器请求语义 token：

  ```json
  { "languages": { "cotl": { "semantic_tokens": "combined" } } }
  ```

- 除非设置中另行指定，Zed 在保存文件时会向语言服务器请求格式化。因此 cotl 文件一保存就会被重写为 `cotl fmt` 的规范格式。如需保持文件原样：

  ```json
  { "languages": { "cotl": { "format_on_save": "off" } } }
  ```

以上步骤已在 Zed 1.25 中验证，按键由程序模拟。Zed 编译了扩展和语法定义，并显示了语法定义的着色、语言服务器的诊断项、一项修复、悬停提示、点号之后的名称补全以及文件大纲。跳转到定义、查找引用、重命名和文件格式化未在 Zed 中验证。

## Vim

`vim/` 目录的结构与 Vim 自身的运行时目录相同，因此只需在 `vimrc` 中把它加入 Vim 的运行时路径：

```vim
set runtimepath+=/path/of/cotl/editors/vim
```

也可以把其中的三个文件分别复制到 `~/.vim/` 下的同名目录。这样以 `.cotl` 结尾的文件就有了着色，`gq` 和注释相关命令也能正确处理注释，缩进按 `cotl fmt` 的格式设为两个空格。在 `vimrc` 中写入 `let g:cotl_recommended_style = 0`，或者写入对所有文件类型生效的 `let g:filetype_recommended_style = 0`，即可保留在别处设置的缩进。Neovim 读取同样的文件，未安装语法定义的 parser 时由这些文件负责着色。

Vim 本身不带该协议的客户端，需要借助提供客户端的插件，为文件类型 `cotl` 配置命令 `cotl lsp`。使用 Vim 9 的插件 `lsp` 时，在 `vimrc` 中加入：

```vim
call LspAddServer([#{name: 'cotl', filetype: ['cotl'], path: 'cotl', args: ['lsp']}])
```

这三个文件已在 Vim 9.2 和 Neovim 中验证。两者都能凭扩展名和首行识别 cotl 文件，着色结果与命令行工具的解析器一致，也能正确处理注释。缩进设置另在 Vim 中验证过：cotl 文件中的取值、上述两个变量各自生效时的取值，以及缓冲区改成其他文件类型之后的取值。针对插件的那一行配置未经验证：该插件属于其他项目，Vim 中没有实际验证过语言服务器的任何功能。

## Emacs

需要 Emacs 29.1 或更高版本，且构建时启用了 tree-sitter。先把 parser 编译到 Emacs 查找 parser 的目录，并使用它要求的文件名：

```sh
mkdir -p ~/.emacs.d/tree-sitter
cc -shared -fPIC -O2 -I tree-sitter-cotl/src \
  tree-sitter-cotl/src/parser.c tree-sitter-cotl/src/scanner.c \
  -o ~/.emacs.d/tree-sitter/libtree-sitter-cotl.so
```

mode 只有一个文件，在配置中加载：

```elisp
(load "/path/of/cotl/editors/emacs/cotl-ts-mode.el")
```

- 以 `.cotl` 结尾的文件以 `cotl-ts-mode` 打开，具备语法定义的着色、注释符号和缩进，文件中的函数、动作与规则会列入 imenu 条目。
- `cotl` 位于 `PATH` 中时，执行 `M-x eglot` 即可为该文件启动 `cotl lsp`，启动方式由 mode 告知 Eglot。之后 `M-.` 跳转到名称的定义处，`M-?` 列出它的引用，`M-x eglot-rename` 对它重命名，`M-x eglot-format-buffer` 把缓冲区重写为 `cotl fmt` 的规范格式。

mode 中的高亮模式由 `tree-sitter-cotl/queries/highlights.scm` 生成，并有一项检查保证两者一致。该 mode 已按上述配置在 Emacs 31.1 中验证：face（与命令行工具的解析器逐一核对）、imenu 条目、注释、运算符旁的标识符边界、以反斜杠结尾的单引号字符串、缩进，以及 Eglot 与语言服务器的配合，包括跳转到定义、查找引用、一次重命名和缓冲区的格式化。

## 其他编辑器

- **带有该协议客户端的编辑器：** 为以 `.cotl` 结尾的文件配置命令 `cotl lsp` 即可。
- **Helix** 支持 tree-sitter 语法定义，但对 query 中的部分 capture 使用自己的名称。`queries/highlights.scm` 采用的是 Neovim 的名称：直接用于 Helix 时，部分词会退回更宽泛名称的颜色，少数几个没有颜色。目前没有为它生成专用副本，也未经验证。

各款编辑器接入一门语言的方式与所需文件，见[编辑器接入一门语言的方式](https://nowa.im/cotty/zh/research/studies/2026-12-how-editors-take-a-language/)。

## 目录内容

| 路径 | 内容 |
|---|---|
| `tree-sitter-cotl/grammar.js` | 语法定义，声明了三个超类型节点（supertype），在 query 中可以用它们的名称匹配一整类节点：`_item` 匹配文件顶层的条目，`_step` 匹配块里的步骤，`_value` 匹配完整的表达式，不含表达式内部的子表达式 |
| `tree-sitter-cotl/src/scanner.c` | 语法定义凭下一个 token 无法判定的部分：结束一个步骤的行尾，以及只有后面跟着特定内容时才算关键字的那些词 |
| `tree-sitter-cotl/src/parser.c`、`grammar.json`、`node-types.json` | 由 `tree-sitter generate` 生成并提交到仓库，这样编辑器一侧只需要 C 编译器 |
| `tree-sitter-cotl/src/tree_sitter/` | tree-sitter 的三个头文件，由 `tree-sitter generate` 生成在 parser 旁边。它们归 tree-sitter 所有，采用其 MIT 许可证 |
| `tree-sitter-cotl/queries/` | `highlights.scm` 与 `injections.scm`，后者把正则表达式字面量交给正则表达式的语法定义处理 |
| `tree-sitter-cotl/test/corpus/` | 语法定义的测试：一段文本及其对应的语法树，树中写明各节点的字段 |
| `tree-sitter-cotl/.gitattributes` | 提供给 git 和代码托管网站的目录属性：哪些文件由 `tree-sitter generate` 生成，以及测试文本须逐字节保持原样 |
| `vscode/syntaxes/cotl.tmLanguage.json` | TextMate 格式的语法定义 |
| `vscode/package.json`、`language-configuration.json` | VS Code 扩展所需的配套文件 |
| `vscode/extension.js`、`client.js`、`test.js`、`inside.js` | 面向 VS Code 的 `cotl lsp` 客户端、启动它的入口文件、它在 Node 下的测试，以及由 VS Code 自身启动的测试 |
| `zed/extension.toml`、`Cargo.toml`、`src/lib.rs` | Zed 扩展：扩展名称，以及说明如何启动语言服务器的代码 |
| `zed/languages/cotl/` | 提供给 Zed 的语言描述：`config.toml` 和若干 query 文件。`highlights.scm` 与 `injections.scm` 由 `queries.cotl` 生成；括号、缩进、大纲以及引号自动闭合的规则直接写在该目录中 |
| `zed/dev.cotl` | 生成扩展，并以当前 checkout 作为语法定义的仓库 |
| `vim/ftdetect/`、`vim/syntax/`、`vim/ftplugin/` | Vim 的文件类型识别、语法规则，以及注释符号和缩进设置 |
| `emacs/cotl-ts-mode.el` | Emacs 的 mode，其中的模式列表由 `queries.cotl` 生成 |
| `queries.cotl` | 生成面向 Zed 和 Emacs 的 query 副本 |
| `check.py`、`textmate.py`、`vim.lua`、`nvim.lua`、`vim.vim`、`emacs.el` | 下文的自动化检查，以及它交给 Neovim、Vim 和 Emacs 执行的脚本 |

## 语法定义无法判定的内容

- **挂载点。** 步骤开头的名称在语法定义看来只是一次调用，无论宿主是否提供这个动作。
- **tree-sitter 与字符 U+0000。** cotl 源码的注释和带引号的字符串中可以包含该字符。tree-sitter 生成的 lexer 把它当作输入的结尾，语法树在该处会出现错误节点。
- **出现在名称位置上的保留字。** `let`、`for`、`then` 等保留字不能用作名称，出现在应写名称或值的位置时（例如 `let a = then`），解析器会报错，tree-sitter 则把它当作名称：ABI 版本 14 的解析器无法声明保留字。
- **在行尾中断的步骤。** 一个步骤还没写完就换行时（例如行尾停在 `wait` 或 `retry` 之后），解析器会指出缺了什么，tree-sitter 则把下一行的内容当作这个步骤的剩余部分。`if` 的条件中，点号位于行尾时同样如此。除此之外，位于行尾或行首的点号在 tree-sitter 中也是错误。
- **TextMate 语法定义和 Vim 语法规则逐行处理。** 以 `take`、`concurrent` 或 `parallel` 加一个值开头的行，如果上方有 `each`，就是该 `each` 的延续；上方没有 `each` 时，则是对同名动作的一次调用。两者一律按前一种情况处理。对于按位置判定的关键字，只有在所在行足以判定时，两者才把它当作关键字：位于名称和 `in` 之前的 `each`、`wait` 之后的 `until`、以 `example` 开头的行内位于值之前的 `given`，以及函数参数中的类型。顶层声明、步骤或值尚未写完时，解析器会接着读下一行，所以这类关键字和用来判定它的内容之间可以隔着行尾，例如 `action NAME` 之后把参数列表写在下一行。这种情况下，两者既认不出该关键字，也认不出这些参数的类型。点号之后的词不论是什么都是名称，点号和它之间隔着空白时两者也照此处理。点号位于上一行行尾时，两者仍按这个词在别处的含义处理，例如写在 `event.` 下一行的 `if` 会被当作关键字：在括号之外，解析器在该点号处拒绝这个名称，对下一行的词也按同样的含义处理；在括号内部，解析器把这个词当作名称，两者便与它不一致。步骤中以 `example` 加一个值开头的行，是对同名动作的一次调用，两者却把它当作一条 `example`。`given` 与它的 `example` 不在同一行时，两者把它当作普通名称；不过 `example` 中带引号的字符串跨行时，字符串结束的那一行仍算作这条 `example` 的行。在 `example` 所在的行内，名称 `given` 后面如果隔着空格跟着圆括号或方括号（例如 `given (1)`），两者会把它当作关键字，并把紧挨在它前面的 `given` 当作名称。关键字 `given` 后面如果跟着减号（例如 `given -1`），或者紧跟着圆括号或方括号而中间没有空格（例如 `given(1)`，这也是调用同名函数的写法），两者会把它当作名称。

## 自动化检查

```text
$ make editors
$ make editors WITH="--vim vim --emacs emacs --code code-oss"
```

这项检查把两套语法定义和 Vim 语法规则逐一与命令行工具的解析器核对，所用文本包括：仓库中的 `*.cotl` 文件，指南、README 和各 RFC 中的代码块，语法定义测试中的文本，这些测试文本在同一行任意两个 token 之间插入行尾后得到的变体，以及按语法生成的两千份文件。在 `python3 editors/check.py` 之后追加一个目录，就会把该目录下的文件一并纳入，例如 fuzzer 为 target `cotl-text` 保留的 corpus。对这类目录中的文件，以及上述插入了行尾的变体，检查允许 TextMate 语法定义和 Vim 语法规则在不起作用的行尾处与解析器不一致：把该行尾换成空格后解析器标出的内容不变、换成分号后文本不再符合语法时，检查就去掉这个行尾，再用余下的文本核对两者，并输出这类文本的数量。第二行命令指定了若干编辑器的可执行程序：对指定的每一款，检查都会在新建的空 home 目录中启动它，验证它对 cotl 文件的支持。检查启动的每个程序都有 15 分钟的时限，带语言服务器的 Neovim 为 2 分钟：到时仍未结束的程序会连同它启动的进程一并终止，它所在的那部分检查记为失败，其余部分照常运行。

- `src/parser.c` 与 `tree-sitter generate` 根据 `grammar.js` 生成的结果一致，且测试全部通过。每个测试的语法树都写明节点的字段：期望树里一个字段都不写时，tree-sitter 不比较该测试的字段，所以检查会让工具带着字段把每棵树重写一遍，`test/corpus/` 里的树必须与重写结果一致。按 `_item`、`_step`、`_value` 这三个超类型匹配的 query 必须能被 tree-sitter 接受，并且在这些文本中都能匹配到节点。
- 凡符合语法的文本，tree-sitter 解析时均无错误；不符合语法的文本，解析时都有错误，只有两种例外：在测试文本中插入行尾得到的变体，以及这份语法定义判定不了的错误（例如函数里用了 `wait`，以及上文列出的几种），后者由 `check.py` 逐条列明。对于作为参数传给检查的文件夹，其中的文本若因其他原因被 tree-sitter 接受，只打印出来，不算失败。
- 在每一段这样的文本中，tree-sitter 的 query、TextMate 语法定义和 Vim 语法规则标出的关键字、类型、注释和正则表达式，都与解析器标出的一致。TextMate 语法定义按编辑器的方式解释：`textmate.py` 维护当前生效的规则，模式匹配交给各编辑器所用的库 Oniguruma。Vim 语法规则由 Neovim 的引擎解释，并通过 `vim.lua` 报告每个字节的归类。指定了 Vim 时，还会通过 `vim.vim` 让 Vim 解释一遍，并报告它对文件的处理：凭扩展名和首行识别出的文件类型、注释设置、对注释执行 `gq` 的结果、注释相关命令，以及缩进设置。
- 面向 Zed 的 query 副本和 Emacs mode 中的模式列表，都与 `queries.cotl` 生成的结果一致，capture 到的节点也与 `highlights.scm` 相同。
- Zed 扩展中的每个 query 都能由 tree-sitter 结合语法定义正常加载；扩展、它的语言配置与语法定义声明的是同一门语言。
- 按本 README 给出的配置启动 Neovim 后，能从语言服务器取得文件的诊断项、名称的定义处、引用以及一次重命名（每一项都涉及工作区目录中一份未打开的文件），还能取得一份不符合规范格式的文件的格式化结果。这一步通过 `nvim.lua` 完成。
- Emacs mode 的括号配对正确。未指定 Emacs 时，对该 mode 的检查仅限于此。指定了 Emacs 时，检查会加载 mode 和 `emacs.el`，把每段文本的 face 与解析器逐一核对，并报告以下几项：文件所用的 mode、imenu 条目、字符串插值、注释、运算符旁的标识符边界、单引号字符串里的反斜杠，以及把仓库中各文件从零重新缩进的结果。随后通过 Eglot 验证语言服务器：应用一项修复，查询一个名称的定义处与引用，对它各做一次被拒绝和一次成功的重命名，最后格式化一份不符合规范格式的文件。
- VS Code 客户端的测试在 Node 下通过，只会在 VS Code 中运行的 `inside.js` 也能通过 Node 的语法检查。指定了 VS Code 时，检查会把 `vscode/` 目录复制到它的扩展目录，再由 `inside.js` 在编辑器内部逐项验证：诊断项、重启语言服务器、悬停提示、补全、语义 token、应用一项修复、名称的定义处与引用及重命名、文件的格式化、注释切换、括号自动闭合，以及编辑器自身按 TextMate 语法定义对每段文本每个字节的归类。

这项检查依赖本机安装的 `tree-sitter` 程序、Oniguruma 库、Neovim 和 Node，因此不属于 `make code`。这些程序按 shell 的方式通过 `PATH` 查找；cargo 的构建产物在工作区的 `target/` 下查找，设置了 `CARGO_TARGET_DIR` 时改用它指定的目录。找不到某个程序时，检查在运行任何步骤之前就指出它的名字。VS Code 以其引擎的无显示器平台模式启动，且不联网。Zed 不接受程序控制：上文那份验证记录中的 harness 代替用户模拟按键。

## 修改语法定义

修改 `grammar.js` 之后，在 `tree-sitter-cotl/` 目录中执行：

```text
$ tree-sitter generate --abi 14 --js-runtime native
$ tree-sitter test
```

parser 按 tree-sitter ABI 第 14 版生成，而不是最新的第 15 版：2025 年之前的 tree-sitter 库能加载 14 而不能加载 15，第 15 版新增的特性中，这套语法定义只有保留字列表这一项用得上。加上 `--js-runtime native` 后，程序自行读取 `grammar.js`，无需 Node。新增测试时，在 `test/corpus/` 的某个文件中写下测试名称和一段文本，并在语法树的位置写上一行 `(a b: (c))`；`tree-sitter test -u` 会把语法树写到这个位置，写入后需要人工核对一遍。文本下方没有树，或树里不写任何字段时，工具写出的树不带字段，检查会拒绝这样的树。

修改 `queries/highlights.scm` 或 `queries/injections.scm` 之后，重新生成副本：

```text
$ cotl run queries.cotl --write
```
