# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests DRC's adapter, the Rust program `drc_adapt` that the action runs
after the package's run of its decks (adapter.rs), through drc_check.py: a
report's guideline findings kept apart from its rules, with the provenance of
each landing's conductor; an error as Python raised it; and the run's native
databases published in Ledare's names, Ledare's `drc.lyrdb` the package's
`klayout_drc.lyrdb`, compared on a layout with violations. Each landing's
provenance is held case by case in adapter_tests.rs."""

from __future__ import annotations

import contextlib
import io
import os
import tempfile
import unittest
from pathlib import Path

import gdstk
from google.protobuf.message import DecodeError

from ledare.layout import cell_pb2
from ledare.signoff import programs
from ledare.signoff.drc import klayout_report
from ledare.toolbox.drc import drc_check
from third_party.drc import check, report_pb2, rules_pb2
from third_party.drc.resources import locate
from third_party.drc.sky130A import pdk_resources as sky130_drc


def _landing(x1: int = 260) -> report_pb2.Violation:
    return report_pb2.Violation(
        places=[
            report_pb2.Place(
                cell="top",
                bounds_nm=report_pb2.Rect(x0=0, y0=0, x1=x1, y1=260),
            )
        ]
    )


class AdaptTest(unittest.TestCase):
    def test_report_keeps_guidelines_and_provenance_separate(self) -> None:
        package = report_pb2.Report(cell="top", pdk="gf180mcuD", guideline_findings=1)
        deck = package.decks.add()
        deck.configuration.id = "guidelines"
        output = deck.rules.add(name="DMF.5_Via1_Metal1", kind=rules_pb2.guideline)
        output.violations.add().CopyFrom(_landing(261))
        cells = cell_pb2.Library(
            top="top",
            cells=[
                cell_pb2.Cell(
                    name="top",
                    geometry=cell_pb2.Geometry(
                        shapes=[
                            cell_pb2.Shape(
                                layer="m1",
                                rect=cell_pb2.Rect(x0=0, y0=0, x1=260, y1=260),
                                source=cell_pb2.Shape.GENERATED,
                            )
                        ]
                    ),
                )
            ],
        )
        found = drc_check.adapt(package, cells)
        self.assertEqual(found.violations, 0)
        self.assertEqual(found.guideline_findings, 1)
        self.assertEqual(list(found.guidelines), list(package.decks[0].rules))
        self.assertEqual(
            [origin.source for origin in found.guideline_origins],
            [cell_pb2.Shape.GENERATED],
        )
        # Without the cells, no landing's provenance is known.
        alone = drc_check.adapt(package)
        self.assertEqual(
            [origin.source for origin in alone.guideline_origins],
            [cell_pb2.Shape.UNKNOWN],
        )

    def test_an_error_crosses_as_python_raised_it(self) -> None:
        package = report_pb2.Report(cell="top", pdk="gf180mcuD")
        package.decks.add().configuration.id = "mystery"
        with self.assertRaises(ValueError) as raised:
            drc_check.adapt(package)
        self.assertEqual(str(raised.exception), "unknown DRC deck id: mystery")
        # Cells whose bytes don't decode, as `Library.FromString` refused them.
        with self.assertRaises(DecodeError) as undecoded:
            drc_check.adapt(report_pb2.Report(), b"\x0a")
        self.assertEqual(
            str(undecoded.exception), "Error parsing message with type 'ledare.Library'"
        )


class DatabasesTest(unittest.TestCase):
    def test_ledare_s_databases_are_the_package_s(self) -> None:
        """A wire too narrow, run as the action runs it: the package's
        program, then the adapter, whose `drc.lyrdb` is the package's
        `klayout_drc.lyrdb`, its findings the same, and each other database
        under its own name."""
        where = Path(tempfile.mkdtemp(dir=os.environ.get("TEST_TMPDIR")))
        library = gdstk.Library()
        library.new_cell("narrow").add(
            gdstk.rectangle((0, 0), (0.1, 2), layer=68, datatype=20)
        )
        gds = where / "narrow.gds"
        library.write_gds(str(gds))
        run, run_files = where / "run.binpb", where / "run_files"
        with contextlib.redirect_stdout(io.StringIO()):
            status = check.main(
                [
                    f"--config={locate(sky130_drc.PATHS['config'])}",
                    f"--output-kinds={locate(sky130_drc.PATHS['output_kinds'])}",
                    f"--pdk-root={sky130_drc.pdk_root()}",
                    f"--package-root={sky130_drc.package_root()}",
                    f"--gds={gds}",
                    f"--report={run}",
                    f"--files={run_files}",
                ]
            )
        self.assertEqual(status, 0)
        files = where / "files"
        programs.run(
            drc_check.ADAPTER,
            [
                f"--report={run}",
                f"--drc={where / 'drc.binpb'}",
                f"--run-files={run_files}",
                f"--files={files}",
            ],
            {},
            [],
        )
        package = run_files / "klayout_drc.lyrdb"
        ledare = files / "drc.lyrdb"
        self.assertEqual(ledare.read_bytes(), package.read_bytes())
        self.assertEqual(
            klayout_report.read_klayout_categories(ledare),
            klayout_report.read_klayout_categories(package),
        )
        found = report_pb2.Report.FromString(run.read_bytes())
        self.assertGreater(found.violations, 0)
        published = sorted(p.name for p in files.iterdir())
        expected = sorted(
            "drc.lyrdb" if p.name == "klayout_drc.lyrdb" else p.name
            for p in run_files.iterdir()
        )
        self.assertEqual(published, expected)
        for name in published:
            source = "klayout_drc.lyrdb" if name == "drc.lyrdb" else name
            self.assertEqual(
                (files / name).read_bytes(), (run_files / source).read_bytes()
            )


if __name__ == "__main__":
    unittest.main()
