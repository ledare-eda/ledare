# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Tests check.py's command line: the cell that it checks, without `--top`
the GDS's one top cell; and a GDS of no top cell or of several refused, with
status 2 and no report, before any deck runs, a named top among several by
the runner, as the decks check a GDS of one top cell."""

from __future__ import annotations

import contextlib
import io
import os
import tempfile
import unittest
from collections.abc import Sequence
from pathlib import Path
from unittest import mock

import gdstk

from third_party.drc import check as drc_check
from third_party.drc import report_pb2


def _gds(where: Path, tops: list[str], children: Sequence[str] = ()) -> Path:
    """A GDS of `tops`, each placing `children`, its cells metal only, but a
    top named `*_empty`, which has nothing."""
    library = gdstk.Library()
    made = {}
    for name in children:
        made[name] = library.new_cell(name)
        made[name].add(gdstk.rectangle((0, 0), (1, 1), layer=68, datatype=20))
    for name in tops:
        cell = library.new_cell(name)
        if name.endswith("_empty"):
            continue
        cell.add(gdstk.rectangle((0, 0), (1, 1), layer=68, datatype=20))
        for child in children:
            cell.add(gdstk.Reference(made[child]))
    path = where / "layout.gds"
    library.write_gds(str(path))
    return path


class InferredTest(unittest.TestCase):
    """The GDS's one top cell, where none is named, the decks' run stood in
    for, as action_of_its_top_test runs the decks themselves."""

    def test_the_gds_s_one_top_where_none_is_named(self) -> None:
        where = Path(tempfile.mkdtemp(dir=os.environ.get("TEST_TMPDIR")))
        checked: list[str] = []

        def check(config, gds, cell, work, resources) -> report_pb2.Report:  # noqa: ANN001
            checked.append(cell)
            return report_pb2.Report(cell=cell, pdk="sky130A")

        with (
            mock.patch.object(drc_check.runner, "check", side_effect=check),
            mock.patch.object(drc_check.Resources, "for_pdk"),
        ):
            status, said = _main(where, _gds(where, ["top"], ["child"]))
        self.assertEqual((status, said), (0, ""))
        self.assertEqual(checked, ["top"])
        report = report_pb2.Report.FromString((where / "report.binpb").read_bytes())
        self.assertEqual(report.cell, "top")


class RefusedTest(unittest.TestCase):
    """A GDS that the decks don't check, refused with status 2 and no report,
    by the real runner where a top is named, before any deck runs."""

    def test_no_top_or_several_are_refused(self) -> None:
        where = Path(tempfile.mkdtemp(dir=os.environ.get("TEST_TMPDIR")))
        for tops, more, words in (
            ([], [], "has no top cell: the decks check a GDS of one"),
            (
                ["top", "z_empty", "a_empty"],
                [],
                "has 3 top cells, a_empty, top, z_empty: the decks check a GDS of one",
            ),
            (
                ["top", "z_empty", "a_empty"],
                ["--top=top"],
                "GDS must have the single top cell 'top', got",
            ),
        ):
            with self.subTest(tops=tops, more=more):
                gds = _gds(where, tops)
                status, said = _main(where, gds, *more)
                self.assertEqual(status, 2)
                self.assertIn(words, said)
                self.assertFalse((where / "report.binpb").exists())


def _main(where: Path, gds: Path, *more: str) -> tuple[int, str]:
    report = where / "report.binpb"
    report.unlink(missing_ok=True)
    stderr = io.StringIO()
    with contextlib.redirect_stderr(stderr), contextlib.redirect_stdout(io.StringIO()):
        status = drc_check.main(
            ["--pdk=sky130A", f"--gds={gds}", f"--report={report}", *more]
        )
    return status, stderr.getvalue()


if __name__ == "__main__":
    unittest.main()
