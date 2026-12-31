---
title: "Calculate with numbers"
linkTitle: "Numbers"
weight: 48
description: "Angles, values between two others, curves, means and quantiles, and sums of money, each in a few lines of cotl to copy."
---

The language has two sorts of functions for mathematics: those that cannot be written in cotl to the last digit, and those that are easily written wrong with nothing to show it. The rest takes a few lines, and this page has them to copy.

## Angles

Angles are in radians. `deg * math.pi / 180` makes them of degrees, and `math.sin(a) / math.cos(a)` is a tangent. An arcsine is `math.atan2(x, math.sqrt((1 - x) * (1 + x)))`, and an arccosine has the two arguments the other way round; with `1 - x * x` it loses digits where `x` is near 1.

```cotl
fn radians(deg: num) = deg * math.pi / 180
fn arcsine(x: num) = math.atan2(x, math.sqrt((1 - x) * (1 + x)))

example math.sin(radians(90)) gives 1
example arcsine(1) == math.pi / 2 gives true
```

## Between two values

`a + (b - a) * t` is not always `b` where `t` is 1: it is a little off for 0.2 and 0.9. The function below is exact at both ends.

```cotl
# The value at `t` between two others: `a` at 0, `b` at 1, and nothing off at either end.
fn between(a: num, b: num, t: num) = if t < 0.5 then a + (b - a) * t else b - (b - a) * (1 - t)

example between(0.2, 0.9, 0) gives 0.2
example between(0.2, 0.9, 1) gives 0.9
example between(10, 20, 0.25) gives 12.5

# Where `x` stands from `low` to `high`, as a number from 0 to 1.
fn share(x: num, low: num, high: num) = clamp((x - low) / (high - low), 0, 1)

example share(15, 10, 20) gives 0.5
example share(25, 10, 20) gives 1

# Takes `x` from one stretch to another.
fn moved(x: num, from: [num], to: [num]) = between(to[0], to[1], share(x, from[0], from[1]))

example moved(5, [0, 10], [100, 200]) gives 150

# Begins and ends slowly.
fn eased(t: num) = t * t * (3 - 2 * t)

example eased(0.5) gives 0.5

# A point of a cubic curve, one coordinate at a time.
fn curve(p: [num], t: num) {
  let s = 1 - t
  return s * s * s * p[0] + 3 * s * s * t * p[1] + 3 * s * t * t * p[2] + t * t * t * p[3]
}

example curve([0, 0, 1, 1], 0.5) gives 0.5

fn distance(a: [num], b: [num]) = math.sqrt(sum([pow(a[i] - b[i], 2) for i in range(len(a))]))

example distance([0, 0], [3, 4]) gives 5
```

## Mean, deviation and quantile

Each of them has more than one definition, so the language has none of them built in, and a file shows which one it takes.

```cotl
fn mean(xs: [num]) = sum(xs) / len(xs)

# How far the values lie from their mean. Of a sample, divide by `len(xs) - 1`.
fn deviation(xs: [num]) {
  let middle = mean(xs)
  return math.sqrt(sum([pow(x - middle, 2) for x in xs]) / len(xs))
}

example deviation([2, 4, 4, 4, 5, 5, 7, 9]) gives 2

# The least value that a share `q` of all is not above: the nearest rank.
fn quantile(xs: [num], q: num) {
  let sorted = sort(xs)
  return sorted[max([ceil(q * len(sorted)), 1]) - 1]
}

example quantile([15, 20, 35, 40, 50], 0.3) gives 20
example quantile([15, 20, 35, 40, 50], 0.5) gives 35
example quantile([15, 20, 35, 40, 50], 1) gives 50
```

## Money

Money is counted in whole cents, and turned at the end: `text(cents / 100, digits=2)`. A `num` cannot hold 0.1 exactly, and a long sum of them is off.

```cotl
let prices = [1999, 1, 350]

example text(sum(prices) / 100, digits=2) gives "23.50"
```
