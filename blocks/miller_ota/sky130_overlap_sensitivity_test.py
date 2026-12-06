# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""The sensitivity perturbation cannot silently become a verified extraction."""

from __future__ import annotations

import unittest

from blocks.miller_ota import sky130_overlap_sensitivity as tool
from ledare.circuit import cards_testing, circuit_pb2

_MIM = "XMIM n out sky130_fd_pr__cap_mim_m3_1 w=19.5 l=19.5"


def _parsed(*lines: str) -> circuit_pb2.Cards:
    """`lines`, an extracted netlist's cards on sky130A, typed."""
    return cards_testing.cards("\n".join(lines))


def _lines(cards: circuit_pb2.Cards) -> list[str]:
    """Each of `cards`, by its name, its nets and its cell or value."""
    found = []
    for card in cards.cards:
        element = card.WhichOneof("element")
        if element == "device":
            words = [card.name, *card.device.nets, card.device.cell]
            words += [f"{p.name}={p.value}" for p in card.device.parameters]
        else:
            ideal = getattr(card, element)
            words = [card.name, *ideal.nets, ideal.value]
        found.append(" ".join(words))
    return found


class OverlapSensitivityTest(unittest.TestCase):
    def test_only_plate_parasitics_are_removed(self) -> None:
        retained = [_MIM, "Cother n x 5f", "Csimilar north out 7f", "Rwire n n.r1 4"]
        removed = ["C1 n out 2.5f", "C2 out.r1 n.r2 1e-15", "C3 out n 0.003p"]
        source = _parsed(*retained, *removed)
        kept, lines, capacitance = tool.without_overlap(source)
        self.assertEqual(lines, removed)
        self.assertAlmostEqual(capacitance / 1e-15, 6.5)
        self.assertEqual(_lines(kept), retained)

    def test_rejects_missing_mim_or_overlap_and_unreadable_values(self) -> None:
        """Without a MIM or without a coupling of its plates, or with two
        MIMs, as the tool does; and a value that isn't a number, or of no
        capacitance."""
        for lines in (
            [_MIM],
            ["C1 n out 2f"],
            [_MIM, "C1 n out {unknown}"],
            [_MIM, "C1 n out -2f"],
            [_MIM, "C1 n out 1e999"],
            [_MIM, "C1 n out 0f"],
            [_MIM, _MIM.replace("XMIM", "XMIM2"), "C1 n out 2f"],
        ):
            with self.subTest(lines=lines), self.assertRaises(ValueError):
                tool.without_overlap(_parsed(*lines))

    def test_takes_as_many_mims_as_cc_has_units(self) -> None:
        """Two units in parallel, as sky130A's CC is, where two are
        expected; one where two are, refused."""
        two = [_MIM, _MIM.replace("XMIM", "XMIM2"), "C1 n out 2f"]
        _, lines, _ = tool.without_overlap(_parsed(*two), units=2)
        self.assertEqual(lines, ["C1 n out 2f"])
        with self.assertRaises(ValueError):
            tool.without_overlap(_parsed(_MIM, "C1 n out 2f"), units=2)


if __name__ == "__main__":
    unittest.main()
