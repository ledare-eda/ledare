# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Protocol failures, configured commands and environments at the tool boundary."""

from __future__ import annotations

import os
import shlex
import tempfile
import unittest
from pathlib import Path
from unittest import mock

import gdstk

from third_party.drc import decks_pb2, report_pb2, runner
from third_party.drc.resources import Resources

_XML = """<report-database><top-cell>metal</top-cell><categories>
<category><name>width</name><description>width</description></category>
</categories><items/></report-database>"""

_SYNTHETIC_TECH = """planes
 active
 metal1
end
types
 active poly
 metal1 m1
 metal1 m1c
end
contact
 m1c poly m1
end
aliases
end
drc
 style drc variants (full)
 width m1 140 "Metal1 width < %d (m1.1)"
end
extract
 style ngspice variants ()
 planeorder active 1
 planeorder metal1 2
 antenna m1 surface 400 none
 antenna m1c surface 400 none
end
"""


class FakeToolsTest(unittest.TestCase):
    def setUp(self) -> None:
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.directory = Path(temporary.name)
        self.pdk_root = self.directory / "pdk"
        magic_dir = self.pdk_root / "sample_pdk/libs.tech/magic"
        magic_dir.mkdir(parents=True)
        (magic_dir / "sample_pdk.magicrc").write_text("# fake magicrc\n")
        (magic_dir / "sample_pdk.tech").write_text(_SYNTHETIC_TECH)
        self.gds = self.directory / "input.gds"
        library = gdstk.Library()
        library.new_cell("metal").add(
            gdstk.rectangle((0, 0), (2, 2), layer=1, datatype=0)
        )
        library.write_gds(str(self.gds))
        self.serial = 0

    def _run(
        self,
        config: decks_pb2.Decks,
        body: str,
    ) -> tuple[report_pb2.Report, Path]:
        self.serial += 1
        work = self.directory / str(self.serial)
        script = self.directory / f"fake_{self.serial}.sh"
        script.write_text(
            """#!/bin/sh
set -eu
printf '%s\\n' "$@" > command.log
env > environment.log
"""
            + body
        )
        script.chmod(0o755)
        resources = Resources(
            pdk_root=self.pdk_root,
            magic=script,
            klayout=script,
            package_root=self.directory,
        )
        return runner.check(config, self.gds, "metal", work, resources), work

    def _config(
        self, kind: str, variables: dict[str, str] | None = None
    ) -> decks_pb2.Decks:
        deck = decks_pb2.Deck(id=kind)
        if kind == "magic_drc":
            setup = deck.magic_drc.setup
            deck.magic_drc.style = "drc(full)"
            deck.magic_drc.mask_hints.append("RPM")
            deck.magic_drc.euclidean = True
            setup.magicrc = "sample_pdk/libs.tech/magic/sample_pdk.magicrc"
            setup.tech = "sample_pdk/libs.tech/magic/sample_pdk.tech"
        elif kind == "magic_antenna":
            setup = deck.magic_antenna.setup
            deck.magic_antenna.style = "ngspice()"
            setup.magicrc = "sample_pdk/libs.tech/magic/sample_pdk.magicrc"
            setup.tech = "sample_pdk/libs.tech/magic/sample_pdk.tech"
        else:
            deck.klayout_drc.deck = "sample_pdk/libs.tech/klayout/drc/main.drc"
            for name, value in (variables or {"feol": "true", "beol": "true"}).items():
                deck.klayout_drc.variables.add(name=name, value=value)
        return decks_pb2.Decks(pdk="sample_pdk", decks=[deck])

    def _magic(self, *lines: str, tech: str | None = None) -> str:
        setup = self._config("magic_drc").decks[0].magic_drc.setup
        path = tech or str(self.pdk_root / setup.tech)
        output = ["DRC_PACKAGE TECH " + path, "DRC_PACKAGE CELL metal", *lines]
        return "printf '%s\\n' " + " ".join(shlex.quote(line) for line in output) + "\n"

    def _klayout(self, xml: str = _XML) -> str:
        return (
            """for argument in "$@"; do
    case "$argument" in report=*) report=${argument#report=};; esac
done
cat > "$report" <<'XML'
"""
            + xml
            + "\nXML\n"
        )

    def test_nonzero_exit_and_empty_output_fail_each_runner(self) -> None:
        for kind in ("magic_drc", "klayout_drc", "magic_antenna"):
            for body in ("exit 9\n", "exit 0\n"):
                with self.subTest(runner=kind, body=body):
                    with self.assertRaises(runner.ToolError):
                        self._run(self._config(kind), body)

    def test_missing_or_empty_native_report_fails(self) -> None:
        for body in ("echo 'ran but wrote no report'\n", self._klayout("")):
            with self.assertRaises(runner.ToolError):
                self._run(self._config("klayout_drc"), body)

    def test_missing_magic_count_fails_even_with_other_fields(self) -> None:
        with self.assertRaisesRegex(runner.ToolError, "did not finish DRC"):
            self._run(self._config("magic_drc"), self._magic("DRC_PACKAGE SCALE 0.005"))

    def test_missing_antenna_completion_fails_even_with_all_figures(self) -> None:
        body = self._magic(
            "DRC_PACKAGE SCALE 0.005",
            "DRC_PACKAGE BEFORE 0",
            "DRC_PACKAGE AFTER 0",
        )
        for warning in ("", "echo 'unexpected extraction failure' >&2\n"):
            with self.assertRaisesRegex(runner.ToolError, "did not check antennas"):
                self._run(self._config("magic_antenna"), body + warning)

    def test_nothing_to_extract_reports_the_antenna_deck(self) -> None:
        config = self._config("magic_antenna")
        report, _ = self._run(
            config,
            self._magic(
                "DRC_PACKAGE SCALE 0.005",
                "DRC_PACKAGE BEFORE 0",
                "DRC_PACKAGE AFTER 0",
            )
            + "echo 'There is nothing here to extract.' >&2\n",
        )
        self.assertEqual(report.violations, 0)
        self.assertEqual(len(report.decks), 1)
        self.assertEqual(report.decks[0].configuration, config.decks[0])
        self.assertTrue(report.decks[0].rules)
        self.assertTrue(all(not rule.violations for rule in report.decks[0].rules))

    def test_nothing_to_extract_does_not_hide_failures(self) -> None:
        for tail in (
            "exit 9\n",
            self._magic("DRC_PACKAGE SCALE 0.005", "DRC_PACKAGE BEFORE 0"),
            self._magic(
                "DRC_PACKAGE SCALE 0.005",
                "DRC_PACKAGE BEFORE 0",
                "DRC_PACKAGE AFTER 0",
                "DRC_PACKAGE NEW_PROTOCOL 0",
            ),
            self._magic(
                "DRC_PACKAGE SCALE 0.005",
                "DRC_PACKAGE BEFORE 0",
                "DRC_PACKAGE AFTER 1",
            ),
            self._magic(
                "DRC_PACKAGE SCALE 0.005",
                "DRC_PACKAGE BEFORE 0",
                "DRC_PACKAGE AFTER 0",
            )
            + "echo 'Antenna violation detected but incomplete' >&2\n",
        ):
            with self.subTest(output=tail), self.assertRaises(runner.ToolError):
                self._run(
                    self._config("magic_antenna"),
                    "echo 'There is nothing here to extract.' >&2\n" + tail,
                )

    def test_unknown_rules_and_protocol_lines_fail_closed(self) -> None:
        for tail in (
            ["DRC_PACKAGE RULE 1 unknown rule", "DRC_PACKAGE RECT 0 0 1 1"],
            ["DRC_PACKAGE NEW_PROTOCOL 0"],
        ):
            with self.assertRaisesRegex(
                runner.ToolError, "unknown Magic rule|unexpected Magic output"
            ):
                self._run(
                    self._config("magic_drc"),
                    self._magic(
                        "DRC_PACKAGE COUNT 1",
                        "DRC_PACKAGE SCALE 0.005",
                        *tail,
                    ),
                )
        body = (
            self._magic(
                "DRC_PACKAGE SCALE 0.005",
                "DRC_PACKAGE BEFORE 0",
                "DRC_PACKAGE AFTER 1",
                "antennacheck finished.",
            )
            + """cat >&2 <<'ERRORS'
Cell: metal
Antenna violation detected at plane unknown
Effective antenna ratio 800 > limit 400
Gate rect (0 0) to (1 1)
Antenna rect (0 0) to (10 10)
ERRORS
"""
        )
        with self.assertRaisesRegex(runner.ToolError, "unknown Magic antenna rule"):
            self._run(self._config("magic_antenna"), body)

    def test_loaded_technology_must_match_the_rule_inventory(self) -> None:
        with self.assertRaisesRegex(runner.ToolError, "loaded technology"):
            self._run(
                self._config("magic_drc"),
                self._magic(
                    "DRC_PACKAGE COUNT 0",
                    "DRC_PACKAGE SCALE 0.005",
                    tech="/absent/other.tech",
                ),
            )

    def test_magic_receives_configured_mask_hints_and_metric(self) -> None:
        for hints, metric in ((["RPM"], True), (["NPC", "RPM"], False)):
            config = self._config("magic_drc")
            config.decks[0].magic_drc.mask_hints[:] = hints
            config.decks[0].magic_drc.euclidean = metric
            report, work = self._run(
                config,
                self._magic(
                    "DRC_PACKAGE COUNT 0",
                    "DRC_PACKAGE SCALE 0.005",
                ),
            )
            directory = work / "magic_drc"
            script = (directory / "script.tcl").read_text()
            self.assertIn("gds maskhints {" + ",".join(hints) + "}", script)
            self.assertIn("drc euclidean " + ("on" if metric else "off"), script)
            arguments = (directory / "command.log").read_text().splitlines()
            self.assertEqual(arguments[:3], ["-dnull", "-noconsole", "-rcfile"])
            self.assertTrue(
                arguments[3].endswith(config.decks[0].magic_drc.setup.magicrc)
            )
            self.assertEqual(report.violations, 0)

    def test_klayout_receives_configured_switches(self) -> None:
        cases = [
            {"feol": "true", "beol": "true", "offgrid": "true", "seal": "false"},
            {"feol": "false", "beol": "false", "offgrid": "false", "seal": "true"},
            {"variant": "D", "decks": "all,-density"},
            {"variant": "C", "decks": "all,-density"},
        ]
        for expected in cases:
            config = self._config("klayout_drc", expected)
            report, work = self._run(config, self._klayout())
            arguments = (work / "klayout_drc/command.log").read_text().splitlines()
            for name, value in expected.items():
                index = arguments.index(f"{name}={value}")
                self.assertEqual(arguments[index - 1], "-v")
            self.assertIn("threads=1", arguments)
            self.assertIn("topcell=metal", arguments)
            self.assertEqual(report.violations, 0)

    def test_tools_receive_only_the_run_environment(self) -> None:
        inherited = {
            "HOME": "/caller/home",
            "PATH": str(self.directory / "caller-bin")
            + os.pathsep
            + os.environ.get("PATH", os.defpath),
            "KLAYOUT_PATH": "/caller/layout",
            "KLAYOUT_OPTIONS": "options",
            "MAGIC_OPTIONS": "options",
            "MAGTYPE": "maglef",
            "BASH_ENV": "/caller/bashrc",
            "RUBYOPT": "caller options",
            "PYTHONPATH": "/caller/python",
        }
        for kind, body in (
            (
                "magic_drc",
                self._magic("DRC_PACKAGE COUNT 0", "DRC_PACKAGE SCALE 0.005"),
            ),
            ("klayout_drc", self._klayout()),
        ):
            with mock.patch.dict(os.environ, inherited):
                _, work = self._run(self._config(kind), body)
            directory = work / kind
            env = dict(
                line.split("=", 1)
                for line in (directory / "environment.log").read_text().splitlines()
            )
            self.assertEqual(env["HOME"], str(directory))
            self.assertEqual(env["PATH"], inherited["PATH"])
            self.assertEqual(env["TZ"], "UTC")
            for name in inherited.keys() - {"HOME", "PATH"}:
                self.assertNotIn(name, env)
            self.assertTrue(any(name.startswith("RUNFILES_") for name in env))


if __name__ == "__main__":
    unittest.main()
