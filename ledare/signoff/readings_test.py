# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests readings.py and pool_readings.py: a block's readings, as the
readings' program writes them of its pool, the pool rules' targets of the
inverter (`nominal_gf180mcuD_pool`, fixture_pools.bzl), what each check
reads of them, round-tripped through their file with the report that a
check writes of them; readings that record a failure to read the pool,
raised where a check reads it, of its class and in its words; the
readings of an empty pool, of a spec that declares nothing and of a use
without a lifetime, which plans nothing; of a spec that refuses a hook;
the conditions as the pool's planning holds them, its errors in its order;
the pool's part, read only where a check reads it; and the pool's values,
read of protobuf's maps, the same bytes in every process. What the
readings' program writes of a pool is its own tests'
(ledare/signoff/measure/pool_readings_tests.rs)."""

from __future__ import annotations

import struct
import tempfile
import unittest
from collections.abc import Mapping, Sequence
from pathlib import Path
from typing import Any

import numpy as np
from google.protobuf.message import DecodeError

from ledare import units, units_pb2
from ledare.child import Child
from ledare.circuit import circuit_pb2
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import pdk_pb2
from ledare.pdk import testing as pdk_testing
from ledare.requirements import RequirementError
from ledare.schematic.procedural.testing import schematic_script
from ledare.schematic.schematic import Block
from ledare.signoff import (
    fixture_files,
    fixture_pools,
    fresh_processes,
    pool,
    pool_readings,
)
from ledare.signoff.electromigration.at import At
from ledare.signoff.electromigration.entering import Waveforms
from ledare.signoff.electromigration.inverter_pools import POOLS
from ledare.signoff.electromigration.shapes import ElectromigrationError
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
from ledare.signoff.electromigration.use import conditions_of, use_of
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
from ledare.spec.conditions import Condition
from ledare.spec.spec import Activity, Spec, activity, operating_point
from ledare.toolbox.signoff import config_files
from ledare.toolbox.signoff.diode_bias import diode_bias_program
from ledare.toolbox.signoff.voltages import voltages_program

TARGET = "//t:inverter"

# Doubles that a decimal or a float32 would round: their bits are the test.
_AWKWARD = (0.1 + 0.2, 1e-300, -5e-324, 1.0 / 3.0, 2.0**-1074, 1e308)


def _bits(value: float) -> bytes:
    return struct.pack("<d", value)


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
        cls.spec = POOLS["nominal"].spec(GF180)
        found = fixture_pools.every_reading("ledare/signoff", "nominal_gf180mcuD_pool")
        cls.written = {
            check: (
                HotCarriersReadings
                if pool_readings.READERS[check].channels
                else PoolReadings
            ).FromString(data)
            for check, data in found.items()
        }

    def test_each_check_has_what_it_reads(self) -> None:
        """Each check's readings that the readings' program writes of the
        pool, as a block's action runs it, of every check that reads it
        (`POOL_CHECKS` of fixture_pools.bzl, each file that the target
        wrote, held to `READERS`), hold
        what the check reads, its pool's part read, and nothing that it
        doesn't: the hot carrier check's, its pool's part beside its
        channels, of which it has none, as the spec declares no activity."""
        self.assertEqual(sorted(self.written), sorted(pool_readings.READERS))
        for check, message in self.written.items():
            with self.subTest(check=check):
                reads = pool_readings.READERS[check]
                if reads.channels:
                    assert isinstance(message, HotCarriersReadings)
                    self.assertEqual(list(message.channels), [])
                    message = message.pool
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
        runs it (fixture_files.py's `pool_report`); and the same currents
        and voltages, every double of them."""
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
                voltages_program.PROGRAM,
                signoff=False,
                configs=lambda f: (config_files.voltages(f.pdk.name),),
            ),
        )
        self.assertEqual(report.SerializeToString(), direct)
        self.assertEqual(read.voltages().states, own.voltages().states)
        self.assertEqual(len(read.voltages().states), 25)
        electromigration = _pool(self.written, "electromigration")
        self.assertEqual(
            Readings(
                PoolReadings.FromString(electromigration.SerializeToString())
            ).currents(),
            Readings(electromigration).currents(),
        )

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
        the use holds none, and every participating pool check records each
        level-1 instance's exact declared child target and field (while
        diode_bias records neither)."""
        use = Use(lifetime=lifetime(125, (1.0,)))
        spec = _Steering(
            chain(units.um(2), GF180), GF180, units.um(2), requirements=use
        )
        stage = Child(
            "inv",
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
        self.assertEqual(read.child_fields, {"X1": "inv", "X2": "inv"})
        # A child of the same generator at other parameters is no instance's.
        larger = Child(
            stage.field,
            stage.target,
            stage.reference,
            stage.generator,
            stage.path,
            units.um(3),
        )
        self.assertEqual(pool_readings.children_of(spec.dut, [larger]), ({}, {}))
        # All participating pool checks record children and child_fields;
        # steering stays electromigration-only; diode_bias records neither.
        for check, reads in pool_readings.READERS.items():
            other = pool_readings.base(spec, TARGET, GF180.name, check, [stage])
            if reads.children:
                self.assertEqual(
                    dict(other.children),
                    {"X1": "//t:inverter", "X2": "//t:inverter"},
                    check,
                )
                self.assertEqual(
                    dict(other.child_fields), {"X1": "inv", "X2": "inv"}, check
                )
            else:
                self.assertEqual(check, "diode_bias")
                self.assertEqual(dict(other.children), {})
                self.assertEqual(dict(other.child_fields), {})
            if check != "electromigration":
                self.assertFalse(
                    any(s.HasField("steered") for s in other.declared.states), check
                )
                self.assertFalse(
                    any(a.steered for a in other.declared.activities), check
                )
        following = _Following(
            chain(units.um(2), GF180), GF180, units.um(2), requirements=use
        )
        refused = Readings(
            pool_readings.base(following, TARGET, GF180.name, "electromigration")
        )
        self.assertEqual(refused.no_steering, "a follower of a DC level")
        self.assertEqual(refused.no_activity, "a follower")
        self.assertEqual(refused.children, {})
        self.assertEqual(refused.child_fields, {})

    def test_two_fields_with_same_generator_and_parameters_stay_distinct(self) -> None:
        """Two fields sharing one generator and parameters map each instance
        to its own declared target and field regardless of Child list order."""

        @schematic_script(
            parameters=units_pb2.Length,
            children={"first": inverter, "second": inverter},
        )
        def dual(p: units_pb2.Length, pdk: pdk_lib.Pdk) -> str:
            return """
            ports([inp("a"), out("y"), supply("vdd"), ground("vss")])
            instance("X1", child("first"), a = net("a"), y = net("mid"), vdd = net("vdd"), vss = net("vss"))
            instance("X2", child("second"), a = net("mid"), y = net("y"), vdd = net("vdd"), vss = net("vss"))
            """

        dut = dual(units.um(2), GF180)
        first = Child(
            "first",
            "//t:inverter_a",
            f"{inverter.module}:{inverter.name}",
            inverter,
            "",
            units.um(2),
        )
        second = Child(
            "second",
            "//t:inverter_b",
            f"{inverter.module}:{inverter.name}",
            inverter,
            "",
            units.um(2),
        )
        expected = (
            {"X1": "//t:inverter_a", "X2": "//t:inverter_b"},
            {"X1": "first", "X2": "second"},
        )
        self.assertEqual(pool_readings.children_of(dut, [first, second]), expected)
        self.assertEqual(pool_readings.children_of(dut, [second, first]), expected)

    def test_undeclared_placement_gets_no_child_mapping(self) -> None:
        """A level-1 instance absent from `dut.child_fields` receives empty
        children and child_fields even when its placed block matches a Child's
        generator and parameters."""
        dut = chain(units.um(2), GF180)
        undeclared = Block(
            package=dut.package,
            origin=dut.origin,
            _blocks=dut.blocks,
            _child_fields={},
        )
        stage = Child(
            "inv",
            "//t:inverter",
            f"{inverter.module}:{inverter.name}",
            inverter,
            "",
            units.um(2),
        )
        self.assertEqual(pool_readings.children_of(undeclared, [stage]), ({}, {}))


def _failed(spec: Spec[Any, Any], check: str, failure: Exception) -> PoolReadings:
    """`check`'s readings of `spec`, which record `failure`, which reading
    the pool raised, of its class and its words, as the readings' program
    records a result that the pool lacks or that doesn't parse."""
    found = pool_readings.base(spec, TARGET, GF180.name, check)
    found.read = True
    found.failure_type = type(failure).__name__
    found.failure = str(failure)
    return found


class FailureTest(unittest.TestCase):
    """Readings that record a failure to read the pool, as of a result that
    the pool lacks or that doesn't parse: the diode bias check, of a block
    without a diode, reads none of it and reports, as it did when it read
    the pool itself; the voltage check, which reads it, fails of the class
    and with the words that reading it raised."""

    def test_each_failure(self) -> None:
        spec = inverter_spec(scales=(1.0,))
        package = spec.dut.package
        for failure in (
            ValueError("missing simulation result missing-dc-result"),
            DecodeError("Error parsing message with type 'ledare.sim.SessionResult'"),
        ):
            with self.subTest(failure=type(failure).__name__):
                report = diode_bias_program.measure(
                    _given(package, Readings(_failed(spec, "diode_bias", failure)))
                )
                self.assertEqual(
                    (report.diodes, report.error, report.unchecked), (0, "", "")
                )
                with self.assertRaises(type(failure)) as failed:
                    voltages_program.measure(
                        _given(package, Readings(_failed(spec, "voltages", failure)))
                    )
                self.assertIs(type(failed.exception), type(failure))
                self.assertEqual(str(failed.exception), str(failure))


class EmptyPoolTest(unittest.TestCase):
    """Readings that read nothing of the pool, as its planning planned
    nothing."""

    def test_a_spec_that_declares_nothing(self) -> None:
        """Its refusals, and no conditions or readings; a block without a
        spec has nothing but that."""
        spec = inverter_spec(cls=IdleSpec)
        found = pool_readings.base(spec, TARGET, GF180.name, "voltages")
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
        bare = pool_readings.base(None, TARGET, GF180.name, "voltages")
        self.assertEqual(bare, PoolReadings(spec=False, kind="voltages"))
        report = voltages_program.measure(_given(spec.dut.package, Readings(bare)))
        self.assertEqual(report.unchecked, f"{TARGET} has no spec")

    def test_a_use_without_a_lifetime(self) -> None:
        """The use's error, which the check reports where it would read the
        conditions, the pool unread."""
        spec = BiasedSpec(inverter_spec().dut, GF180, units.um(2), requirements=Use())
        found = pool_readings.base(spec, TARGET, GF180.name, "voltages")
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
        sky130 = pdk_testing.load("sky130A")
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
# voltages read of maps of the pool's results' messages, as a test or a
# fixture gives them in process (`of_spec`), through the readings'
# encoding; it prints the readings' digest.
_POOL_IN_A_PROCESS = """
import hashlib
import numpy as np
from ledare.signoff import pool_readings
from ledare.signoff.electromigration import simulation_pb2
from ledare.signoff.electromigration.at import At
from ledare.signoff.electromigration.entering import Waveforms
from ledare.signoff.readings import VoltageReadings, VoltageWaveforms
from ledare.signoff.readings_pb2 import PoolReadings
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
found = PoolReadings(read=True)
pool_readings._kept(
    found,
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
        """A DC state's and an activity's currents and voltages, given of
        maps, whose order protobuf draws in each process, are the same
        readings' bytes in every process, each device and terminal by its
        name (`by_name`)."""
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
