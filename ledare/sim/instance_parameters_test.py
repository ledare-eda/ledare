# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Every instance parameter that the netlister writes for a PDK's devices is
one that the device's subcircuit declares in the PDK's models. ngspice
ignores an unknown parameter on a subcircuit's instance without a word
(proposals/done/gradient.md found so for `delvto`), so a descriptor that named
one wrongly would simulate the device as if it weren't given. `m`, which
ngspice takes as the multiplier of any subcircuit's instance, needs no
declaring. The mismatch parameters (`mm_*`) are declared only in the copy
of the models that deals mismatch, which mismatch_models checks, and the
scale of Ledare's estimate of the stress (`stress.PARAMETER`), which only an
extracted module's instances carry, only in Ledare's copies of the models,
which ledare/pdk/stress_subcircuits_test.py checks. A diode
of a model, a D device (GF180MCU's), takes ngspice's own parameters, of
which ngspice refuses one that it doesn't know; a diode of a subcircuit
(SKY130's) is held as a subcircuit is."""

from __future__ import annotations

import re
import unittest
from collections.abc import Iterator
from pathlib import Path

from ledare.circuit import circuit_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import pdk_pb2
from ledare.pdk import testing as pdk_testing
from ledare.toolbox.ngspice import simulation as simulation_lib
from ledare.toolbox.ngspice.compile.subcircuits import subcircuits

_PDKS = ("gf180mcuD", "sky130A")
_SUBCKT = re.compile(r"^\.subckt\s+(\S+)(.*)$", re.IGNORECASE)
_PARAM = re.compile(r"^\.param\b(.*)$", re.IGNORECASE)
_ASSIGNED = re.compile(r"([A-Za-z_]\w*)\s*=")
# ngspice's multiplier of a subcircuit's instance.
_BUILT_IN = {"m"}


def _models(root: Path, name: str) -> Iterator[Path]:
    """The PDK's model files, as pdk_test finds its cells in them."""
    spice = root / name / "libs.tech" / "ngspice"
    for directory in (spice, root / name / "libs.ref"):
        if directory.exists():
            yield from directory.rglob("*.spice")
    yield from spice.glob("*.ngspice")


def _declared(root: Path, name: str) -> dict[str, set[str]]:
    """Each subcircuit's parameters, by its name in lower case: those on its
    .subckt line, and on the .param lines straight after it, which SKY130's
    subcircuits declare theirs on, with their continuation lines."""
    found: dict[str, set[str]] = {}
    for path in _models(root, name):
        lines = path.read_text(errors="replace").splitlines()
        for i, line in enumerate(lines):
            header = _SUBCKT.match(line.strip())
            if header is None:
                continue
            words = [header.group(2)]
            for after in lines[i + 1 :]:
                stripped = after.strip()
                if stripped.startswith("+"):
                    words.append(stripped[1:])
                    continue
                if not stripped or stripped.startswith("*"):
                    continue
                param = _PARAM.match(stripped)
                if param is None:
                    break
                words.append(param.group(1))
            names = _ASSIGNED.findall(" ".join(words))
            found.setdefault(header.group(1).lower(), set()).update(
                n.lower() for n in names
            )
    return found


def _package(descriptor: pdk_pb2.Pdk) -> circuit_pb2.Package:
    """A module with a device of each of the descriptor's classes: each
    MOSFET of two fingers twice over, so that the netlister writes its
    fingers and its multiplier, each resistor and capacitor twice, and each
    diode of a subcircuit."""
    devices: list[circuit_pb2.Device] = []
    for c in descriptor.device_classes:
        for polarity, kind in (
            (circuit_pb2.NMOS, c.nmos),
            (circuit_pb2.PMOS, c.pmos),
        ):
            mosfet = circuit_pb2.Mosfet(
                d="a",
                g="b",
                s="vss",
                b="vss",
                cell=kind.cell,
                device_class=c.name,
                polarity=polarity,
                finger_width_nm=max(kind.min_finger_width_nm, 1000),
                length_nm=max(kind.min_length_nm, 1000),
                fingers=2,
                multiplier=2,
            )
            devices.append(circuit_pb2.Device(name=f"M{len(devices)}", mosfet=mosfet))
    for r in descriptor.resistor_classes:
        resistor = circuit_pb2.PdkResistor(
            a="a",
            b="b",
            body="vss",
            cell=r.cell,
            device_class=r.name,
            width_nm=r.fixed_width_nm or 1000,
            length_nm=5000,
            multiplier=2,
        )
        devices.append(
            circuit_pb2.Device(name=f"R{len(devices)}", pdk_resistor=resistor)
        )
    for k in descriptor.capacitor_classes:
        capacitor = circuit_pb2.PdkCapacitor(
            a="b",
            b="vss",
            cell=k.cell,
            device_class=k.name,
            width_nm=5000,
            length_nm=5000,
            multiplier=2,
        )
        devices.append(
            circuit_pb2.Device(name=f"C{len(devices)}", pdk_capacitor=capacitor)
        )
    for d in descriptor.diode_classes:
        if not d.spice.subcircuit:
            continue
        diode = circuit_pb2.PdkDiode(
            a="vss",
            c="a",
            cell=d.cell,
            device_class=d.name,
            width_nm=1000,
            length_nm=1000,
        )
        devices.append(circuit_pb2.Device(name=f"D{len(devices)}", pdk_diode=diode))
    module = circuit_pb2.Module(
        name="classes",
        kind=circuit_pb2.Module.MANUFACTURABLE,
        ports=[circuit_pb2.Port(name=net) for net in ("a", "b", "vss")],
        netlist=circuit_pb2.Netlist(nets=["a", "b", "vss"], devices=devices),
    )
    return circuit_pb2.Package(top="classes", modules=[module])


def _cells(descriptor: pdk_pb2.Pdk) -> set[str]:
    """The cells of the descriptor's classes, in lower case."""
    cells = {c.nmos.cell.lower() for c in descriptor.device_classes}
    cells |= {c.pmos.cell.lower() for c in descriptor.device_classes}
    cells |= {c.cell.lower() for c in descriptor.resistor_classes}
    cells |= {c.cell.lower() for c in descriptor.capacitor_classes}
    cells |= {c.cell.lower() for c in descriptor.diode_classes if c.spice.subcircuit}
    return cells


def _written(pdk: pdk_lib.Pdk) -> dict[str, set[str]]:
    """The instance parameters that the netlister writes for each class's
    cell, on `pdk`, by the cell's name in lower case."""
    descriptor = pdk.descriptor
    cells = _cells(descriptor)
    written: dict[str, set[str]] = {}
    for line in subcircuits(
        _package(descriptor), pdk, simulation_lib.cards_of(pdk)
    ).splitlines():
        words = line.split()
        cell = next((w.lower() for w in words if w.lower() in cells), None)
        if cell is not None:
            names = {w.split("=", 1)[0].lower() for w in words if "=" in w}
            written.setdefault(cell, set()).update(names)
    return written


class InstanceParametersTest(unittest.TestCase):
    def test_each_written_parameter_is_declared(self) -> None:
        for name in _PDKS:
            loaded = pdk_testing.load(name)
            descriptor = loaded.descriptor
            cards = simulation_lib.cards_of(loaded)
            self.assertEqual(cards.mosfet_form, cards.SUBCIRCUIT)
            declared = _declared(pdk_lib.root(loaded), name)
            written = _written(loaded)
            # Each class's cell written, none skipped unchecked.
            self.assertEqual(set(written), _cells(descriptor))
            for cell, parameters in sorted(written.items()):
                with self.subTest(pdk=name, cell=cell):
                    self.assertIn(cell, declared, f"no .subckt defines {cell}")
                    self.assertEqual(
                        sorted(parameters - declared[cell] - _BUILT_IN),
                        [],
                        f"{cell}'s subcircuit declares {sorted(declared[cell])}",
                    )

    def test_an_undeclared_parameter_is_found(self) -> None:
        # A descriptor that names the capacitor's parallel count as one that
        # its subcircuit doesn't declare: ngspice would ignore it.
        descriptor = pdk_pb2.Pdk()
        descriptor.CopyFrom(pdk_testing.load("sky130A").descriptor)
        descriptor.capacitor_classes[0].spice.parallel = "multiplier"
        cell = descriptor.capacitor_classes[0].cell.lower()
        self.assertIn(
            "multiplier",
            _written(
                simulation_lib.with_simulation(
                    descriptor,
                    simulation_lib.simulation_of(pdk_testing.load("sky130A")),
                    simulation_lib.cards_of(pdk_testing.load("sky130A")),
                )
            )[cell],
        )
        declared = _declared(pdk_lib.root(pdk_testing.load("sky130A")), "sky130A")
        self.assertNotIn("multiplier", declared[cell])


if __name__ == "__main__":
    unittest.main()
