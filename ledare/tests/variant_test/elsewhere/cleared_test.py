# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What a variant's merge clears of its block's parameters (`clear`), and
what a sweep's variant may set: built files of BUILD.bazel's targets.

`unfingered`, the merge of a variant of sized_wide that clears its fingers,
and the sweep `sized_cleared`'s variant, which does so too, have sized_wide's
width and the block's length, and no fingers, the default one, where
sized_wide sets two; the sweep `sized_any`'s variant has the length that no
variant outside the block's package but a sweep's may set."""

from __future__ import annotations

import unittest
from pathlib import Path

from ledare import units
from ledare.tests.variant_test.sized_pb2 import SizedParameters

_PACKAGE = Path("ledare/tests/variant_test/elsewhere")


def _parameters(name: str) -> SizedParameters:
    return SizedParameters.FromString((_PACKAGE / name).read_bytes())


class ClearedTest(unittest.TestCase):
    def test_cleared(self) -> None:
        for name in (
            "unfingered_gf180mcuD_parameters.binpb",
            "sized_cleared_unfingered_gf180mcuD_parameters.binpb",
        ):
            with self.subTest(name):
                found = _parameters(name)
                self.assertFalse(found.HasField("fingers"))
                self.assertEqual(found.fingers, 1)
                self.assertEqual(units.length_nm(found.w), 3000)
                self.assertEqual(units.length_nm(found.l), 500)

    def test_unexposed(self) -> None:
        found = _parameters("sized_any_long_gf180mcuD_parameters.binpb")
        self.assertEqual(units.length_nm(found.l), 1000)
        self.assertEqual(units.length_nm(found.w), 1000)


if __name__ == "__main__":
    unittest.main()
