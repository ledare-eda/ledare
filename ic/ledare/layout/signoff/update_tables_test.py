"""The bulk updater builds current launchers once and runs without Bazel."""

from __future__ import annotations

import json
import os
import subprocess
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from ic.ledare.layout.signoff import update_tables


class SignoffTablesTest(unittest.TestCase):
    def setUp(self) -> None:
        self.directory = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.targets = [
            "//analog/amplifier:amplifier_gain2_signoff_table_update",
            "//analog/amplifier:amplifier_signoff_table_update",
        ]
        # Neither bazel-bin nor the updater's own runfiles locates a writer:
        # the events name the configuration's exact outputs, with spaces.
        self.writers = [
            self.directory / f"custom config/writer {i}.sh" for i in range(2)
        ]
        for writer in self.writers:
            writer.parent.mkdir(parents=True, exist_ok=True)
            writer.touch()
            Path(str(writer) + ".runfiles").mkdir()
        self.enterContext(
            mock.patch.dict(
                os.environ,
                {
                    "BUILD_WORKSPACE_DIRECTORY": str(self.directory),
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

    def _events(self) -> list[dict[str, object]]:
        events: list[dict[str, object]] = []
        for i, (target, writer) in enumerate(
            zip(self.targets, self.writers, strict=True)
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
                        "namedSetOfFiles": {"files": [{"uri": writer.as_uri()}]},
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
        self.assertIn(Path(command[0]), self.writers)
        self.assertEqual(command[1:], ["--update"])
        return subprocess.CompletedProcess(command, 0)

    def test_selection_accepts_other_projects_and_supports_subtraction(self) -> None:
        self.assertEqual(
            update_tables.expression([]),
            'attr(tags, "\\bledare_signoff_table_update\\b", (//...))',
        )
        self.assertIn(
            "(//analog/... - //analog/fixtures/...)",
            update_tables.expression(
                ["-//analog/fixtures/..."], default_pattern="//analog/..."
            ),
        )
        self.assertIn(
            "(//designs/... + //scratch/...)",
            update_tables.expression(["//designs/...", "//scratch/..."]),
        )

    def test_project_default_yields_to_explicit_patterns(self) -> None:
        for patterns in ([], ["//another/project/..."]):
            with self.subTest(patterns=patterns):
                self.subprocess_run.reset_mock()
                self.assertEqual(
                    update_tables.main(["--default-pattern=//analog/...", *patterns]), 0
                )
                calls = self.subprocess_run.call_args_list
                self.assertEqual(
                    calls[0].args[0],
                    [
                        "bazelisk",
                        "query",
                        update_tables.expression(
                            patterns, default_pattern="//analog/..."
                        ),
                    ],
                )
                self.assertNotIn("--default-pattern=//analog/...", calls[1].args[0])

    def test_one_build_then_direct_updates_even_on_cache_hit(self) -> None:
        self.assertEqual(update_tables.main(["--local_resources=cpu=2"]), 0)
        calls = self.subprocess_run.call_args_list
        self.assertEqual(len(calls), 4)
        self.assertEqual(
            calls[0].args[0],
            ["bazelisk", "query", update_tables.expression([])],
        )
        build = calls[1].args[0]
        self.assertEqual(
            build[:4],
            ["bazelisk", "build", "--local_resources=cpu=2", "--build_runfile_links"],
        )
        self.assertTrue(build[4].startswith("--build_event_json_file="))
        self.assertEqual(build[5:], self.targets)
        self.assertEqual(
            [call.args[0] for call in calls[2:]],
            [[str(writer), "--update"] for writer in self.writers],
        )
        for call in calls:
            self.assertEqual(call.kwargs["cwd"], str(self.directory))
            self.assertTrue(call.kwargs["check"])
        for writer, call in zip(self.writers, calls[2:], strict=True):
            env = call.kwargs["env"]
            self.assertEqual(env["BUILD_WORKSPACE_DIRECTORY"], str(self.directory))
            self.assertEqual(env["RUNFILES_DIR"], str(writer) + ".runfiles")
            for key in (
                "RUNFILES_MANIFEST_FILE",
                "RUNFILES_MANIFEST_ONLY",
                "JAVA_RUNFILES",
                "PYTHON_RUNFILES",
            ):
                self.assertNotIn(key, env)
        # Cached outputs still run on every request; no force-rebuild flags.
        self.subprocess_run.reset_mock()
        self.assertEqual(update_tables.main([]), 0)
        self.assertEqual(self.subprocess_run.call_count, 4)

    def test_report_build_failure_prevents_every_update(self) -> None:
        self.subprocess_run.side_effect = [
            subprocess.CompletedProcess([], 0, stdout="\n".join(self.targets)),
            subprocess.CalledProcessError(7, ["bazelisk", "build", *self.targets]),
        ]
        self.assertEqual(update_tables.main([]), 7)
        self.assertEqual(self.subprocess_run.call_count, 2)

    def test_writer_failure_stops_and_propagates_status(self) -> None:
        def fail_writer(
            command: list[str], **kwargs: object
        ) -> subprocess.CompletedProcess[str]:
            if command[0] != "bazelisk":
                raise subprocess.CalledProcessError(9, command)
            return self._run(command, **kwargs)

        self.subprocess_run.side_effect = fail_writer
        self.assertEqual(update_tables.main([]), 9)
        self.assertEqual(self.subprocess_run.call_count, 3)

    def test_missing_current_output_prevents_every_update(self) -> None:
        self.writers[-1].unlink()
        self.assertEqual(update_tables.main([]), 1)
        self.assertEqual(self.subprocess_run.call_count, 2)

    def test_missing_runfiles_prevents_every_update(self) -> None:
        Path(str(self.writers[-1]) + ".runfiles").rmdir()
        self.assertEqual(update_tables.main([]), 1)
        self.assertEqual(self.subprocess_run.call_count, 2)

    def test_incomplete_events_do_not_fall_back_to_existing_outputs(self) -> None:
        with mock.patch.object(self, "_events", return_value=[]):
            self.assertEqual(update_tables.main([]), 1)
        self.assertEqual(self.subprocess_run.call_count, 2)

    def test_no_writers_is_not_a_successful_update(self) -> None:
        self.subprocess_run.side_effect = None
        self.subprocess_run.return_value = subprocess.CompletedProcess([], 0, stdout="")
        self.assertEqual(update_tables.main([]), 1)
        self.subprocess_run.assert_called_once()

    def test_requires_bazel_run(self) -> None:
        with mock.patch.dict(os.environ, {}, clear=True):
            self.assertEqual(update_tables.main([]), 2)
        self.subprocess_run.assert_not_called()


if __name__ == "__main__":
    unittest.main()
