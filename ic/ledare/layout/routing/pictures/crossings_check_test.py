"""The crossing cases (crossing_cases.py), blocks whose nets cross the axis
on four tracks, drawn from routing pictures, pass DRC, LVS and the
parasitic-symmetry check on a PDK.

Usage: crossings_check_test.py <pdk> <magic rlocation> <netgen rlocation>
       <strmrun rlocation>
"""

from __future__ import annotations

import os
import sys
import tempfile
import textwrap
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ic.ledare.layout import (
    check,
    drc_check,
    dummies,
    eda,
    extracted_marks,
    gds,
    lvs_check,
)
from ic.ledare.layout.layout import Layout, NativeRows
from ic.ledare.layout.routing.pictures import draw, expand, parse
from ic.ledare.layout.routing.pictures.crossing_cases import CASES, Case
from ic.ledare.layout.routing.renaming import drawn, fingerprints
from ic.ledare.layout.signoff.tap_distance_testing import fixture_pdk
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdks

PDK = MAGIC = NETGEN = KLAYOUT = ""

# The cases whose rows sky130A's 6 um refuses, 6.35 to 9.45 um from their
# taps, which draw it at Magic's 15 um, which its DRC checks; the latch
# draws at the descriptor's (decisions/rows.md, "A fixture of Ledare's
# whose subject isn't the tap distance ...").
_AT_15_UM = frozenset({"latch_below_resets", "quad", "two_quads"})


def _pdk(case: str) -> pdks.Pdk:
    """The PDK as case `case` draws it."""
    return fixture_pdk(PDK) if case in _AT_15_UM else pdks.load(PDK)


def runfile(name: str) -> Path:
    files = runfiles.Create()
    assert files is not None
    value = files.Rlocation(name)
    assert value is not None
    return Path(value)


class CrossingsCheckTest(unittest.TestCase):
    def test_pictures_are_kept_formatted(self) -> None:
        for name, case in CASES.items():
            for text in (case.picture(PDK), case.top):
                if text is None:
                    continue
                with self.subTest(case=name):
                    source = textwrap.dedent(text).strip("\n") + "\n"
                    self.assertEqual(parse(text).formatted(), source)

    def test_every_element_has_an_image(self) -> None:
        # The half turns pair the crossings' steps and ends, which mirror_x
        # draws unlike each other; and the vias on the axis under a column
        # are drawn on it, the column in the case's overlay.
        for name, case in CASES.items():
            with self.subTest(case=name):
                pdk = _pdk(name)
                layout = Layout(case.block(pdk), pdk)
                expansion = expand(
                    case.routing(PDK),
                    case.place(layout),
                    name=name,
                    symmetry=case.symmetry,
                )
                self.assertEqual(expansion.asymmetric, ())

    def test_crossings_pass_drc_lvs_and_the_symmetry_check(self) -> None:
        root = Path(os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR") or tempfile.mkdtemp())
        for name, case in CASES.items():
            with self.subTest(case=name):
                pdk = _pdk(name)
                block = case.block(pdk)
                layout = Layout(block, pdk)
                native = case.place(layout)
                expansion = expand(
                    case.routing(PDK), native, name=name, symmetry=case.symmetry
                )
                draw(layout, expansion, native)
                cell = layout.finish()
                directory = root / name
                directory.mkdir(parents=True, exist_ok=True)
                drawing = directory / "layout.gds"
                gds.write(cell, Tech(pdk), drawing)
                drc = drc_check.drc_report(
                    pdk, drawing, directory / "drc", runfile(MAGIC), runfile(KLAYOUT)
                )
                self.assertEqual(drc.violations, 0, drc)
                drawn = dummies.by_module(cell)
                spice = directory / "schematic.spice"
                spice.write_text(dummies.netlist(block.package, drawn, pdk.descriptor))
                lvs = lvs_check.lvs_report(
                    runfile(MAGIC),
                    runfile(NETGEN),
                    pdk,
                    drawing,
                    spice,
                    directory / "lvs",
                )
                self.assertTrue(lvs.netlists_match and lvs.properties_match, lvs)
                extracted = eda.extract_parasitics(
                    runfile(MAGIC),
                    pdk,
                    drawing,
                    directory / "pex",
                    block.package,
                    drawn,
                ).read_text()
                self.assertEqual(extracted_marks.naming_error(extracted) or "", "")
                report = check.symmetry_report(
                    pdk, extracted, block.package, spec_class=None
                )
                self.assertEqual(list(report.mismatches), [], report)
                self.assertGreater(report.compared, 0)

    def test_reversed_names_draw_the_same(self) -> None:
        # The lowering draws each case's graph the same whatever its objects
        # are called (ic/ledare/layout/routing/renaming.py), the ends that
        # the pulls hold included.
        for name, case in CASES.items():
            pdk = _pdk(name)

            def placed(
                case: Case = case, pdk: pdks.Pdk = pdk
            ) -> tuple[Layout, NativeRows]:
                layout = Layout(case.block(pdk), pdk)
                return layout, case.place(layout)

            with self.subTest(case=name):
                layout, native = placed()
                expansion = expand(
                    case.routing(PDK), native, name=name, symmetry=case.symmetry
                )
                first, renamed = fingerprints(placed, drawn(layout, expansion, native))
                self.assertEqual(renamed, first)


if __name__ == "__main__":
    PDK, MAGIC, NETGEN, KLAYOUT = sys.argv[1:5]
    del sys.argv[1:5]
    unittest.main()
