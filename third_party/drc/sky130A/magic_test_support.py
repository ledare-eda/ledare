# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Run a drawn-mask fixture through the configured SKY130 decks."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

import gdstk

from third_party.drc import report_pb2, runner
from third_party.drc.resources import Resources, configuration
from third_party.drc.sky130A import fixtures as f


class MagicFixtureTest(unittest.TestCase):
    """Assert the own output set while retaining all other deck results."""

    def setUp(self) -> None:
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.directory = Path(temporary.name)
        self.serial = 0

    def check(
        self,
        cell: gdstk.Cell,
        expected: str | tuple[str, ...] = "",
        *,
        pdk_error: bool = False,
    ) -> report_pb2.Report:
        self.serial += 1
        gds = self.directory / f"{self.serial}.gds"
        f.write(gds, cell)
        try:
            report = runner.check(
                configuration("sky130A"),
                gds,
                "fixture",
                self.directory / str(self.serial),
                Resources.for_pdk("sky130A"),
            )
        except runner.ToolError as error:
            logs = sorted((self.directory / str(self.serial)).rglob("*.log"))
            self.fail(
                f"{error}\n"
                + "\n".join("\n".join(p.read_text().splitlines()[-40:]) for p in logs)
            )
        failures = {
            deck.configuration.id: {
                rule.name or rule.description: len(rule.violations)
                for rule in deck.rules
                if rule.violations
            }
            for deck in report.decks
        }
        own = failures.pop("own")
        wanted = {expected} if isinstance(expected, str) else set(expected)
        wanted.discard("")
        self.assertEqual(set(own), wanted, str(failures) + str(own))
        if pdk_error:
            self.assertTrue(any(failures.values()), str(failures))
        else:
            self.assertFalse(any(failures.values()), str(failures))
        return report
