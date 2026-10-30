"""Frames side by side, routed from one picture of them all
(frame_cases.py), pass DRC and LVS on a PDK: at the gaps between them that
the lowering derives, and at those that composition.md's step 5 pinned;
and the two pairs, each mirrored about its own axis (MIRRORED).

Usage: frames_check_test.py <pdk> <magic rlocation> <netgen rlocation>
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

from ic.ledare.layout import drc_check, dummies, gds, lvs_check
from ic.ledare.layout.layout import Layout, NativeRows
from ic.ledare.layout.routing.pictures import draw, expand, parse
from ic.ledare.layout.routing.pictures.frame_cases import (
    CASES,
    MIRRORED,
    PINNED,
    PLACES,
    Case,
)
from ic.ledare.layout.routing.renaming import drawn, fingerprints
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdks

PDK = MAGIC = NETGEN = KLAYOUT = ""


def _checked() -> dict[str, Case]:
    """The cases, TOP and BOTTOM at the gaps that composition.md's step 5
    pinned, and the mirrored pairs."""
    pinned = {
        f"{name}_pinned": Case(
            CASES[name].block,
            lambda layout, place=PLACES[name]: place(layout, PINNED),
            CASES[name].texts,
        )
        for name in ("top", "bottom")
    }
    return CASES | pinned | {"mirrored": MIRRORED}


def runfile(name: str) -> Path:
    files = runfiles.Create()
    assert files is not None
    value = files.Rlocation(name)
    assert value is not None
    return Path(value)


class FramesCheckTest(unittest.TestCase):
    def test_pictures_are_kept_formatted(self) -> None:
        for name, case in (CASES | {"mirrored": MIRRORED}).items():
            with self.subTest(case=name):
                text = case.texts[PDK]
                source = textwrap.dedent(text).strip("\n") + "\n"
                self.assertEqual(parse(text).formatted(), source)

    def test_frames_pass_drc_and_lvs(self) -> None:
        pdk = pdks.load(PDK)
        root = Path(os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR") or tempfile.mkdtemp())
        for name, case in _checked().items():
            with self.subTest(case=name):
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

    def test_reversed_names_draw_the_same(self) -> None:
        # The lowering draws each case's graph the same whatever its objects
        # are called (ic/ledare/layout/routing/renaming.py), across frames
        # as within them.
        pdk = pdks.load(PDK)
        for name, case in (CASES | {"mirrored": MIRRORED}).items():

            def placed(case: Case = case) -> tuple[Layout, NativeRows]:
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
