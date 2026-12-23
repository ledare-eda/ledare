# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Checks that a PDK, as described and simulated by Ledare, behaves physically.

Each check is an invariant that held on every PDK so far, but that a mistake in
a descriptor, the netlister or the PDK's models broke once:

* Fingers: SKY130's models give wrong currents with nf > 1 in ngspice.
* Bins: the device sizes' check holds each finger to its models' bins,
  which a build step extracts (model_bins_extraction.py); ngspice must
  bin a transistor by its finger's width, and find no model just beyond
  the widest bin.
* Mismatch scaling: the instance multiplier m gave parallel devices the
  mismatch of a single one.
* Mismatch present: GF180MCU MOSFETs as M instances bypass the mismatch model.
* Corners: library sections mapped to the wrong corner.
* Passives: resistor and capacitor corners tied to MOSFET corners, and
  descriptor estimates far from the models.
* Passive corners: the corners of the resistors and capacitors, a dimension
  of their own, must move each as named, alike at every MOSFET corner, and
  leave the MOSFETs as their MOSFET corner has them: a PDK whose library
  pairs the two in one section (SKY130's "ff_hl") could be given another
  corner's section, and a circuit without the PDK's resistors or capacitors
  substitutes the typical passive corner for any absent kind (all five corners
  when neither kind is placed, and per-kind tagged sections when only one kind
  is placed), which holds only while no placed device's model reads an absent
  kind's parameters.
* Passive multipliers: the PDKs' own multiplier parameters ("par", "mult",
  "mf") put nothing in parallel.
* Gradients: `delvto` on a MOSFET's instance is ignored without a warning on
  both PDKs, and `alter` of it replaced GF180MCU's mismatch; the gate
  sources and instance multipliers that ledare/sim/gradient.py uses
  instead must shift a finger by what its place says and keep the
  mismatch that it draws, and a device written a finger at a time must be
  the device.
* Dealt mismatch: Ledare deals each device's random values by its identity
  (ledare/toolbox/ngspice/compile/mismatch.rs), into a copy of the models that takes them
  from each instance. A cell that the descriptor doesn't list would draw
  from ngspice's sequence again; the copy must vary as the PDK's models
  do, and a cell whose mismatch it adds, puts back, or Ledare estimates,
  by its coefficient; and a device must vary as its fingers, written one
  at a time, do.
* Diodes: a diode is written anode first, its junction's area and
  perimeter in the units that its models take, which SKY130 gives
  "bizarre units"; a diode written the other way round, or at another
  scale, conducts reversed or at another capacitance.
* Library sections: a deck includes each section from a file of its own
  (ledare/toolbox/ngspice/models/sections.py), as `.lib` made ngspice read the whole
  library; it must simulate as the PDK's library does.
* Stress: the extraction writes each finger's sa and sb, its diffusion's
  length on each side of its gate, in the netlists' unit of length, as
  its w and l, which ngspice's BSIM4 4.5 scales by the models' `.option
  scale`; written in metres on SKY130, they read as a millionth of their
  length. A short diffusion must move a transistor's current by its
  models' stress, and a long one the other way, where they have it, or
  where Ledare's copies of the models hold its estimate, at the scale that
  the netlister writes on the finger's instance.

Each simulation is compiled by the deck compiler (ledare/toolbox/ngspice/compile) and
simulated by the solver, as a pool's are (measured.py, `analysed`).

Run for each PDK: conformance_test.py <pdk name>.
"""

from __future__ import annotations

import hashlib
import math
import statistics
import sys
import tempfile
import unittest
from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass, fields, replace
from functools import cache, partial
from pathlib import Path

from ledare import units
from ledare.circuit import cards_testing, circuit_pb2
from ledare.parallel import map_conditions
from ledare.pdk import (
    mismatch_estimates,
    model_bins,
    pdk_pb2,
    section_files,
    stress_estimates,
)
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.quantity.quantity import Quantity, value_in
from ledare.schematic import parts
from ledare.schematic.parts import DevicePart, Part
from ledare.schematic.schematic import Block, Netlist, ground, inout
from ledare.sim import kernel, session_cache, session_testing
from ledare.sim.gradient import Gradient, Place, Places, Polarity
from ledare.sim.kernel import SimulationError
from ledare.sim.simulations_pb2 import TakenEstimate
from ledare.spec.conditions import (
    ALL_PASSIVE_CORNERS,
    TYPICAL_PASSIVE_CORNER,
    Condition,
    _monte_carlo_conditions,
    corners,
    nominal,
    passive_corners,
)
from ledare.spec.measurements import protocol_pb2
from ledare.spec.measurements.framework import measured as measured_lib
from ledare.spec.measurements.framework.measured import analysed, compiled
from ledare.spec.measurements.framework.protocol import fixture_proto
from ledare.spec.measurements.measurement_type import (
    Ac,
    Analysis,
    Noise,
    Op,
    Result,
    Simulation,
)
from ledare.spec.measurements.protocol import ProtocolError, simulation_proto
from ledare.spec.sampling_error import assert_sigma
from ledare.spec.spec import Estimate, sigma
from ledare.toolbox.ngspice import request_pb2, simulation_pb2
from ledare.toolbox.ngspice import simulation as simulation_lib
from ledare.toolbox.spice import card_format_pb2

PDK = ""


def setUpModule() -> None:
    """The samples of a Monte Carlo session share its result, which the
    first of them to ask simulates, as a pool simulates each session once
    (ledare/sim/session_cache.py): `_run` simulates through it."""
    directory = tempfile.TemporaryDirectory()
    unittest.addModuleCleanup(directory.cleanup)
    session_cache.share(Path(directory.name))
    unittest.addModuleCleanup(session_cache.share, None)


def _run(
    condition: Condition, bench: Block, analyses: Sequence[Analysis]
) -> tuple[Result, ...]:
    """Each of `analyses` of `bench` at `condition`, in one simulation,
    compiled by the deck compiler and simulated, a session that its
    samples share once (`setUpModule`)."""
    taken = condition.taken if isinstance(condition, _Estimated) else ()
    return analysed(
        bench,
        analyses,
        condition,
        estimates=taken,
        solve=session_cache.solve,
        timeout=300,
    )


def _op(condition: Condition, bench: Block) -> Result:
    """The operating point of `bench` at `condition` (`_run`)."""
    (result,) = _run(condition, bench, [Op()])
    return result


def _compiled(
    condition: Condition, bench: Block, analyses: Sequence[Analysis]
) -> protocol_pb2.PlannedSimulation:
    """The simulation of `analyses` of `bench` at `condition`, compiled by
    the deck compiler: its request, and what its session's plan records of
    it."""
    (planned,) = compiled(
        fixture_proto(bench),
        [simulation_proto(Simulation(analyses=tuple(analyses)))],
        condition,
    )
    return planned


def _alone(
    condition: Condition, bench: Block, analyses: Sequence[Analysis]
) -> measured_lib.Alone:
    """The session of `_compiled`'s simulation alone, compiled by the PDK's
    compile program: its request, in the simulator's format, and its
    member, of its set of models."""
    return measured_lib.alone(_compiled(condition, bench, analyses), condition.pdk)


def _corner_sections(
    pdk: pdk_lib.Pdk, corner: str, passive_corner: str
) -> tuple[simulation_pb2.Corner, simulation_pb2.PassiveCorner]:
    """The descriptor's MOSFET corner `corner` and its passive corner
    `passive_corner`, whose sections a deck includes in that order."""
    (mosfets,) = [
        c for c in simulation_lib.simulation_of(pdk).corners if c.name == corner
    ]
    (passives,) = [c for c in mosfets.passive_corners if c.name == passive_corner]
    return mosfets, passives


def _nominal(pdk: pdk_lib.Pdk) -> Condition:
    (condition,) = nominal.resolve(pdk)
    return condition


@dataclass(frozen=True)
class _Estimated(Condition):
    """A condition whose Monte Carlo samples deal Ledare's estimates of a
    mismatch that the PDK's models don't draw, `taken`, the choices of them
    that the compile program deals (`TakenEstimate`), as a spec check's
    samples do."""

    taken: tuple[TakenEstimate, ...] = ()


def _estimated(pdk: pdk_lib.Pdk) -> Condition:
    """The nominal condition, with Ledare's estimates of a mismatch that the
    PDK's models don't draw, which a spec check's samples deal: each taken
    as the PDK gives it."""
    nominal = _nominal(pdk)
    return _Estimated(
        **{found.name: getattr(nominal, found.name) for found in fields(nominal)},
        taken=tuple(
            TakenEstimate(name=part.name) for part in mismatch_estimates.load(pdk)
        ),
    )


def _map_samples[T, R](
    function: Callable[[T], R], cases: Sequence[T], sample: Callable[[T], Condition]
) -> list[R]:
    """`map_conditions` of `function` over `cases`, each with its Monte
    Carlo sample, but begun with each session's first sample. The workers
    take the cases in order, and a session's samples wait for the first of
    them to simulate it (`setUpModule`), so in the cases' own order most
    workers would wait: a SKY130 session holds 8 samples, and 12 workers
    would simulate two sessions at a time."""
    order = sorted(
        range(len(cases)), key=lambda k: sample(cases[k]).monte_carlo_session[1]
    )
    found = dict(zip(order, map_conditions(lambda k: function(cases[k]), order)))
    return [found[k] for k in range(len(cases))]


def _mosfet_bench(
    devices: Sequence[tuple[str, Part]], polarity: int, vdd: float
) -> Block:
    """Each device biased on its own, gate and drain at mid-supply relative to
    its source, with the drain current through a source named after it."""
    bench = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    bench.add("VDD", parts.vsource(vdd), p="vdd", n="gnd")
    bench.add("VG", parts.vsource(vdd / 2), p="g", n="gnd")
    rail = "gnd" if polarity == circuit_pb2.NMOS else "vdd"
    for name, device in devices:
        drain = f"d_{name}"
        bench.add(f"V{name}", parts.vsource(vdd / 2), p=drain, n="gnd")
        bench.add(name, device, d=drain, g="g", s=rail, b=rail)
    return bench.build("conformance", [ground("gnd")])


def _currents(
    condition: Condition, devices: Sequence[tuple[str, Part]], polarity: int
) -> dict[str, float]:
    bench = _mosfet_bench(devices, polarity, condition.vdd)
    result = _op(condition, bench)
    return {name: abs(result.scalar_i(f"V{name}")) for name, _ in devices}


def _passives(
    condition: Condition,
    resistors: Mapping[str, Part],
    capacitor: Part,
) -> tuple[dict[str, float], float]:
    """The resistance of each of `resistors` (at DC), by its name, and the
    capacitance of `capacitor` (at 1 MHz), each on its own source, at
    `condition`. The kth of `resistors` is the testbench's device R<k>,
    whose units a sample deals as "R<k>#<unit>:<parameter>" (`_dealt`)."""
    frequency = 1e6
    bench = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    for k, resistor in enumerate(resistors.values()):
        bench.add(f"VR{k}", parts.vsource(1.0), p=f"r{k}", n="gnd")
        bench.add(f"R{k}", resistor, a=f"r{k}", b="gnd", body="gnd")
    bench.add("VC", parts.vsource(0, ac=1.0), p="c", n="gnd")
    bench.add("C", capacitor, a="c", b="gnd")
    block = bench.build("conformance", [ground("gnd")])
    op, ac = _run(condition, block, [Op(), Ac(frequency, frequency, 1)])
    resistances = {
        name: 1 / abs(op.scalar_i(f"VR{k}")) for k, name in enumerate(resistors)
    }
    capacitance = abs(complex(ac.i("VC")[0])) / (2 * math.pi * frequency)
    return resistances, capacitance


def _resistors(
    pdk: pdk_lib.Pdk,
    length: pdk_lib.LengthLike = units.um(10),
    multiplier: int = 1,
) -> dict[str, Part]:
    """A resistor of each of `pdk`'s resistor classes, by the class's
    name, of its least width."""
    return {
        c.name: pdk.resistor_class(c.name).resistor(l=length, multiplier=multiplier)
        for c in pdk.descriptor.resistor_classes
    }


def _dealt_resistors(pdk: pdk_lib.Pdk) -> dict[str, Part]:
    """`_pair_and_passives`'s resistors: of each class, one of
    `_RESISTOR_LENGTH`, "R:<class>", and four in parallel,
    "R:<class>x4", whose instance tells the mismatch their number."""
    resistors = {
        f"R:{name}": part for name, part in _resistors(pdk, _RESISTOR_LENGTH).items()
    }
    return resistors | {
        f"R:{name}x4": part
        for name, part in _resistors(pdk, _RESISTOR_LENGTH, multiplier=4).items()
    }


# Devices at places, for gradients: each a name, a part and the x of its
# fingers from the cell's centre, in nm.
_Placed = Sequence[tuple[str, Part, float]]


def _polarity(part: Part) -> Polarity:
    """The polarity of MOSFET `part`."""
    assert isinstance(part, DevicePart)
    device = part.device("M", {pin: pin for pin in part.connections})
    return "pmos" if device.mosfet.polarity == circuit_pb2.PMOS else "nmos"


def _fingers(devices: _Placed) -> Block:
    """A block of `devices`, each with its drain on port d_<name>, its gate
    on g_<name>, and its source and bulk on vss for an NMOS or vdd for a
    PMOS; each device has its fingers at x nm from the cell's centre,
    along y every micrometre."""
    netlist = Netlist()
    rails: set[str] = set()
    for name, device, _ in devices:
        rail = "vss" if _polarity(device) == "nmos" else "vdd"
        rails.add(rail)
        netlist.add(name, device, d=f"d_{name}", g=f"g_{name}", s=rail, b=rail)
    # Both rails are ports, whichever polarities the devices are.
    ports = [
        inout("vss", no_connect="vss" not in rails),
        inout("vdd", no_connect="vdd" not in rails),
    ] + [inout(f"{terminal}_{name}") for name, _, _ in devices for terminal in "dg"]
    block = netlist.build("fingers", ports)
    by_name = {name: (device, x) for name, device, x in devices}
    found: list[Place] = []
    for device in block.module.netlist.devices:
        part, x = by_name[device.name]
        count = device.mosfet.fingers * device.mosfet.multiplier
        polarity = _polarity(part)
        found += [Place(device.name, polarity, x, 1000 * k) for k in range(count)]
    return replace(block, places=Places(lambda: found))


def _gate_voltages(
    condition: Condition, devices: _Placed, current: float
) -> dict[str, float]:
    """The gate voltage of each of `devices` (see `_fingers`) that carries
    `current` with its drain at half the supply: a high gain from its
    drain's voltage to its gate holds the drain there."""
    vdd = condition.vdd
    bench = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    bench.add("VDD", parts.vsource(vdd), p="vdd", n="gnd")
    bench.add("VREF", parts.vsource(vdd / 2), p="ref", n="gnd")
    connections = {"vss": "gnd", "vdd": "vdd"}
    for name, device, _ in devices:
        drain, gate = f"d_{name}", f"g_{name}"
        connections |= {drain: drain, gate: gate}
        # Into an NMOS's drain, out of a PMOS's.
        if _polarity(device) == "nmos":
            bench.add(f"I{name}", parts.isource(current), p="vdd", n=drain)
        else:
            bench.add(f"I{name}", parts.isource(current), p=drain, n="gnd")
        bench.add(f"E{name}", parts.vcvs(1e3), p=gate, n="gnd", cp=drain, cn="ref")
    bench.add("DUT", _fingers(devices), **connections)
    result = _op(condition, bench.build("conformance", [ground("gnd")]))
    return {name: result.scalar_v(f"g_{name}") for name, _, _ in devices}


def _drain_currents(condition: Condition, devices: _Placed) -> dict[str, float]:
    """The drain current of each of `devices` (see `_fingers`), its gate and
    drain at half the supply, through a source named after it."""
    vdd = condition.vdd
    bench = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    bench.add("VDD", parts.vsource(vdd), p="vdd", n="gnd")
    bench.add("VG", parts.vsource(vdd / 2), p="g", n="gnd")
    connections = {"vss": "gnd", "vdd": "vdd"}
    for name, _, _ in devices:
        drain = f"d_{name}"
        bench.add(f"V{name}", parts.vsource(vdd / 2), p=drain, n="gnd")
        connections |= {drain: drain, f"g_{name}": "g"}
    bench.add("DUT", _fingers(devices), **connections)
    result = _op(condition, bench.build("conformance", [ground("gnd")]))
    return {name: abs(result.scalar_i(f"V{name}")) for name, _, _ in devices}


def _placed(pdk: pdk_lib.Pdk) -> list[tuple[str, Part, float]]:
    """For the gradients' tests, of the core class at the sizes that
    ConformanceTest uses: two one-finger NMOS, A and B, 50 um either side of
    the centre along x, and two PMOS, C and D, alike; and on the axis an
    NMOS of four fingers, F, and one of two fingers twice, M."""
    core = pdk.device_class("core")
    length = 2 * core.min_length_nm
    finger = 4 * core.min_width_nm
    nmos = core.nmos(w=finger, l=length)
    pmos = core.pmos(w=finger, l=length)
    return [
        ("A", nmos, -50_000.0),
        ("B", nmos, 50_000.0),
        ("C", pmos, -50_000.0),
        ("D", pmos, 50_000.0),
        ("F", core.nmos(w=4 * finger, l=length, fingers=4), 0.0),
        ("M", core.nmos(w=2 * finger, l=length, fingers=2, multiplier=2), 0.0),
    ]


# How many Monte Carlo samples the test that gradients keep the mismatch
# simulates, and the gradients under which it measures them, each with the
# factors by which it scales A's and B's currents.
_SAMPLES = 2
_SAMPLE_GRADIENTS: dict[str, tuple[Gradient, dict[str, float]]] = {
    "threshold": (Gradient("threshold", "nmos", 1.0, 0.0, 0.0), {"A": 1.0, "B": 1.0}),
    "current factor": (
        Gradient("current_factor", "nmos", 1.0, 0.0, 10.0),
        {"A": 1.0005, "B": 0.9995},
    ),
}

# A simulation of the gradients' tests: what it measures, the gradient's
# name ("none" without one) and, of a Monte Carlo sample's, the sample's
# index (0 for the others).
_Run = tuple[str, str, int]


@cache
def _gradient_runs(pdk_name: str) -> dict[_Run, dict[str, float]]:
    """Every simulation of the gradients' tests, within the CPU budget: the gate
    voltages and the drain currents of `_placed`,
    without a gradient and with each polarity's of threshold (10 mV/mm
    along x) or of current factor (1 %/mm along x); and A's and B's drain
    currents in Monte Carlo samples, without a gradient and with each of
    `_SAMPLE_GRADIENTS`."""
    pdk = pdk_testing.load(pdk_name)
    devices = _placed(pdk)
    condition = _nominal(pdk)
    runs: dict[_Run, Callable[[], dict[str, float]]] = {
        ("gate voltages", "none", 0): partial(
            _gate_voltages, condition, devices, 10e-6
        ),
        ("drain currents", "none", 0): partial(_drain_currents, condition, devices),
    }
    polarities: tuple[Polarity, ...] = ("nmos", "pmos")
    for polarity in polarities:
        threshold = Gradient("threshold", polarity, 1.0, 0.0, 10.0)
        runs[("gate voltages", f"threshold {polarity}", 0)] = partial(
            _gate_voltages, replace(condition, gradient=threshold), devices, 10e-6
        )
        factor = Gradient("current_factor", polarity, 1.0, 0.0, 10.0)
        runs[("drain currents", f"current factor {polarity}", 0)] = partial(
            _drain_currents, replace(condition, gradient=factor), devices
        )
    for k, sample in enumerate(_monte_carlo_conditions(condition, _SAMPLES)):
        runs[("sample", "none", k)] = partial(_drain_currents, sample, devices[:2])
        for name, (gradient, _) in _SAMPLE_GRADIENTS.items():
            runs[("sample", name, k)] = partial(
                _drain_currents, replace(sample, gradient=gradient), devices[:2]
            )
    names = list(runs)
    return dict(zip(names, map_conditions(lambda name: runs[name](), names)))


# How many Monte Carlo samples the test that the dealt mismatch varies as
# the PDK's models do simulates each way: two samples of 64 hold the ratio
# of their populations' spreads to within a factor of 1.53 of theirs at
# 99.9 % (ledare/spec/sampling_error.py), which excludes a copy that
# doubles or halves the models' spread for all but 1.7 % of draws, and
# passes one that multiplies it by 1.5 about half the time. Twice as many
# would hold it to 1.34, in twice the sessions.
_DEALT_SAMPLES = 64

_NORMAL = statistics.NormalDist()


def _dealt(seed: int, units: Sequence[str]) -> float:
    """The standard normal value that Monte Carlo sample `seed` deals a
    device of `units`, each "<path of instances>#<index>:<parameter>", as
    the deck compiler deals it (ledare/toolbox/ngspice/compile/mismatch.rs), computed
    here, the test's own, as ledare/sim/mismatch.py did until step 8 of
    proposals/done/measurement_api.md: each unit's value the inverse normal of a
    52-bit uniform value, half a step from either end, of a BLAKE2b hash of
    the seed and the unit; and the device's their sum over the square root
    of their number, to the 12 significant digits that the deck writes."""
    values = []
    for unit in units:
        digest = hashlib.blake2b(f"{seed}\0{unit}".encode(), digest_size=8).digest()
        bits = int.from_bytes(digest, "big") >> 12
        values.append(_NORMAL.inv_cdf((bits + 0.5) / 2**52))
    return float(f"{math.fsum(values) / math.sqrt(len(units)):.12g}")


# The length of `_pair_and_passives`'s resistor, of its class's least
# width.
_RESISTOR_LENGTH = units.um(10)


def _pair_and_passives(
    condition: Condition, dealt: bool, pdk: pdk_lib.Pdk
) -> dict[str, float]:
    """In a Monte Carlo sample, the drain currents of two one-finger NMOS,
    A and B, and of two PMOS, C and D, the resistance of each of
    `_dealt_resistors`, by its name, and the capacitance of a capacitor, C,
    with the mismatch dealt by Ledare or, without `dealt`, drawn by the
    PDK's models (ngspice's agauss, in the netlist's order); and the
    sample's seed, "seed"."""
    core = pdk.device_class("core")
    nmos = core.nmos(w=4 * core.min_width_nm, l=2 * core.min_length_nm)
    pmos = core.pmos(w=4 * core.min_width_nm, l=2 * core.min_length_nm)
    pair = _mosfet_bench([("A", nmos), ("B", nmos)], circuit_pb2.NMOS, condition.vdd)
    pmos_pair = _mosfet_bench(
        [("C", pmos), ("D", pmos)], circuit_pb2.PMOS, condition.vdd
    )
    capacitor_class = pdk.capacitor_class("mim")
    side = capacitor_class.descriptor.min_width_nm
    capacitor = capacitor_class.capacitor(w=side, l=side)
    at = condition if dealt else _drawn(condition)
    result = _op(at, pair)
    found = {name: abs(result.scalar_i(f"V{name}")) for name in "AB"}
    result = _op(at, pmos_pair)
    found |= {f"P{name}": abs(result.scalar_i(f"V{name}")) for name in "CD"}
    resistances, found["C"] = _passives(at, _dealt_resistors(pdk), capacitor)
    return found | resistances | {"seed": float(condition.sample)}


def _drawn(condition: Condition) -> Condition:
    """`condition`, a Monte Carlo sample's, with its mismatch drawn by the
    PDK's models' own agauss, in the netlist's order, not dealt by Ledare:
    the deck compiler deals a sample's mismatch wherever it has mismatch
    (`Condition.mismatch`), so the sample has process variation alone, of
    a copy of the simulator's configuration whose parameters of process
    (`Simulation.process_params`) are those that draw its mismatch and its
    process, in that order, as a sample's of both draw them; its deck is
    the same as of the sample but for the dealing. And on a PDK whose
    subcircuits take the scale of Ledare's estimate of each finger's
    stress, by its configuration without it (`Simulation.stress_subcircuits`),
    as no read-back of what ngspice simulated can tell those draws from the
    stress, which these benches' schematic instances, without sa and sb,
    take none of (ledare/toolbox/ngspice/compile/readback.rs). The models that it
    simulates with are the PDK's, and its netlist the same."""
    simulation = simulation_pb2.Simulation()
    simulation.CopyFrom(simulation_lib.simulation_of(condition.pdk))
    params = [
        *(simulation.mismatch_params if condition.mismatch else ()),
        *(simulation.process_params if condition.process else ()),
    ]
    drawing = [simulation_pb2.Param(name=p.name, value=p.value) for p in params]
    del simulation.process_params[:]
    simulation.process_params.extend(drawing)
    simulation.ClearField("stress_subcircuits")
    return replace(
        condition,
        pdk=simulation_lib.with_simulation(condition.pdk, simulation),
        mismatch=False,
        process=True,
    )


@cache
def _dealt_runs(pdk_name: str) -> dict[bool, list[dict[str, float]]]:
    """`_pair_and_passives` in `_DEALT_SAMPLES` samples, dealt and not, with
    Ledare's estimates of a mismatch that the models don't draw, which
    only the dealt ones deal."""
    pdk = pdk_testing.load(pdk_name)
    samples = _monte_carlo_conditions(_estimated(pdk), _DEALT_SAMPLES)
    cases = [(dealt, sample) for dealt in (True, False) for sample in samples]
    measured = _map_samples(
        lambda c: _pair_and_passives(c[1], c[0], pdk), cases, lambda c: c[1]
    )
    runs: dict[bool, list[dict[str, float]]] = {True: [], False: []}
    for (dealt, _), values in zip(cases, measured):
        runs[dealt].append(values)
    return runs


# How many Monte Carlo samples the test that a device varies as its fingers
# do simulates: one of SKY130's sessions.
_FINGER_SAMPLES = 8


@cache
def _finger_runs(
    pdk_name: str,
) -> tuple[list[dict[str, float]], list[dict[str, float]]]:
    """In `_FINGER_SAMPLES` samples, how much the drain currents of the
    devices of `_placed` that have several fingers, F and M, move from the
    nominal ones, as fractions: written whole, and a finger at a time,
    under a threshold gradient of size 0."""
    pdk = pdk_testing.load(pdk_name)
    devices = [d for d in _placed(pdk) if d[0] in ("F", "M")]
    condition = _nominal(pdk)
    nominal = _drain_currents(condition, devices)
    split = Gradient("threshold", "nmos", 1.0, 0.0, 0.0)
    samples = _monte_carlo_conditions(condition, _FINGER_SAMPLES)
    cases = [(sample, gradient) for gradient in (None, split) for sample in samples]
    measured = _map_samples(
        lambda c: _drain_currents(replace(c[0], gradient=c[1]), devices),
        cases,
        lambda c: c[0],
    )
    moved = [{n: m[n] / nominal[n] - 1 for n in m} for m in measured]
    return moved[: len(samples)], moved[len(samples) :]


# How many Monte Carlo samples the test that mismatch scales with parallel
# devices simulates: of 64 each, the interval of two spreads' ratio at
# 99.9 % (ledare/spec/sampling_error.py) excludes twice, the mistake
# that the test guards against (parallel devices that vary as one of
# them), for all but 1.7 % of draws; of 24, it reached 2.06.
_PARALLEL_SAMPLES = 64


def _relative_spread(values: Sequence[float]) -> Estimate:
    """The standard deviation of `values` over their mean, with its
    bounds: a fraction, of values whose unit is the same."""
    samples = [Quantity(value=value, unit="1") for value in values]
    return sigma(samples) / statistics.fmean(values)


def _finger_current(
    condition: Condition,
    pdk: pdk_lib.Pdk,
    polarity: int,
    cell: str,
    sa_nm: int = 0,
    nrs: float = 0,
    gate: float = 0.5,
    drain_v: float | None = None,
    stress_scale: float = 0.0,
) -> float:
    """The drain current of a finger of MOSFET `cell`, as an extracted
    netlist writes it, 4 times its class's least width wide and twice its
    least length long, with its sa and sb `sa_nm` in the netlists' unit of
    length, or none where `sa_nm` is 0, and `nrs` squares on its source;
    its gate `gate` of the supply from its source, and its drain `drain_v`
    volts from it, or half the supply where None; on a PDK whose
    subcircuits take Ledare's estimate of its stress, at `stress_scale`,
    which the netlister writes on its instance, as a spec check gives an
    extracted finger (`Block.stress_scale`): 0, the models without it, by
    default, as the netlister refuses an extracted finger without one."""
    core = pdk.device_class("core")
    simulation = simulation_lib.simulation_of(pdk)
    cards = simulation_lib.cards_of(pdk)
    unit = 1e-9 / cards.length_unit_m
    w, l = 4 * core.min_width_nm * unit, 2 * core.min_length_nm * unit
    lengths = f" sa={sa_nm * unit:.6g} sb={sa_nm * unit:.6g}" if sa_nm else ""
    squares = f" nrs={nrs:.6g}" if nrs else ""
    prefix = "M" if cards.mosfet_form == card_format_pb2.CardFormat.MODEL else "X"
    spice = (
        ".subckt finger d g s b\n"
        f"{prefix}0 d g s b {cell} w={w:.6g} l={l:.6g}{lengths}{squares}\n"
        ".ends\n"
    )
    module = circuit_pb2.Module(
        name="finger",
        kind=circuit_pb2.Module.MANUFACTURABLE,
        ports=[
            circuit_pb2.Port(name=name, direction=circuit_pb2.Port.INOUT)
            for name in "dgsb"
        ],
        cards=cards_testing.cards(spice),
    )
    takes = simulation.HasField("stress_subcircuits")
    finger = Block(
        circuit_pb2.Package(top="finger", modules=[module]),
        stress_scale=stress_scale if takes else None,
    )
    vdd = condition.vdd
    drain = vdd / 2 if drain_v is None else drain_v
    nmos = polarity == circuit_pb2.NMOS
    rail = "gnd" if nmos else "vdd"
    bench = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    bench.add("VDD", parts.vsource(vdd), p="vdd", n="gnd")
    bench.add(
        "VG", parts.vsource(gate * vdd if nmos else vdd - gate * vdd), p="g", n="gnd"
    )
    bench.add("VD", parts.vsource(drain if nmos else vdd - drain), p="d", n="gnd")
    bench.add("DUT", finger, d="d", g="g", s=rail, b=rail)
    result = _op(condition, bench.build("conformance", [ground("gnd")]))
    return abs(result.scalar_i("VD"))


def _outputs(
    request: request_pb2.SessionRequest,
    root: Path,
    ngspice: str,
    environment: Mapping[str, str],
) -> dict[str, bytes]:
    """Each plot of `request`'s session, solved with the models in `root`,
    its Arrow file's bytes, which the solve program writes the same of the
    same values, by its output's name; and under `kernel.SESSION` the
    session's protobuf without the request's digest, its listings' devices
    and its read-backs' records; in a directory of its own, which nothing
    else writes, removed once read."""
    with tempfile.TemporaryDirectory(prefix="conformance-test-") as directory:
        written = Path(directory) / "session"
        result = kernel.solve(
            request.SerializeToString(deterministic=True),
            session_testing.plots(request),
            root,
            ngspice,
            environment,
            timeout=300,
            directory=written,
        )
        found = {
            output.name: (written / output.result).read_bytes()
            for output in request.outputs
            if output.kind == request_pb2.Output.PLOT
        }
    result.ClearField("request_digest")
    found[kernel.SESSION] = result.SerializeToString(deterministic=True)
    return found


# The directory of a temporary model root that holds the files by which a
# deck loads a section from its library, each `.lib <library> <section>`
# (`_libraries_root`).
_LIBRARIES = "ledare_libraries"


def _libraries_root(
    root: Path, libraries: Sequence[tuple[str, str]], directory: Path
) -> Path:
    """A model root in `directory` of `root`'s files, by symbolic links, and
    a file of each of `libraries`, `<library> <section>`, in `_LIBRARIES`,
    `<index>.spice`, which loads the section from `root`'s library by
    `.lib`. A deck includes each such file as the compiler includes a model
    file, relative to the model root: the solve program runs no deck of a
    `.lib` card nor of an include of a file outside the model root
    (ledare/toolbox/ngspice/solver/commands.rs), and doesn't read what a deck
    includes, which ngspice reads as the deck's own lines."""
    for entry in root.iterdir():
        (directory / entry.name).symlink_to(entry)
    (directory / _LIBRARIES).mkdir()
    for index, (library, section) in enumerate(libraries):
        (directory / _LIBRARIES / f"{index}.spice").write_text(
            f'.lib "{root / library}" {section}\n'
        )
    return directory


class ConformanceTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_testing.load(PDK)
        self.core = self.pdk.device_class("core")
        self.length = 2 * self.core.min_length_nm
        self.finger = 4 * self.core.min_width_nm

    def test_fingers_match_parallel_devices(self) -> None:
        devices: list[tuple[str, Part]] = []
        for fingers in (2, 4):
            total = fingers * self.finger
            devices.append(
                (f"F{fingers}", self.core.nmos(w=total, l=self.length, fingers=fingers))
            )
            devices.append(
                (
                    f"M{fingers}",
                    self.core.nmos(w=self.finger, l=self.length, multiplier=fingers),
                )
            )
        currents = _currents(_nominal(self.pdk), devices, circuit_pb2.NMOS)
        for fingers in (2, 4):
            ratio = currents[f"F{fingers}"] / currents[f"M{fingers}"]
            with self.subTest(fingers=fingers):
                self.assertAlmostEqual(ratio, 1, delta=0.1)

    def test_a_transistor_is_binned_by_its_fingers(self) -> None:
        """Two fingers, each as wide as the widest that the core NMOS's
        bins hold, twice that in all, simulate as two devices of one
        finger, as ngspice bins each finger (model_bins_extraction.py); a
        finger a grid step wider is in no bin, where ngspice finds no
        model."""
        cell = self.core.descriptor.nmos.cell
        (bins,) = [c for c in model_bins.load(self.pdk).cells if c.cell == cell]
        widest = max(b.max_width_nm for b in bins.bins)
        finger = widest - widest % self.pdk.grid_nm
        devices: list[tuple[str, Part]] = [
            ("F", self.core.nmos(w=2 * finger, l=self.length, fingers=2)),
            ("M", self.core.nmos(w=finger, l=self.length, multiplier=2)),
        ]
        # On sky130A, whose descriptor writes each finger as a device, F's
        # and M's netlists are the same, a device of one finger with m=2, so
        # the ratio holds there by construction: that ngspice divides w by
        # nf is gf180mcuD's claim. On both, the wider finger shows that the
        # bins end where ngspice stops finding a model.
        currents = _currents(_nominal(self.pdk), devices, circuit_pb2.NMOS)
        self.assertAlmostEqual(currents["F"] / currents["M"], 1, delta=0.01)
        wider = self.core.nmos(w=finger + self.pdk.grid_nm, l=self.length)
        with self.assertRaisesRegex(SimulationError, "could not find a (valid )?model"):
            _currents(_nominal(self.pdk), [("W", wider)], circuit_pb2.NMOS)

    def test_mismatch_present_and_reproducible(self) -> None:
        pair = [
            (name, self.core.nmos(w=self.finger, l=self.length)) for name in ("A", "B")
        ]
        without = _currents(_nominal(self.pdk), pair, circuit_pb2.NMOS)
        self.assertEqual(without["A"], without["B"])
        samples = _monte_carlo_conditions(_nominal(self.pdk), 3)
        first = map_conditions(lambda c: _currents(c, pair, circuit_pb2.NMOS), samples)
        self.assertTrue(all(s["A"] != s["B"] for s in first))
        self.assertEqual(len({s["A"] for s in first}), 3)

    def test_mismatch_scales_with_parallel_devices(self) -> None:
        """Four parallel devices vary like one device of four times the area.
        Their spreads are independent, as each device is dealt its own
        values and the samples draw no process variation."""
        devices = [
            ("WIDE", self.core.nmos(w=4 * self.finger, l=self.length)),
            ("PARALLEL", self.core.nmos(w=self.finger, l=self.length, multiplier=4)),
            (
                "FINGERS",
                self.core.nmos(w=4 * self.finger, l=self.length, fingers=4),
            ),
        ]
        samples = _monte_carlo_conditions(_nominal(self.pdk), _PARALLEL_SAMPLES)
        measured = _map_samples(
            lambda c: _currents(c, devices, circuit_pb2.NMOS), samples, lambda c: c
        )
        spreads = {
            name: _relative_spread([m[name] for m in measured])
            for name in ("WIDE", "PARALLEL", "FINGERS")
        }
        wide = spreads["WIDE"]
        for name in ("PARALLEL", "FINGERS"):
            with self.subTest(name=name):
                assert_sigma(spreads[name], wide.estimate, of=wide.samples)

    def test_corners_order_currents(self) -> None:
        devices = {
            "n": [("N", self.core.nmos(w=self.finger, l=self.length))],
            "p": [("P", self.core.pmos(w=self.finger, l=self.length))],
        }
        cases = [
            (condition, kind, polarity)
            for condition in corners().resolve(self.pdk)
            for kind, polarity in (("n", circuit_pb2.NMOS), ("p", circuit_pb2.PMOS))
        ]

        def measured(case: tuple[Condition, str, int]) -> float:
            condition, kind, polarity = case
            ((name, _),) = devices[kind]
            return _currents(condition, devices[kind], polarity)[name]

        current = {
            (condition.corner, kind): value
            for (condition, kind, _), value in zip(
                cases, map_conditions(measured, cases)
            )
        }
        for kind in ("n", "p"):
            with self.subTest(kind=kind):
                self.assertGreater(current[("ff", kind)], current[("tt", kind)])
                self.assertGreater(current[("tt", kind)], current[("ss", kind)])
        # The first letter of a mixed corner is the NMOS.
        self.assertGreater(current[("fs", "n")], current[("tt", "n")])
        self.assertLess(current[("fs", "p")], current[("tt", "p")])
        self.assertLess(current[("sf", "n")], current[("tt", "n")])
        self.assertGreater(current[("sf", "p")], current[("tt", "p")])

    def test_passives_are_typical_at_every_corner_and_match_estimates(self) -> None:
        """A resistor of each class and a capacitor are the same at every
        MOSFET corner, and at typical match what their descriptors'
        estimates give, a resistor's by its sheet and end resistances at
        its class's least width."""
        resistors = _resistors(self.pdk)
        capacitor_class = self.pdk.capacitor_class("mim")
        side = 4 * capacitor_class.descriptor.min_width_nm
        capacitor = capacitor_class.capacitor(w=side, l=side)
        conditions = list(corners().resolve(self.pdk))
        measured = map_conditions(
            lambda c: _passives(c, resistors, capacitor), conditions
        )
        values = {c.corner: value for c, value in zip(conditions, measured)}
        typical_r, typical_c = values["tt"]
        for corner, (resistances, capacitance) in values.items():
            for name, resistance in resistances.items():
                with self.subTest(corner=corner, resistor=name):
                    self.assertAlmostEqual(resistance / typical_r[name], 1, delta=1e-3)
            with self.subTest(corner=corner):
                self.assertAlmostEqual(capacitance / typical_c, 1, delta=1e-3)
        for name in resistors:
            d = self.pdk.resistor_class(name).descriptor
            width = d.fixed_width_nm or d.min_width_nm
            estimate_r = value_in(
                d.sheet_resistance, "ohm/sq"
            ) * 10_000 / width + value_in(d.end_resistance, "ohm")
            with self.subTest(resistor=name):
                self.assertAlmostEqual(typical_r[name] / estimate_r, 1, delta=0.1)
        estimate_c = (
            value_in(capacitor_class.descriptor.density, "fF/um^2")
            * (side / 1000) ** 2
            * 1e-15
        )
        self.assertAlmostEqual(typical_c / estimate_c, 1, delta=0.1)

    def test_passive_corners_move_resistance_and_capacitance_as_named(
        self,
    ) -> None:
        """At every MOSFET corner, each passive corner's resistors, one of
        each class, and capacitor are above or below their typical values
        as its two letters say, the resistance's first: "hl" a higher
        resistance and a lower capacitance; and each passive corner's are
        the same, to the bit, at every MOSFET corner, so that no MOSFET
        corner's entry for a passive corner names another's sections."""
        resistors = _resistors(self.pdk)
        capacitor_class = self.pdk.capacitor_class("mim")
        side = 4 * capacitor_class.descriptor.min_width_nm
        capacitor = capacitor_class.capacitor(w=side, l=side)
        conditions = list((corners() * passive_corners()).resolve(self.pdk))
        measured = map_conditions(
            lambda c: _passives(c, resistors, capacitor), conditions
        )
        values = {
            (c.corner, c.passive_corner): value
            for c, value in zip(conditions, measured)
        }
        for (corner, name), (resistances, capacitance) in values.items():
            typical_r, typical_c = values[(corner, TYPICAL_PASSIVE_CORNER)]
            checked = [
                (name[0], f"resistor {r}", resistances[r], typical_r[r])
                for r in resistors
            ]
            checked.append((name[1], "capacitor", capacitance, typical_c))
            for letter, device, value, typical in checked:
                with self.subTest(corner=corner, passive_corner=name, device=device):
                    if letter == "h":
                        self.assertGreater(value / typical, 1.01)
                    elif letter == "l":
                        self.assertLess(value / typical, 0.99)
                    else:
                        self.assertEqual(value, typical)
            with self.subTest(corner=corner, passive_corner=name):
                self.assertEqual((resistances, capacitance), values[("tt", name)])

    def test_passive_corners_leave_the_mosfets_as_they_are(self) -> None:
        """A circuit of each device class's NMOS and PMOS, with an ideal
        resistor and an ideal capacitor, simulates the same, to the bit, at
        every passive corner of every MOSFET corner: no MOSFET's model
        reads a passive corner's parameters, so its deck takes the typical
        passive corner's sections (ledare/toolbox/ngspice/compile/deck.rs,
        `pdk_passives`), which
        this checks by simulating its deck with each passive corner's
        sections in their place. A PDK whose MOSFETs read them fails here."""
        pdk = self.pdk
        vdd = _nominal(pdk).vdd
        bench = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        bench.add("VDD", parts.vsource(vdd), p="vdd", n="gnd")
        bench.add("VG", parts.vsource(vdd / 2, ac=1.0), p="g", n="gnd")
        for device_class in pdk.descriptor.device_classes:
            cell = pdk.device_class(device_class.name)
            size = {"w": 4 * cell.min_width_nm, "l": 2 * cell.min_length_nm}
            for polarity, part, rail in (
                ("N", cell.nmos(**size), "gnd"),
                ("P", cell.pmos(**size), "vdd"),
            ):
                name = f"{polarity}{device_class.name}"
                bench.add(f"V{name}", parts.vsource(vdd / 2), p=f"d_{name}", n="gnd")
                bench.add(name, part, d=f"d_{name}", g="g", s=rail, b=rail)
        bench.add("VR", parts.vsource(1.0), p="r", n="gnd")
        bench.add("R", parts.resistor(10e3), a="r", b="gnd")
        bench.add("C", parts.capacitor(1e-12), a="g", b="gnd")
        block = bench.build("conformance", [ground("gnd")])
        analyses: list[Analysis] = [Op(), Ac(1e6, 1e6, 1)]
        ngspice, environment = kernel.ngspice()
        cases: list[tuple[str, str, request_pb2.SessionRequest]] = []
        for condition in (corners() * passive_corners()).resolve(pdk):
            corner, name = condition.corner, condition.passive_corner
            request = _alone(condition, block, analyses).request
            typical = _alone(
                replace(condition, passive_corner=TYPICAL_PASSIVE_CORNER),
                block,
                analyses,
            ).request
            with self.subTest(corner=corner, passive_corner=name):
                self.assertEqual(request, typical)
            # The same deck with this passive corner's sections in place of
            # the typical one's.
            lines = {
                passive: "".join(
                    f'.include "{session_testing.MODELS}/'
                    f'{section_files.section_file(s.file, s.section)}"\n'
                    for s in _corner_sections(pdk, corner, passive)[1].libs
                )
                for passive in (TYPICAL_PASSIVE_CORNER, name)
            }
            self.assertEqual(request.deck.count(lines[TYPICAL_PASSIVE_CORNER]), 1)
            forced = request_pb2.SessionRequest()
            forced.CopyFrom(request)
            forced.deck = forced.deck.replace(
                lines[TYPICAL_PASSIVE_CORNER], lines[name]
            )
            cases.append((corner, name, forced))

        def simulated(
            case: tuple[str, str, request_pb2.SessionRequest],
        ) -> dict[str, bytes]:
            return _outputs(case[2], pdk_lib.models_root(pdk), ngspice, environment)

        results = {
            (corner, name): result
            for (corner, name, _), result in zip(
                cases, map_conditions(simulated, cases)
            )
        }
        self.assertEqual({name for _, name in results}, set(ALL_PASSIVE_CORNERS))
        for (corner, name), result in results.items():
            with self.subTest(corner=corner, passive_corner=name):
                self.assertEqual(result, results[(corner, TYPICAL_PASSIVE_CORNER)])

    def test_passive_corners_by_kind_match_full_sections(self) -> None:
        """For a resistor-only circuit (every MOSFET class + every PDK resistor
        class, no PDK capacitors) and a capacitor-only circuit (every MOSFET
        class + every PDK capacitor class, no PDK resistors), any passive-corner
        substitution declared via `LibSection.only_for` compiles equivalent
        corners to identical requests and simulates to the exact same bits as
        including the corner's raw un-substituted passive sections."""
        pdk = self.pdk
        facts = pdk_lib.simulator_facts_of(pdk)
        vdd = _nominal(pdk).vdd
        analyses: list[Analysis] = [Op(), Ac(1e6, 1e6, 1)]
        ngspice, environment = kernel.ngspice()

        def include_lines(sections: Sequence[simulation_pb2.LibSection]) -> str:
            return "".join(
                f'.include "{session_testing.MODELS}/'
                f'{section_files.section_file(s.file, s.section)}"\n'
                for s in sections
            )

        def effective_sections(
            corner: str, name: str, absent: int
        ) -> list[simulation_pb2.LibSection]:
            passives = list(_corner_sections(pdk, corner, name)[1].libs)
            if not any(s.only_for == absent for s in passives):
                return passives
            typical = list(
                _corner_sections(pdk, corner, TYPICAL_PASSIVE_CORNER)[1].libs
            )
            replacement = [s for s in typical if s.only_for == absent]
            out: list[simulation_pb2.LibSection] = []
            inserted = False
            for s in passives:
                if s.only_for == absent:
                    if not inserted:
                        out.extend(replacement)
                        inserted = True
                else:
                    out.append(s)
            return out

        def make_bench(kind: str) -> Block:
            bench = Netlist(kind=circuit_pb2.Module.TESTBENCH)
            bench.add("VDD", parts.vsource(vdd), p="vdd", n="gnd")
            bench.add("VG", parts.vsource(vdd / 2, ac=1.0), p="g", n="gnd")
            for device_class in pdk.descriptor.device_classes:
                cell = pdk.device_class(device_class.name)
                size = {"w": 4 * cell.min_width_nm, "l": 2 * cell.min_length_nm}
                for polarity, part, rail in (
                    ("N", cell.nmos(**size), "gnd"),
                    ("P", cell.pmos(**size), "vdd"),
                ):
                    dev_name = f"{polarity}{device_class.name}"
                    bench.add(
                        f"V{dev_name}",
                        parts.vsource(vdd / 2),
                        p=f"d_{dev_name}",
                        n="gnd",
                    )
                    bench.add(dev_name, part, d=f"d_{dev_name}", g="g", s=rail, b=rail)
            if kind == "resistors":
                for k, resistor in enumerate(_resistors(pdk).values()):
                    bench.add(f"VR{k}", parts.vsource(1.0), p=f"r{k}", n="gnd")
                    bench.add(f"R{k}", resistor, a=f"r{k}", b="gnd", body="gnd")
            else:
                for k, cap_class in enumerate(pdk.descriptor.capacitor_classes):
                    side = 4 * cap_class.min_width_nm
                    cap = pdk.capacitor_class(cap_class.name).capacitor(w=side, l=side)
                    bench.add(f"VC{k}", parts.vsource(0, ac=1.0), p=f"c{k}", n="gnd")
                    bench.add(f"C{k}", cap, a=f"c{k}", b="gnd")
            return bench.build("conformance", [ground("gnd")])

        for kind, absent in (
            ("resistors", simulation_pb2.PASSIVE_KIND_CAPACITOR),
            ("capacitors", simulation_pb2.PASSIVE_KIND_RESISTOR),
        ):
            block = make_bench(kind)
            requests: dict[tuple[str, str], request_pb2.SessionRequest] = {}
            to_simulate: list[
                tuple[str, str, request_pb2.SessionRequest, request_pb2.SessionRequest]
            ] = []
            for condition in (corners() * passive_corners()).resolve(pdk):
                corner, name = condition.corner, condition.passive_corner
                request = _alone(condition, block, analyses).request
                requests[(corner, name)] = request
                eff = include_lines(effective_sections(corner, name, absent))
                full = include_lines(_corner_sections(pdk, corner, name)[1].libs)
                with self.subTest(kind=kind, corner=corner, passive_corner=name):
                    self.assertEqual(request.deck.count(eff), 1)
                if eff != full:
                    forced = request_pb2.SessionRequest()
                    forced.CopyFrom(request)
                    forced.deck = forced.deck.replace(eff, full)
                    to_simulate.append((corner, name, request, forced))

            for facts_corner in facts.corners:
                groups = (
                    facts_corner.resistor_only_groups
                    if kind == "resistors"
                    else facts_corner.capacitor_only_groups
                )
                for group in groups:
                    first = requests[(facts_corner.name, group.passive_corners[0])]
                    for member in group.passive_corners[1:]:
                        with self.subTest(
                            kind=kind, corner=facts_corner.name, member=member
                        ):
                            self.assertEqual(
                                requests[(facts_corner.name, member)], first
                            )

            if to_simulate:
                # Simulate each distinct substituted request once, plus each
                # forced raw request, and verify bit-exact agreement.
                unique_sub: dict[bytes, request_pb2.SessionRequest] = {}
                for _, _, req, _ in to_simulate:
                    unique_sub[req.SerializeToString()] = req
                sub_items = list(unique_sub.items())
                sub_out = dict(
                    zip(
                        (k for k, _ in sub_items),
                        map_conditions(
                            lambda item: _outputs(
                                item[1], pdk_lib.models_root(pdk), ngspice, environment
                            ),
                            sub_items,
                        ),
                    )
                )
                forced_out = map_conditions(
                    lambda item: _outputs(
                        item[3], pdk_lib.models_root(pdk), ngspice, environment
                    ),
                    to_simulate,
                )
                for (corner, name, req, _), got in zip(to_simulate, forced_out):
                    with self.subTest(kind=kind, corner=corner, passive_corner=name):
                        self.assertEqual(got, sub_out[req.SerializeToString()])

    def test_threshold_gradient_shifts_gate_voltages(self) -> None:
        """Two fingers 100 um apart along x, each carrying one current with
        its drain at one voltage, differ in gate voltage by the gradient
        times their distance, 1 mV at 10 mV/mm: |Vth| rises along it, so
        the NMOS further along needs a higher gate voltage, the PMOS a lower
        one. The other polarity's gradient moves neither."""
        runs = _gradient_runs(self.pdk.name)
        without = runs[("gate voltages", "none", 0)]
        self.assertAlmostEqual(without["A"], without["B"], delta=1e-9)
        self.assertAlmostEqual(without["C"], without["D"], delta=1e-9)
        for gradient, moved, still, sign in (
            ("nmos", "AB", "CD", 1.0),
            ("pmos", "CD", "AB", -1.0),
        ):
            shifted = runs[("gate voltages", f"threshold {gradient}", 0)]
            with self.subTest(gradient=gradient):
                first, second = moved
                self.assertAlmostEqual(
                    shifted[first] - without[first], -sign * 0.5e-3, delta=1e-6
                )
                self.assertAlmostEqual(
                    shifted[second] - without[second], sign * 0.5e-3, delta=1e-6
                )
                for name in still:
                    self.assertAlmostEqual(shifted[name], without[name], delta=1e-9)

    def test_current_factor_gradient_scales_currents(self) -> None:
        """At the same terminal voltages, a finger's current falls by the
        gradient times its place: by 0.05 % 50 um along x at 1 %/mm, and
        rises by as much 50 um the other way. The other polarity's
        gradient changes neither."""
        runs = _gradient_runs(self.pdk.name)
        without = runs[("drain currents", "none", 0)]
        for gradient, moved, still in (("nmos", "AB", "CD"), ("pmos", "CD", "AB")):
            shifted = runs[("drain currents", f"current factor {gradient}", 0)]
            with self.subTest(gradient=gradient):
                first, second = moved
                self.assertAlmostEqual(
                    shifted[first] / without[first], 1.0005, delta=1e-9
                )
                self.assertAlmostEqual(
                    shifted[second] / without[second], 0.9995, delta=1e-9
                )
                for name in still:
                    self.assertAlmostEqual(shifted[name] / without[name], 1, delta=1e-9)

    def test_a_device_a_finger_at_a_time_is_the_device(self) -> None:
        """Under a gradient, a schematic's MOSFETs are written a finger at a
        time, each with its share of the junctions; on the axis, which a
        gradient along x leaves as it is, they carry the current of the
        device written whole."""
        runs = _gradient_runs(self.pdk.name)
        whole = runs[("drain currents", "none", 0)]
        split = runs[("drain currents", "current factor nmos", 0)]
        for name in ("F", "M"):
            with self.subTest(device=name):
                self.assertAlmostEqual(split[name] / whole[name], 1, delta=1e-6)

    def test_gradients_leave_monte_carlo_samples_as_they_are(self) -> None:
        """Of one-finger devices, which a gradient doesn't split, sources
        of 0 V at the gates leave each one's random mismatch as it was, and
        a current-factor gradient scales a sample's currents as it scales
        the nominal ones: neither names anything inside the PDK's
        subcircuits, nor the parameter that counts parallel devices for the
        mismatch. (A device of several fingers, split under a gradient,
        draws a mismatch per finger, which moves it alike to first order;
        see test_a_sample_varies_a_device_as_its_fingers.)"""
        runs = _gradient_runs(self.pdk.name)
        for k in range(_SAMPLES):
            plain = runs[("sample", "none", k)]
            for name, (_, expected) in _SAMPLE_GRADIENTS.items():
                shifted = runs[("sample", name, k)]
                with self.subTest(sample=k, gradient=name):
                    self.assertNotAlmostEqual(plain["A"] / plain["B"], 1, delta=1e-4)
                    for device in ("A", "B"):
                        self.assertAlmostEqual(
                            shifted[device] / plain[device],
                            expected[device],
                            delta=1e-9,
                        )

    def test_a_samples_mismatch_is_dealt_by_ledare_alone(self) -> None:
        """Every cell of the descriptor's classes, each device class's NMOS
        and PMOS, each resistor's and capacitor's, takes its mismatch from
        its instance, Ledare's estimate's too, or has none: a sample
        simulated with another of ngspice's seeds gives the same results, to
        the bit. (The cells that Magic extracts capacitors as, which only an
        extracted netlist has, the copy of the models checks draw
        nothing.)"""
        pdk = self.pdk
        (sample,) = _monte_carlo_conditions(_estimated(pdk), 1)
        ngspice, environment = kernel.ngspice()
        benches: list[tuple[str, Block, list[Analysis]]] = []
        for device_class in pdk.descriptor.device_classes:
            cell = pdk.device_class(device_class.name)
            size = {"w": 4 * cell.min_width_nm, "l": 2 * cell.min_length_nm}
            for name, part, polarity in (
                ("N", cell.nmos(**size), circuit_pb2.NMOS),
                ("P", cell.pmos(**size), circuit_pb2.PMOS),
            ):
                bench = _mosfet_bench([(name, part)], polarity, sample.vdd)
                benches.append((f"{device_class.name} {name}", bench, [Op()]))
        for resistor_class in pdk.descriptor.resistor_classes:
            resistor = pdk.resistor_class(resistor_class.name).resistor(l=units.um(10))
            bench = Netlist(kind=circuit_pb2.Module.TESTBENCH)
            bench.add("VR", parts.vsource(1.0), p="r", n="gnd")
            bench.add("R", resistor, a="r", b="gnd", body="gnd")
            block = bench.build("conformance", [ground("gnd")])
            benches.append((resistor_class.name, block, [Op()]))
        for capacitor_class in pdk.descriptor.capacitor_classes:
            side = capacitor_class.min_width_nm
            capacitor = pdk.capacitor_class(capacitor_class.name).capacitor(
                w=side, l=side
            )
            bench = Netlist(kind=circuit_pb2.Module.TESTBENCH)
            bench.add("VC", parts.vsource(0, ac=1.0), p="c", n="gnd")
            bench.add("C", capacitor, a="c", b="gnd")
            block = bench.build("conformance", [ground("gnd")])
            benches.append((capacitor_class.name, block, [Ac(1e6, 1e6, 1)]))
        alone = [_alone(sample, bench, analyses) for _, bench, analyses in benches]
        self.assertTrue(all(a.member.set == "mismatch" for a in alone))
        requests = [a.request for a in alone]
        others = [type(request)() for request in requests]
        for request, other in zip(requests, others):
            other.CopyFrom(request)
            other.deck = request.deck.replace("setseed 1\n", "setseed 1001\n")

        def simulated(
            request: request_pb2.SessionRequest,
        ) -> dict[str, bytes] | kernel.SimulationError:
            # A cell that fails to simulate fails its own subtest.
            try:
                return _outputs(
                    request, pdk_lib.mismatch_root(pdk), ngspice, environment
                )
            except kernel.SimulationError as error:
                return error

        results = map_conditions(simulated, requests + others)
        for k, (name, _, _) in enumerate(benches):
            with self.subTest(cell=name):
                self.assertNotEqual(others[k].deck, requests[k].deck)
                first, second = results[k], results[len(benches) + k]
                if isinstance(first, kernel.SimulationError):
                    raise first
                if isinstance(second, kernel.SimulationError):
                    raise second
                self.assertEqual(first, second)

    def test_dealt_mismatch_varies_as_the_models_do(self) -> None:
        """The copy of the models, given standard normal values, spreads an
        NMOS pair's and a PMOS pair's currents, a resistance of each class,
        alone and four in parallel, and a capacitance as the PDK's models do
        with their own draws; a capacitor whose mismatch the copy adds, as
        the models draw none (GF180MCU's), by its coefficient over the
        square root of its area; and a resistor whose mismatch the copy puts
        back, as the models set it to 0 (GF180MCU's ppolyf_u), or Ledare
        estimates, as the models draw none (GF180MCU's ppolyf_u_1k), by
        what each sample dealt it: its resistance moves from its nominal
        one by its body's share of it times a unit's coefficient, the
        pair's over the square root of 2 or the estimate's, over the square
        root of its area, times the standard normal value of its units,
        and four in parallel by half that, as each unit's area is
        one-fourth of theirs; its heads not at all, where the models' own
        draws vary it not at all."""
        runs = _dealt_runs(self.pdk.name)
        capacitor = self.pdk.capacitor_class("mim").descriptor
        cells = simulation_lib.simulation_of(self.pdk).mismatch_cells
        added = {c.cell: c.added for c in cells if c.HasField("added")}
        # A unit's coefficient, in % um, and the parameter by whose name its
        # units are dealt, of each resistor cell whose mismatch the copy
        # puts back, or that Ledare estimates.
        units_of: dict[str, tuple[float, str]] = {
            c.cell: (
                value_in(c.restored.pair_coefficient, "um") * 100 / math.sqrt(2),
                c.restored.parameter,
            )
            for c in cells
            if c.HasField("restored")
        }
        units_of |= {
            e.mismatch.cell: (
                value_in(e.mismatch.coefficient, "%*um"),
                e.mismatch.parameter,
            )
            for e in mismatch_estimates.load(self.pdk)
        }
        dealt_resistors = list(_dealt_resistors(self.pdk))
        classes = {c.name: c for c in self.pdk.descriptor.resistor_classes}

        def values(dealt: bool, name: str) -> list[float]:
            if name == "AB":
                return [s["A"] / s["B"] for s in runs[dealt]]
            if name == "CD":
                return [s["PC"] / s["PD"] for s in runs[dealt]]
            return [s[name] for s in runs[dealt]]

        def slope(name: str, parameter: str) -> float:
            """Of the resistor `name`, the least-squares slope through 0 of
            its resistance's move from its nominal one, as a fraction,
            against the standard normal value that each sample dealt its
            units: the device's draw (`_dealt`), R<k> in the bench."""
            device = f"R{dealt_resistors.index(name)}"
            count = 4 if name.endswith("x4") else 1
            units = [f"{device}#{i}:{parameter}" for i in range(count)]
            (nominal,) = set(values(False, name))
            moved = [s[name] / nominal - 1 for s in runs[True]]
            dealt = [_dealt(int(s["seed"]), units) for s in runs[True]]
            return math.fsum(m * z for m, z in zip(moved, dealt)) / math.fsum(
                z * z for z in dealt
            )

        for name in ("AB", "CD", *dealt_resistors, "C"):
            dealt, drawn = values(True, name), values(False, name)
            with self.subTest(quantity=name):
                if name == "C" and capacitor.cell in added:
                    # `_pair_and_passives`'s capacitor is the class's least,
                    # min_width_nm square.
                    side_um = capacitor.min_width_nm / 1000
                    expected = value_in(added[capacitor.cell].coefficient, "%*um") / 100
                    expected /= side_um
                    self.assertEqual(statistics.stdev(drawn), 0)
                    assert_sigma(_relative_spread(dealt), expected)
                    continue
                resistor = classes.get(name.removeprefix("R:").removesuffix("x4"))
                if (
                    resistor is not None
                    and resistor.cell in units_of
                    and not name.endswith("x4")
                ):
                    self.assertEqual(statistics.stdev(drawn), 0)
                    self.assertEqual(statistics.stdev(values(False, f"{name}x4")), 0)
                    coefficient, parameter = units_of[resistor.cell]
                    # Its body's share of the resistance, by the
                    # descriptor's sheet and end resistances at the class's
                    # least width, over its drawn area, which is 6 % more
                    # than the models' own, after r_dw and r_dl, for
                    # gf180mcuD's ppolyf_u, and 3 % more for its
                    # ppolyf_u_1k: the slope is 3.3 and 1.5 % above what
                    # this expects, which 5 % holds, and which refuses a
                    # coefficient off by the square root of 2, 41 %, as in a
                    # unit's taken for a pair's or the other way round.
                    width_um = resistor.min_width_nm / 1000
                    length_um = units.length_nm(_RESISTOR_LENGTH) / 1000
                    sheet = value_in(resistor.sheet_resistance, "ohm/sq")
                    body = sheet * length_um / width_um
                    share = body / (body + value_in(resistor.end_resistance, "ohm"))
                    expected = coefficient / 100 / math.sqrt(width_um * length_um)
                    one = slope(name, parameter)
                    self.assertAlmostEqual(one / (expected * share), 1, delta=0.05)
                    # Four in parallel, each a unit of four times less area
                    # than all four, and the same share, move by exactly
                    # half: twice that where the instance doesn't tell the
                    # copy their number (`parallel`), as each unit would
                    # vary as all four.
                    four = slope(f"{name}x4", parameter)
                    self.assertAlmostEqual(four / one, 0.5, delta=0.005)
                    continue
                if resistor is not None and resistor.cell in units_of:
                    continue
                if statistics.stdev(drawn) == 0:
                    self.assertEqual(statistics.stdev(dealt), 0)
                    continue
                other = _relative_spread(drawn)
                assert_sigma(_relative_spread(dealt), other.estimate, of=other.samples)

    def test_a_sample_varies_a_device_as_its_fingers(self) -> None:
        """A schematic's device of several fingers is one instance, whose
        random values are its fingers' sum over the square root of their
        number: written a finger at a time, under a gradient of size 0, each
        finger with its own, its current moves alike in each sample, so that
        a sample before and after layout differs by what the layout does.
        Alike to first order: each finger's mismatch is its own area's,
        larger than the whole device's, and a model's second order in it
        (SKY130's voff) moves the fingers' sum otherwise, by 6 % of the
        spread, rms, over 32 samples, and up to 17 %; and on GF180MCU the
        models give a device of several fingers 4 % more mismatch than its
        fingers apart, as they widen each instance by 0.1 um. Eight samples
        put the rms of a 6 % residual below 11 % at 99.9 % (the
        chi-square's of 8 degrees), within the eighth that the test
        allows, which also keeps the correlation above 0.99."""
        whole, split = _finger_runs(self.pdk.name)
        for name in ("F", "M"):
            moved = [sample[name] for sample in whole]
            fingers = [sample[name] for sample in split]
            spread = math.sqrt(statistics.fmean(m * m for m in moved))
            apart = math.sqrt(
                statistics.fmean((a - b) ** 2 for a, b in zip(moved, fingers))
            )
            with self.subTest(device=name):
                self.assertGreater(statistics.correlation(moved, fingers), 0.99)
                self.assertLess(apart, spread / 8)

    def test_each_section_from_its_file_simulates_as_its_library(self) -> None:
        """A deck that includes each library section from its own file in
        Ledare's copies of the models gives what one that loads it with
        `.lib` gives, to the bit, for each device class's NMOS and PMOS, a
        resistor of each class and a capacitor: at every MOSFET corner with
        every passive corner and in a Monte Carlo sample whose models draw its
        process
        variation and mismatch in the netlist's order, with the copy of the
        PDK's models against the PDK's own library; and in a sample whose
        mismatch Ledare deals, with process variation, as pools simulate
        one, with the copy that deals it against that copy's own library."""
        pdk = self.pdk
        vdd = _nominal(pdk).vdd
        bench = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        bench.add("VDD", parts.vsource(vdd), p="vdd", n="gnd")
        bench.add("VG", parts.vsource(vdd / 2), p="g", n="gnd")
        for device_class in pdk.descriptor.device_classes:
            cell = pdk.device_class(device_class.name)
            size = {"w": 4 * cell.min_width_nm, "l": 2 * cell.min_length_nm}
            for polarity, part, rail in (
                ("N", cell.nmos(**size), "gnd"),
                ("P", cell.pmos(**size), "vdd"),
            ):
                name = f"{polarity}{device_class.name}"
                bench.add(f"V{name}", parts.vsource(vdd / 2), p=f"d_{name}", n="gnd")
                bench.add(name, part, d=f"d_{name}", g="g", s=rail, b=rail)
        for k, resistor in enumerate(_resistors(pdk).values()):
            bench.add(f"VR{k}", parts.vsource(1.0), p=f"r{k}", n="gnd")
            bench.add(f"R{k}", resistor, a=f"r{k}", b="gnd", body="gnd")
        side = pdk.capacitor_class("mim").descriptor.min_width_nm
        bench.add("VC", parts.vsource(0, ac=1.0), p="c", n="gnd")
        bench.add(
            "C", pdk.capacitor_class("mim").capacitor(w=side, l=side), a="c", b="gnd"
        )
        block = bench.build("conformance", [ground("gnd")])
        analyses: list[Analysis] = [Op(), Ac(1e6, 1e6, 1)]
        (sample,) = _monte_carlo_conditions(_nominal(pdk), 1, process=True)
        conditions = list((corners() * passive_corners()).resolve(pdk))
        # ngspice's draws, and Ledare's dealt mismatch.
        conditions += [_drawn(sample), sample]
        planned = [_alone(c, block, analyses) for c in conditions]
        self.assertEqual(
            [p.member.set == "mismatch" for p in planned], [False] * 26 + [True]
        )
        simulation = simulation_lib.simulation_of(pdk)
        ngspice, environment = kernel.ngspice()
        # Each request, and the sections that it loads from the libraries,
        # `<library> <section>`, of none where it includes Ledare's copies.
        cases: list[tuple[request_pb2.SessionRequest, list[tuple[str, str]]]] = []
        for condition, compiled_ in zip(conditions, planned):
            request = compiled_.request
            corner, passives = _corner_sections(
                pdk, condition.corner, condition.passive_corner
            )
            library = request_pb2.SessionRequest()
            library.CopyFrom(request)
            loaded: list[tuple[str, str]] = []
            for section in [*simulation.always, *corner.libs, *passives.libs]:
                own = section_files.section_file(section.file, section.section)
                line = f'.include "{session_testing.MODELS}/{own}"\n'
                self.assertEqual(request.deck.count(line), 1, line)
                library.deck = library.deck.replace(
                    line,
                    f'.include "{session_testing.MODELS}/{_LIBRARIES}/{len(loaded)}.spice"\n',
                )
                loaded.append((section.file, section.section))
            self.assertNotIn(".section", library.deck)
            cases += [(request, []), (library, loaded)]

        def simulated(
            case: tuple[int, request_pb2.SessionRequest, list[tuple[str, str]]],
        ) -> dict[str, bytes]:
            k, request, libraries = case
            if planned[k].member.set == "mismatch":
                root = pdk_lib.mismatch_root(pdk)
            elif libraries:
                root = pdk_lib.root(pdk)
            else:
                root = pdk_lib.models_root(pdk)
            if not libraries:
                return _outputs(request, root, ngspice, environment)
            with tempfile.TemporaryDirectory(prefix="conformance-root-") as directory:
                own = _libraries_root(root, libraries, Path(directory))
                return _outputs(request, own, ngspice, environment)

        results = map_conditions(
            simulated, [(k // 2, *case) for k, case in enumerate(cases)]
        )

        def plots(k: int) -> dict[str, bytes]:
            # Not the read-back of what ngspice simulated of Ledare's
            # estimate of the stress (ledare/toolbox/ngspice/compile/readback.rs), whose
            # copies' delvto adds the stress's 0 to the mismatch's draw
            # times 0, which the PDK's libraries leave -0 where it draws
            # below 0.
            return {
                name: data
                for name, data in results[k].items()
                if name != kernel.SESSION
            }

        for k, (condition, compiled_) in enumerate(zip(conditions, planned)):
            with self.subTest(
                corner=condition.corner,
                passive_corner=condition.passive_corner,
                seed=condition.sample,
                dealt=compiled_.member.set == "mismatch",
            ):
                self.assertEqual(plots(2 * k), plots(2 * k + 1))

    def test_passive_multipliers_are_parallel_devices(self) -> None:
        capacitor_class = self.pdk.capacitor_class("mim")
        side = capacitor_class.descriptor.min_width_nm

        def values(multiplier: int) -> tuple[dict[str, float], float]:
            return _passives(
                _nominal(self.pdk),
                _resistors(self.pdk, multiplier=multiplier),
                capacitor_class.capacitor(w=side, l=side, multiplier=multiplier),
            )

        (r1, c1), (r2, c2) = map_conditions(values, [1, 2])
        for name in r1:
            with self.subTest(resistor=name):
                self.assertAlmostEqual(r1[name] / r2[name], 2, delta=1e-3)
        self.assertAlmostEqual(c2 / c1, 2, delta=1e-3)

    def test_a_fingers_sa_and_sb_are_in_the_netlists_unit(self) -> None:
        """A core finger with a diffusion of 0.3 um on each side of its
        gate, and one of 30 um, against one without sa and sb, which turns
        BSIM4's stress model off, at the models' reference lengths: where
        the PDK's models have the stress, as its descriptor says
        (`Simulation.diffusion_stress`), the short diffusion moves an
        NMOS's current down and a PMOS's up by more than 1 %, and the long
        one moves it the other way, by less; where they don't, no length
        moves it."""
        condition = _nominal(self.pdk)
        cases = [
            (polarity, cell, sa)
            for polarity, cell in (
                (circuit_pb2.NMOS, self.core.descriptor.nmos.cell),
                (circuit_pb2.PMOS, self.core.descriptor.pmos.cell),
            )
            for sa in (0, 300, 30_000)
        ]
        found = map_conditions(
            lambda c: _finger_current(condition, self.pdk, *c), cases
        )
        currents = dict(zip(cases, found))
        for polarity, cell, _ in cases[::3]:
            off = currents[(polarity, cell, 0)]
            short = currents[(polarity, cell, 300)] / off - 1
            long = currents[(polarity, cell, 30_000)] / off - 1
            with self.subTest(cell=cell):
                if not self.pdk.descriptor.diffusion_stress:
                    self.assertAlmostEqual(short, 0, delta=1e-9)
                    self.assertAlmostEqual(long, 0, delta=1e-9)
                    continue
                sign = -1 if polarity == circuit_pb2.NMOS else 1
                self.assertGreater(sign * short, 0.01)
                self.assertLess(sign * long, 0)
                self.assertLess(abs(long), abs(short))

    def test_ledares_estimate_of_a_fingers_stress(self) -> None:
        """Where the PDK's estimates give a finger's stress
        (`stress_estimates.load`), as its models leave it out, at the
        estimate's own scale, which the netlister writes on the finger's
        instance: a core finger whose diffusion runs the estimate's
        reference on both sides moves by nothing, and one whose diffusion
        runs 0.3 um moves as SKY130's models move theirs, an NMOS's current
        down and a PMOS's up, by more than 1 %, and one whose diffusion runs
        30 um the other way; and none where the PDK has none, whose
        subcircuits take no scale."""
        estimated = stress_estimates.load(self.pdk)
        cells = stress_estimates.cells(self.pdk, {e.name: e.stress for e in estimated})
        if not cells:
            self.assertEqual(estimated, [])
            self.assertFalse(
                simulation_lib.simulation_of(self.pdk).HasField("stress_subcircuits")
            )
            return
        condition = _nominal(self.pdk)
        cases = []
        for polarity, cell in (
            (circuit_pb2.NMOS, self.core.descriptor.nmos.cell),
            (circuit_pb2.PMOS, self.core.descriptor.pmos.cell),
        ):
            reference = round(cells[cell][1].reference * 1e9)
            for sa in (reference, 300, 30_000):
                cases += [(polarity, cell, sa, False), (polarity, cell, sa, True)]
        found = map_conditions(
            lambda c: _finger_current(
                condition,
                self.pdk,
                c[0],
                c[1],
                c[2],
                stress_scale=1.0 if c[3] else 0.0,
            ),
            cases,
        )
        currents = dict(zip(cases, found))
        for polarity, cell, sa, _ in cases[::6]:
            sign = -1 if polarity == circuit_pb2.NMOS else 1
            plain = {s: currents[(polarity, cell, s, False)] for s in (sa, 300, 30_000)}
            moved = {
                s: currents[(polarity, cell, s, True)] / plain[s] - 1
                for s in (sa, 300, 30_000)
            }
            with self.subTest(cell=cell):
                self.assertAlmostEqual(moved[sa], 0, delta=1e-9)
                self.assertGreater(sign * moved[300], 0.01)
                self.assertLess(sign * moved[30_000], 0)

    def test_the_descriptors_rsh_is_the_models(self) -> None:
        """A core finger in deep triode, its gate at the supply from its
        source and its drain 1 mV from it, with 1000 squares on its source
        against none: the resistance that they add, 1 mV over each current,
        the one less the other, is the descriptor's rsh
        (`Simulation.diffusion_sheet_resistance`) a square, within 2 %, of
        the NMOS and the PMOS, by which the extraction says what Ledare's
        estimate of the squares adds to a terminal."""
        condition = _nominal(self.pdk)
        cases = [
            (polarity, cell, squares)
            for polarity, cell in (
                (circuit_pb2.NMOS, self.core.descriptor.nmos.cell),
                (circuit_pb2.PMOS, self.core.descriptor.pmos.cell),
            )
            for squares in (0, 1000)
        ]
        found = map_conditions(
            lambda c: _finger_current(
                condition, self.pdk, c[0], c[1], nrs=c[2], gate=1, drain_v=1e-3
            ),
            cases,
        )
        currents = dict(zip(cases, found))
        rsh = value_in(self.pdk.descriptor.diffusion_sheet_resistance, "ohm/sq")
        self.assertGreater(rsh, 0)
        for polarity, cell, _ in cases[::2]:
            with self.subTest(cell=cell):
                added = (
                    1e-3 / currents[(polarity, cell, 1000)]
                    - 1e-3 / currents[(polarity, cell, 0)]
                )
                self.assertAlmostEqual(added / 1000, rsh, delta=0.02 * rsh)

    def test_diodes_conduct_from_the_anode_at_their_models_capacitance(
        self,
    ) -> None:
        """A diode of each class, 10 by 10 um, forward-biased by 0.7 V,
        conducts more than 1 uA, and reverse-biased by 1 V less than 1 nA;
        at no bias, its capacitance at 1 MHz is its models' junction
        capacitance of its area and its perimeter within 10 %."""
        frequency = 1e6
        side = units.um(10)
        for c in self.pdk.descriptor.diode_classes:
            diode = self.pdk.diode_class(c.name).diode(w=side, l=side)
            bench = Netlist(kind=circuit_pb2.Module.TESTBENCH)
            for name, volts in (("F", 0.7), ("R", -1.0), ("Z", 0.0)):
                source = parts.vsource(volts, ac=1.0 if name == "Z" else 0.0)
                bench.add(f"V{name}", source, p=name.lower(), n="gnd")
                bench.add(f"D{name}", diode, a=name.lower(), c="gnd")
            block = bench.build("diodes", [ground("gnd")])
            op, ac = _run(
                _nominal(self.pdk), block, [Op(), Ac(frequency, frequency, 1)]
            )
            capacitance = abs(complex(ac.i("VZ")[0])) / (2 * math.pi * frequency)
            with self.subTest(diode_class=c.name):
                self.assertGreater(abs(op.scalar_i("VF")), 1e-6)
                self.assertLess(abs(op.scalar_i("VR")), 1e-9)
                self.assertAlmostEqual(
                    capacitance / _JUNCTION_CAPACITANCE[self.pdk.name][c.name],
                    1,
                    delta=0.1,
                )

    def test_mosfet_noise_has_flicker_and_thermal_floor(self) -> None:
        """A core NMOS in saturation with a noiseless load, through the PDK's
        subcircuit and Ledare's model copy, has a 1/f region far above its
        thermal floor, and a high-frequency floor that flattens within physical
        bounds of sqrt(4kT/gm), its short-circuit transconductance read from an
        isolated replica in the same bench."""
        vdd = self.core.nominal_supply
        device = self.core.nmos(w=units.um(10), l=units.um(1))
        bench = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        bench.add("VDD", parts.vsource(vdd), p="vdd", n="gnd")
        bench.add("IBIAS", parts.isource(50e-6), p="vdd", n="out")
        bench.add("LF", parts.inductor(1e9), a="out", b="g")
        bench.add("VIN", parts.vsource(0.0, ac=1.0), p="in", n="gnd")
        bench.add("CF", parts.capacitor(1.0), a="in", b="g")
        bench.add("M1", device, d="out", g="g", s="gnd", b="gnd")
        # Replica biased at M1's exact DC operating point (via LF2) with an
        # AC-shorted drain (CSHORT) so AC measures short-circuit gm without
        # adding any resistor or loading M1's noise output.
        bench.add("IBIAS2", parts.isource(50e-6), p="vdd", n="d2")
        bench.add("LF2", parts.inductor(1e9), a="out", b="d2")
        bench.add("CSHORT", parts.capacitor(1.0), a="d2", b="gnd")
        bench.add("VS", parts.vsource(0.0), p="s2", n="gnd")
        bench.add("M2", device, d="d2", g="g", s="s2", b="gnd")
        block = bench.build("mosfet_noise", [ground("gnd")])
        noise, ac = _run(
            _nominal(self.pdk),
            block,
            [
                Noise("out", "VIN", 1.0, 1e9, points_per_decade=5),
                Ac(1e4, 1e7, points_per_decade=5),
            ],
        )
        # Mid-band short-circuit transconductance: well above LF/CF poles and below f_T.
        mid_ac, _ = min(enumerate(ac.x.tolist()), key=lambda pair: abs(pair[1] - 1e5))
        gm = abs(complex(ac.i("VS")[mid_ac]))
        self.assertGreater(gm, 1e-5)
        k_boltzmann = 1.380649e-23
        expected_floor = math.sqrt(4.0 * k_boltzmann * 300.15 / gm)

        def at(target_hz: float) -> float:
            idx, _ = min(
                enumerate(noise.x.tolist()), key=lambda pair: abs(pair[1] - target_hz)
            )
            return float(noise.inoise[idx])

        flicker_1hz = at(1.0)
        flicker_100hz = at(1e2)
        floor_100m = at(1e8)
        floor_1g = at(1e9)
        # Strong 1/f flicker region at low frequencies, falling roughly as 1/sqrt(f).
        self.assertGreater(flicker_1hz, 50.0 * floor_1g)
        self.assertGreater(flicker_1hz / flicker_100hz, 3.0)
        self.assertLess(flicker_1hz / flicker_100hz, 30.0)
        # High-frequency channel thermal floor within physical bounds of
        # sqrt(4kT/gm) and flat across the 100 MHz..1 GHz decade.
        self.assertGreater(floor_1g, 0.5 * expected_floor)
        self.assertLess(floor_1g, 3.0 * expected_floor)
        self.assertGreater(floor_100m / floor_1g, 0.8)
        self.assertLess(floor_100m / floor_1g, 1.3)

    def test_resistor_noise_matches_descriptor(self) -> None:
        """Each resistor class's thermal noise density is held to sqrt(4kTR)
        where the descriptor states its models give it, and to well below that
        where it states they don't; planning a Noise analysis of a circuit with
        a class whose models don't is refused."""
        k_boltzmann = 1.380649e-23
        for resistor_class in self.pdk.descriptor.resistor_classes:
            with self.subTest(resistor_class=resistor_class.name):
                resistor = self.pdk.resistor_class(resistor_class.name).resistor(
                    l=units.um(20)
                )
                bench = Netlist(kind=circuit_pb2.Module.TESTBENCH)
                bench.add("VIN", parts.vsource(0.0, ac=1.0), p="in", n="gnd")
                bench.add("R1", resistor, a="in", b="out", body="gnd")
                bench.add("C1", parts.capacitor(1e-12), a="out", b="gnd")
                bench.add("VR", parts.vsource(0.1), p="r", n="gnd")
                bench.add("R2", resistor, a="r", b="gnd", body="gnd")
                block = bench.build(f"res_noise_{resistor_class.name}", [ground("gnd")])
                # Build a copy of the descriptor claiming thermal=True so the
                # conformance test can probe what the raw PDK models produce.
                probed = pdk_pb2.Pdk()
                probed.CopyFrom(self.pdk.descriptor)
                for entry in probed.resistor_classes:
                    entry.noise.thermal = True
                # Of the PDK's own configuration, so that its compile program
                # is given the copy (`with_simulation`).
                claiming = simulation_lib.with_simulation(
                    replace(self.pdk, descriptor=probed),
                    simulation_lib.simulation_of(self.pdk),
                )
                op, noise = _run(
                    _nominal(claiming),
                    block,
                    [Op(), Noise("out", "VIN", 1.0, 1e5, points_per_decade=5)],
                )
                resistance = 0.1 / abs(op.scalar_i("VR"))
                self.assertGreater(resistance, 100.0)
                expected = math.sqrt(4.0 * k_boltzmann * 300.15 * resistance)
                # 1 kHz is well below the RC corner (~5+ MHz).
                at_1k, _ = min(
                    enumerate(noise.x.tolist()), key=lambda pair: abs(pair[1] - 1e3)
                )
                measured = float(noise.onoise[at_1k])
                if resistor_class.noise.thermal:
                    self.assertAlmostEqual(measured / expected, 1.0, delta=0.05)
                else:
                    self.assertLess(measured, 0.5 * expected)
                    with self.assertRaisesRegex(
                        ProtocolError,
                        rf"R1.*{resistor_class.name}.*thermal noise",
                    ):
                        _compiled(
                            _nominal(self.pdk),
                            block,
                            [Noise("out", "VIN", 1.0, 1e5, 5)],
                        )


# A 10 by 10 um diode's junction capacitance at no bias, by PDK and class,
# in farads, from its models' parameters: GF180MCU's cjo (per m^2) and cjp
# (per m) of diode_nd2ps_03v3 and diode_pd2nw_03v3 (sm141064.ngspice, the
# "dio" section), SKY130's cj and cjsw of sky130_fd_pr__diode_pw2nd_05v5
# and _pd2nw_05v5, per um^2 and um in their units (their .model.spice
# files), each at its class's corner multipliers of 1.
_JUNCTION_CAPACITANCE = {
    "gf180mcuD": {
        "ndiode": 0.00096797 * 100e-12 + 1.5663e-10 * 40e-6,
        "pdiode": 0.00094344 * 100e-12 + 1.5078e-10 * 40e-6,
    },
    "sky130A": {
        "ndiode": 0.0013459e-12 * 100 + 3.6001e-11 * 1e-6 * 40,
        "pdiode": 0.00074079e-12 * 100 + 9.88e-11 * 1e-6 * 40,
    },
}


if __name__ == "__main__":
    PDK = sys.argv.pop(1)
    unittest.main()
