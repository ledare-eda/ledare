# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The deck compiler's decks in ngspice, through the kernel: what
ledare/sim/simulator_test.py held of simulator.py's decks there until step
8 of proposals/done/measurement_api.md deleted it, of the same circuits.

- Ideal circuits' answers: an operating point, an AC cutoff, a transient's
  time constant, nodes named "error", several analyses in one session, and
  an analysis that fails, alone or between others.
- A simulation's drives, of its DC, AC and waveform, and the fixture's
  sources where none drives them; of each seed of a Monte Carlo session.
- KLU as the solver, its DC refinement in scope, of a deck with a switch
  too, which leaves a floating chain beside it exact, SPARSE for a noise
  analysis and KLU after it, SPARSE
  for a transient that names it, and for the operating point kept after
  it, and KLU after them, an AC
  analysis after a noise analysis the same to the bit as alone, an ideal
  resistor's thermal noise whatever `sqrnoise` a PDK sets, a narrow noise
  span, a sample's noise, and an extraction's wiring's noise.
- The integration methods, each a transient's alone, across analyses and
  seeds.
- A transient read from a later time: its stored points the whole
  transient's from there, to the bit, of a stated greatest step and of
  ngspice's default, which the deck compiler states.
- A gradient's tolerances, and that a gradient's operating point leaves
  the vntol of the requests that a session merges after it.
- PDK circuits: an inverter's transfer on both PDKs, a net inside an
  instance, an extracted diode as the schematic's, a sample's drives on one
  physical sample, a sample's plots holding only what it saves, and the
  read-back of the stress: passed, failed where the estimate differs, and
  failed where a finger's sa doesn't reach ngspice."""

from __future__ import annotations

import hashlib
import math
import platform
import re
import subprocess
import tempfile
import unittest
from collections.abc import Sequence
from dataclasses import replace
from pathlib import Path

import numpy as np

from ledare.circuit import cards_testing, circuit_pb2
from ledare.parameters_pb2 import NoParameters
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.pdk.pdk import Pdk
from ledare.quantity.quantity import Quantity
from ledare.schematic import parts
from ledare.schematic.procedural.testing import schematic_script
from ledare.schematic.schematic import GROUND, Block, Netlist, ground, inout, inp, out
from ledare.sim import kernel, raw_testing, session_pb2, session_testing
from ledare.sim.compile import compile_pb2
from ledare.sim.gradient import Gradient, Place, Places
from ledare.spec.conditions import Condition
from ledare.spec.measurements import protocol_pb2
from ledare.spec.measurements.framework import measured, sessions
from ledare.spec.measurements.framework.protocol import fixture_proto
from ledare.spec.measurements.measurement_type import (
    Ac,
    Analysis,
    Dc,
    Drive,
    Noise,
    Op,
    Result,
    Simulation,
    Tran,
    drive,
)
from ledare.spec.measurements.protocol import ProtocolError, simulation_proto
from ledare.toolbox.ngspice import request_pb2, simulation_pb2
from ledare.toolbox.ngspice import simulation as simulation_lib

_GF = pdk_testing.load("gf180mcuD")
_SKY = pdk_testing.load("sky130A")
_NOMINAL = Condition(_GF)
_R = 1e3
_C = 1e-6
_TAU = _R * _C
# Each output that simulator.py's request of `IdealCircuitTest`'s AC cutoff
# gave on main (`0a6b525d8`), by its sha256: the deck compiler's request is
# that request to the byte, so its outputs are these exactly, as ngspice gives
# the same bytes of the same deck on a machine (the readings that the Python
# wrote, framework_tests/private's python_baselines, hold so too).
_AC_CUTOFF = {
    "0_0.raw": "6c3fd1a342b8cad3ab1cd5f0a661d3c9e982ba703dc03587f4b6f90421c4fef4",
    "0_devices.show": "f9bc1fd3e1888934440dbebdd89ff3c5bb70b0f7e1cd1ae28b00adf9b2a5058c",
    "0_op.raw": "113e1812a7f53cd524a15d1753ec2fc30a67046a5dd83471a4b93219b5545708",
    "stress_0.show": "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
}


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


buffer = schematic_script(
    "buffer",
    """
    ports([inp("a"), out("y"), supply("vdd"), ground("vss")])
    instance("X1", child("stage"), a = net("a"), y = net("mid"), vdd = net("vdd"), vss = net("vss"))
    instance("X2", child("stage"), a = net("mid"), y = net("y"), vdd = net("vdd"), vss = net("vss"))
    """,
    children={"stage": inverter},
    module=__name__,
)


def _rc() -> Block:
    """VIN into R1 into C1, to ground: a first-order low-pass of `_R` and
    `_C`, of ideal parts."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("C1", parts.capacitor(_C), a="out", b=GROUND)
    netlist.add("R1", parts.resistor(_R), a="in", b="out")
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


def _sources(drive_v: float = 1.0, bias: float = 1e-3) -> Block:
    """A voltage source and a current source, each into its load, whose
    names have no prefix."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add(
        "drive",
        parts.vsource(drive_v, ac=2.0, ac_phase_degrees=90),
        p="voltage",
        n=GROUND,
    )
    netlist.add("voltage_load", parts.resistor(1e3), a="voltage", b=GROUND)
    netlist.add("bias", parts.isource(bias, ac=1e-3), p=GROUND, n="current")
    netlist.add("current_load", parts.resistor(2e3), a="current", b=GROUND)
    return netlist.build("sources", [ground(GROUND)])


def _chain_with_switch() -> Block:
    """A floating chain of five 1 mOhm wires behind 500 GOhm from 3.3 V,
    whose every node is at 3.3 V exactly, and elsewhere a switch of 1 kOhm
    and 1 TOhm held on, with 1 V across it."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("V1", parts.vsource(3.3), p="src", n=GROUND)
    netlist.add("RBIAS", parts.resistor(500e9), a="src", b="n0")
    for wire in range(5):
        netlist.add(f"RW{wire}", parts.resistor(1e-3), a=f"n{wire}", b=f"n{wire + 1}")
    switch = circuit_pb2.Switch(on=1e3, off=1e12, threshold=0.5, width=0.1)
    netlist.add("VA", parts.vsource(1.0), p="a", n=GROUND)
    netlist.add("VC", parts.vsource(1.0), p="ctl", n=GROUND)
    netlist.add(
        "S1",
        parts.IdealPart(circuit_pb2.Device(switch=switch), ("a", "b", "cp", "cn")),
        a="a",
        b=GROUND,
        cp="ctl",
        cn=GROUND,
    )
    return netlist.build("chain_with_switch", [ground(GROUND)])


def _bench(dut: Block, vdd: float, vin: float, ac: float = 0.0) -> Block:
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("DUT", dut, a="in", y="out", vdd="vdd", vss=GROUND)
    netlist.add("VDD", parts.vsource(vdd), p="vdd", n=GROUND)
    netlist.add("VIN", parts.vsource(vin, ac=ac), p="in", n=GROUND)
    return netlist.build("testbench", [ground(GROUND)])


def _sample(seed: int, pdk: Pdk = _GF) -> Condition:
    """Monte Carlo sample `seed` that deals mismatch, on `pdk`."""
    return Condition(pdk, sample=seed, mismatch=True)


def _planned(
    bench: Block,
    simulation: Simulation,
    condition: Condition = _NOMINAL,
    session_seeds: Sequence[int] = (),
) -> protocol_pb2.PlannedSimulation:
    (planned,) = measured.compiled(
        fixture_proto(bench),
        [simulation_proto(simulation)],
        condition,
        session_seeds=session_seeds,
    )
    return planned


def _compiled(
    bench: Block,
    simulation: Simulation,
    condition: Condition = _NOMINAL,
    session_seeds: Sequence[int] = (),
) -> measured.Alone:
    """`simulation` of `bench` at `condition` compiled alone by the PDK's
    compile program: its session's request, its member and its place."""
    return measured.alone(
        _planned(bench, simulation, condition, session_seeds), condition.pdk
    )


def _run(
    bench: Block,
    *analyses: Analysis,
    condition: Condition = _NOMINAL,
    probes: Sequence[str] = (),
    drives: Sequence[Drive] = (),
    session_seeds: Sequence[int] = (),
) -> tuple[Result, ...]:
    """`analyses` of `bench` at `condition`, in one simulation, compiled,
    simulated through the kernel, its read-back held, and read as a type
    reads its results."""
    fixture = fixture_proto(bench)
    planned = measured.compiled(
        fixture,
        [
            simulation_proto(
                Simulation(tuple(analyses), probes=tuple(probes), drives=tuple(drives))
            )
        ],
        condition,
        session_seeds=session_seeds,
    )
    found = measured.simulated(planned, fixture, condition.pdk, timeout=300)
    (session,) = found.read().sessions
    return session


def _simulated(request: request_pb2.SessionRequest, root: Path) -> dict[str, bytes]:
    """The outputs of `request` with the models in `root`, by their names,
    as ngspice wrote them, a plot without its lines that differ from run to
    run; held, as a solver action holds them, by the kernel, which they are
    replayed through (`session_testing.simulated`)."""
    with tempfile.TemporaryDirectory(prefix="decks-ngspice-test-") as directory:
        return session_testing.simulated(request, root, Path(directory), timeout=300)


def _root(planned: measured.Alone, pdk: Pdk) -> Path:
    """The directory of the models of `planned`'s set."""
    return pdk_lib.model_set(pdk, planned.member.set)


def _executed(planned: measured.Alone, pdk: Pdk = _GF) -> dict[str, bytes]:
    """The outputs of `planned`'s request, by their names, as ngspice wrote
    them and the solve program holds them (`_simulated`), with no read-back
    held."""
    return _simulated(planned.request, _root(planned, pdk))


def _solved(
    request: request_pb2.SessionRequest, root: Path
) -> session_pb2.SessionResult:
    """The session's result of `request` with the models in `root`, as the
    solve program writes it of what ngspice wrote: its listings' devices and
    its read-backs' records."""
    with tempfile.TemporaryDirectory(prefix="decks-ngspice-test-") as directory:
        found = session_testing.ran(request, root, timeout=300)
        return session_testing.replayed(request, found, Path(directory) / "session")


def _printed_streams(
    request: request_pb2.SessionRequest, pdk: Pdk | None = _GF
) -> tuple[str, str]:
    """What ngspice prints to stdout and stderr for `request`'s deck, run alone
    in a directory of its own."""
    ngspice, environment = kernel.ngspice()
    with tempfile.TemporaryDirectory() as directory:
        here = Path(directory)
        (here / ".spiceinit").write_text(
            "".join(f"{line}\n" for line in request.spiceinit)
        )
        deck_text = request.deck.replace(session_testing.OUTPUT, directory)
        if pdk is not None:
            deck_text = deck_text.replace(
                session_testing.MODELS, str(pdk_lib.models_root(pdk))
            )
        deck = here / "deck.cir"
        deck.write_text(deck_text)
        run = subprocess.run(
            [ngspice, "-b", str(deck)],
            capture_output=True,
            text=True,
            env={**environment, "HOME": directory},
            cwd=directory,
            timeout=300,
            check=True,
        )
    return run.stdout, run.stderr


def _printed(request: request_pb2.SessionRequest, pdk: Pdk | None = _GF) -> str:
    """What ngspice prints of `request`'s deck, run alone in a directory of
    its own, with the copy of `pdk`'s models in the deck's placeholder."""
    stdout, stderr = _printed_streams(request, pdk)
    return stdout + stderr


class IdealCircuitTest(unittest.TestCase):
    def test_operating_point(self) -> None:
        (result,) = _run(_rc(), Op())
        self.assertAlmostEqual(result.scalar_v("out"), 1.0, places=6)
        self.assertAlmostEqual(result.scalar_i("VIN"), 0.0, places=9)

    def test_ac_cutoff(self) -> None:
        analysis = Ac(1.0, 1e5, points_per_decade=200)
        (result,) = _run(_rc(), analysis)
        magnitude = np.abs(result.v("out"))
        cutoff = 1 / (2 * math.pi * _TAU)
        found = float(np.interp(1 / math.sqrt(2), magnitude[::-1], result.x[::-1]))
        self.assertAlmostEqual(found / cutoff, 1.0, delta=0.01)
        # The whole result, as simulator.py's request gave it on main: its
        # outputs' names, then each output's bytes, by its sha256, named.
        outputs = _executed(_compiled(_rc(), Simulation((analysis,))))
        self.assertEqual(sorted(outputs), sorted(_AC_CUTOFF))
        for name, raw in outputs.items():
            # The analytic response above is portable; these historical
            # ngspice output hashes were recorded on x86.
            if platform.machine().lower() in ("x86_64", "amd64"):
                self.assertEqual(
                    hashlib.sha256(raw).hexdigest(), _AC_CUTOFF[name], name
                )

    def test_transient_time_constant(self) -> None:
        (result,) = _run(_rc(), Tran(_TAU / 100, 5 * _TAU, max_step_s=_TAU / 100))
        value = float(np.interp(_TAU, result.x, np.real(result.v("out"))))
        self.assertAlmostEqual(value, 1 - math.exp(-1), delta=0.01)

    def test_a_transient_of_nodes_named_error_is_no_error(self) -> None:
        """ngspice prints the initial transient solution by its nodes'
        names, each at the beginning of a line, which the kernel doesn't
        take for its messages of an error
        (ledare/toolbox/ngspice/solver/lib.rs, `reported_error`)."""
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add("V1", parts.vsource(1.0), p="error", n=GROUND)
        netlist.add("R1", parts.resistor(_R), a="error", b="error_amp")
        netlist.add("C1", parts.capacitor(_C), a="error_amp", b=GROUND)
        (result,) = _run(
            netlist.build("errors", [ground(GROUND)]),
            Tran(_TAU / 100, 5 * _TAU, max_step_s=_TAU / 100),
        )
        np.testing.assert_allclose(np.real(result.v("error")), 1.0)
        self.assertAlmostEqual(
            float(np.real(result.v("error_amp"))[-1]), 1.0, delta=0.01
        )

    def test_a_deck_that_saves_more_than_save_takes_saves_them_all(self) -> None:
        """ngspice's `save` takes at most 1,000 names and refuses a longer
        line whole ("save: too many args."), saving none of them: a ladder
        of 1,200 nets, whose deck saves 1,201 vectors, saves every one of
        them in its plot, and no net inside an instance."""
        rungs = 1200
        chain = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        chain.add("R1", parts.resistor(_R), a="a", b="mid")
        chain.add("R2", parts.resistor(_R), a="mid", b="y")
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add("VIN", parts.vsource(1.0), p="n0", n=GROUND)
        for rung in range(1, rungs):
            netlist.add(f"R{rung}", parts.resistor(_R), a=f"n{rung - 1}", b=f"n{rung}")
        netlist.add(f"R{rungs}", parts.resistor(_R), a=f"n{rungs - 1}", b=GROUND)
        netlist.add("DUT", chain.build("chain", [inp("a"), out("y")]), a="n0", y="n1")
        planned = _compiled(
            netlist.build("ladder", [ground(GROUND)]), Simulation((Op(),))
        )
        saved = [
            line.split()[1:]
            for line in planned.request.deck.split("\n")
            if line.startswith("save ")
        ]
        self.assertLessEqual(max(map(len, saved)), 1000)
        self.assertGreater(sum(map(len, saved)), 1000)
        self.assertNotIn("too many args", _printed(planned.request))
        (plot,) = raw_testing.plots(_executed(planned)["0_0.raw"])
        self.assertEqual(
            sorted(plot.variables),
            sorted([*(f"v(n{rung})" for rung in range(rungs)), "i(vvin)"]),
        )

    def test_several_analyses_in_one_session(self) -> None:
        op, dc = _run(_rc(), Op(), Dc("VIN", 0, 2, 0.5))
        self.assertAlmostEqual(op.scalar_v("out"), 1.0)
        np.testing.assert_allclose(np.real(dc.v("out")), [0, 0.5, 1, 1.5, 2], atol=1e-9)

    def test_a_failed_analysis_is_an_error(self) -> None:
        """A DC sweep of a source that the circuit lacks fails in ngspice,
        alone and between sweeps that run, and the session fails with it,
        rather than give an earlier plot for it."""
        for analyses in (
            (Dc("NOPE", 0, 1, 0.1),),
            (Dc("VIN", 0, 1, 0.5), Dc("NOPE", 0, 1, 0.5), Dc("VIN", 0, 2, 0.5)),
        ):
            with self.subTest(analyses=len(analyses)):
                with self.assertRaises(kernel.SimulationError):
                    _run(_rc(), *analyses)

    def test_a_circuit_with_no_dc_solution_fails_op_tran_and_dc(self) -> None:
        """A compiled deck runs under KLU with ngspice's transient fallback
        disabled (`optran 1 1 1 0 0 0`), so a two-node capacitor-only island
        fails `Op`, `Tran` and `Dc` with ngspice's operating-point error. A
        one-node one, whose operating point is one vector, the compile
        program refuses, as ngspice's write of it would add a `v(all)` that
        no table names (deck_tables.rs); the kernel's test holds ngspice's
        failure of it (kernel_test.py,
        `test_failed_operating_points_and_disabled_optran_fail_the_session`)."""
        singleton = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        singleton.add("I1", parts.isource(1e-3), p=GROUND, n="n")
        singleton.add("C1", parts.capacitor(_C), a="n", b=GROUND)
        singleton_bench = singleton.build("nodc_singleton", [ground(GROUND)])
        for label, analysis, role in (
            ("singleton op", Op(), "role op saves only 1 operating-point vector(s)"),
            (
                "singleton tran",
                Tran(1e-6, 1e-5),
                "role capture saves only 1 operating-point vector(s)",
            ),
        ):
            with self.subTest(analysis=label):
                with self.assertRaises(ProtocolError) as refused:
                    _run(singleton_bench, analysis)
                self.assertIn(role, str(refused.exception))

        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add("V1", parts.vsource(1.0), p="a", n=GROUND)
        netlist.add("R2", parts.resistor(_R), a="a", b=GROUND)
        netlist.add("I1", parts.isource(1e-3), p=GROUND, n="n1")
        netlist.add("R1", parts.resistor(_R), a="n1", b="n2")
        netlist.add("C1", parts.capacitor(_C), a="n1", b=GROUND)
        netlist.add("C2", parts.capacitor(_C), a="n2", b=GROUND)
        bench = netlist.build("nodc_island", [ground(GROUND)])
        for label, analysis in (
            ("island op", Op()),
            ("island tran", Tran(1e-6, 1e-5)),
            ("island dc", Dc("V1", 0, 1, 0.5)),
        ):
            with self.subTest(analysis=label):
                with self.assertRaises(kernel.SimulationError) as raised:
                    _run(bench, analysis)
                message = str(raised.exception)
                self.assertIn(
                    "The operating point could not be simulated successfully.",
                    message,
                )
                self.assertRegex(
                    message,
                    r"Warning: singular matrix:  check (?:node n[12]|nodes n[12] and n[12])\b",
                )
                self.assertNotIn("Transient op started", message)

    def test_dangling_current_source_fails_in_either_card_order(self) -> None:
        """A compiled deck (KLU) with a healthy 1 V / 1 kOhm leg plus a 1 mA
        current source into a node `n` that no matrix-stamping device touches
        fails naming `n` whether the current source is emitted last or first
        (without corrupting `v(ok)` via KLU node collapsing)."""
        for order, isrc_name in (("isrc_last", "Z1"), ("isrc_first", "A1")):
            with self.subTest(order=order):
                netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
                netlist.add("V1", parts.vsource(1.0), p="ok", n=GROUND)
                netlist.add("R1", parts.resistor(_R), a="ok", b=GROUND)
                netlist.add(isrc_name, parts.isource(1e-3), p=GROUND, n="n")
                bench = netlist.build(f"dangling_{order}", [ground(GROUND)])
                planned = _compiled(bench, Simulation((Op(),)))
                deck_lines = planned.request.deck.splitlines()
                i_idx = next(
                    idx
                    for idx, line in enumerate(deck_lines)
                    if line.startswith(f"I{isrc_name} ")
                )
                v_idx = next(
                    idx
                    for idx, line in enumerate(deck_lines)
                    if line.startswith("VV1 ")
                )
                r_idx = next(
                    idx
                    for idx, line in enumerate(deck_lines)
                    if line.startswith("RR1 ")
                )
                if order == "isrc_last":
                    self.assertGreater(i_idx, max(v_idx, r_idx))
                else:
                    self.assertLess(i_idx, min(v_idx, r_idx))
                with self.assertRaises(kernel.SimulationError) as raised:
                    _run(bench, Op())
                self.assertIn(
                    "Error: circuit node n has no matrix entry in its row or column.",
                    str(raised.exception),
                )


class DriveTest(unittest.TestCase):
    def test_a_simulations_drives_set_its_sources(self) -> None:
        """A simulation drives its sources' DC, AC and waveform values, a
        voltage source's and a current source's; another simulation of the
        fixture, which drives none, has the fixture's; and the fixture is
        as it was."""
        bench = _sources()
        original = bench.package.SerializeToString()
        drives = (
            drive(
                "drive",
                3,
                ac=2.0,
                ac_phase_degrees=90,
                transient=parts.pulse(0, 0.25, rise_s=1e-9, width_s=1, period_s=2),
            ),
            drive(
                "bias",
                2e-3,
                ac=1e-3,
                transient=parts.pulse(0, 0.5e-3, rise_s=1e-9, width_s=1, period_s=2),
            ),
        )
        op, ac, transient = _run(bench, Op(), Ac(1, 1), Tran(1e-4, 1e-3), drives=drives)
        self.assertAlmostEqual(op.scalar_v("voltage"), 3)
        self.assertAlmostEqual(op.scalar_v("current"), 4)
        self.assertAlmostEqual(op.scalar_i("drive"), -3 / 1e3)
        np.testing.assert_allclose(ac.v("voltage"), 2j, atol=1e-12)
        np.testing.assert_allclose(ac.v("current"), 2, atol=1e-12)
        self.assertAlmostEqual(
            float(np.interp(5e-4, transient.x, np.real(transient.v("voltage")))), 0.25
        )
        self.assertAlmostEqual(
            float(np.interp(5e-4, transient.x, np.real(transient.v("current")))), 1
        )
        (undriven,) = _run(bench, Op())
        self.assertAlmostEqual(undriven.scalar_v("voltage"), 1)
        self.assertAlmostEqual(undriven.scalar_v("current"), 2)
        self.assertAlmostEqual(undriven.scalar_i("drive"), -1 / 1e3)
        self.assertEqual(bench.package.SerializeToString(), original)

    def test_each_seed_of_a_samples_session_takes_its_drives(self) -> None:
        bench = _sources()
        drives = (drive("drive", 3, ac=2.0, ac_phase_degrees=90), drive("bias", 2e-3))
        for seed in (1, 2):
            with self.subTest(seed=seed):
                (baseline,) = _run(
                    bench, Op(), condition=_sample(seed), session_seeds=(1, 2)
                )
                self.assertAlmostEqual(baseline.scalar_v("voltage"), 1)
                self.assertAlmostEqual(baseline.scalar_v("current"), 2)
                (driven,) = _run(
                    bench,
                    Op(),
                    condition=_sample(seed),
                    drives=drives,
                    session_seeds=(1, 2),
                )
                self.assertAlmostEqual(driven.scalar_v("voltage"), 3)
                self.assertAlmostEqual(driven.scalar_v("current"), 4)
                deck = _compiled(
                    bench, Simulation((Op(),), drives=drives), _sample(seed), (1, 2)
                ).request.deck
                # Each seed's own lines set them.
                self.assertEqual(deck.count("alter Vdrive dc = 3.0\n"), 2)
                self.assertEqual(deck.count("alter Ibias dc = 0.002\n"), 2)

    def test_a_samples_drives_keep_one_physical_sample(self) -> None:
        """Each simulation of a sample that drives a gate otherwise has the
        sample's own mismatch, the same in a session of other seeds as
        alone: the reference's current, whose gate no simulation drives,
        is the same in each, and the drain's at the fixture's gate voltage
        too, while the drain's at other gate voltages differs."""
        device = _GF.device_class("core").nmos(w=1000, l=500)
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add("control", parts.vsource(1.0), p="gate", n=GROUND)
        netlist.add("fixed", parts.vsource(1.0), p="fixed_gate", n=GROUND)
        for name, gate in (("drain", "gate"), ("reference", "fixed_gate")):
            netlist.add(name, parts.vsource(1.65), p=name, n=GROUND)
            netlist.add("M_" + name, device, d=name, g=gate, s=GROUND, b=GROUND)
        bench = netlist.build("mismatch_sources", [ground(GROUND)])
        original = bench.package.SerializeToString()
        references: list[float] = []
        for seed in (1, 2):
            with self.subTest(seed=seed):
                points = [
                    _run(
                        bench,
                        Op(),
                        condition=_sample(seed),
                        drives=drives,
                        session_seeds=(1, 2),
                    )[0]
                    for drives in (
                        (),
                        (drive("control", 0.8),),
                        (drive("control", 1.1),),
                        (drive("control", 1.0),),
                    )
                ]
                reference = points[0].scalar_i("reference")
                self.assertLess(reference, -1e-6)
                references.append(reference)
                np.testing.assert_allclose(
                    [point.scalar_i("reference") for point in points],
                    reference,
                    rtol=0,
                    atol=1e-12,
                )
                self.assertAlmostEqual(
                    points[0].scalar_i("drain"),
                    points[-1].scalar_i("drain"),
                    delta=1e-12,
                )
                self.assertGreater(
                    abs(points[1].scalar_i("drain") - points[2].scalar_i("drain")), 1e-6
                )
                # The same seed in a session of its own.
                (alone,) = _run(
                    bench, Op(), condition=_sample(seed), session_seeds=(seed,)
                )
                self.assertAlmostEqual(
                    reference, alone.scalar_i("reference"), delta=1e-12
                )
                self.assertAlmostEqual(
                    points[0].scalar_i("drain"), alone.scalar_i("drain"), delta=1e-12
                )
        self.assertGreater(abs(references[0] - references[1]), 1e-10)
        self.assertEqual(bench.package.SerializeToString(), original)


class SolverTest(unittest.TestCase):
    def test_ngspice_solves_with_klu(self) -> None:
        """ngspice ignores an option that it doesn't know, and knows `klu`
        only where it is built with KLU: what it prints says which solver it
        used."""
        printed = _printed(_compiled(_sources(), Simulation((Op(),))).request)
        self.assertIn("Using KLU as Direct Linear Solver", printed)

    def test_ngspice_applies_klu_refine_and_kcl_guard(self) -> None:
        """ngspice ignores unknown option names and prints an error without
        aborting for unknown option values, so check ngspice's own report that
        both `klu_refine=apply` and `klu_refine_kcl=on` took effect on compiled
        decks — of ideal parts and of each PDK's devices (every case includes a
        PDK's model files), after `option sparse` -> `option klu`
        toggles (`Noise` and SPARSE `Tran`), and across `mc_source` reloads."""
        kv_re = re.compile(r"([a-zA-Z0-9_]+)=([^\s]+)")

        def parse_refine_lines(stderr: str) -> list[dict[str, str]]:
            return [
                dict(kv_re.findall(line.strip()[len("klu_refine:") :].strip()))
                for line in stderr.splitlines()
                if line.strip().startswith("klu_refine:")
            ]

        def with_debug(
            request: request_pb2.SessionRequest,
        ) -> request_pb2.SessionRequest:
            # Keep the compiled `.options ...` line verbatim; only turn on
            # `klu_refine_debug` in `.control` (and after `mc_source` reloads)
            # so ngspice reports what it parsed from `.options`.
            out_lines: list[str] = []
            for line in request.deck.splitlines():
                out_lines.append(line)
                stripped = line.strip()
                if stripped == "set filetype=binary" or stripped.startswith(
                    "mc_source"
                ):
                    out_lines.append("option klu_refine_debug")
            copy = request_pb2.SessionRequest()
            copy.CopyFrom(request)
            copy.deck = "\n".join(out_lines) + "\n"
            return copy

        def check_request(
            request: request_pb2.SessionRequest,
            *,
            pdk: Pdk | None,
            min_op_lines: int,
            label: str,
        ) -> None:
            with self.subTest(case=label):
                self.assertEqual(
                    request.deck.splitlines()[1],
                    ".options klu klu_refine=apply klu_refine_kcl=on",
                )
                # Unmodified deck: quiet stderr, KLU selected, no option error.
                stdout, stderr = _printed_streams(request, pdk)
                combined = stdout + stderr
                self.assertIn("Using KLU as Direct Linear Solver", combined)
                self.assertNotIn("unknown klu_refine", combined)
                self.assertNotIn("bad type given", combined)
                self.assertNotIn("klu_refine:", stderr)
                # Debug-enabled copy: `.options` line untouched; ngspice itself
                # reports active refinement with `kcl=on`.
                d_out, d_err = _printed_streams(with_debug(request), pdk)
                self.assertNotIn("unknown klu_refine", d_out + d_err)
                self.assertNotIn("bad type given", d_out + d_err)
                lines = parse_refine_lines(d_err)
                self.assertFalse(
                    any(entry.get("scope") == "off" for entry in lines), d_err
                )
                op_lines = [
                    entry
                    for entry in lines
                    if entry.get("mode") == "op"
                    and entry.get("status") == "ok"
                    and entry.get("kcl") == "on"
                    and entry.get("fb_sing") == "0"
                    and entry.get("fb_nonfin") == "0"
                ]
                self.assertGreaterEqual(len(op_lines), min_op_lines, d_err)

        # 1. Ideal-parts deck (no PDK devices instantiated).
        check_request(
            _compiled(_sources(), Simulation((Op(),))).request,
            pdk=_GF,
            min_op_lines=2,
            label="ideal_op",
        )

        # 2. Both pinned PDKs (gf180mcuD and sky130A inverter).
        check_request(
            _compiled(
                _bench(inverter(NoParameters(), _GF), 3.3, 1.65), Simulation((Op(),))
            ).request,
            pdk=_GF,
            min_op_lines=2,
            label="gf180mcuD_op",
        )
        check_request(
            _compiled(
                _bench(inverter(NoParameters(), _SKY), 1.8, 0.9),
                Simulation((Op(),)),
                condition=Condition(_SKY),
            ).request,
            pdk=_SKY,
            min_op_lines=2,
            label="sky130A_op",
        )

        # 3. After `Noise` (`option sparse` -> `option klu`), `Op` keeps both.
        noise_op_req = _compiled(
            _rc(), Simulation((Noise("out", "VIN", 1.0, 1e5, 5), Op()))
        ).request
        check_request(noise_op_req, pdk=_GF, min_op_lines=2, label="noise_then_op")

        # 4. After SPARSE `Tran` (`option sparse` -> `option klu`), `Op` keeps both.
        sparse_plan = simulation_proto(
            Simulation((Tran(_TAU / 20, 5 * _TAU, _TAU / 10), Op()))
        )
        sparse_plan.analyses[0].tran.solver = compile_pb2.Tran.SPARSE
        (sparse_planned,) = measured.compiled(
            fixture_proto(_rc()), [sparse_plan], _NOMINAL
        )
        check_request(
            measured.alone(sparse_planned, _GF).request,
            pdk=_GF,
            min_op_lines=2,
            label="sparse_tran_then_op",
        )

        # 5. Across `mc_source` multi-seed reloads (both seeds keep both options).
        mc_req = _compiled(
            _sources(),
            Simulation((Op(),)),
            condition=_sample(1),
            session_seeds=(1, 2),
        ).request
        check_request(mc_req, pdk=_GF, min_op_lines=4, label="mc_source_two_seeds")

        # 6. A switch, the behavioural source that the netlister writes it
        # as (`ASRC`, one of the refinement's device types), keeps the
        # deck in its scope, as ngspice's own `S` would not; so does a
        # Monte Carlo deck of one, whose switch has no mismatch: its card
        # is the nominal deck's.
        switch_req = _compiled(_chain_with_switch(), Simulation((Op(),))).request
        check_request(switch_req, pdk=_GF, min_op_lines=2, label="switch")
        switch_mc_req = _compiled(
            _chain_with_switch(),
            Simulation((Op(),)),
            condition=_sample(1),
            session_seeds=(1, 2),
        ).request
        check_request(
            switch_mc_req, pdk=_GF, min_op_lines=4, label="switch_mc_source_two_seeds"
        )

        def switch_cards(request: request_pb2.SessionRequest) -> list[str]:
            return [
                line for line in request.deck.splitlines() if line.startswith("BS1 ")
            ]

        self.assertEqual(len(switch_cards(switch_req)), 1)
        self.assertEqual(switch_cards(switch_mc_req), switch_cards(switch_req))

    def test_a_switch_elsewhere_leaves_a_floating_chain_exact(self) -> None:
        """A floating chain of five 1 mOhm wires behind 500 GOhm from 3.3 V
        is at 3.3 V exactly where the refinement solves it, which a switch
        elsewhere in the deck leaves in its scope: ngspice's own solve gave
        3.3026 V (proposals/done/fixture_switches.md, "What was measured")."""
        (op,) = _run(_chain_with_switch(), Op())
        for node in range(6):
            self.assertEqual(op.scalar_v(f"n{node}"), 3.3, node)
        # The switch, held on at 1 kOhm with 1 V across it, conducts.
        self.assertAlmostEqual(op.scalar_i("VA") / -1e-3, 1.0, delta=1e-9)

    def test_ngspice_uses_sparse_for_noise_and_klu_after(self) -> None:
        printed = _printed(
            _compiled(
                _rc(), Simulation((Noise("out", "VIN", 1.0, 1e5, 5), Ac(1.0, 1e5, 5)))
            ).request
        )
        sparse_at = printed.find("Using SPARSE 1.3 as Direct Linear Solver")
        klu_at = printed.find("Using KLU as Direct Linear Solver", sparse_at)
        self.assertGreaterEqual(sparse_at, 0, printed)
        self.assertGreater(klu_at, sparse_at, printed)

    def test_ngspice_uses_sparse_for_a_transient_that_names_it(self) -> None:
        """A transient that names SPARSE (compile.proto's `Tran.solver`,
        which the measurement API's `Tran` has none of, as sign-off's
        planners alone name it) solves on it, and so does the operating
        point kept after it where it is the request's last analysis; an
        analysis after it, and the operating point kept after that one,
        solve on KLU, as a transient that names no solver and the point
        kept after it do. ngspice prints its solver once an analysis."""
        bench = _rc()
        transient = Tran(_TAU / 20, 5 * _TAU, _TAU / 10)

        def solvers(*analyses: Analysis, sparse: bool) -> list[str]:
            plan = simulation_proto(Simulation(tuple(analyses)))
            if sparse:
                plan.analyses[0].tran.solver = compile_pb2.Tran.SPARSE
            (planned,) = measured.compiled(fixture_proto(bench), [plan], _NOMINAL)
            return re.findall(
                r"^Using (\S+)(?: \S+)? as Direct Linear Solver$",
                _printed(measured.alone(planned, _GF).request),
                re.MULTILINE,
            )

        self.assertEqual(solvers(transient, sparse=True), ["SPARSE", "SPARSE"])
        self.assertEqual(
            solvers(transient, Op(), sparse=True), ["SPARSE", "KLU", "KLU"]
        )
        self.assertEqual(solvers(transient, sparse=False), ["KLU", "KLU"])

    def test_a_transient_on_sparse_is_the_one_on_klu_of_an_rc(self) -> None:
        """Of a circuit that either solver solves, an RC, a transient on
        SPARSE and the analyses after it give what they give with the
        transient on KLU, through the kernel: the solver that a transient
        names changes its own solution alone, by its last digits, and no
        later analysis's. Its times too move by those digits, as the step
        control reads the solution."""
        bench = _rc()
        fixture = fixture_proto(bench)
        analyses = (Tran(_TAU / 20, 5 * _TAU, _TAU / 10), Ac(1.0, 1e5, 5), Op())

        def run(sparse: bool) -> tuple[Result, ...]:
            plan = simulation_proto(Simulation(analyses))
            if sparse:
                plan.analyses[0].tran.solver = compile_pb2.Tran.SPARSE
            planned = measured.compiled(fixture, [plan], _NOMINAL)
            found = measured.simulated(planned, fixture, _GF, timeout=300)
            (results,) = found.read().sessions
            return tuple(results)

        on_klu, on_sparse = run(False), run(True)
        self.assertEqual(len(on_sparse[0].x), len(on_klu[0].x))
        np.testing.assert_allclose(on_sparse[0].x, on_klu[0].x, rtol=1e-12, atol=0)
        np.testing.assert_allclose(
            np.real(on_sparse[0].v("out")),
            np.real(on_klu[0].v("out")),
            rtol=0,
            atol=1e-12,
        )
        self.assertGreater(float(np.ptp(np.real(on_sparse[0].v("out")))), 0.9)
        np.testing.assert_array_equal(
            _bits(on_sparse[1].v("out")), _bits(on_klu[1].v("out"))
        )
        self.assertEqual(on_sparse[2].scalar_v("out"), on_klu[2].scalar_v("out"))

    def test_transient_methods_are_isolated_between_analyses_and_seeds(self) -> None:
        """Gear and the trapezoidal rule each give a transient its own
        values, near the RC's, which another transient before it, by the
        other method, or another seed of the session doesn't change."""
        bench = _rc()
        default = Tran(_TAU / 20, 5 * _TAU, _TAU / 10)
        gear = replace(default, method="gear")
        times = _TAU * np.array([0.25, 0.5, 1.0, 2.0, 4.0])
        (alone_default,) = _run(bench, default)
        (alone_gear,) = _run(bench, gear)
        default_values = np.interp(
            times, alone_default.x, np.real(alone_default.v("out"))
        )
        gear_values = np.interp(times, alone_gear.x, np.real(alone_gear.v("out")))
        for values in (default_values, gear_values):
            np.testing.assert_allclose(values, 1 - np.exp(-times / _TAU), atol=0.002)
        # The solver selects distinct methods.
        self.assertGreater(float(np.max(np.abs(default_values - gear_values))), 1e-6)
        # Ending with Gear also tests that the next seed starts with trap.
        analyses = (default, gear, Op(), default, gear)
        for condition, seeds in (
            (_NOMINAL, ()),
            (_sample(1), (1, 2)),
            (_sample(2), (1, 2)),
        ):
            with self.subTest(sample=condition.sample):
                results = _run(
                    bench, *analyses, condition=condition, session_seeds=seeds
                )
                self.assertAlmostEqual(results[2].scalar_v("out"), 1.0)
                for index, expected in (
                    (0, default_values),
                    (1, gear_values),
                    (3, default_values),
                    (4, gear_values),
                ):
                    np.testing.assert_allclose(
                        np.interp(
                            times, results[index].x, np.real(results[index].v("out"))
                        ),
                        expected,
                        rtol=0,
                        atol=1e-8,
                    )


def _switching() -> Block:
    """The buffer of two inverters on gf180mcuD, its input a pulse of 0.5 ns
    edges every 4 ns, whose transient takes steps of every size."""
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add(
        "DUT", buffer(NoParameters(), _GF), a="in", y="out", vdd="vdd", vss=GROUND
    )
    netlist.add("VDD", parts.vsource(3.3), p="vdd", n=GROUND)
    netlist.add(
        "VIN",
        parts.vsource(
            0.0,
            transient=parts.pulse(
                0,
                3.3,
                delay_s=0.5e-9,
                rise_s=0.5e-9,
                fall_s=0.5e-9,
                width_s=1.5e-9,
                period_s=4e-9,
            ),
        ),
        p="in",
        n=GROUND,
    )
    return netlist.build("testbench", [ground(GROUND)])


def _read_from(transient: Tran, read_from_s: float | None) -> Result:
    """`transient` of `_switching`, read from `read_from_s` (compile.proto's
    `Tran.read_from`, which the measurement API's `Tran` has none of), which
    the deck compiler stores from before it, simulated through the kernel."""
    bench = _switching()
    fixture = fixture_proto(bench)
    plan = simulation_proto(Simulation((transient,), probes=("DUT/mid",)))
    if read_from_s is not None:
        plan.analyses[0].tran.read_from.CopyFrom(Quantity(value=read_from_s, unit="s"))
    planned = measured.compiled(fixture, [plan], _NOMINAL)
    found = measured.simulated(planned, fixture, _GF, timeout=300)
    ((result,),) = found.read().sessions
    return result


def _bits(values: np.ndarray) -> np.ndarray:
    """`values`' bits, real and imaginary, which tell 0 from -0."""
    return np.ascontiguousarray(values).view(np.uint64)


class StoredFromTest(unittest.TestCase):
    def test_a_transient_read_from_a_time_is_the_whole_ones_tail(self) -> None:
        """The deck compiler has ngspice store a transient read from a time
        from two greatest steps before it, and ngspice stores each accepted
        point from there on, the whole transient's points to the bit, a
        point before the time among them, as storing from a time changes
        neither its steps nor its solution where the greatest step is
        stated: one stated, and ngspice's default, the step, which the
        compiler states (ledare/toolbox/ngspice/compile/stored.rs), of a stored span a
        fiftieth of which is above the step and of one a fiftieth of which
        is below it, where ngspice's default for the stored span alone would
        be that fiftieth."""
        step = 10e-12
        for transient, read_from_s in (
            (Tran(step, 20e-9, 50e-12), 12e-9),
            (Tran(step, 20e-9), 12e-9),
            (Tran(step, 19e-9), 18.6e-9),
        ):
            with self.subTest(transient=transient, read_from=read_from_s):
                greatest = transient.max_step_s or step
                if transient.max_step_s is None:
                    self.assertGreater(transient.stop_s / 50, step)
                from_s = read_from_s - 2 * greatest
                full = _read_from(transient, None)
                tail = _read_from(transient, read_from_s)
                first = int(np.searchsorted(full.x, from_s))
                self.assertGreater(first, 0)
                self.assertGreaterEqual(tail.x[0], from_s)
                # Within a greatest step of the time from which it stores.
                self.assertLess(tail.x[0], from_s + greatest)
                self.assertLess(tail.x[0], read_from_s)
                np.testing.assert_array_equal(_bits(tail.x), _bits(full.x[first:]))
                for net, inside in (("in", ()), ("mid", ("DUT",)), ("out", ())):
                    np.testing.assert_array_equal(
                        _bits(tail.v(net, inside=list(inside))),
                        _bits(full.v(net, inside=list(inside))[first:]),
                        net,
                    )
                np.testing.assert_array_equal(
                    _bits(tail.i("VDD")), _bits(full.i("VDD")[first:])
                )
                # The transient switches before the time and after it.
                out = np.real(full.v("out"))
                self.assertGreater(np.ptp(out[:first]), 3.0)
                self.assertGreater(np.ptp(out[first:]), 3.0)


class NoiseTest(unittest.TestCase):
    def test_an_ac_analysis_after_a_noise_analysis_is_the_same_as_alone(self) -> None:
        vdd = _GF.device_class("core").nominal_supply
        bench = _bench(inverter(NoParameters(), _GF), vdd, vdd / 2, ac=1.0)
        ac = Ac(1.0, 1e8, 10)
        # Both decks unshared, of the same netlist: a deck that shares its
        # lines names its testbench by them and sets its sources' DC values
        # by `alter`, which ngspice parses in their last bit otherwise. A
        # transient after the AC analysis shares nothing.
        alone = _executed(_compiled(bench, Simulation((ac, Tran(1e-9, 2e-9)))))
        after = _executed(
            _compiled(bench, Simulation((Noise("out", "VIN", 1.0, 1e8, 10), ac)))
        )
        self.assertEqual(after["0_1.raw"], alone["0_0.raw"])

    def test_an_ideal_resistors_density_is_its_thermal_noise(self) -> None:
        """At 27 degC (300.15 K), an ideal resistor of `_R` has a thermal
        noise voltage density sqrt(4kTR); across the RC low-pass, the input
        referred density is that at every frequency, and the output's is
        it over |1 + j 2 pi f R C|, in V/sqrt(Hz) even where a PDK's
        `spiceinit` sets `sqrnoise`."""
        expected_freq = np.logspace(0, 5, 51)
        expected_input = math.sqrt(4.0 * 1.380649e-23 * 300.15 * _R)
        expected_output = expected_input / np.sqrt(
            1.0 + (2.0 * math.pi * expected_freq * _TAU) ** 2
        )
        squared = simulation_pb2.Simulation()
        squared.CopyFrom(simulation_lib.simulation_of(_GF))
        squared.spiceinit.append("set sqrnoise")
        for pdk in (_GF, simulation_lib.with_simulation(_GF, squared)):
            with self.subTest(
                sqrnoise="set sqrnoise" in simulation_lib.simulation_of(pdk).spiceinit
            ):
                (result,) = _run(
                    _rc(),
                    Noise("out", "VIN", 1.0, 1e5, points_per_decade=10),
                    condition=Condition(pdk, temperature_c=27.0),
                )
                np.testing.assert_allclose(result.x, expected_freq, rtol=1e-12)
                np.testing.assert_allclose(result.inoise, expected_input, rtol=1e-4)
                np.testing.assert_allclose(result.onoise, expected_output, rtol=1e-4)
                self.assertFalse(result.onoise.flags.writeable)
                self.assertFalse(result.inoise.flags.writeable)
        (op,) = _run(_rc(), Op())
        with self.assertRaisesRegex(KeyError, "output_noise"):
            _ = op.onoise
        with self.assertRaisesRegex(KeyError, "input_noise"):
            _ = op.inoise

    def test_the_narrowest_span_gives_both_plots(self) -> None:
        """The smallest relative span accepted, 1e-12, gives both of
        ngspice's plots, so that the deck's `setplot previous` reads the
        spectra's."""
        (narrow,) = _run(_rc(), Noise("out", "VIN", 3.0, 3.0 * (1.0 + 1e-12), 1))
        self.assertGreaterEqual(len(narrow.x), 1)
        self.assertTrue(np.all(narrow.onoise > 0))

    def test_each_seed_of_a_sample_runs_its_noise_after_mc_source(self) -> None:
        vdd = _GF.device_class("core").nominal_supply
        bench = _bench(inverter(NoParameters(), _GF), vdd, vdd / 2, ac=1.0)
        analysis = Noise("out", "VIN", 1.0, 1e8, 5)
        spectra: list[np.ndarray] = []
        for seed in (1, 2):
            (result,) = _run(
                bench, analysis, condition=_sample(seed), session_seeds=(1, 2)
            )
            self.assertTrue(np.all(result.onoise > 0))
            self.assertTrue(np.all(result.inoise > 0))
            spectra.append(result.onoise)
            deck = _compiled(
                bench, Simulation((analysis,)), _sample(seed), (1, 2)
            ).request.deck
            self.assertEqual(deck.count("onoise_spectrum"), 2)
            # Each seed's noise analysis and its capture after it.
            self.assertEqual(deck.count("option sparse\n"), 4)
            self.assertEqual(deck.count("option klu\n"), 4)
        self.assertFalse(np.array_equal(spectra[0], spectra[1]))

    def test_an_extractions_wiring_has_noise(self) -> None:
        """A module of cards of plain R cards, wiring, which has the
        thermal noise of an ideal resistor, simulates its noise; and so does
        a circuit beside a module that it doesn't place, which holds a PDK
        resistor whose models give none (deck_tests.rs holds the refusals
        of those that it places)."""
        wiring = Block(
            circuit_pb2.Package(
                top="wiring_only",
                modules=[
                    circuit_pb2.Module(
                        name="wiring_only",
                        kind=circuit_pb2.Module.MANUFACTURABLE,
                        ports=[circuit_pb2.Port(name=p) for p in ("a", "y")],
                        cards=cards_testing.cards(
                            ".subckt wiring_only a y\nR0 a y 1000\n.ends\n"
                        ),
                    )
                ],
            )
        )
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add("VIN", parts.vsource(0.0, ac=1.0), p="in", n=GROUND)
        netlist.add("DUT", wiring, a="in", y="out")
        netlist.add("C1", parts.capacitor(1e-12), a="out", b=GROUND)
        bench = netlist.build("wiring_noise", [ground(GROUND)])
        (result,) = _run(bench, Noise("out", "VIN", 1.0, 1e5, 5))
        self.assertTrue(np.all(result.onoise > 0))
        child = Netlist()
        child.add(
            "RPDK",
            _GF.resistor_class("poly_high").resistor(l=10_000),
            a="a",
            b="y",
            body="vss",
        )
        unplaced = child.build("res_stage", [inp("a"), out("y"), ground("vss")])
        package = circuit_pb2.Package()
        package.CopyFrom(bench.package)
        package.modules.append(unplaced.module)
        (beside,) = _run(Block(package), Noise("out", "VIN", 1.0, 1e5, 5))
        self.assertTrue(np.all(beside.onoise > 0))


class GradientTest(unittest.TestCase):
    _GRADIENT = Gradient("threshold", "nmos", 1.0, 0.0, 10.0)

    def test_ngspice_runs_a_gradients_tolerances(self) -> None:
        """ngspice simulates a deck under a gradient, its `Op` at the
        gradient's tolerances and its `Ac` after it at the default vntol."""
        stage = inverter(NoParameters(), _SKY)
        found = (Place("MN", "nmos", 0.0, 0), Place("MP", "pmos", 0.0, 0))
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add("VDD", parts.vsource(1.8), p="vdd", n="gnd")
        netlist.add(
            "X1",
            replace(stage, places=Places(lambda: found)),
            a="vdd",
            y="y1",
            vdd="vdd",
            vss="gnd",
        )
        op, ac = _run(
            netlist.build("inverters", [ground("gnd")]),
            Op(),
            Ac(1e3, 1e6),
            condition=Condition(_SKY, gradient=self._GRADIENT),
        )
        self.assertTrue(math.isfinite(op.scalar_v("y1")))
        self.assertEqual(len(ac.x), 61)

    def test_a_gradients_operating_point_leaves_its_sessions_vntol(self) -> None:
        """A gradient that shifts no finger, a current factor's along x with
        every finger at x=0, leaves the netlist as it is without one, so
        that its deck shares its lines with decks without a gradient, and a
        solver session may simulate them together (ledare/toolbox/ngspice/merge/lib.rs):
        what the gradient's `Op` tightens doesn't reach the requests after
        it, whose operating points are the same, to the bit, as alone."""
        module = circuit_pb2.Module(
            name="inverter_extracted",
            kind=circuit_pb2.Module.TESTBENCH,
            ports=[circuit_pb2.Port(name=n) for n in ("a", "y", "vdd", "vss")],
            cards=cards_testing.cards(
                ".subckt inverter_extracted a y vdd vss\n"
                "X0 y a vss vss sky130_fd_pr__nfet_01v8 w=0.42 l=0.15\n"
                "X1 y a vdd vdd sky130_fd_pr__pfet_01v8 w=1.26 l=0.15\n"
                ".ends inverter_extracted\n"
            ),
        )
        dut = replace(
            Block(circuit_pb2.Package(top=module.name, modules=[module])),
            places=Places(
                lambda: (
                    Place("MN", "nmos", 0, 1000, instance="X0"),
                    Place("MP", "pmos", 0, -1000, instance="X1"),
                )
            ),
        )
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add("DUT", dut, a="in", y="out", vdd="vdd", vss=GROUND)
        netlist.add("VDD", parts.vsource(1.8), p="vdd", n=GROUND)
        netlist.add("VIN", parts.vsource(0.8), p="in", n=GROUND)
        bench = netlist.build("testbench", [ground(GROUND)])
        tight = _planned(
            bench,
            Simulation((Op(),), drives=(drive("VIN", 0.9),)),
            Condition(_SKY, gradient=Gradient("current_factor", "nmos", 1, 0, 10)),
        )
        scan = [
            _planned(
                bench,
                Simulation((Op(),), drives=(drive("VIN", 0.1 + i * 0.08),)),
                Condition(_SKY),
            )
            for i in range(21)
        ]

        # Compiled together, as a pool's stage compiles them, the scan's
        # simulations and the gradient's share one session, whose members'
        # plots are each its own alone, to the bit.
        def values(
            simulated: sessions.Simulated, position: int
        ) -> list[tuple[bytes, bytes]]:
            """The vectors that `simulated`'s result at `position` names,
            each its parts' bytes, in the order that it names them."""
            found = []
            for analysis in simulated.results[position].analyses:
                place = analysis.plot
                plot = simulated.plots.plot(
                    place.set, place.session, place.file, place.points
                )
                for series in (
                    analysis.sweep,
                    *(named.values for named in analysis.voltages),
                    *(named.values for named in analysis.currents),
                ):
                    found.append(plot.vector(series.vector))
            return found

        together = [tight, *scan]
        found = sessions.simulated(together, _SKY, "scan", timeout=300)
        for i, planned in enumerate(scan):
            alone = sessions.simulated([planned], _SKY, "alone", timeout=300)
            self.assertEqual(values(found, i + 1), values(alone, 0), i)


class PdkCircuitTest(unittest.TestCase):
    def test_inverter_transfer_on_both_pdks(self) -> None:
        for pdk in (_SKY, _GF):
            with self.subTest(pdk=pdk.name):
                vdd = pdk.device_class("core").nominal_supply
                (result,) = _run(
                    _bench(inverter(NoParameters(), pdk), vdd, 0),
                    Dc("VIN", 0, vdd, vdd / 100),
                    condition=Condition(pdk),
                )
                vout = np.real(result.v("out"))
                self.assertGreater(vout[0], 0.95 * vdd)
                self.assertLess(vout[-1], 0.05 * vdd)
                threshold = float(np.interp(vdd / 2, vout[::-1], result.x[::-1]))
                self.assertTrue(0.3 * vdd < threshold < 0.7 * vdd, threshold)

    def test_a_net_inside_an_instance(self) -> None:
        (result,) = _run(
            _bench(buffer(NoParameters(), _GF), 3.3, 0), Op(), probes=["DUT/mid"]
        )
        self.assertGreater(result.scalar_v("mid", inside=["DUT"]), 3.2)
        self.assertLess(result.scalar_v("out"), 0.1)

    def test_a_samples_plots_hold_what_it_saves(self) -> None:
        """mc_source reads the circuit again, which leaves each seed's plot
        with the saved vectors alone: the testbench's nets and sources."""
        bench = _bench(buffer(NoParameters(), _GF), 3.3, 0)
        outputs = _executed(_compiled(bench, Simulation((Op(),)), _sample(1), (1, 2)))
        for seed in (1, 2):
            (plot,) = raw_testing.plots(outputs[f"{seed}_0.raw"])
            self.assertEqual(
                sorted(plot.variables),
                ["i(vvdd)", "i(vvin)", "v(in)", "v(out)", "v(vdd)"],
            )

    def test_an_extracted_diode_simulates_as_the_schematics(self) -> None:
        """GF180MCU's diode, in a module that the bench places, and as Magic
        extracts one of 1 by 1 um, anode first (ledare/layout/eda_test.py),
        a D card of the model, conducts the same current."""
        child = Netlist()
        child.add("D", _GF.diode_class("ndiode").diode(w=1000, l=1000), a="y", c="a")
        block = child.build("child_diode", [inout("a"), inout("y")])
        extracted = Block(
            circuit_pb2.Package(
                top="extracted_diode",
                modules=[
                    circuit_pb2.Module(
                        name="extracted_diode",
                        kind=circuit_pb2.Module.MANUFACTURABLE,
                        ports=[circuit_pb2.Port(name=p) for p in ("a", "y")],
                        cards=cards_testing.cards(
                            ".subckt extracted_diode a y\n"
                            "D0 y a diode_nd2ps_03v3 pj=4u area=1p\n.ends\n"
                        ),
                    )
                ],
            )
        )
        currents = []
        for dut in (block, extracted):
            netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
            netlist.add("VIN", parts.vsource(-0.6), p="in", n=GROUND)
            netlist.add("X1", dut, a="in", y=GROUND)
            (point,) = _run(
                netlist.build(f"forward_{dut.name}", [ground(GROUND)]), Op()
            )
            currents.append(point.scalar_i("VIN"))
        self.assertGreater(abs(currents[0]), 1e-9)
        self.assertAlmostEqual(currents[1] / currents[0], 1, delta=1e-9)


def _finger(pdk: Pdk) -> Block:
    """A module of cards of a finger of `pdk`'s core NMOS, its sa and
    sb at the estimate's scale."""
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


def _pair(pdk: Pdk) -> Block:
    """Two of `pdk`'s core NMOS, M_drain and M_reference."""
    device = pdk.device_class("core").nmos(w=1000, l=500)
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("control", parts.vsource(1.0), p="gate", n=GROUND)
    for name in ("drain", "reference"):
        netlist.add(name, parts.vsource(1.65), p=name, n=GROUND)
        netlist.add("M_" + name, device, d=name, g="gate", s=GROUND, b=GROUND)
    return netlist.build("pair", [ground(GROUND)])


# What ledare/sim/readback.py gave of the read-back's cases, as main
# 95a3a85d6 has it, which the solve program's records are held to exactly,
# as the conversions port readback.py's words and arithmetic and ngspice
# gives the same values of one request on one machine: the first problem of
# the fingers' session held to coefficients twice the copy's, and the whole
# netlist's count of the finger whose sa doesn't reach ngspice.
_DOUBLED = (
    "seed 0: m.xb.x0.m0 (nfet_03v3.5): delvto -0.014295931973681331, where the "
    "estimate at scale 1 gives -0.02859186394736267"
)
_LOST = (
    "seed 0: the stress applies to 0 of ngspice's instances, by their sa, "
    "sb and nf, where the netlist writes 2 such fingers"
)


def _seed_record(
    planned: measured.Alone, result: session_pb2.SessionResult, seed: int
) -> object:
    """The record of `planned`'s seed `seed` in `result`."""
    names = {covered.seed: covered.record for covered in planned.member.records}
    (record,) = [found for found in result.records if found.name == names[seed]]
    return record


class ReadBackTest(unittest.TestCase):
    """What ngspice simulated of Ledare's estimate of each finger's stress,
    on gf180mcuD, whose subcircuits take its scale, held to the estimate."""

    def test_the_netlists_mosfets_pass_the_read_back(self) -> None:
        """A schematic's instances, without sa and sb, take none; an
        extracted finger's, placed twice, takes it at its block's scale;
        MOSFETs placed in a module placed twice beside one of the
        testbench's own; and a sample's circuit, whose mismatch is in the
        same delvto and mulu0, held by its mean with its circuit with every
        dealt value negated."""
        (plain,) = _run(_pair(_GF), Op())
        (drawn,) = _run(_pair(_GF), Op(), condition=_sample(1), session_seeds=(1, 2))
        self.assertNotEqual(plain.scalar_i("drain"), drawn.scalar_i("drain"))
        (fingers,) = _run(_fingers(_GF), Op())
        self.assertLess(fingers.scalar_i("VD"), -1e-6)
        device = _GF.device_class("core").nmos(w=1000, l=500, fingers=2)
        inner = Netlist()
        for name in ("A", "B"):
            inner.add(name, _finger(_GF), d="d", g="g", s="s", b="b")
        inner.add("M1", device, d="d", g="g", s="s", b="b")
        pair = inner.build("pair", [inout(n) for n in "dgsb"])
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add("VD", parts.vsource(1.0), p="d", n=GROUND)
        netlist.add("VG", parts.vsource(0.8), p="g", n=GROUND)
        for name in ("P1", "P2"):
            netlist.add(name, pair, d="d", g="g", s=GROUND, b=GROUND)
        netlist.add("M0", device, d="d", g="g", s=GROUND, b=GROUND)
        (pairs,) = _run(netlist.build("pairs", [ground(GROUND)]), Op())
        self.assertLess(pairs.scalar_i("VD"), -1e-6)

    def test_a_session_whose_stress_isnt_the_estimates_fails(self) -> None:
        """Held to coefficients twice the copy's, what ngspice simulated of
        a finger isn't the estimate: its seed's record holds the problem,
        which fails its session in the runner's words."""
        planned = _compiled(_fingers(_GF), Simulation((Op(),)))
        request = request_pb2.SessionRequest()
        request.CopyFrom(planned.request)
        for cell in request.read_back.cells:
            cell.kvth0 *= 2
        record = _seed_record(planned, _solved(request, _root(planned, _GF)), 0)
        problems = list(getattr(record, "problems"))
        self.assertEqual(len(problems), 2)
        self.assertEqual(problems[0], _DOUBLED)

    def test_a_finger_whose_sa_doesnt_reach_ngspice_fails(self) -> None:
        """A deck whose finger loses its sa between the netlist and ngspice,
        as a subcircuit that didn't pass it on would: ngspice then takes no
        stress for the finger, as its own sa says, but ngspice's count of
        the fingers that the stress applies to isn't the netlist's, and the
        seed's record holds the problem."""
        planned = _compiled(_fingers(_GF), Simulation((Op(),)))
        read_back = planned.request.read_back
        self.assertEqual((read_back.mosfets, read_back.fingers), (2, 2))
        self.assertEqual(planned.request.deck.count(" sa=9.4e-07 "), 1)
        request = request_pb2.SessionRequest()
        request.CopyFrom(planned.request)
        request.deck = request.deck.replace(" sa=9.4e-07 ", " ")
        record = _seed_record(planned, _solved(request, _root(planned, _GF)), 0)
        self.assertEqual(list(getattr(record, "problems")), [_LOST])
        counts = {count.name: count.count for count in getattr(record, "counts")}
        self.assertEqual(counts, {"fingers": 0, "instances": 2})


if __name__ == "__main__":
    unittest.main()
