"""Makes `logs.jsonl`: numbers and bases with the logarithm that Python works out.

`math.log` gives the `num` that is nearest to the logarithm. Python's `decimal` works
it out in another way and in tens, here to 130 digits, and the `num` nearest to that is
what the test `a_logarithm_is_the_num_that_is_nearest` of `src/functions/roots.rs` holds
`math.log` to. A case without a base is a natural logarithm. The numbers are written as
the bits of the `num`, so that nothing is rounded on the way.

    python3 core/tests/logs.py > core/tests/logs.jsonl
"""

import decimal
import json
import random
import struct

RANDOM = random.Random(20261228)

# The steps of a `num` above 1 and below it.
ABOVE, BELOW = 2.0**-52, 2.0**-53
LEAST, MOST = 5e-324, 1.7976931348623157e308

# The `num` whose natural logarithm is known to lie nearest to the middle between two.
HARDEST = float(0b10110001010101000100001100001001101100010100110110110) * 2.0**626


def bits(number):
    """Write a number as the sixteen digits of its bits."""
    return struct.pack(">d", number).hex()


def drawn():
    """Draw a number: of any size, near 1, near 0, whole, or a power of 2."""
    kind = RANDOM.randrange(7)
    if kind == 0:
        any_bits = RANDOM.randrange(1, 0x7FF0000000000000)
        return struct.unpack(">d", struct.pack(">Q", any_bits))[0]
    if kind == 1:
        return 1 + RANDOM.randrange(1, 2000) * ABOVE
    if kind == 2:
        return 1 - RANDOM.randrange(1, 2000) * BELOW
    if kind == 3:
        return RANDOM.randrange(1, 2000) * LEAST
    if kind == 4:
        return float(RANDOM.randrange(2, 10**6))
    if kind == 5:
        return 2.0 ** RANDOM.randrange(-1074, 1024)
    return RANDOM.uniform(0.5, 2)


def near_one(steps):
    """Give the number that lies so many steps above 1, or below it."""
    return 1 + steps * (ABOVE if steps > 0 else BELOW)


def cases():
    """Give the numbers and bases: first those that are named, then 1500 drawn ones."""
    yield from [
        (LEAST, None),
        (MOST, None),
        (2.2250738585072014e-308, 10.0),
        (1.0, None),
        (1.0, 3.0),
        (1000.0, 10.0),
        (0.001, 10.0),
        (8.0, 4.0),
        (2.0, 8.0),
        (0.125, 2.0),
        (10.0, 10.0),
        (2.0**0.5, None),
        (near_one(1), near_one(-1)),
        (MOST, near_one(1)),
        (LEAST, near_one(-1)),
        (near_one(1), MOST),
        (HARDEST, None),
    ]
    for steps in (-3, -2, -1, 1, 2, 3, 599):
        for of_base in (-2, -1, 1, 2, 5):
            yield near_one(steps), near_one(of_base)
    yield from [(2.0**53 + 2, None), (2.0**63, 2.0), (2.0**53, 2.0)]
    yield from ((10.0**power, 10.0) for power in range(-22, 23) if power)
    yield from ((2.0**power, 8.0) for power in (-1074, -9, -1, 1, 3, 7, 1023))
    yield from [(5.0, 0.2), (0.2, 5.0), (3.0, 9.0)]
    for _ in range(1500):
        yield drawn(), None if RANDOM.random() < 0.4 else drawn()


def main():
    """Print each case once, as a line of JSON."""
    decimal.setcontext(decimal.Context(prec=130, Emax=999999, Emin=-999999))
    seen = set()
    for number, base in cases():
        # No logarithm has the base 1.
        if base == 1 or (number, base) in seen:
            continue
        seen.add((number, base))
        log = decimal.Decimal(number).ln()
        case = {"x": bits(number)}
        if base is not None:
            log /= decimal.Decimal(base).ln()
            case["base"] = bits(base)
        # A sum with 0 has no `-0.0`.
        case["log"] = bits(float(log) + 0.0)
        print(json.dumps(case, separators=(",", ":")))


if __name__ == "__main__":
    main()
