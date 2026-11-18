"""The draw report's program on the voltage divider on gf180mcuD, the
quickest variant to draw (stick_draw_report.py): of its checked-in diagram,
run as the program, a report that every stage passes, DRC and LVS among
them, with the cell's size, the lowering's objective's levels and its
CP-SAT work, and its columns' places; of a copy outside the
source tree under another name, the same report but for the CPU times,
which no decision reads; the limits that the lowering solved at, a build's,
a tool's raised ones, and those below that it met, with its failure; and of
a copy that doesn't check, saved under two names with DRC and LVS asked for,
the declarations' diagnostics, alike of both, and neither check run."""

from __future__ import annotations

import argparse
import os
import subprocess
import sys
import unittest
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from ic.framework_tests import stick_draw_report as report
from ic.ledare.layout.routing.lowering.results import Limits
from ic.ledare.layout.stick.search import draw_report_pb2 as pb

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
        lambda path: _located(f"_main/{path}"),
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
        stages = [pb.Stage.Name(t.stage) for t in found.work.cpu]
        self.assertEqual(
            stages, ["PLACEMENT", "EXPANSION", "LOWERING", "FINISH", "DRC", "LVS"]
        )
        self.assertGreater(found.cell.width, 0)
        self.assertEqual(found.cell.area, found.cell.width * found.cell.height)
        # The lowering's objective's levels at what it drew, each set, the
        # rows' span among them, as the chain is a native row. The wire
        # length adds each wire's length, none below 0, to each edge that a
        # boundary reaches, signed outward, which the bounded edges' reach
        # adds alone: so it is the reach at least.
        levels = found.objective
        for level in (
            "connections_by_one_cut",
            "line_ends",
            "rows_span_height",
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
        # The chain's row stands within the cell; a layout of one frame is
        # `place_rows`'s, of no frames side by side, so no span in width.
        self.assertLessEqual(levels.rows_span_height, found.cell.height)
        self.assertFalse(levels.HasField("rows_span_width"))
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
            lambda path: _located(f"_main/{path}"),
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
        raised = _draw(source, limits=Limits(20.0, 200_000, 220.0))
        self.assertEqual(
            build.limits, pb.Limits(work=10.0, conflicts=100_000, budget=110.0)
        )
        self.assertEqual(
            raised.limits, pb.Limits(work=20.0, conflicts=200_000, budget=220.0)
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
    for flag in ("--program", "--diagram", "--magic", "--netgen"):
        parser.add_argument(flag, required=True)
    ARGS, rest = parser.parse_known_args()
    unittest.main(argv=[sys.argv[0], *rest])
