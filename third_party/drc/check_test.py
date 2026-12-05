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

    def test_report_cannot_overwrite_inputs(self) -> None:
        where = Path(tempfile.mkdtemp(dir=os.environ.get("TEST_TMPDIR")))
        gds = _gds(where, ["top"])
        gds_bytes = gds.read_bytes()
        pdk_root = where / "pdk"
        pdk_deck = pdk_root / "sample_pdk/main.drc"
        pdk_deck.parent.mkdir(parents=True, exist_ok=True)
        pdk_deck.write_text("# pdk deck\n")
        package_root = where / "pkg"
        own_deck = package_root / "sample_pdk/own.drc"
        section_deck = package_root / "sample_pdk/sections/sec.drc"
        section_deck.parent.mkdir(parents=True, exist_ok=True)
        own_deck.write_text("# own deck\n")
        section_deck.write_text("# section deck\n")
        output_kinds = where / "output_kinds.binpb"
        output_kinds.write_bytes(b"")

        config = decks_pb2.Decks(pdk="sample_pdk")
        config.decks.add(id="klayout_drc").klayout_drc.deck = "sample_pdk/main.drc"
        config.decks.add(id="own").klayout_drc.package_deck = "sample_pdk/own.drc"
        config_path = where / "decks.binpb"
        config_bytes = config.SerializeToString(deterministic=True)
        config_path.write_bytes(config_bytes)

        config_symlink = where / "decks_link.binpb"
        config_symlink.symlink_to(config_path)
        config_hardlink = where / "decks_hardlink.binpb"
        os.link(config_path, config_hardlink)
        kinds_hardlink = where / "output_kinds_hardlink.binpb"
        os.link(output_kinds, kinds_hardlink)

        cases = [
            ("gds", gds, gds, gds_bytes),
            ("config", config_path, config_path, config_bytes),
            ("config_symlink", config_symlink, config_path, config_bytes),
            ("config_hardlink", config_hardlink, config_path, config_bytes),
            ("output_kinds", output_kinds, output_kinds, b""),
            ("output_kinds_hardlink", kinds_hardlink, output_kinds, b""),
        ]
        for name, report_path, target, expected in cases:
            with self.subTest(case=name):
                stderr = io.StringIO()
                with (
                    contextlib.redirect_stderr(stderr),
                    contextlib.redirect_stdout(io.StringIO()),
                ):
                    status = drc_check.main(
                        [
                            f"--config={config_path}",
                            f"--output-kinds={output_kinds}",
                            f"--pdk-root={pdk_root}",
                            f"--package-root={package_root}",
                            f"--gds={gds}",
                            f"--report={report_path}",
                        ]
                    )
                self.assertEqual(status, 2)
                self.assertIn("must not overwrite", stderr.getvalue())
                self.assertTrue(target.exists())
                self.assertEqual(target.read_bytes(), expected)

    def test_native_reports_cannot_hold_inputs(self) -> None:
        where = Path(tempfile.mkdtemp(dir=os.environ.get("TEST_TMPDIR")))
        gds = _gds(where, ["top"])
        config = _config_file(where, package_deck=False)
        native = where / "native"
        native.mkdir()
        output_kinds = native / "kinds.lyrdb"
        output_kinds.write_bytes(b"")
        earlier = native / "drc.lyrdb"
        earlier.write_text("an earlier run's native report")
        report = where / "report.binpb"
        report.write_bytes(b"an earlier run's report")
        status, said = _main(
            where,
            config,
            gds,
            f"--output-kinds={output_kinds}",
            f"--files={native}",
            keep_report=True,
        )
        self.assertEqual(status, 2)
        self.assertIn("--files holds --output-kinds", said)
        # Refused before anything is removed.
        self.assertTrue(output_kinds.exists())
        self.assertTrue(earlier.exists())
        self.assertTrue(report.exists())

    def test_malformed_config_and_output_kinds_exit_2(self) -> None:
        where = Path(tempfile.mkdtemp(dir=os.environ.get("TEST_TMPDIR")))
        gds = _gds(where, ["top"])
        bad_config = where / "corrupt_decks.binpb"
        bad_config.write_bytes(b"\xff\xff\xff\xff")
        status, said = _main(where, bad_config, gds)
        self.assertEqual(status, 2)
        self.assertIn(str(bad_config), said)
        self.assertFalse((where / "report.binpb").exists())

        good_config = _config_file(where, package_deck=False)
        bad_kinds = where / "corrupt_output_kinds.binpb"
        bad_kinds.write_bytes(b"\xff\xff\xff\xff")
        status, said = _main(where, good_config, gds, f"--output-kinds={bad_kinds}")
        self.assertEqual(status, 2)
        self.assertIn(str(bad_kinds), said)
        self.assertFalse((where / "report.binpb").exists())

        missing_config = where / "missing_decks.binpb"
        status, said = _main(where, missing_config, gds)
        self.assertEqual(status, 2)
        self.assertIn(str(missing_config), said)
        self.assertFalse((where / "report.binpb").exists())

    def test_a_failed_run_leaves_no_earlier_report(self) -> None:
        """A configuration that doesn't decode, one that doesn't validate, and
        one whose deck path can't be opened each exit 2 with no earlier
        report or native report left."""
        where = Path(tempfile.mkdtemp(dir=os.environ.get("TEST_TMPDIR")))
        gds = _gds(where, ["top"])
        gds_bytes = gds.read_bytes()
        package_root = where / "pkg"
        package_root.mkdir()
        corrupt = where / "corrupt_decks.binpb"
        corrupt.write_bytes(b"\xff\xff\xff\xff")
        duplicate = decks_pb2.Decks(pdk="sample_pdk")
        duplicate.decks.add(id="own").klayout_drc.package_deck = "sample_pdk/a.drc"
        duplicate.decks.add(id="own").klayout_drc.package_deck = "sample_pdk/b.drc"
        invalid = where / "duplicate_decks.binpb"
        invalid.write_bytes(duplicate.SerializeToString(deterministic=True))
        nul = decks_pb2.Decks(pdk="sample_pdk")
        nul.decks.add(id="own").klayout_drc.package_deck = "sample_pdk/a\x00.drc"
        unopenable = where / "nul_decks.binpb"
        unopenable.write_bytes(nul.SerializeToString(deterministic=True))
        report = where / "report.binpb"
        files = where / "files"
        files.mkdir()
        for name, config, said_word in (
            ("corrupt", corrupt, str(corrupt)),
            ("invalid", invalid, "duplicate deck id"),
            ("unopenable", unopenable, "null"),
        ):
            with self.subTest(case=name):
                report.write_bytes(b"an earlier run's report")
                (files / "drc.lyrdb").write_text("an earlier run's native report")
                status, said = _main(
                    where,
                    config,
                    gds,
                    f"--package-root={package_root}",
                    f"--files={files}",
                    keep_report=True,
                )
                self.assertEqual(status, 2)
                self.assertIn(said_word, said)
                self.assertNotIn("Traceback", said)
                self.assertFalse(report.exists())
                self.assertEqual(list(files.glob("*.lyrdb")), [])
                self.assertEqual(gds.read_bytes(), gds_bytes)


def _main(
    where: Path, config: Path, gds: Path, *more: str, keep_report: bool = False
) -> tuple[int, str]:
    report = where / "report.binpb"
    if not keep_report:
        report.unlink(missing_ok=True)
    stderr = io.StringIO()
    with contextlib.redirect_stderr(stderr), contextlib.redirect_stdout(io.StringIO()):
        status = drc_check.main(
            [f"--config={config}", f"--gds={gds}", f"--report={report}", *more]
        )
    return status, stderr.getvalue()


if __name__ == "__main__":
    unittest.main()
