"""Tests that what a target lists reaches a test that runs a check in its
own process whole: its arguments are those that `listing_args` in
ledare.bzl makes for the mismatched block's entries and opt-outs in
BUILD.bazel, for the symmetry test's checks, which Bazel expands and splits
as it does such a test's, and must parse to them as written there."""

from __future__ import annotations

import sys
import unittest

from ic.ledare.layout import reading

# As in BUILD.bazel: reasons with "$", "|" and "'", which Bazel's make
# variables, the entries' separator and the shell's quoting use.
EXPECTED = reading.SymmetryListing(
    rules={
        ("M1/M2", "same coupling"): (
            "side by side, the halves' drains couple unalike to the source they share"
        )
    },
    no_drops=(
        "a test block, whose spec refuses DC states, with $ and | and ' in its "
        "reason too"
    ),
)

ARGS = sys.argv[1:]


class ListingArgsTest(unittest.TestCase):
    def test_reasons_whole(self) -> None:
        """The opt-out first, then the entries, of the test's checks alone:
        not the matching test's entries, nor the electromigration test's
        opt-out."""
        self.assertEqual(
            [arg.partition("|")[0] for arg in ARGS],
            ["--unchecked=drops", "--known=symmetry"],
        )
        known = [
            arg.removeprefix("--known=") for arg in ARGS if arg.startswith("--known=")
        ]
        unchecked = [
            arg.removeprefix("--unchecked=")
            for arg in ARGS
            if arg.startswith("--unchecked=")
        ]
        self.assertEqual(reading.symmetry_listing(known, unchecked), EXPECTED)


if __name__ == "__main__":
    unittest.main(argv=sys.argv[:1])
