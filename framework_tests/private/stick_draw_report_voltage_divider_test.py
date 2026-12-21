# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The draw report's program on the voltage divider on gf180mcuD, the
quickest variant to draw (stick_draw_report.py): of its checked-in diagram,
run as the program, a report that every stage passes, DRC and LVS among
them, with the cell's size, the lowering's objective's levels and its
CP-SAT work, its columns' places, and the choices that its build writes; of a copy outside the
source tree under another name, the same report but for the CPU times,
which no decision reads; the limits that the lowering solved at, a build's,
a tool's raised ones, and those below that it met, with its failure; at
limits that stop its decide pass, what the pass left open at the diagram's
places; and of a copy that doesn't check, saved under two names with DRC and
LVS asked for, the declarations' diagnostics, alike of both, and neither
check run. And of the preamplifier's rows pinned too near, whose conflict
no voltage divider's copy that the front end accepts gives, the build's
words and the places of the conflict's things, of the text as it is and
under a note or a leading blank line, at its derived source's lines; and
at a conflict limit that its room's request meets as the conflict's words
ask for it, the conflict, at its places, of no limit met, in the words that
say the limit in its place. And from the program's record through the
harness to the report, as the Python's harness gave them: a refusal of
`finish`, of a port that nothing pins, with what the lowering drew and
chose, and its decide pass's point; and the StrongARM's pin 1 nm off the
grid, a LayoutError's refusal."""

from __future__ import annotations

import argparse
import os
import re
import subprocess
import sys
import unittest
from collections.abc import Callable
from pathlib import Path
from typing import Any
from unittest import mock

from google.protobuf import text_format
from python.runfiles import runfiles

from blocks.preamp.preamp_pb2 import PreampParameters
from framework_tests.private import stick_draw_report as report
from framework_tests.private import stick_layouts
from ledare import block as block_lib
from ledare import units
from ledare.circuit import circuit_pb2
from ledare.layout.draw_failure_pb2 import DrawFailure
from ledare.layout.drawers import diagram_drawer
from ledare.layout.routing.derived_gaps import points_unlike
from ledare.layout.routing.lowering.metric import ConstraintError, WorkLimit
from ledare.layout.routing.lowering.results import Limits
from ledare.layout.stick import diagram
from ledare.layout.stick.choices_pb2 import DiagramChoices
from ledare.layout.stick.search import draw_report_pb2 as pb
from ledare.pdk import testing as pdk_testing
from ledare.runfiles import own_path

PREAMP = block_lib.load("//blocks/preamp:preamp")
preamp = PREAMP.generator

ARGS = argparse.Namespace()


def _located(path: str) -> str:
    files = runfiles.Create()
    assert files is not None
    found = files.Rlocation(path)
    assert found is not None, path
    return found


def _draw(
    diagram: Path, *, check: bool = False, limits: Limits | None = None
) -> pb.DrawReport:
    """The report of the voltage divider drawn from `diagram`, DRC and LVS
    asked for where `check`, at `limits`, a build's where None."""
    tools = (Path(_located(ARGS.magic)), Path(_located(ARGS.netgen))) if check else None
    return report.draw(
        "voltage_divider",
        "voltage_divider",
        "gf180mcuD",
        diagram,
        lambda path: _located(own_path(f"{path}")),
        tools=tools,
        limits=limits,
    )


def _saved(text: str, name: str) -> Path:
    """`text` saved outside the source tree as `name`, in a directory of its
    own."""
    path = Path(os.environ["TEST_TMPDIR"]) / name.removesuffix(".stk") / name
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text)
    return path


def _preamp(path: Path) -> diagram_drawer.DiagramLayout:
    """The preamplifier drawn from the diagram at `path` by the build's
    steps in the test's process (`DiagramLayout`)."""
    return diagram_drawer.DiagramLayout(
        preamp,
        diagram.Diagram(
            path,
            Path(
                _located(
                    own_path(
                        "framework_tests/private/preamp_parameters_descriptors.binpb"
                    )
                )
            ),
            ("gf180mcuD",),
            "//blocks/preamp:preamp",
        ),
        diagram.Programs(
            Path(
                _located(own_path("ledare/layout/stick/expansion/stick_declarations"))
            ),
            Path(_located(own_path("ledare/layout/stick/expansion/stick_expand"))),
            Path(
                _located(own_path("ledare/layout/stick/frontend/pdk_descriptors.binpb"))
            ),
            Path(_located(own_path("ledare/layout/draw/draw"))),
        ),
    )


def _pinned_preamp(kind: str) -> Path:
    """The preamplifier's diagram with its rows pinned as near as the rules
    let them, as preamp_stick_test pins them, saved in a directory `kind`."""
    source = Path(_located(ARGS.preamp)).read_text()
    bands = ("vdd", "load", "quad1", "quad2", "tail", "vss")
    gaps = "".join(
        f"        exact_gap({a}, {b}, 0),\n" for a, b in zip(bands, bands[1:])
    )
    path = Path(os.environ["TEST_TMPDIR"]) / kind / "preamp.stk"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(
        source.replace("    statements = [\n", "    statements = [\n" + gaps, 1)
    )
    return path


def _find(edited: dict[str, Path]) -> Callable[[str], str]:
    """A report's `find` of the main repository's runfiles, but for the files
    that `edited` gives copies of, by their paths there."""

    def find(path: str) -> str:
        return str(edited[path]) if path in edited else _located(own_path(f"{path}"))

    return find


def _kept(draw: Callable[[], pb.DrawReport]) -> tuple[pb.DrawReport, Any]:
    """The report that `draw` gives, and the harness's outcome that the
    report was made of (`stick_layouts.draw`'s)."""
    outcomes: list[stick_layouts.Outcome] = []
    real = stick_layouts.draw

    def kept(*arguments: Any, **options: Any) -> stick_layouts.Outcome:
        outcome = real(*arguments, **options)
        outcomes.append(outcome)
        return outcome

    with mock.patch.object(stick_layouts, "draw", kept):
        found = draw()
    (outcome,) = outcomes
    return found, outcome


def _without_times(found: pb.DrawReport) -> pb.DrawReport:
    kept = pb.DrawReport()
    kept.CopyFrom(found)
    del kept.work.cpu[:]
    return kept


class VoltageDividerTest(unittest.TestCase):
    def test_the_program_writes_a_report_that_passes_with_drc_and_lvs(self) -> None:
        output = Path(os.environ["TEST_TMPDIR"]) / "report.txtpb"
        ran = subprocess.run(
            [
                _located(ARGS.program),
                "--block=voltage_divider",
                "--pdk=gf180mcuD",
                f"--diagram={_located(ARGS.diagram)}",
                f"--output={output}",
                "--check",
                f"--magic={ARGS.magic}",
                f"--netgen={ARGS.netgen}",
            ],
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(ran.returncode, 0, ran.stderr)
        found = text_format.Parse(output.read_text(), pb.DrawReport())
        self.assertEqual(
            (found.block, found.variant, found.pdk),
            ("voltage_divider", "voltage_divider", "gf180mcuD"),
        )
        self.assertTrue(found.outcome.passed, found.outcome.message)
        self.assertEqual(
            (
                pb.CheckResult.Name(found.outcome.drc),
                pb.CheckResult.Name(found.outcome.lvs),
            ),
            ("PASSED", "PASSED"),
        )
        # The drawing program's one run is the lowering's time, `finish`
        # within it (stick_layouts.py, `Outcome`), so no FINISH of its own.
        stages = [pb.Stage.Name(t.stage) for t in found.work.cpu]
        self.assertEqual(stages, ["PLACEMENT", "EXPANSION", "LOWERING", "DRC", "LVS"])
        self.assertGreater(found.cell.width, 0)
        self.assertEqual(found.cell.area, found.cell.width * found.cell.height)
        # The lowering's objective's levels at what it drew, each set, the
        # cell's box's sides among them. The wire
        # length adds each wire's length, none below 0, to each edge that a
        # boundary reaches, signed outward, which the bounded edges' reach
        # adds alone: so it is the reach at least.
        levels = found.objective
        for level in (
            "connections_by_one_cut",
            "line_ends",
            "box_height",
            "box_width",
            "wire_length",
            "bounded_edges",
            "choices_not_preferred",
        ):
            self.assertTrue(levels.HasField(level), level)
        self.assertGreaterEqual(levels.wire_length, levels.bounded_edges)
        # The vin and vss columns run to the cell's top and bottom edges, the
        # only sides that a boundary reaches, which bound the cell there:
        # their reach, the top's coordinate less the bottom's, is the cell's
        # height.
        self.assertEqual(levels.bounded_edges, found.cell.height)
        # The cell's box stands at or beyond each edge that a boundary
        # reaches, so its height is that reach at least.
        self.assertGreaterEqual(levels.box_height, levels.bounded_edges)
        # Its CP-SAT work: of each pass of its discovery, its pass's, and in
        # all every pass's added up, so at least theirs, as no pass spends
        # less than nothing.
        self.assertTrue(found.work.passes)
        self.assertTrue(all(p.HasField("cpsat") for p in found.work.passes))
        self.assertGreaterEqual(
            found.work.cpsat, sum(p.cpsat for p in found.work.passes)
        )
        # One frame, no tracks, and its three columns left to right.
        [frame] = found.frames
        self.assertEqual(list(frame.tracks), [])
        self.assertEqual(
            [c.label for c in frame.columns], ["vin_pin", "out_pin", "vss_pin"]
        )
        xs = [c.x for c in frame.columns]
        self.assertEqual(xs, sorted(xs))
        # What its lowering chose, in the diagram's names, as the build's
        # drawing writes it beside the cell (`name_<pdk>_choices`), which the
        # report's draw writes by the same program (`draw --choices`).
        built = text_format.Parse(
            Path(_located(ARGS.choices)).read_text(), DiagramChoices()
        )
        self.assertEqual(list(found.choices), [built])
        self.assertEqual(built.source, "voltage_divider.stk")
        self.assertTrue(built.rooms or built.orders or built.gaps, built)

    def test_a_copy_outside_the_tree_reports_alike_but_its_times(self) -> None:
        source = Path(_located(ARGS.diagram))
        copy = _saved(source.read_text(), "candidate.stk")
        first, second = _draw(source), _draw(copy)
        self.assertTrue(first.outcome.passed, first.outcome.message)
        self.assertEqual(
            (first.outcome.drc, first.outcome.lvs), (pb.NOT_RUN, pb.NOT_RUN)
        )
        self.assertEqual(_without_times(first), _without_times(second))

    def test_a_freed_draw_says_so(self) -> None:
        # The search's own mode: every track freed, of which the voltage
        # divider has none, so it draws as strictly, but its report says
        # that it was freed, which a build's never does.
        source = Path(_located(ARGS.diagram))
        strict = _draw(source)
        freed = report.draw(
            "voltage_divider",
            "voltage_divider",
            "gf180mcuD",
            source,
            lambda path: _located(own_path(f"{path}")),
            free="*",
        )
        self.assertFalse(strict.HasField("freed"))
        self.assertTrue(freed.freed.all)
        self.assertTrue(freed.outcome.passed, freed.outcome.message)
        self.assertEqual(freed.cell, strict.cell)

    def test_the_report_records_the_limits_that_it_was_lowered_at(self) -> None:
        # A build's, which a draw without limits solves at; a tool's raised
        # ones, which draw the same cell; and a work limit far below a
        # build's, which the lowering meets, its failure naming the limits.
        source = Path(_located(ARGS.diagram))
        build = _draw(source)
        raised = _draw(source, limits=Limits(100.0, 200_000, 400.0))
        self.assertEqual(
            build.limits, pb.Limits(work=50.0, conflicts=100_000, budget=200.0)
        )
        self.assertEqual(
            raised.limits, pb.Limits(work=100.0, conflicts=200_000, budget=400.0)
        )
        self.assertTrue(raised.outcome.passed, raised.outcome.message)
        self.assertEqual(raised.cell, build.cell)
        low = _draw(source, limits=Limits(1e-9, 100_000, 110.0))
        self.assertFalse(low.outcome.passed)
        self.assertEqual(low.outcome.stage, pb.LOWERING)
        self.assertEqual(pb.FailureKind.Name(low.outcome.kind), "WORK_LIMIT")
        self.assertEqual(low.outcome.limit_met.WhichOneof("limit"), "work")
        self.assertEqual(low.outcome.limit_met.work, 1e-9)
        self.assertEqual(
            low.limits, pb.Limits(work=1e-9, conflicts=100_000, budget=110.0)
        )

    def test_a_work_limit_lists_what_its_pass_left_open_at_its_places(self) -> None:
        # At limits that stop its decide pass: its words, which count what
        # the pass left open, then each pair whose order it left open, its
        # two items at their places, and each choice of vias' cuts by its
        # group's first via, said to stand for its group, as the build's
        # error says them; and the report holds each of those places.
        found = _draw(Path(_located(ARGS.diagram)), limits=Limits(0.001, 1000, 0.05))
        self.assertEqual(pb.FailureKind.Name(found.outcome.kind), "WORK_LIMIT")
        self.assertEqual(found.outcome.limit_met.lowering_pass, "decide")
        said = found.outcome.message
        orders = re.search(r"left open (\d+) order choices?", said)
        rooms = re.search(r"(\d+) choices? of vias' cuts", said)
        assert orders is not None and rooms is not None, said
        lead = "the most pairs first:\n"
        self.assertIn(lead, said)
        # The advice comes before the long lists: what shrinks the solve in
        # its words, where what a drawing chose is in the first note.
        self.assertIn("to shrink the solve, ", said)
        choices_at = said.index("_choices`, with the statement that states each")
        self.assertLess(said.index("to shrink the solve, "), choices_at)
        self.assertLess(choices_at, said.index(lead))
        listed = said.split(lead, 1)[1].split("\nThe choices of vias' cuts", 1)[0]
        pairs = [line for line in listed.splitlines() if line.startswith("    ")]
        self.assertEqual(len(pairs), int(orders[1]), listed)
        for pair in pairs:
            self.assertEqual(pair.count(" (voltage_divider.stk:"), 2, pair)
        (choices,) = re.findall(
            r"The choices of vias' cuts that it left open, each named by the first "
            r"via of its group, which stands for the vias that choose their cuts "
            r"with it: (.*)\.\n",
            said,
        )
        self.assertEqual(
            choices.count(" (voltage_divider.stk:"), int(rooms[1]), choices
        )
        self.assertIn("\nWhere the diagram writes them:\nvoltage_divider.stk:", said)
        text = Path(_located(ARGS.diagram)).read_text().encode()
        self.assertTrue(found.outcome.places)
        for place in found.outcome.places:
            line = text[: place.start].count(b"\n") + 1
            column = len(
                text[text.rfind(b"\n", 0, place.start) + 1 : place.start].decode()
            )
            self.assertEqual((place.line, place.column), (line, column + 1), place)
            self.assertIn(
                f"{place.name} (voltage_divider.stk:{place.line}:{place.column})", said
            )
            self.assertIn(
                f"voltage_divider.stk:{place.line}:{place.column}: {place.name}: "
                f"{place.what}\n",
                said,
            )

    def test_a_conflict_holds_the_builds_words_and_its_places(self) -> None:
        # The preamplifier's rows pinned as near as the rules let them, as
        # preamp_stick_test pins them: the report's conflict says what the
        # build's draw step says of the same text, its things at their
        # places, the ground tap's rail among them, which only the
        # lowering's order completion names, and holds each place. Of the
        # text as it is, which is its own derived source, at the diagram's
        # lines; and of the text under a note, or with a leading blank line,
        # which the formatter would remove, whose derived source is `layout`
        # (decisions/routing.md, "A step of a diagram's build names the
        # diagram's file only at its own lines: ..."), at its lines, never
        # the file's, as the build says.
        source = Path(_located(ARGS.preamp)).read_text()
        bands = ("vdd", "load", "quad1", "quad2", "tail", "vss")
        gaps = "".join(
            f"        exact_gap({a}, {b}, 0),\n" for a, b in zip(bands, bands[1:])
        )
        pinned = source.replace(
            "    statements = [\n", "    statements = [\n" + gaps, 1
        )
        header, body = pinned.split("\n\n", 1)
        for kind, text, named, rail_line in (
            ("canonical", pinned, "preamp.stk", 107),
            ("noted", f'{header}\n\n"""A note."""\n\n{body}', "layout", 104),
            ("blank", "\n" + pinned, "layout", 104),
        ):
            with self.subTest(kind=kind):
                path = Path(os.environ["TEST_TMPDIR"]) / kind / "preamp.stk"
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(text)
                found = report.draw(
                    "preamp",
                    "preamp",
                    "gf180mcuD",
                    path,
                    lambda file: _located(own_path(f"{file}")),
                )
                self.assertEqual(pb.FailureKind.Name(found.outcome.kind), "CONFLICT")
                # The drawing program's refusal, in the words of the
                # Python's ConstraintError, which the report draws by.
                with self.assertRaises(diagram_drawer.DrawingRefused) as raised:
                    _preamp(path).draw(
                        PREAMP.parameters("gf180mcuD", PreampParameters),
                        pdk_testing.load("gf180mcuD"),
                    )
                self.assertEqual(
                    found.outcome.message, f"ConstraintError: {raised.exception}"
                )
                self.assertIn(
                    f"native.vss.rail ({named}:{rail_line}:17)", found.outcome.message
                )
                if named != "preamp.stk":
                    self.assertNotIn("preamp.stk:", found.outcome.message)
                places = [(p.name, p.line, p.column) for p in found.outcome.places]
                self.assertIn(("native.vss.rail", rail_line, 17), places)
                for name, line, column in places:
                    self.assertIn(
                        f"{name} ({named}:{line}:{column})", found.outcome.message
                    )

    def test_a_rooms_work_limit_is_the_conflicts_at_its_places(self) -> None:
        # The preamplifier pinned so, at a tiny deterministic work limit, which
        # the room's request meets as the conflict's words ask for it: the
        # program's record holds the conflict as its failure and the limit
        # apart (`room_limit`), as the Python's ConstraintError held them;
        # and the report a CONFLICT, at the conflict's places, of no limit
        # met, in the words of that ConstraintError, which say the limit in
        # the conflict's place, all as the Python's harness gave them (Sol's
        # Commit 40db0c9a9 and its re-check).
        path = _pinned_preamp("room_limit")
        limits = Limits(0.005, 100_000, 110.0)
        found = report.draw(
            "preamp",
            "preamp",
            "gf180mcuD",
            path,
            lambda file: _located(own_path(f"{file}")),
            limits=limits,
        )
        self.assertEqual(pb.FailureKind.Name(found.outcome.kind), "CONFLICT")
        self.assertFalse(found.outcome.HasField("limit_met"))
        self.assertTrue(
            found.outcome.message.startswith(
                "ConstraintError: the room's metric solve"
            ),
            found.outcome.message,
        )
        self.assertIn(
            "reached its work limit, 0.005 of CP-SAT's deterministic units",
            found.outcome.message,
        )
        places = [(p.name, p.line, p.column) for p in found.outcome.places]
        self.assertIn(("native.vss.rail", 107, 17), places)
        with self.assertRaises(diagram_drawer.DrawingRefused) as raised:
            _preamp(path).drawn(
                PREAMP.parameters("gf180mcuD", PreampParameters),
                pdk_testing.load("gf180mcuD"),
                limits=limits,
            )
        self.assertIsInstance(raised.exception.lowering, ConstraintError)
        self.assertIsInstance(raised.exception.room_limit, WorkLimit)
        self.assertEqual(found.outcome.message, f"ConstraintError: {raised.exception}")

    def test_a_refusal_of_finish_keeps_what_its_lowering_drew(self) -> None:
        # The voltage divider's circuit given a device that nothing draws, which
        # the lowering leaves and `finish` refuses: the program's record at
        # FINISH, of no class; the harness at `finish`, in the words of the
        # Python's LayoutError, with what the lowering drew and chose, which
        # the check test holds to its decide pass's point (`decided`, of
        # `points_unlike`); and the report of no kind, with the lowering's
        # objective, its work and its choices, and no cell, which the
        # program writes none of (commit 40db0c9a9 and its re-check).
        name = (
            "blocks/voltage_divider/voltage_divider_gf180mcuD_schematic_circuit.binpb"
        )
        package = circuit_pb2.Package.FromString(
            Path(_located(own_path(f"{name}"))).read_bytes()
        )
        top = next(m for m in package.modules if m.name == package.top)
        extra = top.netlist.devices.add()
        extra.CopyFrom(top.netlist.devices[0])
        extra.name = "R_extra"
        edited = Path(os.environ["TEST_TMPDIR"]) / "undrawn" / "circuit.binpb"
        edited.parent.mkdir(parents=True, exist_ok=True)
        edited.write_bytes(package.SerializeToString())
        found, outcome = _kept(
            lambda: report.draw(
                "voltage_divider",
                "voltage_divider",
                "gf180mcuD",
                Path(_located(ARGS.diagram)),
                _find({name: edited}),
            )
        )
        refused = outcome.error
        assert isinstance(refused, diagram_drawer.DrawingRefused), refused
        self.assertEqual(
            (refused.stage, refused.refusal_class), (DrawFailure.FINISH, "")
        )
        self.assertEqual(outcome.stage, "finish")
        self.assertTrue(outcome.failure.startswith("LayoutError: "), outcome.failure)
        self.assertIn(
            "R_extra has 1 devices in the schematic but 0 in the layout",
            outcome.failure,
        )
        assert outcome.lowered is not None
        # The decide pass's point, which `points_unlike` skips a drawing
        # without, so that an empty result holds it (Sol's re-check of
        # 1c597d252).
        self.assertIsNotNone(outcome.lowered.decided)
        self.assertFalse(points_unlike([outcome.lowered]))
        self.assertIsNotNone(outcome.choices)
        self.assertIsNone(outcome.layout)
        self.assertEqual(found.outcome.stage, pb.FINISH)
        self.assertEqual(found.outcome.kind, pb.FAILURE_KIND_UNSPECIFIED)
        self.assertEqual(found.outcome.message, outcome.failure)
        self.assertTrue(found.HasField("objective"))
        self.assertGreater(found.work.cpsat, 0)
        self.assertEqual(len(found.choices), 1)
        self.assertFalse(found.HasField("cell"))

    def test_an_input_offset_off_the_grid_is_a_lowering_conflict(self) -> None:
        # The StrongARM's `input_offset` 1 nm off gf180mcuD's grid, which its
        # diagram's `line_at` hands the lowering as a bound line: refused at
        # lowering as a grid conflict (`Held::OffGrid`).
        name = "blocks/strongarm/strongarm_gf180mcuD_parameters.binpb"
        variant = stick_layouts.Variant(
            "strongarm", "strongarm", "gf180mcuD", "", "", "", "", "", ""
        )
        parameters = type(stick_layouts.parameters(variant)).FromString(
            Path(_located(own_path(f"{name}"))).read_bytes()
        )
        parameters.input_offset.nm = units.length_nm(parameters.input_offset) + 1
        edited = Path(os.environ["TEST_TMPDIR"]) / "off_grid" / "parameters.binpb"
        edited.parent.mkdir(parents=True, exist_ok=True)
        edited.write_bytes(parameters.SerializeToString())
        found, outcome = _kept(
            lambda: report.draw(
                "strongarm",
                "strongarm",
                "gf180mcuD",
                Path(_located(ARGS.strongarm)),
                _find({name: edited}),
            )
        )
        refused = outcome.error
        assert isinstance(refused, ConstraintError), refused
        self.assertEqual(found.outcome.stage, pb.LOWERING)
        self.assertEqual(pb.FailureKind.Name(found.outcome.kind), "CONFLICT")
        self.assertIn('landmark("inp")', found.outcome.message)
        self.assertIn("grid", found.outcome.message)

    def test_a_lowering_layout_error_is_a_refusal(self) -> None:
        # Populating the deprecated `ledare.EdgePin` field against a checked
        # interface diagram without `pins_at` is refused at lowering as a
        # LayoutError (`REFUSED`, empty `refusal_class`).
        name = "blocks/strongarm/strongarm_gf180mcuD_parameters.binpb"
        variant = stick_layouts.Variant(
            "strongarm", "strongarm", "gf180mcuD", "", "", "", "", "", ""
        )
        parameters = type(stick_layouts.parameters(variant)).FromString(
            Path(_located(own_path(f"{name}"))).read_bytes()
        )
        (field,) = (
            f.name
            for f in parameters.DESCRIPTOR.fields
            if f.is_repeated
            and f.message_type is not None
            and f.message_type.full_name == "ledare.EdgePin"
        )
        pin = getattr(parameters, field).add()
        pin.port = "inp"
        pin.at.nm = -590
        edited = Path(os.environ["TEST_TMPDIR"]) / "legacy_pin" / "parameters.binpb"
        edited.parent.mkdir(parents=True, exist_ok=True)
        edited.write_bytes(parameters.SerializeToString())
        found, outcome = _kept(
            lambda: report.draw(
                "strongarm",
                "strongarm",
                "gf180mcuD",
                Path(_located(ARGS.strongarm)),
                _find({name: edited}),
            )
        )
        refused = outcome.error
        assert isinstance(refused, diagram_drawer.DrawingRefused), refused
        self.assertEqual(
            (refused.stage, refused.refusal_class), (DrawFailure.LOWERING, "")
        )
        self.assertEqual(found.outcome.stage, pb.LOWERING)
        self.assertEqual(pb.FailureKind.Name(found.outcome.kind), "REFUSED")
        self.assertTrue(
            found.outcome.message.startswith("LayoutError: "),
            found.outcome.message,
        )

    def test_a_copy_that_doesnt_check_reports_its_diagnostics(self) -> None:
        source = Path(_located(ARGS.diagram)).read_text()
        broken = source.replace(
            'vin_pin := column("vin"', 'vin_pin := column("nowhere"'
        )
        first = _draw(_saved(broken, "candidate-a.stk"), check=True)
        second = _draw(_saved(broken, "candidate-b.stk"), check=True)
        self.assertFalse(first.outcome.passed)
        self.assertEqual(first.outcome.stage, pb.DECLARATIONS)
        self.assertIn('"nowhere"', first.outcome.message)
        self.assertIn("voltage_divider.stk:", first.outcome.message)
        self.assertEqual(list(first.frames), [])
        # DRC and LVS were asked for, and didn't run.
        self.assertEqual(
            (first.outcome.drc, first.outcome.lvs), (pb.NOT_RUN, pb.NOT_RUN)
        )
        # The given file's name is in no part of the report.
        self.assertEqual(_without_times(first), _without_times(second))


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    for flag in (
        "--program",
        "--diagram",
        "--choices",
        "--preamp",
        "--strongarm",
        "--magic",
        "--netgen",
    ):
        parser.add_argument(flag, required=True)
    ARGS, rest = parser.parse_known_args()
    unittest.main(argv=[sys.argv[0], *rest])
