---
title: "数值计算"
linkTitle: "数值计算"
weight: 48
description: "角度、两个值之间的取值、曲线、平均值与分位数、金额：每一种都只需几行 cotl，可以照抄。"
---

cotl 内置的数学函数只收两种：用 cotl 自己写不准的，以及容易写错又不报错的。其余常用计算只需几行，可以照抄本页。

## 角度

角以弧度计。`deg * math.pi / 180` 把度换成弧度，`math.sin(a) / math.cos(a)` 是正切。反正弦写作 `math.atan2(x, math.sqrt((1 - x) * (1 + x)))`，反余弦交换它的两个参数；写成 `1 - x * x` 时，`x` 接近 1 会丢失精度。

```cotl
fn radians(deg: num) = deg * math.pi / 180
fn arcsine(x: num) = math.atan2(x, math.sqrt((1 - x) * (1 + x)))

example math.sin(radians(90)) gives 1
example arcsine(1) == math.pi / 2 gives true
```

## 两个值之间

`a + (b - a) * t` 在 `t` 为 1 时不一定正好等于 `b`：`a` 为 0.2、`b` 为 0.9 时就差一点。下面的写法两端都准确。

```cotl
# 在 `a` 与 `b` 之间取值：`t` 为 0 时是 `a`，为 1 时是 `b`，两端都准确。
fn between(a: num, b: num, t: num) = if t < 0.5 then a + (b - a) * t else b - (b - a) * (1 - t)

example between(0.2, 0.9, 0) gives 0.2
example between(0.2, 0.9, 1) gives 0.9
example between(10, 20, 0.25) gives 12.5

# `x` 在 `low` 到 `high` 之间的位置，用 0 到 1 的数表示。
fn share(x: num, low: num, high: num) = clamp((x - low) / (high - low), 0, 1)

example share(15, 10, 20) gives 0.5
example share(25, 10, 20) gives 1

# 把 `x` 从一个区间换算到另一个区间。
fn moved(x: num, from: [num], to: [num]) = between(to[0], to[1], share(x, from[0], from[1]))

example moved(5, [0, 10], [100, 200]) gives 150

# 开头和结尾都慢。
fn eased(t: num) = t * t * (3 - 2 * t)

example eased(0.5) gives 0.5

# 三次曲线上的一点，每次算一个坐标。
fn curve(p: [num], t: num) {
  let s = 1 - t
  return s * s * s * p[0] + 3 * s * s * t * p[1] + 3 * s * t * t * p[2] + t * t * t * p[3]
}

example curve([0, 0, 1, 1], 0.5) gives 0.5

fn distance(a: [num], b: [num]) = math.sqrt(sum([pow(a[i] - b[i], 2) for i in range(len(a))]))

example distance([0, 0], [3, 4]) gives 5
```

## 平均值、标准差与分位数

这几种统计量不止一种定义，所以语言不内置，由文件写明用哪一种。

```cotl
fn mean(xs: [num]) = sum(xs) / len(xs)

# 各值偏离平均值的程度。由样本估计时，除以 `len(xs) - 1`。
fn deviation(xs: [num]) {
  let middle = mean(xs)
  return math.sqrt(sum([pow(x - middle, 2) for x in xs]) / len(xs))
}

example deviation([2, 4, 4, 4, 5, 5, 7, 9]) gives 2

# 分位数，取最近序位：至少有比例为 `q` 的值不超过它的最小值。
fn quantile(xs: [num], q: num) {
  let sorted = sort(xs)
  return sorted[max([ceil(q * len(sorted)), 1]) - 1]
}

example quantile([15, 20, 35, 40, 50], 0.3) gives 20
example quantile([15, 20, 35, 40, 50], 0.5) gives 35
example quantile([15, 20, 35, 40, 50], 1) gives 50
```

## 金额

用整数的分计算，显示时再换算：`text(cents / 100, digits=2)`。`num` 无法准确表示 0.1，累加多次会偏。

```cotl
let prices = [1999, 1, 350]

example text(sum(prices) / 100, digits=2) gives "23.50"
```
