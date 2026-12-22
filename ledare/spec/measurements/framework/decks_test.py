# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The decks of the PDK's compile program, each simulation compiled alone,
of the simulations whose decks ledare/sim/simulator_test.py held, held to
what ledare/sim/simulator.py wrote of the same simulations, recorded on main
(`fe26b0159`) before step 8 of proposals/done/measurement_api.md deleted it
(testdata/decks/<case>.cir), with each session's read-back and counts of
MOSFETs and fingers: operating points and AC analyses, which a session may
share, of a nominal condition and of a Monte Carlo sample's; transients, DC
sweeps and noise analyses, which share nothing; a gradient's decks; and the
decks of a PDK whose subcircuits take Ledare's estimate of the stress, of a
sample, of extracted fingers placed twice, and of MOSFETs placed in modules
placed twice. Which decks share a session, by their shared lines and seams,
is the compile program's own (ledare/toolbox/ngspice/merge), which its
Rust tests and combined_test.py hold.

And what every deck has, apart from its case: KLU, each library section
from its own file under the kernel's placeholder of the models, no vntol
without a gradient, its sources set after its shared lines, and of a stress
read-back, its outputs."""

from __future__ import annotations

import re
import unittest
from collections.abc import Callable, Sequence
from dataclasses import replace
from pathlib import Path

from python.runfiles import runfiles

from ledare.circuit import cards_testing, circuit_pb2
from ledare.parameters_pb2 import NoParameters
from ledare.pdk import testing as pdk_testing
from ledare.pdk.pdk import Pdk
from ledare.runfiles import own_path
from ledare.schematic import parts
from ledare.schematic.procedural.testing import schematic_script
from ledare.schematic.schematic import GROUND, Block, Netlist, ground, inout
from ledare.sim.gradient import Gradient, Place, Places
from ledare.sim.tolerances import DEFAULT_RELTOL_OPTION, STATIC_RELTOL_OPTION, VNTOL
from ledare.spec.conditions import Condition
from ledare.spec.measurements.framework import measured
from ledare.spec.measurements.framework.protocol import fixture_proto
from ledare.spec.measurements.measurement_type import (
    Ac,
    Analysis,
    Dc,
    Noise,
    Op,
    Simulation,
    Tran,
)
from ledare.spec.measurements.protocol import simulation_proto
from ledare.toolbox.ngspice import request_pb2
from ledare.toolbox.ngspice import simulation as simulation_lib

_GF = pdk_testing.load("gf180mcuD")
_SKY = pdk_testing.load("sky130A")
_GRADIENT = Gradient("threshold", "nmos", 1.0, 0.0, 10.0)


@schematic_script
def inverter(p: NoParameters, pdk: Pdk) -> str:
    del p
    core = pdk.device_class("core")
    pw = 4 * core.min_width_nm
    nw = 2 * core.min_width_nm
    length = core.min_length_nm
    return f"""
        ports([inp("a"), out("y"), supply("vdd"), ground("vss")])
        pmos("MP", "core", d = net("y"), g = net("a"), s = net("vdd"), b = net("vdd"), w = {pw}, l = {length})
        nmos("MN", "core", d = net("y"), g = net("a"), s = net("vss"), b = net("vss"), w = {nw}, l = {length})
    """


def _rc() -> Block:
    """VIN into R1 into C1, to ground: a low-pass of ideal parts."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("C1", parts.capacitor(1e-6), a="out", b=GROUND)
    netlist.add("R1", parts.resistor(1e3), a="in", b="out")
    netlist.add(
        "VIN",
        parts.vsource(
            1.0,
            ac=1.0,
            transient=parts.pulse(0, 1, rise_s=1e-9, width_s=1, period_s=2),
        ),
        p="in",
        n=GROUND,
    )
    return netlist.build("testbench", [ground(GROUND)])


def _sources(drive: float = 1.0, bias: float = 1e-3) -> Block:
    """A voltage source and a current source, each into its load, whose
    names have no prefix."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add(
        "drive",
        parts.vsource(drive, ac=2.0, ac_phase_degrees=90),
        p="voltage",
        n=GROUND,
    )
    netlist.add("voltage_load", parts.resistor(1e3), a="voltage", b=GROUND)
    netlist.add("bias", parts.isource(bias, ac=1e-3), p=GROUND, n="current")
    netlist.add("current_load", parts.resistor(2e3), a="current", b=GROUND)
    return netlist.build("sources", [ground(GROUND)])


def _inverters() -> Block:
    """sky130A's inverter, its fingers placed at x = 100 um, from a supply."""
    stage = inverter(NoParameters(), _SKY)
    found = (Place("MN", "nmos", 1e5, 0), Place("MP", "pmos", 1e5, 0))
    placed = replace(stage, places=Places(lambda: found))
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("VDD", parts.vsource(1.8), p="vdd", n="gnd")
    netlist.add("X1", placed, a="vdd", y="y1", vdd="vdd", vss="gnd")
    return netlist.build("inverters", [ground("gnd")])


def _pair(pdk: Pdk) -> Block:
    """Two of `pdk`'s core NMOS, M_drain and M_reference."""
    device = pdk.device_class("core").nmos(w=1000, l=500)
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("control", parts.vsource(1.0), p="gate", n=GROUND)
    for name in ("drain", "reference"):
        netlist.add(name, parts.vsource(1.65), p=name, n=GROUND)
        netlist.add("M_" + name, device, d=name, g="gate", s=GROUND, b=GROUND)
    return netlist.build("pair", [ground(GROUND)])


def _finger(pdk: Pdk) -> Block:
    """A module of cards of a finger of `pdk`'s core NMOS, at the
    estimate's scale of its stress."""
    cell = pdk.device_class("core").descriptor.nmos.cell
    module = circuit_pb2.Module(
        name="finger",
        kind=circuit_pb2.Module.MANUFACTURABLE,
        ports=[
            circuit_pb2.Port(name=port, direction=circuit_pb2.Port.INOUT)
            for port in "dgsb"
        ],
        cards=cards_testing.cards(
            ".subckt finger d g s b\n"
            f"X0 d g s b {cell} w=1e-06 l=5e-07 sa=9.4e-07 sb=3e-06\n"
            ".ends finger\n"
        ),
    )
    return Block(circuit_pb2.Package(top="finger", modules=[module]), stress_scale=1.0)


def _fingers(pdk: Pdk) -> Block:
    """The finger placed twice, as an extracted block is."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("VD", parts.vsource(1.0), p="d", n=GROUND)
    netlist.add("VG", parts.vsource(0.8), p="g", n=GROUND)
    for name in ("A", "B"):
        netlist.add(name, _finger(pdk), d="d", g="g", s=GROUND, b=GROUND)
    return netlist.build("fingers", [ground(GROUND)])


def _pairs(pdk: Pdk) -> Block:
    """A module of the finger placed twice and a schematic MOSFET of two
    fingers, placed twice, beside a MOSFET of the testbench's own."""
    device = pdk.device_class("core").nmos(w=1000, l=500, fingers=2)
    inner = Netlist()
    for name in ("A", "B"):
        inner.add(name, _finger(pdk), d="d", g="g", s="s", b="b")
    inner.add("M1", device, d="d", g="g", s="s", b="b")
    pair = inner.build("pair", [inout(n) for n in "dgsb"])
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("VD", parts.vsource(1.0), p="d", n=GROUND)
    netlist.add("VG", parts.vsource(0.8), p="g", n=GROUND)
    for name in ("P1", "P2"):
        netlist.add(name, pair, d="d", g="g", s=GROUND, b=GROUND)
    netlist.add("M0", device, d="d", g="g", s=GROUND, b=GROUND)
    return netlist.build("pairs", [ground(GROUND)])


_SAMPLE = Condition(_GF, sample=2, mismatch=True)
_GRADIENTS = Condition(_SKY, gradient=_GRADIENT)

# Each case: its testbench, its analyses, its condition and its session's
# seeds; and what simulator.py's session had of it: its read-back, its
# MOSFETs and fingers, its shared lines' length and its seams, the last two
# the merge's, which the compile program keeps to itself.
_CASES: dict[
    str,
    tuple[
        Callable[[], Block],
        tuple[Analysis, ...],
        Condition,
        tuple[int, ...],
        tuple[str, int, int, int, list[int]],
    ],
] = {
    "sources_op": (_sources, (Op(),), Condition(_GF), (), ("show", 0, 0, 786, [])),
    "sources_op_ac": (
        _sources,
        (Op(), Ac(1, 10)),
        Condition(_GF),
        (),
        ("show", 0, 0, 786, []),
    ),
    "sources_op_ac_sample": (
        _sources,
        (Op(), Ac(1, 10)),
        _SAMPLE,
        (1, 2),
        ("show", 0, 0, 878, [1703, 2010, 2835]),
    ),
    "sources_op_tran": (
        lambda: _sources(1.25),
        (Op(), Tran(1e-4, 1e-3)),
        Condition(_GF),
        (),
        ("show", 0, 0, 0, []),
    ),
    "sources_dc": (
        lambda: _sources(1.25),
        (Dc("drive", 0, 1, 0.5),),
        Condition(_GF),
        (),
        ("show", 0, 0, 0, []),
    ),
    "sources_noise_sample": (
        lambda: _sources(1.25),
        (Noise("voltage", "drive", 1.0, 1e6),),
        Condition(_GF, sample=1, mismatch=True),
        (1, 2),
        ("show", 0, 0, 0, []),
    ),
    "rc_noise": (
        _rc,
        (Noise("out", "VIN", 1.0, 1e6, 10),),
        Condition(_GF),
        (),
        ("show", 0, 0, 0, []),
    ),
    "inverters_gradient": (
        _inverters,
        (Op(), Ac(1e3, 1e6), Dc("VDD", 0, 1.8, 0.1), Tran(1e-9, 1e-8)),
        _GRADIENTS,
        (),
        ("", 2, 0, 0, []),
    ),
    "inverters_gradient_op": (_inverters, (Op(),), _GRADIENTS, (), ("", 2, 0, 707, [])),
    # A gradient's AC analysis alone, and its transient alone: neither sets
    # vntol, which only its `Op` and `Dc` tighten.
    "inverters_gradient_ac": (
        _inverters,
        (Ac(1e3, 1e6),),
        _GRADIENTS,
        (),
        ("", 2, 0, 707, []),
    ),
    "inverters_gradient_tran": (
        _inverters,
        (Tran(1e-9, 1e-8),),
        _GRADIENTS,
        (),
        ("", 2, 0, 0, []),
    ),
    "pair_gf": (
        lambda: _pair(_GF),
        (Op(),),
        Condition(_GF),
        (),
        ("show", 2, 0, 957, []),
    ),
    "pair_gf_sample": (
        lambda: _pair(_GF),
        (Op(),),
        Condition(_GF, sample=1, mismatch=True),
        (1, 2),
        ("show", 2, 0, 1430, [2200, 2694, 3464]),
    ),
    "pair_sky": (
        lambda: _pair(_SKY),
        (Op(),),
        Condition(_SKY),
        (),
        ("", 2, 0, 627, []),
    ),
    "fingers_gf": (
        lambda: _fingers(_GF),
        (Op(),),
        Condition(_GF),
        (),
        ("show", 2, 2, 815, []),
    ),
    "pairs_gf": (
        lambda: _pairs(_GF),
        (Op(),),
        Condition(_GF),
        (),
        ("show", 7, 4, 1100, []),
    ),
}


def _compiled(
    bench: Block,
    analyses: Sequence[Analysis],
    condition: Condition,
    session_seeds: Sequence[int] = (),
) -> measured.Alone:
    (planned,) = measured.compiled(
        fixture_proto(bench),
        [simulation_proto(Simulation(tuple(analyses)))],
        condition,
        session_seeds=session_seeds,
    )
    return measured.alone(planned, condition.pdk)


def _golden(case: str) -> str:
    files = runfiles.Create()
    assert files is not None
    path = files.Rlocation(
        own_path(f"ledare/spec/measurements/framework/testdata/decks/{case}.cir")
    )
    assert path is not None, case
    # The SPDX notice belongs to the checked-in fixture.
    return (
        Path(path)
        .read_text()
        .removeprefix(
            "* SPDX-FileCopyrightText: Lumiary AB\n"
            "* SPDX-License-Identifier: GPL-3.0-only\n\n"
        )
    )


class DecksTest(unittest.TestCase):
    def test_each_deck_is_simulator_pys(self) -> None:
        for case, (bench, analyses, condition, seeds, session) in _CASES.items():
            with self.subTest(case=case):
                planned = _compiled(bench(), analyses, condition, seeds)
                self.assertEqual(planned.request.deck, _golden(case))
                read_back, mosfets, fingers, _, _ = session
                found = planned.request
                self.assertEqual(
                    "show" if found.HasField("read_back") else "", read_back
                )
                # A deck that reads back holds its MOSFETs' and fingers'
                # counts to what ngspice reads back.
                if read_back:
                    self.assertEqual(
                        (found.read_back.mosfets, found.read_back.fingers),
                        (mosfets, fingers),
                    )

    def test_what_every_deck_has(self) -> None:
        """KLU, which ngspice uses where it is built with it (it ignores an
        option that it doesn't know); each library section from its own
        file, under the kernel's placeholder of the copy of the models, so
        that compiling reads no copy, a sample's that deals mismatch too;
        and no vntol, which ngspice's default, 1 uV, gives where no deck
        without a gradient and no PDK's `spiceinit` sets it: a gradient's
        deck sets it around its `Op` and `Dc` alone, and its AC analysis or
        transient alone sets none (decks of simulator.py's, on main)."""
        for case, (bench, analyses, condition, seeds, _) in _CASES.items():
            with self.subTest(case=case):
                deck = _compiled(bench(), analyses, condition, seeds).request.deck
                self.assertEqual(
                    deck.splitlines()[1],
                    ".options klu klu_refine=apply klu_refine_kcl=on",
                )
                self.assertNotRegex(deck, r"(?im)^\.lib\b")
                includes = [
                    line for line in deck.splitlines() if line.startswith(".include")
                ]
                self.assertTrue(includes)
                for line in includes:
                    self.assertTrue(
                        line.startswith(
                            f'.include "@LEDARE_MODELS@/{condition.pdk.name}/'
                        ),
                        line,
                    )
                static = any(isinstance(a, (Op, Dc)) for a in analyses)
                self.assertEqual(
                    "vntol" in deck.lower(), condition.gradient is not None and static
                )
                control = (
                    deck.split(".control\n", 1)[1].split("\n.endc", 1)[0].splitlines()
                )
                self.assertEqual(control[0], "set filetype=binary")
                self.assertEqual(control[1], "optran 1 1 1 0 0 0")
                first_analysis = next(
                    i
                    for i, line in enumerate(control)
                    if line == "op"
                    or line.startswith(("op ", "dc ", "ac ", "tran ", "noise "))
                )
                self.assertLess(1, first_analysis)
        self.assertIn(
            '.include "@LEDARE_MODELS@/gf180mcuD/libs.tech/ngspice/'
            'sm141064.ngspice.typical.section"\n',
            _golden("sources_op"),
        )
        for pdk in (_GF, _SKY):
            with self.subTest(pdk=pdk.name):
                spiceinit = simulation_lib.simulation_of(pdk).spiceinit
                self.assertNotIn("vntol", " ".join(spiceinit).lower())

    def test_the_tolerances_that_the_checks_read_are_the_decks(self) -> None:
        """tolerances.py's options, which the checks that hold a simulated
        value to a figure read, are those that the decks select: an `Op`'s
        and the AC analyses' reltol, and the vntol that a gradient's deck
        restores after its static analyses, ngspice's default."""
        sources = _golden("sources_op_ac")
        self.assertIn(f"\n{STATIC_RELTOL_OPTION}\nop\n", sources)
        self.assertIn(f"\n{DEFAULT_RELTOL_OPTION}\nac ", sources)
        vntols = [
            float(line.removeprefix("option vntol="))
            for line in _golden("inverters_gradient").splitlines()
            if line.startswith("option vntol=")
        ]
        # Each tightened, then restored.
        self.assertEqual(vntols[1::2], [VNTOL] * (len(vntols) // 2))
        self.assertGreater(len(vntols), 0)

    def test_a_stress_read_backs_outputs(self) -> None:
        """On a PDK whose subcircuits take the scale of Ledare's estimate of
        each finger's stress, a deck reads back ngspice's instances by
        `show`, after each seed's analyses and its capture; a sample that
        deals mismatch, then its circuit with every dealt value negated.
        On sky130A, whose models take BSIM4's own stress, it reads none."""
        shared = _compiled(_pair(_GF), (Op(),), Condition(_GF))
        own = shared.request.deck
        self.assertLess(
            own.index("write @LEDARE_OUTPUT@/0_0.raw all\n"),
            own.index("op >& ledare_capture.log\n"),
        )
        self.assertLess(
            own.index("unset ledare_status ledare_point ledare_listed\n"),
            own.index(
                "destroy all\nset show_exact\nshow m : w l sa sb nf delvto mulu0 > "
                "@LEDARE_OUTPUT@/stress_0.show\n"
            ),
        )
        kind = request_pb2.Output
        self.assertEqual(
            [(o.name, o.kind) for o in shared.request.outputs],
            [
                ("0_0.raw", kind.PLOT),
                ("0_op.raw", kind.PLOT),
                ("0_devices.show", kind.LISTING),
                ("stress_0.show", kind.READ_BACK),
            ],
        )
        sample = _compiled(
            _pair(_GF), (Op(),), Condition(_GF, sample=1, mismatch=True), (1, 2)
        )
        deck = sample.request.deck
        self.assertIn(".param ledare_sign=1\n.param ledare_mm_0=0\n", deck)
        self.assertIn("mm_mis_k={ledare_sign*ledare_mm_0}", deck)
        for seed in (1, 2):
            self.assertIn(
                f"setseed {seed}\nalterparam ledare_sign=1\nalterparam ledare_mm_0=",
                deck,
            )
            self.assertIn(
                f"> @LEDARE_OUTPUT@/stress_{seed}.show\nalterparam ledare_sign=-1\n"
                "mc_source\ndestroy all\nset show_exact\nshow m : ",
                deck,
            )
            self.assertIn(f"> @LEDARE_OUTPUT@/stress_{seed}n.show\n", deck)
        self.assertEqual(
            [o.name for o in sample.request.outputs],
            [
                "1_0.raw",
                "2_0.raw",
                "1_op.raw",
                "1_devices.show",
                "2_op.raw",
                "2_devices.show",
                "stress_1.show",
                "stress_1n.show",
                "stress_2.show",
                "stress_2n.show",
            ],
        )
        self.assertNotIn(
            "stress_", _compiled(_pair(_SKY), (Op(),), Condition(_SKY)).request.deck
        )
        self.assertIsNone(re.search(r"ledare_sign", shared.request.deck))


if __name__ == "__main__":
    unittest.main()
