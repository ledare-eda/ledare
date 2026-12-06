# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The protocol's messages hold what the Rust deck compiler and measurement
types' programs need: `condition_proto`, `fixture_proto` and `simulation_proto`
encode every field of a condition, testbench fixture and planned simulation
into their protobuf messages, `pack`/`unpack` check types, and `results_of` /
`decode.held` decode solver plots into read-only results, read of the
vectors that they name, held in memory."""

from __future__ import annotations

import shutil
import tempfile
import unittest
from dataclasses import replace
from pathlib import Path
from typing import Any, cast

import numpy as np

from ledare.circuit import circuit_pb2
from ledare.pdk import testing as pdk_testing
from ledare.pdk.pdk import Pdk
from ledare.quantity.quantity import Quantity
from ledare.schematic import parts
from ledare.schematic.schematic import Block, Netlist, ground, inp, out
from ledare.sim import session_testing
from ledare.sim.compile import compile_pb2
from ledare.sim.gradient import Gradient, Place, Places
from ledare.sim.mismatch import Estimated, Unit, Units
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
from ledare.spec.measurements.framework.decode import held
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
    results_of,
    simulation_proto,
    unpack,
)
from ledare.spec.preparation_pb2 import PreparedSession, WorkflowState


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
    estimated = (
        Estimated("estimated_resistor_mismatch", "ppolyf_u_1k", "rsh", "par", 3.47e-08),
        Estimated("estimated_capacitor_mismatch", "cap_mim", "c", "m", None),
    )
    return [
        *found,
        replace(base, sample=3, mismatch=True, estimated=estimated),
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
                for est in condition.estimated:
                    item = expected.estimated.add(
                        name=est.name,
                        cell=est.cell,
                        parameter=est.parameter,
                        parallel=est.parallel,
                    )
                    if est.scale is not None:
                        item.scale = est.scale
                self.assertEqual(again, expected)
                self.assertEqual(
                    again.HasField("gradient"), condition.gradient is not None
                )
                self.assertEqual(
                    [item.HasField("scale") for item in again.estimated],
                    [est.scale is not None for est in condition.estimated],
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
            ProtocolError, "a ledare.Quantity, where a ledare.spec.PreparedSession"
        ):
            unpack(packed, PreparedSession)


def _raw_plot(
    name: str,
    flags: str,
    variables: list[tuple[str, str]],
    values: list[float],
    points: int,
) -> bytes:
    header = (
        f"Title: * test\nDate: now\nPlotname: {name}\nFlags: {flags}\n"
        f"No. Variables: {len(variables)}\nNo. Points: {points}\nVariables:\n"
        + "".join(f"\t{i}\t{var}\t{kind}\n" for i, (var, kind) in enumerate(variables))
        + "Binary:\n"
    ).encode("ascii")
    return header + np.asarray(values, dtype="<f8").tobytes()


class SimulationResultTest(unittest.TestCase):
    def _session(self, digest: str, outputs: dict[str, bytes]) -> Path:
        """A session's files of `outputs`, raw plots and text by their
        names, as the kernel writes them, of the request `digest`, in a
        directory of the test's own."""
        directory = Path(tempfile.mkdtemp(prefix="protocol-test-"))
        self.addCleanup(shutil.rmtree, directory)
        session_testing.write_session(directory, digest, outputs)
        return directory

    def _bench(self, ground_name: str = "gnd") -> compile_pb2.Fixture:
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add("DD", parts.vsource(1.8), p="vdd", n=ground_name)
        return fixture_proto(netlist.build("bench", [ground(ground_name)]))

    def test_it_decodes_the_seeds_analyses_and_refuses_bad_results(self) -> None:
        fixture = self._bench("vss")
        op_raw = _raw_plot(
            "Operating Point",
            "real",
            [("v(vdd)", "voltage"), ("i(vdd)", "current")],
            [1.8, -1e-3],
            1,
        )
        ac_raw = _raw_plot(
            "AC Analysis",
            "complex",
            [
                ("frequency", "frequency"),
                ("v(vdd)", "voltage"),
                ("i(vdd)", "current"),
            ],
            [1e3, 0.0, 1.0, -0.5, -1e-3, 2e-4],
            1,
        )
        session = PreparedSession(
            digest="abc",
            seed=3,
            commands=["op", "ac"],
            plot_prefixes=["operating point", "ac analysis"],
        )
        result = self._session(
            "abc",
            {
                "3_1.raw": ac_raw,
                "4_0.raw": op_raw,
                "3_0.raw": op_raw,
                "readback_3": b"ok",
            },
        )
        decoded = held(session, result, fixture)
        found = decoded.result
        self.assertEqual(len(found.analyses), 2)
        op, ac = results_of([found], WorkflowState(), decoded.plots).sessions[0]
        self.assertEqual(op.scalar_v("vdd"), 1.8)
        self.assertEqual(op.scalar_i("DD"), -1e-3)
        # Ground has no voltage vector and returns read-only zeros of sweep length.
        self.assertEqual(found.analyses[0].ground, "vss")
        self.assertNotIn("vss", [n.name for n in found.analyses[0].voltages])
        gnd = op.v("vss")
        self.assertEqual(gnd.tolist(), [0.0])
        self.assertFalse(gnd.flags.writeable)
        self.assertFalse(op.x.flags.writeable)
        self.assertFalse(op.v("vdd").flags.writeable)
        self.assertFalse(op.i("DD").flags.writeable)
        # Unsaved net / probe / noise raises KeyError.
        with self.assertRaises(KeyError):
            op.v("missing")
        with self.assertRaises(KeyError):
            op.v("mid", inside=["DUT"])
        with self.assertRaises(KeyError):
            _ = op.onoise
        # Complex AC values preserve exact real and imaginary parts.
        self.assertEqual(ac.x.tolist(), [1e3])
        self.assertEqual(ac.v("vdd").tolist(), [1.0 - 0.5j])
        self.assertEqual(ac.i("DD").tolist(), [-1e-3 + 2e-4j])
        self.assertEqual(ac.v("vss").tolist(), [0.0])

        # Wrong digest and missing waveform refused.
        with self.assertRaisesRegex(ProtocolError, "where abc's is expected"):
            held(session, self._session("x", {}), fixture)
        (result / "3_1.arrow").unlink()
        with self.assertRaisesRegex(ProtocolError, "has no output 3_1.raw"):
            held(session, result, fixture)

    def test_noise_analysis_decodes_spectra_and_refuses_voltages(self) -> None:
        fixture = self._bench()
        noise_raw = _raw_plot(
            "Noise Spectral Density Curves",
            "real",
            [
                ("frequency", "frequency"),
                ("onoise_spectrum", "voltage"),
                ("inoise_spectrum", "voltage"),
            ],
            [10.0, 2e-9, 1e-9, 100.0, 4e-9, 3e-9],
            2,
        )
        session = PreparedSession(
            digest="n1",
            seed=0,
            commands=["noise ..."],
            plot_prefixes=["noise spectral density curves"],
        )
        result = self._session("n1", {"0_0.raw": noise_raw})
        decoded = held(session, result, fixture)
        found = decoded.result
        (analysis,) = found.analyses
        self.assertEqual(list(analysis.voltages), [])
        self.assertEqual(list(analysis.currents), [])
        self.assertEqual(list(analysis.probes), [])
        self.assertEqual(analysis.ground, "gnd")
        (noise,) = results_of([found], WorkflowState(), decoded.plots).sessions[0]
        self.assertEqual(noise.x.tolist(), [10.0, 100.0])
        self.assertEqual(noise.onoise.tolist(), [2e-9, 4e-9])
        self.assertEqual(noise.inoise.tolist(), [1e-9, 3e-9])
        self.assertFalse(noise.onoise.flags.writeable)
        self.assertFalse(noise.inoise.flags.writeable)
        # Ground returns sweep-length read-only zeros on Noise analyses too,
        # matching case variants of the declared ground.
        for name in ("gnd", "GND"):
            zeros = noise.v(name)
            self.assertEqual(zeros.tolist(), [0.0, 0.0])
            self.assertFalse(zeros.flags.writeable)
        with self.assertRaises(KeyError):
            noise.v("gnd", inside=("DUT",))
        with self.assertRaises(KeyError):
            noise.v("vdd")
        with self.assertRaises(KeyError):
            noise.i("DD")

        # Custom ground name works on Noise results; an unset ground is refused.
        vss_found = held(session, result, self._bench("vss"))
        self.assertEqual(vss_found.result.analyses[0].ground, "vss")
        (vss_noise,) = results_of(
            [vss_found.result], WorkflowState(), vss_found.plots
        ).sessions[0]
        self.assertEqual(vss_noise.v("vss").tolist(), [0.0, 0.0])
        self.assertEqual(vss_noise.v("VSS").tolist(), [0.0, 0.0])
        with self.assertRaises(KeyError):
            vss_noise.v("gnd")

        no_ground_msg = protocol_pb2.SimulationResult()
        no_ground_msg.CopyFrom(found)
        no_ground_msg.analyses[0].ground = ""
        with self.assertRaisesRegex(ProtocolError, "names no ground"):
            results_of([no_ground_msg], WorkflowState())

    def test_missing_lookup_vector_is_refused(self) -> None:
        fixture = self._bench()
        # Missing i(vdd) which the fixture's voltage source DD requires.
        incomplete = _raw_plot(
            "Operating Point", "real", [("v(vdd)", "voltage")], [1.8], 1
        )
        session = PreparedSession(
            digest="m1",
            seed=0,
            commands=["op"],
            plot_prefixes=["operating point"],
        )
        result = self._session("m1", {"0_0.raw": incomplete})
        with self.assertRaisesRegex(ProtocolError, "has no vector 'i\\(vDD\\)'"):
            held(session, result, fixture)

    def test_decoded_result_case_insensitive_and_probe_boundary(self) -> None:
        analysis = protocol_pb2.AnalysisResult(
            sweep=protocol_pb2.Series(real=[0.0]),
            voltages=[
                protocol_pb2.Named(name="out", values=protocol_pb2.Series(real=[1.25]))
            ],
            currents=[
                protocol_pb2.Named(name="VDD", values=protocol_pb2.Series(real=[-2e-3]))
            ],
            probes=[
                protocol_pb2.ProbedResult(
                    inside=["DUT", "X1"],
                    net="mid",
                    values=protocol_pb2.Series(real=[0.6]),
                ),
                protocol_pb2.ProbedResult(
                    inside=["DUT"],
                    net="R1.b",
                    values=protocol_pb2.Series(real=[0.9]),
                ),
            ],
            ground="vss",
        )
        (result,) = results_of(
            [protocol_pb2.SimulationResult(analyses=[analysis])], WorkflowState()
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


class SimulationPlanTest(unittest.TestCase):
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
            probes=("X1.mid", "X1.X2.tail"),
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
            probes=["X1.mid", "X1.X2.tail"],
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

    def test_simulator_analyses_and_invalid_plans_are_refused(self) -> None:
        with self.assertRaisesRegex(ProtocolError, "where the API's Op"):
            simulation_proto(Simulation((cast(Any, _Named()),)))
        with self.assertRaisesRegex(ProtocolError, "at least one analysis"):
            simulation_proto(Simulation(()))
        with self.assertRaisesRegex(ProtocolError, "outside uint32"):
            simulation_proto(Simulation((Ac(1.0, 1e3, -1),)))


if __name__ == "__main__":
    unittest.main()
