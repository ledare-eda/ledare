"""Guard rings around a row (ring_cases.py), NMOS and PMOS, butted or
not, drawn from pictures whose pins' columns cross the ring's top tap, or
whose drain's feed leaves it at its side across a column, each ring at the
cell's left edge, nothing of another net beyond it, pass DRC and LVS on a
PDK, and `finish` holds each ring closed; and a marked row's ring in a
second ring of the other region's taps, on the PDKs that draw it.
Usage: rings_check_test.py <pdk> <magic rlocation> <netgen rlocation>
"""

from __future__ import annotations

import os
import sys
import tempfile
import textwrap
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ic.ledare.layout import dummies, gds
from ic.ledare.layout.layout import Layout
from ic.ledare.layout.routing.pictures import draw, expand
from ic.ledare.layout.routing.pictures.picture import parse
from ic.ledare.layout.routing.pictures.ring_cases import CASES
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdks
from ic.ledare.signoff.drc import drc_check
from ic.ledare.signoff.lvs import lvs_check

PDK = MAGIC = NETGEN = ""


def runfile(name: str) -> Path:
    files = runfiles.Create()
    assert files is not None
    value = files.Rlocation(name)
    assert value is not None
    return Path(value)


class RingsCheckTest(unittest.TestCase):
    def test_the_pictures_are_kept_formatted(self) -> None:
        for name, case in CASES.items():
            with self.subTest(case=name):
                source = textwrap.dedent(case.picture).strip("\n") + "\n"
                self.assertEqual(parse(case.picture).formatted(), source)

    def test_rings_pass_drc_and_lvs(self) -> None:
        pdk = pdks.load(PDK)
        tech = Tech(pdk)
        root = Path(os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR") or tempfile.mkdtemp())
        for name, case in CASES.items():
            if case.pdks and PDK not in case.pdks:
                continue
            with self.subTest(case=name):
                block = case.block(pdk)
                layout = Layout(block, pdk)
                native = case.place(layout)
                draw(layout, expand(case.routing(), native, name=name), native)
                cell = layout.finish()
                placed = layout.native_rows
                assert placed is not None
                rings = {r.name: r for r in placed.rings}
                self.assertEqual(rings["guard"].rows, ("row",))
                last = rings["guard"]
                if case.outer:
                    last = rings["second"]
                    self.assertEqual(
                        (last.around, last.net, last.rows),
                        ("guard", case.outer, ("ringtop", "row", "bottom")),
                    )
                # The outermost ring at the cell's left edge: nothing of
                # another net, nor diffusion or poly, beyond its column, only
                # the pads of its net's landing on its rail.
                outer = min(s.rect.x0 for s in last.shapes)
                beyond = [
                    s
                    for s in cell.shapes
                    if s.layer not in ("nplus", "pplus", "nwell")
                    and (s.net != last.net or s.layer in ("diff", "tap", "poly"))
                    and s.rect.x0 < outer
                ]
                self.assertEqual(beyond, [])
                # A stated junction's run of diffusion marked at zero
                # overlap, where the PDK marks one; nothing else marked.
                layer = pdk.descriptor.layout.latchup_mark
                marked = sorted(
                    s.rect for s in cell.shapes if layer and s.layer == layer
                )
                if (name.endswith("_marked") or case.outer) and layer:
                    runs = sorted(
                        s.rect
                        for s in cell.shapes
                        if s.layer == "diff" and any(s.rect.overlaps(m) for m in marked)
                    )
                    self.assertTrue(marked)
                    self.assertEqual(marked, runs)
                else:
                    self.assertEqual(marked, [])
                if case.side:
                    # a's feed crosses the ring's right column above m1.
                    right = rings["guard"].columns[1]
                    self.assertTrue(
                        any(
                            s.net == "a"
                            and s.layer not in ("m1", "li", "diff", "tap", "poly")
                            and not tech.is_cut(s.layer)
                            and s.rect.x0 < right.x0
                            and right.x1 < s.rect.x1
                            for s in cell.shapes
                        )
                    )
                directory = root / name
                directory.mkdir(parents=True, exist_ok=True)
                drawing = directory / "layout.gds"
                gds.write(cell, tech, drawing)
                drc = drc_check.drc_report(pdk, drawing, directory / "drc")
                self.assertEqual(drc.violations, 0, drc)
                spice = directory / "schematic.spice"
                spice.write_text(
                    dummies.netlist(
                        block.package, dummies.by_module(cell), pdk.descriptor
                    )
                )
                lvs = lvs_check.lvs_report(
                    runfile(MAGIC),
                    runfile(NETGEN),
                    pdk,
                    drawing,
                    spice,
                    directory / "lvs",
                )
                self.assertTrue(lvs.netlists_match and lvs.properties_match, lvs)


if __name__ == "__main__":
    PDK, MAGIC, NETGEN = sys.argv[1:4]
    del sys.argv[1:4]
    unittest.main()
