# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Writes the inputs of `SortTest`, voltages_reading_test.py's until
16i-15j, and CPython's `sorted` index permutations as a `PythonSortCases`
protobuf for `voltages_reading_rust_test`. Holds no judging code."""

from __future__ import annotations

import math
import random
import struct
import sys
from pathlib import Path

from ledare.signoff.voltages.python_sort_cases_pb2 import (
    PythonSortCases,
    SortCase,
    SortKey,
)


def _bits(value: float) -> int:
    return struct.unpack("<Q", struct.pack("<d", value))[0]


def _make_case(label: str, keys: list[tuple[float, float, str]]) -> SortCase:
    order = sorted(range(len(keys)), key=lambda k: keys[k])
    return SortCase(
        label=label,
        keys=[
            SortKey(first_bits=_bits(a), second_bits=_bits(b), item=c)
            for a, b, c in keys
        ],
        expected_order=order,
    )


def cases() -> PythonSortCases:
    """Every case of `SortTest`, paired with CPython's exact index
    permutation."""
    nan_cases: list[SortCase] = []
    rng = random.Random(5)
    figures = [0.0, -0.0, 1.0, 1.5, 2.0, math.nan, math.inf, -math.inf]
    for size in [*range(0, 70), 100, 127, 128, 129, 200, 257, 500, 1000]:
        for trial in range(3):
            # Negated, as the summary's keys are, each a float of its own so a
            # tuple comparison does not tie a NaN with itself by identity.
            keys = [
                (-rng.choice(figures), -rng.choice(figures), rng.choice("abc"))
                for _ in range(size)
            ]
            nan_cases.append(_make_case(f"nan size={size} trial={trial}", keys))

    gallop_cases: list[SortCase] = []
    rng = random.Random(7)
    for size in (100, 300, 1000, 3000):
        for trial in range(4):
            keys = []
            while len(keys) < size:
                run = sorted(rng.uniform(-5, 5) for _ in range(rng.randrange(1, 200)))
                if rng.random() < 0.3:
                    run.reverse()
                keys.extend(
                    (
                        -(math.nan if rng.random() < 0.02 else value),
                        -rng.choice([0.0, 1.0]),
                        rng.choice("ab"),
                    )
                    for value in run
                )
            keys = keys[:size]
            gallop_cases.append(_make_case(f"gallop size={size} trial={trial}", keys))

    return PythonSortCases(nan_cases=nan_cases, gallop_cases=gallop_cases)


if __name__ == "__main__":
    Path(sys.argv[1]).write_bytes(cases().SerializeToString())
