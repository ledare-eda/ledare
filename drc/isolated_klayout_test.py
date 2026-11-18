"""Real-engine state, cell-name and failure boundaries of isolated batches."""

from __future__ import annotations

import dataclasses
import tempfile
import unittest
from pathlib import Path
from subprocess import CompletedProcess
from unittest import mock

import gdstk

from drc import decks_pb2, isolated_klayout, runner
from drc.resources import Resources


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
raise 'wrong HOME' unless ENV['HOME'] == Dir.pwd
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
raise 'wrong HOME' unless ENV['HOME'] == Dir.pwd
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


if __name__ == "__main__":
    unittest.main()
