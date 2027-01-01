"""The programs of src/programs.cotl in Python, each written as its cotl is.

    reference.py DATA TIMINGS      the least of so many timings, in nanoseconds a thing

DATA is what `cotl-bench data` prints. A line is a name and its time. Where Python has a
shorter way that the cotl does not take, the longer one stands here on purpose.
"""

# ruff: noqa: D103, FURB192, PERF402

import base64
import hashlib
import json
import math
import re
import sys
import time
import zlib
from datetime import datetime, timedelta

with open(sys.argv[1], encoding="utf-8") as file:
    GIVEN = json.load(file)
TIMINGS = int(sys.argv[2])
SLOW = re.compile(r'/p/\d+7 HTTP/1\.1" 5\d\d ')


def cond(folder, job, mode):
    return folder.startswith("/srv/") and "vim" not in job and mode == "normal"


def sum_of(n):
    s = 0
    i = 0
    while i < n:
        s += i
        i += 1
    return s


def fib(n):
    return n if n < 2 else fib(n - 1) + fib(n - 2)


def words(items):
    counts = {}
    for w in items:
        counts[w] = counts.get(w, 0) + 1
    return len(counts)


def append(items):
    out = []
    for w in items:
        out.append(w)
    return len(out)


def join_of(items):
    out = ""
    for w in items:
        out += w
    return out.startswith("w")


def fields(log):
    n = 0
    for line in log:
        f = line.split(" ")
        if f[7] == "500":
            n += 1
    return n


def records(files):
    large = [
        {"name": f["name"], "kb": f["size"] // 1024, "kind": f["kind"]}
        for f in files
        if f["size"] > 2048
    ]
    groups = {}
    for f in large:
        groups.setdefault(f["kind"], []).append(f)
    return len(
        [{"kind": k, "kb": sum([f["kb"] for f in g])} for k, g in groups.items()]
    )


def order(files):
    return sorted(files, key=lambda f: f["size"])[0]["size"]


def pattern(log):
    return len([line for line in log if SLOW.search(line)])


def texts(files):
    n = 0
    for f in files:
        line = f"{f['name']}: {f['size'] // 1024} KB of {f['kind'].upper()}"
        n += len(line)
    return n


def json_read(written):
    return len(json.loads(written))


def json_write(files):
    return len(json.dumps(files))


def times(dates):
    first = datetime.fromisoformat("2026-05-01T08:00:00Z")
    late = timedelta(hours=12)
    return len([t for t in dates if datetime.fromisoformat(t) - first > late])


def axis(files):
    return sum([math.log(f["size"] + 1, 10) for f in files])


def halved(files):
    return sum([0.5 ** (f["size"] / 100000) for f in files])


def circle(files):
    return sum([math.atan2(math.sin(f["size"]), math.cos(f["size"])) for f in files])


def ranged(n):
    s = 0
    for i in range(n):
        s += i
    return s


def added(a, b):
    return a + b


def is_under(a, b):
    return a < b


def untyped(n):
    s = i = 0
    while is_under(i, n):
        s = added(s, i)
        i = added(i, 1)
    return s


def kinds(files):
    s = 0
    for f in files:
        match f:
            case {"kind": "file", "size": int(size)}:
                s += size // 4096 + 1
            case {"kind": "folder"}:
                s += 1
            case {"kind": "link"}:
                pass
            case _:
                raise ValueError(f)
    return s


def frames(stream):
    left = memoryview(stream)
    count = 0
    while left:
        size = int.from_bytes(left[:4], "big")
        if left[4 : 4 + size][:1] == b"\x01":
            count += 1
        left = left[4 + size :]
    return count


def digest(stream):
    return hashlib.sha256(stream).digest()


def base64_both(stream):
    return len(base64.b64decode(base64.b64encode(stream)))


def gzip_decode(page):
    return len(zlib.decompress(page, wbits=31))


def least(done, things, rounds, *given):
    best = float("inf")
    for _ in range(TIMINGS):
        clock = time.perf_counter_ns()
        for _ in range(rounds):
            done(*given)
        best = min(best, time.perf_counter_ns() - clock)
    return best / (rounds * things)


items, log, files = GIVEN["items"], GIVEN["log"], GIVEN["files"]
stream = base64.b64decode(GIVEN["stream"])
for of, things, rounds, *given in [
    (cond, 1, 10_000, GIVEN["folder"], GIVEN["job"], GIVEN["mode"]),
    (sum_of, 100_000, 4, 100_000),
    (fib, 21_891, 10, 20),
    (words, len(items), 10, items),
    (append, len(items), 10, items),
    (join_of, len(items), 10, items),
    (fields, len(log), 10, log),
    (records, len(files), 10, files),
    (order, len(files), 10, files),
    (pattern, len(log), 10, log),
    (texts, len(files), 10, files),
    (json_read, len(files), 10, GIVEN["written"]),
    (json_write, len(files), 10, files),
    (times, len(GIVEN["dates"]), 10, GIVEN["dates"]),
    (axis, len(files), 10, files),
    (halved, len(files), 10, files),
    (circle, len(files), 10, files),
    (ranged, 100_000, 4, 100_000),
    (untyped, 100_000, 4, 100_000),
    (kinds, len(files), 10, files),
    (frames, 2_048, 10, stream),
    (digest, 512, 4, stream),
    (base64_both, 512, 4, stream),
    (gzip_decode, 64, 20, base64.b64decode(GIVEN["page_gzip"])),
]:
    print(of.__name__, f"{least(of, things, rounds, *given):.3f}")
