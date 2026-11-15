"""The draw report's program on the voltage divider on gf180mcuD, the
quickest variant to draw (stick_draw_report.py): of its checked-in diagram,
run as the program, a report that every stage passes, DRC and LVS among
them, with the cell's size and its columns' places; of a copy outside the
source tree under another name, the same report but for the CPU times,
which no decision reads; and of a copy that doesn't check, saved under two
names with DRC and LVS asked for, the declarations' diagnostics, alike of
both, and neither check run."""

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
from ic.ledare.layout.stick.search import draw_report_pb2 as pb

ARGS = argparse.Namespace()


def _located(path: str) -> str:
    files = runfiles.Create()
    assert files is not None
    found = files.Rlocation(path)
    assert found is not None, path
    return found


def _draw(diagram: Path, *, check: bool = False) -> pb.DrawReport:
    """The report of the voltage divider drawn from `diagram`, DRC and LVS
    asked for where `check`."""
    tools = (Path(_located(ARGS.magic)), Path(_located(ARGS.netgen))) if check else None
    return report.draw(
        "voltage_divider",
        "voltage_divider",
        "gf180mcuD",
        diagram,
        lambda path: _located(f"_main/{path}"),
        tools=tools,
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
        # Its objective's levels are unset: the lowering returns none yet.
        self.assertTrue(found.HasField("objective"))
        self.assertFalse(found.objective.HasField("wire_length"))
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
