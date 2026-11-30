# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The crate `pool_reading`'s `first_upper`, held to the interpreter's
`str.upper` over every non-surrogate Unicode code point, independently of
Rust's Unicode tables: where Rust's newer Unicode upper-cases a character
that Python's leaves unchanged, the crate leaves it too. The crate is driven
through a test-only binary of its own (`pool_first_upper_probe.rs`), as no
binding of the crate's stands since 16i-15j."""

from __future__ import annotations

import subprocess
import unittest
from collections.abc import Iterable

from python.runfiles import runfiles

from ledare.runfiles import own_path


def _probe(stdin: str) -> str:
    files = runfiles.Create()
    assert files is not None
    probe = files.Rlocation(own_path("ledare/signoff/pool_first_upper_probe"))
    assert probe is not None
    return subprocess.run(
        [probe],
        input=stdin,
        capture_output=True,
        check=True,
        text=True,
    ).stdout


def _first_upper(texts: Iterable[str]) -> list[str]:
    """The crate's `first_upper` of each of `texts`."""
    lines = "".join(" ".join(f"{ord(c):x}" for c in text) + "\n" for text in texts)
    return [
        "".join(chr(int(word, 16)) for word in line.split())
        for line in _probe(lines).splitlines()
    ]


class FirstUpperTest(unittest.TestCase):
    def test_every_code_point(self) -> None:
        points = [point for point in range(0x110000) if not 0xD800 <= point <= 0xDFFF]
        texts = [chr(point) + "x" for point in points]
        results = _first_upper(texts)
        self.assertEqual(len(results), len(points))
        differ = [
            hex(point)
            for point, found in zip(points, results, strict=True)
            if found != chr(point).upper() + "x"
        ]
        self.assertEqual(differ, [])

    def test_edge_cases(self) -> None:
        cases = ["", "ƛ estimate", "ßharp"]
        self.assertEqual(
            _first_upper(cases),
            [text[:1].upper() + text[1:] for text in cases],
        )


if __name__ == "__main__":
    unittest.main()
