# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests entering.py: an activity's period, and where the check takes
currents. Where the devices' currents enter their nets is the crate's
entering_cases_tests.rs's."""

from __future__ import annotations

import unittest

import numpy as np

from ledare.signoff.electromigration.at import At
from ledare.signoff.electromigration.entering import Waveforms
from ledare.signoff.electromigration.shapes import ElectromigrationError
from ledare.signoff.electromigration.testing import TT


class EnteringTest(unittest.TestCase):
    """An activity's period, of the transient's times."""

    def test_a_period_outside_the_transient(self) -> None:
        times = np.array([0.0, 1e-9, 2e-9])
        currents = {"M1": {"d": np.zeros(3)}}
        found = Waveforms.over(times, currents, 1e-9, 2e-9)
        self.assertEqual(found.times.tolist(), [1e-9, 2e-9])
        for start, stop in ((-1e-9, 2e-9), (1e-9, 3e-9), (2e-9, 2e-9)):
            with self.subTest(start=start, stop=stop):
                with self.assertRaisesRegex(
                    ElectromigrationError,
                    "isn't within the transient's 0 s to 2e-09 s",
                ):
                    Waveforms.over(times, currents, start, stop)


class PartsTest(unittest.TestCase):
    """What the check reads of the currents."""

    def test_where_the_check_takes_currents(self) -> None:
        self.assertEqual(At("midway", TT).describe(), f"midway at {TT}")
        self.assertEqual(At("midway", "").describe(), "midway")

    def test_a_period_interpolated_at_its_start(self) -> None:
        """The period's currents from its start, each interpolated there,
        to the transient's last time."""
        found = Waveforms.over(
            np.array([0.0, 1.0, 2.0]),
            {"M1": {"d": np.array([0.0, 2.0, 4.0]), "s": np.array([1.0, 1.0, -1.0])}},
            0.5,
            2.0,
        )
        self.assertEqual(found.times.tolist(), [0.5, 1.0, 2.0])
        self.assertEqual(found.currents["M1"]["d"].tolist(), [1.0, 2.0, 4.0])
        self.assertEqual(found.currents["M1"]["s"].tolist(), [1.0, 1.0, -1.0])


if __name__ == "__main__":
    unittest.main()
