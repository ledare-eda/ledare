"""The draw report's program's own functions, without a block
(stick_draw_report.py): the kind of each failure that a lowering raises, as
the lowering's own message gives it; where the tracks and columns of the
expansion's index stand by the points that a lowering placed; the report's
text, which reads back as itself; and that its blocks' PDKs, declared
variants and undrawn variants are the BUILD file's, which the test's
arguments give, `--pdks=block:pdk,pdk`, `--variants=block:name,name` and
`--undrawn=block:pdk` each."""

from __future__ import annotations

import argparse
import sys
import unittest

from google.protobuf import text_format

from ic.framework_tests import stick_draw_report as report
from ic.framework_tests.stick_layouts import LoweringOverrun
from ic.ledare.layout.errors import LayoutError
from ic.ledare.layout.routing.lowering.metric import (
    Fault,
    OutOfBudget,
    UnspecifiedGeometry,
    WorkLimit,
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
            (WorkLimit("the solve's work limit"), pb.WORK_LIMIT),
            (OutOfBudget("the budget"), pb.OUT_OF_BUDGET),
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
