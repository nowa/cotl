"""Makes `unpacks.jsonl`: compressed data, and what zlib and zstd make of it.

The data is what the two libraries write of inputs of several kinds, at their levels, with
every strategy of zlib and with small windows, and the same data changed a little: a bit
turned, a byte set, taken out or doubled, the end cut off, or bytes put behind it. Changed data
is taken or refused as the library takes or refuses it. What comes out is what the test
`data_is_taken_or_refused_as_the_references_do` of `unpacks.rs` holds `gzip.decode`,
`zlib.decode` and `zstd.decode` to. A case that is refused has no `sha256`.

A case with `flips` is data with one bit turned, for each bit in its order: the first eight
digits of the SHA-256 of what the library reads then, or how many are refused in a row.

It needs Python 3.14 or later, which has zstd.

    python3 core/tests/unpacks.py > core/tests/unpacks.jsonl
"""

import base64
import gzip
import hashlib
import json
import random
import struct
import zlib
from compression import zstd

RANDOM = random.Random(20270102)
GZIP, ZLIB = 31, 15
CHANGES = 9


def inputs():
    """Give the inputs: nothing, a byte, a text, one byte many times, a pattern, and noise."""
    words = [b"deploy", b"build", b"ended", b"fails", b"on", b"when", b"the", b"queue", b"\n"]
    text = b" ".join(RANDOM.choice(words) for _ in range(160))
    return [
        b"",
        b"\x5a",
        text,
        bytes(70_000),
        b"abcde" * 200,
        bytes(index % 251 for index in range(1_200)),
        RANDOM.randbytes(300),
        text[:300] + RANDOM.randbytes(40) + text[:300],
    ]


def deflated(data, window, level, strategy):
    """Give what zlib writes, in a format that the window says."""
    made = zlib.compressobj(level, zlib.DEFLATED, window, 8, strategy)
    return made.compress(data) + made.flush()


def member(data, flags, more=b"", checks=True):
    """Give a member of gzip whose header has parts that Python does not write."""
    head = bytes([0x1F, 0x8B, 8, flags]) + struct.pack("<I", 1_800_000_000) + b"\x00\x03" + more
    if flags & 2:
        head += struct.pack("<H", (zlib.crc32(head) ^ (not checks)) & 0xFFFF)
    end = struct.pack("<II", zlib.crc32(data), len(data))
    return head + deflated(data, -15, 6, 0) + end


def written():
    """Give data as it is written, each with its format."""
    for data in inputs():
        for level, strategy in [(0, 0), (1, 0), (6, 0), (9, 0), (6, 1), (6, 2), (6, 3), (6, 4)]:
            if level == 0 and len(data) > 2_000:
                continue
            yield "gzip", deflated(data, GZIP, level, strategy)
            yield "zlib", deflated(data, ZLIB, level, strategy)
        yield "zlib", deflated(data, 9, 9, 0)
        for level in (1, 3, 12, 19):
            yield "zstd", zstd.compress(data, level)
        for size, sum_of, window in [(0, 1, 10), (1, 1, 17), (0, 0, 23)]:
            options = {
                zstd.CompressionParameter.content_size_flag: size,
                zstd.CompressionParameter.checksum_flag: sum_of,
                zstd.CompressionParameter.window_log: window,
            }
            yield "zstd", zstd.compress(data, options=options)
        made = zstd.ZstdCompressor(3)
        pieces = [data[at : at + 97] for at in range(0, min(len(data), 970), 97)]
        blocks = [made.compress(piece, made.FLUSH_BLOCK) for piece in pieces]
        yield "zstd", b"".join(blocks) + made.flush()
    hello = b"hello, hello, hello"
    name, comment, extra = b"a name\x00", b"what it is\x00", b"\x05\x00\x01\x02\x03\x04\x05"
    yield "gzip", member(hello, 4 | 8 | 16, extra + name + comment)
    yield "gzip", member(hello, 2 | 8, name)
    yield "gzip", member(hello, 2 | 8, name, checks=False)
    yield "gzip", member(hello, 1)
    yield "gzip", member(hello, 32)
    yield "gzip", gzip.compress(hello) + gzip.compress(b"") + gzip.compress(hello)
    skipped = b"\x50\x2a\x4d\x18\x03\x00\x00\x00abc"
    yield "zstd", zstd.compress(hello) + skipped + zstd.compress(hello) + skipped
    yield "zstd", skipped
    words = zstd.train_dict([bytes([at]) + hello * 9 + bytes([at]) for at in range(200)], 400)
    yield "zstd", zstd.compress(hello, zstd_dict=words)
    yield "zlib", b"\x78\xbb\x00\x00\x00\x01" + deflated(hello, -15, 6, 0)


def changed(data):
    """Give the data with a few changes, half of them near its beginning."""
    data = bytearray(data)
    for _ in range(RANDOM.randint(1, 3)):
        if not data:
            break
        at = RANDOM.randrange(RANDOM.choice([len(data), min(len(data), 48)]))
        kind = RANDOM.randrange(8)
        if kind < 3:
            data[at] ^= 1 << RANDOM.randrange(8)
        elif kind == 3:
            data[at] = RANDOM.randrange(256)
        elif kind == 4:
            del data[at]
        elif kind == 5:
            data.insert(at, data[at])
        elif kind == 6:
            del data[at:]
        else:
            data += bytes([RANDOM.randrange(256), 0, 0xFF])
    return bytes(data)


def small():
    """Give data of zstd in which every part of its format stands, and no checksum hides one."""
    letters = bytes(RANDOM.choice(b"aaaabbbccdefgh") for _ in range(120))
    words = b" ".join(RANDOM.choice([b"on", b"deploy", b"ended", b"when"]) for _ in range(40))
    yield zstd.compress(letters, 1)
    yield zstd.compress(words, 19)
    yield zstd.compress(words[:90] + letters + words[:90], 12)
    yield zstd.compress(bytes(300) + b"ab" * 40)
    yield zstd.compress(RANDOM.randbytes(20))
    # Blocks that go on with the codes of the block before them.
    made = zstd.ZstdCompressor(19)
    blocks = [made.compress(part, made.FLUSH_BLOCK) for part in (words, words[7:], letters)]
    yield b"".join(blocks) + made.flush()


def flips(data):
    """Give what the library makes of the data with each bit turned, as a text."""
    told, refused = [], 0
    for at in range(len(data) * 8):
        turned = bytearray(data)
        turned[at // 8] ^= 1 << at % 8
        given = read("zstd", bytes(turned))
        if given is None:
            refused += 1
            continue
        told += [f"-{refused}"] * (refused > 0) + [hashlib.sha256(given).hexdigest()[:8]]
        refused = 0
    return " ".join(told + [f"-{refused}"] * (refused > 0))


class Bits:
    """Writes the bits of deflate."""

    def __init__(self):
        """Begin with none."""
        self.bits = []

    def number(self, value, count):
        """Write a number, its lowest bit first."""
        self.bits += [value >> at & 1 for at in range(count)]

    def code(self, value, count):
        """Write a code, its highest bit first."""
        self.bits += [value >> at & 1 for at in reversed(range(count))]

    def done(self):
        """Give the bytes."""
        bits = self.bits + [0] * (-len(self.bits) % 8)
        each = range(0, len(bits), 8)
        return bytes(sum(bit << at for at, bit in enumerate(bits[by : by + 8])) for by in each)


def dynamic(lengths, distances, data, end=True):
    """Give zlib data whose block names these lengths of its codes, each of 8 or 9 bits or 0."""
    bits = Bits()
    bits.number(1 | 2 << 1, 3)
    bits.number(len(lengths) - 257, 5)
    bits.number(len(distances) - 1, 5)
    # The code of the lengths: 0, 1, 8 and 9, each of two bits.
    order = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15]
    bits.number(18 - 4, 4)
    for of in order[:18]:
        bits.number(2 if of in (0, 1, 8, 9) else 0, 3)
    for length in [*lengths, *distances]:
        bits.code({0: 0, 1: 1, 8: 2, 9: 3}[length], 2)
    codes, code = {}, 0
    for size in (8, 9):
        for symbol, length in enumerate(lengths):
            if length == size:
                codes[symbol] = code, size
                code += 1
        code <<= 1
    for symbol in [*data, *([256] if end else [])]:
        bits.code(*codes[symbol])
    return b"\x78\x01" + bits.done() + struct.pack(">I", zlib.adler32(data))


def by_hand():
    """Give data that no library writes, whose checksums are right."""
    # 255 codes of 8 bits and two of 9 are a whole code: the bytes, and the end of the block.
    lengths = [8] * 255 + [9, 9]
    yield "zlib", dynamic(lengths + [0] * 29, [1, 1], b"hello")
    yield "zlib", dynamic(lengths + [0] * 30, [1, 1], b"hello")
    yield "zlib", dynamic(lengths + [0] * 31, [1, 1], b"hello")
    yield "zlib", dynamic(lengths, [1, 1] + [0] * 28, b"hello")
    yield "zlib", dynamic(lengths, [1, 1] + [0] * 29, b"hello")
    yield "zlib", dynamic(lengths, [1, 1] + [0] * 30, b"hello")
    # No code for the end of the block, in data that ends where its bits do.
    yield "zlib", dynamic([8] * 256 + [0], [1, 1], b"hello", end=False)
    # A window of 64 KiB.
    yield "zlib", b"\x88\x1c" + zlib.compress(b"hello")[2:]
    # A stored block and a fixed one, with the two kinds that are no block.
    for kind in range(4):
        bits = Bits()
        bits.number(1 | kind << 1, 3)
        bits.number(0, 7)
        yield "zlib", b"\x78\x01" + bits.done() + b"\x00\xff\xff" + b"\x00\x00\x00\x01"


def long():
    """Give data whose literals say their length in each of the ways that there are.

    Each byte is one of sixteen, so that half the bits hold it, and nothing of it comes again for
    long enough to be copied. It stands in the file as it is written and not changed: from 256
    literals on they are in four streams, and the library does not look whether each of these is
    read to its end.
    """
    numbers = random.Random(5)
    for length in (700, 9_000, 19_400):
        yield "zstd", zstd.compress(bytes(numbers.randrange(16) for _ in range(length)), 1)


def has_empty_block(data):
    """Say whether a compressed block of no bytes stands in the frames, which are whole.

    RFC 8878 has none. The library refuses one where it reads a frame at once, and passes over
    it where it reads a stream, as Python has it do.
    """
    at = 0
    while at < len(data):
        if data[at + 1 : at + 4] == b"\x2a\x4d\x18":
            at += 8 + int.from_bytes(data[at + 4 : at + 8], "little")
            continue
        flags = data[at + 4]
        single = flags >> 5 & 1
        at += 5 + (not single) + (0, 1, 2, 4)[flags & 3] + (single, 2, 4, 8)[flags >> 6]
        is_last = False
        while not is_last:
            header = int.from_bytes(data[at : at + 3], "little")
            is_last, kind, size = header & 1, header >> 1 & 3, header >> 3
            if kind == 2 and size == 0:
                return True
            at += 3 + (1 if kind == 1 else size)
        at += 4 * (flags >> 2 & 1)
    return False


def read(kind, data):
    """Give what the library reads, or nothing where it refuses the data."""
    try:
        if kind == "zstd":
            options = {zstd.DecompressionParameter.window_log_max: 23}
            # Data of no frame at all is an end before the beginning.
            given = zstd.decompress(data, options=options) if data else None
            return None if given is not None and has_empty_block(data) else given
        given = b""
        while True:
            one = zlib.decompressobj(GZIP if kind == "gzip" else ZLIB)
            given += one.decompress(data)
            if not one.eof or (one.unused_data and kind == "zlib"):
                return None
            data = one.unused_data
            if not data:
                return given
    except (zlib.error, zstd.ZstdError):
        return None


def main():
    """Write each case once, on a line."""
    for data in small():
        told = {"format": "zstd", "data": base64.b64encode(data).decode(), "flips": flips(data)}
        print(json.dumps(told, separators=(",", ":")))
    seen = set()
    as_they_are = list(long())
    for kind, data in [*written(), *by_hand(), *as_they_are]:
        # What is large in any form is changed less often: its text would be most of the file.
        times = CHANGES if len(data) < 700 else 2
        times *= (kind, data) not in as_they_are
        for case in [data] + [changed(data) for _ in range(times)]:
            if (kind, case) in seen:
                continue
            seen.add((kind, case))
            given = read(kind, case)
            line = {"format": kind, "data": base64.b64encode(case).decode()}
            if given is not None:
                line["sha256"] = hashlib.sha256(given).hexdigest()
                line["bytes"] = len(given)
            print(json.dumps(line, separators=(",", ":")))


main()
