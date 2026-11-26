"""Tests hot_carriers.py and signoff/channels.py: a channel's current,
from a DC
state's terminals and from a transient's static drain current, each MOSFET
at its class's least length against Ledare's estimates of GF180MCU's
14.1.4.1 a and e on both PDKs, and of b where a module states a device
aging-critical, with currents and voltages made up for it, and the report
of a target; and the action's program, hot_carriers_main.py,
on the inverter of Ledare's electromigration tests, simulated in process,
its channels' static drain currents against its terminals' there."""

from __future__ import annotations

import math
import tempfile
import unittest
from collections.abc import Callable, Mapping, Sequence
from pathlib import Path
from typing import Any

import numpy as np

from ledare import units
from ledare.circuit import circuit_pb2
from ledare.layout.tech import Tech
from ledare.pdk import answers_files, check_estimates, pdk_pb2, signoff_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import signoff as signoff_lib
from ledare.quantity.quantity import value_in
from ledare.schematic.intents import AgingCritical
from ledare.schematic.schematic import Block, Netlist, ground, inp, out, supply
from ledare.signoff import channels, pool_readings
from ledare.signoff import readings as signoff_readings
from ledare.signoff.channels import Channels
from ledare.signoff.channels_pb2 import ActivityChannels
from ledare.signoff.electromigration import simulation
from ledare.signoff.electromigration.at import At
from ledare.signoff.electromigration.simulation import conditions_of
from ledare.signoff.electromigration.simulation_pb2 import ActivityTerminals
from ledare.signoff.electromigration.testing import (
    LogicSpec,
    inverter,
    inverter_spec,
    midway_bench,
)
from ledare.signoff.hot_carriers import hot_carriers, hot_carriers_main
from ledare.signoff.hot_carriers import hot_carriers_report_pb2 as report_pb2
from ledare.signoff.hot_carriers.channel_readings import ChannelReadings
from ledare.signoff.hot_carriers.hot_carriers import Readings
from ledare.signoff.symmetry import operating_point
from ledare.sim import rawfile
from ledare.sim.simulator import Result, Tran
from ledare.spec import preparation
from ledare.spec.bench import (
    Bench,
    MeasurementData,
    Simulation,
    measurement,
    use,
)
from ledare.spec.conditions import Condition
from ledare.spec.spec import Spec, activities

GF180 = pdk_lib.load("gf180mcuD")
SKY130 = pdk_lib.load("sky130A")

# The activity of the made-up readings, at one condition, and a DC state.
_AT = At("cycling", "tt")
_STATE = At("midway", "tt")


def _read(
    spec: Spec[Any, Any] | None,
    target: str,
    read: Callable[[Spec[Any, Any], Sequence[Condition]], Readings],
) -> ChannelReadings:
    """The check's readings of `spec`, `target`'s, the pool's part what
    `read` gives, as a test builds them in process
    (signoff/pool_readings.py's `of_spec`)."""
    found = pool_readings.of_spec(
        spec,
        target,
        spec.pdk.name if spec is not None else "",
        "hot_carriers",
        currents=lambda spec, conditions: dict(read(spec, conditions).currents),
        voltages=lambda spec, conditions: signoff_readings.VoltageReadings(
            read(spec, conditions).voltages, {}
        ),
        channels=lambda spec, conditions: read(spec, conditions).channels,
    )
    assert isinstance(found, ChannelReadings)
    return found


def _filled(pdk: pdk_lib.Pdk) -> check_estimates.Filled[signoff_pb2.Signoff]:
    """`pdk`'s answers filled from Ledare's estimates, as the action fills
    them."""
    return check_estimates.filled(
        signoff_lib.load(pdk), hot_carriers_main.estimated(pdk)
    )


def _mosfet(
    name: str = "M1",
    polarity: circuit_pb2.Polarity = circuit_pb2.NMOS,
    length_nm: int = 280,
    multiplier: int = 1,
) -> circuit_pb2.Device:
    """A core MOSFET 1 um wide a multiple, in two fingers, at
    `length_nm`."""
    return circuit_pb2.Device(
        name=name,
        mosfet=circuit_pb2.Mosfet(
            d="d",
            g="g",
            s="s",
            b="b",
            device_class="core",
            polarity=polarity,
            finger_width_nm=500,
            length_nm=length_nm,
            fingers=2,
            multiplier=multiplier,
        ),
    )


def _readings(flat: str, current_a: Sequence[float], vds: Sequence[float]) -> Readings:
    """An activity's period at one condition in which device `flat`'s
    channel carries `current_a`, positive from its drain to its source, at
    a V_DS of `vds`, its source at 0 V, one time each, 1 ns apart."""
    times = np.arange(len(vds)) * 1e-9
    return Readings(
        {},
        {},
        {
            _AT: Channels(
                times,
                {flat: np.array(current_a, dtype=np.float64)},
                {flat: {"d": np.array(vds), "s": np.zeros(len(vds))}},
            )
        },
    )


def _found(
    device: circuit_pb2.Device,
    readings: Readings,
    pdk: pdk_lib.Pdk = GF180,
    flat: str = "",
    instances: Sequence[str] = (),
    states: Sequence[str] = (),
    aging_critical: Sequence[str] = (),
) -> tuple[list[report_pb2.HotCarrierDevice], int]:
    return hot_carriers.device_findings(
        pdk,
        _filled(pdk).answers.hot_carriers.limits,
        [(flat or device.name, instances, device)],
        readings,
        states,
        aging_critical,
    )


class PartsTest(unittest.TestCase):
    def test_a_dc_states_channel_current_enters_one_and_leaves_the_other(
        self,
    ) -> None:
        """The lesser of the two, positive from the drain to the source; none
        where both enter."""
        found = hot_carriers.through(
            np.array([5e-5, -2e-5, 3e-5]), np.array([-4e-5, 3e-5, 1e-5])
        )
        np.testing.assert_allclose(found, [4e-5, -2e-5, 0.0])

    def test_a_channels_squares_count_its_fingers_and_multiples(self) -> None:
        self.assertAlmostEqual(hot_carriers.squares(_mosfet().mosfet), 1000 / 280)
        self.assertAlmostEqual(
            hot_carriers.squares(_mosfet(multiplier=3).mosfet), 3000 / 280
        )

    def test_arrays_of_two_dimensions_as_numpy_broadcast_them(self) -> None:
        found = hot_carriers.through(np.array([[2.0], [-3.0]]), np.array([-1.0, 4.0]))
        np.testing.assert_array_equal(found, np.array([[1.0, 0.0], [0.0, -3.0]]))

    def test_a_report_of_channels_of_two_dimensions(self) -> None:
        """Channels read in process whose times are of two dimensions, as
        the Python read them: of two samples a row, its TypeError where it
        made a time a float, not read flat; of one, the report of one."""

        def shaped(
            shape: tuple[int, ...], samples: int
        ) -> Callable[[Spec[Any, Any], Sequence[Condition]], Readings]:
            def read(spec: Spec[Any, Any], conditions: Sequence[Condition]) -> Readings:
                made = _made_up(spec, conditions)
                return Readings(
                    made.currents,
                    made.voltages,
                    {
                        at: Channels(
                            c.times[:samples].reshape(shape),
                            {d: v[:samples] for d, v in c.amperes.items()},
                            {
                                d: {t: v[:samples] for t, v in each.items()}
                                for d, each in c.volts.items()
                            },
                        )
                        for at, c in made.channels.items()
                    },
                )

            return read

        spec = inverter_spec(cls=LogicSpec)

        def report(
            read: Callable[[Spec[Any, Any], Sequence[Condition]], Readings],
        ) -> report_pb2.HotCarriersReport:
            return hot_carriers.measure_target(
                spec.dut.package, GF180, _filled(GF180), _read(spec, "//t", read), "//t"
            )

        with self.assertRaisesRegex(TypeError, "only length-1 arrays"):
            report(shaped((1, 2), 2))
        self.assertEqual(
            report(shaped((1, 1), 1)).SerializeToString(),
            report(shaped((1,), 1)).SerializeToString(),
        )

        # Times of NumPy's scalar, which NumPy indexes in its own words, and
        # of an array of no dimensions, in an array's.
        def scalar(
            made: Any,
        ) -> Callable[[Spec[Any, Any], Sequence[Condition]], Readings]:
            def read(spec: Spec[Any, Any], conditions: Sequence[Condition]) -> Readings:
                found = _made_up(spec, conditions)
                return Readings(
                    found.currents,
                    found.voltages,
                    {
                        at: Channels(made, c.amperes, c.volts)
                        for at, c in found.channels.items()
                    },
                )

            return read

        with self.assertRaisesRegex(IndexError, "^invalid index to scalar variable"):
            report(scalar(np.float64(0.0)))
        with self.assertRaisesRegex(IndexError, "^too many indices for array"):
            report(scalar(np.array(0.0)))

    def test_each_pdks_figures_are_ledares(self) -> None:
        """Half of each class's most V_DS and 100 nA a square, Ledare's rough
        estimates on both PDKs, a guideline of GF180MCU's: gf180mcuD answers
        each figure unchecked, sky130A the whole hazard."""
        for pdk in (GF180, SKY130):
            with self.subTest(pdk=pdk.name):
                own = signoff_lib.load(pdk).hot_carriers
                filled = _filled(pdk)
                answer = filled.answers.hot_carriers
                self.assertTrue(answer.guideline)
                self.assertEqual(
                    answer.source, "GF180MCU design manual, 14.1.4.1 a, b and e"
                )
                self.assertEqual(answer.limits.drain.fraction, 0.5)
                self.assertEqual(value_in(answer.limits.current.per_square, "nA"), 100)
                self.assertEqual(
                    [fill.name for fill in filled.of("hot_carriers")],
                    ["estimated_hot_carriers", "estimated_hot_carriers_current"],
                )
                if pdk is GF180:
                    self.assertTrue(own.limits.drain.HasField("unchecked"))
                    self.assertTrue(own.limits.current.HasField("unchecked"))
                else:
                    self.assertTrue(own.HasField("unchecked"))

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
    dut = inverter(units.um(1), GF180)
    bench = midway_bench(dut, Condition(GF180))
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
    its terminals' (signoff/channels.py), on fixtures where the terminals'
    currents
    mislead: an off device whose drain and source carry its capacitances'
    currents, which enter at one and leave at the other, and a conducting
    one whose source charges a capacitance, so that both terminals take
    current in; each of both polarities, the inverter's MN and MP."""

    def _held(
        self,
        vds: float,
        terminals: tuple[Sequence[float], Sequence[float]],
        static: float,
    ) -> tuple[list[report_pb2.HotCarrierDevice], Channels]:
        """MN and MP alike, each at `vds` of its polarity's sign at the
        second time, its terminals' currents `terminals` of the same sign
        and its static drain current `static`, as `channels_of` reads them
        and the check holds them."""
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
        read = channels.channels_from(
            channels.channels_of(bench, dut, result, 0.0, 2e-9)
        )
        found, _ = hot_carriers.device_findings(
            GF180,
            _filled(GF180).answers.hot_carriers.limits,
            operating_point.flat_devices(dut),
            Readings({}, {}, {_AT: read}),
            [],
        )
        return found, read

    def test_an_off_device_whose_terminals_carry_its_capacitances_isnt_held(
        self,
    ) -> None:
        """2 uA into its drain and out of its source, which the terminals'
        reading would take for its channel's, above its floor of 0.36 uA,
        at 3 V, above half of 3.63 V; its static drain current is none."""
        terminals = ([0.0, 2e-6, 0.0], [0.0, -2e-6, 0.0])
        self.assertAlmostEqual(
            float(hot_carriers.through(np.array([2e-6]), np.array([-2e-6]))[0]), 2e-6
        )
        found, read = self._held(3.0, terminals, 0.0)
        self.assertEqual(len(found), 2)
        for device in found:
            with self.subTest(device=device.device):
                self.assertFalse(device.drain.over)
                self.assertEqual(device.drain.value, 0.0)
        np.testing.assert_allclose(read.amperes["MN"], [0.0, 0.0, 0.0])

    def test_a_conducting_device_whose_source_charges_a_capacitance_is_held(
        self,
    ) -> None:
        """20 uA through its channel, and 30 uA into its source's
        capacitance, so that 20 uA enters its drain and 10 uA its source,
        which the terminals' reading would take for none; its static drain
        current is 20 uA, signed by its V_DS: from the drain to the source of
        the NMOS, back of the PMOS."""
        terminals = ([0.0, 2e-5, 0.0], [0.0, 1e-5, 0.0])
        self.assertEqual(
            float(hot_carriers.through(np.array([2e-5]), np.array([1e-5]))[0]), 0.0
        )
        found, read = self._held(3.0, terminals, 2e-5)
        np.testing.assert_allclose(read.amperes["MN"], [0.0, 2e-5, 0.0])
        np.testing.assert_allclose(read.amperes["MP"], [0.0, -2e-5, 0.0])
        self.assertEqual(len(found), 2)
        for device in found:
            with self.subTest(device=device.device):
                self.assertTrue(device.drain.over)
                self.assertAlmostEqual(device.drain.value, 3.0)
                self.assertAlmostEqual(device.drain.current_ua, 20)


class FindingsTest(unittest.TestCase):
    def test_a_least_length_device_above_both_figures_is_over(self) -> None:
        """50 uA, over its floor of 0.36 uA, at 3 V, over half of 3.63 V."""
        (device,), longer = _found(_mosfet(), _readings("M1", [5e-5, 0], [3.0, 0.0]))
        self.assertEqual(longer, 0)
        self.assertEqual(device.device, "M1")
        self.assertAlmostEqual(device.floor_ua, 100e-3 * 1000 / 280)
        drain = device.drain
        self.assertEqual((drain.item, drain.over), ("M1: V_DS", True))
        self.assertAlmostEqual(drain.limit, 1.815)
        self.assertAlmostEqual(drain.ratio, 3.0 / 1.815)
        self.assertAlmostEqual(drain.current_ua, 50)
        self.assertEqual((drain.state, drain.condition), ("cycling", "tt"))

    def test_a_device_below_either_figure_isnt(self) -> None:
        """At 1.5 V, below the fraction; and at 3 V, but with 0.2 uA, below
        its floor, while its 50 uA run at 0.2 V, which is its worst."""
        for current, vds, value in (
            ([5e-5, 0], [1.5, 0.0], 1.5),
            ([2e-7, 5e-5], [3.0, 0.2], 0.2),
        ):
            with self.subTest(vds=vds):
                (device,), _ = _found(_mosfet(), _readings("M1", current, vds))
                self.assertFalse(device.drain.over)
                self.assertAlmostEqual(device.drain.value, value)

    def test_a_current_against_its_v_ds_is_none(self) -> None:
        (device,), _ = _found(_mosfet(), _readings("M1", [-5e-5, 0], [3.0, 0.0]))
        self.assertEqual((device.drain.value, device.drain.over), (0.0, False))
        self.assertEqual(list(device.forward) + list(device.reverse), [])

    def test_a_multiples_floor_is_its_multiples(self) -> None:
        """Three multiples conduct at 1.07 uA: 1 uA at 3 V is below it, and
        above one multiple's 0.36 uA."""
        (device,), _ = _found(
            _mosfet(multiplier=3), _readings("M1", [1e-6, 0], [3.0, 0.0])
        )
        self.assertAlmostEqual(device.floor_ua, 0.3 * 1000 / 280)
        self.assertAlmostEqual(device.width_um, 3.0)
        self.assertFalse(device.drain.over)
        (device,), _ = _found(_mosfet(), _readings("M1", [1e-6, 0], [3.0, 0.0]))
        self.assertTrue(device.drain.over)

    def test_a_longer_device_isnt_held(self) -> None:
        found, longer = _found(
            _mosfet(length_nm=560), _readings("M1", [5e-5, 0], [3.0, 0.0])
        )
        self.assertEqual((found, longer), ([], 1))

    def test_a_dc_state_is_held_by_its_terminals_current(self) -> None:
        """50 uA into the drain and out of the source at 3 V, at a DC state
        of the electromigration check's pool, where no charge flows."""
        readings = Readings(
            {_STATE: {"M1": {"d": 5e-5, "s": -5e-5, "g": 0.0, "b": 0.0}}},
            {_STATE: {"M1": {"d": 3.0, "s": 0.0, "g": 1.0, "b": 0.0}}},
            {},
        )
        (device,), _ = _found(_mosfet(), readings, states=["midway"])
        self.assertTrue(device.drain.over)
        self.assertEqual((device.drain.state, device.drain.time_s), ("midway", 0.0))
        self.assertAlmostEqual(device.drain.current_ua, 50)

    def test_a_nested_childs_device_is_named_by_its_path(self) -> None:
        (device,), _ = _found(
            _mosfet(),
            _readings("XX1.XX3.M1", [5e-5, 0], [3.0, 0.0]),
            flat="XX1.XX3.M1",
            instances=("X1", "X3"),
        )
        self.assertEqual(device.device, "X1/X3:M1")
        self.assertEqual(device.drain.item, "X1/X3:M1: V_DS")
        self.assertTrue(device.drain.over)

    def test_an_nmos_that_conducts_each_way_at_a_high_v_ds_is_bidirectional(
        self,
    ) -> None:
        """50 uA at 3 V from its drain to its source, and 40 uA at 2.5 V
        back, the weaker way's."""
        (device,), _ = _found(
            _mosfet(), _readings("M1", [5e-5, -4e-5, 0], [3.0, -2.5, 0.0])
        )
        found = device.bidirectional
        self.assertEqual((found.item, found.over), ("M1: bidirectional", True))
        self.assertAlmostEqual(found.value, 2.5)
        self.assertAlmostEqual(found.current_ua, 40)
        self.assertAlmostEqual(found.time_s, 1e-9)
        self.assertTrue(device.drain.over)
        self.assertAlmostEqual(device.drain.value, 3.0)

    def test_an_nmos_whose_current_runs_one_way_isnt(self) -> None:
        """One way alone; and back at 0.05 V, as a node kicked past a rail
        reverses a channel's current, below the fraction."""
        for current, vds, value in (
            ([5e-5, 0], [3.0, 0.0], 0.0),
            ([5e-5, -4e-5], [3.0, -0.05], 0.05),
        ):
            with self.subTest(vds=vds):
                (device,), _ = _found(_mosfet(), _readings("M1", current, vds))
                found = device.bidirectional
                self.assertFalse(found.over)
                self.assertAlmostEqual(found.value, value)
                self.assertTrue(device.drain.over)

    def test_a_pmos_is_held_either_way_and_has_no_bidirectional_finding(
        self,
    ) -> None:
        """A PMOS's channel from its source to its drain, as it conducts; and
        from its drain to its source, its drain above its source, in
        reverse: each at 3 V."""
        for current, vds in (([-5e-5, 0], [-3.0, 0.0]), ([5e-5, 0], [3.0, 0.0])):
            with self.subTest(vds=vds):
                (device,), _ = _found(
                    _mosfet(polarity=circuit_pb2.PMOS), _readings("M1", current, vds)
                )
                self.assertTrue(device.drain.over)
                self.assertAlmostEqual(device.drain.value, 3.0)
                self.assertFalse(device.HasField("bidirectional"))
                way = device.forward if vds[0] > 0 else device.reverse
                self.assertEqual(len(way), 1)

    def test_the_frontier_keeps_the_most_v_ds_at_each_current(self) -> None:
        """Falling current, rising V_DS: 50 uA at 1 V, then 1 uA at 3 V;
        20 uA at 0.5 V is below 50 uA's V_DS, so isn't a point."""
        (device,), _ = _found(
            _mosfet(), _readings("M1", [5e-5, 2e-5, 1e-6], [1.0, 0.5, 3.0])
        )
        self.assertEqual(
            [(round(p.current_ua, 6), p.volts) for p in device.forward],
            [(50.0, 1.0), (1.0, 3.0)],
        )

    def test_sky130a_holds_its_own_classes_figure(self) -> None:
        """At 0.15 um, half of SKY130's 1.95 V for its 1.8 V devices."""
        (found,), _ = _found(
            _mosfet(length_nm=150), _readings("M1", [5e-5, 0], [1.5, 0.0]), SKY130
        )
        self.assertAlmostEqual(found.drain.limit, 0.975)
        self.assertTrue(found.drain.over)


class AgingCriticalTest(unittest.TestCase):
    """14.1.4.1 b: a device that a module states aging-critical, held as
    a's."""

    def test_a_stated_least_length_device_above_the_figure_is_over(self) -> None:
        """50 uA at 3 V, over half of 3.63 V: b's finding is a's."""
        (device,), _ = _found(
            _mosfet(), _readings("M1", [5e-5, 0], [3.0, 0.0]), aging_critical=["M1"]
        )
        found = device.aging_critical
        self.assertEqual((found.item, found.over), ("M1: aging-critical", True))
        self.assertAlmostEqual(found.ratio, 3.0 / 1.815)
        self.assertEqual(found.ratio, device.drain.ratio)
        self.assertEqual(found.state, "cycling")

    def test_a_high_v_ds_below_the_floor_isnt_bs(self) -> None:
        """A stated NMOS, 1 um wide at 0.28 um, its floor 0.357 uA, that
        carries 10 uA at 0.1 V in its linear use and 0.1 uA at 3.3 V in
        another phase: at 3.3 V its current is below the estimated floor,
        so the screen leaves that time out, and b, as a, holds 0.1 V."""
        (device,), _ = _found(
            _mosfet(),
            _readings("M1", [1e-5, 1e-7], [0.1, 3.3]),
            aging_critical=["M1"],
        )
        for found in (device.drain, device.aging_critical):
            self.assertFalse(found.over)
            self.assertAlmostEqual(found.value, 0.1)

    def test_a_stated_device_at_its_floor_counts(self) -> None:
        """At 3 V, above the figure, a current exactly at the device's floor
        conducts, so b falls short; a float below it doesn't, the
        control."""
        floor_ua = 100 * 1e-3 * hot_carriers.squares(_mosfet().mosfet)
        at = floor_ua * 1e-6
        while at * 1e6 < floor_ua:
            at = math.nextafter(at, math.inf)
        while at * 1e6 > floor_ua:
            at = math.nextafter(at, -math.inf)
        self.assertEqual(at * 1e6, floor_ua)
        below = math.nextafter(at, 0.0)
        for current, over in ((at, True), (below, False)):
            with self.subTest(current=current):
                (device,), _ = _found(
                    _mosfet(),
                    _readings("M1", [current, 0], [3.0, 0.0]),
                    aging_critical=["M1"],
                )
                self.assertEqual(device.floor_ua, floor_ua)
                self.assertEqual(device.aging_critical.over, over)

    def test_a_stated_device_below_the_figure_isnt(self) -> None:
        """At 1.5 V, below the fraction."""
        (device,), _ = _found(
            _mosfet(), _readings("M1", [5e-5, 0], [1.5, 0.0]), aging_critical=["M1"]
        )
        self.assertFalse(device.aging_critical.over)
        self.assertAlmostEqual(device.aging_critical.value, 1.5)

    def test_a_stated_longer_device_passes(self) -> None:
        found, longer = _found(
            _mosfet(length_nm=560),
            _readings("M1", [5e-5, 0], [3.0, 0.0]),
            aging_critical=["M1"],
        )
        self.assertEqual((found, longer), ([], 1))

    def test_an_unstated_device_has_no_such_finding(self) -> None:
        (device,), _ = _found(_mosfet(), _readings("M1", [5e-5, 0], [3.0, 0.0]))
        self.assertFalse(device.HasField("aging_critical"))
        self.assertTrue(device.drain.over)

    def test_a_stated_pmos_is_held_too(self) -> None:
        """The statement is the block's; b's figure holds it whatever its
        polarity."""
        (device,), _ = _found(
            _mosfet(polarity=circuit_pb2.PMOS),
            _readings("M1", [-5e-5, 0], [-3.0, 0.0]),
            aging_critical=["M1"],
        )
        self.assertTrue(device.aging_critical.over)
        self.assertFalse(device.HasField("bidirectional"))

    def test_a_childs_statement_is_its_own_where_it_is_placed(self) -> None:
        """A child that states its M1, placed as X1 and X2 in a parent that
        states its own M3: each where it is placed, a placed block's by its
        instances' path."""
        core = GF180.device_class("core")
        child = Netlist()
        for name in ("M1", "M2"):
            child.add(name, core.nmos(w=1000, l=280), d="y", g="a", s="vss", b="vss")
        child.add_intents(AgingCritical("M1"))
        made = child.build("child", [inp("a"), out("y"), ground("vss")])
        parent = Netlist()
        for name in ("X1", "X2"):
            parent.add(name, made, a="a", y="y", vss="vss")
        parent.add("M3", core.nmos(w=1000, l=280), d="y", g="a", s="vss", b="vss")
        parent.add_intents(AgingCritical("M3"))
        block = parent.build("parent", [inp("a"), out("y"), ground("vss")])
        self.assertEqual(
            hot_carriers.stated(block.package, block.name), {"X1:M1", "X2:M1", "M3"}
        )
        self.assertEqual(block.aging_critical, {"M3"})
        (device,), _ = _found(
            _mosfet(),
            _readings("XX1.M1", [5e-5, 0], [3.0, 0.0]),
            flat="XX1.M1",
            instances=("X1",),
            aging_critical=["X1:M1"],
        )
        self.assertEqual(device.aging_critical.item, "X1:M1: aging-critical")
        self.assertTrue(device.aging_critical.over)


def _stated_inverter_spec() -> Spec[Any, Any]:
    """The inverter of `inverter_spec`, its NMOS stated aging-critical."""
    p = units.um(2)
    core = GF180.device_class("core")
    netlist = Netlist()
    netlist.add("MP", core.pmos(w=4000, l=280), d="y", g="a", s="vdd", b="vdd")
    netlist.add("MN", core.nmos(w=2000, l=280), d="y", g="a", s="vss", b="vss")
    netlist.add_intents(AgingCritical("MN"))
    block = netlist.build(
        "stated_inverter",
        [inp("a"), out("y"), supply("vdd"), ground("vss")],
    )
    plain = inverter_spec(cls=LogicSpec)
    return LogicSpec(block, GF180, p, requirements=plain.requirements)


def _made_up(spec: Spec[Any, Any], conditions: Sequence[Condition]) -> Readings:
    """50 uA through each of the inverter's devices' channels at 3 V, its
    V_DS, each in its own direction, at each condition."""
    devices = operating_point.flat_devices(spec.dut)
    times = np.array([0.0, 1e-9])
    amperes = {}
    volts = {}
    for flat, _, device in devices:
        sign = 1.0 if device.mosfet.polarity == circuit_pb2.NMOS else -1.0
        amperes[flat] = np.array([sign * 5e-5, 0.0])
        volts[flat] = {"d": np.array([sign * 3.0, 0.0]), "s": np.zeros(2)}
    ats = [At("cycling", condition.describe()) for condition in conditions]
    return Readings({}, {}, {at: Channels(times, amperes, volts) for at in ats})


class MeasureTargetTest(unittest.TestCase):
    def test_each_finding_rests_on_both_estimates(self) -> None:
        """The inverter's MN and MP, each over half of 3.63 V, MN's one way
        alone; each finding held by both of Ledare's estimates, which the
        report names with how many they held."""
        spec = inverter_spec(cls=LogicSpec)
        report = hot_carriers.measure_target(
            spec.dut.package, GF180, _filled(GF180), _read(spec, "//t", _made_up), "//t"
        )
        self.assertEqual(report.error, "")
        self.assertTrue(report.guideline)
        self.assertEqual((report.fraction, report.na_per_square), (0.5, 100))
        self.assertEqual((report.mosfets, report.longer), (2, 0))
        self.assertEqual(list(report.activities), ["cycling"])
        self.assertEqual(
            [(e.estimate, e.held) for e in report.estimated],
            [("estimated_hot_carriers", 3), ("estimated_hot_carriers_current", 3)],
        )
        found = {f.item: f for d in report.devices for f in (d.drain, d.bidirectional)}
        self.assertEqual(list(report.aging_critical), [])
        self.assertFalse(any(d.HasField("aging_critical") for d in report.devices))
        self.assertTrue(found["MN: V_DS"].over)
        self.assertTrue(found["MP: V_DS"].over)
        self.assertFalse(found["MN: bidirectional"].over)
        self.assertEqual(
            list(found["MN: V_DS"].estimates),
            ["estimated_hot_carriers", "estimated_hot_carriers_current"],
        )

    def test_a_stated_device_is_named_and_held_by_both_estimates(self) -> None:
        """The inverter's MN stated aging-critical: the report names it, and
        its b finding is over its figure."""
        spec = _stated_inverter_spec()
        report = hot_carriers.measure_target(
            spec.dut.package, GF180, _filled(GF180), _read(spec, "//t", _made_up), "//t"
        )
        self.assertEqual(report.error, "")
        self.assertEqual(list(report.aging_critical), ["MN"])
        mn = next(d for d in report.devices if d.device == "MN")
        self.assertTrue(mn.aging_critical.over)
        self.assertEqual(mn.aging_critical.item, "MN: aging-critical")
        self.assertEqual(
            [(e.estimate, e.held) for e in report.estimated],
            [("estimated_hot_carriers", 4), ("estimated_hot_carriers_current", 4)],
        )

    def test_a_pdk_that_answers_it_unchecked_reads_nothing(self) -> None:
        def nothing(spec: Spec[Any, Any], conditions: Sequence[Condition]) -> Readings:
            raise AssertionError("read")

        answers = signoff_lib.load(GF180)
        answers.hot_carriers.CopyFrom(
            signoff_pb2.HotCarriers(unchecked=pdk_pb2.Unchecked(reason="r"))
        )
        spec = inverter_spec(cls=LogicSpec)
        report = hot_carriers.measure_target(
            spec.dut.package,
            GF180,
            check_estimates.Filled(answers, ()),
            _read(spec, "//t", nothing),
            "//t",
        )
        self.assertEqual(report.unchecked, "gf180mcuD answers it unchecked: r")

    def test_a_block_without_a_mosfet_reads_nothing(self) -> None:
        """Nothing is at risk, whatever the spec declares, a block without
        one too: the check reads nothing, and reports no reason that it
        has nothing to read, but the PDK's."""

        def nothing(spec: Spec[Any, Any], conditions: Sequence[Condition]) -> Readings:
            raise AssertionError("read")

        bare = circuit_pb2.Package(
            top="t", modules=[circuit_pb2.Module(name="t", netlist={})]
        )
        report = hot_carriers.measure_target(
            bare, GF180, _filled(GF180), _read(None, "//t", nothing), "//t"
        )
        self.assertEqual((report.mosfets, report.unchecked, report.error), (0, "", ""))
        self.assertTrue(report.source)
        self.assertEqual(list(report.states), [])
        answers = signoff_lib.load(GF180)
        answers.hot_carriers.CopyFrom(
            signoff_pb2.HotCarriers(unchecked=pdk_pb2.Unchecked(reason="r"))
        )
        unanswered = hot_carriers.measure_target(
            bare,
            GF180,
            check_estimates.Filled(answers, ()),
            _read(None, "//t", nothing),
            "//t",
        )
        self.assertEqual(unanswered.unchecked, "gf180mcuD answers it unchecked: r")

    def test_a_figure_that_the_answer_leaves_unchecked_holds_nothing(self) -> None:
        """gf180mcuD's own answer, unfilled: each finding unchecked, with the
        reasons."""
        spec = inverter_spec(cls=LogicSpec)
        report = hot_carriers.measure_target(
            spec.dut.package,
            GF180,
            check_estimates.Filled(signoff_lib.load(GF180), ()),
            _read(spec, "//t", _made_up),
            "//t",
        )
        self.assertEqual(report.error, "")
        for device in report.devices:
            self.assertIn("14.1.4.1 a, gives no V_DS", device.drain.unchecked)
            self.assertFalse(device.drain.over)


class _Both(Bench):
    """The channels' simulation of the cycling inverter, read both ways:
    its channels' static drain currents (`channels`), and its terminals'
    currents (`terminals`), two measurements that prepare the same request,
    so that they read one transient."""

    def __init__(self, spec: Spec[Any, Any], condition: Condition) -> None:
        self.spec = spec
        self.condition = condition

    def _built(self) -> Any:
        return activities(type(self.spec))[0].activity(self.spec, self.condition)

    def _prepare(self) -> Simulation:
        built = self._built()
        return channels.ChannelSimulation(
            operating_point.metered(built.testbench, self.spec.dut),
            self.condition,
            (built.transient,),
        )

    @measurement(prepare=_prepare, result=ActivityChannels)
    def channels(self, data: MeasurementData) -> ActivityChannels:
        built = self._built()
        return channels.channels_of(
            built.testbench,
            self.spec.dut,
            data.sessions[0][0],
            0.0,
            built.transient.stop_s,
        )

    @measurement(prepare=_prepare, result=ActivityTerminals)
    def terminals(self, data: MeasurementData) -> ActivityTerminals:
        built = self._built()
        return simulation.activity_terminals(
            built.testbench,
            self.spec.dut,
            data.sessions[0][0],
            0.0,
            built.transient.stop_s,
        )


class SimulatedTest(unittest.TestCase):
    def test_the_static_drain_current_excludes_the_charges(self) -> None:
        """The cycling inverter's transient, simulated with the channels'
        deck on both PDKs: where each device is off, its static drain
        current under 1 nA, its drain's terminal carries more than 1 uA at
        some times, its capacitances' current alone; and the static current
        is signed by its V_DS."""
        for pdk in (GF180, SKY130):
            with self.subTest(pdk=pdk.name):
                spec = inverter_spec(cls=LogicSpec, pdk=pdk, scales=(1.0,), celsius=90)
                condition = conditions_of(spec, Tech(pdk), "//t")[0]
                found = preparation.Catalog.for_bench(
                    use(
                        _Both(spec, condition),
                        _Both.channels.call(),
                        _Both.terminals.call(),
                    )
                )
                with tempfile.TemporaryDirectory() as directory:
                    planned, results = preparation.local(found, Path(directory))
                    # The two measurements' one request, simulated once.
                    self.assertEqual(len(planned.seen_requests), 1)
                    (bench,) = found.bind(("bench", 0), planned, results)
                    assert isinstance(bench, _Both)
                    read = channels.channels_from(bench.channels())
                    terminals = simulation.waveforms(bench.terminals()).currents
                for flat in ("MN", "MP"):
                    static = np.abs(read.amperes[flat])
                    # From 0 to the transient's end, the period is the
                    # transient's own times.
                    drain = np.abs(terminals[flat]["d"])
                    self.assertEqual(len(static), len(drain))
                    charges = (static < 1e-9) & (drain > 1e-6)
                    self.assertGreater(int(charges.sum()), 5, flat)
                    vds = read.volts[flat]["d"] - read.volts[flat]["s"]
                    signed = read.amperes[flat] != 0
                    self.assertTrue(
                        np.all(
                            np.sign(read.amperes[flat][signed]) == np.sign(vds[signed])
                        )
                    )


class MainTest(unittest.TestCase):
    def test_the_action_on_the_cycling_inverter_simulated(self) -> None:
        """The action's program, given its readings, the activity simulated
        in process: the inverter's least-length devices switch across the
        supply, each conducting at its most V_DS, and its NMOS's current
        reverses only where its output is kicked past a rail."""
        spec = inverter_spec(cls=LogicSpec, scales=(1.0,))
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            circuit = root / "circuit.binpb"
            circuit.write_bytes(spec.dut.package.SerializeToString())
            # Its readings, the DC state and the channels simulated in
            # process, as a sweep reads them, written where its action would
            # read them.
            found = pool_readings.in_process(
                spec, "//t", "gf180mcuD", "hot_carriers", None
            )
            assert isinstance(found, ChannelReadings)
            readings = root / "readings.binpb"
            readings.write_bytes(found.whole().SerializeToString(deterministic=True))
            out = root / "report.binpb"
            code = hot_carriers_main.main(
                [
                    "report",
                    f"--circuit={circuit}",
                    "--pdk=gf180mcuD",
                    "--block=//t",
                    f"--readings={readings}",
                    f"--pool-answers={answers_files.path('gf180mcuD', 'pool')}",
                    f"--answers={answers_files.path('gf180mcuD', 'hot_carriers')}",
                    f"--report={out}",
                ]
            )
            self.assertEqual(code, 0)
            report = report_pb2.HotCarriersReport.FromString(out.read_bytes())
        self.assertEqual(report.error, "")
        found = {f.item: f for d in report.devices for f in (d.drain, d.bidirectional)}
        self.assertTrue(found["MN: V_DS"].over)
        self.assertTrue(found["MP: V_DS"].over)
        self.assertFalse(found["MN: bidirectional"].over)


if __name__ == "__main__":
    unittest.main()
