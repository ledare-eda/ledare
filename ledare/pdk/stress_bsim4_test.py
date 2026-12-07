# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests Ledare's estimate of a finger's stress, as its copies of a PDK's
models write it into a MOSFET subcircuit (ledare/toolbox/ngspice/models/stress_models.py,
ledare/sim/stress.py), against BSIM4's own, which sky130A's cards have.

A core finger simulated with SKY130's cards at a diffusion length moves,
against another length, as the same finger moves in a subcircuit in
gf180mcuD's form: SKY130's cards of the corner with their KVTH0 and KU0 set
to 0, as GF's cards set theirs, wrapped as GF wraps its models, whose
instance shifts its threshold by `delvto` and its mobility by `mulu0`,
which the copy's own code extends by the coefficients that gf180mcuD's
estimate takes from SKY130's core classes, against that other length as
its reference. So a form, a unit or a coefficient wrong by any factor
fails, where conformance_test.py's holds only the directions.

It is a regression test of third_party/ngspice/bsim4_mulu0_stress.patch too:
without it, ngspice dropped BSIM4's stress from the cards' mobility,
setting it back to the unstressed one times the instance's `mulu0`, so
the cards moved a finger by the threshold's term alone, by up to half as
much again less than the estimate (third_party/ngspice/README.md, "Patches").

The two differ by what the estimate leaves out, KVSAT's factor on the
saturation velocity, which the bias, the linear region near threshold on
a finger 1 um long, keeps small, and by `delvto` moving the flat band with
the threshold, where BSIM4's stress moves the threshold alone. SKY130's
core cards set XL, XW, STK2, STETA0, LKU0 and LKVTH0 to 0, so BSIM4's form
is the estimate's otherwise."""

from __future__ import annotations

import dataclasses
import re
import tempfile
import unittest
from collections.abc import Iterator, Mapping, Sequence
from pathlib import Path

from ledare.circuit import cards_testing, circuit_pb2
from ledare.pdk import cell_devices_pb2, pdk_pb2, section_files, stress_estimates
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.quantity.quantity import value_in
from ledare.schematic import parts
from ledare.schematic.schematic import Block, Netlist, ground
from ledare.sim import kernel, session_pb2, stress
from ledare.sim.gradient import Polarity
from ledare.spec.conditions import Condition, nominal
from ledare.spec.measurements.framework.measured import analysed
from ledare.spec.measurements.measurement_type import Op
from ledare.toolbox.ngspice import simulation as simulation_lib
from ledare.toolbox.ngspice import simulation_pb2
from ledare.toolbox.ngspice.models import model_cards, stress_models

# The other length, the estimate's reference here, and the lengths that
# move a finger against it, a short one and a long one, in nm.
_REFERENCE_NM = 3000
_LENGTHS_NM = (270, 20_000)
# The finger's length, in nm, and the bias: the gate this share of the
# supply from the source, the drain 50 mV from it, in the linear region
# and near threshold, where the saturation velocity hardly counts.
_LENGTH_NM = 1000
_GATE = 0.45
_DRAIN_V = 0.05
_INCLUDE = re.compile(r'^\.include\s+"([^"]+)"', re.IGNORECASE)
# A card's coefficient of the stress, which the subcircuit's cards set to 0.
_COEFFICIENT = re.compile(r"(?i)\b(kvth0|ku0)(\s*=\s*)\S+")
# The subcircuit's name, and the delvto and mulu0 that its instance gives
# its model, as GF's give theirs, which the copy extends.
_CELL = "stressed"
_DELVTO = "0"
_MULU0 = "1"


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


def _definition(condition: Condition, cell: str) -> list[str]:
    """The lines of `cell`'s subcircuit, from its .subckt line to its .ends,
    that the deck of `condition` loads from Ledare's copy of the models."""
    pdk = condition.pdk
    simulation = simulation_lib.simulation_of(pdk)
    (corner,) = [c for c in simulation.corners if c.name == condition.corner]
    (passives,) = [
        p for p in corner.passive_corners if p.name == condition.passive_corner
    ]
    root = pdk_lib.models_root(pdk)
    pending = [root / name for name in simulation.includes] + [
        root / section_files.section_file(lib.file, lib.section)
        for lib in [*simulation.always, *corner.libs, *passives.libs]
    ]
    seen: set[Path] = set()

    def files() -> Iterator[Path]:
        while pending:
            path = pending.pop()
            if path not in seen:
                seen.add(path)
                yield path

    for path in files():
        lines = path.read_text(errors="replace").splitlines()
        for index, line in enumerate(lines):
            match = _INCLUDE.match(line.strip())
            if match is not None:
                pending.append(path.parent / match.group(1))
            words = line.split()
            if words[:2] == [".subckt", cell]:
                end = next(
                    i for i in range(index, len(lines)) if lines[i].startswith(".ends")
                )
                return lines[index : end + 1]
    raise AssertionError(f"no file of the deck defines {cell}")


def _stressed(
    condition: Condition, cell: str, coefficients: stress.Coefficients
) -> str:
    """`cell`'s cards, their KVTH0 and KU0 0, in a subcircuit in GF's form,
    `_CELL`, with the estimate of `coefficients` written into it by the
    copy's code (`stress_models.transform`)."""
    lines = _definition(condition, cell)
    instance = next(line for line in lines if line.lower().startswith("m"))
    model = instance.split()[5]
    cards = [
        _COEFFICIENT.sub(r"\g<1>\g<2>0", line)
        for line in lines
        if line.startswith((".model", "+")) and line.strip() != "+"
    ]
    library = "\n".join(
        [
            ".lib fets",
            f".subckt {_CELL} d g s b w=1 l=1 nf=1 sa=0 sb=0 mult=1",
            *cards,
            f"m0 d g s b {model} delvto='{_DELVTO}' mulu0='{_MULU0}' l=l w=w nf=nf "
            "sa=sa sb=sb",
            f".ends {_CELL}",
            ".endl fets",
        ]
    )
    stated = simulation_pb2.StressSubcircuits(
        section=simulation_pb2.LibSection(file="test.spice", section="fets"),
        delvto=_DELVTO,
        mulu0=_MULU0,
    )
    written = stress_models.transform(
        model_cards.read_text(library, "test.spice"),
        "test.spice",
        stated,
        {_CELL: coefficients},
        simulation_lib.cards_of(condition.pdk).length_unit_m,
    )
    return "\n".join(written.split("\n")[1:-1]) + "\n"


def _currents(
    condition: Condition,
    polarity: Polarity,
    text: str,
    cases: Mapping[str, tuple[int, float | None]],
) -> dict[str, float]:
    """The drain current of each of `cases`, by name, a core finger of
    `polarity`, 4 times its class's least width wide and 1 um long
    (`_LENGTH_NM`), its sa and sb the case's, in nm, or none where 0: of the
    PDK's own subcircuit where the case gives no scale, or of `_CELL`,
    defined by `text`, at the case's scale of the estimate, which every
    deck includes from a file, as a module's text holds no subcircuit but
    its own (ledare/toolbox/ngspice/compile/body.rs). As only the netlister
    writes a scale on a card, and on a module's alone, `_CELL` is defined
    once for each scale, which takes it as its default (`_scaled`), and
    the copy of the descriptor with which the deck includes the file names
    each a class's cell, which a module's text may then instantiate."""
    pdk = condition.pdk
    core = pdk.device_class("core")
    simulation = simulation_lib.simulation_of(pdk)
    unit = 1e-9 / simulation_lib.cards_of(pdk).length_unit_m
    w, l = 4 * core.min_width_nm * unit, _LENGTH_NM * unit
    cell = getattr(core.descriptor, polarity).cell
    scales = sorted({scale for _, scale in cases.values() if scale is not None})
    cells = {scale: f"{_CELL}{index}" for index, scale in enumerate(scales)}
    lines = [f".subckt fingers {' '.join(f'd_{n}' for n in cases)} g s b"]
    for name, (sa_nm, scale) in cases.items():
        sa = sa_nm * unit
        lengths = f"w={w:.6g} l={l:.6g}" + (
            f" sa={sa:.6g} sb={sa:.6g}" if sa_nm else ""
        )
        of = cell if scale is None else cells[scale]
        lines.append(f"X{name} d_{name} g s b {of} {lengths}")
    lines.append(".ends fingers")
    ports = [*(f"d_{name}" for name in cases), "g", "s", "b"]
    module = circuit_pb2.Module(
        name="fingers",
        kind=circuit_pb2.Module.MANUFACTURABLE,
        ports=[
            circuit_pb2.Port(name=port, direction=circuit_pb2.Port.INOUT)
            for port in ports
        ],
        cards=cards_testing.cards("\n".join(lines) + "\n"),
    )
    fingers = Block(circuit_pb2.Package(top="fingers", modules=[module]))
    vdd = condition.vdd
    nmos = polarity == "nmos"
    rail = "gnd" if nmos else "vdd"
    bench = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    bench.add("VDD", parts.vsource(vdd), p="vdd", n="gnd")
    bench.add(
        "VG", parts.vsource(_GATE * vdd if nmos else vdd - _GATE * vdd), p="g", n="gnd"
    )
    for name in cases:
        bench.add(
            f"V{name}",
            parts.vsource(_DRAIN_V if nmos else vdd - _DRAIN_V),
            p=f"d_{name}",
            n="gnd",
        )
    bench.add(
        "DUT",
        fingers,
        g="g",
        s=rail,
        b=rail,
        **{f"d_{name}": f"d_{name}" for name in cases},
    )
    with tempfile.TemporaryDirectory() as directory:
        library = Path(directory) / "stressed.spice"
        library.write_text(
            "".join(_scaled(text, named, scale) for scale, named in cells.items())
        )
        descriptor = pdk_pb2.Pdk()
        descriptor.CopyFrom(pdk.descriptor)
        configuration = simulation_pb2.Simulation()
        configuration.CopyFrom(simulation)
        configuration.includes.append(f"{_OWN}/{library.name}")
        # Each copy a cell of the deck compiler's too, whose device is the
        # copy's one instance, `m0`.
        devices = cell_devices_pb2.CellDevices()
        devices.CopyFrom(simulation_lib.cells_of(pdk))
        for named in cells.values():
            added = descriptor.device_classes.add(name=named)
            added.nmos.cell = added.pmos.cell = named
            devices.cells.add(cell=named, devices=["m0"])
        including = dataclasses.replace(
            condition,
            pdk=simulation_lib.with_simulation(
                dataclasses.replace(pdk, descriptor=descriptor),
                configuration,
                cells=devices,
            ),
        )
        (result,) = analysed(
            bench.build("stress", [ground("gnd")]),
            [Op()],
            including,
            solve=_with_model(kernel.solve, library),
        )
    return {name: abs(result.scalar_i(f"V{name}")) for name in cases}


def _scaled(text: str, cell: str, scale: float) -> str:
    """`text`, `_CELL`'s definition, as `cell`'s, whose scale of the
    estimate is `scale` by default, in place of the copy's 0."""
    lines = text.splitlines()
    (top,) = [k for k, line in enumerate(lines) if line.startswith(".subckt")]
    header = lines[top].split()
    if header[1] != _CELL or header[-1] != f"{stress.PARAMETER}=0":
        raise AssertionError(f"not the copy's definition of {_CELL}: {lines[top]}")
    lines[top] = " ".join(
        [".subckt", cell, *header[2:-1], f"{stress.PARAMETER}={scale!r}"]
    )
    (end,) = [k for k, line in enumerate(lines) if line.startswith(".ends")]
    lines[end] = f".ends {cell}"
    return "\n".join(lines) + "\n"


class StressBsim4Test(unittest.TestCase):
    def test_the_estimate_moves_a_finger_as_bsim4_does(self) -> None:
        native = pdk_testing.load("sky130A")
        self.assertTrue(native.descriptor.diffusion_stress)
        estimated = pdk_testing.load("gf180mcuD")
        (estimate,) = stress_estimates.load(estimated)
        (condition,) = nominal.resolve(native)
        for polarity in ("nmos", "pmos"):
            (entry,) = [
                c
                for c in estimate.stress.classes
                if c.device_class == "core" and c.polarity == polarity
            ]
            coefficients = stress.Coefficients(
                kvth0=value_in(entry.kvth0, "V*m"),
                ku0=value_in(entry.ku0, "m"),
                wkvth0=value_in(entry.wkvth0, "m"),
                wku0=value_in(entry.wku0, "m"),
                reference=_REFERENCE_NM * 1e-9,
            )
            cell = getattr(native.device_class("core").descriptor, polarity).cell
            # Each case: its diffusion's length, and the scale of the
            # estimate of its finger in `_CELL`, or none, the PDK's own.
            cases: dict[str, tuple[int, float | None]] = {
                "off": (0, None),
                "reference": (_REFERENCE_NM, None),
                "plain": (_REFERENCE_NM, 0.0),
                "estimated": (_REFERENCE_NM, 1.0),
            }
            for sa_nm in _LENGTHS_NM:
                cases[f"cards{sa_nm}"] = (sa_nm, None)
                cases[f"estimate{sa_nm}"] = (sa_nm, 1.0)
            currents = _currents(
                condition, polarity, _stressed(condition, cell, coefficients), cases
            )
            plain = currents["plain"]
            # Without the estimate, the cards whose coefficients are 0 are
            # the PDK's without sa and sb, at the cards' own reference; at
            # its reference, the estimate moves the finger by nothing.
            self.assertAlmostEqual(plain / currents["off"], 1, delta=1e-6)
            self.assertAlmostEqual(currents["estimated"] / plain, 1, delta=1e-6)
            for sa_nm in _LENGTHS_NM:
                with self.subTest(polarity=polarity, sa_nm=sa_nm):
                    models = currents[f"cards{sa_nm}"] / currents["reference"]
                    whole = currents[f"estimate{sa_nm}"] / plain
                    print(
                        f"{polarity} SA {sa_nm} nm against {_REFERENCE_NM} nm: "
                        f"SKY130's cards {models - 1:+.4%}, the estimate "
                        f"{whole - 1:+.4%}"
                    )
                    self.assertGreater(abs(models - 1), 0.02)
                    self.assertAlmostEqual(
                        whole - 1, models - 1, delta=0.02 * abs(models - 1)
                    )


if __name__ == "__main__":
    unittest.main()
