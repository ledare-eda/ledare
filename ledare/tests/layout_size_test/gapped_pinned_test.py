# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The sweep's variant of gapped.stk's transistor whose layout can't be drawn,
its gap between the tap's rail and the row pinned at none
(`gapped_pinned_zero_gap`):

- drawn in the test's process from its diagram at the variant's own
  parameters, as a tool draws a diagram (diagram_drawer.py,
  `DiagramLayout`), with the build's programs, it is refused for the gap
  that the diagram pins, which leaves no room for the drain's track, as its
  layout action is;
- its spec check before layout, the variant's own, which `_block_checks`
  declares with no layout, builds, and passes as its spec test reads it,
  leaving exactly the area's test, with its label, to the check after
  layout (decisions/specs.md, "A spec check before layout reads none of the
  block's layout, ...").

    gapped_pinned_test --diagram=<rlocation> --descriptors=<rlocation>
        --parameters=<rlocation> --arguments=<rlocation>
        --stick-declarations=<rlocation> --stick-expand=<rlocation>
        --pdk-descriptors=<rlocation> --draw=<rlocation>
        --reports <rlocation> ...
"""

from __future__ import annotations

import argparse
import contextlib
import io
import sys
import unittest
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from ledare import block as block_lib
from ledare.layout.drawers import diagram_drawer
from ledare.layout.errors import LayoutError
from ledare.layout.stick import diagram
from ledare.pdk import testing as pdk_testing
from ledare.spec import reading, spec_report_pb2
from ledare.tests.pdk_parameters_pb2 import GappedParameters

_BLOCK = "//ledare/tests/layout_size_test:gapped"
_PDK = "gf180mcuD"


class _Files:
    """The test's files, from its arguments."""

    diagram: Path
    descriptors: Path
    parameters: Path
    arguments: str
    programs: diagram.Programs
    reports: list[Path]


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


class GappedPinnedTest(unittest.TestCase):
    def test_its_layout_cant_be_drawn(self) -> None:
        """At the variant's parameters, a gap of none, the diagram's pinned
        gap leaves the drain's track no room: refused, naming the statement
        and the room that it would take."""
        parameters = GappedParameters.FromString(_Files.parameters.read_bytes())
        self.assertEqual(parameters.gap.nm, 0)
        layout = diagram_drawer.DiagramLayout(
            block_lib.load(_BLOCK).generator,
            diagram.Diagram(_Files.diagram, _Files.descriptors, (_PDK,), _BLOCK),
            _Files.programs,
        )
        with self.assertRaises(LayoutError) as refused:
            layout.draw(parameters, pdk_testing.load(_PDK))
        words = str(refused.exception)
        self.assertIn(
            "More room between the rows would let them all hold, at the least "
            "these, which the diagram pins nearer:",
            words,
        )
        self.assertIn(
            "exact_gap(s_rail, m1, p().gap): 515 nm at the least (placed 160)", words
        )

    def test_its_check_before_layout_passes_leaving_the_area(self) -> None:
        """Its reports leave `test_area`, whose expectation is `area`, to the
        check after layout, and record no measurement and no error; its spec
        test, which reads them, passes, saying so."""
        reports = [
            text_format.Parse(path.read_text(), spec_report_pb2.SpecReport())
            for path in _Files.reports
        ]
        self.assertTrue(reports)
        for report in reports:
            self.assertEqual(report.netlist, spec_report_pb2.SpecReport.SCHEMATIC)
            self.assertEqual(
                [(left.test, list(left.labels)) for left in report.left_to_layout],
                [("test_area", ["area"])],
            )
            self.assertEqual(list(report.measurements), [])
            self.assertEqual(list(report.errors), [])
        printed = io.StringIO()
        with contextlib.redirect_stdout(printed):
            code = reading.main(["@" + _Files.arguments])
        self.assertEqual(code, 0, printed.getvalue())
        self.assertIn(
            "UNCHECKED test_area needs the drawn layout, which a check before "
            "layout doesn't read: it reads the drawn cell's size, layout().area "
            "or layout().width",
            printed.getvalue(),
        )


def main(argv: list[str]) -> None:
    p = argparse.ArgumentParser()
    p.add_argument("--diagram", required=True)
    p.add_argument("--descriptors", required=True)
    p.add_argument("--parameters", required=True)
    p.add_argument("--arguments", required=True)
    p.add_argument("--stick-declarations", required=True)
    p.add_argument("--stick-expand", required=True)
    p.add_argument("--pdk-descriptors", required=True)
    p.add_argument("--draw", required=True)
    p.add_argument("--reports", nargs="+", required=True)
    args, rest = p.parse_known_args(argv[1:])
    _Files.diagram = _runfile(args.diagram)
    _Files.descriptors = _runfile(args.descriptors)
    _Files.parameters = _runfile(args.parameters)
    _Files.arguments = args.arguments
    _Files.programs = diagram.Programs(
        _runfile(args.stick_declarations),
        _runfile(args.stick_expand),
        _runfile(args.pdk_descriptors),
        _runfile(args.draw),
    )
    _Files.reports = [_runfile(report) for report in args.reports]
    unittest.main(argv=[argv[0], *rest])


if __name__ == "__main__":
    main(sys.argv)
