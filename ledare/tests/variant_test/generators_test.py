# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The generators of this package's blocks of sized.schi.star and of their
variants, as their descriptions give them (ledare/block.py): `sized` and
`sized_unpinned`, two blocks of one package on one script, share one, as the
OTA and the low-offset OTA share theirs, and so do their variants, each its
block's, `sized_long` and `sized_unpinned_variant`
(docs/proposals/done/symbolic_block_macros.md, "The block's description")."""

from __future__ import annotations

import unittest

from ledare import block
from ledare.tests.variant_test.sized_pb2 import SizedParameters

_PACKAGE = "//ledare/tests/variant_test"


class GeneratorsTest(unittest.TestCase):
    def test_two_blocks_of_one_script_share_a_generator(self) -> None:
        sized = block.load(f"{_PACKAGE}:sized").generator
        self.assertIs(sized, block.load(f"{_PACKAGE}:sized_unpinned").generator)
        self.assertEqual("ledare/tests/variant_test/sized.schi.star", sized.script)
        self.assertIs(SizedParameters, sized.parameters_type)

    def test_a_variant_has_its_blocks_generator(self) -> None:
        for variant, of in (
            ("sized_long", "sized"),
            ("sized_unpinned_variant", "sized_unpinned"),
        ):
            with self.subTest(variant=variant):
                self.assertIs(
                    block.load(f"{_PACKAGE}:{of}").generator,
                    block.load(f"{_PACKAGE}:{variant}").generator,
                )

    def test_each_reads_its_own_parameters(self) -> None:
        """A shared generator is no shared description: each target's
        parameters are its own."""
        widths = {
            name: block.load(f"{_PACKAGE}:{name}")
            .parameters("gf180mcuD", SizedParameters)
            .SerializeToString(deterministic=True)
            for name in ("sized", "sized_long")
        }
        self.assertNotEqual(widths["sized"], widths["sized_long"])


if __name__ == "__main__":
    unittest.main()
