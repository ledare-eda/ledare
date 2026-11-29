# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Writes matching_rules.py's `three_digits`, run by CPython, over special
floats, every magnitude's rounding boundaries, and the 3,000 seeded random
samples (`random.Random(3)`) that matching_reading_test.py drew until
16i-15j, as a `ThreeDigitsCases` protobuf for
`matching_reading_rust_test`, which holds the crate's copy to it. Holds no
judging code."""

from __future__ import annotations

import math
import random
import struct
import sys
from pathlib import Path

from ledare.signoff.matching import matching_rules
from ledare.signoff.matching.three_digits_cases_pb2 import (
    ThreeDigitsCase,
    ThreeDigitsCases,
)


def _bits(value: float) -> int:
    return struct.unpack("<Q", struct.pack("<d", value))[0]


def cases() -> ThreeDigitsCases:
    """Every value that matching_reading_test.py's
    `test_a_figure_to_three_digits` checked, paired with CPython's output."""
    values: list[float] = [
        0.0,
        -0.0,
        math.nan,
        math.inf,
        -math.inf,
        5e-324,
        -5e-324,
        sys.float_info.max,
        -sys.float_info.max,
        sys.float_info.min,
    ]
    for place in range(-320, 309):
        for digits in ("1.005", "1.235", "1.245", "9.995", "9.9995", "4.6412", "1"):
            try:
                exact = float(f"{digits}e{place}")
            except OverflowError:
                continue
            if not math.isfinite(exact):
                continue
            for value in (exact, -exact):
                values.extend(
                    (
                        value,
                        math.nextafter(value, math.inf),
                        math.nextafter(value, -math.inf),
                    )
                )
    rng = random.Random(3)
    values.extend(
        rng.uniform(-1, 1) * 10.0 ** rng.randrange(-300, 300) for _ in range(3000)
    )
    return ThreeDigitsCases(
        cases=[
            ThreeDigitsCase(
                value_bits=_bits(value), expected=matching_rules.three_digits(value)
            )
            for value in values
        ]
    )


if __name__ == "__main__":
    Path(sys.argv[1]).write_bytes(cases().SerializeToString())
