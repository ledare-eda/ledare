# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The protocol's messages hold what the Rust deck compiler and measurement
types' programs need: `condition_proto`, `fixture_proto` and `simulation_proto`
encode every field of a condition, testbench fixture and planned simulation
into their protobuf messages, `pack`/`unpack` check types, and `results_of` /
`decode.held` decode solver plots into read-only results, read of the
vectors that they name, held in memory."""

from __future__ import annotations

import unittest
from dataclasses import replace
from typing import Any, cast

import numpy as np

from ledare.circuit import circuit_pb2
from ledare.pdk import testing as pdk_testing
from ledare.pdk.pdk import Pdk
from ledare.quantity.quantity import Quantity
from ledare.schematic import parts
from ledare.schematic.schematic import Block, Netlist, ground, inp, out
from ledare.sim.compile import compile_pb2
from ledare.sim.gradient import Gradient, Place, Places
from ledare.sim.mismatch import Unit, Units
from ledare.spec.conditions import (
    Condition,
    corners,
    nominal,
    passive_corners,
    supplies,
    sweep,
    temperatures,
)
from ledare.spec.measurements import protocol_pb2
from ledare.spec.measurements.framework.protocol import (
    condition_proto,
    fixture_proto,
)
from ledare.spec.measurements.measurement_type import (
    Ac,
    Dc,
    Noise,
    Op,
    Simulation,
    Tran,
    drive,
)
from ledare.spec.measurements.protocol import (
    ProtocolError,
    pack,
    planned_proto,
    results_of,
    simulation_proto,
    taken,
    unpack,
)
from ledare.spec.measurements.testing import testing
from ledare.spec.preparation_pb2 import WorkflowState


def _pdk() -> Pdk:
    return pdk_testing.load("gf180mcuD")


def _conditions(pdk: Pdk) -> list[Condition]:
    """Conditions of every field: corners, temperatures and supplies whose
    doubles have many bits, a passive corner, a swept dimension, Monte
    Carlo samples, gradients of either parameter and Ledare's estimates."""
    found = [
        *(
            corners("ss", "ff")
            * temperatures(-40, 27, 0.1, 125.0000001)
            * supplies(0.9, 1 / 3, 1.1)
        ).resolve(pdk),
        *(passive_corners("hl") * sweep("iin", Quantity(value=2e-5, unit="A"))).resolve(
            pdk
        ),
    ]
    (base,) = nominal.resolve(pdk)
    return [
        *found,
        replace(base, sample=3, mismatch=True),
        replace(base, sample=9, mismatch=True, process=True, supply_class="core"),
        replace(base, gradient=Gradient("threshold", "nmos", 0.6, 0.8, 10.0)),
        replace(base, gradient=Gradient("current_factor", "pmos", -1.0, 0.0, 10.0 / 3)),
    ]


def _stage(pdk: Pdk) -> Block:
    """A stage of one NMOS, a module that a testbench places."""
    core = pdk.device_class("core")
    netlist = Netlist()
    netlist.add(
        "M1",
        core.nmos(w=core.min_width_nm * 2, l=core.min_length_nm),
        d="d",
        g="g",
        s="s",
        b="s",
    )
    return netlist.build("stage", [inp("g"), out("d"), ground("s")])


def _testbench(stage: Block, *more: Block) -> Block:
    """A testbench that places `stage`, and each of `more`, between vdd and
    ground."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("VDD", parts.vsource(1.0), p="vdd", n="gnd")
    for index, block in enumerate((stage, *more), 1):
        netlist.add(f"X{index}", block, g="vdd", d="vdd", s="gnd")
    return netlist.build("testbench", [ground("gnd")])


def _placed(stage: Block, x: float) -> Block:
    found = (Place("M1", "nmos", x, -x / 3),)
    return replace(stage, places=Places(lambda: found))


class _Named:
    """An operating point of a class of its own, of the name `Op`, as
    ledare/sim's own was."""

    plot_prefix = "operating point"


_Named.__name__ = _Named.__qualname__ = "Op"


class ConditionTest(unittest.TestCase):
    def test_condition_proto_encodes_every_field_to_the_last_bit(self) -> None:
        pdk = _pdk()
        conditions = _conditions(pdk)
        self.assertEqual(len(conditions), 2 * 4 * 3 + 1 + 4)
        for condition in conditions:
            with self.subTest(condition=condition.describe()):
                message = condition_proto(condition)
                again = compile_pb2.Condition.FromString(
                    message.SerializeToString(deterministic=True)
                )
                expected = compile_pb2.Condition(
                    corner=condition.corner,
                    passive_corner=condition.passive_corner,
                    temperature=Quantity(value=condition.temperature_c, unit="degC"),
                    supply_scale=Quantity(value=condition.supply_scale, unit="1"),
                    supply_class=condition.supply_class,
                    sample=condition.sample,
                    mismatch=condition.mismatch,
                    process=condition.process,
                    swept=[
                        compile_pb2.Swept(
                            name=name, quantity=Quantity(value=value, unit=unit)
                        )
                        for name, value, unit in condition.values
                    ],
                )
                if condition.gradient is not None:
                    expected.gradient.polarity = condition.gradient.polarity
                    expected.gradient.dx = condition.gradient.dx
                    expected.gradient.dy = condition.gradient.dy
                    if condition.gradient.parameter == "threshold":
                        expected.gradient.threshold.CopyFrom(
                            Quantity(value=condition.gradient.size, unit="V/m")
                        )
                    else:
                        expected.gradient.current_factor.CopyFrom(
                            Quantity(value=condition.gradient.size, unit="1/m")
                        )
                self.assertEqual(again, expected)
                self.assertEqual(
                    again.HasField("gradient"), condition.gradient is not None
                )


class FixtureTest(unittest.TestCase):
    def test_fixture_proto_encodes_testbench_and_sorted_annotations(self) -> None:
        """Its package, and the places, units, scales of the stress and
        schematics that its blocks carry, deduplicated and sorted by module."""
        pdk = _pdk()
        stage = _stage(pdk)
        units = (Unit("X4", "M1", 0, "nfet_03v3"), Unit("X5", "M1", 1, "nfet_03v3"))
        annotated = replace(
            _placed(stage, 1500.5),
            units=Units(lambda: units),
            stress_scale=0.75,
            schematic=_stage(pdk),
        )
        testbench = _testbench(annotated, annotated)
        message = fixture_proto(testbench)
        again = compile_pb2.Fixture.FromString(
            message.SerializeToString(deterministic=True)
        )
        expected = compile_pb2.Fixture(
            testbench=testbench.package,
            annotated=[
                compile_pb2.Annotated(
                    module=stage.name,
                    places=compile_pb2.Places(
                        places=[
                            compile_pb2.Place(
                                device="M1",
                                polarity="nmos",
                                x=Quantity(value=1500.5, unit="nm"),
                                y=Quantity(value=-1500.5 / 3, unit="nm"),
                            )
                        ]
                    ),
                    units=compile_pb2.Units(
                        units=[
                            compile_pb2.Unit(
                                instance="X4",
                                device="M1",
                                index=0,
                                cell="nfet_03v3",
                            ),
                            compile_pb2.Unit(
                                instance="X5",
                                device="M1",
                                index=1,
                                cell="nfet_03v3",
                            ),
                        ]
                    ),
                    stress_scale=0.75,
                    schematic=stage.package,
                )
            ],
        )
        self.assertEqual(again, expected)

    def test_blocks_of_a_module_carry_the_same(self) -> None:
        stage = _stage(_pdk())
        with self.assertRaisesRegex(ProtocolError, "carry different places"):
            fixture_proto(_testbench(_placed(stage, 1.0), _placed(stage, 2.0)))
        with self.assertRaisesRegex(ProtocolError, "carry different places"):
            fixture_proto(_testbench(_placed(stage, 1.0), stage))


class PackedTest(unittest.TestCase):
    def test_a_message_of_another_type_is_refused(self) -> None:
        packed = pack(Quantity(value=1.0, unit="V"))
        self.assertEqual(unpack(packed, Quantity), Quantity(value=1.0, unit="V"))
        with self.assertRaisesRegex(
            ProtocolError, "a ledare.Quantity, where a ledare.spec.WorkflowState"
        ):
            unpack(packed, WorkflowState)


class ResultTest(unittest.TestCase):
    """A result as a type reads it (`results_of`), of plots that the testing
    facade writes (`testing.analysis_result`); the reader of a stage's
    results, which names them, is ledare/spec/runner/stages_tests.rs's."""

    def test_a_result_that_names_no_ground_is_refused(self) -> None:
        noise = testing.analysis_result(
            ground="gnd",
            sweep=[10.0, 100.0],
            output_noise=[2e-9, 4e-9],
            input_noise=[1e-9, 3e-9],
        )
        unground = protocol_pb2.SimulationResult(analyses=[noise])
        unground.analyses[0].ground = ""
        with self.assertRaisesRegex(ProtocolError, "names no ground"):
            results_of([unground], WorkflowState(), testing.plot_reader())

    def test_decoded_result_case_insensitive_and_probe_boundary(self) -> None:
        analysis = testing.analysis_result(
            ground="vss",
            sweep=[0.0],
            voltages={"out": [1.25]},
            currents={"VDD": [-2e-3]},
            probes={
                ("DUT", "X1", "mid"): [0.6],
                ("DUT", "R1.b"): [0.9],
            },
        )
        (result,) = results_of(
            [protocol_pb2.SimulationResult(analyses=[analysis])],
            WorkflowState(),
            testing.plot_reader(),
        ).sessions[0]
        self.assertEqual(result.v("OUT").tolist(), [1.25])
        self.assertEqual(result.i("vdd").tolist(), [-2e-3])
        self.assertEqual(result.v("VSS").tolist(), [0.0])
        self.assertEqual(result.v("MID", inside=("dut", "x1")).tolist(), [0.6])
        self.assertEqual(result.v("r1.B", inside=("dut",)).tolist(), [0.9])
        # Boundary between `inside` instances and dotted net names is kept.
        with self.assertRaises(KeyError):
            result.v("X1.mid", inside=("DUT",))
        with self.assertRaises(KeyError):
            result.v("b", inside=("DUT", "R1"))

    def test_a_readings_voltage_is_the_weighted_sum_of_its_nodes(self) -> None:
        # proposals/done/names_and_terminals.md, step 5: a reading names each
        # node that it reads, with its weight, the ground's of no vector; `v`
        # sums them in their order, each part apart.
        tran = testing.analysis_result(
            ground="gnd",
            sweep=[0.0, 1e-9, 2e-9],
            probes={("DUT", "mid"): [0.1, 0.2, 0.3]},
            readings={
                ("DUT", "M1.g"): [([1.0, 2.0, 3.0], 0.5), ([3.0, 2.0, 1.0], 0.5)],
                ("DUT", "M1.s"): [(None, 0.5), ([1.0, 1.0, 1.0], 0.5)],
                ("DUT", "M2.s"): [(None, 1.0)],
                ("DUT", "X1.out"): [([0.1, 0.2, 0.7], 1.0)],
            },
        )
        ac = testing.analysis_result(
            ground="gnd",
            sweep=[1.0, 10.0],
            readings={
                ("DUT", "M1.g"): [([1 + 2j, 3j], 0.25), ([2 - 1j, 1.0], 0.75)],
            },
        )
        (tran_result, ac_result) = results_of(
            [protocol_pb2.SimulationResult(analyses=[tran, ac])],
            WorkflowState(),
            testing.plot_reader(),
        ).sessions[0]
        self.assertEqual(
            tran_result.v("M1.g", inside=("DUT",)).tolist(), [2.0, 2.0, 2.0]
        )
        # The ground's share reads 0 V, keeping its weight.
        self.assertEqual(
            tran_result.v("m1.S", inside=("dut",)).tolist(), [0.5, 0.5, 0.5]
        )
        self.assertEqual(
            tran_result.v("M2.s", inside=("DUT",)).tolist(), [0.0, 0.0, 0.0]
        )
        # A reading of one node of weight 1 is its vector, bit for bit.
        self.assertEqual(
            tran_result.v("X1.out", inside=("DUT",)).tobytes(),
            np.array([0.1, 0.2, 0.7]).tobytes(),
        )
        self.assertEqual(
            tran_result.v("mid", inside=("DUT",)).tolist(), [0.1, 0.2, 0.3]
        )
        weighted = ac_result.v("M1.g", inside=("DUT",))
        self.assertEqual(weighted.dtype, np.complex128)
        self.assertEqual(
            weighted.tolist(),
            [
                complex(0.25 * 1 + 0.75 * 2, 0.25 * 2 + 0.75 * -1),
                complex(0.25 * 0 + 0.75 * 1, 0.25 * 3 + 0.75 * 0),
            ],
        )
        # A reading that the results lack is refused, naming those they have.
        with self.assertRaisesRegex(KeyError, r"v\(xdut\.m1\.g\)"):
            tran_result.v("M9.g", inside=("DUT",))
        # A result equals itself, its terms read alike.
        self.assertEqual(tran_result, tran_result)


class SimulationPlanTest(unittest.TestCase):
    def test_simulation_proto_carries_a_readings_probes_among_its_readings(
        self,
    ) -> None:
        # A probe whose path the fixture's view reads a voltage at, a
        # device's terminal or an instance's port, crosses among the
        # simulation's readings, each once, in its order; every other among
        # its probes (proposals/done/names_and_terminals.md, step 5).
        simulation = Simulation(
            (Op(),), probes=("DUT/M1.g", "DUT/mid", "DUT/X1.out", "DUT/M1.g")
        )
        found = simulation_proto(simulation, frozenset({"DUT/M1.g", "DUT/X1.out"}))
        self.assertEqual(list(found.probes), ["DUT/mid"])
        self.assertEqual(list(found.readings), ["DUT/M1.g", "DUT/X1.out"])
        plain = simulation_proto(simulation)
        self.assertEqual(
            list(plain.probes), ["DUT/M1.g", "DUT/mid", "DUT/X1.out", "DUT/M1.g"]
        )
        self.assertEqual(list(plain.readings), [])
        planned = planned_proto([simulation], frozenset({"DUT/X1.out"}))
        self.assertEqual(list(planned.plans[0].readings), ["DUT/X1.out"])

    def test_simulation_proto_encodes_every_analysis_probe_and_drive(self) -> None:
        pulsed = parts.pulse(0.0, 1.8, rise_s=1e-9, width_s=1e-6, period_s=2e-6)
        pwl = [(0.0, 0.25), (1e-9, 0.75)]
        original = Simulation(
            analyses=(
                Op(),
                Dc("VIN", -0.1, 1.0 / 3.0, 1e-3),
                Ac(1.0 / 3.0, 1e9, 25),
                Tran(1e-9, 1e-6),
                Tran(1e-9, 1e-6, max_step_s=2e-10, method="trapezoidal"),
                Tran(2e-9, 5e-6, max_step_s=5e-10, method="gear"),
                Noise("out", "VIN", 10.0, 1e8, 15),
            ),
            probes=("X1/mid", "X1/X2/tail"),
            drives=(
                drive("VIN", 0.5, ac=1.0, transient=pulsed),
                drive("VDD", 1.8, transient=pwl),
            ),
        )
        encoded = simulation_proto(original).SerializeToString(deterministic=True)
        decoded = compile_pb2.Simulation.FromString(encoded)
        expected = compile_pb2.Simulation(
            analyses=[
                compile_pb2.Analysis(op=compile_pb2.Op()),
                compile_pb2.Analysis(
                    dc=compile_pb2.Dc(
                        source="VIN",
                        start=Quantity(value=-0.1, unit="V"),
                        stop=Quantity(value=1.0 / 3.0, unit="V"),
                        step=Quantity(value=1e-3, unit="V"),
                    )
                ),
                compile_pb2.Analysis(
                    ac=compile_pb2.Ac(
                        start=Quantity(value=1.0 / 3.0, unit="Hz"),
                        stop=Quantity(value=1e9, unit="Hz"),
                        points_per_decade=25,
                    )
                ),
                compile_pb2.Analysis(
                    tran=compile_pb2.Tran(
                        step=Quantity(value=1e-9, unit="s"),
                        stop=Quantity(value=1e-6, unit="s"),
                        method=compile_pb2.Tran.TRAPEZOIDAL,
                    )
                ),
                compile_pb2.Analysis(
                    tran=compile_pb2.Tran(
                        step=Quantity(value=1e-9, unit="s"),
                        stop=Quantity(value=1e-6, unit="s"),
                        max_step=Quantity(value=2e-10, unit="s"),
                        method=compile_pb2.Tran.TRAPEZOIDAL,
                    )
                ),
                compile_pb2.Analysis(
                    tran=compile_pb2.Tran(
                        step=Quantity(value=2e-9, unit="s"),
                        stop=Quantity(value=5e-6, unit="s"),
                        max_step=Quantity(value=5e-10, unit="s"),
                        method=compile_pb2.Tran.GEAR,
                    )
                ),
                compile_pb2.Analysis(
                    noise=compile_pb2.Noise(
                        output="out",
                        source="VIN",
                        start=Quantity(value=10.0, unit="Hz"),
                        stop=Quantity(value=1e8, unit="Hz"),
                        points_per_decade=15,
                    )
                ),
            ],
            probes=["X1/mid", "X1/X2/tail"],
            drives=[
                compile_pb2.Drive(
                    source="VIN",
                    value=circuit_pb2.SourceValue(
                        dc=0.5,
                        ac_magnitude=1.0,
                        pulse=pulsed,
                    ),
                ),
                compile_pb2.Drive(
                    source="VDD",
                    value=circuit_pb2.SourceValue(
                        dc=1.8,
                        pwl=circuit_pb2.PiecewiseLinear(
                            points=[
                                circuit_pb2.PiecewiseLinear.Point(
                                    time_s=0.0, value=0.25
                                ),
                                circuit_pb2.PiecewiseLinear.Point(
                                    time_s=1e-9, value=0.75
                                ),
                            ]
                        ),
                    ),
                ),
            ],
        )
        self.assertEqual(decoded, expected)
        self.assertFalse(decoded.analyses[3].tran.HasField("max_step"))
        self.assertTrue(decoded.analyses[4].tran.HasField("max_step"))

    def test_simulation_proto_encodes_a_break(self) -> None:
        """A simulation that breaks a loop names its terminal, once; one that
        breaks none names none."""
        analysis = Ac(1.0, 10e9, 20)
        self.assertEqual(
            list(simulation_proto(Simulation((analysis,), broken="DUT/M11.g")).broken),
            ["DUT/M11.g"],
        )
        self.assertEqual(list(simulation_proto(Simulation((analysis,))).broken), [])
        for broken in (b"DUT/M11.g", 1, cast(Any, type("Text", (str,), {}))("X")):
            with self.subTest(broken=broken):
                with self.assertRaisesRegex(ProtocolError, "a break's terminal is a"):
                    simulation_proto(Simulation((analysis,), broken=cast(Any, broken)))

    def test_simulator_analyses_and_invalid_plans_are_refused(self) -> None:
        with self.assertRaisesRegex(ProtocolError, "where the API's Op"):
            simulation_proto(Simulation((cast(Any, _Named()),)))
        with self.assertRaisesRegex(ProtocolError, "at least one analysis"):
            simulation_proto(Simulation(()))
        with self.assertRaisesRegex(ProtocolError, "outside uint32"):
            simulation_proto(Simulation((Ac(1.0, 1e3, -1),)))


class SimulationNameTest(unittest.TestCase):
    """A type's name of a simulation (`Simulation.name`) is taken with it
    and written beside the plans (`Planned.names`), never into a plan, so
    that what a compile program reads of a named simulation is the unnamed
    one's (proposals/done/looks.md, step 10)."""

    def test_a_name_is_written_beside_the_plans_and_in_no_plan(self) -> None:
        point = Simulation((Op(),), probes=("DUT/mid",))
        sweep = Simulation((Dc("VIN", 0.0, 1.8, 0.1),))
        named = planned_proto(
            (replace(point, name="code 3071"), sweep, replace(point, name="code 7"))
        )
        unnamed = planned_proto((point, sweep, point))
        self.assertEqual(list(named.names), ["code 3071", "", "code 7"])
        self.assertEqual(list(named.plans), list(unnamed.plans))
        # A stage that names none writes no names, as before names were.
        self.assertEqual(list(unnamed.names), [])
        self.assertEqual(
            unnamed.SerializeToString(deterministic=True),
            protocol_pb2.Planned(
                plans=[
                    simulation_proto(point),
                    simulation_proto(sweep),
                    simulation_proto(point),
                ]
            ).SerializeToString(deterministic=True),
        )
        self.assertEqual(taken(replace(point, name="code 3071")).name, "code 3071")
        self.assertIsNone(taken(point).name)

    def test_an_empty_name_another_kind_or_two_alike_are_refused(self) -> None:
        point = Simulation((Op(),))
        with self.assertRaisesRegex(ProtocolError, "name is empty"):
            planned_proto((replace(point, name=""),))
        with self.assertRaisesRegex(ProtocolError, "name is a int, not a str"):
            planned_proto((replace(point, name=cast(Any, 3071)),))
        with self.assertRaisesRegex(
            ProtocolError, "two simulations of a stage are named 'fine scan'"
        ):
            planned_proto(
                (replace(point, name="fine scan"), replace(point, name="fine scan"))
            )


if __name__ == "__main__":
    unittest.main()
