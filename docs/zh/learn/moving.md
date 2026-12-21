---
title: "从 Shell、justfile 或 Python 迁移到 cotl"
linkTitle: "脚本迁移对照指南"
weight: 20
description: "将 POSIX Shell 脚本、justfile 与胶水 Python 脚本改写为 cotl run 的完整语法映射表与实践准则。"
---

`cotl` 不做黑盒自动转译器：阅读旧脚本（或交给读取了本页指南的 AI Agent），写出 `.cotl` 文件，用 `cotl check` 与 `cotl effects` 静态核对行为，再用 `cotl run --dry --assume` 空跑验证。

## 底层心智模型的四处改变

- **没有隐式 Shell 层。** 每条外部命令都是纯粹的字符串列表（`["git", "tag", tag]`），每个元素固定对应一个参数：不会按空格拆词，不会擅自展开 `*` 或 `~`，也永远不需要手写转义引号。通配符使用 `file.glob("*.md")`，环境变量使用 `env("HOME")`。
- **步骤失败默认终止运行。** 相当于全脚本默认开启没有例外漏洞的 `set -euo pipefail` 以及处处 `check=True`。允许非零退出码的步骤必须显式写出 `else pass`、`else { … }` 或 `ok=[0, 1]`。
- **未定义名称与错误参数在第 1 步执行前即被静态拦截。**
- **子进程组与临时目录随运行自动回收。** `proc.start` 拉起的进程组与 `file.temp` 创建的路径在退出或收到 `INT` / `TERM` / `HUP` 信号时自动清理，无需手写 `trap`。

## POSIX Shell → `cotl run`

| POSIX Shell 写法 | `cotl` 写法 |
|---|---|
| `x=$(cmd)` | `proc.read ["cmd"] as x` |
| `cmd \|\| true` | `proc.run ["cmd"] else pass` |
| `if cmd; then …; fi`、`$?` | `proc.run ["cmd"] ok=[0, 1] as done`，随后判断 `if done.exit_status == 0 { … }` |
| `cmd1 \| cmd2` | `proc.run ["cmd1"] pipe=[["cmd2"]]` |
| `cmd1 2>&1 \| cmd2` | `proc.run ["cmd1"] pipe=[["cmd2"]] errors="pipe"` |
| `cmd > file`、`cmd >> file` | `proc.run ["cmd"] to=log`、`to=log append=true` |
| `cmd > /dev/null 2>&1` | `proc.run ["cmd"] output="drop" errors="drop"` |
| `trap 'rm -rf "$tmp"' EXIT`、`mktemp -d` | `file.temp dir=true as tmp`（运行结束自动删除）；其余清理由 `defer { … }` 承接 |
| `cmd &`、`wait`、`kill` | `proc.start cmd as p`、`proc.wait p`、`proc.stop p` |
| 手写 `sleep` 重试循环 | 在调用后直接附加 `retry 5 wait 2s` |
| `timeout 30 cmd` | 在调用后直接附加 `within=30s` |
| `$1`、`getopts`、`shift` | `action main(…)` 的类型化参数列表 |
| `for f in *.md` | `for f in file.glob("*.md") { … }` |
| `export K=V`、`cd dir`、`umask 077` | 在具体调用上传 `env={K: V}`、`folder=dir`、`mask="077"`（无隐式全局污染） |
| `xargs -P 4` | `proc.run ["cmd", f] each f in files parallel 4` |
| `sha256sum file` | `file.sha256(path)` |
| `jq -r .name file.json` | `json.parse(file.read(path)).name` |

完整改写对照：

```sh
#!/bin/sh
set -eu
tag=${1:?usage: release.sh TAG}
if [ -n "$(git status --porcelain)" ]; then echo "commit the changes first" >&2; exit 1; fi
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
cargo build --release
for f in target/release/*.so; do cp "$f" "$tmp/"; done
tar -C "$tmp" -czf "release-$tag.tar.gz" .
git tag "$tag" && git push origin "$tag" || echo "the tag was not pushed" >&2
```

```cotl
# Builds the libraries, packs them, and sets the tag.
action main(tag) {
  proc.read ["git", "status", "--porcelain"] as changes
  if changes { fail "commit the changes first" }
  file.temp dir=true as tmp
  proc.run ["cargo", "build", "--release"]
  file.copy f to=path.join(tmp, path.name(f)) each f in file.glob("target/release/*.so")
  proc.run ["tar", "-C", tmp, "-czf", f"release-{tag}.tar.gz", "."]
  proc.run ["git", "tag", tag]
  proc.run ["git", "push", "origin", tag] else {
    out.error "the tag was not pushed"
  }
}
```

## `justfile` → `cotl run`

不包含 `main` 的 `.cotl` 文件天然就是一套多子命令任务集：执行 `cotl run tasks.cotl` 会自动列出全部公开动作及其首行注释，执行 `cotl run tasks.cotl serve --port 9000` 则运行指定子命令；以 `_` 开头的动作作为文件私有辅助步骤隐藏。

```cotl
let image = "site:latest"

# Builds the container image.
action build() {
  proc.run ["docker", "build", "-t", image, "."]
}

# Builds and serves the container on a port.
action serve(port: int = 8000) {
  build
  proc.run ["docker", "run", "--rm", "-p", f"{port}:80", image]
}
```

## 胶水 Python → `cotl run`

| Python 写法 | `cotl` 写法 |
|---|---|
| `subprocess.run([…], check=True)`、`check_output([…])` | `proc.run cmd`、`proc.read cmd as out` |
| `argparse.ArgumentParser()` | `action main(…)` 参数签名 |
| `try: … except: …` 与 `finally:` | 步骤后的 `else { … }`（读取 `failed`）与 `defer { … }` |
| `sorted(xs, key=lambda x: x.size)` | `sort(xs, by=x => x.size)` |
| `d.get(k, 0)`、`d.items()` | `d[k] ?? 0`、`entries(d)` |
| `for line in open(p):` | `for line in file.lines(p) { … }` |
| `ThreadPoolExecutor(4).map(fn, xs)` | `_work x each x in xs parallel 4 as results` |
| `[f(x) for x in xs if cond]` | `[f(x) for x in xs where cond]` |
| `os.environ.get("K", "d")` | `env("K") ?? "d"` |
| `sys.exit(2)` | `script.fail "why" status=2` |
