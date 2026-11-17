"""The draw report's program's own functions, without a block
(stick_draw_report.py): the kind of each failure that a lowering raises, as
the lowering's own message gives it; where the tracks and columns of the
expansion's index stand by the points that a lowering placed; the
lowering's objective's levels and its passes' work as the report holds
them; the report's text, which reads back as itself; `--limits`, read and
handed to the draw, or refused; and that its blocks' PDKs, declared
variants and undrawn variants are the BUILD file's, which the test's
arguments give, `--pdks=block:pdk,pdk`, `--variants=block:name,name` and
`--undrawn=block:pdk` each."""

from __future__ import annotations

import argparse
import sys
import tempfile
import unittest
from pathlib import Path
from typing import Any
from unittest import mock

from google.protobuf import text_format

from ic.framework_tests import stick_draw_report as report
from ic.framework_tests.stick_layouts import LoweringOverrun
from ic.ledare.layout.errors import LayoutError
from ic.ledare.layout.routing.lowering.failures import Limit
from ic.ledare.layout.routing.lowering.metric import (
    Fault,
    OutOfBudget,
    UnspecifiedGeometry,
    WorkLimit,
)
from ic.ledare.layout.routing.lowering.results import (
    Candidates,
    Discovery,
    Found,
    Limits,
    Objective,
    PassWork,
    Work,
)
from ic.ledare.layout.stick.expansion import expansion_pb2
from ic.ledare.layout.stick.search import draw_report_pb2 as pb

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
            (LayoutError("a statement refused"), pb.REFUSED),
            (UnspecifiedGeometry("undetermined"), pb.UNDETERMINED),
            (Fault("the solver's"), pb.FAULT),
            (LoweringOverrun(), pb.DEADLINE),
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
        # places show; a span that the lowering leaves None, as without
        # frames, unset, where one of 0 is set.
        found = report.objective(Objective(1, 2, 0, None, 5, -6, 7))
        self.assertEqual(
            text_format.MessageToString(found),
            text_format.MessageToString(
                pb.Objective(
                    connections_by_one_cut=1,
                    line_ends=2,
                    rows_span_height=0,
                    wire_length=5,
                    bounded_edges=-6,
                    choices_not_preferred=7,
                )
            ),
        )
        self.assertTrue(found.HasField("rows_span_height"))
        self.assertFalse(found.HasField("rows_span_width"))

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
                "# proto-file: ic/ledare/layout/stick/search/draw_report.proto\n"
            )
        )
        self.assertEqual(text_format.Parse(text, pb.DrawReport()), found)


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
        # The program hands `--limits` to the draw, which holds the
        # lowering's solves to them, and none where it is left out, so that
        # the lowering solves at a build's; a value that `limits` refuses
        # is a wrong command line, 2, before anything is drawn.
        given: list[Limits | None] = []

        def drawn(*arguments: Any, limits: Limits | None, **options: Any) -> Any:
            given.append(limits)
            return pb.DrawReport()

        common = ["--block=voltage_divider", "--pdk=gf180mcuD", "--diagram=d.stk"]
        with tempfile.TemporaryDirectory() as directory:
            output = f"--output={Path(directory, 'report.txtpb')}"
            with mock.patch.object(report, "draw", drawn):
                self.assertEqual(
                    report.main([*common, output, "--limits=20,200000,220"]), 0
                )
                self.assertEqual(report.main([*common, output]), 0)
                with mock.patch("sys.stderr"):
                    self.assertEqual(report.main([*common, "--limits=0,1,1"]), 2)
        self.assertEqual(given, [Limits(20.0, 200_000, 220.0), None])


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
