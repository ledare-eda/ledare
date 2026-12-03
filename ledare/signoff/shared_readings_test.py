# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""shared_readings.py's tests: a reading that shares an earlier one's values
(`Reading.same_as`) read as that one's, in its own state and condition; the
readings whole, of a pool check's and of the hot carrier check's, the bytes
of the readings that hold every value; and a reading that names no earlier
reading of values refused, in signoff/readings.rs's words."""

from __future__ import annotations

import unittest

from ledare.signoff.hot_carriers.channel_readings_pb2 import HotCarriersReadings
from ledare.signoff.readings_pb2 import PoolReadings
from ledare.signoff.shared_readings import holding, resolved


def _held(state: str, condition: str, value: float) -> PoolReadings.Reading:
    """A DC state's reading of one device, M1, its terminal d at `value`."""
    found = PoolReadings.Reading(state=state, condition=condition)
    found.held.devices.add(name="M1", terminals=["d"], values=[value])
    return found


def _cycled(state: str, condition: str, values: list[float]) -> PoolReadings.Reading:
    """A period's reading of one device, M1, its terminal d at `values`."""
    found = PoolReadings.Reading(state=state, condition=condition)
    found.cycled.times.extend(range(len(values)))
    device = found.cycled.devices.add(name="M1")
    device.terminals.add(name="d", values=values)
    return found


def _same(state: str, condition: str, position: int) -> PoolReadings.Reading:
    """A reading of `state` at `condition` that shares the values of the
    reading at `position`."""
    return PoolReadings.Reading(state=state, condition=condition, same_as=position)


class SharedReadingsTest(unittest.TestCase):
    def test_a_period_that_names_its_plots_rows_is_refused(self) -> None:
        stored = PoolReadings.Reading(state="cycling", condition="tt")
        stored.stored.session = "s"
        readings = [stored, _same("cycling", "tt, passives ll", 0)]
        for index in (0, 1):
            with self.assertRaisesRegex(
                ValueError,
                f"reading {index} of the readings names its plot's rows",
            ):
                holding(readings, index)

    def test_a_shared_reading_is_read_as_the_one_that_holds_its_values(self) -> None:
        readings = [
            _held("rest", "tt", 1.5),
            _same("rest", "tt, passives ll", 0),
            _cycled("cycling", "tt", [2.0, 3.0]),
            _same("cycling", "tt, passives ll", 2),
        ]
        self.assertEqual(
            [holding(readings, k) for k in range(4)],
            [readings[0], readings[0], readings[2], readings[2]],
        )
        # Position 0 is a reading's too, which the oneof tells from none.
        self.assertEqual(readings[1].WhichOneof("measured"), "same_as")

    def test_the_readings_whole(self) -> None:
        shared = PoolReadings(read=True)
        shared.voltages.extend(
            [
                _held("rest", "tt", 1.5),
                _same("rest", "tt, passives ll", 0),
                _cycled("cycling", "tt", [2.0, 3.0]),
                _same("cycling", "tt, passives ll", 2),
            ]
        )
        shared.currents.extend([_held("rest", "tt", 4.0), _same("rest", "ff", 0)])
        whole = PoolReadings(read=True)
        whole.voltages.extend(
            [
                _held("rest", "tt", 1.5),
                _held("rest", "tt, passives ll", 1.5),
                _cycled("cycling", "tt", [2.0, 3.0]),
                _cycled("cycling", "tt, passives ll", [2.0, 3.0]),
            ]
        )
        whole.currents.extend([_held("rest", "tt", 4.0), _held("rest", "ff", 4.0)])
        found = resolved(shared)
        self.assertEqual(
            found.SerializeToString(deterministic=True),
            whole.SerializeToString(deterministic=True),
        )
        # The readings given are a copy; the shared ones stay.
        self.assertEqual(shared.voltages[1].WhichOneof("measured"), "same_as")
        hot = HotCarriersReadings(pool=shared)
        hot.channels.extend(
            [_cycled("cycling", "tt", [5.0]), _same("cycling", "tt, passives ll", 0)]
        )
        expected = HotCarriersReadings(pool=whole)
        expected.channels.extend(
            [
                _cycled("cycling", "tt", [5.0]),
                _cycled("cycling", "tt, passives ll", [5.0]),
            ]
        )
        self.assertEqual(
            resolved(hot).SerializeToString(deterministic=True),
            expected.SerializeToString(deterministic=True),
        )
        # Readings that share nothing are their own bytes again.
        self.assertEqual(
            resolved(whole).SerializeToString(deterministic=True),
            whole.SerializeToString(deterministic=True),
        )

    def test_a_reading_that_names_no_earlier_reading_of_values(self) -> None:
        for readings, index, position in [
            ([_same("rest", "tt", 0)], 0, 0),
            ([_same("rest", "tt", 1), _held("rest", "ff", 1.0)], 0, 1),
            ([_held("rest", "tt", 1.0), _same("rest", "ff", 7)], 1, 7),
            (
                [
                    _held("rest", "tt", 1.0),
                    _same("rest", "ff", 0),
                    _same("rest", "ss", 1),
                ],
                2,
                1,
            ),
        ]:
            with self.subTest(index=index, position=position):
                with self.assertRaisesRegex(
                    ValueError,
                    f"^reading {index} of the readings is the same as reading "
                    f"{position}, which isn't an earlier reading of values$",
                ):
                    holding(readings, index)


if __name__ == "__main__":
    unittest.main()
