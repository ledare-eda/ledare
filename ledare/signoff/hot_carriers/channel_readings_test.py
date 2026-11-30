# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests channel_readings.py and the hot carrier check's readings as the
pool's readings action writes them (signoff/pool_readings.py): its channels
through a file, every double and its order kept; none where its DC states'
reading raised; a pool of channels that can't be read, its manifest or a
result that doesn't parse, as each malformation fails the hot carrier
check's reading of its channels of its class and in its words, and leaves
every other check's readings the same bytes; anything else failing the
readings action; and both pools read once for every check, by the Rust
programs that a sweep runs in process (local_pool.py)."""

from __future__ import annotations

import struct
import tempfile
import unittest
from collections.abc import Callable, Mapping
from pathlib import Path
from typing import Any
from unittest import mock

import numpy as np
from google.protobuf.message import DecodeError

from ledare.layout.tech import Tech
from ledare.pdk import answers_files
from ledare.signoff import (
    channels,
    fresh_processes,
    local_pool,
    pool,
    pool_readings,
    pool_simulations,
    programs,
)
from ledare.signoff.channel_values import Channels, ChannelsError
from ledare.signoff.electromigration.at import At
from ledare.signoff.electromigration.entering import Waveforms
from ledare.signoff.electromigration.shapes import ElectromigrationError
from ledare.signoff.electromigration.simulation import conditions_of
from ledare.signoff.electromigration.testing import GF180, LogicSpec, inverter_spec
from ledare.signoff.hot_carriers.channel_readings import ChannelReadings
from ledare.signoff.hot_carriers.channel_readings_pb2 import HotCarriersReadings
from ledare.signoff.readings import VoltageReadings, VoltageWaveforms
from ledare.signoff.readings_pb2 import PoolReadings
from ledare.sim import session_pb2
from ledare.sim.rawfile import RawFileError
from ledare.spec import preparation, preparation_pb2
from ledare.spec.conditions import Condition
from ledare.spec.spec import Spec

TARGET = "//t:inverter"
TECH = Tech(GF180)

# Doubles that a decimal or a float32 would round: their bits are the test.
_AWKWARD = (0.1 + 0.2, 1e-300, -5e-324, 1.0 / 3.0, 2.0**-1074, 1e308)


def _bits(value: float) -> bytes:
    return struct.pack("<d", value)


class EncodingTest(unittest.TestCase):
    def test_channels_and_the_states_alone(self) -> None:
        """The DC states' currents and voltages without the activities'
        periods, and the channels, every double and its order kept through a
        file; none of the channels where reading the DC states raised."""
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
        reads = pool_readings.READERS["hot_carriers"]
        part = pool_readings._part(
            reads,
            lambda: {at: {"MN": {"d": _AWKWARD[0]}}, swing: waves},
            lambda: VoltageReadings(
                {at: {"MN": {"d": _AWKWARD[1]}}},
                {swing: VoltageWaveforms(times, {"MN": {"d": times}})},
            ),
        )
        whole = pool_readings._channels_part(part, lambda: {swing: period})
        read = ChannelReadings(
            HotCarriersReadings.FromString(whole.SerializeToString())
        )
        self.assertEqual(list(read.currents()), [at])
        self.assertEqual(read.voltages().periods, {})
        (found,) = read.channels().values()
        # The channels' own times, every double in its order, as the
        # waveforms' share the same values (!1360's review).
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

        def twice() -> Any:
            raise ElectromigrationError("twice")

        def unread() -> dict[At, Channels]:
            raise AssertionError("read the channels")

        failed = pool_readings._channels_part(
            pool_readings._part(reads, twice, twice), unread
        )
        self.assertEqual((failed.pool.error, list(failed.channels)), ("twice", []))
        with self.assertRaisesRegex(ElectromigrationError, "^twice$"):
            ChannelReadings(failed).currents()


def _logic() -> tuple[Spec[Any, Any], list[Condition]]:
    """The inverter's spec of an activity alone, at its nominal supply, and
    its conditions."""
    spec = inverter_spec(cls=LogicSpec, scales=(1.0,))
    return spec, conditions_of(spec, TECH, TARGET)


def _broken(
    spec: Spec[Any, Any], conditions: list[Condition], flavor: str, directory: Path
) -> pool.Simulations:
    """The pool of channels that its plan names, each result of which is
    `flavor`: a result that doesn't parse ("proto") or whose waveforms
    don't ("raw")."""
    catalog = channels.catalog(spec, conditions)
    planned = preparation_pb2.Preparation(identity=catalog.identity)
    for entry in catalog.entries:
        invocation = planned.invocations.add(id=entry.id, complete=True)
        session = invocation.sessions.add(digest=flavor)
        session.commands.append("tran")
        session.plot_prefixes.append("transient")
    if flavor == "proto":
        (directory / f"{flavor}.binpb").write_bytes(b"\xff")
    else:
        result = session_pb2.SessionResult(request_digest=flavor)
        result.waveforms.add(name="0_0.raw", raw=b"malformed plot")
        (directory / f"{flavor}.binpb").write_bytes(result.SerializeToString())
    return pool.Simulations(planned, preparation.Results([directory]))


def _manifest(directory: Path) -> Callable[[], pool.Simulations]:
    """What loads a pool of channels whose manifest doesn't parse, as the
    readings action loads it (`_channel_simulations`)."""
    manifest = directory / "manifest.binpb"
    manifest.write_bytes(b"\xff")

    def loaded() -> pool.Simulations:
        planned = preparation_pb2.Preparation.FromString(manifest.read_bytes())
        return pool.Simulations(planned, preparation.Results([], [], planned.combined))

    return loaded


class MalformedChannelsTest(unittest.TestCase):
    """A pool of channels that can't be read: the hot carrier check's
    readings record it, of its class and in its words, which reading its
    channels raises; every other check's readings are the same bytes; the
    DC states, of a pool that reads nothing here, as the check reads
    them."""

    def _written(
        self, spec: Spec[Any, Any], channel_pool: Callable[[], pool.Simulations] | None
    ) -> Mapping[str, PoolReadings | HotCarriersReadings]:
        empty = pool.Simulations(preparation_pb2.Preparation(), preparation.Results())
        with (
            mock.patch.object(pool_simulations, "bound", return_value=[]),
            mock.patch.object(pool_readings, "prepared", return_value={}),
            mock.patch.object(
                pool_readings, "voltages", return_value=VoltageReadings({}, {})
            ),
        ):
            return pool_readings.written(
                spec,
                TARGET,
                GF180,
                TECH,
                list(pool_readings.READERS),
                empty,
                channel_simulations=channel_pool,
            )

    def test_each_malformation(self) -> None:
        spec, conditions = _logic()
        baseline = self._written(spec, None)
        directory = Path(tempfile.mkdtemp())
        malformed: dict[str, tuple[Callable[[], pool.Simulations], type[Exception]]] = {
            "manifest": (_manifest(directory), DecodeError),
            "proto": (
                lambda: _broken(spec, conditions, "proto", directory),
                DecodeError,
            ),
            "raw": (lambda: _broken(spec, conditions, "raw", directory), RawFileError),
        }
        for flavor, (loaded, failure) in malformed.items():
            with self.subTest(flavor=flavor):
                # What the check's own reading of them raised.
                with self.assertRaises(failure) as raised:
                    own = loaded()
                    channels.bound(own.planned, own.results, spec, conditions)
                found = self._written(spec, loaded)
                for check, message in baseline.items():
                    if check == "hot_carriers":
                        continue
                    self.assertEqual(
                        found[check].SerializeToString(deterministic=True),
                        message.SerializeToString(deterministic=True),
                        check,
                    )
                whole = found["hot_carriers"]
                assert isinstance(whole, HotCarriersReadings)
                self.assertEqual(whole.failure_type, failure.__name__)
                read = ChannelReadings(
                    HotCarriersReadings.FromString(whole.SerializeToString())
                )
                read.currents()
                read.voltages()
                with self.assertRaises(failure) as again:
                    read.channels()
                self.assertIs(type(again.exception), type(raised.exception))
                self.assertEqual(str(again.exception), str(raised.exception))

    def test_a_channels_error(self) -> None:
        """What the channels' bench can't read, as an activity simulated
        twice, is the check's alone."""
        spec, _ = _logic()
        with mock.patch.object(
            channels, "bound", side_effect=ChannelsError("cycling is simulated twice")
        ):
            found = self._written(
                spec,
                lambda: pool.Simulations(
                    preparation_pb2.Preparation(), preparation.Results()
                ),
            )
        whole = found["hot_carriers"]
        assert isinstance(whole, HotCarriersReadings)
        self.assertEqual(
            (whole.failure_type, whole.failure),
            ("ChannelsError", "cycling is simulated twice"),
        )
        with self.assertRaisesRegex(ChannelsError, "^cycling is simulated twice$"):
            ChannelReadings(whole).channels()

    def test_anything_else_fails_the_readings_action(self) -> None:
        spec, _ = _logic()
        with (
            mock.patch.object(channels, "bound", side_effect=RuntimeError("a bug")),
            self.assertRaisesRegex(RuntimeError, "^a bug$"),
        ):
            self._written(
                spec,
                lambda: pool.Simulations(
                    preparation_pb2.Preparation(), preparation.Results()
                ),
            )


class CommandLineTest(unittest.TestCase):
    def test_a_malformed_manifest_is_the_hot_carrier_checks_alone(self) -> None:
        """The readings action's command line, given a pool of channels whose
        manifest doesn't parse, loads it only where the hot carrier check
        reads its channels: the voltage check's readings are the bytes that
        a good manifest gives, and the hot carrier check's record the
        DecodeError."""
        spec, _ = _logic()
        directory = Path(tempfile.mkdtemp())
        circuit = directory / "circuit.binpb"
        circuit.write_bytes(spec.dut.package.SerializeToString())
        good = directory / "good.binpb"
        good.write_bytes(preparation_pb2.Preparation().SerializeToString())
        bad = directory / "bad.binpb"
        bad.write_bytes(b"\xff")
        empty = pool.Simulations(preparation_pb2.Preparation(), preparation.Results())

        def run(manifest: Path, name: str) -> tuple[bytes, HotCarriersReadings]:
            held = directory / f"{name}_voltages.binpb"
            hot = directory / f"{name}_hot_carriers.binpb"
            with (
                mock.patch.object(
                    pool_readings.block_spec, "from_arguments", return_value=spec
                ),
                mock.patch.object(pool, "simulations_of", return_value=empty),
                mock.patch.object(pool_simulations, "bound", return_value=[]),
                mock.patch.object(pool_readings, "prepared", return_value={}),
                mock.patch.object(
                    pool_readings, "voltages", return_value=VoltageReadings({}, {})
                ),
                mock.patch.object(channels, "bound", return_value={}),
            ):
                code = pool_readings.main(
                    [
                        "--block=" + TARGET,
                        "--pdk=gf180mcuD",
                        f"--circuit={circuit}",
                        "--generator=unused:unused",
                        f"--pool-answers={answers_files.path('gf180mcuD', 'pool')}",
                        "--simulation-manifest=unused",
                        f"--channel-manifest={manifest}",
                        f"--readings=voltages={held}",
                        f"--readings=hot_carriers={hot}",
                    ]
                )
            self.assertEqual(code, 0)
            return held.read_bytes(), HotCarriersReadings.FromString(hot.read_bytes())

        held, hot = run(good, "good")
        self.assertEqual((hot.failure_type, hot.failure), ("", ""))
        broken_held, broken_hot = run(bad, "bad")
        self.assertEqual(broken_held, held)
        self.assertEqual(broken_hot.failure_type, "DecodeError")
        with self.assertRaises(DecodeError):
            ChannelReadings(broken_hot).channels()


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


# A child process's code: an activity's channels read of a channel result's
# map, as signoff/channels.py reads them, through the readings' encoding;
# it prints the readings' digest.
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
