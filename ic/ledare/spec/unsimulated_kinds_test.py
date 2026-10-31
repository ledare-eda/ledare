"""That the kinds of simulation that a target may leave out are the same
three times: the keys that a BUILD file may give `unsimulated`
(`UNSIMULATED` in ic/ledare/listing.bzl), the benches that the runner
leaves out by them (`runner.UNSIMULATED`), and the words that the tables
say them in (`reading.UNSIMULATED`).

Python can't load a .bzl file, so BUILD.bazel passes listing.bzl's keys,
each `--kind=<key>`.

Usage: unsimulated_kinds_test.py [--kind=<key> ...]
"""

from __future__ import annotations

import argparse
import sys
import unittest

from ic.ledare.spec import reading, runner

ARGS = argparse.Namespace()


class UnsimulatedKindsTest(unittest.TestCase):
    def test_the_three_lists_of_kinds_agree(self) -> None:
        self.assertTrue(ARGS.kind, "BUILD.bazel passes listing.bzl's kinds")
        self.assertEqual(sorted(runner.UNSIMULATED), sorted(ARGS.kind))
        self.assertEqual(sorted(reading.UNSIMULATED), sorted(ARGS.kind))


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--kind", action="append", default=[])
    ARGS, rest = parser.parse_known_args()
    unittest.main(argv=sys.argv[:1] + rest)
