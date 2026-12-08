# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests Ledare's estimate of each finger's stress as its copies of a PDK's
models hold it (stress_models.py), on each PDK whose descriptor names the
subcircuits that it is written into (`Simulation.stress_subcircuits`):

- every deck that the descriptor makes, at each MOSFET corner with each
  passive corner, in either copy, loads each of its MOSFET classes'
  subcircuits once, from the section that the descriptor names, with the
  estimate, so that none loads the PDK's own, as ngspice reads the cards of
  the files that it includes (ledare/toolbox/ngspice/models/model_cards.py);
- at every MOSFET corner of the descriptor's and at GF180MCU's
  "statistical", which loads the section too, a finger of each class and
  polarity whose diffusion runs the estimate's reference length moves by
  nothing, and one whose diffusion runs 0.3 um moves exactly as its model's
  own instance moves with the `delvto` and `mulu0` of the estimate's form
  (ledare/sim/stress.py), at its scale: by the estimate's figure at the
  estimate's own, 1, by nothing where a block declines it, 0, and by its
  share at a block's own scale; and a finger that no scale reaches is
  refused when it is netlisted, as the subcircuits would take 0 for it. The
  model's own instances, each in a subcircuit of a library that the test
  writes and includes, as a module's text holds no model's instance, are
  simulated with a copy of the descriptor that names no subcircuits, and
  names each of the test's a class's cell, which a module's text may
  instantiate (ledare/toolbox/ngspice/compile/body.rs);
- a finger that takes the estimate still takes its mismatch: in Monte
  Carlo samples, its current spreads as the same finger's without the
  estimate, which takes the same draws, within 5 %, and at least within 5 %
  as far as when the spec checks moved it by a source at its gate and its
  instance multiplier, before the subcircuits held the estimate, of which
  the test leaves the multiplier out, as it multiplies every sample's
  current alike.

On a PDK without such subcircuits, no file of either copy declares the
estimate's scale."""

from __future__ import annotations

import dataclasses
import os
import statistics
import tempfile
import unittest
from collections.abc import Collection, Iterator, Mapping, Sequence
from pathlib import Path

from ledare.circuit import cards_testing, circuit_pb2
from ledare.pdk import cell_devices_pb2, pdk_pb2, section_files, stress_estimates
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.schematic import parts
from ledare.schematic.schematic import Block, Netlist, ground
from ledare.sim import kernel, session_cache, session_pb2, stress
from ledare.sim.mismatch import Unit, Units
from ledare.spec.conditions import Condition, _monte_carlo_conditions, nominal
from ledare.spec.measurements.framework.measured import analysed
from ledare.spec.measurements.measurement_type import Op
from ledare.spec.measurements.protocol import ProtocolError
from ledare.toolbox.ngspice import simulation as simulation_lib
from ledare.toolbox.ngspice import simulation_pb2
from ledare.toolbox.ngspice.models import model_cards

_PDKS = ("gf180mcuD", "sky130A")
# The short diffusion, in nm.
_SHORT_NM = 300
# A block's own scale.
_SHARE = 0.5
# Monte Carlo samples, of two of the PDK's sessions, of each form.
_SAMPLES = 16


# The directory of a temporary model root that holds a test's own model
# file (`_with_model`).
_OWN = "ledare_test"


def _with_model(solve: kernel.Solve, library: Path) -> kernel.Solve:
    """`solve` with a model root of its own: the given root's files, by
    symbolic links, and `library` in `_OWN`, which a deck includes as the
    compiler includes a PDK's model file, relative to the model root
    (`f"{_OWN}/{library.name}"` among the PDK's `Simulation.includes`): the
    compile program refuses an include of a file outside the model root, and
    the solve program runs no deck of one
    (ledare/toolbox/ngspice/solver/commands.rs)."""

    def solved(
        request: bytes,
        plots: Sequence[str],
        model_root: Path,
        ngspice: str,
        environment: Mapping[str, str],
        *,
        timeout: int | None,
        directory: Path,
        program: str | None = None,
    ) -> session_pb2.SessionResult:
        with tempfile.TemporaryDirectory(prefix="stress-root-") as own:
            root = Path(own)
            for entry in Path(model_root).iterdir():
                (root / entry.name).symlink_to(entry)
            (root / _OWN).mkdir()
            (root / _OWN / library.name).symlink_to(library)
            return solve(
                request,
                plots,
                root,
                ngspice,
                environment,
                timeout=timeout,
                directory=directory,
                program=program,
            )

    return solved


def _subcircuits(
    root: Path, files: Sequence[str], behaviour: str | None
) -> list[model_cards.Card]:
    """The `.subckt` cards of a deck of `files`, relative to `root`, as
    ngspice reads it, with the files that they include. A reference to a
    library's section, which the copies make an include, is an error."""
    cards = model_cards.read(
        [root / name for name in files], behaviour, kinds=(".subckt", ".lib")
    )
    for card in cards:
        if card.command == ".lib":
            raise AssertionError(f"{card.where()} refers to a library: {card.text}")
    return [card for card in cards if card.command == ".subckt"]


def _decks(pdk: pdk_lib.Pdk) -> Iterator[tuple[str, list[str]]]:
    """Each deck that the descriptor makes, by its corners, and the files
    that it includes from a copy of the models, as the deck compiler
    includes them (ledare/toolbox/ngspice/compile/deck.rs)."""
    simulation = simulation_lib.simulation_of(pdk)
    for corner in simulation.corners:
        for passives in corner.passive_corners:
            libraries = [
                *simulation.always,
                *simulation.diodes,
                *corner.libs,
                *passives.libs,
            ]
            yield (
                f"{corner.name}, passives {passives.name}",
                [
                    *simulation.includes,
                    *(
                        section_files.section_file(lib.file, lib.section)
                        for lib in libraries
                    ),
                ],
            )


def _cells(pdk: pdk_lib.Pdk) -> set[str]:
    return {
        mosfet.cell.lower()
        for device_class in pdk.descriptor.device_classes
        for mosfet in (device_class.nmos, device_class.pmos)
    }


def _finger(
    name: str,
    cell: str,
    pdk: pdk_lib.Pdk,
    w_nm: int,
    l_nm: int,
    sa_nm: int,
    scale: float | None = None,
    shift: tuple[float, float] | None = None,
    units: bool = False,
    netlist_form: bool = False,
) -> Block:
    """Module `name`, of SPICE text, of one finger of `cell`, `w_nm` wide and
    `l_nm` long, its diffusion `sa_nm` on each side of its gate: the PDK's
    subcircuit's instance, with the estimate's `scale` where it is given
    (`Block.stress_scale`), or, with `shift`, a rise of Vth0 and a factor
    of the mobility, an instance of the subcircuit of the model's own
    instance that they move by its `delvto` and `mulu0` (`_shifted`), a
    cell that `_without_subcircuits` names, or with `netlist_form` too, the
    subcircuit's instance moved as the spec checks moved an extracted
    finger before the subcircuits held the estimate: its gate through a
    source in the bench that lowers it by the rise of Vth0 (`_currents`),
    and its instance multiplier the factor, which multiplies every
    sample's current alike and leaves its relative spread as it is, and
    which the grammar of a module's text gives no card, so that this leaves
    it out (ledare/toolbox/ngspice/compile/body.rs). With `units`, its unit,
    for Monte Carlo samples."""
    if shift is None or netlist_form:
        line = f"X0 d g s b {cell} {_lengths(pdk, w_nm, l_nm, sa_nm)}"
    else:
        line = f"X0 d g s b {name}_shifted"
    module = circuit_pb2.Module(
        name=name,
        kind=circuit_pb2.Module.MANUFACTURABLE,
        ports=[
            circuit_pb2.Port(name=port, direction=circuit_pb2.Port.INOUT)
            for port in "dgsb"
        ],
        cards=cards_testing.cards(f".subckt {name} d g s b\n{line}\n.ends {name}\n"),
    )
    return Block(
        circuit_pb2.Package(top=name, modules=[module]),
        stress_scale=scale,
        units=Units(lambda: [Unit("X0", "M0", 0, cell)]) if units else None,
    )


def _lengths(pdk: pdk_lib.Pdk, w_nm: int, l_nm: int, sa_nm: int) -> str:
    """The parameters of a finger `w_nm` wide and `l_nm` long, its diffusion
    `sa_nm` on each side of its gate, in the netlists' unit of length, of
    one finger, as the subcircuit's `nf` is by default."""
    unit = 1e-9 / simulation_lib.cards_of(pdk).length_unit_m
    w, l, sa = (f"{nm * unit!r}" for nm in (w_nm, l_nm, sa_nm))
    return f"w={w} l={l} sa={sa} sb={sa}"


def _shifted(
    name: str,
    cell: str,
    pdk: pdk_lib.Pdk,
    w_nm: int,
    l_nm: int,
    sa_nm: int,
    shift: tuple[float, float],
) -> str:
    """The subcircuit `<name>_shifted` of the model of `cell`'s own instance,
    a finger `w_nm` wide and `l_nm` long, its diffusion `sa_nm` on each side
    of its gate, moved by `shift`'s rise of Vth0 and factor of the mobility
    by its `delvto` and `mulu0`, as the PDK's subcircuit gives it every
    other parameter: of a library that a test includes, as a module's text
    holds no model's instance (ledare/toolbox/ngspice/compile/body.rs)."""
    vth, mobility = shift
    return (
        f".subckt {name}_shifted d g s b\n"
        f"m0 d g s b {cell} {_lengths(pdk, w_nm, l_nm, sa_nm)} nf=1 m=1 ad=0 as=0 "
        f"pd=0 ps=0 nrd=0 nrs=0 sd=0 delvto={vth!r} mulu0={mobility!r}\n"
        f".ends {name}_shifted\n"
    )


def _currents(
    condition: Condition,
    fingers: Mapping[str, tuple[str, Block]],
    drops: Mapping[str, float] = {},
    solve: kernel.Solve = session_cache.solve,
) -> dict[str, float]:
    """The drain current of each of `fingers`, by name, each with its
    polarity, "nmos" or "pmos", its gate and its drain at half the supply
    from its source; and the gate of each of `drops` through a source that
    lowers it by its drop; each session solved by `solve`."""
    vdd = condition.vdd
    bench = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    bench.add("VDD", parts.vsource(vdd), p="vdd", n="gnd")
    bench.add("VG", parts.vsource(vdd / 2), p="g", n="gnd")
    for name, (polarity, finger) in fingers.items():
        rail = "gnd" if polarity == "nmos" else "vdd"
        gate = "g"
        if name in drops:
            gate = f"g_{name}"
            bench.add(f"VG{name}", parts.vsource(drops[name]), p="g", n=gate)
        bench.add(f"V{name}", parts.vsource(vdd / 2), p=f"d_{name}", n="gnd")
        bench.add(name, finger, d=f"d_{name}", g=gate, s=rail, b=rail)
    (result,) = analysed(
        bench.build("stress", [ground("gnd")]),
        [Op()],
        condition,
        solve=solve,
    )
    return {name: abs(result.scalar_i(f"V{name}")) for name in fingers}


def _without_subcircuits(
    pdk: pdk_lib.Pdk, library: Path, cells: Collection[str]
) -> pdk_lib.Pdk:
    """`pdk` without `Simulation.stress_subcircuits`, as the copy of the
    models that it simulates with is the PDK's, by its name, with every
    deck including `library` too, which holds the subcircuits of the
    model's own instances that a test compares with (`_shifted`), `cells`,
    each the cell of a class of MOSFETs of its own, which a module's text
    may then instantiate (ledare/toolbox/ngspice/compile/body.rs), and a
    cell of the deck compiler's, whose device is its one instance, `m0`."""
    descriptor = pdk_pb2.Pdk()
    descriptor.CopyFrom(pdk.descriptor)
    simulation = simulation_pb2.Simulation()
    simulation.CopyFrom(simulation_lib.simulation_of(pdk))
    simulation.ClearField("stress_subcircuits")
    simulation.includes.append(f"{_OWN}/{library.name}")
    devices = cell_devices_pb2.CellDevices()
    devices.CopyFrom(simulation_lib.cells_of(pdk))
    for cell in cells:
        added = descriptor.device_classes.add(name=cell)
        added.nmos.cell = added.pmos.cell = cell
        devices.cells.add(cell=cell, devices=["m0"])
    return simulation_lib.with_simulation(
        dataclasses.replace(pdk, descriptor=descriptor), simulation, cells=devices
    )


def _statistical(pdk: pdk_lib.Pdk) -> pdk_lib.Pdk:
    """`pdk` with its typical corner's section of the MOSFETs replaced by
    the same library's "statistical", which loads the stress's section too."""
    simulation = simulation_pb2.Simulation()
    simulation.CopyFrom(simulation_lib.simulation_of(pdk))
    (typical,) = [c for c in simulation.corners if c.name == "tt"]
    (library,) = typical.libs
    library.section = "statistical"
    return simulation_lib.with_simulation(pdk, simulation)


def setUpModule() -> None:
    """The samples of a Monte Carlo session share its result, which the
    first of them to ask simulates, as a pool simulates each session once
    (ledare/sim/session_cache.py): `_currents` simulates through it."""
    directory = tempfile.TemporaryDirectory()
    unittest.addModuleCleanup(directory.cleanup)
    session_cache.share(Path(directory.name))
    unittest.addModuleCleanup(session_cache.share, None)


class StressSubcircuitsTest(unittest.TestCase):
    def test_every_deck_loads_the_subcircuits_with_the_estimate(self) -> None:
        for name in _PDKS:
            pdk = pdk_testing.load(name)
            simulation = simulation_lib.simulation_of(pdk)
            stated = simulation.stress_subcircuits
            for root in (pdk_lib.models_root(pdk), pdk_lib.mismatch_root(pdk)):
                for deck, files in _decks(pdk):
                    defined: dict[str, list[tuple[Path, model_cards.Word | None]]] = {}
                    declares = []
                    behaviour = model_cards.ngbehavior(simulation.spiceinit)
                    for card in _subcircuits(root, files, behaviour):
                        words = card.text.split()
                        declared = model_cards.element(card.text).parameters
                        if stress.PARAMETER in declared:
                            declares.append(words[1])
                        if words[1].lower() in _cells(pdk):
                            defined.setdefault(words[1].lower(), []).append(
                                (card.file, declared.get(stress.PARAMETER))
                            )
                    with self.subTest(pdk=name, root=root.parent.name, deck=deck):
                        if not simulation.HasField("stress_subcircuits"):
                            self.assertEqual(declares, [])
                            continue
                        own = Path(
                            os.path.normpath(
                                (
                                    root
                                    / section_files.section_file(
                                        stated.section.file, stated.section.section
                                    )
                                ).absolute()
                            )
                        )
                        self.assertEqual(set(defined), _cells(pdk))
                        for cell, found in defined.items():
                            self.assertEqual(len(found), 1, f"{cell}: {found}")
                            ((path, scale),) = found
                            self.assertEqual(path, own)
                            assert scale is not None, cell
                            self.assertEqual(scale.value, "0")

    def test_a_finger_moves_by_the_estimate_at_its_scale(self) -> None:
        pdk = pdk_testing.load("gf180mcuD")
        (estimate,) = stress_estimates.load(pdk)
        cells = stress_estimates.cells(pdk, {estimate.name: estimate.stress})
        (condition,) = nominal.resolve(pdk)
        conditions = [
            *(
                dataclasses.replace(condition, corner=c.name)
                for c in simulation_lib.simulation_of(pdk).corners
            ),
            dataclasses.replace(condition, pdk=_statistical(pdk)),
        ]
        fingers: dict[str, tuple[str, Block]] = {}
        models: dict[str, tuple[str, Block]] = {}
        unscaled: dict[str, tuple[str, Block]] = {}
        cases: list[tuple[str, str]] = []
        shifted: list[str] = []
        for device_class in pdk.descriptor.device_classes:
            for polarity in ("nmos", "pmos"):
                mosfet = getattr(device_class, polarity)
                cell, coefficients = mosfet.cell, cells[mosfet.cell][1]
                w, l = 4 * mosfet.min_finger_width_nm, 2 * mosfet.min_length_nm
                reference = round(coefficients.reference * 1e9)
                short = [nm * 1e-9 for nm in (w, l, _SHORT_NM, _SHORT_NM)]
                # Each case: the diffusion, the scale of the subcircuit's
                # instance, and the shift of the model's own instance.
                for case, (sa, scale, shift) in {
                    "reference": (reference, 1.0, (0.0, 1.0)),
                    "estimate": (_SHORT_NM, 1.0, stress.shift(coefficients, *short)),
                    "declined": (_SHORT_NM, 0.0, (0.0, 1.0)),
                    "share": (
                        _SHORT_NM,
                        _SHARE,
                        stress.shift(coefficients, *short, scale=_SHARE),
                    ),
                }.items():
                    name = f"{cell}_{case}"
                    fingers[f"{name}_x"] = (
                        polarity,
                        _finger(f"{name}_x", cell, pdk, w, l, sa, scale=scale),
                    )
                    models[f"{name}_m"] = (
                        polarity,
                        _finger(f"{name}_m", cell, pdk, w, l, sa, shift=shift),
                    )
                    shifted.append(_shifted(f"{name}_m", cell, pdk, w, l, sa, shift))
                    cases.append((cell, case))
                unscaled[cell] = (
                    polarity,
                    _finger(f"{cell}_unscaled", cell, pdk, w, l, _SHORT_NM),
                )
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        library = Path(directory.name) / "shifted.spice"
        library.write_text("".join(shifted))
        for at in conditions:
            corner = "statistical" if at.pdk is not pdk else at.corner
            # One session a scale, as what ngspice simulated is read back at
            # a session's one scale (ledare/sim/readback.py).
            currents: dict[str, float] = {}
            for scale in sorted({f.stress_scale or 0.0 for _, f in fingers.values()}):
                currents |= _currents(
                    at,
                    {
                        name: found
                        for name, found in fingers.items()
                        if (found[1].stress_scale or 0.0) == scale
                    },
                )
            currents |= _currents(
                dataclasses.replace(
                    at,
                    pdk=_without_subcircuits(
                        at.pdk, library, [f"{name}_shifted" for name in models]
                    ),
                ),
                models,
                solve=_with_model(session_cache.solve, library),
            )
            for cell, case in cases:
                x, m = currents[f"{cell}_{case}_x"], currents[f"{cell}_{case}_m"]
                with self.subTest(corner=corner, cell=cell, case=case):
                    self.assertAlmostEqual(x / m, 1, delta=1e-6)
            for cell in sorted({cell for cell, _ in cases}):
                plain = currents[f"{cell}_declined_m"]
                whole = currents[f"{cell}_estimate_x"] / plain - 1
                share = currents[f"{cell}_share_x"] / plain - 1
                print(f"{corner}, {cell}: {whole:+.3%} at 0.3 um, {share:+.3%} at half")
                with self.subTest(corner=corner, cell=cell):
                    # The estimate moves the short diffusion by more than 1 %,
                    # and its share by about half as much.
                    self.assertGreater(abs(whole), 0.01)
                    self.assertAlmostEqual(share / whole, _SHARE, delta=0.1)
        for cell, finger in unscaled.items():
            with self.subTest(cell=cell, case="unscaled"):
                with self.assertRaisesRegex(ProtocolError, "without a scale"):
                    _currents(condition, {cell: finger})

    def test_a_finger_with_the_estimate_keeps_its_mismatch(self) -> None:
        pdk = pdk_testing.load("gf180mcuD")
        (estimate,) = stress_estimates.load(pdk)
        cells = stress_estimates.cells(pdk, {estimate.name: estimate.stress})
        (condition,) = nominal.resolve(pdk)
        samples = _monte_carlo_conditions(condition, _SAMPLES)
        # Each form's fingers, of the same names, which take the same draws.
        currents: dict[str, dict[str, list[float]]] = {}
        for form in ("estimate", "without", "netlist form"):
            fingers: dict[str, tuple[str, Block]] = {}
            drops: dict[str, float] = {}
            for device_class in pdk.descriptor.device_classes:
                for polarity in ("nmos", "pmos"):
                    mosfet = getattr(device_class, polarity)
                    w, l = 4 * mosfet.min_finger_width_nm, 2 * mosfet.min_length_nm
                    shift = stress.shift(
                        cells[mosfet.cell][1],
                        w * 1e-9,
                        l * 1e-9,
                        _SHORT_NM * 1e-9,
                        _SHORT_NM * 1e-9,
                    )
                    fingers[mosfet.cell] = (
                        polarity,
                        _finger(
                            f"{mosfet.cell}_finger",
                            mosfet.cell,
                            pdk,
                            w,
                            l,
                            _SHORT_NM,
                            # Before the subcircuits held the estimate, the
                            # copy of the models had none: here 0.
                            scale={"estimate": 1.0}.get(form, 0.0),
                            shift=shift if form == "netlist form" else None,
                            units=True,
                            netlist_form=form == "netlist form",
                        ),
                    )
                    if form == "netlist form":
                        drops[mosfet.cell] = shift[0]
            found = currents.setdefault(form, {cell: [] for cell in fingers})
            for sample in samples:
                for cell, value in _currents(sample, fingers, drops).items():
                    found[cell].append(value)
        for cell in currents["estimate"]:
            spreads = {
                form: statistics.stdev(values[cell]) / statistics.fmean(values[cell])
                for form, values in currents.items()
            }
            print(
                f"{cell}: relative spread "
                + ", ".join(f"{spread:.4%} {form}" for form, spread in spreads.items())
            )
            with self.subTest(cell=cell):
                self.assertGreater(spreads["without"], 0)
                self.assertAlmostEqual(
                    spreads["estimate"] / spreads["without"], 1, delta=0.05
                )
                self.assertGreater(spreads["estimate"], 0.95 * spreads["netlist form"])


if __name__ == "__main__":
    unittest.main()
