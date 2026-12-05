# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Tests check.py's command line: the cell that it checks, without `--top`
the GDS's one top cell; and a GDS of no top cell or of several refused, with
status 2 and no report, before any deck runs, a named top among several by
the runner, as the decks check a GDS of one top cell; plus missing root and
deck selection errors."""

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
from third_party.drc import decks_pb2, report_pb2
from third_party.drc.resources import Resources


def _gds(where: Path, tops: list[str], children: Sequence[str] = ()) -> Path:
    """A GDS of `tops`, each placing `children`, its cells metal only, but a
    top named `*_empty`, which has nothing."""
    library = gdstk.Library()
    made = {}
    for name in children:
        made[name] = library.new_cell(name)
        made[name].add(gdstk.rectangle((0, 0), (1, 1), layer=1, datatype=0))
    for name in tops:
        cell = library.new_cell(name)
        if name.endswith("_empty"):
            continue
        cell.add(gdstk.rectangle((0, 0), (1, 1), layer=1, datatype=0))
        for child in children:
            cell.add(gdstk.Reference(made[child]))
    path = where / "layout.gds"
    library.write_gds(str(path))
    return path


def _config_file(where: Path, *, package_deck: bool = False) -> Path:
    config = decks_pb2.Decks(pdk="sample_pdk")
    deck = config.decks.add(id="own" if package_deck else "klayout_drc")
    if package_deck:
        deck.klayout_drc.package_deck = "sample_pdk/own.drc"
    else:
        deck.klayout_drc.deck = "sample_pdk/main.drc"
    path = where / "decks.binpb"
    path.write_bytes(config.SerializeToString(deterministic=True))
    return path


class InferredTest(unittest.TestCase):
    """The GDS's one top cell, where none is named, the decks' run stood in
    for, as action_of_its_top_test runs the decks themselves."""

    def test_the_gds_s_one_top_where_none_is_named(self) -> None:
        where = Path(tempfile.mkdtemp(dir=os.environ.get("TEST_TMPDIR")))
        checked: list[tuple[str, Resources]] = []

        def check(
            config: decks_pb2.Decks,
            gds: Path,
            cell: str,
            work: Path,
            resources: Resources,
        ) -> report_pb2.Report:
            del gds, work
            checked.append((cell, resources))
            return report_pb2.Report(cell=cell, pdk=config.pdk)

        pdk_root = where / "pdk"
        package_root = where / "pkg"
        output_kinds = where / "output_kinds.binpb"
        with (
            mock.patch.object(drc_check.runner, "check", side_effect=check),
            mock.patch.object(
                drc_check.Resources,
                "pinned",
                side_effect=lambda pdk_root=None, *, package_root=None, output_kinds=None: (
                    Resources(
                        pdk_root=pdk_root,
                        magic=Path("/fake/magic"),
                        klayout=Path("/fake/klayout"),
                        package_root=package_root,
                        output_kinds=output_kinds,
                    )
                ),
            ),
        ):
            status, said = _main(
                where,
                _config_file(where),
                _gds(where, ["top"], ["child"]),
                f"--pdk-root={pdk_root}",
                f"--package-root={package_root}",
                f"--output-kinds={output_kinds}",
            )
        self.assertEqual((status, said), (0, ""))
        self.assertEqual(len(checked), 1)
        cell, resources = checked[0]
        self.assertEqual(cell, "top")
        self.assertEqual(resources.pdk_root, pdk_root)
        self.assertEqual(resources.package_root, package_root)
        self.assertEqual(resources.output_kinds, output_kinds)
        report = report_pb2.Report.FromString((where / "report.binpb").read_bytes())
        self.assertEqual((report.cell, report.pdk), ("top", "sample_pdk"))


class RefusedTest(unittest.TestCase):
    """A GDS that the decks don't check, refused with status 2 and no report,
    by the real runner where a top is named, before any deck runs."""

    def test_no_top_or_several_are_refused(self) -> None:
        where = Path(tempfile.mkdtemp(dir=os.environ.get("TEST_TMPDIR")))
        config = _config_file(where)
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
                status, said = _main(where, config, gds, *more)
                self.assertEqual(status, 2)
                self.assertIn(words, said)
                self.assertFalse((where / "report.binpb").exists())

    def test_missing_roots_and_empty_deck_selection_are_refused(self) -> None:
        where = Path(tempfile.mkdtemp(dir=os.environ.get("TEST_TMPDIR")))
        gds = _gds(where, ["top"])
        pdk_config = _config_file(where, package_deck=False)
        status, said = _main(where, pdk_config, gds)
        self.assertEqual(status, 2)
        self.assertIn("PDK deck needs a PDK root", said)
        status, said = _main(where, pdk_config, gds, "--decks=guidelines")
        self.assertEqual(status, 2)
        self.assertIn("sample_pdk has no guidelines deck", said)
        pkg_config = _config_file(where, package_deck=True)
        status, said = _main(where, pkg_config, gds)
        self.assertEqual(status, 2)
        self.assertIn("package deck needs a package root", said)


def _main(where: Path, config: Path, gds: Path, *more: str) -> tuple[int, str]:
    report = where / "report.binpb"
    report.unlink(missing_ok=True)
    stderr = io.StringIO()
    with contextlib.redirect_stderr(stderr), contextlib.redirect_stdout(io.StringIO()):
        status = drc_check.main(
            [f"--config={config}", f"--gds={gds}", f"--report={report}", *more]
        )
    return status, stderr.getvalue()


if __name__ == "__main__":
    unittest.main()
