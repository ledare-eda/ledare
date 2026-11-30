# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Real-engine state, cell-name and failure boundaries of isolated batches."""

from __future__ import annotations

import dataclasses
import tempfile
import unittest
from decimal import Decimal
from pathlib import Path
from subprocess import CompletedProcess
from unittest import mock

import gdstk

from third_party.drc import decks_pb2, isolated_klayout, runner
from third_party.drc.resources import Resources


class IsolatedKlayoutTest(unittest.TestCase):
    def setUp(self) -> None:
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        # Exercise literal quoting in paths as well as variable values.
        self.directory = Path(temporary.name) / "quoted ' #{literal}"
        self.directory.mkdir()
        self.resources = dataclasses.replace(
            Resources.for_pdk("sky130A"), package_root=self.directory
        )
        library = gdstk.Library()
        skip = library.new_cell("skip_named_child")
        keep = library.new_cell("keep_named_child")
        skip.add(gdstk.rectangle((0, 0), (1, 1), layer=1))
        keep.add(gdstk.rectangle((0, 0), (2, 1), layer=1))
        library.new_cell("fixture").add(
            gdstk.Reference(skip, origin=(3, 4), rotation=0.5, x_reflection=True),
            gdstk.Reference(keep, origin=(-3, -4)),
        )
        self.gds = self.directory / "original.gds"
        library.write_gds(self.gds)

    def job(self, name: str, text: str) -> isolated_klayout.Job:
        path = self.directory / f"{name}.drc"
        path.write_text(text)
        return isolated_klayout.Job(
            self.gds,
            "fixture",
            decks_pb2.KlayoutDrc(package_deck=path.name),
            self.directory / name,
        )

    def test_globals_deep_connections_sources_and_names_are_isolated(self) -> None:
        poison = self.job(
            "poison",
            r"""
raise 'wrong HOME' unless File.realpath(ENV['HOME']) == Dir.pwd
raise 'wrong literal' unless $literal == 'a\'b\\c#{not_interpolated}'
$isolated_test_poison = true
ENV['ISOLATED_TEST_POISON'] = 'yes'
class DRC::DRCEngine
  def isolated_test_poison; true; end
end
source($input, $topcell)
select('-skip_named_child')
report('selected', $report)
deep
connect(input(1, 0), input(2, 0))
input(1, 0).output('selected', 'named child exclusion')
""",
        )
        poison.deck.variables.add(name="literal", value="a'b\\c#{not_interpolated}")
        clean = self.job(
            "clean",
            """
raise 'global leaked' if defined?($isolated_test_poison) || defined?($literal)
raise 'environment leaked' if ENV['ISOLATED_TEST_POISON']
raise 'Ruby class leaked' if DRC::DRCEngine.method_defined?(:isolated_test_poison)
raise 'source leaked' if @def_source || !@layout_sources.empty?
raise 'deep leaked' if @deep || @dss
raise 'connections leaked' if @netter || @netter_data
raise 'wrong HOME' unless File.realpath(ENV['HOME']) == Dir.pwd
source($input, $topcell)
report('all', $report)
input(1, 0).output('all', 'both original named children')
""",
        )
        before = self.gds.read_bytes()
        expected = [
            runner._klayout(
                self.resources,
                job.deck,
                job.gds,
                job.cell,
                self.directory / f"separate_{i}",
            )
            for i, job in enumerate((poison, clean))
        ]
        actual = isolated_klayout.run(
            self.resources,
            [
                poison,
                clean,
                dataclasses.replace(clean, work=self.directory / "clean_again"),
            ],
            self.directory / "batch",
        )
        self.assertEqual(actual, [*expected, expected[1]])
        self.assertEqual(self.gds.read_bytes(), before)
        self.assertEqual([len(rule.violations) for rule in actual[0]], [1])
        self.assertEqual([len(rule.violations) for rule in actual[1]], [2])
        self.assertEqual(actual[0][0].violations[0].places[0].cell, "keep_named_child")

    def test_child_failure_aborts_the_batch(self) -> None:
        job = self.job("broken", "raise 'intentional deck failure'\n")
        with self.assertRaises(runner.ToolError):
            isolated_klayout.run(self.resources, [job], self.directory / "batch")
        self.assertIn(
            "intentional deck failure", (job.work / "klayout.log").read_text()
        )

    def test_missing_completion_and_stale_reports_cannot_pass(self) -> None:
        job = self.job("unused", "")
        for stdout in ("", "DRC_ISOLATED_DONE 1\n", "DRC_ISOLATED_DONE 0\n"):
            with self.subTest(stdout=stdout):
                job.work.mkdir(exist_ok=True)
                report = job.work / "drc.lyrdb"
                report.write_text("a report left by an earlier invocation")
                with mock.patch.object(
                    isolated_klayout.subprocess,
                    "run",
                    return_value=CompletedProcess([], 0, stdout, ""),
                ):
                    with self.assertRaises(runner.ToolError):
                        isolated_klayout.run(
                            self.resources, [job], self.directory / "batch"
                        )
                self.assertFalse(report.exists())

    def test_invalid_selection_and_shared_outputs_are_refused(self) -> None:
        job = self.job("unused", "")
        for jobs in ([], [job, job], [dataclasses.replace(job, cell="not_the_top")]):
            with self.subTest(jobs=jobs), self.assertRaises(ValueError):
                isolated_klayout.run(self.resources, jobs, self.directory / "batch")

    def test_library_tops_keep_independent_hierarchy_and_read_metadata_once(
        self,
    ) -> None:
        layout = gdstk.read_gds(self.gds)
        layout.new_cell("unrelated").add(
            gdstk.rectangle((100, 100), (101, 101), layer=1)
        )
        layout.write_gds(self.gds)
        job = self.job(
            "library",
            """
source($input, $topcell)
report('library selection', $report)
deep
input(1, 0).output('all', 'original cells and coordinates')
""",
        )
        jobs = [
            job,
            dataclasses.replace(
                job, cell="unrelated", work=self.directory / "unrelated"
            ),
            dataclasses.replace(job, work=self.directory / "repeat"),
        ]
        expected = [
            runner._klayout(
                self.resources, j.deck, j.gds, j.cell, self.directory / f"ordinary_{i}"
            )
            for i, j in enumerate(jobs)
        ]
        original = self.gds.read_bytes()
        with mock.patch.object(
            runner, "layout_metadata", wraps=runner.layout_metadata
        ) as read:
            library = isolated_klayout.LibraryInput(self.gds)
            self.assertCountEqual(library.tops, ["fixture", "unrelated"])
            actual = isolated_klayout.run(
                self.resources, jobs, self.directory / "batch", library=library
            )
            self.assertEqual(read.call_count, 1)
        self.assertEqual(actual, expected)
        self.assertEqual(self.gds.read_bytes(), original)
        self.assertEqual([len(r.violations) for r in actual[0]], [2])
        self.assertEqual(actual[1][0].violations[0].places[0].cell, "unrelated")
        with self.assertRaisesRegex(ValueError, "fresh LibraryInput"):
            isolated_klayout.run(
                self.resources, jobs, self.directory / "again", library=library
            )

    def test_library_opt_in_cannot_accept_non_tops_other_inputs_or_invalid_gds(
        self,
    ) -> None:
        job = self.job("unused", "")
        layout = gdstk.read_gds(self.gds)
        layout.new_cell("another_top")
        layout.write_gds(self.gds)
        other = self.directory / "other.gds"
        other.write_bytes(self.gds.read_bytes())
        for jobs, library in (
            ([job], None),
            (
                [dataclasses.replace(job, cell="keep_named_child")],
                isolated_klayout.LibraryInput(self.gds),
            ),
            (
                [dataclasses.replace(job, cell="missing")],
                isolated_klayout.LibraryInput(self.gds),
            ),
            (
                [dataclasses.replace(job, gds=other)],
                isolated_klayout.LibraryInput(self.gds),
            ),
        ):
            with (
                self.subTest(jobs=jobs),
                mock.patch.object(isolated_klayout.subprocess, "run") as launch,
            ):
                with self.assertRaises(ValueError):
                    isolated_klayout.run(
                        self.resources, jobs, self.directory / "batch", library=library
                    )
                launch.assert_not_called()
        other.write_bytes(b"not GDS")
        with self.assertRaisesRegex(ValueError, "cannot read"):
            isolated_klayout.LibraryInput(other)

    def test_metadata_is_fresh_between_calls_and_library_input_cannot_change(
        self,
    ) -> None:
        job = self.job(
            "first",
            """
source($input, $topcell)
report('fresh input', $report)
input(1, 0).output('all', 'current GDS')
""",
        )
        library = isolated_klayout.LibraryInput(self.gds)
        isolated_klayout.run(self.resources, [job], self.directory / "first_batch")
        # Same path, different top, geometry and DBU: no path-global cache.
        layout = gdstk.Library(precision=5e-10)
        layout.new_cell("new_top").add(
            gdstk.rectangle((-0.0005, -0.0015), (0.0025, 0.0035), layer=1)
        )
        layout.write_gds(self.gds)
        with self.assertRaisesRegex(ValueError, "input changed"):
            isolated_klayout.run(
                self.resources, [job], self.directory / "stale", library=library
            )
        with self.assertRaisesRegex(ValueError, "single top"):
            isolated_klayout.run(self.resources, [job], self.directory / "old_top")
        current = dataclasses.replace(
            job, cell="new_top", work=self.directory / "current"
        )
        expected = runner._klayout(
            self.resources,
            current.deck,
            self.gds,
            current.cell,
            self.directory / "ordinary_current",
        )
        with mock.patch.object(
            runner, "read_klayout", wraps=runner.read_klayout
        ) as read:
            actual = isolated_klayout.run(
                self.resources, [current], self.directory / "new_batch"
            )
            self.assertEqual(read.call_args.args[2], Decimal("0.0005"))
        self.assertEqual(actual, [expected])
        fresh = isolated_klayout.LibraryInput(self.gds)
        self.assertEqual(fresh.tops, ("new_top",))
        self.assertEqual(fresh.dbu_um, Decimal("0.0005"))
        self.assertEqual(
            isolated_klayout.run(
                self.resources,
                [current],
                self.directory / "new_library_batch",
                library=fresh,
            ),
            [expected],
        )

    def test_library_input_write_during_execution_fails(self) -> None:
        job = self.job(
            "rewrites_input",
            """
File.open($input, 'ab') { |file| file.write('changed') }
""",
        )
        with self.assertRaisesRegex(ValueError, "input changed"):
            isolated_klayout.run(
                self.resources,
                [job],
                self.directory / "batch",
                library=isolated_klayout.LibraryInput(self.gds),
            )


if __name__ == "__main__":
    unittest.main()
