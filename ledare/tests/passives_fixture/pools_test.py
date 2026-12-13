# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""That the post-layout block under test of each of the passives fixture's
blocks keys its PDK resistors, capacitors and diodes to the cards of their
extraction on each PDK (`Annotated.pools`, ledare/spec/dut/places/places.rs's
`pools`): a device alone of its key with a card a unit, a diode whose card
prints its area to six digits too, the two diodes of `two_diodes`, in blocks
of their own on one net, one pool of two cards, and the parents' placed
blocks' pins carried from the extraction's typed result (`Annotated.pins`;
proposals/done/names_and_terminals.md, step 5)."""

import argparse
import sys
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.spec.dut import dut_pb2

_ARGS: argparse.Namespace


def _block(name: str) -> dut_pb2.BlockUnderTest:
    """The post-layout block under test of the fixture's block `name` on the
    test's PDK."""
    found = runfiles.Create()
    assert found is not None
    path = found.Rlocation(
        f"_main/ledare/tests/passives_fixture/{name}_{_ARGS.pdk}_postlayout_simulations/"
        "block_under_test.binpb"
    )
    assert path is not None, name
    return dut_pb2.BlockUnderTest.FromString(Path(path).read_bytes())


def _cards(block: dut_pb2.BlockUnderTest) -> dict[str, str]:
    """The cell of each device card of `block`'s module of cards, by name."""
    module = next(m for m in block.dut.testbench.modules if m.HasField("cards"))
    return {
        card.name: card.device.cell
        for card in module.cards.cards
        if card.WhichOneof("element") == "device"
    }


def _pools(block: dut_pb2.BlockUnderTest) -> list[tuple[list[str], int]]:
    """Each of `block`'s pools' devices and count of cards, each card one of
    its module's of a PDK passive's or diode's cell."""
    (annotated,) = block.dut.annotated
    cells = _cards(block)
    found: list[tuple[list[str], int]] = []
    for pool in annotated.pools:
        for card in pool.cards:
            assert card in cells, (card, sorted(cells))
        found.append((list(pool.devices), len(pool.cards)))
    return found


class PoolsTest(unittest.TestCase):
    def test_a_diode_alone_is_its_keys_one_device_and_card(self) -> None:
        self.assertEqual(_pools(_block("diode")), [(["D"], 1)])

    def test_a_diode_whose_card_rounds_its_area_is_its_keys_one_device_and_card(
        self,
    ) -> None:
        # 1.005 um square: its schematic's w·l is 1,010,025 nm², which its
        # card prints as 1.01002 um², and Magic's record of it gives exactly
        # (ledare/toolbox/extraction/readers.rs's `diode_junctions`).
        block = _block("rounded_diode")
        module = next(m for m in block.dut.testbench.modules if m.HasField("cards"))
        (diode,) = (
            card.device
            for card in module.cards.cards
            if card.WhichOneof("element") == "device"
        )
        (area,) = (p.value for p in diode.parameters if p.name.lower() == "area")
        self.assertTrue(area.startswith("1.01002"), area)
        self.assertFalse(area.startswith("1.010025"), area)
        self.assertEqual(_pools(block), [(["D"], 1)])

    def test_two_diodes_on_one_net_are_one_pool(self) -> None:
        self.assertEqual(_pools(_block("two_diodes")), [(["X1/D", "X2/D"], 2)])

    def test_a_resistor_and_a_capacitor_are_each_alone(self) -> None:
        self.assertEqual(_pools(_block("rc")), [(["C"], 1), (["R"], 1)])
        # The children's on other nets are of keys of their own.
        self.assertEqual(
            _pools(_block("two_rc")),
            [(["X1/C"], 1), (["X1/R"], 1), (["X2/C"], 1), (["X2/R"], 1)],
        )

    def test_a_parent_carries_its_placed_blocks_pins(self) -> None:
        (annotated,) = _block("two_rc").dut.annotated
        pins = sorted((pin.instance, pin.pin) for pin in annotated.pins)
        self.assertEqual(
            pins,
            sorted(
                (instance, pin)
                for instance in ("X1", "X2")
                for pin in ("a", "b", "vss")
            ),
        )
        for pin in annotated.pins:
            self.assertTrue(pin.points, (pin.instance, pin.pin))
            for point in pin.points:
                if point.unbound:
                    continue
                self.assertAlmostEqual(
                    sum(node.weight for node in point.nodes), 1.0, places=12
                )
        # A block that places none carries none.
        (alone,) = _block("rc").dut.annotated
        self.assertFalse(alone.pins)


def main() -> None:
    global _ARGS
    parser = argparse.ArgumentParser()
    parser.add_argument("--pdk", required=True)
    _ARGS, rest = parser.parse_known_args()
    unittest.main(argv=[sys.argv[0], *rest])


if __name__ == "__main__":
    main()
