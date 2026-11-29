"""The protocol's messages hold what a type's program needs to lower a
simulation as today's planning does: a condition and a fixture, through
their messages, are the ones given, to their last bit and their blocks'
places, units and scales of the stress."""

from __future__ import annotations

import unittest
from dataclasses import replace

from ledare.circuit import circuit_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.pdk.pdk import Pdk
from ledare.quantity.quantity import Quantity
from ledare.schematic import parts
from ledare.schematic.schematic import Block, Netlist, ground, inp, out
from ledare.sim import session_pb2
from ledare.sim.gradient import Gradient, Place, Places
from ledare.sim.mismatch import Estimated, Unit, Units
from ledare.sim.simulator import (
    Ac,
    Dc,
    Noise,
    Op,
    Tran,
    _places,
    _stress_scales,
    _units,
)
from ledare.spec.bench import Simulation as BenchSimulation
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
from ledare.spec.measurements.measurement_type import Simulation, drive
from ledare.spec.measurements.protocol import (
    ProtocolError,
    condition_of,
    condition_proto,
    fixture_of,
    fixture_proto,
    pack,
    planned,
    simulation_of,
    simulation_proto,
    simulation_result,
    unpack,
)
from ledare.spec.preparation_pb2 import PreparedSession


def _pdk() -> Pdk:
    return pdk_lib.load("gf180mcuD")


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


class ConditionTest(unittest.TestCase):
    def test_a_condition_is_the_one_given(self) -> None:
        pdk = _pdk()
        conditions = _conditions(pdk)
        self.assertEqual(len(conditions), 2 * 4 * 3 + 1 + 4)
        for condition in conditions:
            with self.subTest(condition=condition.describe()):
                message = condition_proto(condition)
                again = protocol_pb2.Condition.FromString(
                    message.SerializeToString(deterministic=True)
                )
                found = condition_of(again, pdk)
                self.assertEqual(found, condition)
                self.assertEqual(repr(found), repr(condition))
                self.assertEqual(found._simulator, condition._simulator)

    def test_a_gradient_states_its_size(self) -> None:
        (base,) = nominal.resolve(_pdk())
        message = condition_proto(
            replace(base, gradient=Gradient("threshold", "nmos", 1.0, 0.0, 10.0))
        )
        message.gradient.ClearField("threshold")
        with self.assertRaisesRegex(ProtocolError, "without its size"):
            condition_of(message, _pdk())
        message.gradient.polarity = "cmos"
        with self.assertRaisesRegex(ProtocolError, "neither nmos nor pmos"):
            condition_of(message, _pdk())


class FixtureTest(unittest.TestCase):
    def test_a_fixture_is_the_testbench_given(self) -> None:
        """Its package, and the places, units, scales of the stress and
        schematics that its blocks carry, each by its module, as the
        netlister and the capture of the operating point find them."""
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
        found = fixture_of(fixture_proto(testbench)).testbench
        self.assertEqual(found.package, testbench.package)
        self.assertEqual(_places(found), _places(testbench))
        self.assertEqual(_units(found), _units(testbench))
        self.assertEqual(_stress_scales(found), _stress_scales(testbench))
        self.assertEqual(set(found.blocks), {"X1", "X2"})
        for block in found.blocks.values():
            assert block.schematic is not None
            self.assertEqual(block.schematic.package, stage.package)

    def test_a_views_schematic_is_its_own(self) -> None:
        """An extracted block's schematic in a fixture is a copy of the
        request's: a call's view that changes it changes neither the request
        nor the deck that another fixture of it lowers, which keeps the net
        that the view took out of its schematic."""
        pair = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        pair.add("R1", parts.resistor(1e3), a="a", b="mid")
        pair.add("R2", parts.resistor(1e3), a="mid", b="y")
        halves = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        halves.add("X1", pair.build("pair", [inp("a"), out("y")]), a="a", y="y")
        schematic = halves.build("halves", [inp("a"), out("y")])
        module = circuit_pb2.Module(
            name="halves_extracted",
            kind=circuit_pb2.Module.TESTBENCH,
            ports=schematic.module.ports,
            external_spice=circuit_pb2.ExternalSpice(
                subckt="halves_extracted",
                spice=(
                    ".subckt halves_extracted a y\n"
                    "R0 a XX1.mid.n0 999\n"
                    "R1 XX1.mid.n0 XX1.mid 1\n"
                    "R2 XX1.mid y 1000\n"
                    ".ends\n"
                ),
            ),
        )
        extracted = Block(
            circuit_pb2.Package(top=module.name, modules=[module]),
            schematic=schematic,
        )
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add("VIN", parts.vsource(1.0), p="in", n="gnd")
        netlist.add("X1", extracted, a="in", y="out")
        testbench = netlist.build("testbench", [ground("gnd")])
        message = fixture_proto(testbench)
        request = message.SerializeToString(deterministic=True)
        (base,) = nominal.resolve(_pdk())
        simulation = Simulation(analyses=(Op(),))
        deck = planned(fixture_of(message), base, simulation).request.deck
        self.assertIn("save v(xX1.XX1.mid)\n", deck)
        # A program's own fixture, made before a call's view, as
        # `Requests.lowered_from` keeps one.
        own = fixture_of(message)
        view = fixture_of(message).testbench.blocks["X1"].schematic
        assert view is not None
        for found in view.package.modules:
            found.netlist.ClearField("nets")
        self.assertEqual(message.SerializeToString(deterministic=True), request)
        self.assertEqual(planned(own, base, simulation).request.deck, deck)
        self.assertEqual(
            planned(fixture_of(message), base, simulation).request.deck, deck
        )

    def test_a_fixture_lowers_as_the_testbench(self) -> None:
        """Under a gradient, which reads its blocks' places, a simulation of
        the fixture is the testbench's, to the byte."""
        pdk = _pdk()
        testbench = _testbench(_placed(_stage(pdk), 2e4))
        (base,) = nominal.resolve(pdk)
        condition = replace(
            base, gradient=Gradient("threshold", "nmos", 1.0, 0.0, 10.0)
        )
        fixture = fixture_of(fixture_proto(testbench))
        found = planned(fixture, condition, Simulation(analyses=(Op(),)))
        today = BenchSimulation(testbench, condition, (Op(),)).lowered()
        self.assertEqual(found.request, today.request)
        self.assertIn("gradient", found.request.deck)
        self.assertEqual(found.session.commands, [Op().command()])
        self.assertEqual(found.session.plot_prefixes, [Op.plot_prefix])

    def test_blocks_of_a_module_carry_the_same(self) -> None:
        stage = _stage(_pdk())
        with self.assertRaisesRegex(ProtocolError, "carry different places"):
            fixture_proto(_testbench(_placed(stage, 1.0), _placed(stage, 2.0)))
        with self.assertRaisesRegex(ProtocolError, "carry different places"):
            fixture_proto(_testbench(_placed(stage, 1.0), stage))

    def test_a_fixture_has_its_testbench(self) -> None:
        with self.assertRaisesRegex(ProtocolError, "without its testbench"):
            fixture_of(protocol_pb2.Fixture())


class PackedTest(unittest.TestCase):
    def test_a_message_of_another_type_is_refused(self) -> None:
        packed = pack(Quantity(value=1.0, unit="V"))
        self.assertEqual(unpack(packed, Quantity), Quantity(value=1.0, unit="V"))
        with self.assertRaisesRegex(
            ProtocolError, "a ledare.Quantity, where a ledare.spec.PreparedSession"
        ):
            unpack(packed, PreparedSession)


class SimulationResultTest(unittest.TestCase):
    def test_it_is_the_seeds_analyses(self) -> None:
        session = PreparedSession(
            digest="abc", seed=3, commands=["op", "ac"], plot_prefixes=["o", "a"]
        )
        result = session_pb2.SessionResult(
            request_digest="abc",
            waveforms=[
                session_pb2.Waveform(name=name, raw=name.encode())
                for name in ("3_1.raw", "4_0.raw", "3_0.raw", "readback_3")
            ],
        )
        found = simulation_result(session, result)
        self.assertEqual(
            [(a.command, a.plot_prefix, a.raw) for a in found.analyses],
            [("op", "o", b"3_0.raw"), ("ac", "a", b"3_1.raw")],
        )
        with self.assertRaisesRegex(ProtocolError, "where abc's is expected"):
            simulation_result(session, session_pb2.SessionResult(request_digest="x"))
        del result.waveforms[0]
        with self.assertRaisesRegex(ProtocolError, "has no output 3_1.raw"):
            simulation_result(session, result)


class SimulationPlanTest(unittest.TestCase):
    def test_simulation_round_trips_every_analysis_probe_and_drive(self) -> None:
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
        decoded = simulation_of(protocol_pb2.Simulation.FromString(encoded))
        self.assertEqual(decoded, original)

    def test_op_with_sources_and_invalid_plans_are_refused(self) -> None:
        with self.assertRaisesRegex(ProtocolError, "operating point with sources"):
            simulation_proto(Simulation((Op(sources={"VIN": 0.5}),)))
        with self.assertRaisesRegex(ProtocolError, "at least one analysis"):
            simulation_proto(Simulation(()))
        with self.assertRaisesRegex(ProtocolError, "outside uint32"):
            simulation_proto(Simulation((Ac(1.0, 1e3, -1),)))
        with self.assertRaisesRegex(ProtocolError, "at least one analysis"):
            simulation_of(protocol_pb2.Simulation())
        with self.assertRaisesRegex(ProtocolError, "an analysis with no kind"):
            simulation_of(protocol_pb2.Simulation(analyses=[protocol_pb2.Analysis()]))
        with self.assertRaisesRegex(ProtocolError, "unspecified or unknown"):
            simulation_of(
                protocol_pb2.Simulation(
                    analyses=[
                        protocol_pb2.Analysis(
                            tran=protocol_pb2.Tran(
                                step=Quantity(value=1e-9, unit="s"),
                                stop=Quantity(value=1e-6, unit="s"),
                            )
                        )
                    ]
                )
            )
        with self.assertRaisesRegex(ProtocolError, "is unset"):
            simulation_of(
                protocol_pb2.Simulation(
                    analyses=[protocol_pb2.Analysis(dc=protocol_pb2.Dc(source="VIN"))]
                )
            )


if __name__ == "__main__":
    unittest.main()
