# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests recordings_held.py's holding of a recording to its simulation off
x86, which no x86 machine runs on its recordings: a figure within `RTOL` of
its repeated field's largest passes, one beyond it fails, as do a field
that differs and a repeated field of another length, and a figure that
isn't finite is held exactly; and on x86, any bit."""

from __future__ import annotations

import math
import unittest
from unittest import mock

from ledare.signoff import recordings_held
from ledare.signoff.readings_pb2 import PoolReadings


def _readings(values: list[float], terminal: str = "d") -> PoolReadings:
    found = PoolReadings(spec=True)
    reading = found.currents.add(state="on", condition="tt")
    device = reading.held.devices.add(name="M1")
    device.terminals.extend([terminal] * len(values))
    device.values.extend(values)
    return found


class HeldTest(unittest.TestCase):
    def test_off_x86_within_the_tolerance(self) -> None:
        recorded = _readings([1e-3, 1e-9])
        within = _readings([1e-3 * (1 + 0.5 * recordings_held.RTOL), 1e-9 + 1e-16])
        beyond = _readings([1e-3 * (1 + 2 * recordings_held.RTOL), 1e-9])
        with mock.patch.object(recordings_held, "on_x86", return_value=False):
            self.assertEqual(recordings_held.differences(recorded, within), [])
            (found,) = recordings_held.differences(recorded, beyond)
            self.assertIn("currents[0].held.devices[0].values[0]", found)
            self.assertTrue(recordings_held.differences(recorded, _readings([1e-3])))
            self.assertTrue(
                recordings_held.differences(recorded, _readings([1e-3, 1e-9], "s"))
            )
        self.assertAlmostEqual(
            recordings_held.largest(recorded, within), 0.5 * recordings_held.RTOL
        )

    def test_off_x86_a_figure_that_isnt_finite_is_held_exactly(self) -> None:
        # Its field's scale of its finite figures alone, so that an infinity
        # can't make every difference beside it nothing (Sol's review of
        # Commit eb8107bf0).
        inf, nan = math.inf, math.nan
        rtol = recordings_held.RTOL
        with mock.patch.object(recordings_held, "on_x86", return_value=False):
            for recorded, fresh, held in [
                ([inf, 1.0], [1.0, 1e100], False),
                ([inf, 1.0], [inf, 1.0 + 2 * rtol], False),
                ([inf, 1.0], [inf, 1.0 + 0.5 * rtol], True),
                ([inf, 1.0], [-inf, 1.0], False),
                ([nan, 1.0], [nan, 1.0], True),
                ([nan, 1.0], [1.0, 1.0], False),
                ([1.0, 1.0], [nan, 1.0], False),
            ]:
                with self.subTest(recorded=recorded, fresh=fresh):
                    found = recordings_held.differences(
                        _readings(recorded), _readings(fresh)
                    )
                    self.assertEqual(found == [], held, found)
        moved = recordings_held.largest(
            _readings([inf, 1.0]), _readings([inf, 1.0 + 0.5 * rtol])
        )
        self.assertTrue(0.4 * rtol < moved < 0.6 * rtol, moved)

    def test_on_x86_any_bit(self) -> None:
        recorded = _readings([1e-3])
        moved = _readings([math.nextafter(1e-3, 1.0)])
        with mock.patch.object(recordings_held, "on_x86", return_value=True):
            self.assertEqual(
                recordings_held.differences(recorded, _readings([1e-3])), []
            )
            self.assertTrue(recordings_held.differences(recorded, moved))


if __name__ == "__main__":
    unittest.main()
