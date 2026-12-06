# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The draw report's program's own functions, without a block
(stick_draw_report.py): the kind of each failure that a lowering raises, as
the lowering's own message gives it; the limits that the lowering solved
at, which the report records, of what it drew and of its failure, and the
limit that a failure met; where the tracks and columns of the expansion's
index stand by the points that a lowering placed; the places of a located
failure's names as records; the lowering's
objective's levels and its passes' work as the report holds them; the
report's text, which reads back as itself, and its file, written through
a new file and never through a link; `--limits`, read and handed to
the draw, or refused; and that its blocks' PDKs, declared variants and
undrawn variants are the BUILD file's, which the test's arguments give,
`--pdks=block:pdk,pdk`, `--variants=block:name,name` and
`--undrawn=block:pdk` each."""

from __future__ import annotations

import argparse
import inspect
import os
import sys
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from typing import Any, cast
from unittest import mock

from google.protobuf import text_format

from framework_tests.private import stick_draw_report as report
from framework_tests.private import stick_layouts
from ledare.layout.draw_failure_pb2 import DrawFailure
from ledare.layout.drawers import diagram_drawer
from ledare.layout.errors import LayoutError
from ledare.layout.routing.lowering.failures import Limit
from ledare.layout.routing.lowering.metric import (
    Fault,
    OutOfBudget,
    UnspecifiedGeometry,
    WorkLimit,
)
from ledare.layout.routing.lowering.results import (
    Candidates,
    Discovery,
    Drawn,
    Found,
    Limits,
    Objective,
    PassWork,
    Work,
)
from ledare.layout.stick import choices_pb2, diagram
from ledare.layout.stick.expansion import expansion_pb2
from ledare.layout.stick.search import draw_report_pb2 as pb

# The test's arguments: each diagram's block's PDKs, as the BUILD file
# gives them.
GIVEN: dict[str, tuple[str, ...]] = {}
# Its declared variants, and those that its diagram isn't of.
VARIANTS: dict[str, tuple[str, ...]] = {}
UNDRAWN: set[tuple[str, str]] = set()


class FailureKindTest(unittest.TestCase):
    def test_each_failure_is_of_the_lowerings_kind(self) -> None:
        cases: list[tuple[BaseException | None, int]] = [
            (
                WorkLimit("decide", "the wire length", Limit("work", 10.0), ()),
                pb.WORK_LIMIT,
            ),
            (OutOfBudget("decide", "", Limit("budget", 110.0), ()), pb.OUT_OF_BUDGET),
            (
                WorkLimit("draw", "the wire length", Limit("conflicts", 100_000), ()),
                pb.CONFLICT_LIMIT,
            ),
            (LayoutError("a statement refused"), pb.REFUSED),
            (UnspecifiedGeometry("undetermined"), pb.UNDETERMINED),
            (Fault("the solver's"), pb.FAULT),
            # A bug's, which no failure of the lowering's is.
            (ValueError("a bug"), pb.FAILURE_KIND_UNSPECIFIED),
            (None, pb.FAILURE_KIND_UNSPECIFIED),
        ]
        for error, kind in cases:
            with self.subTest(error=repr(error)):
                self.assertEqual(
                    pb.FailureKind.Name(report.failure_kind(error)),
                    pb.FailureKind.Name(kind),
                )

    def test_another_steps_refusal_is_of_its_pythons_class(self) -> None:
        # The drawing program's refusal of another step than the lowering's
        # own, of the kind that `failure_of` gave the class that the
        # Python's step raised it as, which its record names where it isn't
        # LayoutError (draw_failure.proto's `refusal_class`; Sol's review of
        # Commit 40db0c9a9): a LayoutError refused, a TechError invalid, any other
        # class unspecified; and the drawing stopped at the tool's
        # deadline, DEADLINE.
        for refusal_class, kind in (
            ("", pb.REFUSED),
            ("TechError", pb.INVALID),
            ("ValueError", pb.FAILURE_KIND_UNSPECIFIED),
            ("RowsError", pb.FAILURE_KIND_UNSPECIFIED),
            ("Unwritable", pb.FAILURE_KIND_UNSPECIFIED),
        ):
            with self.subTest(refusal_class=refusal_class):
                refused = diagram_drawer.DrawingRefused(
                    "refused", stage=DrawFailure.SAID, refusal_class=refusal_class
                )
                self.assertEqual(
                    pb.FailureKind.Name(report.failure_kind(refused)),
                    pb.FailureKind.Name(kind),
                )
        self.assertEqual(
            report.failure_kind(diagram_drawer.DrawingStopped(report.DEADLINE)),
            pb.DEADLINE,
        )
        # The tool's draws stopped at its deadline, which it hands the
        # harness.
        self.assertEqual(
            inspect.signature(report.draw).parameters["deadline"].default,
            report.DEADLINE,
        )


def _index() -> list[expansion_pb2.FrameIndex]:
    return [
        expansion_pb2.FrameIndex(
            label="core",
            tracks=[
                expansion_pb2.TrackIndex(
                    label="t_high",
                    wires=[
                        expansion_pb2.WireIndex(
                            name="t_high.a", net="a", layer="m2", stops=["a1", "a2"]
                        ),
                        expansion_pb2.WireIndex(
                            name="b_wire", net="b", layer="m3", stops=["b1", "b2", "b3"]
                        ),
                    ],
                ),
                # A track of which nothing stands is left out, and the gap
                # is to the next that stands.
                expansion_pb2.TrackIndex(
                    label="t_absent",
                    wires=[expansion_pb2.WireIndex(name="t_absent.c", stops=["c1"])],
                ),
                expansion_pb2.TrackIndex(
                    label="t_low",
                    wires=[
                        expansion_pb2.WireIndex(
                            name="t_low.a", net="a", layer="m2", stops=["d1", "d2"]
                        )
                    ],
                ),
            ],
            columns=[
                expansion_pb2.ColumnIndex(
                    label="col", net="a", layer="m3", nodes=["col.top", "a1", "d1"]
                ),
                expansion_pb2.ColumnIndex(label="unplaced", nodes=["nowhere"]),
            ],
        )
    ]


class FramesTest(unittest.TestCase):
    def test_tracks_and_columns_stand_where_their_nodes_do(self) -> None:
        points = {
            "a1": (100, 5000),
            "a2": (900, 5000),
            "b1": (1200, 4800),
            "b2": (2000, 4800),
            "b3": (1600, 4800),
            "d1": (100, 3000),
            "d2": (700, 3000),
            "col.top": (100, 9000),
        }
        found = report.frames(_index(), points)
        expected = pb.FrameReport(
            label="core",
            tracks=[
                pb.TrackReport(
                    label="t_high",
                    y_low=4800,
                    y_high=5000,
                    gap_below=1800,
                    wires=[
                        pb.WireReport(
                            name="t_high.a",
                            net="a",
                            layer="m2",
                            y=5000,
                            x_low=100,
                            x_high=900,
                        ),
                        pb.WireReport(
                            name="b_wire",
                            net="b",
                            layer="m3",
                            y=4800,
                            x_low=1200,
                            x_high=2000,
                        ),
                    ],
                ),
                pb.TrackReport(
                    label="t_low",
                    y_low=3000,
                    y_high=3000,
                    wires=[
                        pb.WireReport(
                            name="t_low.a",
                            net="a",
                            layer="m2",
                            y=3000,
                            x_low=100,
                            x_high=700,
                        )
                    ],
                ),
            ],
            columns=[
                pb.ColumnReport(
                    label="col", net="a", layer="m3", x=100, y_low=3000, y_high=9000
                )
            ],
        )
        self.assertEqual(
            [text_format.MessageToString(f) for f in found],
            [text_format.MessageToString(expected)],
        )
        self.assertFalse(found[0].tracks[1].HasField("gap_below"))


class LoweredTest(unittest.TestCase):
    def test_the_levels_are_the_lowerings_field_for_field(self) -> None:
        # Each level its own value, so that two read in each other's
        # places show; a side of the box that the lowering leaves None, as
        # without a box, unset, where one of 0 is set.
        found = report.objective(Objective(1, 2, 0, None, 5, -6, 7))
        self.assertEqual(
            text_format.MessageToString(found),
            text_format.MessageToString(
                pb.Objective(
                    connections_by_one_cut=1,
                    line_ends=2,
                    box_height=0,
                    wire_length=5,
                    bounded_edges=-6,
                    choices_not_preferred=7,
                )
            ),
        )
        self.assertTrue(found.HasField("box_height"))
        self.assertFalse(found.HasField("box_width"))

    def test_each_discovery_pass_has_the_work_of_its_pass(self) -> None:
        # The single-cut pass found nothing, so the discovery holds the
        # decide pass's alone, which the work matches by its pass, 0.25,
        # where its place among the work's passes would give the single-cut
        # pass's 0.5; and a pass that the work lists none of, unset.
        discovery = Discovery(
            passes=(
                Found(candidates=Candidates(), pass_="decide"),
                Found(candidates=Candidates(), pass_="room"),
            )
        )
        work = Work(
            (
                PassWork("single_cut", units=0.5),
                PassWork("decide", units=0.25),
                PassWork("draw", units=0.125),
            ),
            0.875,
        )
        found = report.passes(discovery, work)
        self.assertEqual([p.cpsat for p in found], [0.25, 0.0])
        self.assertEqual([p.HasField("cpsat") for p in found], [True, False])


class TextTest(unittest.TestCase):
    def test_the_text_names_its_message_and_reads_back(self) -> None:
        found = pb.DrawReport(block="b", variant="b", pdk="gf180mcuD")
        found.outcome.stage = pb.LOWERING
        found.outcome.kind = pb.UNPROVEN
        text = report.text_of(found)
        self.assertTrue(
            text.startswith(
                "# proto-file: ledare/layout/stick/search/draw_report.proto\n"
            )
        )
        self.assertEqual(text_format.Parse(text, pb.DrawReport()), found)


def _outcome(
    stage: str | None,
    error: BaseException | None = None,
    lowered: Drawn | None = None,
    limits: Limits | None = None,
) -> stick_layouts.Outcome:
    """An outcome of a made-up variant that stopped at `stage`, with
    `error`, what its lowering drew, `lowered`, and the limits that it
    solved at, `limits`."""
    outcome = stick_layouts.Outcome(
        stick_layouts.Variant("b", "b", "gf180mcuD", "", "", "", "", "", "")
    )
    if stage is not None:
        outcome.failed(stage, "failed", error)
    outcome.lowered = lowered
    outcome.limits = limits
    return outcome


class PlacesTest(unittest.TestCase):
    def test_a_located_failure_holds_its_places_as_records(self) -> None:
        # Each name that a lowering's failure places, as the harness's draw
        # locates it (`diagram.placed`), in its order: its name, its range,
        # its line and column and what it is.
        outcome = _outcome("lowering", WorkLimit("decide", "x", Limit("work", 1.0), ()))
        outcome.places = (
            diagram.Placed(
                "v@t", diagram.Place(40, 47, "the via where `v` joins"), 3, 9
            ),
            diagram.Placed("row.m1", diagram.Place(12, 30, "the bound of `m1`"), 2, 5),
        )
        found = report.report(outcome, "text")
        self.assertEqual(
            list(found.outcome.places),
            [
                pb.Place(
                    name="v@t",
                    start=40,
                    end=47,
                    line=3,
                    column=9,
                    what="the via where `v` joins",
                ),
                pb.Place(
                    name="row.m1",
                    start=12,
                    end=30,
                    line=2,
                    column=5,
                    what="the bound of `m1`",
                ),
            ],
        )
        # A draw that passed holds none.
        self.assertEqual(list(report.report(_outcome(None), "text").outcome.places), [])


class SolvedAtTest(unittest.TestCase):
    def test_a_failure_records_the_limits_that_it_met_them_at(self) -> None:
        # At a build's limits and at a tool's: the report holds those that
        # the program's record of the failure names (`Outcome.limits`), each
        # in its place.
        for limits in (Limits(50.0, 100_000, 200.0), Limits(1000.0, 10**7, 11000.5)):
            error = WorkLimit(
                "decide", "the wire length", Limit("work", limits.work), ()
            )
            found = report.report(_outcome("lowering", error, limits=limits), "text")
            with self.subTest(limits=limits):
                self.assertEqual(
                    found.limits,
                    pb.Limits(
                        work=limits.work,
                        conflicts=limits.conflicts,
                        budget=limits.budget,
                    ),
                )
                self.assertEqual(found.outcome.kind, pb.WORK_LIMIT)

    def test_a_drawing_names_its_limits(self) -> None:
        # Those that the drawing program was given, at which it solves.
        limits = Limits(20.0, 200_000, 220.0)
        drawn = mock.Mock(spec=Drawn)
        self.assertEqual(
            report.solved_at(_outcome(None, lowered=drawn, limits=limits)), limits
        )

    def test_a_refusal_at_finish_reports_what_its_lowering_drew(self) -> None:
        # A layout that `finish` refused, which has no cell: its objective,
        # its work and what it chose, as the program wrote them before it
        # refused, and no cell, nor a kind, as at `finish`.
        drawn = cast(
            Any,
            SimpleNamespace(
                objective=Objective(1, 2, 0, None, 5, -6, 7),
                constraints=3,
                work=Work((PassWork("decide", units=0.25),), 0.25),
                discovery=Discovery(passes=()),
                points=(),
            ),
        )
        outcome = _outcome(
            "finish", diagram_drawer.DrawingRefused("refused"), lowered=drawn
        )
        outcome.choices = choices_pb2.DiagramChoices()
        found = report.report(outcome, "text")
        self.assertEqual(found.outcome.stage, pb.FINISH)
        self.assertEqual(found.outcome.kind, pb.FAILURE_KIND_UNSPECIFIED)
        self.assertEqual(found.objective.wire_length, 5)
        self.assertEqual((found.work.constraints, found.work.cpsat), (3, 0.25))
        self.assertFalse(found.HasField("cell"))
        self.assertEqual(len(found.choices), 1)

    def test_no_lowering_names_none(self) -> None:
        # A draw that stopped before the lowering, and a lowering's error of
        # no record, as a made-up one is.
        for outcome in (
            _outcome("expansion"),
            _outcome("lowering", WorkLimit("draw", "x", Limit("work", 10.0), ())),
        ):
            with self.subTest(stage=outcome.stage, error=repr(outcome.error)):
                self.assertIsNone(report.solved_at(outcome))
                self.assertFalse(report.report(outcome, "text").HasField("limits"))


class LimitMetTest(unittest.TestCase):
    def test_the_report_holds_the_limit_met_as_the_record_does(self) -> None:
        # Each limit at its value, with the pass and the solve that met it
        # (none for the budget, which no one solve meets alone), and the
        # kind by the limit.
        cases = [
            (
                WorkLimit("decide", "the wire length", Limit("work", 1000.0), ()),
                pb.LimitMet(
                    lowering_pass="decide", what="the wire length", work=1000.0
                ),
                pb.WORK_LIMIT,
            ),
            (
                WorkLimit(
                    "single_cut",
                    "the fewest single cuts",
                    Limit("conflicts", 10**7),
                    (),
                ),
                pb.LimitMet(
                    lowering_pass="single_cut",
                    what="the fewest single cuts",
                    conflicts=10**7,
                ),
                pb.CONFLICT_LIMIT,
            ),
            (
                OutOfBudget("room", "", Limit("budget", 11000.5), ()),
                pb.LimitMet(lowering_pass="room", budget=11000.5),
                pb.OUT_OF_BUDGET,
            ),
        ]
        for error, met, kind in cases:
            with self.subTest(limit=error.limit):
                found = report.report(_outcome("lowering", error), "text")
                self.assertEqual(found.outcome.limit_met, met)
                self.assertEqual(
                    pb.FailureKind.Name(found.outcome.kind), pb.FailureKind.Name(kind)
                )

    def test_another_failure_holds_none(self) -> None:
        for error in (Fault("the solver's"), None):
            with self.subTest(error=repr(error)):
                found = report.report(_outcome("lowering", error), "text")
                self.assertFalse(found.outcome.HasField("limit_met"))


class WriteReplacingTest(unittest.TestCase):
    def test_no_link_is_written_through(self) -> None:
        # A link under the name, one under the new file's name, and a
        # dangling one: each replaced, never written through, its target
        # unchanged, as a draw's report is written in the search's work
        # directory.
        with tempfile.TemporaryDirectory() as directory:
            place = Path(directory)
            target = place / "diagram.stk"
            target.write_text("mine")
            for case in ("name", "new file", "dangling"):
                with self.subTest(case=case):
                    path = place / f"{case.replace(' ', '_')}.binpb"
                    if case == "name":
                        path.symlink_to(target)
                    elif case == "new file":
                        path.with_name(f".{path.name}.{os.getpid()}").symlink_to(target)
                    else:
                        path.symlink_to(place / "nowhere")
                    report.write_replacing(path, b"report")
                    self.assertEqual(target.read_text(), "mine")
                    self.assertFalse(path.is_symlink())
                    self.assertEqual(path.read_bytes(), b"report")
                    self.assertFalse((place / "nowhere").exists())
            self.assertEqual(
                sorted(p.name for p in place.iterdir()),
                ["dangling.binpb", "diagram.stk", "name.binpb", "new_file.binpb"],
            )


class LimitsTest(unittest.TestCase):
    def test_the_limits_read_as_work_conflicts_and_budget(self) -> None:
        # Each of the three in its place, each value its own, so that two
        # read in each other's places show.
        self.assertEqual(report.limits("20,200000,220"), Limits(20.0, 200_000, 220.0))
        self.assertEqual(report.limits("0.5,7,1e3"), Limits(0.5, 7, 1000.0))

    def test_limits_that_the_lowering_wouldnt_take_are_refused(self) -> None:
        # A work limit or a budget that isn't a positive, finite number, a
        # conflict limit that isn't a whole number from 1 to 2^63 - 1, which
        # the lowering's program refuses as a wrong command line, and other
        # than three, each refused in words that say which.
        whole = f"from 1 to {2**63 - 1}"
        for given, words in (
            ("20,200000", "'20,200000' is not WORK,CONFLICTS,BUDGET, three numbers"),
            ("1,2,3,4", "'1,2,3,4' is not WORK,CONFLICTS,BUDGET, three numbers"),
            ("0,1,1", "its work, '0', is not a positive, finite number"),
            ("-1,1,1", "its work, '-1', is not a positive, finite number"),
            ("ten,1,1", "its work, 'ten', is not a positive, finite number"),
            ("1,1,inf", "its budget, 'inf', is not a positive, finite number"),
            ("1,1,nan", "its budget, 'nan', is not a positive, finite number"),
            ("1,0,1", f"its conflicts, '0', are not a whole number {whole}"),
            ("1,1.5,1", f"its conflicts, '1.5', are not a whole number {whole}"),
            ("1,-3,1", f"its conflicts, '-3', are not a whole number {whole}"),
            (
                f"1,{2**63},1",
                f"its conflicts, '{2**63}', are not a whole number {whole}",
            ),
        ):
            with (
                self.subTest(given=given),
                self.assertRaises(argparse.ArgumentTypeError) as raised,
            ):
                report.limits(given)
            self.assertEqual(str(raised.exception), words)

    def test_the_draw_is_given_the_limits_and_a_wrong_one_is_2(self) -> None:
        # The program hands `--limits` and `--workers` to the draw, which
        # holds the lowering's solves to them, and none where left out, so
        # that the lowering solves at a build's; a value that `limits` or
        # `workers` refuses is a wrong command line, 2, before anything is
        # drawn.
        given: list[tuple[Limits | None, int | None]] = []

        def drawn(
            *arguments: Any,
            limits: Limits | None,
            workers: int | None = None,
            **options: Any,
        ) -> Any:
            given.append((limits, workers))
            return pb.DrawReport()

        common = ["--block=voltage_divider", "--pdk=gf180mcuD", "--diagram=d.stk"]
        with tempfile.TemporaryDirectory() as directory:
            output = f"--output={Path(directory, 'report.txtpb')}"
            with mock.patch.object(report, "draw", drawn):
                self.assertEqual(
                    report.main(
                        [*common, output, "--limits=20,200000,220", "--workers=4"]
                    ),
                    0,
                )
                self.assertEqual(report.main([*common, output]), 0)
                with mock.patch("sys.stderr"):
                    self.assertEqual(report.main([*common, "--limits=0,1,1"]), 2)
                    self.assertEqual(report.main([*common, "--workers=0"]), 2)
                    self.assertEqual(report.main([*common, "--workers=-2"]), 2)
        self.assertEqual(given, [(Limits(20.0, 200_000, 220.0), 4), (None, None)])

    def test_workers_parser_matches_lowerings_syntax(self) -> None:
        self.assertEqual(report.workers("1"), 1)
        self.assertEqual(report.workers("+4"), 4)
        self.assertEqual(report.workers(str(2**31 - 1)), 2**31 - 1)
        for bad in ("0", "-2", "1.5", "four", "٤", "", str(2**31)):
            with self.subTest(bad=bad):
                with self.assertRaises(argparse.ArgumentTypeError):
                    report.workers(bad)

    def test_workers_above_one_are_recorded_in_the_report(self) -> None:
        limits = Limits(10.0, 100_000, 110.0, workers=4)
        error = WorkLimit("decide", "the wire length", Limit("work", 10.0), ())
        found = report.report(_outcome("lowering", error, limits=limits), "text")
        self.assertEqual(
            found.limits,
            pb.Limits(work=10.0, conflicts=100_000, budget=110.0, workers=4),
        )


class PdksTest(unittest.TestCase):
    def test_the_blocks_pdks_are_the_build_files(self) -> None:
        self.assertEqual(report.PDKS, GIVEN)

    def test_the_blocks_variants_are_the_build_files(self) -> None:
        self.assertEqual(report.VARIANTS, VARIANTS)
        self.assertEqual(report.UNDRAWN, UNDRAWN)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--pdks", action="append", default=[])
    parser.add_argument("--variants", action="append", default=[])
    parser.add_argument("--undrawn", action="append", default=[])
    args, rest = parser.parse_known_args()
    for given in args.pdks:
        block, pdks = given.split(":")
        GIVEN[block] = tuple(pdks.split(","))
    for given in args.variants:
        block, names = given.split(":")
        VARIANTS[block] = tuple(names.split(","))
    for given in args.undrawn:
        block, pdk = given.split(":")
        UNDRAWN.add((block, pdk))
    unittest.main(argv=[sys.argv[0], *rest])
