# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What the checks make of `turned_rc`'s passives, which its rows turn, on
its outputs as its actions wrote them, drawn by its stick diagram
(`turned_rc_drawn`) and its procedural layout (`turned_rc_script`), the
capacitor turned 90, and by the diagram and the script again with the
capacitor turned 270 (`turned_rc_drawn_270`, `turned_rc_script_270`), on
both PDKs.

Its cell records the devices that it turns a quarter: C1, 90 or 270, R1
turned 90 and R2 270 (`Geometry.turned`); and each strip and top plate that
it draws with its device (`Geometry.passives`), C1's plate where its turn
records it, and R1's and R2's strips' bodies laid across. The capacitor's
bottom plate's
cuts, terminal b, on the left of its top plates as drawn, stand below them
turned 90 and above them turned 270, on the metal of its terminals, above
its bottom plate, as each path's row declaration states its turn. Magic reads a MIM capacitor's width along x, so
it reads C1, 5 um wide and 8 um long, as 8 by 5: the netlist that LVS
compares the layout with states C1 so, and LVS matches, properties too,
Ledare's own comparison of the MIM capacitors' sizes included
(signoff/lvs/lvs.rs's `unlike`), which netgen, taking them for black boxes,
doesn't compare. The extraction that post-layout simulation reads gives C1
back its own 5 by 8 (layout/devices/turned.rs). The resistors, which Magic reads
along their strips whatever their turn, are the schematic's in both.

    turned_rc_test <block>|<pdk>|<cells>|<lvs reference>|<lvs report>|<extracted> ...
"""

from __future__ import annotations

import re
import sys
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.circuit import cards as cards_lib
from ledare.circuit import extraction_testing
from ledare.layout import cell_pb2
from ledare.signoff.lvs import lvs_report_pb2

# The width and the length of a MIM capacitor in a netlist, in um.
_SIZES = {
    "gf180mcuD": (r"\bc_width=(\S+)", r"\bc_length=(\S+)"),
    "sky130A": (r"\bw=(\S+)", r"\bl=(\S+)"),
}
_CELLS = {
    "gf180mcuD": ("cap_mim_2f0fF", "cap_mim_2f0_m4m5_noshield"),
    "sky130A": ("sky130_fd_pr__cap_mim_m3_1", "sky130_fd_pr__cap_mim_m3_1"),
}
# The capacitor's top plate's layer, and the metal of its terminals.
_PLATE = "capm"
_TERMINALS = {"gf180mcuD": "m5", "sky130A": "m4"}
# Each block's capacitor's turn.
_TURNS = {
    "turned_rc_drawn": 90,
    "turned_rc_drawn_270": 270,
    "turned_rc_script": 90,
    "turned_rc_script_270": 270,
}


# The power of ten of each PDK's sizes in a netlist, which `_um` reads in
# um: gf180mcuD's are in metres with a scale's suffix (`5u`, `0.2m`), and
# sky130A's in um without one, its models' `.option scale`.
_POWERS = {"gf180mcuD": -6, "sky130A": 0}


def _um(pdk: str, value: str) -> float:
    """A size of `pdk`'s netlist, `value`, in um, so that a size in the
    other's unit (`c_width=5` on gf180mcuD, 5 m) reads far off."""
    return cards_lib.number(value, _POWERS[pdk])


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def _terminals(pdk: str, top: cell_pb2.Cell) -> tuple[float, float]:
    """The heights of the middles of the capacitor's terminals a, on out,
    and b, on vss: each net's metal of its terminals over the top plate's
    span along x."""
    geometry = top.geometry
    (plate,) = [s.rect for s in geometry.shapes if s.layer == _PLATE]

    def middle(net: str) -> float:
        found = [
            s.rect
            for s in geometry.shapes
            if s.layer == _TERMINALS[pdk]
            and s.net == net
            and s.rect.x0 < plate.x1
            and plate.x0 < s.rect.x1
            and s.rect.y0 < plate.y1 + 5000
            and plate.y0 - 5000 < s.rect.y1
        ]
        assert found, (pdk, net)
        return (min(r.y0 for r in found) + max(r.y1 for r in found)) / 2

    return middle("out"), middle("vss")


def _capacitor(pdk: str, cell: str, spice: str) -> tuple[float, float]:
    """The width and the length of the netlist's one MIM capacitor."""
    (line,) = [line for line in spice.splitlines() if f" {cell} " in f"{line} "]
    width, length = (re.search(pattern, line) for pattern in _SIZES[pdk])
    assert width is not None and length is not None, line
    return _um(pdk, width.group(1)), _um(pdk, length.group(1))


class TurnedRcTest(unittest.TestCase):
    def _records(self, top: cell_pb2.Cell) -> None:
        """`top` records C1's one plate, where it records C1's turn, its
        one capm shape, and R1's and R2's one strip each, a body of its
        resistor layer laid across, its length along x."""
        geometry = top.geometry

        def box(r: cell_pb2.Rect) -> tuple[int, int, int, int]:
            return r.x0, r.y0, r.x1, r.y1

        recorded = {u.device: box(u.rect) for u in geometry.passives}
        self.assertEqual(len(geometry.passives), 3)
        self.assertEqual(sorted(recorded), ["C1", "R1", "R2"])
        (turned,) = [t for t in geometry.turned if t.device == "C1"]
        self.assertEqual([box(p) for p in turned.plates], [recorded["C1"]])
        self.assertEqual(
            [box(s.rect) for s in geometry.shapes if s.layer == _PLATE],
            [recorded["C1"]],
        )
        bodies = {box(s.rect) for s in geometry.shapes if s.layer == "resistor"}
        for device in ("R1", "R2"):
            x0, y0, x1, y1 = recorded[device]
            self.assertIn(recorded[device], bodies)
            self.assertGreater(x1 - x0, y1 - y0)

    def test_lvs_compares_the_turn_and_the_extraction_keeps_the_figures(
        self,
    ) -> None:
        seen = []
        for argument in sys.argv[1:]:
            block, pdk, cells, reference, report, extracted = argument.split("|")
            seen.append((block, pdk))
            with self.subTest(block=block, pdk=pdk):
                library = cell_pb2.Library.FromString(_runfile(cells).read_bytes())
                (top,) = [c for c in library.cells if c.name == library.top]
                turn = _TURNS[block]
                self.assertEqual(
                    sorted((t.device, t.rotation) for t in top.geometry.turned),
                    [("C1", turn), ("R1", 90), ("R2", 270)],
                )
                self._records(top)
                a, b = _terminals(pdk, top)
                if turn == 90:
                    self.assertLess(b, a)
                else:
                    self.assertGreater(b, a)
                schematic, magic = _CELLS[pdk]
                self.assertEqual(
                    _capacitor(pdk, schematic, _runfile(reference).read_text()),
                    (8.0, 5.0),
                )
                lvs = lvs_report_pb2.LvsReport.FromString(_runfile(report).read_bytes())
                self.assertTrue(lvs.netlists_match)
                self.assertTrue(lvs.properties_match)
                self.assertEqual(list(lvs.unlike_sizes), [])
                self.assertEqual(
                    _capacitor(
                        pdk, magic, extraction_testing.text_of(_runfile(extracted))
                    ),
                    (5.0, 8.0),
                )
        self.assertEqual(
            sorted(seen),
            [
                (block, pdk)
                for block in sorted(_TURNS)
                for pdk in ("gf180mcuD", "sky130A")
            ],
        )


if __name__ == "__main__":
    unittest.main(argv=sys.argv[:1])
