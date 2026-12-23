# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A loop break finds the wire that it cuts whole at `pex = "reduced"`."""

import pathlib
import sys
import unittest

from python.runfiles import runfiles

from ledare.circuit import circuit_pb2
from ledare.spec.dut import dut_pb2

# The net that the OTA's common-mode loop breaks at.
_NET = "cm"


def _block(path: str) -> dut_pb2.BlockUnderTest:
    found = runfiles.Create()
    assert found is not None
    location = found.Rlocation(path)
    assert location is not None
    return dut_pb2.BlockUnderTest.FromString(pathlib.Path(location).read_bytes())


def _cards(block: dut_pb2.BlockUnderTest) -> list[circuit_pb2.Cards.Card]:
    (extracted,) = block.dut.testbench.modules
    return list(extracted.cards.cards)


def _wire(block: dut_pb2.BlockUnderTest, net: str) -> list[str]:
    """The resistors of `net`'s extracted wire."""
    return sorted(
        f"{' '.join(sorted(card.resistor.nets))} {card.resistor.value}"
        for card in _cards(block)
        if card.WhichOneof("element") == "resistor"
        and all(end == net or end.startswith(net + ".") for end in card.resistor.nets)
    )


def _nodes(block: dut_pb2.BlockUnderTest) -> int:
    return len(
        {
            end
            for card in _cards(block)
            for end in (*card.device.nets, *card.resistor.nets, *card.capacitor.nets)
        }
    )


class LoopBreakTest(unittest.TestCase):
    full: dut_pb2.BlockUnderTest
    reduced: dut_pb2.BlockUnderTest

    def test_the_net_that_a_loop_breaks_at_keeps_its_wire(self) -> None:
        wire = _wire(self.full, _NET)
        self.assertGreater(len(wire), 1)
        self.assertEqual(_wire(self.reduced, _NET), wire)

    def test_the_other_wires_are_reduced(self) -> None:
        self.assertLess(_nodes(self.reduced), 0.9 * _nodes(self.full))


if __name__ == "__main__":
    # The full extraction, whose report records no `pex`, first.
    LoopBreakTest.full, LoopBreakTest.reduced = sorted(
        map(_block, sys.argv[1:]), key=lambda block: block.report.HasField("pex")
    )
    unittest.main(argv=sys.argv[:1])
