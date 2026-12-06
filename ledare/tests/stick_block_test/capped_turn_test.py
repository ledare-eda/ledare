# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What LVS and the extraction make of a MIM capacitor in a child turned a
quarter, on `capped`'s outputs as its actions wrote them, on both PDKs.

A row of capacitors draws a capacitor's width along x, and Magic reads its
width along x: so in `mim`'s own extraction the capacitor is 5 um wide and 8
um long, as its schematic states it. `capped` places `mim` turned a
quarter. Its LVS matches, properties too, as netgen compares the child's
cell on its own, as it was drawn, and then the parent's instance of it,
which the proposal expects (proposals/done/stick_hierarchy.md, "Mirrored and
turned cells"); the gf180mcuD and sky130A setups take the MIM capacitor
for a black box, whose sizes netgen doesn't compare, so Ledare's own
comparison of them in that frame (signoff/lvs/lvs.rs's `unlike`) finds none
unlike. Magic reads the flat extraction, which post-layout simulation
reads, with the capacitor 8 um wide and 5 um long, its width along the
parent's x; the extraction gives it back its own 5 by 8, as the placements
compose its turn (layout/devices/turned.rs), so that a model that reads the two
apart, as sky130A's series resistance does, reads the schematic's.

    capped_turn_test <pdk>|<lvs report>|<parent's extracted>|<child's extracted> ...
"""

from __future__ import annotations

import re
import sys
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.circuit import cards as cards_lib
from ledare.circuit import extraction_testing
from ledare.signoff.lvs import lvs_report_pb2

# The width and the length that the extraction gives a MIM capacitor, in
# um: gf180mcuD's `c_width=5u c_length=8u`, sky130A's `l=8 w=5`.
_SIZES = {
    "gf180mcuD": (r"\bc_width=(\S+)", r"\bc_length=(\S+)"),
    "sky130A": (r"\bw=(\S+)", r"\bl=(\S+)"),
}
_CELLS = {
    "gf180mcuD": "cap_mim_2f0_m4m5_noshield",
    "sky130A": "sky130_fd_pr__cap_mim_m3_1",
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


def _capacitor(pdk: str, spice: str) -> tuple[float, float]:
    """The width and the length of the netlist's one MIM capacitor."""
    (line,) = [line for line in spice.splitlines() if f" {_CELLS[pdk]} " in f"{line} "]
    width, length = (re.search(pattern, line) for pattern in _SIZES[pdk])
    assert width is not None and length is not None, line
    return _um(pdk, width.group(1)), _um(pdk, length.group(1))


class CappedTurnTest(unittest.TestCase):
    def test_lvs_matches_and_the_flat_extraction_keeps_the_figures(self) -> None:
        seen = []
        for argument in sys.argv[1:]:
            pdk, report, parent, child = argument.split("|")
            seen.append(pdk)
            with self.subTest(pdk=pdk):
                lvs = lvs_report_pb2.LvsReport.FromString(_runfile(report).read_bytes())
                self.assertTrue(lvs.netlists_match)
                self.assertTrue(lvs.properties_match)
                self.assertEqual(list(lvs.unlike_sizes), [])
                own = _capacitor(pdk, extraction_testing.text_of(_runfile(child)))
                turned = _capacitor(pdk, extraction_testing.text_of(_runfile(parent)))
                self.assertEqual(own, (5.0, 8.0))
                self.assertEqual(turned, (5.0, 8.0))
        self.assertEqual(sorted(seen), ["gf180mcuD", "sky130A"])


if __name__ == "__main__":
    unittest.main(argv=sys.argv[:1])
