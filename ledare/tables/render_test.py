# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The renderer builds current launchers once and runs them without Bazel."""

from __future__ import annotations

import io
import json
import os
import subprocess
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path
from unittest import mock

from ledare.tables import render


class RenderTest(unittest.TestCase):
    def setUp(self) -> None:
        self.directory = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.workspace = self.directory / "workspace"
        self.started = self.directory / "started here"
        self.workspace.mkdir()
        self.started.mkdir()
        self.output = self.started / "tables"
        self.targets = [
            "//analog/amplifier:amplifier_gain2_signoff_table_launcher",
            "//analog/amplifier:amplifier_signoff_table_launcher",
        ]
        self.tables = [
            "analog/amplifier/amplifier_gain2_signoff.md",
            "analog/amplifier/amplifier_signoff.md",
        ]
        # Neither bazel-bin nor the renderer's own runfiles locates a
        # launcher: the events name the configuration's exact outputs, with
        # spaces.
        self.launchers = [
            self.directory / f"custom config/launcher {i}.sh" for i in range(2)
        ]
        for launcher in self.launchers:
            launcher.parent.mkdir(parents=True, exist_ok=True)
            launcher.touch()
            Path(str(launcher) + ".runfiles").mkdir()
        self.enterContext(
            mock.patch.dict(
                os.environ,
                {
                    "BUILD_WORKSPACE_DIRECTORY": str(self.workspace),
                    "BUILD_WORKING_DIRECTORY": str(self.started),
                    "BAZEL": "bazelisk",
                    "RUNFILES_DIR": "/parent.runfiles",
                    "RUNFILES_MANIFEST_FILE": "/parent.runfiles_manifest",
                    "RUNFILES_MANIFEST_ONLY": "1",
                    "JAVA_RUNFILES": "/parent.runfiles",
                    "PYTHON_RUNFILES": "/parent.runfiles",
                },
            )
        )
        self.subprocess_run = self.enterContext(mock.patch.object(subprocess, "run"))
        self.subprocess_run.side_effect = self._run
        self.printed = io.StringIO()
        self.enterContext(redirect_stdout(self.printed))
        self.enterContext(redirect_stderr(self.printed))

    def _events(self) -> list[dict[str, object]]:
        events: list[dict[str, object]] = []
        for i, (target, launcher) in enumerate(
            zip(self.targets, self.launchers, strict=True)
        ):
            # Put completions before file sets, include an aspect, and split
            # the outputs over nested sets as BEP permits.
            events.extend(
                [
                    {
                        "id": {"targetCompleted": {"label": target}},
                        "completed": {
                            "success": True,
                            "outputGroup": [
                                {"name": "default", "fileSets": [{"id": str(i)}]},
                                {
                                    "name": "unrelated",
                                    "fileSets": [{"id": "unused"}],
                                },
                            ],
                        },
                    },
                    {
                        "id": {"targetCompleted": {"label": target, "aspect": "ty"}},
                        "completed": {},
                    },
                    {
                        "id": {"namedSet": {"id": str(i)}},
                        "namedSetOfFiles": {"fileSets": [{"id": f"child{i}"}]},
                    },
                    {
                        "id": {"namedSet": {"id": f"child{i}"}},
                        "namedSetOfFiles": {"files": [{"uri": launcher.as_uri()}]},
                    },
                ]
            )
        return events

    def _run(
        self, command: list[str], **kwargs: object
    ) -> subprocess.CompletedProcess[str]:
        if command[0] == "bazelisk":
            if command[1] == "query":
                return subprocess.CompletedProcess(
                    command,
                    0,
                    stdout="\n".join([*reversed(self.targets), self.targets[0]]),
                )
            if command[1] == "build":
                events = next(
                    a.split("=", 1)[1]
                    for a in command
                    if a.startswith("--build_event_json_file=")
                )
                Path(events).write_text(
                    "\n".join(json.dumps(e) for e in self._events())
                )
                return subprocess.CompletedProcess(command, 0)
            self.fail(f"unexpected per-table Bazel invocation: {command}")
        # A launcher writes its table at its package in the directory.
        launcher, directory = command
        table = Path(directory, self.tables[self.launchers.index(Path(launcher))])
        table.parent.mkdir(parents=True, exist_ok=True)
        table.write_text("a table\n")
        return subprocess.CompletedProcess(command, 0)

    def test_selection_accepts_other_projects_and_supports_subtraction(self) -> None:
        self.assertEqual(
            render.expression([]),
            'attr(tags, "\\bledare_table\\b", (//...))',
        )
        self.assertIn(
            "(//analog/... - //analog/fixtures/...)",
            render.expression(
                ["-//analog/fixtures/..."], default_pattern="//analog/..."
            ),
        )
        self.assertIn(
            "(//designs/... + //scratch/...)",
            render.expression(["//designs/...", "//scratch/..."]),
        )

    def test_project_default_yields_to_explicit_patterns(self) -> None:
        for i, patterns in enumerate(([], ["//another/project/..."])):
            with self.subTest(patterns=patterns):
                self.subprocess_run.reset_mock()
                self.assertEqual(
                    render.main(
                        [
                            "--default-pattern=//analog/...",
                            *patterns,
                            f"--output=tables{i}",
                        ]
                    ),
                    0,
                )
                calls = self.subprocess_run.call_args_list
                self.assertEqual(
                    calls[0].args[0],
                    [
                        "bazelisk",
                        "query",
                        render.expression(patterns, default_pattern="//analog/..."),
                    ],
                )
                self.assertNotIn("--default-pattern=//analog/...", calls[1].args[0])

    def test_one_build_then_each_launcher_into_the_directory(self) -> None:
        self.assertEqual(
            render.main(["--local_resources=cpu=2", "--output", "tables"]), 0
        )
        calls = self.subprocess_run.call_args_list
        self.assertEqual(len(calls), 4)
        self.assertEqual(
            calls[0].args[0],
            ["bazelisk", "query", render.expression([])],
        )
        build = calls[1].args[0]
        self.assertEqual(
            build[:4],
            ["bazelisk", "build", "--local_resources=cpu=2", "--build_runfile_links"],
        )
        self.assertTrue(build[4].startswith("--build_event_json_file="))
        self.assertEqual(build[5:], self.targets)
        # The directory is taken from where `bazel run` started.
        self.assertEqual(
            [call.args[0] for call in calls[2:]],
            [[str(launcher), str(self.output)] for launcher in self.launchers],
        )
        for call in calls:
            self.assertEqual(call.kwargs["cwd"], str(self.workspace))
            self.assertTrue(call.kwargs["check"])
        for launcher, call in zip(self.launchers, calls[2:], strict=True):
            env = call.kwargs["env"]
            self.assertEqual(env["RUNFILES_DIR"], str(launcher) + ".runfiles")
            for key in (
                "RUNFILES_MANIFEST_FILE",
                "RUNFILES_MANIFEST_ONLY",
                "JAVA_RUNFILES",
                "PYTHON_RUNFILES",
            ):
                self.assertNotIn(key, env)
        self.assertEqual(
            sorted(str(p.relative_to(self.output)) for p in self.output.rglob("*.md")),
            self.tables,
        )
        # It says what it wrote, and where; nothing goes into the source tree.
        for table in self.tables:
            self.assertIn(table, self.printed.getvalue())
        self.assertIn(f"Rendered 2 tables into {self.output}.", self.printed.getvalue())
        self.assertEqual(list(self.workspace.iterdir()), [])

    def test_cached_reports_render_on_every_request(self) -> None:
        self.assertEqual(render.main(["--output=tables"]), 0)
        self.subprocess_run.reset_mock()
        self.assertEqual(render.main(["--output=again"]), 0)
        # No force-rebuild flags, and every launcher runs.
        self.assertEqual(self.subprocess_run.call_count, 4)

    def test_a_directory_with_files_in_it_is_refused(self) -> None:
        self.output.mkdir()
        (self.output / "old.md").touch()
        self.assertEqual(render.main(["--output=tables"]), 2)
        self.subprocess_run.assert_not_called()
        self.assertIn("isn't a new or empty directory", self.printed.getvalue())
        # An empty one is taken.
        (self.output / "old.md").unlink()
        self.assertEqual(render.main(["--output=tables"]), 0)

    def test_the_directory_is_required(self) -> None:
        with self.assertRaises(SystemExit):
            render.main([])
        self.subprocess_run.assert_not_called()

    def test_report_build_failure_prevents_every_table(self) -> None:
        self.subprocess_run.side_effect = [
            subprocess.CompletedProcess([], 0, stdout="\n".join(self.targets)),
            subprocess.CalledProcessError(7, ["bazelisk", "build", *self.targets]),
        ]
        self.assertEqual(render.main(["--output=tables"]), 7)
        self.assertEqual(self.subprocess_run.call_count, 2)
        self.assertFalse(self.output.exists())

    def test_a_failing_launcher_is_named_and_the_others_still_render(self) -> None:
        def fail_first(
            command: list[str], **kwargs: object
        ) -> subprocess.CompletedProcess[str]:
            if command[0] != "bazelisk" and Path(command[0]) == self.launchers[0]:
                raise subprocess.CalledProcessError(9, command)
            return self._run(command, **kwargs)

        self.subprocess_run.side_effect = fail_first
        self.assertEqual(render.main(["--output=tables"]), 1)
        # Both launchers run, and the second's table is written and listed.
        self.assertEqual(self.subprocess_run.call_count, 4)
        printed = self.printed.getvalue()
        self.assertIn(f"{self.targets[0]} failed, exit 9", printed)
        self.assertEqual(
            [str(p.relative_to(self.output)) for p in self.output.rglob("*.md")],
            [self.tables[1]],
        )
        self.assertIn(self.tables[1], printed)
        self.assertIn(
            f"1 of 2 writers failed, and 1 tables were written into {self.output}: "
            f"{self.targets[0]}",
            printed,
        )
        self.assertNotIn("Rendered", printed)

    def test_every_failing_launcher_is_named(self) -> None:
        def fail_all(
            command: list[str], **kwargs: object
        ) -> subprocess.CompletedProcess[str]:
            if command[0] != "bazelisk":
                raise subprocess.CalledProcessError(9, command)
            return self._run(command, **kwargs)

        self.subprocess_run.side_effect = fail_all
        self.assertEqual(render.main(["--output=tables"]), 1)
        self.assertEqual(self.subprocess_run.call_count, 4)
        printed = self.printed.getvalue()
        for target in self.targets:
            self.assertIn(f"{target} failed, exit 9", printed)
        self.assertIn("2 of 2 writers failed, and 0 tables", printed)

    def test_a_launcher_that_writes_no_table_fails(self) -> None:
        def write_nothing(
            command: list[str], **kwargs: object
        ) -> subprocess.CompletedProcess[str]:
            if command[0] != "bazelisk" and Path(command[0]) == self.launchers[1]:
                return subprocess.CompletedProcess(command, 0)
            return self._run(command, **kwargs)

        self.subprocess_run.side_effect = write_nothing
        self.assertEqual(render.main(["--output=tables"]), 1)
        self.assertIn("2 writers wrote 1 tables", self.printed.getvalue())

    def test_missing_current_output_prevents_every_table(self) -> None:
        self.launchers[-1].unlink()
        self.assertEqual(render.main(["--output=tables"]), 1)
        self.assertEqual(self.subprocess_run.call_count, 2)

    def test_missing_runfiles_prevents_every_table(self) -> None:
        Path(str(self.launchers[-1]) + ".runfiles").rmdir()
        self.assertEqual(render.main(["--output=tables"]), 1)
        self.assertEqual(self.subprocess_run.call_count, 2)

    def test_incomplete_events_do_not_fall_back_to_existing_outputs(self) -> None:
        with mock.patch.object(self, "_events", return_value=[]):
            self.assertEqual(render.main(["--output=tables"]), 1)
        self.assertEqual(self.subprocess_run.call_count, 2)

    def test_no_writers_renders_nothing(self) -> None:
        self.subprocess_run.side_effect = None
        self.subprocess_run.return_value = subprocess.CompletedProcess([], 0, stdout="")
        self.assertEqual(render.main(["--output=tables"]), 1)
        self.subprocess_run.assert_called_once()

    def test_requires_bazel_run(self) -> None:
        with mock.patch.dict(os.environ, {}, clear=True):
            self.assertEqual(render.main(["--output=tables"]), 2)
        self.subprocess_run.assert_not_called()


if __name__ == "__main__":
    unittest.main()
