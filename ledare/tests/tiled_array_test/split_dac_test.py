# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Reads what the split DAC bit's build wrote (split_dac.stk.star): its
block's cell, its extraction, its symmetry readings and report and its
matching report. C7_0 and C7_2, in parallel from top to b7, and C6, nine units
each, stand where the rows deal them; every card of theirs has one point, in
one unit of its pool; the symmetry test compares each member's own drops and
the two bits' coupling, each of its 18 and 9 units, which a skewed replay
fails for the bit or the member that it skews; and the matching test measures
each property that the group asks for.

Usage: split_dac_test.py --cells=<rlocation> --extraction=<rlocation>
    --circuit=<rlocation> --readings=<rlocation> --report=<rlocation>
    --matching=<rlocation>
"""

from __future__ import annotations

import argparse
import sys
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.circuit import cards as cards_lib
from ledare.circuit import circuit_pb2, extraction_pb2
from ledare.layout import cell_pb2, names
from ledare.layout import extracted as extracted_lib
from ledare.pdk import testing as pdk_testing
from ledare.signoff.matching import matching_report_pb2
from ledare.signoff.symmetry import (
    group_comparisons,
    symmetry_program,
    symmetry_readings_pb2,
    symmetry_report_pb2,
)

# The capacitors, in the order in which the first row gives them its sets
# of places, and each place's set (split_dac.stk.star).
_NAMES = ["C6", "C7_0", "C7_2"]
_SETS = [0, 1, 2, 1, 2, 0, 2, 0, 1]

# Each bottom plate's net's members, the pools that the cards fall in.
_POOLS = {"b6": {"C6"}, "b7": {"C7_0", "C7_2"}}

_GROUP = "C6+C7_0+C7_2"


def _located(rlocation: str) -> Path:
    files = runfiles.Create()
    found = files.Rlocation(rlocation) if files is not None else None
    if found is None or not Path(found).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(found)


def _pattern(r: int) -> list[str]:
    """Row `r`'s places' capacitors, left to right."""
    return [_NAMES[(s + r) % 3] for s in _SETS]


def _holds(rect: cell_pb2.Rect, x: int, y: int) -> bool:
    """Whether `rect` holds the point, as it holds its own lower left corner."""
    return rect.x0 <= x < rect.x1 and rect.y0 <= y < rect.y1


class SplitDacTest(unittest.TestCase):
    paths: argparse.Namespace

    @classmethod
    def setUpClass(cls) -> None:
        cls.pdk = pdk_testing.load("gf180mcuD")
        cls.circuit = circuit_pb2.Package.FromString(
            _located(cls.paths.circuit).read_bytes()
        )
        cls.extraction = extraction_pb2.Extraction.FromString(
            _located(cls.paths.extraction).read_bytes()
        )
        library = cell_pb2.Library.FromString(_located(cls.paths.cells).read_bytes())
        top = next(c for c in library.cells if c.name == library.top)
        cls.units = list(top.geometry.passives)
        cls.readings = symmetry_readings_pb2.SymmetryReadings.FromString(
            _located(cls.paths.readings).read_bytes()
        )
        cls.report = symmetry_report_pb2.SymmetryReport.FromString(
            _located(cls.paths.report).read_bytes()
        )
        (cls.group,) = cls.report.groups

    def _rules(
        self, group: symmetry_report_pb2.GroupParasitics
    ) -> dict[str, symmetry_report_pb2.ParasiticRule]:
        return {rule.rule: rule for rule in group.rules}

    def test_every_unit_stands_where_its_row_deals_it(self) -> None:
        """The block's cell records each tile's units, flattened, three rows
        of nine, each capacitor once in every column and three times in
        every row."""
        rows: dict[int, list[cell_pb2.PassiveUnit]] = {}
        for unit in self.units:
            rows.setdefault(unit.rect.y0, []).append(unit)
        found = [
            [unit.device for unit in sorted(rows[y], key=lambda u: u.rect.x0)]
            for y in sorted(rows, reverse=True)
        ]
        self.assertEqual(found, [_pattern(r) for r in range(3)])

    def test_each_card_has_one_point_in_one_unit_of_its_pool(self) -> None:
        """Magic gives every card of the three capacitors one point, which
        one recorded unit holds, of the card's pool by its bottom plate's
        net, each unit one card's: every card's owner can be told."""
        flat = names.flat_nets(self.circuit)
        points: dict[str, list[tuple[int, int]]] = {}
        for point in self.extraction.passives:
            points.setdefault(point.device, []).append((point.x_nm, point.y_nm))
        cards = [
            card
            for card in self.extraction.cards
            if card.WhichOneof("element") == "device"
            and card.device.cell == "cap_mim_2f0_m4m5_noshield"
        ]
        self.assertEqual(len(cards), 27)
        taken: dict[int, str] = {}
        owners: dict[str, int] = {}
        for card in cards:
            (point,) = points[card.name]
            holding = [k for k, u in enumerate(self.units) if _holds(u.rect, *point)]
            self.assertEqual(len(holding), 1, (card.name, point))
            (k,) = holding
            bottom = names.net(card.device.nets[1], flat)
            self.assertIn(self.units[k].device, _POOLS[bottom], card.name)
            self.assertNotIn(k, taken, (card.name, taken.get(k)))
            taken[k] = card.name
            owners[self.units[k].device] = owners.get(self.units[k].device, 0) + 1
        self.assertEqual(owners, {"C6": 9, "C7_0": 9, "C7_2": 9})

    def test_the_symmetry_test_compares_each_member_and_both_bits(self) -> None:
        """With no listing: the drops of each of the three members, each of
        its own cards, three comparisons; and the coupling of C6's element
        against C7_0's and C7_2's together, of 9 and 18 units, the
        extracted capacitance between their bottom plates' nets and top
        over their units, none left to the pairs; of one unit's spread."""
        self.assertEqual((self.group.group, self.group.not_checked), (_GROUP, ""))
        rules = self._rules(self.group)
        drops, coupling = rules["wiring_drop_match"], rules["equal_coupling_per_unit"]
        self.assertEqual((drops.not_checked, drops.compared), ("", 3))
        self.assertEqual(list(drops.shortfalls), [])
        self.assertEqual(
            (coupling.not_checked, coupling.compared, coupling.covered), ("", 1, 0)
        )
        self.assertEqual(list(coupling.shortfalls), [])
        worst = coupling.worst
        self.assertEqual(
            (worst.net, worst.member, worst.other), ("top", "C6", "{C7_0+C7_2}")
        )
        self.assertEqual(
            (list(worst.member_devices), list(worst.other_devices)),
            (["C6"], ["C7_0", "C7_2"]),
        )
        flat = names.flat_nets(self.circuit)
        farads: dict[frozenset[str], float] = {}
        for card in extracted_lib.cards_of(self.extraction).cards:
            if card.HasField("capacitor"):
                pair = frozenset(names.net(node, flat) for node in card.capacitor.nets)
                farads[pair] = farads.get(pair, 0.0) + cards_lib.number(
                    card.capacitor.value
                )
        b6 = farads[frozenset({"b6", "top"})] / 1e-15 / 9
        b7 = farads[frozenset({"b7", "top"})] / 1e-15 / 18
        self.assertAlmostEqual(worst.value, b6, delta=1e-9 * b6)
        self.assertAlmostEqual(worst.other_value, b7, delta=1e-9 * b7)
        self.assertLessEqual(abs(worst.value - worst.other_value), worst.limit)
        self.assertEqual(len(self.readings.units), 1)

    def test_the_program_in_process_gives_the_actions_report(self) -> None:
        self.assertEqual(
            symmetry_program.report_of(
                self.pdk,
                self.circuit,
                _located(self.paths.readings),
                _located(self.paths.extraction),
                _located(self.paths.cells),
            ),
            self.report,
        )

    def _replayed(
        self, readings: symmetry_readings_pb2.SymmetryReadings
    ) -> symmetry_report_pb2.GroupParasitics:
        (group,) = symmetry_program.report_of(
            self.pdk,
            self.circuit,
            readings.SerializeToString(),
            _located(self.paths.extraction),
            _located(self.paths.cells),
        ).groups
        return group

    def test_a_skewed_bit_or_member_falls_short_of_its_own_comparisons(self) -> None:
        """Of the real owners, at the readings' own currents with 2 fF more
        between b7 and top, the coupling falls short for C7_0's and C7_2's
        element; and with C6 drawing 1 mA through its plates, its drops
        against each of C7_0's and C7_2's, never theirs against each
        other's, which the pool's equal shares keep alike."""
        coupled = symmetry_readings_pb2.SymmetryReadings()
        coupled.CopyFrom(self.readings)
        coupled.netlist.body.add().card.words.extend(["Cskew", "b7", "top", "2f"])
        rules = self._rules(self._replayed(coupled))
        (short,) = rules["equal_coupling_per_unit"].shortfalls
        self.assertEqual((short.member, short.other), ("C6", "{C7_0+C7_2}"))
        self.assertEqual(list(rules["wiring_drop_match"].shortfalls), [])

        drawn = symmetry_readings_pb2.SymmetryReadings()
        drawn.CopyFrom(self.readings)
        (c6,) = [t for t in drawn.currents if t.device == "C6"]
        by = dict(zip(c6.terminals, c6.values, strict=True))
        by["a"], by["b"] = 1e-3, -1e-3
        del c6.values[:]
        c6.values.extend(by[t] for t in c6.terminals)
        rules = self._rules(self._replayed(drawn))
        shortfalls = {
            (c.member, c.other) for c in rules["wiring_drop_match"].shortfalls
        }
        self.assertEqual(shortfalls, {("C6", "C7_0"), ("C6", "C7_2")})

    def _card_in(self, device: str) -> str:
        """The first MIM card whose point a unit of `device` holds, by the
        cell's record, found here, not by the report."""
        points = {p.device: (p.x_nm, p.y_nm) for p in self.extraction.passives}
        for card in self.extraction.cards:
            if card.name in points and any(
                u.device == device and _holds(u.rect, *points[card.name])
                for u in self.units
            ):
                return card.name
        raise AssertionError(f"no card in a unit of {device}")

    def _shares(
        self, readings: symmetry_readings_pb2.SymmetryReadings
    ) -> dict[str, float]:
        """Each member's share of its voltage that its wiring takes, of every
        comparison of the drops of `readings`."""
        (group,) = group_comparisons.groups_of(
            self.pdk,
            self.circuit,
            readings.SerializeToString(),
            _located(self.paths.extraction),
            _located(self.paths.cells),
        )
        (drops,) = [r for r in group.rules if r.rule == "wiring_drop_match"]
        shares: dict[str, float] = {}
        for c in drops.comparisons:
            shares[c.member], shares[c.other] = c.value, c.other_value
        return shares

    def test_a_skew_of_one_half_s_card_moves_that_half_s_drops(self) -> None:
        """With each capacitor drawing 1 mA through its plates, the wiring
        of the card that a C7_0 unit holds the point of, a thousand times
        its own, moves C7_0's share of its voltage, not C7_2's or C6's: the
        drops read each half of the bit by its own cards."""
        biased = symmetry_readings_pb2.SymmetryReadings()
        biased.CopyFrom(self.readings)
        for terminals in biased.currents:
            if terminals.device in _NAMES:
                by = dict(zip(terminals.terminals, terminals.values, strict=True))
                by["a"], by["b"] = 1e-3, -1e-3
                del terminals.values[:]
                terminals.values.extend(by[t] for t in terminals.terminals)
        skewed = symmetry_readings_pb2.SymmetryReadings()
        skewed.CopyFrom(biased)
        flat = names.flat_nets(self.circuit)
        located = self._card_in("C7_0")
        cards = [
            i.card for i in skewed.netlist.body if i.HasField("card") and i.card.words
        ]
        (card,) = [c for c in cards if c.words[0] == located]
        (bottom,) = [n for n in card.words[1:3] if names.net(n, flat) == "b7"]
        touched = 0
        for words in (c.words for c in cards):
            if words[0][:1] == "R" and bottom in words[1:3]:
                words[3] = f"{cards_lib.number(words[3]) * 1000}"
                touched += 1
        self.assertGreater(touched, 0)
        before, after = self._shares(biased), self._shares(skewed)
        moved = {name: abs(after[name] - before[name]) for name in _NAMES}
        self.assertGreater(moved["C7_0"], 100 * max(moved["C7_2"], moved["C6"]), moved)

    def test_missing_evidence_hides_no_contradiction(self) -> None:
        """A card without a point leaves the drops unchecked only where
        nothing else contradicts: C7_2 drawing eight units of its nine,
        the card of the one left out without a point too, is refused; and
        so is C6 with eight cards of nine beside a C7_2 card without a
        point."""
        library = cell_pb2.Library.FromString(_located(self.paths.cells).read_bytes())
        top = next(c for c in library.cells if c.name == library.top)
        points = {p.device: (p.x_nm, p.y_nm) for p in self.extraction.passives}
        lost = self._card_in("C7_2")
        (k,) = [
            k
            for k, u in enumerate(top.geometry.passives)
            if _holds(u.rect, *points[lost])
        ]
        del top.geometry.passives[k]
        pointless = extraction_pb2.Extraction()
        pointless.CopyFrom(self.extraction)
        kept = [p for p in pointless.passives if p.device != lost]
        del pointless.passives[:]
        pointless.passives.extend(kept)
        with self.assertRaisesRegex(
            Exception, "C7_2's drawn units are 8, of its multiplier 9"
        ):
            symmetry_program.report_of(
                self.pdk,
                self.circuit,
                _located(self.paths.readings),
                pointless.SerializeToString(),
                library.SerializeToString(),
            )
        short = symmetry_readings_pb2.SymmetryReadings()
        short.CopyFrom(self.readings)
        c6 = self._card_in("C6")
        kept_items = [
            i
            for i in short.netlist.body
            if not (i.HasField("card") and i.card.words[:1] == [c6])
        ]
        del short.netlist.body[:]
        short.netlist.body.extend(kept_items)
        with self.assertRaisesRegex(
            Exception, "C6's cards in the extracted netlist are 8, of its multiplier 9"
        ):
            symmetry_program.report_of(
                self.pdk,
                self.circuit,
                short.SerializeToString(),
                pointless.SerializeToString(),
                _located(self.paths.cells),
            )

    def test_the_matching_test_measures_each_property(self) -> None:
        """The matching test reads each plate's owner from the cell's record
        and measures every rule of the precise group: the units, their
        centroids and second moments alike; and the dummies and the
        compactness that the block lists."""
        report = matching_report_pb2.MatchingReport.FromString(
            _located(self.paths.matching).read_bytes()
        )
        self.assertEqual(report.error, "")
        (group,) = report.groups
        self.assertEqual((group.name, group.unchecked), (_GROUP, ""))
        rules = {rule.rule: rule for rule in group.rules}
        for rule in rules.values():
            self.assertNotEqual(rule.detail, "", rule.rule)
        self.assertEqual(
            (rules["unit_devices"].passed, rules["unit_devices"].detail),
            (True, "every plate 10 x 10 um"),
        )
        for passed in ("common_centroid", "equal_second_moments", "interdigitation"):
            self.assertTrue(rules[passed].passed, rules[passed].detail)
        short = sorted(rule.rule for rule in rules.values() if not rule.passed)
        self.assertEqual(short, ["compact_placement", "end_dummies"])


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    for name in ("cells", "extraction", "circuit", "readings", "report", "matching"):
        parser.add_argument(f"--{name}", required=True)
    SplitDacTest.paths, rest = parser.parse_known_args()
    unittest.main(argv=[sys.argv[0], *rest])
