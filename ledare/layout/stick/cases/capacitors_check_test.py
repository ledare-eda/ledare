# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The capacitors' cases on Stick (fixture_goldens.py, capacitors.py),
capacitor rows among native rows, on a PDK: each that draws on it
(`Fixture.pdks`) read and drawn from its diagram, passing DRC and LVS, every symmetry
statement's point with its image, and `over` and `among` drawn the same
with every name's order reversed (ledare/layout/routing/renaming.py); and,
on a PDK that asks for a substrate tie between a large fill exclusion and
a channel near it, the guarded case's schematic on rows with their tap row
below the input, not between it and its large capacitor, refused by
`finish`, as the PDK's DRC finds them (rows/intervening_rows.rs), and `finish`
agreeing with the DRC of each of four ties beside it: rows-only stick
diagrams placed through `place_rows` and checked through `draw_for_tests`.
As the pictures' capacitors_check_test.py holds their pictures.

Usage: capacitors_check_test.py <pdk> <magic rlocation> <netgen rlocation>
    --place-rows=<rlocation> --diagram=<rlocation> ...
    --descriptors=<rlocation> --stick-declarations=<rlocation>
    --stick-expand=<rlocation> --stick-check=<rlocation>
    --pdk-descriptors=<rlocation> --draw=<rlocation>
"""

from __future__ import annotations

import argparse
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare import units
from ledare.layout import cell_pb2, dummies, gds, reference_netlist
from ledare.layout.cell import Cell
from ledare.layout.draw_failure_pb2 import DrawFailure
from ledare.layout.drawers import diagram_drawer
from ledare.layout.geometry import Rect
from ledare.layout.rows import placed_pb2
from ledare.layout.stick import diagram
from ledare.layout.stick.cases import fixture_goldens
from ledare.layout.stick.cases.capacitors import GUARDED_SIDE, guarded_input
from ledare.layout.stick.cases.cases_pb2 import CaseParameters
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdks
from ledare.pdk import testing as pdk_testing
from ledare.schematic.schematic import Block, Netlist, ground, inp, out
from ledare.toolbox.drc import drc_check
from ledare.toolbox.lvs import lvs_check
from third_party.python import sharded_unittest

PDK = MAGIC = NETGEN = PLACE_ROWS = ""


def runfile(name: str) -> Path:
    files = runfiles.Create()
    assert files is not None
    value = files.Rlocation(name)
    assert value is not None
    return Path(value)


# The guarded case's rows with their tap row below the input, not between
# it and the capacitor, as the pictures' capacitor_cases.py places them: the
# rule's refusal's fixture.
_UNGUARDED_DIAGRAM = """\
layout(
    frames = [
        frame(
            columns = [
                left_end(cc, nmos, ground),
                right_end(cc, nmos, ground),
            ],
            rows = [
                cc := capacitors("CC", contacts = "left"),
                nmos := row("MN", sd = "down"),
                ground := rail(net("vss")),
            ],
        ),
    ],
)
"""


def _place_and_finish(
    name: str, block: Block, pdk: pdks.Pdk, text: str
) -> tuple[Cell, list[str]]:
    """Places the rows declared by the rows-only stick diagram `text` through
    `stick_declarations`, `place_rows`, `stick_expand` and `draw_for_tests`,
    requiring `draw_for_tests` to refuse at `DrawFailure.FINISH`, and returns
    the placed cell (as drawn before `finish`) and `finish`'s DCF.11b refusal
    lines."""
    programs = fixture_goldens.programs()
    assert programs.draw is not None, "fixture_goldens.configured with --draw first"
    place_rows = runfile(PLACE_ROWS)
    parameters = CaseParameters()
    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        diagram_path = work / f"{name}.stk"
        diagram_path.write_text(text)
        label = f"{fixture_goldens.PACKAGE}:{name}"
        stick = fixture_goldens.stick(diagram_path.name, label, diagram_path)
        variant = diagram.variant_files(block, pdk, parameters, work, block.name)
        declared_path = work / "declarations.binpb"
        statements_path = work / "statements.binpb"
        diagram.declarations(
            programs,
            stick,
            variant,
            declared_path,
            statements_path,
            allow_unpinned_ports=True,
        )
        parameters_text = diagram_drawer.parameters_text(
            variant, parameters, work / "parameters.txtpb"
        )
        rows_path = work / "rows.binpb"
        ran = subprocess.run(
            [
                str(place_rows),
                f"--block={label}",
                f"--pdk={pdk.name}",
                f"--diagram={diagram_path}",
                f"--descriptors={stick.descriptors}",
                f"--parameters-text={parameters_text}",
                f"--parameters={variant.parameters}",
                f"--circuit={variant.circuit}",
                f"--pdk-descriptor={variant.descriptor}",
                f"--declarations={declared_path}",
                f"--statements={statements_path}",
                f"--output={rows_path}",
            ],
            capture_output=True,
            text=True,
            check=False,
        )
        if ran.returncode != 0:
            raise RuntimeError(
                f"place_rows on {name} exited {ran.returncode}: "
                f"{(ran.stderr or ran.stdout).strip()}"
            )
        rows = placed_pb2.Rows.FromString(rows_path.read_bytes())
        expanded_path = work / "expanded.binpb"
        diagram.expand(
            programs,
            stick,
            variant,
            rows_path,
            expanded_path,
            allow_unpinned_ports=True,
        )
        drawn_dir = work / "drawn"
        drawn_dir.mkdir()
        variant_words = diagram_drawer.drawing_variant(
            stick, variant, parameters_text, programs
        )
        try:
            diagram_drawer.run_drawing(
                programs.draw,
                [
                    "draw",
                    *variant_words,
                    f"--diagram={diagram_path}",
                    f"--declarations={declared_path}",
                    f"--statements={statements_path}",
                    f"--rows={rows_path}",
                    f"--expanded={expanded_path}",
                    *diagram_drawer.block_outputs(drawn_dir),
                ],
            )
        except diagram_drawer.DrawingRefused as refused:
            if refused.stage != DrawFailure.FINISH:
                raise AssertionError(
                    f"{name} on {pdk.name}: refused at "
                    f"{DrawFailure.Stage.Name(refused.stage)}, not FINISH: {refused}"
                ) from refused
            named = [line for line in str(refused).splitlines() if "DCF.11b" in line]
        else:
            raise AssertionError(
                f"{name} on {pdk.name}: draw succeeded without a FINISH refusal"
            )
    cell = Cell(block.name)
    for shape in rows.shapes:
        r = shape.rect
        cell.add(
            shape.layer,
            Rect(r.x0, r.y0, r.x1, r.y1),
            shape.net,
            cell_pb2.Shape.GENERATED,
        )
    return cell, named


def cases() -> list[fixture_goldens.Fixture]:
    """The family's cases that draw on the test's PDK, and `guarded` where
    it does."""
    found = [*fixture_goldens.fixtures("capacitors"), fixture_goldens.GUARDED]
    return [f for f in found if PDK in f.pdks]


class CapacitorsCheckTest(unittest.TestCase):
    def check_drawn(self, name: str) -> None:
        """The case `name` drawn on the test's PDK passes DRC and LVS, or,
        where it draws on no such PDK, is skipped."""
        found = {f.name: f for f in cases()}
        if name not in found:
            self.skipTest(f"{name} draws on gf180mcuD alone")
        case = found[name]
        root = Path(os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR") or tempfile.mkdtemp())
        pdk = case.pdk(PDK)
        block = case.block(PDK)
        cell = case.drawn(PDK).cell
        directory = root / case.name
        directory.mkdir(parents=True, exist_ok=True)
        drawing = directory / "layout.gds"
        gds.write(cell, Tech(pdk), drawing)
        drc = drc_check.drc_report(pdk, drawing, directory / "drc")
        self.assertEqual(drc.violations, 0, drc)
        spice = directory / "schematic.spice"
        spice.write_text(
            reference_netlist.netlist(block.package, dummies.by_module(cell), pdk)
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

    # A test a case, so that the shards deal them apart: guarded's is a DRC
    # run of an 86 um cell.
    def test_over_passes_drc_and_lvs(self) -> None:
        self.check_drawn("over")

    def test_among_passes_drc_and_lvs(self) -> None:
        self.check_drawn("among")

    def test_guarded_passes_drc_and_lvs(self) -> None:
        self.check_drawn("guarded")

    def test_every_point_has_its_image(self) -> None:
        for case in cases():
            with self.subTest(case=case.name):
                self.assertEqual(case.unpaired(PDK), "")

    def test_a_channel_without_its_tie_is_refused_as_drc_finds_it(self) -> None:
        """With the tap row below the input, its channels stand within
        20 um of the 85 um capacitor's fill exclusion with no tie between
        them: `finish` names each, and the PDK's DRC, on the rows as placed,
        finds them (DCF.11b); with it between them, the guarded case passes
        DRC and LVS above."""
        pdk = pdk_testing.load(PDK)
        rules = pdk.descriptor.layout.intervening_rows
        block = guarded_input(CaseParameters(), pdk)
        cell, named = _place_and_finish("unguarded", block, pdk, _UNGUARDED_DIAGRAM)
        root = Path(os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR") or tempfile.mkdtemp())
        directory = root / "unguarded"
        directory.mkdir(parents=True, exist_ok=True)
        drawing = directory / "layout.gds"
        gds.write(cell, Tech(pdk), drawing)
        drc = drc_check.drc_report(pdk, drawing, directory / "drc")
        found = {rule.name: rule.violations for rule in drc.rules}
        if not rules.markers:
            self.assertEqual((named, found.get("DCF.11b", 0)), ([], 0))
            return
        self.assertTrue(named)
        self.assertTrue(all("in row 'nmos'," in n for n in named), named)
        self.assertTrue(all('state tap("vss") between them' in n for n in named))
        self.assertGreater(found.get("DCF.11b", 0), 0, drc)

    def _verdicts(
        self, name: str, pdk: pdks.Pdk, cell: Cell, named: list[str]
    ) -> tuple[list[str], int]:
        """`finish`'s lines of DCF.11b on `name` (refused at `FINISH` for the
        opens of rows unrouted), and the PDK's DRC's count of it on the cell
        as drawn before `finish`."""
        root = Path(os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR") or tempfile.mkdtemp())
        directory = root / name
        directory.mkdir(parents=True, exist_ok=True)
        drawing = directory / "layout.gds"
        gds.write(cell, Tech(pdk), drawing)
        drc = drc_check.drc_report(pdk, drawing, directory / "drc")
        found = {rule.name: rule.violations for rule in drc.rules}
        return named, found.get("DCF.11b", 0)

    def check_tie(self, name: str) -> None:
        """Beside the 85 um capacitor, `finish` refuses what the PDK's DRC
        finds of DCF.11b and takes what it doesn't, on the rows of the tie
        `name` (`TIES`)."""
        pdk = pdk_testing.load(PDK)
        if not pdk.descriptor.layout.intervening_rows.markers:
            self.skipTest(
                f"{PDK} asks for no tie between a fill exclusion and a channel"
            )
        tied, text = TIES[name]
        cell, named = _place_and_finish(name, _with_resistor(pdk), pdk, text)
        named, found = self._verdicts(name, pdk, cell, named)
        self.assertEqual((not named, found == 0), (tied, tied), (named, found))
        if name == "taps_beside":
            self.assertTrue(all("a guard ring" in n for n in named), named)

    # A test a tie, so that the shards deal them apart: each is a DRC run
    # and a finish of an 86 um cell.
    def test_finish_agrees_with_the_drc_of_butted_taps(self) -> None:
        self.check_tie("butted")

    def test_finish_agrees_with_the_drc_of_a_resistors_tap(self) -> None:
        self.check_tie("resistor_tap")

    def test_finish_agrees_with_the_drc_of_a_rings_column(self) -> None:
        self.check_tie("ring_column")

    def test_finish_agrees_with_the_drc_of_taps_beside(self) -> None:
        self.check_tie("taps_beside")

    def test_reversed_names_draw_the_same(self) -> None:
        # The lowering draws each case's graph the same whatever its objects
        # are called (ledare/layout/routing/renaming.py), the capacitor
        # row's own space among them: `over` and `among`, as the pictures'
        # test holds theirs.
        for case in cases():
            if case.name == "guarded":
                continue
            with self.subTest(case=case.name):
                first, renamed = case.fingerprints(PDK)
                self.assertEqual(renamed, first)


# The ties beside the 85 um capacitor whose verdicts `finish` and the PDK's
# DRC agree on, each whether it ties the input's channels and its rows-only
# stick diagram: a guard ring's column between the capacitor and the input's
# frame beside it, and a resistor row's own tap between the capacitor and
# the input, are rows; the input's butted taps at its row's ends, and tap
# rows above and below it beside the capacitor, aren't.
TIES: dict[str, tuple[bool, str]] = {
    "butted": (
        False,
        """\
layout(
    frames = [
        frame(
            columns = [
                left_end(cc, input, ground),
                right_end(cc, input, ground),
            ],
            rows = [
                cc := capacitors("CC", contacts = "left"),
                input := row("MN", sd = "down", butted = True),
                ground := rail(net("vss")),
            ],
        ),
    ],
)
""",
    ),
    "resistor_tap": (
        True,
        """\
layout(
    frames = [
        frame(
            columns = [
                left_end(cc, rb, body, input, ground),
                right_end(cc, rb, body, input, ground),
            ],
            rows = [
                cc := capacitors("CC", contacts = "left"),
                rb := resistors("RB", body := rail(net("vss")), tap = "down"),
                input := row("MN", sd = "down"),
                ground := rail(net("vss")),
            ],
        ),
    ],
)
""",
    ),
    "ring_column": (
        True,
        """\
layout(
    frames = [
        frame(
            columns = [
                left_end(cc),
                right_end(cc),
            ],
            rows = [
                cc := capacitors("CC", contacts = "left"),
            ],
        ),
        frame(
            columns = [
                left_end(ringtop, input, ringbottom),
                right_end(ringtop, input, ringbottom),
            ],
            rows = [
                ringtop := rail(net("vss")),
                input := row("MN", sd = "down"),
                ringbottom := rail(net("vss"), ring = ringtop),
            ],
        ),
    ],
    align = "bottom",
)
""",
    ),
    "taps_beside": (
        False,
        """\
layout(
    frames = [
        frame(
            columns = [
                left_end(cc),
                right_end(cc),
            ],
            rows = [
                cc := capacitors("CC", contacts = "left"),
            ],
        ),
        frame(
            columns = [
                left_end(top, input, ground),
                right_end(top, input, ground),
            ],
            rows = [
                top := rail(net("vss")),
                input := row("MN", sd = "down"),
                ground := rail(net("vss")),
            ],
        ),
    ],
    align = "bottom",
)
""",
    ),
}


def _with_resistor(pdk: pdks.Pdk) -> Block:
    """The guarded case's input and capacitor, 85 um square, and a resistor
    RB of poly_high 4 um long from out to vss, its body vss."""
    core = pdk.device_class("core")
    netlist = Netlist()
    netlist.add(
        "MN",
        core.nmos(w=units.um(2), l=core.min_length_nm, fingers=2),
        d="out",
        g="inp",
        s="vss",
        b="vss",
    )
    cap = pdk.capacitor_class("mim").capacitor(w=GUARDED_SIDE, l=GUARDED_SIDE)
    netlist.add("CC", cap, a="out", b="inp")
    unit = pdk.resistor_class("poly_high").resistor(l=units.um(4))
    netlist.add("RB", unit, a="out", b="vss", body="vss")
    return netlist.build("capacitor_resistor", [inp("inp"), out("out"), ground("vss")])


if __name__ == "__main__":
    rest = fixture_goldens.configured(sys.argv[1:])
    parser = argparse.ArgumentParser(add_help=False)
    parser.add_argument("--place-rows", required=True)
    parsed, rest = parser.parse_known_args(rest)
    PLACE_ROWS = parsed.place_rows
    PDK, MAGIC, NETGEN = rest[:3]
    sharded_unittest.main(by_test=True, argv=[sys.argv[0], *rest[3:]])
