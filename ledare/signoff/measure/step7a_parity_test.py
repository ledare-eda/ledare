# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Step 7a's temporary parity scaffold (proposals/measurement_api.md, step 7,
7a), which 7h removes: what 7a adds in Rust for sign-off's measuring, through
the testonly extension `_step7a_parity` and ledare/pdk/estimates.py, held to
the Python that it replaces or is to replace, on both PDKs:

- a passive unit's resting words of the crate `estimates`, which the
  symmetry calibration's planner gives through estimates.py's `resting`, to
  the old Python's, operating_point.py's `resting`, kept as the oracle
  (step7a_oracle.py), of every cell that a PDK names, as a block takes each
  of its estimates;
- the deck compiler's requests with `device_currents` to channels.py's
  `ChannelSimulation`'s, of the metered copy of an inverter's transient
  (`operating_point.metered`), and to `channel_deck` of the plain request,
  and its refusal of a simulation that shares a session to the Python's;
- marks.rs's `naming_error` and `naming_problem` to extracted_marks.py's
  and read.py's, on a corpus of netlists' marks and line ends;
- the symmetry crate's `plan_calibrations` to the requests that
  calibration.py's `plan` collects through symmetry_program.py's
  `planned`, in their order, both to the requests that the fixture's
  groups ask for, written out from the fixture, and each passive unit's
  `resting` to the oracle's, of groups of MOSFETs at an operating point and
  of capacitors without one.

Its sets are derived apart from what it compares: the cells that rest on
a mismatch of Ledare's choosing from the estimates and the descriptor, and
the requests from the fixtures' groups. //framework_tests/private's
step7a_calibration_parity_test holds `plan_calibrations` to every real
block's calibration as the build planned it."""

import random
import unittest
from collections.abc import Sequence
from unittest import mock

from ledare import units
from ledare.circuit import circuit_pb2
from ledare.layout import extracted_marks
from ledare.parameters_pb2 import NoParameters, NoRequirements
from ledare.pdk import estimate_part_pb2, estimates, mismatch_estimates
from ledare.pdk import pdk as pdk_lib
from ledare.quantity.quantity import Quantity
from ledare.schematic import parts
from ledare.schematic.intents import moderate_match, precise_match
from ledare.schematic.schematic import GROUND, Block, Netlist, ground, inp, out
from ledare.signoff import channels
from ledare.signoff.measure import _step7a_parity, step7a_oracle
from ledare.signoff.symmetry import (
    calibration,
    calibration_pb2,
    mirror,
    operating_point,
    read,
    symmetry_program,
)
from ledare.sim import session_pb2
from ledare.sim.compile import compile_pb2
from ledare.sim.simulator import Analysis, Op, Tran
from ledare.spec import spec as spec_lib
from ledare.spec.conditions import Condition, nominal
from ledare.spec.measurements.framework.protocol import condition_proto, fixture_proto
from ledare.spec.spec import Spec

PDKS = ("gf180mcuD", "sky130A")


def _nominal(pdk: pdk_lib.Pdk) -> Condition:
    return next(iter(nominal.resolve(pdk)))


class RestingTest(unittest.TestCase):
    def test_every_cell_as_a_block_takes_each_estimate(self) -> None:
        required: set[tuple[str, str]] = set()
        found: set[tuple[str, str]] = set()
        compared = 0
        for name in PDKS:
            pdk = pdk_lib.load(name)
            descriptor = pdk.descriptor
            estimated = mismatch_estimates.load(pdk)
            cells = (
                {c.cell for c in descriptor.resistor_classes}
                | {c.cell for c in descriptor.capacitor_classes}
                | {c.cell for c in descriptor.simulation.mismatch_cells}
                | {e.mismatch.cell for e in estimated}
                | {"nfet_unknown", ""}
            )
            cells |= {cell.upper() for cell in cells}
            required |= {(name, e.mismatch.cell) for e in estimated}
            required |= {
                (name, c.cell)
                for c in descriptor.simulation.mismatch_cells
                if c.HasField("added")
            }
            choices: list[tuple[frozenset[str], dict[str, float]]] = [(frozenset(), {})]
            for estimate in estimated:
                choices += [
                    (frozenset([estimate.name]), {}),
                    (frozenset(), {estimate.name: 2.5}),
                ]
            for cell in sorted(cells):
                for declined, overrides in choices:
                    words = step7a_oracle.resting(
                        pdk, cell, estimated, declined, overrides
                    )
                    with self.subTest(pdk=name, cell=cell, declined=declined):
                        self.assertEqual(
                            estimates.resting(
                                pdk, cell, estimated, declined, overrides
                            ),
                            words,
                        )
                    compared += 1
                    if words:
                        found.add((name, cell))
        print(f"resting: {compared} compared")
        self.assertTrue(any(pdk == "gf180mcuD" for pdk, _ in required))
        self.assertLessEqual(required, found)


def _inverter(pdk: pdk_lib.Pdk) -> Block:
    core = pdk.device_class("core")
    netlist = Netlist()
    netlist.add(
        "MN", core.nmos(w=units.um(2), l=units.um(1)), d="y", g="a", s="vss", b="vss"
    )
    netlist.add(
        "MP", core.pmos(w=units.um(4), l=units.um(1)), d="y", g="a", s="vdd", b="vdd"
    )
    return netlist.build("inv", [inp("a"), out("y"), inp("vdd"), ground("vss")])


def _metered_transient(pdk: pdk_lib.Pdk, condition: Condition) -> Block:
    """The metered copy of the inverter's cycling testbench, as the
    channels' simulation measures it."""
    dut = _inverter(pdk)
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("DUT", dut, a="a", y="y", vdd="vdd", vss=GROUND)
    netlist.add("VDD", parts.vsource(condition.vdd), p="vdd", n=GROUND)
    period = 1e-9
    netlist.add(
        "VA",
        parts.vsource(
            0,
            transient=parts.pulse(
                0,
                condition.vdd,
                delay_s=period / 4,
                rise_s=20e-12,
                fall_s=20e-12,
                width_s=period / 2 - 20e-12,
                period_s=period,
            ),
        ),
        p="a",
        n=GROUND,
    )
    netlist.add("CL", parts.capacitor(10e-15), a="y", b=GROUND)
    bench = netlist.build("testbench", [ground(GROUND)])
    return operating_point.metered(bench, dut)


def _analysis(analysis: Analysis) -> compile_pb2.Analysis:
    if isinstance(analysis, Op):
        return compile_pb2.Analysis(op=compile_pb2.Op())
    assert isinstance(analysis, Tran)
    found = compile_pb2.Tran(
        step=Quantity(value=analysis.step_s, unit="s"),
        stop=Quantity(value=analysis.stop_s, unit="s"),
        method=compile_pb2.Tran.TRAPEZOIDAL
        if analysis.method == "trapezoidal"
        else compile_pb2.Tran.GEAR,
    )
    if analysis.max_step_s is not None:
        found.max_step.CopyFrom(Quantity(value=analysis.max_step_s, unit="s"))
    return compile_pb2.Analysis(tran=found)


def _compiled(
    pdk: pdk_lib.Pdk,
    bench: Block,
    condition: Condition,
    analyses: Sequence[Analysis],
    device_currents: bool,
) -> session_pb2.SessionRequest:
    return session_pb2.SessionRequest.FromString(
        _step7a_parity.compiled_request(
            pdk.descriptor.SerializeToString(),
            fixture_proto(bench).SerializeToString(),
            condition_proto(condition).SerializeToString(),
            compile_pb2.Simulation(
                analyses=[_analysis(a) for a in analyses],
                device_currents=device_currents,
            ).SerializeToString(),
        )
    )


class ChannelsTest(unittest.TestCase):
    def test_a_channels_request_is_the_pythons(self) -> None:
        for name in PDKS:
            pdk = pdk_lib.load(name)
            condition = _nominal(pdk)
            bench = _metered_transient(pdk, condition)
            tran = Tran(1e-12, 2e-9, max_step_s=5e-12)
            python = channels.ChannelSimulation(bench, condition, (tran,)).lowered()
            saving = _compiled(pdk, bench, condition, [tran], True)
            plain = _compiled(pdk, bench, condition, [tran], False)
            with self.subTest(pdk=name):
                self.assertEqual(saving, python.request)
                self.assertEqual(saving.deck, channels.channel_deck(plain.deck))
                self.assertEqual(saving.deck.count(".options savecurrents_bsim4"), 1)

    def test_a_channels_simulation_shares_no_session(self) -> None:
        pdk = pdk_lib.load("gf180mcuD")
        condition = _nominal(pdk)
        bench = _metered_transient(pdk, condition)
        with self.assertRaises(channels.ChannelsError) as python:
            channels.ChannelSimulation(bench, condition, (Op(),)).lowered()
        with self.assertRaises(ValueError) as rust:
            _compiled(pdk, bench, condition, [Op()], True)
        self.assertEqual(str(rust.exception), str(python.exception))


MARK = "* ledare: not named as the schematic: "
HEAD = "* ledare: extracted from the GDS with sha256 " + "0" * 64


class NamingTest(unittest.TestCase):
    def test_the_naming_problem_is_the_pythons(self) -> None:
        corpus = [
            "",
            HEAD,
            HEAD + "\n.subckt cell a b\n.ends\n",
            HEAD + f"\n{MARK}net a is missing\n* ledare: device X4 at 0 5\n"
            f"{MARK}net b is missing\n.subckt cell a b\n",
            f"{MARK}on the first line\n{MARK}after it\n",
            f"{HEAD}\r\n{MARK}crlf\r\n{MARK}\n",
            f"{HEAD}\n  {MARK}indented\n",
            f"{HEAD}\n{MARK}no end",
        ]
        ends = [
            "\n",
            "\r",
            "\r\n",
            "\x0b",
            "\x0c",
            "\x1c",
            "\x1d",
            "\x1e",
            "\x85",
            "\u2028",
            "\u2029",
        ]
        lines = [HEAD, f"{MARK}x", f"{MARK}", "X1 a b c", "", f" {MARK}y"]
        rng = random.Random(7)
        for _ in range(2000):
            corpus.append(
                "".join(
                    rng.choice(lines) + rng.choice(ends)
                    for _ in range(rng.randint(0, 6))
                )
            )
        named = 0
        for spice in corpus:
            error = extracted_marks.naming_error(spice)
            with self.subTest(spice=spice):
                self.assertEqual(_step7a_parity.naming_error(spice), error)
                self.assertEqual(
                    _step7a_parity.naming_problem(spice), read.naming_problem(spice)
                )
            named += error is not None
        print(f"naming: {len(corpus)} compared, {named} with a problem")
        self.assertGreater(named, 100)


class _BiasedSpec(
    Spec[NoParameters, NoRequirements],
    no_activity="a fixture of the parity: biased at DC",
):
    @spec_lib.operating_point(typical=True)
    def biased(self, condition: Condition) -> Block:
        return self.dut  # Its currents are given.


class _UnbiasedSpec(
    Spec[NoParameters, NoRequirements],
    no_operating_point="a fixture of the parity: its block is never biased",
    no_activity="a fixture of the parity: nothing drives its block",
):
    pass


Terminals = dict[str, dict[str, float]]


def _bank(pdk: pdk_lib.Pdk) -> tuple[Block, str, Terminals, Terminals]:
    """Six MOSFETs in three matched groups, the first and the last at the
    same current per finger, and a group of capacitors, of one unit and of
    two, with each terminal's current and the capacitors' ends' voltages
    at an operating point."""
    netlist = Netlist()
    part = pdk.device_class("core").nmos(w=units.um(2), l=units.um(1))
    lines = []
    currents: Terminals = {}
    voltages: Terminals = {}
    for index, amperes in enumerate([5e-6, 5e-6, 2e-6, 2e-6, 5e-6, 5e-6]):
        name = f"M{index}"
        netlist.add(name, part, d=f"o{index}", g="g", s="vss", b="vss")
        lines.append(f"X{index} o{index} g vss.s{index} vss {part.cell}")
        lines.append(f"R{index} vss vss.s{index} {index + 1}")
        currents[name] = {"d": amperes, "s": -amperes, "g": 0.0, "b": 0.0}
    for members in (("M0", "M1"), ("M2", "M3"), ("M4", "M5")):
        netlist.add_intents(*moderate_match(members))
    mim = pdk.capacitor_class("mim")
    for name, count in (("C1", 1), ("C2", 2)):
        part = mim.capacitor(w=units.um(5), l=units.um(5), multiplier=count)
        netlist.add(name, part, a="g", b=f"b{count}")
        lines += [f"X{name}{k} g b{count} {part.cell}" for k in range(count)]
        voltages[name] = {"a": 1.0, "b": 0.25 * count}
    netlist.add_intents(*precise_match(("C1", "C2")))
    dut = netlist.build(
        "bank",
        [
            inp("g"),
            ground("vss"),
            inp("b1"),
            inp("b2"),
            *(out(f"o{i}") for i in range(6)),
        ],
    )
    spice = "\n".join(
        [".subckt bank g vss b1 b2 " + " ".join(f"o{i}" for i in range(6)), *lines]
        + [".ends", ""]
    )
    return dut, spice, currents, voltages


def _planned(
    pdk: pdk_lib.Pdk,
    dut: Block,
    spice: str,
    spec: Spec[NoParameters, NoRequirements],
    state: tuple[Terminals, Terminals],
    estimated: Sequence[estimate_part_pb2.EstimatePart],
) -> calibration_pb2.CalibrationPlan:
    with mock.patch.object(operating_point, "device_state", return_value=state):
        return calibration.plan(pdk, dut.package, spice, spec, 19, estimated=estimated)


def _rust_requests(
    pdk: pdk_lib.Pdk,
    dut: Block,
    spice: str,
    spec: Spec[NoParameters, NoRequirements],
    state: tuple[Terminals, Terminals] | None,
) -> list[tuple[str, bytes, float]]:
    """The requests that the crate collects in one pass, of the readings
    that symmetry_program.py's `planned` gives the program."""
    operating = (
        None
        if state is None
        else mirror.OperatingPoint(state[0], lambda unit, amperes: 1.0, state[1])
    )
    readings = symmetry_program._readings(
        pdk, spice, dut.package, operating, type(spec), refuse=False
    )
    cells = {
        c.extracted_cell: c.cell
        for c in pdk.descriptor.capacitor_classes
        if c.extracted_cell
    }
    return [
        (kind, bytes(found), amperes)
        for kind, found, amperes in _step7a_parity.plan_calibrations(
            dut.package.SerializeToString(), readings, cells
        )
    ]


def _python_requests(
    planned: calibration_pb2.CalibrationPlan,
) -> list[tuple[str, bytes, float]]:
    return [
        ("unit", c.passive.SerializeToString(deterministic=True), 0.0)
        if c.HasField("passive")
        else ("sigma", c.unit.SerializeToString(deterministic=True), c.amperes)
        for c in planned.calibrations
    ]


def _device(dut: Block, name: str) -> circuit_pb2.Device:
    (module,) = (m for m in dut.package.modules if m.name == dut.package.top)
    (found,) = (d for d in module.netlist.devices if d.name == name)
    return found


def _expected(dut: Block, biased: bool) -> list[tuple[str, bytes, float]]:
    """The requests that the bank's groups ask for, written out from the
    fixture apart from either path: at the operating point, each MOSFET
    group's unit, a finger of M0's size, at its members' drain current
    per finger, (5 uA + 5 uA) / 2 of M0 and M1 and (2 uA + 2 uA) / 2 of M2
    and M3, M4 and M5's 5 uA asked again; then the capacitors' unit, C1's
    of multiplier 1, unconnected and named "unit", which their drops and
    their coupling ask for."""
    mosfet = _device(dut, "M0").mosfet
    unit = circuit_pb2.Mosfet(
        cell=mosfet.cell,
        device_class=mosfet.device_class,
        polarity=mosfet.polarity,
        finger_width_nm=mosfet.finger_width_nm,
        length_nm=mosfet.length_nm,
        fingers=1,
        multiplier=1,
    ).SerializeToString(deterministic=True)
    capacitor = circuit_pb2.Device()
    capacitor.CopyFrom(_device(dut, "C1"))
    capacitor.name = "unit"
    capacitor.pdk_capacitor.multiplier = 1
    capacitor.pdk_capacitor.a = ""
    capacitor.pdk_capacitor.b = ""
    passive = ("unit", capacitor.SerializeToString(deterministic=True), 0.0)
    if not biased:
        return [passive]
    return [("sigma", unit, 5e-6), ("sigma", unit, 2e-6), passive]


class PlanCalibrationsTest(unittest.TestCase):
    def test_one_pass_collects_the_planners_requests(self) -> None:
        for name in PDKS:
            pdk = pdk_lib.load(name)
            estimated = mismatch_estimates.load(pdk)
            dut, spice, currents, voltages = _bank(pdk)
            state = (currents, voltages)
            for spec, given in (
                (_BiasedSpec(dut, pdk, NoParameters()), state),
                (_UnbiasedSpec(dut, pdk, NoParameters()), None),
            ):
                planned = _planned(pdk, dut, spice, spec, state, estimated)
                python = _python_requests(planned)
                with self.subTest(pdk=name, spec=type(spec).__name__):
                    self.assertEqual(python, _expected(dut, given is not None))
                    self.assertEqual(
                        _rust_requests(pdk, dut, spice, spec, given), python
                    )
                for request in planned.calibrations:
                    if not request.HasField("passive"):
                        continue
                    cell = request.passive.pdk_capacitor.cell
                    with self.subTest(pdk=name, cell=cell):
                        self.assertEqual(
                            request.resting,
                            step7a_oracle.resting(pdk, cell, estimated),
                        )


if __name__ == "__main__":
    unittest.main()
