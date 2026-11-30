# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

from __future__ import annotations

import math
import os
import threading
import unittest
from collections.abc import Callable
from dataclasses import FrozenInstanceError, fields, replace
from pathlib import Path
from unittest import mock

import numpy as np

from ledare import units
from ledare.circuit import circuit_pb2
from ledare.parallel import map_conditions
from ledare.parameters_pb2 import NoParameters, NoRequirements
from ledare.pdk import estimates, mismatch_estimates
from ledare.pdk import pdk as pdk_lib
from ledare.quantity.quantity import Quantity
from ledare.schematic import parts
from ledare.schematic.intents import moderate_match
from ledare.schematic.schematic import (
    GROUND,
    Block,
    Netlist,
    SchematicError,
    ground,
    inout,
)
from ledare.signoff.symmetry import mirror, operating_point
from ledare.sim import kernel, session_cache, simulator
from ledare.sim.simulator import Analysis, Tran
from ledare.spec import spec as spec_lib
from ledare.spec.conditions import Condition, _monte_carlo_conditions
from ledare.spec.sampling_error import assert_sigma
from ledare.spec.spec import Spec, sigma
from third_party.python import sharded_unittest


def _mirror(pdk: pdk_lib.Pdk) -> Block:
    """A 1 : 2 current mirror, the diode M1 on iin."""
    netlist = Netlist()
    core = pdk.device_class("core")
    unit = core.nmos(w=units.um(2), l=units.um(1))
    double = core.nmos(w=units.um(2), l=units.um(1), multiplier=2)
    netlist.add("M1", unit, d="iin", g="iin", s="vss", b="vss")
    netlist.add("M2", double, d="iout", g="iin", s="vss", b="vss")
    netlist.add_intents(
        *moderate_match(
            (
                "M1",
                "M2",
            )
        )
    )
    return netlist.build("mirror", [inout("iin"), inout("iout"), ground("vss")])


def _wrapped(pdk: pdk_lib.Pdk) -> Block:
    """The mirror inside a block of its own, as instance X1."""
    netlist = Netlist()
    netlist.add("X1", _mirror(pdk), iin="iin", iout="iout", vss="vss")
    return netlist.build("wrapped", [inout("iin"), inout("iout"), ground("vss")])


def _bench(dut: Block, condition: Condition) -> Block:
    """10 uA into the mirror's input, its output at half the supply."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("DUT", dut, iin="iin", iout="iout", vss=GROUND)
    netlist.add("VDD", parts.vsource(condition.vdd), p="vdd", n=GROUND)
    netlist.add("IIN", parts.isource(10e-6), p="vdd", n="iin")
    netlist.add("VOUT", parts.vsource(condition.vdd / 2), p="iout", n=GROUND)
    return netlist.build("testbench", [ground(GROUND)])


class _MirrorSpec(
    Spec[NoParameters, NoRequirements],
    no_activity="a fixture of the mirror's operating point: biased at DC",
):
    @spec_lib.operating_point(typical=True)
    def fed(self, condition: Condition) -> Block:
        return _bench(self.dut, condition)


class _UnbiasedSpec(
    Spec[NoParameters, NoRequirements],
    no_operating_point="a fixture of the mirror whose spec declares no DC state",
    no_activity="a fixture of the mirror whose spec declares no activity",
):
    pass


class DeviceCurrentsTest(unittest.TestCase):
    def test_a_mirrors_currents(self) -> None:
        """The diode carries the input current, all of it, and the output
        about twice that; no current flows into the gates. Inside an
        instance, the devices are named as in the flat netlist."""
        pdk = pdk_lib.load("gf180mcuD")
        condition = Condition(pdk)
        for dut, prefix in ((_mirror(pdk), ""), (_wrapped(pdk), "XX1.")):
            currents = operating_point.device_currents(
                _bench(dut, condition), dut, condition
            )
            self.assertEqual(set(currents), {prefix + "M1", prefix + "M2"})
            diode, output = currents[prefix + "M1"], currents[prefix + "M2"]
            self.assertEqual(set(diode), {"d", "g", "s", "b"})
            self.assertAlmostEqual(diode["d"], 10e-6, delta=1e-9)
            self.assertAlmostEqual(output["d"] / diode["d"], 2, delta=0.2)
            for terminals in (diode, output):
                self.assertAlmostEqual(terminals["g"], 0, delta=1e-12)
                self.assertAlmostEqual(terminals["s"] + terminals["d"], 0, delta=1e-9)

    def test_the_bench_places_the_block_once(self) -> None:
        pdk = pdk_lib.load("gf180mcuD")
        mirror = _mirror(pdk)
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add("VDD", parts.vsource(1.0), p="vdd", n=GROUND)
        bench = netlist.build("testbench", [ground(GROUND)])
        with self.assertRaisesRegex(ValueError, "places .* 0 times"):
            operating_point.device_currents(bench, mirror, Condition(pdk))


def _stack(pdk: pdk_lib.Pdk) -> Block:
    """Two diode-connected NMOS in series, through a net of their own, mid."""
    netlist = Netlist()
    core = pdk.device_class("core")
    unit = core.nmos(w=units.um(2), l=units.um(1))
    netlist.add("M1", unit, d="iin", g="iin", s="mid", b="vss")
    netlist.add("M2", unit, d="mid", g="mid", s="vss", b="vss")
    return netlist.build("stack", [inout("iin"), ground("vss")])


def _nested(pdk: pdk_lib.Pdk) -> Block:
    """The stack inside a block of its own, as instance X1."""
    netlist = Netlist()
    netlist.add("X1", _stack(pdk), iin="iin", vss="vss")
    return netlist.build("nested", [inout("iin"), ground("vss")])


def _pulsed(dut: Block, condition: Condition, clash: bool = False) -> Block:
    """A pulse of 10 uA into the stack's input, which charges 5 fF there,
    beside another stack, placed as a block of the bench, fed 5 uA; with
    `clash`, a net of the bench named as the one inside the block under
    test."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("DUT", dut, iin="iin", vss=GROUND)
    netlist.add("VDD", parts.vsource(condition.vdd), p="vdd", n=GROUND)
    pulse = parts.pulse(
        0,
        10e-6,
        delay_s=1e-9,
        rise_s=0.1e-9,
        fall_s=0.1e-9,
        width_s=6e-9,
        period_s=20e-9,
    )
    netlist.add("IIN", parts.isource(0, transient=pulse), p="vdd", n="iin")
    netlist.add("CIN", parts.capacitor(5e-15), a="iin", b=GROUND)
    netlist.add("LOAD", _stack(condition.pdk), iin="other", vss=GROUND)
    netlist.add("IOTHER", parts.isource(5e-6), p="vdd", n="other")
    if clash:
        netlist.add("VCLASH", parts.vsource(0), p="DUT.X1.mid", n=GROUND)
    return netlist.build("pulsed", [ground(GROUND)])


class MeteredTest(unittest.TestCase):
    def test_a_transient_of_the_devices_placed_in_the_bench(self) -> None:
        """The block's devices, at every level of its hierarchy, placed in
        a copy of the bench, each terminal through a 0 V source, its
        nets inside instances the bench's by their paths; the bench's
        other parts kept, a block that it places too. Each terminal's
        current over a transient adds up to nothing, device by device; the
        stack's input draws the pulse less what charges the capacitor; and
        the net inside the block is where the bench's own transient puts
        it."""
        pdk = pdk_lib.load("gf180mcuD")
        condition = Condition(pdk)
        dut = _nested(pdk)
        bench = _pulsed(dut, condition)
        metered = operating_point.metered(bench, dut)
        netlist = metered.module.netlist
        self.assertIn("DUT.X1.mid", netlist.nets)
        self.assertEqual([i.name for i in netlist.instances], ["LOAD"])
        self.assertEqual(
            sorted(d.name for d in netlist.devices if d.name.startswith("METERED")),
            ["METERED0", "METERED1"],
        )
        transient = Tran(10e-12, 9e-9, max_step_s=20e-12)
        (result,) = condition._simulator.run(metered, [transient])
        currents = operating_point.metered_currents(bench, dut, result)
        self.assertEqual(set(currents), {"XX1.M1", "XX1.M2"})
        for device, terminals in currents.items():
            self.assertEqual(set(terminals), {"d", "g", "s", "b"})
            total = sum(terminals.values())
            self.assertLess(float(np.max(np.abs(total))), 1e-12, device)
        t = result.x
        # Settled within the pulse, the diode-connected M1 carries it all,
        # and M2 the same, through mid.
        settled = int(np.searchsorted(t, 6.5e-9))
        for name in ("XX1.M1", "XX1.M2"):
            self.assertAlmostEqual(
                float(currents[name]["d"][settled]), 10e-6, delta=0.1e-6
            )
        (plain,) = condition._simulator.run(bench, [transient], ["DUT.X1.mid"])
        inside = np.interp(t, plain.x, np.real(plain.v("mid", inside=["DUT", "X1"])))
        np.testing.assert_allclose(np.real(result.v("DUT.X1.mid")), inside, atol=2e-3)

    def test_a_bench_with_a_net_named_as_one_inside(self) -> None:
        pdk = pdk_lib.load("gf180mcuD")
        condition = Condition(pdk)
        dut = _nested(pdk)
        with self.assertRaisesRegex(
            SchematicError,
            "has nets named as nets inside DUT, DUT.X1.mid, which the metered "
            "copy would join",
        ):
            operating_point.metered(_pulsed(dut, condition, clash=True), dut)


def _unit(pdk: pdk_lib.Pdk, polarity: circuit_pb2.Polarity) -> circuit_pb2.Mosfet:
    """A core MOSFET finger of 2 x 1 um, as the current mirror's unit."""
    core = pdk.device_class("core")
    make = core.nmos if polarity == circuit_pb2.NMOS else core.pmos
    part = make(w=units.um(2), l=units.um(1))
    return circuit_pb2.Mosfet(
        cell=part.cell,
        device_class=part.device_class,
        polarity=part.polarity,
        finger_width_nm=part.finger_width_nm,
        length_nm=part.length_nm,
        fingers=1,
        multiplier=1,
    )


class UnitSigmaTest(unittest.TestCase):
    def test_the_current_mirrors_unit(self) -> None:
        """Two of the current mirror's units at 5 uA, over 100 samples on
        GF180MCU, are as far apart at one sigma as proposals/done/matching.md's
        probe measured them over 100 of ngspice's draws, before Monte Carlo
        samples dealt each device's values (ledare/sim/mismatch.py): 5.2
        mV, about 7 mV um over the root of their area, as Pelgrom's law has
        it. Against the probe's 100 samples, the interval holds them to 3.72
        to 7.27 mV: a spread of nothing or of another unit (the mirror
        bank's 2 x 8 um, 1.7 mV) fails, a factor of the square root of 2
        may not, and more samples here would barely narrow it. The lower 95 %
        bound, which the drops' limit takes, is 0.90 times the estimate."""
        pdk = pdk_lib.load("gf180mcuD")
        spread = operating_point.unit_sigma(
            Condition(pdk), _unit(pdk, circuit_pb2.NMOS), 5e-6
        )
        self.assertEqual(spread.samples, 100)
        assert_sigma(spread, 5.2e-3, of=100)
        self.assertAlmostEqual(spread.lower / spread.estimate, 0.8963, delta=1e-4)

    def test_a_pmos_and_sky130(self) -> None:
        """A PMOS unit, fed from its drain, and SKY130's subcircuits, over
        fewer samples: millivolts, as for the NMOS, an order of magnitude."""
        for name, polarity in (
            ("gf180mcuD", circuit_pb2.PMOS),
            ("sky130A", circuit_pb2.NMOS),
        ):
            pdk = pdk_lib.load(name)
            spread = operating_point.unit_sigma(
                Condition(pdk), _unit(pdk, polarity), 5e-6, samples=16
            ).estimate
            self.assertGreater(spread, 1e-3, name)
            self.assertLess(spread, 20e-3, name)


class SampleSchedulingTest(unittest.TestCase):
    def test_session_first_and_original_order_reduction(self) -> None:
        pdk = pdk_lib.load("sky130A")
        conditions = _monte_carlo_conditions(Condition(pdk), 19)
        visited: list[int] = []

        def evaluate(condition: Condition) -> int:
            visited.append(condition.sample)
            return condition.sample

        with (
            mock.patch.dict(os.environ, {"LEDARE_WORKERS": "8"}),
            mock.patch.object(
                operating_point,
                "map_conditions",
                side_effect=lambda f, ks: [f(k) for k in ks],
            ),
        ):
            found = operating_point._map_samples(evaluate, conditions)
        self.assertEqual(
            visited,
            [1, 9, 17, 2, 10, 18, 3, 11, 19, 4, 12, 5, 13, 6, 14, 7, 15, 8, 16],
        )
        self.assertEqual(found, list(range(1, 20)))

    def test_process_spread_survives_within_equal_session_positions(self) -> None:
        pdk = pdk_lib.load("sky130A")
        conditions = _monte_carlo_conditions(Condition(pdk), 19)
        visited: list[int] = []

        def evaluate(condition: Condition) -> int:
            visited.append(condition.sample)
            return condition.sample

        # Rank 1 of 3 starts at index 6, inside a session. Only the
        # positions are sorted; the process's order of sessions survives.
        with (
            mock.patch.dict(os.environ, {"LEDARE_WORKERS": "8"}),
            mock.patch.object(
                operating_point,
                "map_conditions",
                side_effect=lambda f, ks: [f(k) for k in ks],
            ),
            mock.patch.object(session_cache, "_directory", Path(".")),
            mock.patch.object(session_cache, "_rank", 1),
            mock.patch.object(session_cache, "_ranks", 3),
        ):
            found = operating_point._map_samples(evaluate, conditions)
        self.assertEqual(
            visited,
            [9, 17, 1, 10, 18, 2, 11, 19, 3, 12, 4, 13, 5, 14, 6, 7, 15, 8, 16],
        )
        self.assertEqual(found, list(range(1, 20)))

    def test_single_sample_sessions_keep_the_process_order(self) -> None:
        pdk = pdk_lib.load("gf180mcuD")
        for size in (0, 1):
            descriptor = type(pdk.descriptor)()
            descriptor.CopyFrom(pdk.descriptor)
            descriptor.simulation.monte_carlo_session = size
            conditions = _monte_carlo_conditions(Condition(pdk_lib.Pdk(descriptor)), 3)
            visited: list[int] = []

            def evaluate(condition: Condition) -> int:
                visited.append(condition.sample)
                return condition.sample

            with (
                self.subTest(size=size),
                mock.patch.dict(os.environ, {"LEDARE_WORKERS": "1"}),
                mock.patch.object(session_cache, "spread", return_value=[2, 0, 1]),
            ):
                found = operating_point._map_samples(evaluate, conditions)
            self.assertEqual(visited, [3, 1, 2])
            self.assertEqual(found, [1, 2, 3])

    def test_large_populations_keep_the_process_order(self) -> None:
        conditions = _monte_carlo_conditions(Condition(pdk_lib.load("sky130A")), 19)
        visited: list[int] = []

        def evaluate(condition: Condition) -> int:
            visited.append(condition.sample)
            return condition.sample

        # The three sessions exceed the simulator's actual capacity here.
        # Its owner supplies the limit; the scheduler has no copy of it.
        with (
            mock.patch.dict(os.environ, {"LEDARE_WORKERS": "8"}),
            mock.patch.object(simulator, "_CACHE_SIZE", 2),
            mock.patch.object(
                session_cache,
                "spread",
                return_value=list(range(6, 19)) + list(range(6)),
            ),
            mock.patch.object(
                operating_point,
                "map_conditions",
                side_effect=lambda f, ks: [f(k) for k in ks],
            ),
        ):
            found = operating_point._map_samples(evaluate, conditions)
        self.assertEqual(visited, list(range(7, 20)) + list(range(1, 7)))
        self.assertEqual(found, list(range(1, 20)))

    def test_serial_populations_keep_the_process_order(self) -> None:
        conditions = _monte_carlo_conditions(Condition(pdk_lib.load("sky130A")), 19)
        visited: list[int] = []

        def evaluate(condition: Condition) -> int:
            visited.append(condition.sample)
            return condition.sample

        with mock.patch.dict(os.environ, {"LEDARE_WORKERS": "1"}):
            found = operating_point._map_samples(evaluate, conditions)
        self.assertEqual(visited, list(range(1, 20)))
        self.assertEqual(found, visited)

    def test_nested_calibrations_reuse_the_callers_worker(self) -> None:
        conditions = _monte_carlo_conditions(Condition(pdk_lib.load("sky130A")), 19)

        def outer(_: int) -> list[int]:
            worker = threading.get_ident()
            visited: list[int] = []

            def evaluate(condition: Condition) -> int:
                self.assertEqual(threading.get_ident(), worker)
                visited.append(condition.sample)
                return condition.sample

            found = operating_point._map_samples(evaluate, conditions)
            self.assertEqual(visited, list(range(1, 20)))
            return found

        with mock.patch.dict(os.environ, {"LEDARE_WORKERS": "2"}):
            self.assertEqual(map_conditions(outer, [0, 1]), [list(range(1, 20))] * 2)


def _capture_requests[T](
    function: Callable[[], T], sessions: int
) -> tuple[T, set[bytes]]:
    """Run the real solver from an empty cache, recording complete requests."""
    simulator.clear_cache()
    with mock.patch.object(kernel, "execute", wraps=kernel.execute) as execute:
        result = function()
    requests = {
        call.args[0].SerializeToString(deterministic=True)
        for call in execute.call_args_list
    }
    # Each complete session runs once, including unused final seeds.
    assert len(execute.call_args_list) == len(requests) == sessions
    return result, requests


class CalibrationConditionTest(unittest.TestCase):
    def test_preserves_dimensions_and_the_original_condition(self) -> None:
        for name in ("sky130A", "gf180mcuD"):
            condition = Condition(
                pdk_lib.load(name),
                corner="ff",
                temperature_c=85,
                supply_scale=0.9,
                sample=34,
                mismatch=True,
                process=True,
                values=(("bias", 1e-6, "A"),),
                passive_corner="hl",
                estimated=tuple(
                    estimates.dealt(
                        pdk_lib.load(name), mismatch_estimates.load(pdk_lib.load(name))
                    )
                ),
            )
            calibrated = operating_point.calibration_condition(condition)
            self.assertEqual(
                [getattr(calibrated, field.name) for field in fields(Condition)],
                [getattr(condition, field.name) for field in fields(Condition)],
            )
            self.assertEqual(condition.monte_carlo_session, (4, 1))
            self.assertEqual(calibrated.monte_carlo_session, (1, 1))
            self.assertEqual(calibrated.proto(), condition.proto())
            self.assertEqual(
                replace(calibrated, sample=32).monte_carlo_session, (0, 31)
            )
            with self.assertRaises(FrozenInstanceError):
                setattr(calibrated, "sample", 1)

    def test_respects_unbatched_and_larger_pdk_sessions(self) -> None:
        pdk = pdk_lib.load("gf180mcuD")
        for size, expected in ((0, 1), (1, 1), (8, 32), (64, 64)):
            descriptor = type(pdk.descriptor)()
            descriptor.CopyFrom(pdk.descriptor)
            descriptor.simulation.monte_carlo_session = size
            condition = Condition(pdk_lib.Pdk(descriptor), sample=65)
            with self.subTest(size=size):
                self.assertEqual(
                    operating_point.calibration_condition(
                        condition
                    ).monte_carlo_session,
                    divmod(64, expected),
                )
                self.assertEqual(condition.monte_carlo_session, divmod(64, size or 1))


class CalibrationSchedulingTest(unittest.TestCase):
    """Hold both production paths to real sample-order simulations, including
    partial sessions and GF180MCU's estimated passive mismatch. Exact equality
    checks scheduling invariance, not a population's expected spread."""

    def test_mosfet_requests_and_estimate_match_sample_order(self) -> None:
        for name in ("sky130A", "gf180mcuD"):
            with self.subTest(pdk=name):
                pdk = pdk_lib.load(name)
                condition = Condition(pdk)
                unit = _unit(pdk, circuit_pb2.NMOS)
                bench = operating_point.unit_bench(unit, 5e-6)
                population: list[Quantity] = []

                def sample_order() -> spec_lib.Estimate:
                    population.extend(
                        Quantity(
                            value=operating_point.unit_difference(at, bench), unit="V"
                        )
                        for at in _monte_carlo_conditions(condition, 35)
                    )
                    return sigma(population)

                expected = _capture_requests(sample_order, sessions=5)
                with (
                    mock.patch.object(
                        operating_point, "map_conditions", wraps=map_conditions
                    ) as mapped,
                    mock.patch.object(operating_point, "sigma", wraps=sigma) as reduced,
                ):
                    found = _capture_requests(
                        lambda: operating_point.unit_sigma(condition, unit, 5e-6, 35),
                        sessions=2,
                    )
                self.assertEqual(found[0], expected[0])
                # Compare every original sample, not just its statistic.
                self.assertEqual(reduced.call_args.args[0], population)
                self.assertEqual(mapped.call_args.args[1][:2], [0, 32])
                # Smaller later requests retain the same canonical chunks.
                with mock.patch.object(kernel, "execute", wraps=kernel.execute) as run:
                    operating_point.unit_sigma(condition, unit, 5e-6, 8)
                run.assert_not_called()

    def test_passive_requests_estimate_and_mean_match_sample_order(self) -> None:
        for name, length in (("sky130A", 19), ("gf180mcuD", 6)):
            with self.subTest(pdk=name):
                pdk = pdk_lib.load(name)
                condition = Condition(pdk)
                estimated = estimates.dealt(pdk, mismatch_estimates.load(pdk))
                unit = mirror.unit_of(
                    _passive(
                        pdk.resistor_class("poly_high").resistor(l=units.um(length))
                    )
                )
                population: list[tuple[float, float]] = []

                def sample_order() -> tuple[spec_lib.Estimate, float]:
                    population.extend(
                        operating_point.passive_difference(
                            replace(at, estimated=tuple(estimated)), unit
                        )
                        for at in _monte_carlo_conditions(condition, 35)
                    )
                    return sigma(
                        [Quantity(value=d, unit="1") for d, _ in population]
                    ), float(np.mean([v for _, v in population]))

                expected = _capture_requests(sample_order, sessions=5)
                original = operating_point.passive_difference
                measured: dict[int, tuple[float, float]] = {}

                def difference(
                    at: Condition, device: circuit_pb2.Device
                ) -> tuple[float, float]:
                    found = original(at, device)
                    measured[at.sample] = found
                    return found

                with (
                    mock.patch.object(
                        operating_point, "map_conditions", wraps=map_conditions
                    ) as mapped,
                    mock.patch.object(
                        operating_point, "passive_difference", side_effect=difference
                    ),
                ):
                    found = _capture_requests(
                        lambda: operating_point.passive_spread(
                            condition, unit, estimated, 35
                        ),
                        sessions=2,
                    )
                self.assertEqual(found[0], expected[0])
                self.assertEqual([measured[k] for k in range(1, 36)], population)
                self.assertEqual(mapped.call_args.args[1][:2], [0, 32])
                with mock.patch.object(kernel, "execute", wraps=kernel.execute) as run:
                    operating_point.passive_spread(condition, unit, estimated, 8)
                run.assert_not_called()


class CalibrationCacheTest(unittest.TestCase):
    """Replay one native session's plots through real request keys, LRU and
    locks. Large populations exercise scheduling, without native MC work."""

    def _check_counts(
        self,
        condition: Condition,
        bench: Block,
        analyses: tuple[Analysis, ...],
        evaluate: Callable[[int], spec_lib.Estimate | tuple[spec_lib.Estimate, float]],
        unit: str,
    ) -> None:
        first = _monte_carlo_conditions(
            operating_point.calibration_condition(condition), 1
        )[0]
        plots = first._simulator._simulate(bench, analyses, ())
        self.addCleanup(simulator.clear_cache)
        size = len(plots)
        # Exercise the real cache/lock/request logic around a small owner's
        # capacity. The generic scheduler tests separately read its actual
        # 64-entry default; avoid thousands of repeated deck constructions.
        capacity = 4
        cases = [
            (workers, capacity, samples)
            for workers in (1, 8)
            for samples in (100, capacity * size, (capacity + 1) * size)
        ]
        # Also prove that changing the owner's capacity moves the cutoff.
        cases.append((8, 8, 9 * size))
        for workers, capacity, samples in cases:
            with (
                self.subTest(workers=workers, capacity=capacity, samples=samples),
                mock.patch.dict(os.environ, {"LEDARE_WORKERS": str(workers)}),
                mock.patch.object(simulator, "_CACHE_SIZE", capacity),
                mock.patch.object(
                    simulator._Simulator, "_simulate", autospec=True, return_value=plots
                ) as simulate,
            ):
                simulator.clear_cache()
                result = evaluate(samples)
                spread = result[0] if isinstance(result, tuple) else result
                expected = (samples + size - 1) // size
                self.assertEqual(simulate.call_count, expected)
                self.assertEqual(
                    len({call.args[0]._seeds for call in simulate.call_args_list}),
                    expected,
                )
                self.assertEqual(len(simulator._cache), min(capacity, expected))
                self.assertEqual(spread.samples, samples)
                self.assertEqual(spread.unit, unit)

    def test_unit_sigma_simulates_each_session_once(self) -> None:
        condition = Condition(pdk_lib.load("gf180mcuD"))
        unit = _unit(condition.pdk, circuit_pb2.NMOS)
        self._check_counts(
            condition,
            operating_point.unit_bench(unit, 5e-6),
            (simulator.Op(),),
            lambda samples: operating_point.unit_sigma(condition, unit, 5e-6, samples),
            "V",
        )

    def test_passive_spread_simulates_each_session_once(self) -> None:
        condition = Condition(pdk_lib.load("gf180mcuD"))
        unit = mirror.unit_of(
            _passive(condition.pdk.resistor_class("poly_high").resistor(l=units.um(6)))
        )
        self._check_counts(
            condition,
            operating_point.passive_bench(unit),
            operating_point.passive_analyses(unit),
            lambda samples: operating_point.passive_spread(
                condition, unit, samples=samples
            ),
            "1",
        )


class PassiveUnitsTest(unittest.TestCase):
    def test_gf180mcuDs_poly_with_ledares_estimate(self) -> None:
        """Two units of the voltage divider's 1 x 6 um poly_high on
        GF180MCU, over 100 samples that deal Ledare's estimated resistor
        mismatch, 3.47 % um of the body, are sqrt(2) x 3.47 % / sqrt(6) apart
        at one sigma, less the heads' share, which don't vary: 170 of the
        unit's 6345 ohms, 1.95 %. Declined, they don't vary."""
        pdk = pdk_lib.load("gf180mcuD")
        estimated = mismatch_estimates.load(pdk)
        unit = mirror.unit_of(
            _passive(pdk.resistor_class("poly_high").resistor(l=units.um(6)))
        )
        spread, value = operating_point.passive_spread(
            Condition(pdk), unit, estimates.dealt(pdk, estimated)
        )
        self.assertAlmostEqual(value, 6345, delta=5)
        assert_sigma(spread, math.sqrt(2) * 0.0347 / math.sqrt(6) * 6175 / 6345)
        found = operating_point.passive_units(pdk, estimated, samples=8)(unit)
        self.assertEqual(found.resting, "with Ledare's estimated resistor mismatch")
        declined = operating_point.passive_units(
            pdk, estimated, {"estimated_resistor_mismatch"}, samples=8
        )(unit)
        self.assertEqual(declined.spread, 0)
        self.assertEqual(
            declined.resting, "without Ledare's estimated resistor mismatch"
        )

    def test_gf180mcuDs_mim(self) -> None:
        """GF180MCU's MIM capacitor of 5 x 5 um, by the mismatch that Ledare
        reads from GF's documented matching, 5.27 % um, sqrt(2) x 1.05 %
        apart."""
        pdk = pdk_lib.load("gf180mcuD")
        mim = mirror.unit_of(
            _passive(
                pdk.capacitor_class("mim").capacitor(
                    w=units.um(5), l=units.um(5), multiplier=4
                )
            )
        )
        spread, value = operating_point.passive_spread(Condition(pdk), mim)
        self.assertAlmostEqual(value, 54.5e-15, delta=1e-15)
        assert_sigma(spread, math.sqrt(2) * 0.0527 / 5)
        self.assertIn(
            "mismatch that Ledare reads",
            operating_point.passive_units(pdk, [], samples=8)(mim).resting,
        )

    def test_sky130s_poly_by_its_models(self) -> None:
        """SKY130's 0.35 x 19 um res_high_po, as its models draw it
        (sky130_fd_pr__res_high_po_0p35.model.spice): its head, rcon =
        589.99 ohms at the typical corner, varies by rend_mm = 8.5 %, its
        body, 19 x 1112.41 ohms, by body_pelgrom = 3.47 % um over the root
        of its area, so that a unit varies by the root of their squares'
        sum over the whole, 1.329 %, and two units' difference by sqrt(2)
        times it, 1.880 %, which 100 samples hold within their sampling
        error."""
        pdk = pdk_lib.load("sky130A")
        unit = mirror.unit_of(
            _passive(pdk.resistor_class("poly_high").resistor(l=units.um(19)))
        )
        spread, value = operating_point.passive_spread(Condition(pdk), unit)
        self.assertAlmostEqual(value, 21726, delta=200)
        head, body = 589.99, 19 * 1112.41
        relative = math.hypot(head * 0.085, body * 0.0347 / math.sqrt(0.35 * 19)) / (
            head + body
        )
        assert_sigma(spread, math.sqrt(2) * relative)
        self.assertEqual(
            operating_point.passive_units(pdk, [], samples=8)(unit).resting, ""
        )

    def test_sky130s_mim_by_its_models(self) -> None:
        """SKY130's 3 x 3 um MIM capacitor, as its models draw it
        (sky130_fd_pr__cap_mim_m3_1.model.spice): its value varies by 2.8 %
        um over the root of its area, each side 3 um less m3_dw's 0.025 um
        (sky130_fd_pr__model__r+c.model.spice), 0.941 %, and two units'
        difference by sqrt(2) times it, 1.331 %, which 100 samples hold
        within their sampling error; its value, 2 fF/um^2 of the area and
        0.19 fF/um of the perimeter, 19.96 fF."""
        pdk = pdk_lib.load("sky130A")
        unit = mirror.unit_of(
            _passive(pdk.capacitor_class("mim").capacitor(w=units.um(3), l=units.um(3)))
        )
        spread, value = operating_point.passive_spread(Condition(pdk), unit)
        side = 3 - 0.025
        self.assertAlmostEqual(
            value, (2.0 * side**2 + 0.19 * 4 * side) * 1e-15, delta=0.1e-15
        )
        assert_sigma(spread, math.sqrt(2) * 0.028 / side)


def _passive(part: parts.DevicePart) -> circuit_pb2.Device:
    """A device of `part`, a resistor or a capacitor, on nets of its own."""
    return part.device("X", {pin: f"n_{pin}" for pin in part.pins})


class MeasureTest(unittest.TestCase):
    def test_the_specs_operating_point(self) -> None:
        pdk = pdk_lib.load("gf180mcuD")
        mirror = _mirror(pdk)
        measured = operating_point.measure(
            _MirrorSpec(mirror, pdk, NoParameters()), samples=10
        )
        assert measured is not None
        self.assertAlmostEqual(measured.currents["M1"]["d"], 10e-6, delta=1e-9)
        unit = _unit(pdk, circuit_pb2.NMOS)
        sigma = measured.unit_sigma(unit, 5e-6)
        self.assertGreater(sigma, 0)
        self.assertEqual(measured.unit_sigma(unit, 5e-6), sigma)

    def test_a_spec_that_declares_none(self) -> None:
        pdk = pdk_lib.load("gf180mcuD")
        spec = _UnbiasedSpec(_mirror(pdk), pdk, NoParameters())
        self.assertIsNone(operating_point.measure(spec))


if __name__ == "__main__":
    sharded_unittest.main(by_test=True)
