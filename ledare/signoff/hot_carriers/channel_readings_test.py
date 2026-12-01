# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests channel_readings.py and the hot carrier check's readings: its
channels through a file, every double and its order kept, beside its DC
states alone, as a test or a fixture builds them (signoff/pool_readings.py);
its DC states' reading's error raised where the check reads them; a pool
of channels that couldn't be read, its manifest or a result that doesn't
parse, or that the channels' bench can't read, as the readings record it,
raised where the check reads its channels, of its class and in its words;
both pools read once for every check, by the Rust programs that a sweep
runs in process (local_pool.py); and the cycling inverter's channels so
read on both PDKs, each static drain current against its terminals' of the
same transient, and signed by its V_DS. What the readings' program writes
of the pools, a malformation of the channels' the hot carrier check's
alone among them, is its own tests'
(ledare/signoff/measure/pool_readings_tests.rs)."""

from __future__ import annotations

import struct
import unittest
from pathlib import Path
from typing import Any
from unittest import mock

import numpy as np
from google.protobuf.message import DecodeError

from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.signoff import fresh_processes, local_pool, pool_readings, programs
from ledare.signoff.channel_values import Channels, ChannelsError
from ledare.signoff.electromigration.at import At
from ledare.signoff.electromigration.entering import Waveforms
from ledare.signoff.electromigration.shapes import ElectromigrationError
from ledare.signoff.electromigration.testing import GF180, LogicSpec, inverter_spec
from ledare.signoff.electromigration.use import conditions_of
from ledare.signoff.hot_carriers.channel_readings import ChannelReadings, channels_part
from ledare.signoff.hot_carriers.channel_readings_pb2 import HotCarriersReadings
from ledare.signoff.readings import Readings, VoltageReadings, VoltageWaveforms
from ledare.signoff.readings_pb2 import PoolReadings
from ledare.sim.rawfile import RawFileError
from ledare.spec.conditions import Condition
from ledare.spec.spec import Spec

TARGET = "//t:inverter"
TECH = Tech(GF180)
SKY130 = pdk_lib.load("sky130A")

# Doubles that a decimal or a float32 would round: their bits are the test.
_AWKWARD = (0.1 + 0.2, 1e-300, -5e-324, 1.0 / 3.0, 2.0**-1074, 1e308)


def _bits(value: float) -> bytes:
    return struct.pack("<d", value)


class EncodingTest(unittest.TestCase):
    def test_channels_and_the_states_alone(self) -> None:
        """The DC states' currents and voltages without the activities'
        periods, as the hot carrier check reads them, and the channels,
        every double and its order kept through a file; the DC states'
        error raised where the check reads them."""
        at = At("midway", "tt")
        swing = At("cycling", "tt")
        times = np.array(_AWKWARD[:2])
        period = Channels(
            times,
            {"MP": np.array(_AWKWARD[2:4]), "MN": np.array(_AWKWARD[4:])},
            {
                "MP": {"d": np.array(_AWKWARD[:2]), "s": np.array(_AWKWARD[2:4])},
                "MN": {"d": np.array(_AWKWARD[4:]), "s": np.array(_AWKWARD[:2])},
            },
        )
        waves = Waveforms(times, {"MN": {"d": times}})
        part = PoolReadings(read=True)
        pool_readings._kept(
            part,
            pool_readings.READERS["hot_carriers"],
            lambda: {at: {"MN": {"d": _AWKWARD[0]}}, swing: waves},
            lambda: VoltageReadings(
                {at: {"MN": {"d": _AWKWARD[1]}}},
                {swing: VoltageWaveforms(times, {"MN": {"d": times}})},
            ),
        )
        whole = HotCarriersReadings(pool=part, channels=channels_part({swing: period}))
        read = ChannelReadings(
            HotCarriersReadings.FromString(whole.SerializeToString())
        )
        self.assertEqual(list(read.currents()), [at])
        self.assertEqual(read.voltages().periods, {})
        (found,) = read.channels().values()
        # The channels' own times, every double in its order, as the
        # waveforms' share the same values (commit fcb4c4edb).
        self.assertEqual([_bits(t) for t in found.times], [_bits(t) for t in times])
        # By name, whatever the order that the channels gave them in.
        self.assertEqual(list(found.amperes), ["MN", "MP"])
        self.assertEqual(
            [_bits(v) for v in found.amperes["MN"]], [_bits(v) for v in _AWKWARD[4:]]
        )
        self.assertEqual(list(found.volts["MP"]), ["d", "s"])
        self.assertEqual(
            [_bits(v) for v in found.volts["MP"]["s"]],
            [_bits(v) for v in _AWKWARD[2:4]],
        )
        failed = HotCarriersReadings(pool=PoolReadings(read=True, error="twice"))
        with self.assertRaisesRegex(ElectromigrationError, "^twice$"):
            ChannelReadings(failed).currents()


def _logic() -> tuple[Spec[Any, Any], list[Condition]]:
    """The inverter's spec of an activity alone, at its nominal supply, and
    its conditions."""
    spec = inverter_spec(cls=LogicSpec, scales=(1.0,))
    return spec, conditions_of(spec, TECH, TARGET)


class FailureTest(unittest.TestCase):
    """A pool of channels that couldn't be read, as the readings record it,
    of its class and in its words (channel_readings.py's `FAILURES`): the
    hot carrier check reads its DC states, and reading its channels raises
    that failure as it was raised."""

    def test_each_failure(self) -> None:
        for failure in (
            DecodeError("Error parsing message with type 'ledare.spec.Preparation'"),
            # The plot reader's words of b"malformed plot", which the
            # readings' program records (pool_readings_tests.rs).
            RawFileError("unterminated header"),
            ChannelsError("cycling is simulated twice"),
        ):
            with self.subTest(failure=type(failure).__name__):
                whole = HotCarriersReadings(
                    pool=PoolReadings(spec=True, read=True),
                    failure_type=type(failure).__name__,
                    failure=str(failure),
                )
                read = ChannelReadings(
                    HotCarriersReadings.FromString(whole.SerializeToString())
                )
                self.assertEqual(read.currents(), {})
                self.assertEqual(read.voltages(), VoltageReadings({}, {}))
                with self.assertRaises(type(failure)) as raised:
                    read.channels()
                self.assertIs(type(raised.exception), type(failure))
                self.assertEqual(str(raised.exception), str(failure))


class InProcessTest(unittest.TestCase):
    def test_the_pools_read_once_for_every_check(self) -> None:
        """A sweep's hot carrier check reads the electromigration check's
        pool's currents and voltages, and its own pool's channels, of one
        run of the readings' program beside every other check's, as the
        readings action writes them once, after each pool's stages are
        planned (local_pool.py): of the inverter's activity alone, no DC
        state's, and its channels over its period at each condition of its
        use."""
        spec, conditions = _logic()
        ran = mock.Mock(wraps=programs.ran)
        with mock.patch.object(programs, "ran", ran):
            found = local_pool.readings_of(spec, TARGET, ["hot_carriers", "voltages"])
        self.assertEqual(
            [call.args[0] for call in ran.call_args_list],
            [local_pool.PLANNING] * 5 + [local_pool.READINGS],
        )
        self.assertEqual(
            [Path(call.args[1][0]).parent.name for call in ran.call_args_list[:5]],
            ["electromigration"] * 3 + ["hot_carriers"] * 2,
        )
        readings = ChannelReadings(
            HotCarriersReadings.FromString(found["hot_carriers"])
        )
        self.assertEqual(readings.currents(), {})
        self.assertEqual(readings.voltages(), VoltageReadings({}, {}))
        channels_read = readings.channels()
        self.assertEqual(
            list(channels_read), [At("cycling", c.describe()) for c in conditions]
        )
        for period in channels_read.values():
            self.assertEqual(sorted(period.amperes), ["MN", "MP"])


class SimulatedTest(unittest.TestCase):
    def test_the_static_drain_current_excludes_the_charges(self) -> None:
        """The cycling inverter's channels, planned by the hot carrier
        check's Rust planner with the channels' deck, simulated by the
        kernel and read by the readings' program on both PDKs
        (local_pool.py), beside its terminals' currents of the same
        transient, the electromigration check's pool's, over the activity's
        period at the use's first condition: where each device is off, its
        static drain current under 1 nA, its drain's terminal carries more
        than 1 uA at some times, its capacitances' current alone; and the
        static current is signed by its V_DS."""
        for pdk in (GF180, SKY130):
            with self.subTest(pdk=pdk.name):
                spec = inverter_spec(cls=LogicSpec, pdk=pdk, scales=(1.0,), celsius=90)
                found = local_pool.readings_of(
                    spec, "//t", ["hot_carriers", "electromigration"], max_conditions=1
                )
                (at, read), *rest = (
                    ChannelReadings(
                        HotCarriersReadings.FromString(found["hot_carriers"])
                    )
                    .channels()
                    .items()
                )
                self.assertEqual(rest, [])
                self.assertEqual(at.state, "cycling")
                currents = Readings(
                    PoolReadings.FromString(found["electromigration"])
                ).currents()
                self.assertEqual(list(currents), [at])
                terminals = currents[at]
                assert isinstance(terminals, Waveforms)
                # One transient's times, the period's, read both ways.
                np.testing.assert_array_equal(terminals.times, read.times)
                for flat in ("MN", "MP"):
                    static = np.abs(read.amperes[flat])
                    drain = np.abs(terminals.currents[flat]["d"])
                    self.assertEqual(len(static), len(drain))
                    # The period turns each device off once: at several of
                    # its times there, not one alone, its capacitances'
                    # current alone. The transient's two periods, which the
                    # in-process reading read whole, turn it off twice, at
                    # more than 5 times; the one period read here, at more
                    # than half of that (SKY130's PMOS at 5).
                    charges = (static < 1e-9) & (drain > 1e-6)
                    self.assertGreater(int(charges.sum()), 2, flat)
                    vds = read.volts[flat]["d"] - read.volts[flat]["s"]
                    signed = read.amperes[flat] != 0
                    self.assertTrue(np.any(signed), flat)
                    self.assertTrue(
                        np.all(
                            np.sign(read.amperes[flat][signed]) == np.sign(vds[signed])
                        )
                    )
                    # A copy of the currents negated has the opposite signs,
                    # which the comparison tells apart.
                    self.assertFalse(
                        np.any(
                            np.sign(-read.amperes[flat][signed]) == np.sign(vds[signed])
                        )
                    )


# A child process's code: an activity's channels read of a channel result's
# map, as a test or a fixture gives them in process, through the readings'
# encoding; it prints the readings' digest.
_CHANNELS_IN_A_PROCESS = """
import hashlib
import numpy as np
from ledare.signoff import channels_pb2
from ledare.signoff.channel_values import Channels
from ledare.signoff.electromigration.at import At
from ledare.signoff.hot_carriers.channel_readings import channels_part
from ledare.signoff.hot_carriers.channel_readings_pb2 import HotCarriersReadings
written = channels_pb2.ActivityChannels(times=[0.0, 1e-9])
for device in range(40):
    channel = written.channels[f"M{device}"]
    channel.amperes[:] = [0.0, device]
    channel.drain_volts[:] = [device, 0.0]
    channel.source_volts[:] = [0.0, -device]
result = channels_pb2.ActivityChannels.FromString(written.SerializeToString())
period = Channels(
    np.array(result.times),
    {name: np.array(c.amperes) for name, c in result.channels.items()},
    {
        name: {"s": np.array(c.source_volts), "d": np.array(c.drain_volts)}
        for name, c in result.channels.items()
    },
)
found = HotCarriersReadings(channels=channels_part({At("cycling", "tt"): period}))
print(hashlib.sha256(found.SerializeToString(deterministic=True)).hexdigest())
"""


class OrderTest(unittest.TestCase):
    def test_the_same_bytes_in_every_process(self) -> None:
        """An activity's channels, which the channels' results give of a
        map, whose order protobuf draws in each process, are the same
        readings' bytes in every process, each MOSFET by its name, its
        current first and then its terminals by theirs."""
        self.assertEqual(len(set(fresh_processes.printed(_CHANNELS_IN_A_PROCESS))), 1)


if __name__ == "__main__":
    unittest.main()
