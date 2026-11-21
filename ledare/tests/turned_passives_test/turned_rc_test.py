"""What the checks make of `turned_rc`'s passives, which its rows turn, on
its outputs as its actions wrote them, on both PDKs.

Its cell records the devices that it turns a quarter: C1 and R1 turned 90,
R2 270 (`Geometry.turned`). Magic reads a MIM capacitor's width along x, so
it reads C1, 5 um wide and 8 um long, as 8 by 5: the netlist that LVS
compares the layout with states C1 so, and LVS matches, properties too,
Ledare's own comparison of the MIM capacitors' sizes included
(signoff/lvs/mim_sizes.py), which netgen, taking them for black boxes,
doesn't compare. The extraction that post-layout simulation reads gives C1
back its own 5 by 8 (layout/turned.py). The resistors, which Magic reads
along their strips whatever their turn, are the schematic's in both.

    turned_rc_test <pdk>|<cells>|<lvs reference>|<lvs report>|<extracted> ...
"""

from __future__ import annotations

import re
import sys
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.layout import cell_pb2
from ledare.signoff.lvs import lvs_report_pb2

# The width and the length of a MIM capacitor in a netlist, in um.
_SIZES = {
    "gf180mcuD": (r"c_width=([0-9.]+)u", r"c_length=([0-9.]+)u"),
    "sky130A": (r"\bw=([0-9.]+)", r"\bl=([0-9.]+)"),
}
_CELLS = {
    "gf180mcuD": ("cap_mim_2f0fF", "cap_mim_2f0_m4m5_noshield"),
    "sky130A": ("sky130_fd_pr__cap_mim_m3_1", "sky130_fd_pr__cap_mim_m3_1"),
}


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def _capacitor(pdk: str, cell: str, spice: str) -> tuple[float, float]:
    """The width and the length of the netlist's one MIM capacitor."""
    (line,) = [line for line in spice.splitlines() if f" {cell} " in f"{line} "]
    width, length = (re.search(pattern, line) for pattern in _SIZES[pdk])
    assert width is not None and length is not None, line
    return float(width.group(1)), float(length.group(1))


class TurnedRcTest(unittest.TestCase):
    def test_lvs_compares_the_turn_and_the_extraction_keeps_the_figures(
        self,
    ) -> None:
        seen = []
        for argument in sys.argv[1:]:
            pdk, cells, reference, report, extracted = argument.split("|")
            seen.append(pdk)
            with self.subTest(pdk=pdk):
                library = cell_pb2.Library.FromString(_runfile(cells).read_bytes())
                (top,) = [c for c in library.cells if c.name == library.top]
                self.assertEqual(
                    sorted((t.device, t.rotation) for t in top.geometry.turned),
                    [("C1", 90), ("R1", 90), ("R2", 270)],
                )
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
                    _capacitor(pdk, magic, _runfile(extracted).read_text()),
                    (5.0, 8.0),
                )
        self.assertEqual(sorted(seen), ["gf180mcuD", "sky130A"])


if __name__ == "__main__":
    unittest.main(argv=sys.argv[:1])
