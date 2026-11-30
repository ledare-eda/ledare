# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Tests the PDKs' Magic tech files as the repository's patches patch
their reading of the marks that keep fill off an area:
gf180mcu_magic_blockage_import.patch reads GF180MCU's Metal1_BLK and
Metal2_BLK (34/5 and 36/5), and sky130_magic_waffle_drop_import.patch
SkyWater's waffle drops of diffusion, poly and metal1 (22/24, 33/24 and
62/24), onto Magic's fill-block plane: under them a via, a transistor and
a wire stay what they are, and where nothing is drawn Magic reads the
fill block alone, no obstruction of the planes of devices and wires, as
the pinned files read (obsm1 and obsm2 on GF180MCU; obsactive and obsm1
on SKY130).

Usage: magic_fill_marks_test.py <magic> <sky130 PDK_ROOT> <gf180mcu
PDK_ROOT>, each a rlocation.
"""

from __future__ import annotations

import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

import gdstk
from python.runfiles import runfiles

MAGIC = ""
ROOTS: dict[str, str] = {}

# Each PDK's tech file, its shapes (layer, datatype and corners in um),
# all under its marks, and what Magic reads at points among them: the
# types that it must and those that it mustn't.
_CASES = {
    "gf180mcuD": (
        "gf180mcuD/libs.tech/magic/gf180mcuD.tech",
        [
            ((34, 0), (0, 0, 2, 2)),
            ((35, 0), (0.7, 0.7, 1.0, 1.0)),
            ((36, 0), (0, 0, 2, 2)),
            ((34, 5), (-5, -5, 7, 7)),
            ((36, 5), (-5, -5, 7, 7)),
        ],
        [((0.85, 0.85), {"via1"}), ((5, 5), {"fillblock"})],
    ),
    "sky130A": (
        "sky130A/libs.tech/magic/sky130A.tech",
        [
            ((65, 20), (0, 0, 2, 1)),
            ((66, 20), (0.85, -0.5, 1.15, 1.5)),
            ((93, 44), (-0.2, -0.2, 2.2, 1.2)),
            ((68, 20), (3, 0, 4, 2)),
            ((22, 24), (-5, -5, 10, 10)),
            ((33, 24), (-5, -5, 10, 10)),
            ((62, 24), (-5, -5, 10, 10)),
        ],
        [((1.0, 0.5), {"nmos"}), ((3.5, 1.0), {"metal1"}), ((7, 7), {"fillblock"})],
    ),
}


def _runfile(path: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(path) if files is not None else None
    assert located is not None, path
    return Path(located)


class MarksTest(unittest.TestCase):
    def test_what_magic_reads_under_the_marks(self) -> None:
        files = runfiles.Create()
        assert files is not None
        for pdk, (tech, shapes, points) in _CASES.items():
            with self.subTest(pdk=pdk), tempfile.TemporaryDirectory() as temporary:
                directory = Path(temporary)
                library = gdstk.Library(unit=1e-6, precision=1e-9)
                cell = library.new_cell("marks")
                for (layer, datatype), (x0, y0, x1, y1) in shapes:
                    cell.add(gdstk.rectangle((x0, y0), (x1, y1), layer, datatype))
                library.write_gds(str(directory / "marks.gds"))
                lines = ["drc off", "gds read marks.gds", "load marks"]
                for (x, y), _ in points:
                    lines += [
                        f"box {x - 0.05}um {y - 0.05}um {x + 0.05}um {y + 0.05}um",
                        "select area",
                        f'puts "AT {x} {y}: [lindex [what -list] 0]"',
                    ]
                (directory / "marks.tcl").write_text(
                    "\n".join([*lines, "quit -noprompt", ""])
                )
                root = _runfile(ROOTS[pdk]).parent
                run = subprocess.run(
                    [
                        str(_runfile(MAGIC)),
                        "-dnull",
                        "-noconsole",
                        "-norcfile",
                        "-T",
                        str(root / tech),
                        "marks.tcl",
                    ],
                    cwd=directory,
                    env=dict(os.environ, **files.EnvVars()),
                    stdin=subprocess.DEVNULL,
                    capture_output=True,
                    text=True,
                    timeout=120,
                )
                read = {
                    line.split(":", 1)[0]: set(line.split(":", 1)[1].split())
                    for line in run.stdout.splitlines()
                    if line.startswith("AT ")
                }
                for (x, y), wanted in points:
                    types = read.get(f"AT {x} {y}", set())
                    self.assertLessEqual(wanted, types, (x, y, run.stdout[-2000:]))
                    self.assertEqual(
                        {t for t in types if t.startswith("obs")}, set(), (x, y)
                    )


if __name__ == "__main__":
    MAGIC, ROOTS["sky130A"], ROOTS["gf180mcuD"] = sys.argv[1:4]
    del sys.argv[1:4]
    unittest.main()
