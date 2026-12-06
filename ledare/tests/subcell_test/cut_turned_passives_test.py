# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What LVS and the extraction make of `cut_turned_passives`' passives, whose
subcells turn them, on its outputs as its actions wrote them, on both PDKs.

`upper`, turned 90, draws R1 and C1 upright in its own frame; `wrap`, turned
270, places `capped`, which turns C2 90 in its own row. The flatten
composes each passive's turn with its subcell's placement, level by level
(layout/subcells.py), so the block's cell records C1 and R1 turned 90, and
not C2, which the two turns stand upright (`Geometry.turned`); its scopes
are `upper` turned 90, `wrap` turned 270 and `wrap/capped` turned 270 too.
Magic reads a MIM capacitor's width along x, so it reads C1, 5 um wide and
8 um long, as 8 by 5, and C2 as 5 by 8: the netlist that LVS compares the
layout with states them so, and LVS matches, properties too, Ledare's own
comparison of the MIM capacitors' sizes included (signoff/lvs/lvs.rs),
which netgen, taking them for black boxes, doesn't compare. The extraction
that post-layout simulation reads gives each its own 5 by 8 back
(layout/devices/turned.rs). The resistor, which Magic reads along its strip
whatever its turn, is the schematic's in both.

    cut_turned_passives_test <pdk>|<cells>|<lvs reference>|<lvs report>|<extracted> ...
"""

from __future__ import annotations

import re
import sys
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.circuit import cards as cards_lib
from ledare.circuit import circuit_pb2, extraction_pb2
from ledare.layout import cell_pb2
from ledare.layout import extracted as extracted_lib
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.signoff.lvs import lvs_report_pb2
from ledare.toolbox.ngspice import simulation as simulation_lib

# Each passive by its class's kind and name, and the nodes of its
# terminals, a and b, and a resistor's body.
_DEVICES = {
    "C1": ("capacitor", "mim", ("out1", "vss")),
    "C2": ("capacitor", "mim", ("in2", "out2")),
    "R1": ("resistor", "poly_high", ("out1", "in1", "vss")),
}


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def _class(pdk: pdk_lib.Pdk, device: str) -> tuple[set[str], tuple[str, ...]]:
    """The cells that `device`'s card may name, its class's or the cell that
    Magic extracts a capacitor as, and the names of the parameters that
    give its width and length, or a resistor's length alone."""
    kind, name, _ = _DEVICES[device]
    if kind == "capacitor":
        (capacitor,) = [c for c in pdk.descriptor.capacitor_classes if c.name == name]
        return (
            {capacitor.cell, capacitor.extracted_cell or capacitor.cell},
            (capacitor.spice.width, capacitor.spice.length),
        )
    (resistor,) = [c for c in pdk.descriptor.resistor_classes if c.name == name]
    return {resistor.cell}, (resistor.spice.length,)


def _um(
    pdk: pdk_lib.Pdk, parameters: dict[str, str], names: tuple[str, ...]
) -> tuple[float, ...]:
    """The figures that `parameters` give by `names`, in um."""
    um = simulation_lib.cards_of(pdk).length_unit_m * 1e6
    return tuple(round(cards_lib.number(parameters[n]) * um, 6) for n in names)


def _stated(pdk: pdk_lib.Pdk, reference: str, device: str) -> tuple[float, ...]:
    """`device`'s figures in the netlist that LVS compares the layout with,
    of its own card, `X<device>`, of its class's cell on its terminals'
    nodes."""
    cells, names = _class(pdk, device)
    (words,) = [
        line.split()
        for line in reference.splitlines()
        if line.split()[:1] == [f"X{device}"]
    ]
    *positional, cell = [w for w in words if "=" not in w]
    assert positional == [f"X{device}", *_DEVICES[device][2]], words
    assert cell in cells, words
    parameters = dict(w.split("=", 1) for w in words if "=" in w)
    return _um(pdk, parameters, names)


def _extracted(pdk: pdk_lib.Pdk, path: Path, device: str) -> tuple[float, ...]:
    """`device`'s figures in the flat extraction's typed result at `path`:
    of its one card of its class's cell, or the cell that Magic extracts a
    capacitor as, on its terminals' nodes, a Magic node's suffix (`out1.t0`)
    left out, every one of them, a resistor's ends either way round, its
    body last."""
    cells, names = _class(pdk, device)
    cards = extracted_lib.cards_of(
        extraction_pb2.Extraction.FromString(path.read_bytes())
    )
    kind, _, nodes = _DEVICES[device]

    def on(card: circuit_pb2.Cards.Card) -> bool:
        # A capacitor's nodes in order, its top plate's first; a resistor's
        # ends either way round, as Magic names them by where they stand,
        # and its body.
        found = tuple(re.sub(r"\.t[0-9]+$", "", n) for n in card.device.nets)
        swapped = (nodes[1], nodes[0], *nodes[2:])
        return found == nodes or (kind == "resistor" and found == swapped)

    (card,) = [
        card
        for card in cards.cards
        if card.HasField("device") and card.device.cell in cells and on(card)
    ]
    return _um(pdk, {p.name: p.value for p in card.device.parameters}, names)


class CutTurnedPassivesTest(unittest.TestCase):
    def test_the_composed_turns_are_what_lvs_and_the_extraction_read(
        self,
    ) -> None:
        seen = []
        for argument in sys.argv[1:]:
            pdk, cells, reference, report, extracted = argument.split("|")
            seen.append(pdk)
            with self.subTest(pdk=pdk):
                library = cell_pb2.Library.FromString(_runfile(cells).read_bytes())
                (top,) = [c for c in library.cells if c.name == library.top]
                # `upper`, mirrored and turned 90, stands mirrored about x
                # and turned 270, as the rows orient a mirrored cell.
                self.assertEqual(
                    sorted(
                        (s.path, s.rotation, s.mirror) for s in top.geometry.subcells
                    ),
                    [
                        ("upper", 270, True),
                        ("wrap", 270, False),
                        ("wrap/capped", 270, False),
                    ],
                )
                # C1, upright in `upper`, stands as `upper` does; R1, turned
                # 180 in its row, turned 180 less, as a mirror turns the
                # other way; C2, turned 90 in `capped`, stands upright.
                self.assertEqual(
                    sorted(
                        (t.device, t.rotation, t.mirror) for t in top.geometry.turned
                    ),
                    [("C1", 270, True), ("R1", 90, True)],
                )
                loaded = pdk_testing.load(pdk)
                stated = _runfile(reference).read_text()
                self.assertEqual(_stated(loaded, stated, "C1"), (8.0, 5.0))
                self.assertEqual(_stated(loaded, stated, "C2"), (5.0, 8.0))
                self.assertEqual(_stated(loaded, stated, "R1"), (4.0,))
                lvs = lvs_report_pb2.LvsReport.FromString(_runfile(report).read_bytes())
                self.assertTrue(lvs.netlists_match)
                self.assertTrue(lvs.properties_match)
                self.assertEqual(list(lvs.unlike_sizes), [])
                path = _runfile(extracted)
                self.assertEqual(_extracted(loaded, path, "C1"), (5.0, 8.0))
                self.assertEqual(_extracted(loaded, path, "C2"), (5.0, 8.0))
                self.assertEqual(_extracted(loaded, path, "R1"), (4.0,))
        self.assertEqual(sorted(seen), ["gf180mcuD", "sky130A"])


if __name__ == "__main__":
    unittest.main(argv=sys.argv[:1])
