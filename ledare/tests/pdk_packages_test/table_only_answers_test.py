# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Verifies that a `ledare_estimate` targeting a catalogue field outside the
dedicated `ANSWERS` sets (such as `preferred_resistor_currents`, which gf180mcuD
leaves unchecked) is accepted by `ledare_estimate` and recorded in `pdk_answers`
for the `table` set."""

from __future__ import annotations

import os
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.pdk import signoff_answers


class TableOnlyAnswersTest(unittest.TestCase):
    def test_table_answers_records_preferred_resistor_currents_estimate(self) -> None:
        rf = runfiles.Create()
        assert rf is not None
        located = rf.Rlocation(os.environ["TABLE_ANSWERS"])
        assert located is not None, f"missing runfile {os.environ['TABLE_ANSWERS']}"
        found = signoff_answers.read(Path(located))
        self.assertEqual(
            found.answers.preferred_resistor_currents.WhichOneof("answer"),
            "limits",
        )
        self.assertEqual(
            [fill.name for fill in found.fills],
            ["estimated_preferred_resistor_currents"],
        )
        self.assertEqual(
            [fill.hazard for fill in found.fills],
            ["preferred_resistor_currents"],
        )


if __name__ == "__main__":
    unittest.main()
