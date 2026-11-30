# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The crate `guidelines`'s lower case of a str, by which it reads a DMF.5
output's cut layer, as `str.lower` gives it, of every code point, by the
interpreter's Unicode: where Rust's newer Unicode lower-cases a letter that
Python's leaves, the crate leaves it too; and its tables of Python's Unicode
by which it lowers a capital sigma (python_casing.rs), as the interpreter
reads them. The crate gives both through a test's program of its own,
python_lower_probe.rs, as no binding of the crate's stands (guidelines_test.py
held them through one until proposals/done/layout_in_rust.md's step 16i-15i)."""

from __future__ import annotations

import subprocess
import unittest
from collections.abc import Iterable, Sequence

from python.runfiles import runfiles

from ledare.runfiles import own_path

_SIGMA = 0x3A3


def _scalars() -> Iterable[int]:
    """Every Unicode scalar value (excluding surrogates)."""
    yield from range(0xD800)
    yield from range(0xE000, 0x110000)


def _run_probe(
    arguments: Sequence[str], stdin: str = ""
) -> subprocess.CompletedProcess[str]:
    files = runfiles.Create()
    assert files is not None
    probe = files.Rlocation(own_path("ledare/signoff/guidelines/python_lower_probe"))
    assert probe is not None
    return subprocess.run(
        [probe, *arguments],
        input=stdin,
        capture_output=True,
        check=False,
        text=True,
    )


def _probe(arguments: Sequence[str], stdin: str = "") -> str:
    done = _run_probe(arguments, stdin)
    done.check_returncode()
    return done.stdout


def _lowered(texts: Iterable[str]) -> list[str]:
    """The crate's lower case of each of `texts`."""
    lines = "".join(" ".join(f"{ord(c):x}" for c in text) + "\n" for text in texts)
    return [
        "".join(chr(int(word, 16)) for word in line.split())
        for line in _probe([], lines).splitlines()
    ]


def _differ(texts: list[str]) -> list[str]:
    """Those of `texts` that the crate lowers otherwise than `str.lower`."""
    lowered = _lowered(texts)
    assert len(lowered) == len(texts)
    return [text for text, crate in zip(texts, lowered) if crate != text.lower()]


class LowerTest(unittest.TestCase):
    def test_every_code_point(self) -> None:
        texts = [chr(point) + "X" for point in _scalars()]
        self.assertEqual([hex(ord(t[0])) for t in _differ(texts)], [])

    def test_a_final_sigma_by_its_context(self) -> None:
        texts = ["ΣΑΣ", "Σ", "ΑΣ ΑΣ", "ΑΣ.", "Α\u2603Σ", "ꟋΣ", "ΑΣ́"]
        self.assertEqual(_differ(texts), [])

    def test_a_final_sigma_beside_every_code_point(self) -> None:
        """A capital sigma lowered as Python lowers it beside every scalar
        value, before it and after it, alone and past a letter: final where
        a cased character is before it and none after it, past the
        case-ignorable ones, by Python 3.12's Unicode."""
        texts = [
            text
            for point in _scalars()
            for text in (
                f"A{chr(point)}Σ",
                f"{chr(point)}Σ",
                f"AΣ{chr(point)}",
                f"AΣ{chr(point)}A",
            )
        ]
        self.assertEqual([ascii(t) for t in _differ(texts)[:10]], [])

    def test_the_crate_s_casing_is_python_s(self) -> None:
        """The crate's case-ignorable characters, and the cased ones that
        aren't, are those that Python's lower case of a sigma reads so."""
        ignorable: set[int] = set()
        cased: set[int] = set()
        for line in _probe(["casing"]).splitlines():
            name, first, last = line.split()
            into = ignorable if name == "ignorable" else cased
            into.update(range(int(first, 16), int(last, 16) + 1))
        found_ignorable: set[int] = set()
        found_cased = {_SIGMA}
        for point in _scalars():
            if point == _SIGMA:
                continue
            past = f"A{chr(point)}Σ".lower().endswith("ς")
            alone = f"{chr(point)}Σ".lower().endswith("ς")
            if past and not alone:
                found_ignorable.add(point)
            elif alone:
                found_cased.add(point)
        self.assertEqual(ignorable ^ found_ignorable, set())
        self.assertEqual(cased ^ found_cased, set())

    def test_refuses_invalid_input(self) -> None:
        """Surrogate or non-hex code points exit nonzero with a diagnostic
        rather than panicking."""
        for stdin, expected in (
            ("0041 d800 03a3\n", "0xd800"),
            ("110000\n", "0x110000"),
            ("zzzz\n", "invalid code point"),
            ("aé\n", "invalid code point"),
        ):
            done = _run_probe([], stdin)
            self.assertEqual(done.returncode, 1, (stdin, done.stderr))
            self.assertIn(expected, done.stderr, stdin)
            self.assertNotIn("panicked", done.stderr, stdin)


if __name__ == "__main__":
    unittest.main()
