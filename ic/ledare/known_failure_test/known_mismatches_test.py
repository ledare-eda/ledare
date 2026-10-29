"""Tests that `known_mismatches`' reasons reach the matching and symmetry
tests whole: its arguments are those that `known_mismatches_args` in
ledare.bzl makes for the mismatched block's entries in BUILD.bazel, which
Bazel expands and splits as it does those tests', and must parse to the
entries as written there."""

from __future__ import annotations

import sys
import unittest

from ic.ledare.layout import matching_reading

# As in BUILD.bazel: a reason with "$", "|" and "'", which Bazel's make
# variables, the entries' separator and the shell's quoting use.
EXPECTED = {
    "M2/M1": {
        "common centroid": "a test of known mismatches: the pair's halves side by side",
        "current direction": "the pair shares its source, between its halves",
        "dummies": "nothing beside the row's ends",
        "interdigitation": (
            "the same as common centroid, with $ and | and ' in its reason"
        ),
        "same coupling": (
            "side by side, the halves' drains couple unalike to the source they share"
        ),
        "same drops": "unchecked: a test block, whose spec refuses DC states",
    }
}

ARGS = sys.argv[1:]


class KnownMismatchesTest(unittest.TestCase):
    def test_reasons_whole(self) -> None:
        self.assertTrue(all(arg.startswith("--known=") for arg in ARGS), ARGS)
        entries = [arg.removeprefix("--known=") for arg in ARGS]
        self.assertEqual(matching_reading.known_mismatches(entries), EXPECTED)


if __name__ == "__main__":
    unittest.main(argv=sys.argv[:1])
