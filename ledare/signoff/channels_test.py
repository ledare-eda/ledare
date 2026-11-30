# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests signoff/channels.py, the channels that the hot carrier check reads:
a channels' deck, which saves each device's currents, and a metered
device's channel vector; each MOSFET's channel current read of a made-up
transient of the inverter of Ledare's electromigration tests, its static
drain current signed by its V_DS, where its terminals' currents mislead;
and the cycling inverter's transient, planned, simulated and read by the
Rust programs that a block's actions run, with the channels' deck on both
PDKs (local_pool.py), its channels' static drain currents against its
terminals' there. What the check holds of such channels is
hot_carriers/hot_carriers_tests.rs's."""

from __future__ import annotations

import unittest
from collections.abc import Mapping, Sequence
from typing import Any

import numpy as np

from ledare import units
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.schematic import Block
from ledare.signoff import channels, local_pool
from ledare.signoff.channel_values import Channels
from ledare.signoff.electromigration.entering import Waveforms
from ledare.signoff.electromigration.testing import (
    BiasedSpec,
    LogicSpec,
    inverter,
    inverter_spec,
    lifetime,
)
from ledare.signoff.electromigration.testing_pb2 import Use
from ledare.signoff.hot_carriers.channel_readings import ChannelReadings
from ledare.signoff.hot_carriers.channel_readings_pb2 import HotCarriersReadings
from ledare.signoff.readings import Readings
from ledare.signoff.readings_pb2 import PoolReadings
from ledare.signoff.symmetry import operating_point
from ledare.sim import rawfile
from ledare.sim.simulator import Result, Tran
from ledare.spec.conditions import Condition
from ledare.spec.spec import dc_states

GF180 = pdk_lib.load("gf180mcuD")
SKY130 = pdk_lib.load("sky130A")


class PartsTest(unittest.TestCase):
    def test_a_channels_deck_saves_each_devices_currents(self) -> None:
        deck = "* t\nM1 d g s b n\n\n.control\nsave v(d)\ntran 1n 2n\n.endc\n"
        found = channels.channel_deck(deck)
        self.assertIn("\n.options savecurrents_bsim4\n.control\nsave v(d)\n", found)
        with self.assertRaisesRegex(channels.ChannelsError, "one control section"):
            channels.channel_deck(deck + "\n.control\n")

    def test_a_metered_devices_channel_vector(self) -> None:
        """By its metered instance, whatever the cell's device is named, of a
        subcircuit's cell or a bare device's; never the tenth's for the
        first."""
        names = [
            "i(@m.xmetered1.m0[id])",
            "i(@m.xmetered1.m0[ibd])",
            "i(@m.xmetered10.msky130_fd_pr__nfet_01v8[id])",
            "i(@mmetered2[id])",
        ]
        self.assertEqual(channels.channel_vector(names, 1), "i(@m.xmetered1.m0[id])")
        self.assertEqual(
            channels.channel_vector(names, 10),
            "i(@m.xmetered10.msky130_fd_pr__nfet_01v8[id])",
        )
        self.assertEqual(channels.channel_vector(names, 2), "i(@mmetered2[id])")
        with self.assertRaisesRegex(channels.ChannelsError, "has 0 channel currents"):
            channels.channel_vector(names, 3)


def _inverter_result(
    vds: Mapping[str, Sequence[float]],
    terminals: Mapping[str, tuple[Sequence[float], Sequence[float]]],
    static: Mapping[str, Sequence[float]],
) -> tuple[Block, Block, Result]:
    """A made-up transient of the metered copy of the inverter's testbench,
    at three times 1 ns apart: each device's V_DS, `vds`, its source at
    0 V, the currents into its drain and its source, `terminals`, and its
    static drain current, `static`, by device, each at its place in the
    metered copy (`operating_point.metered`)."""
    p = units.um(1)
    dut = inverter(p, GF180)
    spec = BiasedSpec(dut, GF180, p, requirements=Use(lifetime=lifetime()))
    (midway,) = dc_states(BiasedSpec)
    bench = midway.testbench(spec, Condition(GF180))
    vectors: dict[str, Any] = {"time": np.array([0.0, 1e-9, 2e-9])}
    for k, (name, _, _) in enumerate(operating_point.flat_devices(dut)):
        vectors[f"v(metered{k}_d)"] = np.array(vds[name], dtype=np.float64)
        for terminal in ("s", "g", "b"):
            vectors[f"v(metered{k}_{terminal})"] = np.zeros(3)
        drain, source = terminals[name]
        vectors[f"i(vvmetered{k}_d)"] = np.array(drain, dtype=np.float64)
        vectors[f"i(vvmetered{k}_s)"] = np.array(source, dtype=np.float64)
        vectors[f"i(@m.xmetered{k}.m0[id])"] = np.array(static[name], dtype=np.float64)
    plot = rawfile.Plot("transient analysis", vectors, list(vectors))
    return bench, dut, Result(Tran(1e-12, 2e-9), plot)


class ChannelsTest(unittest.TestCase):
    """A channel's current over a period is its static drain current, not
    its terminals', on fixtures where the terminals' currents mislead: an
    off device whose drain and source carry its capacitances' currents,
    which enter at one and leave at the other, and a conducting one whose
    source charges a capacitance, so that both terminals take current in;
    each of both polarities, the inverter's MN and MP. That the hot carrier
    check holds each so is hot_carriers_tests.rs's, of these channels built
    by hand there, which `_assert_as_handed` holds this reading to, its
    times and its devices' voltages as well as their currents."""

    def _read(
        self,
        vds: float,
        terminals: tuple[Sequence[float], Sequence[float]],
        static: float,
    ) -> Channels:
        """MN and MP alike, each at `vds` of its polarity's sign at the
        second time, its terminals' currents `terminals` of the same sign
        and its static drain current `static`, as `channels_of` reads them
        and `channels_from` gives them to the check."""
        signs = {"MP": -1.0, "MN": 1.0}
        bench, dut, result = _inverter_result(
            {name: [0.0, sign * vds, 0.0] for name, sign in signs.items()},
            {
                name: (
                    [sign * v for v in terminals[0]],
                    [sign * v for v in terminals[1]],
                )
                for name, sign in signs.items()
            },
            {name: [0.0, static, 0.0] for name in signs},
        )
        return channels.channels_from(
            channels.channels_of(bench, dut, result, 0.0, 2e-9)
        )

    def _assert_as_handed(self, read: Channels, static: float) -> None:
        """`read` is, to the last bit, the period that
        hot_carriers_tests.rs's `inverter_findings` builds by hand and holds
        the check to, so that what the check holds there is what this
        reading gives it: at 0, 1 and 2 ns, MN's drain at 3 V at the second
        time and MP's at -3 V, 0 V at the others, each source at 0 V, and
        each channel's current `static` there, signed by its V_DS."""
        self.assertEqual(list(read.amperes), ["MN", "MP"])
        self.assertEqual(list(read.volts), ["MN", "MP"])
        np.testing.assert_array_equal(read.times, [0.0, 1e-9, 2e-9])
        for flat, sign in (("MN", 1.0), ("MP", -1.0)):
            with self.subTest(device=flat):
                np.testing.assert_array_equal(
                    read.volts[flat]["d"], [0.0, sign * 3.0, 0.0]
                )
                np.testing.assert_array_equal(read.volts[flat]["s"], [0.0, 0.0, 0.0])
                np.testing.assert_array_equal(
                    read.amperes[flat], [0.0, sign * static, 0.0]
                )

    def test_an_off_device_whose_terminals_carry_its_capacitances_reads_none(
        self,
    ) -> None:
        """2 uA into its drain and out of its source, which the terminals'
        reading would take for its channel's, at 3 V; its static drain
        current is none."""
        read = self._read(3.0, ([0.0, 2e-6, 0.0], [0.0, -2e-6, 0.0]), 0.0)
        self._assert_as_handed(read, 0.0)

    def test_a_conducting_device_whose_source_charges_a_capacitance_reads_it(
        self,
    ) -> None:
        """20 uA through its channel, and 30 uA into its source's
        capacitance, so that 20 uA enters its drain and 10 uA its source,
        which the terminals' reading would take for none; its static drain
        current is 20 uA, signed by its V_DS: from the drain to the source of
        the NMOS, back of the PMOS."""
        read = self._read(3.0, ([0.0, 2e-5, 0.0], [0.0, 1e-5, 0.0]), 2e-5)
        self._assert_as_handed(read, 2e-5)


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


if __name__ == "__main__":
    unittest.main()
