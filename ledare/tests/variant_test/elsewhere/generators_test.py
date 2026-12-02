# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A variant in another package than its block's has its block's generator,
one object, as its description gives it (ledare/block.py;
docs/proposals/done/symbolic_block_macros.md, "The block's description")."""

from __future__ import annotations

import unittest

from ledare import block


class GeneratorsTest(unittest.TestCase):
    def test_a_variant_elsewhere_has_its_blocks_generator(self) -> None:
        self.assertIs(
            block.load("//ledare/tests/variant_test:sized").generator,
            block.load("//ledare/tests/variant_test/elsewhere:sized_wide").generator,
        )


if __name__ == "__main__":
    unittest.main()
