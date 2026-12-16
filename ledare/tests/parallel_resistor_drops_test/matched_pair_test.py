# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The symmetry report of the matched pair, two poly_high strips of one size
in parallel in one group, replayed on both PDKs: Magic gives each card one
point, in its own strip; the drops compare each half's own card, each half's
share that of the card that its strip locates, by a solve of the wiring of
this test's own, also where one half's wiring is skewed, which then falls
short for it; and they are unchecked without the layout's cells.

    matched_pair_test <pdk>|<circuit>|<extraction>|<readings>|<report>|<cells> ...
"""

from __future__ import annotations

import sys
import unittest
from pathlib import Path

import numpy as np
from python.runfiles import runfiles

from ledare.circuit import cards as cards_lib
from ledare.circuit import circuit_pb2, extraction_pb2
from ledare.layout import cell_pb2, names
from ledare.pdk import testing as pdk_testing
from ledare.signoff.symmetry import (
    symmetry_program,
    symmetry_readings_pb2,
    symmetry_report_pb2,
)

_PDKS = ("gf180mcuD", "sky130A")


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def _solved(
    resistors: list[tuple[str, str, float]], reference: str, injected: dict[str, float]
) -> dict[str, float]:
    """Each node's potential of the network `resistors`, `reference` at 0 V,
    with `injected` amperes flowing into the nodes that it names."""
    nodes = sorted({n for a, b, _ in resistors for n in (a, b)} | set(injected))
    unknown = [n for n in nodes if n != reference]
    at = {n: k for k, n in enumerate(unknown)}
    laplacian = np.zeros((len(unknown), len(unknown)))
    rhs = np.zeros(len(unknown))
    for a, b, ohms in resistors:
        for n in (a, b):
            if n in at:
                laplacian[at[n], at[n]] += 1.0 / ohms
        if a in at and b in at:
            laplacian[at[a], at[b]] -= 1.0 / ohms
            laplacian[at[b], at[a]] -= 1.0 / ohms
    for n, amperes in injected.items():
        if n in at:
            rhs[at[n]] += amperes
    solution = np.linalg.solve(laplacian, rhs)
    return {reference: 0.0} | {n: float(solution[k]) for n, k in at.items()}


def _shares(
    readings: symmetry_readings_pb2.SymmetryReadings,
    flat: frozenset[str],
    card_of: dict[str, str],
) -> dict[str, float]:
    """Each half's share of its voltage that its card's wiring takes, of
    `readings`' netlist and operating point, its card `card_of` its own:
    each card of the pool drawing an equal share of the halves' currents at
    its end, on each of `a` and `b`, potentials from the net's pin."""
    words = [i.card.words for i in readings.netlist.body if i.HasField("card")]
    by_name = {w[0]: w for w in words if w}
    currents = {
        t.device: dict(zip(t.terminals, t.values, strict=True))
        for t in readings.currents
    }
    voltages = {
        t.device: dict(zip(t.terminals, t.values, strict=True))
        for t in readings.voltages
    }
    node = {
        (half, names.net(n, flat)): n
        for half, card in card_of.items()
        for n in by_name[card][1:3]
    }
    potential: dict[str, float] = {}
    for end in ("a", "b"):
        resistors = [
            (w[1], w[2], cards_lib.number(w[3]))
            for w in words
            if w and w[0][:1] == "R" and names.net(w[1], flat) == end
        ]
        share = sum(currents[half][end] for half in card_of) / len(card_of)
        injected: dict[str, float] = {}
        for half in card_of:
            injected[node[half, end]] = injected.get(node[half, end], 0.0) - share
        potential |= _solved(resistors, end, injected)
    return {
        half: (potential[node[half, "a"]] - potential[node[half, "b"]])
        / (voltages[half]["a"] - voltages[half]["b"])
        for half in card_of
    }


class MatchedPairTest(unittest.TestCase):
    def test_each_half_s_drops_are_of_its_own_card(self) -> None:
        seen: list[str] = []
        for argument in sys.argv[1:]:
            (
                pdk_name,
                circuit_loc,
                extraction_loc,
                readings_loc,
                report_loc,
                cells_loc,
            ) = argument.split("|")
            seen.append(pdk_name)
            with self.subTest(pdk=pdk_name):
                self._check(
                    pdk_name,
                    _runfile(circuit_loc),
                    _runfile(extraction_loc),
                    _runfile(readings_loc),
                    _runfile(report_loc),
                    _runfile(cells_loc),
                )
        self.assertEqual(sorted(seen), sorted(_PDKS))

    def _check(
        self,
        pdk_name: str,
        circuit_path: Path,
        extraction_path: Path,
        readings_path: Path,
        report_path: Path,
        cells_path: Path,
    ) -> None:
        pdk = pdk_testing.load(pdk_name)
        circuit = circuit_pb2.Package.FromString(circuit_path.read_bytes())
        extraction = extraction_pb2.Extraction.FromString(extraction_path.read_bytes())
        library = cell_pb2.Library.FromString(cells_path.read_bytes())
        top = next(c for c in library.cells if c.name == library.top)
        readings = symmetry_readings_pb2.SymmetryReadings.FromString(
            readings_path.read_bytes()
        )
        report = symmetry_report_pb2.SymmetryReport.FromString(report_path.read_bytes())

        # Each strip's card has one point, which its own strip alone holds.
        strips = list(top.geometry.passives)
        self.assertEqual(sorted(u.device for u in strips), ["R1", "R2"])
        cell = next(
            r.cell for r in pdk.descriptor.resistor_classes if r.name == "poly_high"
        )
        cards = [
            c
            for c in extraction.cards
            if c.WhichOneof("element") == "device" and c.device.cell == cell
        ]
        self.assertEqual(len(cards), 2)
        points: dict[str, list[tuple[int, int]]] = {}
        for p in extraction.passives:
            points.setdefault(p.device, []).append((p.x_nm, p.y_nm))
        owner: dict[str, str] = {}
        for card in cards:
            ((x, y),) = points[card.name]
            (strip,) = [
                u
                for u in strips
                if u.rect.x0 <= x < u.rect.x1 and u.rect.y0 <= y < u.rect.y1
            ]
            owner[strip.device] = card.name
        self.assertEqual(sorted(owner), ["R1", "R2"])

        # The drops compare the halves, each of its own card.
        flat = names.flat_nets(circuit)
        (group,) = report.groups
        self.assertEqual((group.group, group.not_checked), ("R1+R2", ""))
        (drops,) = group.rules
        self.assertEqual(
            (drops.rule, drops.not_checked, drops.compared),
            ("wiring_drop_match", "", 1),
        )
        self.assertEqual(list(drops.shortfalls), [])
        self._held(drops.worst, _shares(readings, flat, owner))
        self.assertEqual(
            symmetry_program.report_of(
                pdk, circuit, readings_path, extraction_path, cells_path
            ),
            report,
        )

        # Without the cells, nothing tells the cards apart.
        (alone,) = symmetry_program.report_of(
            pdk, circuit, readings_path, extraction_path
        ).groups
        self.assertEqual(
            alone.rules[0].not_checked,
            "the cards of R1 and R2, in parallel on the same nets, can't be told apart, as "
            "the layout's cells, whose units hold the cards' points, aren't given",
        )

        # R1's card's wiring a thousand times its own: R1's drops fall short
        # against R2's, each half's share its own card's.
        skewed = symmetry_readings_pb2.SymmetryReadings()
        skewed.CopyFrom(readings)
        card_items = [
            i for i in skewed.netlist.body if i.HasField("card") and i.card.words
        ]
        (r1,) = [i.card for i in card_items if i.card.words[0] == owner["R1"]]
        own = {node for node in r1.words[1:3] if names.net(node, flat) in ("a", "b")}
        touched = 0
        for item in card_items:
            words = item.card.words
            if words[0][:1].upper() == "R" and own & set(words[1:3]):
                words[3] = f"{float(words[3]) * 1000}"
                touched += 1
        self.assertGreater(touched, 0)
        (found,) = symmetry_program.report_of(
            pdk, circuit, skewed.SerializeToString(), extraction_path, cells_path
        ).groups
        (short,) = found.rules[0].shortfalls
        self.assertEqual((short.member, short.other), ("R1", "R2"))
        self._held(short, _shares(skewed, flat, owner))

    def _held(
        self, comparison: symmetry_report_pb2.MemberComparison, shares: dict[str, float]
    ) -> None:
        """`comparison`'s values are its sides' shares, `shares`, by owner."""
        for half, value in (
            (comparison.member, comparison.value),
            (comparison.other, comparison.other_value),
        ):
            self.assertAlmostEqual(
                value, shares[half], delta=1e-9 * abs(shares[half]) + 1e-15
            )


if __name__ == "__main__":
    unittest.main(argv=sys.argv[:1])
