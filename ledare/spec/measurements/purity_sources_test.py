# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A type's purity test checks its own modules and every application's
Python source that they depend on, and nothing of the framework's: so a
helper in a type's `deps` that reads the environment fails it."""

from __future__ import annotations

import sys
import unittest
from contextlib import redirect_stdout
from io import StringIO

from ledare.lint import purity


def _sources(prefix: str) -> list[str]:
    """The arguments that this test is given after `prefix=`: the sources
    of a type's purity test."""
    return [
        path
        for argument in sys.argv[1:]
        if argument.startswith(prefix)
        for path in argument[len(prefix) :].split(" ")
    ]


class PuritySourcesTest(unittest.TestCase):
    def test_a_helper_in_the_deps_is_checked(self) -> None:
        sources = _sources("--impure=")
        self.assertEqual(
            sorted(path.rsplit("/", 1)[-1] for path in sources),
            ["environment.py", "impure.py"],
        )
        printed = StringIO()
        with redirect_stdout(printed):
            found = purity.main(["--measurement", *sources])
        self.assertEqual(found, 1)
        self.assertRegex(
            printed.getvalue(),
            r"testdata/environment\.py:\d+: block code may not use \.environ",
        )
        self.assertNotIn("impure.py:", printed.getvalue())

    def test_a_helper_in_the_data_is_checked(self) -> None:
        """A helper that a dependency carries in its data, through a
        filegroup or directly, beneath another dependency, is in the
        runfiles, where a type can import it: it is checked."""
        sources = _sources("--impure_data=")
        self.assertEqual(
            sorted(path.rsplit("/", 1)[-1] for path in sources),
            [
                "carrier.py",
                "data_environment.py",
                "deep_environment.py",
                "impure_data.py",
            ],
        )
        printed = StringIO()
        with redirect_stdout(printed):
            found = purity.main(["--measurement", *sources])
        self.assertEqual(found, 1)
        for helper in ("data_environment", "deep_environment"):
            self.assertRegex(
                printed.getvalue(),
                rf"testdata/{helper}\.py:\d+: block code may not use \.environ",
            )
        self.assertNotIn("impure_data.py:", printed.getvalue())

    def test_the_frameworks_sources_are_not(self) -> None:
        """A library type depends on Ledare's framework alone: its own
        module is all that its purity test checks."""
        sources = _sources("--amplifier_offset=")
        self.assertEqual(
            [path.rsplit("/", 1)[-1] for path in sources], ["amplifier_offset.py"]
        )


if __name__ == "__main__":
    unittest.main(argv=sys.argv[:1])
