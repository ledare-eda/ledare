"""That the keys of `CHECKS` (ic/ledare/listing.bzl) that DRC's action runs
are the hazards that the descriptors answer by a deck: each hazard that a
deck answers on every PDK, as the DRC test lists its rules under the
hazard's key, which a BUILD file must be able to list, and no other.

Starlark can't read a descriptor, so BUILD.bazel passes the keys of
`CHECKS` that are a deck's but `drc` (`deck`), each `--deck=<key>`, and
this test reads each PDK's answers, its descriptor's and its sign-off
file's (`signoff.load`).

Usage: deck_checks_test.py <pdk> ... [--deck=<key> ...]
"""

from __future__ import annotations

import argparse
import sys
import unittest

from ic.ledare.layout.signoff import catalogue
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.pdk import signoff as signoff_lib

ARGS = argparse.Namespace()


class DeckChecksTest(unittest.TestCase):
    def test_the_deck_keys_are_the_hazards_that_decks_answer(self) -> None:
        for name in ARGS.pdks:
            with self.subTest(pdk=name):
                answers = signoff_lib.load(pdk_lib.load(name))
                hazards = {hazard for hazard, _ in catalogue.hazards(answers)}
                self.assertLessEqual(set(ARGS.deck), hazards)
                self.assertEqual(
                    sorted(catalogue.decked(answers)),
                    sorted(ARGS.deck),
                    f"the hazards that {name} answers by a deck, and the keys of "
                    "CHECKS marked `deck` but drc: a key marked so is one that "
                    "every PDK answers by a deck, and a hazard that a deck "
                    "answers has its key",
                )


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("pdks", nargs="+")
    parser.add_argument("--deck", action="append", default=[])
    ARGS, rest = parser.parse_known_args()
    unittest.main(argv=sys.argv[:1] + rest)
