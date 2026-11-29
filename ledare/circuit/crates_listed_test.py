# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Every crate, binary and test in Rust that ledare/circuit's packages
declare is guarded by their crates_test (//ledare/circuit:crates_test),
which takes them from `existing_rules`, the rules above it: so each is
declared above the guard's call, and the call is in the file. A query of
targets can't tell where in its file a rule is declared, so the test reads
each BUILD file.

Usage: crates_listed_test.py <BUILD rlocation> ...
"""

from __future__ import annotations

import ast
import sys
import unittest
from pathlib import Path

from python.runfiles import runfiles

# The rules and macros that declare a crate, a binary or a test in Rust.
RUST = ("rust_library", "rust_binary", "rust_test", "buffa_rust_library")


def unguarded(text: str) -> list[str]:
    """The Rust rules of the BUILD file `text` declared below its guard's
    call, which takes `circuit_crates()`, by their names and lines; every
    one where there is no guard."""
    calls = [
        node
        for node in ast.walk(ast.parse(text))
        if isinstance(node, ast.Call) and isinstance(node.func, ast.Name)
    ]
    guards = [
        call.lineno
        for call in calls
        if any(
            isinstance(word.value, ast.Call)
            and isinstance(word.value.func, ast.Name)
            and word.value.func.id == "circuit_crates"
            for word in call.keywords
        )
    ]
    last = max(guards, default=0)
    found = []
    for call in calls:
        if (
            isinstance(call.func, ast.Name)
            and call.func.id in RUST
            and call.lineno > last
        ):
            name = next(
                (
                    word.value.value
                    for word in call.keywords
                    if word.arg == "name" and isinstance(word.value, ast.Constant)
                ),
                "?",
            )
            found.append(f"{name} (line {call.lineno})")
    return found


class ListedTest(unittest.TestCase):
    def test_every_crate_is_above_the_guard(self) -> None:
        files = runfiles.Create()
        assert files is not None
        for rlocation in sys.argv[1:]:
            with self.subTest(build=rlocation):
                found = files.Rlocation(rlocation)
                assert found is not None
                self.assertEqual(unguarded(Path(found).read_text()), [])

    def test_a_crate_below_the_guard_is_found(self) -> None:
        text = (
            'rust_library(name = "a")\n'
            "no_target_test(programs = circuit_crates())\n"
            'rust_library(name = "late")\n'
        )
        self.assertEqual(unguarded(text), ["late (line 3)"])
        self.assertEqual(unguarded('rust_test(name = "t")\n'), ["t (line 1)"])


if __name__ == "__main__":
    unittest.main(argv=sys.argv[:1])
