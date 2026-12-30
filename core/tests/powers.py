"""Makes `powers.jsonl`: powers of *e* and of other numbers, as Python works them out.

`math.exp`, and `pow` with a `num`, give the `num` that is nearest to the result, and of two
that are as near the one whose last bit is 0. Python's `decimal` works a power out in
another way and in tens, here to 130 digits. Where that lies next to the middle between two
numbers, whole numbers of any size say whether it is the middle. What comes out is what the
test `a_power_is_the_num_that_is_nearest` of `src/functions/roots/powers.rs` holds the two
functions to. A case without an `x` is a power of *e*, and one without an `is` is past the
range. The numbers are written as the bits of the `num`, so that nothing is rounded on the
way.

    python3 core/tests/powers.py > core/tests/powers.jsonl
"""

import decimal
import json
import math
import random
import struct
from fractions import Fraction

RANDOM = random.Random(20261230)
DIGITS = 130
MOST = 1.7976931348623157e308


def bits(number):
    """Write a number as the sixteen digits of its bits."""
    return struct.pack(">d", number).hex()


def from_bits(whole):
    """Give the number that has these bits."""
    return struct.unpack(">d", struct.pack(">Q", whole))[0]


def nearest(exact):
    """Give the number nearest to a fraction above 0, or nothing where that is past the range."""
    try:
        # The quotient of two whole numbers is rounded once, whatever their size.
        return exact.numerator / exact.denominator
    except OverflowError:
        return None


def is_power(middle, x, power):
    """Say whether a fraction is `x` at the power: both at the power's divisor are compared."""
    if abs(power.numerator) > 4096:
        return False
    return middle**power.denominator == Fraction(x) ** power.numerator


def power_of(x, power):
    """Give the number nearest to `x` at a power, or to *e* at it where `x` is nothing."""
    context = decimal.getcontext()
    log = 1 if x is None else decimal.Decimal(x).ln()
    size = decimal.Decimal(power) * log
    if size > 800:
        return None
    if size < -800:
        return 0.0
    about = Fraction(context.exp(size))
    result = nearest(about)
    if result is None or x is None:
        return result
    for other in [math.nextafter(result, 0), math.nextafter(result, math.inf)]:
        if math.isinf(other):
            continue
        middle = (Fraction(result) + Fraction(other)) / 2
        off = abs(middle - about) / about
        if off < Fraction(1, 10**100):
            if is_power(middle, x, Fraction(power)):
                return nearest(middle)
            assert off > Fraction(1, 10 ** (DIGITS - 5)), (x, power)
    return result


def drawn():
    """Draw a number above 0: of any size, near 1, whole, or a power of 2."""
    kind = RANDOM.randrange(7)
    if kind == 0:
        return from_bits(RANDOM.randrange(1, 0x7FF0000000000000))
    if kind == 1:
        return 1 + RANDOM.randrange(1, 2000) * 2.0**-52
    if kind == 2:
        return 1 - RANDOM.randrange(1, 2000) * 2.0**-53
    if kind == 3:
        return RANDOM.randrange(1, 2000) * 5e-324
    if kind == 4:
        return float(RANDOM.randrange(2, 10**6))
    if kind == 5:
        return 2.0 ** RANDOM.randrange(-1074, 1024)
    return RANDOM.uniform(0.5, 2)


def of_e():
    """Give powers of *e*: those at the ends of the range, those next to 0, and drawn ones."""
    ends = [709.782712893384, -745.1332191019411, -744.4400719213812, -708.3964185322641]
    for end in ends:
        yield from [math.nextafter(end, 0), end, math.nextafter(end, 1000 * end)]
    for size in [1.0, 0.5, 2.0, 1000.0, MOST, 5e-324, 2.0**-55, 2.0**-54, 2.0**-53, 3e-16]:
        yield from [size, -size]
    for whole in range(-1074, 1024, 41):
        yield whole * math.log(2) or 1e-300
    for _ in range(400):
        yield RANDOM.uniform(-746, 710)
        yield RANDOM.choice([1, -1]) * 2.0 ** RANDOM.uniform(-60, 9)


def drawn_powers():
    """Give a number and a power whose result is mostly in the range."""
    for _ in range(900):
        x = drawn()
        log = math.log(x)
        if log == 0:
            continue
        power = RANDOM.uniform(-746, 710) / log
        kind = RANDOM.randrange(4)
        if kind == 1:
            power = float(round(power)) or 3.0
        elif kind == 2:
            power = round(power * 8) / 8 or 0.125
        elif kind == 3:
            power = float(RANDOM.randrange(2, 40))
        if math.isfinite(power):
            yield x, power


def between():
    """Give powers that lie just between two numbers, and some that lie next to one."""
    for power in range(2, 35):
        least, most = 2 ** (53 / power), 2 ** (54 / power)
        odd = [a for a in range(int(least), int(most) + 2) if a % 2] if power > 5 else []
        for _ in range(6):
            odd.append(RANDOM.randrange(int(least), int(most) + 1) | 1)
        for a in odd[-6:]:
            for exponent in [0, RANDOM.randrange(-900 // power, 900 // power + 1)]:
                yield a * 2.0**exponent, float(power)
    # The powers of a root: 54 bits in all, where the number itself has no more than 53.
    for halves in range(1, 5):
        root = 2**halves
        for power in range(root + 1, 35, 2):
            for _ in range(4):
                a = RANDOM.randrange(int(2 ** (53 / power)), int(2 ** (54 / power)) + 1) | 1
                if a**root < 2**53:
                    exponent = RANDOM.randrange(-20, 20)
                    yield a**root * 2.0 ** (exponent * root), power / root
    # Below the normal numbers, which have fewer bits.
    for a in [*range(3, 40, 2), 1001, 1449]:
        yield a * 2.0**-215, 5.0
        yield a * 2.0**-215, 3.0
        yield a * a * 2.0**-430, 2.5
    yield 3 * 2.0**-43, 25.0
    for power in [1074.0, 1075.0, 1076.0]:
        yield 0.5, power
        yield 2.0, -power
        yield 0.25, power / 2


def next_to_1():
    """Give powers with a half or a quarter of numbers next to 1, as near to a middle as any.

    `(1 + d) ** (1/2)` is `1 + d/2 - d*d/8` and so on. Where `d` is an odd number of the last
    bit, `d/2` lies just in the middle between two numbers, and only the square of `d`, which
    is some 2^-105, says to which side the result lies.
    """
    for root in [2, 4]:
        for over in [1, 3, 5, 7, 9, 33]:
            for most in [1, 2, 8, 500]:
                odd = root // 2 * (2 * RANDOM.randrange(most) + 1)
                for x in [1 + odd * 2.0**-52, 1 - odd * 2.0**-53]:
                    yield x * 2.0 ** (root * RANDOM.randrange(-9, 10)), over / root
                    yield x, -over / root


def main():
    """Write one line for each case."""
    decimal.setcontext(decimal.Context(prec=DIGITS, Emax=10**6, Emin=-(10**6)))
    cases = [(None, power) for power in of_e()]
    cases += [(208065 / 131072, 3.0), (43291044225 / 17179869184, 1.5)]
    cases += [(1.05, 20.0), (2.0, 0.5), (10.0, 308.0), (10.0, 309.0), (10.0, -323.0)]
    cases += [*between(), *drawn_powers(), *next_to_1()]
    for x, power in cases:
        case = {"power": bits(power)}
        if x is not None:
            case = {"x": bits(x), "power": bits(power)}
        result = power_of(x, power)
        if result is not None:
            case["is"] = bits(result)
        print(json.dumps(case, separators=(",", ":")))


main()
