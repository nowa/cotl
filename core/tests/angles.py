"""Makes `angles.jsonl`: sines, cosines and the angles of points, as Python works them out.

`math.sin`, `math.cos` and `math.atan2` give the `num` that is nearest to the exact result.
Here they are worked out in another way and in tens, with `decimal`: pi by the means of
Gauss and Legendre, a sine and a cosine by their powers, and the angle of a point by what is
left between it and the one that the system's own function gives. The `num` nearest to that is
what the tests of `src/functions/roots/angles.rs` hold them to. Each number is written as
the bits of the `num`, so that nothing is rounded on the way.

    python3 core/tests/angles.py > core/tests/angles.jsonl

With a number behind it, so many cases of each kind are drawn, and none of the others are
written; a word behind that draws others.
"""

import decimal
import json
import math
import random
import struct
import sys
from decimal import Decimal
from fractions import Fraction

RANDOM = random.Random(20261231 if len(sys.argv) < 3 else sys.argv[2])

# The largest `num` has 309 digits before its point, and as many more are right behind it.
DIGITS = 130
MOST, LEAST = 1.7976931348623157e308, 5e-324


def bits(number):
    """Write a number as the sixteen digits of its bits."""
    return struct.pack(">d", number).hex()


def from_bits(number):
    """Give the number that has these bits."""
    return struct.unpack(">d", struct.pack(">Q", number))[0]


def pi():
    """Work out pi, by two means that come nearer and nearer to each other."""
    a, b, t, p = Decimal(1), 1 / Decimal(2).sqrt(), Decimal("0.25"), Decimal(1)
    for _ in range(12):
        a, b, before = (a + b) / 2, (a * b).sqrt(), a
        t -= p * (before - a) ** 2
        p *= 2
    return (a + b) ** 2 / (4 * t)


with decimal.localcontext(decimal.Context(prec=DIGITS + 340)):
    PI = pi()


def turned(x):
    """Give the sine and the cosine of a number."""
    with decimal.localcontext(decimal.Context(prec=DIGITS + 330)):
        # Less than a quarter of a turn is left, and the quarters are counted.
        quarters = (Decimal(x) * 2 / PI).to_integral_value()
        left = Decimal(x) - quarters * PI / 2
    left = +left
    square = left * left
    sine = cosine = Decimal(0)
    of_sine, of_cosine, at = left, Decimal(1), 0
    while abs(of_cosine) > Decimal(10) ** -(DIGITS + 5) or at < 4:
        sine += of_sine
        cosine += of_cosine
        of_sine *= -square / ((at + 2) * (at + 3))
        of_cosine *= -square / ((at + 1) * (at + 2))
        at += 2
    for _ in range(int(quarters) % 4):
        sine, cosine = cosine, -sine
    return sine, cosine


def angle(y, x):
    """Give the angle of a point as a fraction that is near enough to it."""
    if y == 0 and x >= 0:
        return Fraction(0)
    if x > 0 and Fraction(abs(y)) / Fraction(x) < Fraction(1, 2**60):
        # The angle is less than the quotient by less than a third of its third power.
        quotient = Fraction(y) / Fraction(x)
        return quotient * (1 - quotient * quotient / 3)
    about = math.atan2(y, x)
    sine, cosine = turned(about)
    y, x = Decimal(y), Decimal(x)
    left = (y * cosine - x * sine) / (x * cosine + y * sine)
    more = sum((-1) ** n * left ** (2 * n + 1) / (2 * n + 1) for n in range(5))
    return Fraction(Decimal(about) + more)


def nearest(number):
    """Give the `num` nearest to a fraction."""
    return number.numerator / number.denominator + 0.0


def next_to_quarters():
    """Give the numbers that lie nearest to a whole number of quarters of a turn.

    For each power of 2 they are the parts of the fractions that come nearest to the number of
    quarters that it makes.
    """
    with decimal.localcontext(decimal.Context(prec=700)):
        found = []
        for exponent in range(-52, 972):
            part = Fraction(Decimal(2) ** exponent * 2 / PI)
            before, last, rest = 0, 1, part
            for _ in range(200):
                rest -= math.floor(rest)
                if rest == 0:
                    break
                rest = 1 / rest
                before, last = last, math.floor(rest) * last + before
                if last >= 2**53:
                    break
                if last >= 2**45:
                    off = abs(part * last - round(part * last))
                    found.append((float(off), math.ldexp(last, exponent)))
    found.sort()
    return [x for _, x in found]


def drawn():
    """Draw a number of any size, of a middle one, near 0, whole, or near a part of a turn."""
    kind = RANDOM.randrange(6)
    if kind == 0:
        return from_bits(RANDOM.randrange(1, 0x7FF0000000000000))
    if kind == 1:
        return RANDOM.uniform(0, 10)
    if kind == 2:
        return 2.0 ** RANDOM.uniform(-29, 0)
    if kind == 3:
        return float(RANDOM.randrange(1, 10**9))
    if kind == 4:
        return RANDOM.randrange(1, 2000) * math.pi / RANDOM.choice([1, 2, 4, 6])
    return 2.0 ** RANDOM.uniform(0, 80)


def one_side():
    """Give angles that say how each part of the way is taken."""
    yield from [0.0, LEAST, MOST, 1.0, 2.0, 3.0, 10.0, 1e22, 0.5, math.pi, math.pi / 2]
    for exponent in [-28, -27, -26, -25, -24, -1, 0, 1, 2, 52, 53, 63, 64, 1023]:
        two = 2.0**exponent
        yield from [math.nextafter(two, 0), two, math.nextafter(two, MOST)]
    for eighth in range(1, 20):
        near = eighth * math.pi / 4
        yield from [math.nextafter(near, 0), near, math.nextafter(near, MOST)]
    yield 6381956970095103.0 * 2.0**797
    yield from next_to_quarters()[:200]


def points():
    """Give points on the sides of each part, next to them, and at both ends of the range."""
    sides = [0.0, LEAST, 2.0**-1022, 1.0, 3.0, MOST]
    yield from ((y, x) for y in sides for x in sides)
    for sixteenths in range(33):
        near = sixteenths / 32
        for y in [math.nextafter(near, 0), near, math.nextafter(near, 1)]:
            yield from [(y, 1.0), (1.0, y), (y * 3, 3.0), (y * 2.0**900, 2.0**900)]
    for exponent in [-60, -57, -56, -55, -54, -53, -30, -27, -26, -18]:
        for _ in range(12):
            y, x = RANDOM.uniform(0.5, 1), RANDOM.uniform(0.5, 1)
            yield from [(y * 2.0**exponent, x), (x, y * 2.0**exponent)]
        yield from [(2.0**exponent, 1.0), (1.0, 2.0**exponent)]
    # Just in the middle between two numbers that have fewer bits, or next to that.
    for y in [1, 3, 5, 7, 2**52 + 1, 2**52 + 3, 2**53 - 1]:
        for x in [2.0, 6.0, 4.0]:
            yield from [(y * LEAST, x), (y * LEAST * 2.0**40, x * 2.0**40)]
        yield from [(y * 2.0**-60, 2.0**1015), (y * 3 * LEAST, 6.0)]


def next_to_a_middle():
    """Give the numbers whose result lies as near to the middle between two as any.

    A sine is `x - x**3/6` and so on, a cosine `1 - x**2/2`, and the angle of a point beside 1
    is `x - x**3/3`. Where the second part is an odd number of halves of the last bit, only
    the rounding of `x` says to which side the result lies.
    """
    for exponent in range(-26, -19):
        for odd in RANDOM.sample(range(1, 8 ** (exponent + 26) * 2 + 2, 2), k=1) * 3:
            half = Decimal(odd * RANDOM.choice([1, 3, 5])) * Decimal(2) ** (exponent - 53)
            root = Decimal(1) / 3
            sides = [(half * 6) ** root, (half * 3) ** root]
            sides.append((Decimal(odd) * Decimal(2) ** -53).sqrt())
            for of, side in zip(["sin", "atan2", "cos"], sides, strict=True):
                near = float(side)
                for x in [math.nextafter(near, 0), near, math.nextafter(near, 1)]:
                    yield of, x


def main():
    """Write one line for each case."""
    decimal.setcontext(decimal.Context(prec=DIGITS + 30, Emax=10**6, Emin=-(10**6)))
    count = int(sys.argv[1]) if len(sys.argv) > 1 else 0
    angles, pairs = ([], []) if count else (list(one_side()), list(points()))
    for of, x in [] if count else next_to_a_middle():
        if of == "atan2":
            pairs += [(x, 1.0), (x * 2.0**70, 2.0**70)]
        else:
            angles.append(x)
    for _ in range(count or 500):
        angles.append(drawn())
        a, b = drawn(), drawn()
        pairs += [(a, b), (a, min(max(a * RANDOM.uniform(-2, 2), -MOST), MOST))]
    for x in angles:
        x = RANDOM.choice([1, -1]) * x
        sine, cosine = (nearest(Fraction(of)) for of in turned(x))
        case = {"x": bits(x), "sin": bits(sine), "cos": bits(cosine)}
        print(json.dumps(case, separators=(",", ":")))
    for y, x in pairs:
        # There is one 0 in cotl.
        y, x = (RANDOM.choice([1, -1]) * side + 0.0 for side in (y, x))
        case = {"y": bits(y), "x": bits(x), "atan2": bits(nearest(angle(y, x)))}
        print(json.dumps(case, separators=(",", ":")))


main()
