# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""That the kinds of simulation that a target may leave out are the same
twice: the keys that a BUILD file may give `unsimulated` (`UNSIMULATED` in
ledare/listing.bzl), and the words that the tables say them in
(`reading.UNSIMULATED`). The runner leaves out a spec's tests by the same
keys (`UNSIMULATED` in ledare/spec/runner/plan.rs).

Python can't load a .bzl file, so BUILD.bazel passes listing.bzl's keys,
each `--kind=<key>`.

Usage: unsimulated_kinds_test.py [--kind=<key> ...]
"""

from __future__ import annotations

import argparse
import sys
import unittest

from ledare.spec import reading

ARGS = argparse.Namespace()


class UnsimulatedKindsTest(unittest.TestCase):
    def test_the_lists_of_kinds_agree(self) -> None:
        self.assertTrue(ARGS.kind, "BUILD.bazel passes listing.bzl's kinds")
        self.assertEqual(sorted(reading.UNSIMULATED), sorted(ARGS.kind))


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--kind", action="append", default=[])
    ARGS, rest = parser.parse_known_args()
    unittest.main(argv=sys.argv[:1] + rest)
