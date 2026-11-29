# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests readings.py and pool_readings.py: a block's readings, as the
readings action writes them of its pool and a sweep reads them in process,
the same bytes, round-tripped through their file with the report that a
check writes of them; the readings of an empty pool, of a spec that
declares nothing and of a use without a lifetime, which plans nothing; of
a spec that refuses a hook; the conditions as the pool's planning holds
them, its errors in its order; the pool's part, read only where a check
reads it; and the pool's values, read of protobuf's maps, the same bytes in
every process."""

from __future__ import annotations

import struct
import tempfile
import unittest
from collections.abc import Mapping, Sequence
from pathlib import Path
from typing import Any
from unittest import mock

import numpy as np
from google.protobuf.message import DecodeError

from ledare import units, units_pb2
from ledare.child import Child
from ledare.circuit import circuit_pb2
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import pdk_pb2
from ledare.requirements import RequirementError
from ledare.schematic.schematic import Block
from ledare.signoff import (
    channels,
    fixture_files,
    fresh_processes,
    pool,
    pool_readings,
    pool_simulations,
)
from ledare.signoff.diode_bias import diode_bias_program
from ledare.signoff.electromigration import simulation
from ledare.signoff.electromigration.at import At
from ledare.signoff.electromigration.entering import Waveforms
from ledare.signoff.electromigration.shapes import ElectromigrationError
from ledare.signoff.electromigration.simulation import (
    catalog,
    conditions_of,
    use_of,
)
from ledare.signoff.electromigration.testing import (
    GF180,
    TECH,
    BiasedSpec,
    IdleSpec,
    LogicSpec,
    chain,
    inverter,
    inverter_spec,
    lifetime,
)
from ledare.signoff.electromigration.testing_pb2 import Use
from ledare.signoff.hot_carriers.channel_readings import ChannelReadings
from ledare.signoff.hot_carriers.channel_readings_pb2 import HotCarriersReadings
from ledare.signoff.readings import (
    Readings,
    VoltageReadings,
    VoltageWaveforms,
    currents_part,
    held_conditions,
    voltages_part,
)
from ledare.signoff.readings_pb2 import PoolReadings
from ledare.signoff.voltages import voltages_program
from ledare.spec import preparation, preparation_pb2
from ledare.spec.conditions import Condition
from ledare.spec.spec import Activity, Spec, activity, operating_point

TARGET = "//t:inverter"

# Doubles that a decimal or a float32 would round: their bits are the test.
_AWKWARD = (0.1 + 0.2, 1e-300, -5e-324, 1.0 / 3.0, 2.0**-1074, 1e308)


def _bits(value: float) -> bytes:
    return struct.pack("<d", value)


def _pooled(spec: Spec[Any, Any]) -> pool.Simulations:
    """`spec`'s pool, simulated in process, as a pool action simulates it."""
    found = catalog(spec, conditions_of(spec, TECH, TARGET))
    planned, results = preparation.local(found, Path(tempfile.mkdtemp()))
    return pool.Simulations(planned, results)


def _empty() -> pool.Simulations:
    """A pool that simulates nothing, as the planning plans of a spec that
    declares nothing or a use whose conditions can't be known."""
    planned = preparation_pb2.Preparation()
    return pool.Simulations(planned, preparation.Results([], [], planned.combined))


def _pool(
    found: Mapping[str, PoolReadings | HotCarriersReadings], check: str
) -> PoolReadings:
    """`check`'s readings of `found`, the action's, of a check but the hot
    carrier check, which has readings of its own."""
    message = found[check]
    assert isinstance(message, PoolReadings)
    return message


def _given(package: circuit_pb2.Package, readings: Readings) -> pool.Given:
    """What a sweep measures `package` of, on gf180mcuD, by `readings`."""
    return pool.Given(TARGET, GF180, package, None, readings, None)


class RoundTripTest(unittest.TestCase):
    """The inverter's readings of its DC state at its nominal supply."""

    @classmethod
    def setUpClass(cls) -> None:
        cls.spec = inverter_spec(scales=(1.0,))
        cls.simulations = _pooled(cls.spec)
        # The pool of channels that the spec's planning plans, of no
        # activity, which holds nothing.
        empty = channels.catalog(cls.spec, conditions_of(cls.spec, TECH, TARGET))
        planned = preparation_pb2.Preparation(identity=empty.identity)
        cls.channels = pool.Simulations(planned, preparation.Results([], []))
        cls.written = pool_readings.written(
            cls.spec,
            TARGET,
            GF180,
            TECH,
            list(pool_readings.READERS),
            cls.simulations,
            # The spec declares no activity, whose channels the hot carrier
            # check's pool would hold.
            channel_simulations=lambda: cls.channels,
        )

    def test_the_action_writes_what_a_sweep_reads(self) -> None:
        """Each check's readings that the action writes of the pool are the
        bytes of those that a sweep reads of it in process, and those that
        it reads in place of the spec."""
        for check, message in self.written.items():
            with self.subTest(check=check):
                found = pool_readings.in_process(
                    self.spec,
                    TARGET,
                    GF180.name,
                    check,
                    self.simulations,
                    self.channels,
                )
                reads = pool_readings.READERS[check]
                if reads.channels:
                    # The hot carrier check's own readings, its pool's part
                    # beside its channels, of which it has none.
                    assert isinstance(found, ChannelReadings)
                    assert isinstance(message, HotCarriersReadings)
                    whole = found.whole()
                    self.assertEqual(list(message.channels), [])
                    message = message.pool
                else:
                    whole = found.complete()
                self.assertEqual(
                    whole.SerializeToString(deterministic=True),
                    self.written[check].SerializeToString(deterministic=True),
                )
                assert isinstance(message, PoolReadings)
                self.assertTrue(message.read)
                self.assertEqual([s.name for s in message.declared.states], ["midway"])
                self.assertEqual(bool(message.currents), reads.currents)
                self.assertEqual(bool(message.voltages), reads.voltages)
                self.assertEqual(message.HasField("dut"), reads.dut)

    def test_through_its_file(self) -> None:
        """The voltage check's readings, read from their file, give the
        report that they give in process, each through the sweep's Python,
        and that the program gives run directly on the file, as its action
        runs it (fixture_files.py's `pool_report`); and the currents and
        voltages, every double of them, that the pool's readers give."""
        message = _pool(self.written, "voltages")
        path = Path(tempfile.mkdtemp()) / "voltages_readings.binpb"
        path.write_bytes(message.SerializeToString(deterministic=True))
        read = Readings.read(path)
        own = Readings(message)
        package = self.spec.dut.package
        report = voltages_program.measure(_given(package, read))
        self.assertEqual(report.error, "")
        self.assertEqual(list(report.states), ["midway"])
        self.assertTrue(report.terminals)
        self.assertEqual(
            report.SerializeToString(deterministic=True),
            voltages_program.measure(_given(package, own)).SerializeToString(
                deterministic=True
            ),
        )
        direct = fixture_files.pool_report(
            "voltages",
            fixture_files.PoolFixture(package, GF180, message, target=TARGET),
            fixture_files.Program(
                voltages_program.PROGRAM, signoff=False, answers="voltages"
            ),
        )
        self.assertEqual(report.SerializeToString(), direct)
        benches = pool_simulations.bound(
            self.simulations, self.spec, conditions_of(self.spec, TECH, TARGET)
        )
        held = simulation.voltages(self.spec, benches)
        self.assertEqual(read.voltages().states, held.states)
        currents = Readings(_pool(self.written, "electromigration")).currents()
        self.assertEqual(currents, simulation.prepared(self.spec, benches))

    def test_every_double_exactly(self) -> None:
        """Awkward doubles, at DC and over a period, keep their bits through
        the readings' file, and their order."""
        at = At("midway", "tt")
        swing = At("cycling", "tt")
        written = PoolReadings(
            read=True,
            voltages=voltages_part(
                VoltageReadings(
                    {at: {"M2": {"s": _AWKWARD[0], "d": _AWKWARD[1]}}},
                    {
                        swing: VoltageWaveforms(
                            np.array(_AWKWARD[:3]),
                            {"M1": {"g": np.array(_AWKWARD[3:])}},
                        )
                    },
                )
            ),
            currents=currents_part(
                {
                    at: {"M2": {"s": _AWKWARD[2], "d": _AWKWARD[3]}},
                    swing: Waveforms(
                        np.array(_AWKWARD[:3]), {"M1": {"g": np.array(_AWKWARD[3:])}}
                    ),
                }
            ),
        )
        read = Readings(PoolReadings.FromString(written.SerializeToString()))
        found = read.voltages()
        self.assertEqual(list(found.states[at]["M2"]), ["s", "d"])
        self.assertEqual(
            [_bits(v) for v in found.states[at]["M2"].values()],
            [_bits(v) for v in _AWKWARD[:2]],
        )
        period = found.periods[swing]
        self.assertEqual(
            [_bits(v) for v in period.times], [_bits(v) for v in _AWKWARD[:3]]
        )
        self.assertEqual(
            [_bits(v) for v in period.volts["M1"]["g"]],
            [_bits(v) for v in _AWKWARD[3:]],
        )
        currents = read.currents()
        self.assertEqual(list(currents), [at, swing])
        held = currents[at]
        assert not isinstance(held, Waveforms)
        self.assertEqual(
            [_bits(v) for v in held["M2"].values()], [_bits(v) for v in _AWKWARD[2:4]]
        )


class _Steering(Spec[units_pb2.Length, Use]):
    """A DC state that holds inp above inn, one that holds neither, and an
    activity that holds each above the other in turn."""

    @operating_point(typical=True)
    def balanced(self, condition: Condition) -> Block:
        raise AssertionError("reading what the spec declares builds nothing")

    @operating_point(steered="inp")
    def high_inp(self, condition: Condition) -> Block:
        raise AssertionError("reading what the spec declares builds nothing")

    @activity(steered=("inn", "inp"))
    def slewing(self, condition: Condition) -> Activity:
        raise AssertionError("reading what the spec declares builds nothing")


class _Following(
    Spec[units_pb2.Length, Use],
    no_activity="a follower",
    no_steering="a follower of a DC level",
):
    """A DC state, and why the use holds no input above the other."""

    @operating_point(typical=True)
    def balanced(self, condition: Condition) -> Block:
        raise AssertionError("reading what the spec declares builds nothing")


class FieldsTest(unittest.TestCase):
    """Each field that a check reads, held to the spec and the children
    themselves rather than to the writer's own encoding."""

    def test_the_electromigration_checks_steering_and_children(self) -> None:
        """Its readings name each steered state's and activity's inputs, why
        the use holds none, and the child that each instance places, by its
        generator and its parameters; no other check's readings hold them."""
        use = Use(lifetime=lifetime(125, (1.0,)))
        spec = _Steering(
            chain(units.um(2), GF180), GF180, units.um(2), requirements=use
        )
        stage = Child(
            "stage",
            "//t:inverter",
            f"{inverter.module}:{inverter.name}",
            inverter,
            "",
            units.um(2),
        )
        written = pool_readings.base(
            spec, TARGET, GF180.name, "electromigration", [stage]
        )
        read = Readings(PoolReadings.FromString(written.SerializeToString()))
        self.assertEqual(
            {
                s.name: s.steered
                for s in written.declared.states
                if s.HasField("steered")
            },
            {"high_inp": "inp"},
        )
        self.assertEqual(
            {s.name for s in written.declared.states}, {"balanced", "high_inp"}
        )
        self.assertEqual(
            {a.name: list(a.steered) for a in written.declared.activities},
            {"slewing": ["inn", "inp"]},
        )
        self.assertEqual(
            read.steered_hooks, {"high_inp": ("inp",), "slewing": ("inn", "inp")}
        )
        self.assertEqual(read.steered_states, {"balanced": None, "high_inp": "inp"})
        self.assertIsNone(read.no_steering)
        self.assertEqual(read.children, {"X1": "//t:inverter", "X2": "//t:inverter"})
        # A child of the same generator at other parameters is no instance's.
        larger = Child(
            stage.field,
            stage.target,
            stage.reference,
            stage.generator,
            stage.path,
            units.um(3),
        )
        self.assertEqual(pool_readings.children_of(spec.dut, [larger]), {})
        other = pool_readings.base(spec, TARGET, GF180.name, "voltages", [stage])
        self.assertEqual(dict(other.children), {})
        self.assertFalse(any(s.HasField("steered") for s in other.declared.states))
        self.assertFalse(any(a.steered for a in other.declared.activities))
        following = _Following(
            chain(units.um(2), GF180), GF180, units.um(2), requirements=use
        )
        refused = Readings(
            pool_readings.base(following, TARGET, GF180.name, "electromigration")
        )
        self.assertEqual(refused.no_steering, "a follower of a DC level")
        self.assertEqual(refused.no_activity, "a follower")
        self.assertEqual(refused.children, {})


def _lacking(
    spec: Spec[Any, Any], digest: str, directory: Path | None = None
) -> tuple[pool.Simulations, list[Condition]]:
    """`spec`'s pool, whose plan names each of its sessions' result by
    `digest`, which `directory` holds, or nothing does; and its
    conditions."""
    conditions = conditions_of(spec, TECH, TARGET)
    found = catalog(spec, conditions)
    planned = preparation_pb2.Preparation(identity=found.identity)
    for entry in found.entries:
        invocation = planned.invocations.add(id=entry.id, complete=True)
        invocation.sessions.add(digest=digest)
    results = preparation.Results([directory] if directory else [], [])
    return pool.Simulations(planned, results), conditions


class MissingResultTest(unittest.TestCase):
    """A pool whose result its plan names can't be read: the diode bias
    check, of a block without a diode, reads none of it and reports, as it
    did when it read the pool itself; the voltage check, which reads it,
    fails of the class and with the words that reading it raises."""

    def _check(self, broken: pool.Simulations, conditions: list[Condition]) -> None:
        spec = inverter_spec(scales=(1.0,))
        try:
            simulation.voltages(spec, pool_simulations.bound(broken, spec, conditions))
        except (ValueError, DecodeError) as error:
            base = error
        else:
            self.fail("the pool read")
        written = pool_readings.written(
            spec, TARGET, GF180, TECH, ["diode_bias", "voltages"], broken
        )
        package = spec.dut.package
        report = diode_bias_program.measure(
            _given(package, Readings(_pool(written, "diode_bias")))
        )
        self.assertEqual((report.diodes, report.error, report.unchecked), (0, "", ""))
        with self.assertRaises(type(base)) as failed:
            voltages_program.measure(
                _given(package, Readings(_pool(written, "voltages")))
            )
        self.assertIs(type(failed.exception), type(base))
        self.assertEqual(str(failed.exception), str(base))

    def test_a_missing_result(self) -> None:
        spec = inverter_spec(scales=(1.0,))
        broken, conditions = _lacking(spec, "missing-dc-result")
        self._check(broken, conditions)
        written = pool_readings.written(spec, TARGET, GF180, TECH, ["voltages"], broken)
        self.assertEqual(_pool(written, "voltages").failure_type, "ValueError")
        self.assertIn("missing-dc-result", _pool(written, "voltages").failure)

    def test_a_result_that_doesnt_parse(self) -> None:
        """protobuf's DecodeError, raised again as itself."""
        spec = inverter_spec(scales=(1.0,))
        directory = Path(tempfile.mkdtemp())
        (directory / "malformed-result.binpb").write_bytes(b"\xff\xff\xff\xff")
        broken, conditions = _lacking(spec, "malformed-result", directory)
        self._check(broken, conditions)
        written = pool_readings.written(spec, TARGET, GF180, TECH, ["voltages"], broken)
        self.assertEqual(_pool(written, "voltages").failure_type, "DecodeError")

    def test_anything_else_fails_the_readings_action(self) -> None:
        """What `FAILURES` doesn't name isn't deferred to the checks: it
        fails the readings action, as it would have failed the check's."""
        spec = inverter_spec(scales=(1.0,))
        broken, _ = _lacking(spec, "missing-dc-result")
        with mock.patch.object(
            pool_simulations, "bound", side_effect=RuntimeError("a bug")
        ):
            with self.assertRaisesRegex(RuntimeError, "^a bug$"):
                pool_readings.written(spec, TARGET, GF180, TECH, ["voltages"], broken)


class EmptyPoolTest(unittest.TestCase):
    """Readings that read nothing of the pool, as its planning planned
    nothing."""

    def test_a_spec_that_declares_nothing(self) -> None:
        """Its refusals, and no conditions or readings; a block without a
        spec has nothing but that."""
        spec = inverter_spec(cls=IdleSpec)
        found = _pool(
            pool_readings.written(spec, TARGET, GF180, TECH, ["voltages"], _empty()),
            "voltages",
        )
        self.assertTrue(found.spec)
        self.assertFalse(found.read)
        self.assertFalse(found.HasField("use"))
        self.assertEqual(
            (found.declared.no_operating_point, found.declared.no_activity),
            (
                "CMOS logic: no current at rest but leakage",
                "a fixture whose input nothing drives",
            ),
        )
        report = voltages_program.measure(_given(spec.dut.package, Readings(found)))
        self.assertIn("its spec declares no DC state and no activity", report.unchecked)
        bare = pool_readings.written(None, TARGET, GF180, TECH, ["voltages"], _empty())
        self.assertEqual(_pool(bare, "voltages"), PoolReadings(spec=False))
        report = voltages_program.measure(
            _given(spec.dut.package, Readings(_pool(bare, "voltages")))
        )
        self.assertEqual(report.unchecked, f"{TARGET} has no spec")

    def test_a_use_without_a_lifetime(self) -> None:
        """The use's error, which the check reports where it would read the
        conditions, the pool unread."""
        spec = BiasedSpec(inverter_spec().dut, GF180, units.um(2), requirements=Use())
        found = _pool(
            pool_readings.written(spec, TARGET, GF180, TECH, ["voltages"], _empty()),
            "voltages",
        )
        self.assertFalse(found.read)
        self.assertTrue(found.use.HasField("lifetime_error"))
        self.assertIn("lifetime", found.use.lifetime_error)
        report = voltages_program.measure(_given(spec.dut.package, Readings(found)))
        self.assertIn("lifetime", report.error)
        self.assertEqual(list(report.terminals), [])

    def test_a_check_that_reads_what_wasnt_read_fails(self) -> None:
        """A check that reads the pool where the action read none, as the
        planning found nothing to simulate, fails rather than reads
        nothing."""
        with self.assertRaisesRegex(ValueError, "found nothing to simulate"):
            Readings(PoolReadings(spec=True)).voltages()


class RefusedHookTest(unittest.TestCase):
    def test_each_hook_refused_or_declared(self) -> None:
        """A spec that refuses activities and declares a DC state, and one
        that refuses DC states and declares an activity: what each declares,
        and why it refuses the other, as the report records it."""
        for cls, states, activities, field, why in (
            (
                BiasedSpec,
                ["midway"],
                [],
                "no_activity",
                "the inverter held midway, biased at DC",
            ),
            (
                LogicSpec,
                [],
                ["cycling"],
                "no_operating_point",
                "CMOS logic: no current at rest but leakage",
            ),
        ):
            with self.subTest(spec=cls.__name__):
                spec = inverter_spec(cls=cls)
                readings = pool_readings.of_spec(
                    spec, TARGET, GF180.name, "voltages", voltages=_unread
                )
                self.assertEqual(
                    (readings.states, readings.activities), (states, activities)
                )
                self.assertEqual(
                    (readings.no_operating_point, readings.no_activity),
                    (why, None) if field == "no_operating_point" else (None, why),
                )
                self.assertEqual(
                    readings.declared,
                    [f"the DC state {s}" for s in states]
                    + [f"the activity {a}" for a in activities],
                )
                # Of the electromigration check alone, the steered states.
                self.assertFalse(readings.message.declared.HasField("no_steering"))


def _unread(spec: Spec[Any, Any], conditions: Sequence[Condition]) -> VoltageReadings:
    raise AssertionError("read the pool")


class ConditionsTest(unittest.TestCase):
    def test_as_the_planning_holds_them(self) -> None:
        """The readings' conditions, held to the PDK's limits, are those of
        `conditions_of`, which the pool's planning plans at; its errors in
        its order: a PDK without limits before a use without a lifetime."""
        spec = inverter_spec()
        use = use_of(spec, TARGET, GF180.name)
        assert use is not None
        self.assertEqual(
            held_conditions(use, TECH, TARGET, spec.pdk),
            conditions_of(spec, TECH, TARGET),
        )
        self.assertEqual(len(use.conditions), 75)
        bare = pdk_pb2.Pdk()
        bare.CopyFrom(GF180.descriptor)
        bare.signoff.electromigration.Clear()
        limitless = Tech(pdk_lib.Pdk(bare))
        lifeless = PoolReadings.Use(lifetime_error="no lifetime")
        with self.assertRaisesRegex(ElectromigrationError, "gives no electromigration"):
            held_conditions(lifeless, limitless, TARGET, spec.pdk)
        with self.assertRaisesRegex(RequirementError, "^no lifetime$"):
            held_conditions(lifeless, TECH, TARGET, spec.pdk)
        self.assertEqual(held_conditions(None, limitless, TARGET, spec.pdk), [])
        hot = use_of(inverter_spec(celsius=400), TARGET, GF180.name)
        assert hot is not None
        with self.assertRaisesRegex(ValueError, "400"):
            held_conditions(hot, TECH, TARGET, spec.pdk)

    def test_a_condition_of_another_pdk_is_refused(self) -> None:
        """Conditions whose supply the check's PDK doesn't give are refused,
        rather than held at another supply."""
        use = use_of(inverter_spec(), TARGET, GF180.name)
        assert use is not None
        use.conditions[0].vdd += 1
        with self.assertRaisesRegex(ValueError, "whose readings they aren't"):
            held_conditions(use, TECH, TARGET, GF180)


class LazyTest(unittest.TestCase):
    def test_the_pool_read_only_where_the_check_reads_it(self) -> None:
        """A check that returns before it reads, as of a block without the
        devices that it holds, reads nothing of the pool in process; one
        that reads raises what reading raised, the readings' error too."""
        spec = inverter_spec()
        readings = pool_readings.of_spec(
            spec, TARGET, GF180.name, "voltages", voltages=_unread
        )
        bare = circuit_pb2.Package(top="t", modules=[circuit_pb2.Module(name="t")])
        report = voltages_program.measure(_given(bare, readings))
        self.assertEqual((report.device_count, report.error), (0, ""))
        with self.assertRaisesRegex(AssertionError, "read the pool"):
            readings.voltages()
        failed = Readings(PoolReadings(spec=True, read=True, error="twice"))
        with self.assertRaisesRegex(ElectromigrationError, "^twice$"):
            failed.currents()

    def test_the_whole_pool_read_once(self) -> None:
        """The pool's part read of one call for every condition of the use,
        as it was planned, the activities' periods with the DC states, and
        not again where the check reads it again: the high-voltage wells'
        readings of the inverter on sky130A at 0.9, 1.0 and 1.083 of its
        supply, 75 conditions, which high_voltage_wells.py's test held of
        the check reading its pool (`asked == [75]`)."""
        sky130 = pdk_lib.load("sky130A")
        spec = inverter_spec(celsius=90, pdk=sky130, scales=(0.9, 1.0, 1.083))
        asked: list[int] = []
        times = np.array([0.0, 1e-9])

        def read(
            spec: Spec[Any, Any], conditions: Sequence[Condition]
        ) -> VoltageReadings:
            asked.append(len(conditions))
            return VoltageReadings(
                {
                    At("midway", c.describe()): {
                        "MP": {"d": 0.9, "g": 0.9, "s": c.vdd, "b": c.vdd},
                        "MN": {"d": 0.9, "g": 0.9, "s": 0.0, "b": 0.0},
                    }
                    for c in conditions
                },
                {
                    At("cycling", c.describe()): VoltageWaveforms(
                        times, {"MP": {"b": np.array([c.vdd, c.vdd])}}
                    )
                    for c in conditions
                },
            )

        readings = pool_readings.of_spec(
            spec, TARGET, sky130.name, "high_voltage_wells", voltages=read
        )
        found = readings.voltages()
        readings.voltages()
        self.assertEqual(asked, [75])
        self.assertEqual((len(found.states), len(found.periods)), (75, 75))

    def test_a_check_without_its_reader(self) -> None:
        with self.assertRaisesRegex(ValueError, "reads the currents"):
            pool_readings.of_spec(None, TARGET, GF180.name, "electromigration")
        with self.assertRaisesRegex(ValueError, "no check that reads the pool"):
            pool_readings.base(None, TARGET, GF180.name, "symmetry")


# A child process's code: a DC state's and an activity's currents and
# voltages read of the pool's results' maps, as simulation.py reads them,
# through the readings' encoding; it prints the readings' digest.
_POOL_IN_A_PROCESS = """
import hashlib
import numpy as np
from ledare.signoff import pool_readings
from ledare.signoff.electromigration import simulation_pb2
from ledare.signoff.electromigration.at import At
from ledare.signoff.electromigration.entering import Waveforms
from ledare.signoff.readings import VoltageReadings, VoltageWaveforms
state = simulation_pb2.DcTerminalsState()
period = simulation_pb2.ActivityTerminals(times=[0.0, 1e-9])
for device in range(40):
    for number, terminal in enumerate("dgsb"):
        state.currents[f"M{device}"].amperes[terminal] = device + number / 8
        state.voltages[f"M{device}"].volts[terminal] = device - number / 8
        period.currents[f"M{device}"].terminals[terminal].amperes[:] = [0.0, number]
        period.voltages[f"M{device}"].terminals[terminal].volts[:] = [number, 0.0]
state = simulation_pb2.DcTerminalsState.FromString(state.SerializeToString())
period = simulation_pb2.ActivityTerminals.FromString(period.SerializeToString())
times = np.array(period.times)
held = {d: dict(t.amperes) for d, t in state.currents.items()}
volts = {d: dict(t.volts) for d, t in state.voltages.items()}
cycled = {
    d: {t: np.array(v.amperes) for t, v in c.terminals.items()}
    for d, c in period.currents.items()
}
swinging = {
    d: {t: np.array(v.volts) for t, v in c.terminals.items()}
    for d, c in period.voltages.items()
}
found = pool_readings._part(
    pool_readings.Reads(currents=True, voltages=True),
    lambda: {At("fed", "tt"): held, At("cycling", "tt"): Waveforms(times, cycled)},
    lambda: VoltageReadings(
        {At("fed", "tt"): volts},
        {At("cycling", "tt"): VoltageWaveforms(times, swinging)},
    ),
)
print(hashlib.sha256(found.SerializeToString(deterministic=True)).hexdigest())
"""


class OrderTest(unittest.TestCase):
    def test_the_same_bytes_in_every_process(self) -> None:
        """A DC state's and an activity's currents and voltages, which the
        pool's results give of maps, whose order protobuf draws in each
        process, are the same readings' bytes in every process, each
        device and terminal by its name."""
        self.assertEqual(len(set(fresh_processes.printed(_POOL_IN_A_PROCESS))), 1)
        self.assertEqual(
            pool_readings.by_name({"M2": {"s": 1, "d": 2}, "M1": {}}),
            {"M1": {}, "M2": {"d": 2, "s": 1}},
        )
        self.assertEqual(
            list(pool_readings.by_name({"M2": {"s": 1, "d": 2}, "M1": {}})["M2"]),
            ["d", "s"],
        )


if __name__ == "__main__":
    unittest.main()
