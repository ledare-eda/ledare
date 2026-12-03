# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The stick diagrams' harness's own functions, without a block
(stick_layouts.py): what it takes of netgen's reports of LVS that fails,
real ones, of netlists that don't match and of property errors; the stage
of a refusal of the drawing program's, of each step that its record names
(`refused_stage`), and what the harness keeps of a refusal at `finish` and
of a drawing stopped at a tool's deadline (`program_drawn`); and that the
failure list
(stick_layouts_failures.py) names only variants that the harness draws,
each of its block, whose keys the test's arguments give,
`--variant=block:name:pdk` each."""

from __future__ import annotations

import argparse
import inspect
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from typing import Any, cast
from unittest import mock

from python.runfiles import runfiles

from framework_tests.private import stick_layouts
from framework_tests.private.stick_layouts_failures import FAILURES
from ledare.layout.draw_failure_pb2 import DrawFailure
from ledare.layout.drawers import diagram_drawer
from ledare.layout.stick import diagram
from ledare.runfiles import own_path

# The test's arguments: each variant that the harness draws, by its block,
# its name and its PDK.
DRAWN: list[tuple[str, str, str]] = []

# Real reports of netgen, in netgen_reports/, of LVS of the voltage
# divider's cell on gf180mcuD drawn from its diagram (2026-11-15) against
# its schematic's netlist edited: one resistor left out, which netgen finds
# a mismatch of the netlists; and one resistor 2 um wide where it is 1 um,
# and one 3 um wide with another 8 um long where it is 6 um, which it finds
# property errors of netlists that match.
_REPORTS = own_path("framework_tests/private/netgen_reports")


def _report(name: str) -> str:
    files = runfiles.Create()
    assert files is not None
    found = files.Rlocation(f"{_REPORTS}/{name}.report")
    assert found is not None, name
    return Path(found).read_text()


class StickLayoutsTest(unittest.TestCase):
    def test_lvs_mismatches_are_netgens_marked_lines(self) -> None:
        self.assertEqual(
            stick_layouts.mismatches(
                "Netlists do not match.", _report("divider_missing_resistor")
            ),
            "Final result: Netlists do not match.\n"
            "Cell voltage_divider_23ceb2d91843 (1) disconnected node: out\n"
            "Cell voltage_divider_23ceb2d91843 (1) disconnected node: out\n"
            "ppolyf_u_1k (3->2) |ppolyf_u_1k (2->1) **Mismatch**\n"
            "Number of devices: 2 **Mismatch** |Number of devices: 1 **Mismatch**\n"
            "Number of nets: 3 **Mismatch** |Number of nets: 2 **Mismatch**\n"
            "Net: vss |(no matching net)\n"
            "Instance: ppolyf_u_1k:1 |(no matching instance)\n",
        )

    def test_lvs_property_errors_keep_the_devices_and_their_values(self) -> None:
        wider = stick_layouts.mismatches(
            "Circuits match uniquely.", _report("divider_wider_resistor")
        )
        both = stick_layouts.mismatches(
            "Circuits match uniquely.", _report("divider_wider_longer_resistors")
        )
        self.assertEqual(
            both,
            "Final result: Circuits match uniquely.\n"
            "Netlists match uniquely with property errors.\n"
            "ppolyf_u_1k:0 vs. ppolyf_u_1k:R0:\n"
            "r_length circuit1: 1.2e-05 circuit2: 8e-06 (delta=40%, cutoff=1%)\n"
            "Circuit 1 parallel/series network does not match Circuit 2\n"
            "Circuit 1 instance ppolyf_u_1k:0 network:\n"
            "r_length = 1.2e-05\n"
            "r_width = 1e-06\n"
            "S = 1\n"
            "Circuit 2 instance ppolyf_u_1k:R0 network:\n"
            "m = 1\n"
            "r_length = 8e-06\n"
            "r_width = 1e-06\n"
            "+\n"
            "m = 1\n"
            "r_length = 6e-06\n"
            "r_width = 3e-06\n"
            "The following cells had property errors:\n"
            "voltage_divider_23ceb2d91843\n",
        )
        # Another size is another failure, which the list tells apart.
        self.assertIn("r_width = 2e-06\n", wider)
        self.assertNotEqual(wider, both)

    def test_the_harnesss_expansion_frees_nothing_unless_asked(self) -> None:
        # The harness's draw expands with no `--free`, the search's own mode
        # (decisions/routing.md, "The expansion's freeing is the
        # search's own mode, ..."); only the draw report's program asks.
        variant = stick_layouts.Variant(
            "b", "v", "gf180mcuD", "", "", "p", "c", "i", "d"
        )
        diag = stick_layouts.Diagram("b", "b.stk", "set", "m", "gf180mcuD")
        programs = stick_layouts.Programs("stick_expand", "pdk")
        ran: list[list[str]] = []

        def run(
            command: list[str], **kwargs: object
        ) -> subprocess.CompletedProcess[str]:
            ran.append(command)
            return subprocess.CompletedProcess(command, 0, "", "")

        with (
            tempfile.TemporaryDirectory() as work,
            mock.patch.object(stick_layouts.subprocess, "run", run),
        ):
            rows = Path(work) / "rows.binpb"
            stick_layouts._expand(variant, diag, programs, rows, Path(work))
            stick_layouts._expand(variant, diag, programs, rows, Path(work), "t1,t2")
        self.assertFalse([a for a in ran[0] if a.startswith("--free")], ran[0])
        self.assertIn("--free=t1,t2", ran[1])
        # The harness's own draws give no `free`, which `draw` defaults to
        # none.
        self.assertIsNone(
            inspect.signature(stick_layouts.draw).parameters["free"].default
        )

    def test_a_placement_refusal_fails_at_placement(self) -> None:
        # `diagram_drawer.placed_rows` raises a DiagramError at `placement` (a
        # ValueError subclass) where the rows can't be placed; the harness
        # stops at `placement` without expanding or lowering.
        variant = stick_layouts.Variant(
            "b", "v", "gf180mcuD", "decl", "stmt", "p", "c", "i", "d"
        )
        diag = stick_layouts.Diagram("b", "b.stk", "set", "m", "gf180mcuD")
        programs = stick_layouts.Programs("stick_expand", "pdk", "draw")
        refused = diagram.DiagramError("placement", "//blocks/b:v", "b.stk:3: bad row")
        with (
            mock.patch.object(
                stick_layouts, "parameters", return_value=cast(Any, None)
            ),
            mock.patch.object(
                stick_layouts.pdk_testing, "load", return_value=cast(Any, None)
            ),
            mock.patch.object(diagram_drawer, "placed_rows", side_effect=refused),
            mock.patch.object(
                stick_layouts, "_expand", side_effect=AssertionError("expanded")
            ),
        ):
            outcome = stick_layouts.draw(variant, diag, programs)
        self.assertEqual(outcome.stage, "placement")
        self.assertIs(outcome.error, refused)
        self.assertEqual(outcome.failure, f"DiagramError: {refused}")
        self.assertEqual(outcome.expansion, f"placement: DiagramError: {refused}\n")

    def test_the_failure_list_names_only_variants_that_are_drawn(self) -> None:
        drawn = {(name, pdk): block for block, name, pdk in DRAWN}
        self.assertEqual(
            sorted(k for k in FAILURES if k not in drawn),
            [],
            "entries of variants that the harness doesn't draw",
        )
        self.assertEqual(
            sorted(
                k
                for k, entry in FAILURES.items()
                if drawn.get(k, entry.block) != entry.block
            ),
            [],
            "entries of another block than their variant's",
        )
        for key, entry in FAILURES.items():
            with self.subTest(key):
                self.assertIn(entry.stage, stick_layouts.STAGES)
                self.assertTrue(entry.why)
                self.assertTrue(entry.fails_with)


class RefusedStageTest(unittest.TestCase):
    """The stage of the drawing program's refusal, as its record names the
    program's step that refused it (`refused_stage`), and what the harness
    keeps of a refusal at `finish` and of a drawing stopped at a tool's
    deadline (`program_drawn`), of a drawing program that fails so."""

    def test_each_step_is_at_the_stage_that_the_python_reached_it_at(self) -> None:
        # The lowering, `apply`, the expansion's sayings and the choices at
        # `lowering`, as the Python's harness lowered at; `finish` at its
        # own; any other step, or none, a fault of Ledare's, naming it.
        for step, stage in (
            (DrawFailure.LOWERING, "lowering"),
            (DrawFailure.APPLY, "lowering"),
            (DrawFailure.SAID, "lowering"),
            (DrawFailure.CHOICES, "lowering"),
            (DrawFailure.FINISH, "finish"),
        ):
            with self.subTest(DrawFailure.Stage.Name(step)):
                refused = diagram_drawer.DrawingRefused("refused", stage=step)
                self.assertEqual(stick_layouts.refused_stage(refused), stage)
        for step in (
            DrawFailure.STAGE_UNSPECIFIED,
            DrawFailure.READ,
            DrawFailure.ROWS,
            DrawFailure.FILES,
            DrawFailure.DRAWN,
        ):
            with self.subTest(DrawFailure.Stage.Name(step)):
                with self.assertRaisesRegex(
                    RuntimeError, f"at {DrawFailure.Stage.Name(step)}, which is no"
                ):
                    stick_layouts.refused_stage(
                        diagram_drawer.DrawingRefused("refused", stage=step)
                    )

    def drawn(
        self, failed: BaseException, deadline: float | None = None
    ) -> tuple[stick_layouts.Outcome, list[float | None]]:
        """A variant's outcome of a drawing program that fails with `failed`,
        given `deadline`, and the deadlines that it was run with; what the
        program wrote of a refusal once its lowering drew, two stand-ins
        (`drawn_before_refusal`)."""
        variant = stick_layouts.Variant(
            "b", "v", "gf180mcuD", "d", "s", "p", "c", "i", "e"
        )
        outcome = stick_layouts.Outcome(variant)
        deadlines: list[float | None] = []

        def run(program: Path, line: list[str], deadline: float | None) -> None:
            deadlines.append(deadline)
            raise failed

        with (
            tempfile.TemporaryDirectory() as directory,
            mock.patch.object(diagram_drawer, "parameters_text"),
            mock.patch.object(diagram_drawer, "drawing_variant", return_value=[]),
            mock.patch.object(diagram_drawer, "run_drawing", run),
            mock.patch.object(
                diagram, "drawn_before_refusal", return_value=(_DRAWN, _CHOSEN)
            ),
        ):
            found = stick_layouts.program_drawn(
                outcome,
                stick_layouts.Diagram("b", "b.stk", "set", "m", "gf180mcuD"),
                stick_layouts.Programs("stick_expand", "pdk", "draw"),
                cast(Any, None),
                cast(Any, None),
                cast(Any, None),
                cast(Any, None),
                Path(directory),
                None,
                deadline,
            )
        return found, deadlines

    def test_a_refusal_once_drawn_keeps_what_the_lowering_drew_and_chose(
        self,
    ) -> None:
        # At `finish` and at the choices, the program writes them before it
        # refuses, as the harness asks for its record; the cell, never.
        # Before, neither is read. Each in the Python's class's name, as its
        # harness wrote the error: LayoutError where the record names none.
        for step, stage, refusal_class, said in (
            (DrawFailure.FINISH, "finish", "", "LayoutError: refused"),
            (
                DrawFailure.CHOICES,
                "lowering",
                "UnicodeDecodeError",
                "UnicodeDecodeError: refused",
            ),
        ):
            with self.subTest(DrawFailure.Stage.Name(step)):
                found, _ = self.drawn(
                    diagram_drawer.DrawingRefused(
                        "refused", stage=step, refusal_class=refusal_class
                    )
                )
                self.assertEqual((found.stage, found.failure), (stage, said))
                self.assertIs(found.lowered, _DRAWN)
                self.assertIs(found.choices, _CHOSEN)
                self.assertIsNone(found.layout)
        found, _ = self.drawn(
            diagram_drawer.DrawingRefused(
                "refused", stage=DrawFailure.SAID, refusal_class="RowsError"
            )
        )
        self.assertEqual(
            (found.stage, found.failure), ("lowering", "RowsError: refused")
        )
        self.assertIsNone(found.lowered)
        self.assertIsNone(found.choices)

    def test_a_drawing_stopped_at_its_deadline_fails_at_the_lowering(self) -> None:
        # The tool's deadline handed to the program's run, and its stop a
        # failure at `lowering` in wall-clock seconds; a test's, none.
        found, deadlines = self.drawn(diagram_drawer.DrawingStopped(3600.0), 3600.0)
        self.assertEqual(
            (found.stage, found.failure),
            ("lowering", "over 3600 s of wall-clock time"),
        )
        self.assertIsInstance(found.error, diagram_drawer.DrawingStopped)
        self.assertEqual(deadlines, [3600.0])
        _, deadlines = self.drawn(
            diagram_drawer.DrawingRefused("refused", stage=DrawFailure.SAID)
        )
        self.assertEqual(deadlines, [None])
        self.assertIsNone(
            inspect.signature(stick_layouts.draw).parameters["deadline"].default
        )


# What a drawing program wrote of a layout that it refused once its lowering
# drew, stand-ins that the harness keeps as they are.
_DRAWN = cast(Any, object())
_CHOSEN = cast(Any, object())


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--variant", action="append", default=[])
    args, rest = parser.parse_known_args()
    for given in args.variant:
        block, name, pdk = given.split(":")
        DRAWN.append((block, name, pdk))
    unittest.main(argv=[sys.argv[0], *rest])


if __name__ == "__main__":
    main()
