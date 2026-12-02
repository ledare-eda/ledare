# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The reader of a sweep's build event file (events.py), of event files
written as Bazel 9.3.3 writes them (`--build_event_json_file`): each entry's
report where it built; each failure in the report of each entry whose own
events name it, a shared action's in each; the analysis failure, or the
failed action, of a variant's own target as its error, once; another
sweep's entries none of its; and a failed action's words from its stderr,
or after Bazel's message in the console where its file is gone."""

from __future__ import annotations

import json
import shutil
import tempfile
import unittest
from pathlib import Path
from typing import Any

from ledare.sweep import events, sweep_pb2

_PACKAGE = "//p"
_CONFIGURATION = {"id": "c0ffee"}


def _manifest() -> sweep_pb2.SweepManifest:
    """A sweep `s` of variants `a`, `b` and `c`, each with a DRC and an LVS
    entry, `b` a spec check before layout too."""
    manifest = sweep_pb2.SweepManifest(sweep="@@//p:s", pdk="gf180mcuD")
    manifest.variants.extend(["a", "b", "c"])
    for variant, checks in (
        ("a", ("drc", "lvs")),
        ("b", ("drc", "lvs", "schematic")),
        ("c", ("drc", "lvs")),
    ):
        for check in checks:
            manifest.entries.add(
                label=f"@@{_PACKAGE}:s_{variant}_{check}_entry",
                variant=variant,
                check=check,
            )
        for own in ("", "_gf180mcuD_parameters"):
            manifest.own.add(label=f"@@{_PACKAGE}:s_{variant}{own}", variant=variant)
    return manifest


def _built(label: str, named: str) -> dict[str, Any]:
    return {
        "id": {"targetCompleted": {"label": label, "configuration": _CONFIGURATION}},
        "completed": {
            "success": True,
            "outputGroup": [{"name": "default", "fileSets": [{"id": named}]}],
        },
    }


def _named(named: str, files: list[Path]) -> dict[str, Any]:
    return {
        "id": {"namedSet": {"id": named}},
        "namedSetOfFiles": {
            "files": [{"name": file.name, "uri": file.as_uri()} for file in files]
        },
    }


def _failed(label: str, actions: list[str]) -> dict[str, Any]:
    return {
        "id": {"targetCompleted": {"label": label, "configuration": _CONFIGURATION}},
        "children": [
            {
                "actionCompleted": {
                    "primaryOutput": f"bazel-out/k8-fastbuild/bin/p/{action}.binpb",
                    "label": f"{_PACKAGE}:{action}",
                    "configuration": _CONFIGURATION,
                }
            }
            for action in actions
        ],
        "completed": {"failureDetail": {"message": "its action failed"}},
    }


def _message(action: str) -> str:
    return (
        f"bash failed: error executing Genrule command (from genrule rule target "
        f"{_PACKAGE}:{action}) /bin/bash -c 'exit 1'\n\nUse --sandbox_debug to see "
        "verbose messages from the sandbox and retain the sandbox build root for "
        "debugging"
    )


def _action(action: str, stderr: Path) -> dict[str, Any]:
    return {
        "id": {
            "actionCompleted": {
                "primaryOutput": f"bazel-out/k8-fastbuild/bin/p/{action}.binpb",
                "label": f"{_PACKAGE}:{action}",
                "configuration": _CONFIGURATION,
            }
        },
        "action": {
            "exitCode": 1,
            "stderr": {"name": "stderr", "uri": stderr.as_uri()},
            "label": f"{_PACKAGE}:{action}",
            "type": "Genrule",
            "failureDetail": {"message": _message(action)},
        },
    }


def _console(action: str, said: str) -> dict[str, Any]:
    """What Bazel's console printed of a failed action: where, its message,
    the action's stderr, and Bazel's next line."""
    return {
        "id": {"progress": {"opaqueCount": 1}},
        "progress": {
            "stderr": f"\x1b[31m\x1b[1mERROR: \x1b[0m/w/p/BUILD.bazel:1:1: Executing "
            f"genrule {_PACKAGE}:{action} failed: (Exit 1): {_message(action)}\n"
            f"{said}\n\x1b[32mINFO: \x1b[0mElapsed time: 1.0s\n"
        },
    }


def _aborted(label: str, causes: list[str]) -> dict[str, Any]:
    event: dict[str, Any] = {
        "id": {"targetConfigured": {"label": label}},
        "aborted": {"reason": "ANALYSIS_FAILURE"},
    }
    if causes:
        event["children"] = [
            {"configuredLabel": {"label": cause, "configuration": _CONFIGURATION}}
            for cause in causes
        ]
    return event


def _analysis(label: str, words: str) -> dict[str, Any]:
    return {
        "id": {"configuredLabel": {"label": label, "configuration": _CONFIGURATION}},
        "aborted": {
            "reason": "ANALYSIS_FAILURE",
            "description": f"in broken rule {label}: \nTraceback (most recent call "
            f'last):\n\tFile "/w/p/broken.bzl", line 1\nError in fail: {words}',
        },
    }


class ReadTest(unittest.TestCase):
    def setUp(self) -> None:
        self.directory = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.directory)

    def read(self, written: list[dict[str, Any]]) -> events.Read:
        path = self.directory / "events.json"
        path.write_text("".join(json.dumps(event) + "\n" for event in written))
        return events.read(path, _manifest())

    def test_each_failure_is_its_reports_or_its_variants(self) -> None:
        report = self.directory / "s_a_gf180mcuD_drc_report.binpb"
        report.write_bytes(b"")
        kept = self.directory / "stderr-1"
        kept.write_text("netgen stopped: an LVS action that fails\n")
        found = self.read(
            [
                _named("0", [report, self.directory / "s_a_drc_entry.sh"]),
                _built("//p:s_a_drc_entry", "0"),
                # An aspect's events of an entry are none of its own.
                {
                    "id": {
                        "targetCompleted": {
                            "label": "//p:s_a_lvs_entry",
                            "aspect": "//t:ty.bzl%ty_aspect",
                            "configuration": _CONFIGURATION,
                        }
                    },
                    "completed": {"success": True},
                },
                _action("lvs_fails", kept),
                _failed("//p:s_a_lvs_entry", ["lvs_fails"]),
                # A stage that `b`'s two reports share, whose label names no
                # variant, and whose stderr's file the next command deleted.
                _console("stage", "ngspice stopped: a stage that they share"),
                _action("stage", self.directory / "stderr-gone"),
                _failed("//p:s_b_drc_entry", ["stage"]),
                _failed("//p:s_b_schematic_entry", ["stage"]),
                # `b`'s LVS report's analysis fails, sent twice, once without
                # the target that failed it.
                _analysis("//p:broken", "an LVS report whose analysis fails"),
                _aborted("//p:s_b_lvs_entry", ["//p:broken"]),
                _aborted("//p:s_b_lvs_entry", []),
                # `c`'s own target fails to analyse, which each of its reports
                # names.
                _analysis("//p:s_c", "the variant's own target"),
                _aborted("//p:s_c_drc_entry", ["//p:s_c"]),
                _aborted("//p:s_c_lvs_entry", ["//p:s_c"]),
                # Another sweep's entry, whose name has `s_`'s prefix.
                _failed("//p:s_other_bad_drc_entry", ["stage"]),
            ]
        )
        self.assertEqual(found.reports, [("a", "drc", report)])
        self.assertEqual(
            found.failures,
            {
                ("a", "lvs"): "//p:lvs_fails's Genrule failed:\n"
                "netgen stopped: an LVS action that fails",
                ("b", "drc"): "//p:stage's Genrule failed:\n"
                "ngspice stopped: a stage that they share",
                ("b", "schematic"): "//p:stage's Genrule failed:\n"
                "ngspice stopped: a stage that they share",
                ("b", "lvs"): "the analysis of //p:broken failed: Error in fail: "
                "an LVS report whose analysis fails",
            },
        )
        self.assertEqual(
            found.errors,
            {
                "c": "the analysis of //p:s_c failed: Error in fail: the variant's "
                "own target"
            },
        )

    def test_an_own_targets_failed_action_is_the_variants(self) -> None:
        console = _console("s_a_gf180mcuD_parameters", "an unexposed field")
        action = _action("s_a_gf180mcuD_parameters", self.directory / "gone")
        found = self.read(
            [
                console,
                action,
                _failed("//p:s_a_drc_entry", ["s_a_gf180mcuD_parameters"]),
                _failed("//p:s_a_lvs_entry", ["s_a_gf180mcuD_parameters"]),
            ]
        )
        self.assertEqual(found.failures, {})
        self.assertEqual(
            found.errors,
            {"a": "//p:s_a_gf180mcuD_parameters's Genrule failed:\nan unexposed field"},
        )

    def test_an_abort_that_names_no_target(self) -> None:
        found = self.read([_aborted("//p:s_a_drc_entry", [])])
        self.assertEqual(
            found.failures, {("a", "drc"): "the analysis of its target failed: "}
        )

    def test_canonical_labels(self) -> None:
        self.assertEqual(events.canonical("@@//p:s"), "//p:s")
        self.assertEqual(events.canonical("@@other+//p:s"), "@@other+//p:s")


if __name__ == "__main__":
    unittest.main()
