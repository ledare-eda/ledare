# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Writes hypot_cpython.commented.txt, CPython 3.12's `math.hypot` of random vectors to the
bit, which `//ledare:portable_hypot_rust_test` and
`//ledare/spec:hypot_cpython_test` hold `portable_hypot::hypot`
(ledare/portable_hypot.rs) and a sensitivity's worsts to, so that no test
needs Python to compare them.

The vectors are of the lengths and magnitudes that a sensitivity's worsts
take, two figures of 1e-12 to 1e3 in either sign, and of every other: one
coordinate to forty, past the sixteen that CPython keeps on its stack;
coordinates of one scale, where the summation's rounding shows, or of any,
subnormals, signed zeros, infinities and NaNs among them; and every pair of
the special values. Each line is a vector's coordinates and `math.hypot`'s
result, each as its IEEE 754 bits in hexadecimal, the result after "=".

Written once with the repository's interpreter, CPython 3.12 (MODULE.bazel's
`python.toolchain`), whose `math.hypot` algorithm `portable_hypot` uses for
cross-platform bit-exactness; rerun it, from the repository's root, to write
the file again:

    bazel run //ledare:hypot_cpython -- $PWD/ledare/testdata/hypot_cpython.commented.txt

The seed is fixed, so that another run of the same interpreter writes the
same file; a change of interpreter whose `math.hypot` computes otherwise
changes it.
"""

from __future__ import annotations

import math
import platform
import random
import struct
import sys
from collections.abc import Sequence
from pathlib import Path

from python.runfiles import runfiles

_SPECIAL = (
    0.0,
    -0.0,
    5e-324,
    2.2250738585072014e-308,
    2.225073858507201e-308,
    2.0**-1024,
    2.0**-1023,
    1.0,
    0.5,
    0.75,
    1.7976931348623157e308,
    2.0**1023,
    math.inf,
    -math.inf,
    math.nan,
)


def _bits(value: float) -> str:
    """`value`'s IEEE 754 bits, as 16 hexadecimal digits."""
    return f"{struct.unpack('<Q', struct.pack('<d', value))[0]:016x}"


def _coordinate(rng: random.Random) -> float:
    """A coordinate of any magnitude: subnormal, normal of any exponent, an
    exact power of two, or a special value, of either sign."""
    kind = rng.random()
    if kind < 0.05:
        return rng.choice(_SPECIAL)
    if kind < 0.15:
        value = rng.randrange(1, 2**52) * 5e-324
    elif kind < 0.25:
        value = 2.0 ** rng.randrange(-1074, 1024)
    else:
        value = rng.uniform(1, 2) * 2.0 ** rng.randrange(-1074, 1024)
    return value if rng.random() < 0.5 else -value


def _figure(rng: random.Random) -> float:
    """A sensitivity's figure, as the gradients' reductions give them."""
    return rng.uniform(-1, 1) * 10 ** rng.uniform(-12, 3)


def vectors() -> list[list[float]]:
    """The vectors, in the file's order."""
    rng = random.Random(6)
    found: list[list[float]] = [[a, b] for a in _SPECIAL for b in _SPECIAL]
    found += [[_figure(rng), _figure(rng)] for _ in range(150)]
    for trial in range(250):
        # Mostly two, as a sensitivity's worsts take; else up to 40.
        n = 2 if trial % 2 else rng.randrange(0, 41)
        if rng.random() < 0.5:
            scale = 2.0 ** rng.randrange(-1074, 1024)
            found.append([rng.uniform(-1, 1) * scale for _ in range(n)])
        else:
            found.append([_coordinate(rng) for _ in range(n)])
    return found


def lines(found: Sequence[Sequence[float]]) -> list[str]:
    """The file's lines: a header, then each vector's bits and its length's."""
    header = [
        f"# CPython {platform.python_version()}'s math.hypot, written by "
        "hypot_cpython.py; each line: the coordinates' bits = the length's.",
    ]
    return header + [
        " ".join([*(_bits(x) for x in vector), "=", _bits(math.hypot(*vector))])
        for vector in found
    ]


def main(argv: Sequence[str]) -> None:
    header, path = argv
    files = runfiles.Create()
    located = files.Rlocation(header) if files is not None else None
    assert located is not None, header
    spdx = Path(located).read_text(encoding="utf-8")
    Path(path).write_text(spdx + "\n".join(lines(vectors())) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main(sys.argv[1:])
