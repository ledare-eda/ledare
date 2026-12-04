# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Regression check that a block's schematic circuit action and its layout
action write byte-identical circuit Packages on every PDK, for both a leaf
(`stage`) and a hierarchical parent (`chain`), and match the generated
`chain` module."""

from __future__ import annotations

import unittest

from ledare import block as block_lib
from ledare.pdk import testing as pdk_testing
from ledare.tests.chain_fixture import testing

chain = block_lib.load("//ledare/tests/chain_fixture:chain").generator


class ChainFixtureCircuitsTest(unittest.TestCase):
    def test_layout_circuit_matches_schematic_circuit(self) -> None:
        """The layout action writes the exact bytes of the schematic circuit
        action for both a leaf (`stage`) and a parent (`chain`)."""
        for pdk in testing.PDKS:
            for block in ("stage", "chain"):
                with self.subTest(pdk=pdk, block=block):
                    built = testing.built(block, pdk)
                    self.assertEqual(
                        built.circuit.read_bytes(),
                        built.schematic_circuit.read_bytes(),
                    )

    def test_chain_generator_matches_schematic_circuit(self) -> None:
        """The generated `chain` module produces the same bytes as the
        schematic circuit action, containing the chain and its two stages."""
        for pdk in testing.PDKS:
            with self.subTest(pdk=pdk):
                block = chain(testing.parameters(pdk), pdk_testing.load(pdk))
                self.assertEqual(
                    block.package.SerializeToString(deterministic=True),
                    testing.built("chain", pdk).schematic_circuit.read_bytes(),
                )
                self.assertEqual(3, len(block.package.modules))


if __name__ == "__main__":
    unittest.main()
