# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Check the CAP2M rules absent from the other configured decks."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

from third_party.drc import runner
from third_party.drc.resources import Resources, rule_configuration
from third_party.drc.sky130A import fixtures as base
from third_party.drc.sky130A import fixtures_magic_cap2m as fixture


class MagicCap2mTest(unittest.TestCase):
    def setUp(self) -> None:
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.work = Path(temporary.name)
        self.resources = Resources.for_pdk("sky130A")
        self.own = next(
            deck.klayout_drc
            for deck in rule_configuration("sky130A").decks
            if deck.id == "own"
        )

    def check(self, name: str, *, bend: bool = False, gap: float | None = None) -> bool:
        gds = self.work / f"{name}.gds"
        base.write(gds, fixture.case(bend=bend, gap=gap))
        rules = runner._klayout(
            self.resources, self.own, gds, "fixture", self.work / name
        )
        return any(item.name == name and item.violations for item in rules)

    def test_shape_and_both_contact_arms(self) -> None:
        """Magic's L plate, 40 nm gap and crossing contact each fail.

        A rectangle and the 120 nm boundary pass, proving that the
        shape and both spacing branches are independently exercised.
        """
        self.assertTrue(self.check("cap2m.7", bend=True))
        self.assertFalse(self.check("cap2m.7"))
        self.assertTrue(self.check("cap2m.8", gap=0.040))
        self.assertTrue(self.check("cap2m.8", gap=-0.005))
        self.assertFalse(self.check("cap2m.8", gap=0.120))


if __name__ == "__main__":
    unittest.main()
