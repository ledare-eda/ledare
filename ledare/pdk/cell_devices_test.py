# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Holds each PDK's file of the devices that ngspice builds of each
subcircuit cell of its classes, `<pdk>_cell_devices.txtpb`
(cell_devices.proto), by which every deck's
capture of the operating point names their noise (the deck compiler,
ledare/toolbox/ngspice/compile/deck.rs), to what ngspice builds: a testbench of a device of each class's cell, of
either polarity of each MOSFET class, and of each capacitor class's
`extracted_cell` in a module of cards, simulated with each of the
PDK's devices listed by `show all`. A cell that is a model, as GF180MCU's
diodes, is its own device, and has no entry."""

from __future__ import annotations

import subprocess
import tempfile
import unittest
from collections import defaultdict
from pathlib import Path

from python.runfiles import runfiles

from ledare.circuit import cards_testing, circuit_pb2
from ledare.pdk import cell_devices_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import simulation as simulation_lib
from ledare.pdk import testing as pdk_testing
from ledare.runfiles import own_path
from ledare.schematic import parts
from ledare.schematic.schematic import Block, Netlist, ground
from ledare.sim import kernel
from ledare.spec.conditions import nominal
from ledare.spec.measurements.framework.measured import compiled
from ledare.spec.measurements.framework.protocol import fixture_proto
from ledare.spec.measurements.measurement_type import Op, Simulation
from ledare.spec.measurements.protocol import simulation_proto

_PDKS = ("gf180mcuD", "sky130A")


def _extracted(pdk: pdk_lib.Pdk) -> Block | None:
    """A module of cards with an X card of each capacitor class's
    `extracted_cell`, of the class's least size; None where no class has
    one."""
    simulation = simulation_lib.simulation_of(pdk)
    cards = []
    for k, c in enumerate(pdk.descriptor.capacitor_classes):
        if not c.extracted_cell:
            continue
        width = repr(c.min_width_nm * 1e-9 / simulation.length_unit_m)
        length = repr(c.min_length_nm * 1e-9 / simulation.length_unit_m)
        cards.append(
            f"XC{k} a b {c.extracted_cell} {c.spice.width}={width} "
            f"{c.spice.length}={length}\n"
        )
    if not cards:
        return None
    module = circuit_pb2.Module(
        name="cells_extracted",
        kind=circuit_pb2.Module.MANUFACTURABLE,
        ports=[circuit_pb2.Port(name="a"), circuit_pb2.Port(name="b")],
        cards=cards_testing.cards(
            ".subckt cells_extracted a b\n" + "".join(cards) + ".ends\n"
        ),
    )
    return Block(circuit_pb2.Package(top=module.name, modules=[module]))


def _bench(pdk: pdk_lib.Pdk) -> tuple[Block, dict[str, str]]:
    """The testbench, and the cell of each instance of a subcircuit cell in
    it, by its path in the flattened circuit, as ngspice names it."""
    descriptor = pdk.descriptor
    netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    netlist.add("VDD", parts.vsource(1.0), p="vdd", n="gnd")
    cells: dict[str, str] = {}
    for k, c in enumerate(descriptor.device_classes):
        devices = pdk.device_class(c.name)
        size = {"w": devices.min_width_nm, "l": devices.min_length_nm}
        for polarity, part in (
            ("n", devices.nmos(**size)),
            ("p", devices.pmos(**size)),
        ):
            name = f"M{polarity}{k}"
            netlist.add(name, part, d="vdd", g="vdd", s="gnd", b="gnd")
            cells[f"x{name}".lower()] = part.cell
    for k, c in enumerate(descriptor.resistor_classes):
        resistor = pdk.resistor_class(c.name).resistor(l=c.min_length_nm)
        netlist.add(f"R{k}", resistor, a="vdd", b="gnd", body="gnd")
        cells[f"xr{k}"] = c.cell
    for k, c in enumerate(descriptor.capacitor_classes):
        capacitor = pdk.capacitor_class(c.name).capacitor(
            w=c.min_width_nm, l=c.min_length_nm
        )
        netlist.add(f"C{k}", capacitor, a="vdd", b="gnd")
        cells[f"xc{k}"] = c.cell
        if c.extracted_cell:
            cells[f"xe.xc{k}"] = c.extracted_cell
    for k, c in enumerate(descriptor.diode_classes):
        diode = pdk.diode_class(c.name).diode(w=c.min_width_nm, l=c.min_length_nm)
        # Reverse-biased.
        netlist.add(f"D{k}", diode, a="gnd", c="vdd")
        if c.spice.subcircuit:
            cells[f"xd{k}"] = c.cell
    extracted = _extracted(pdk)
    if extracted is not None:
        netlist.add("E", extracted, a="vdd", b="gnd")
    return netlist.build("cells", [ground("gnd")]), cells


def _listed(pdk: pdk_lib.Pdk) -> dict[str, list[str]]:
    """The devices of each subcircuit cell, by the cell's name in lower
    case, as the PDK's file of them, compiled, lists them
    (`<pdk>_cell_devices.binpb`, which the deck compiler reads)."""
    files = runfiles.Create()
    assert files is not None
    path = files.Rlocation(own_path(f"pdks/{pdk.name}/{pdk.name}_cell_devices.binpb"))
    assert path is not None
    message = cell_devices_pb2.CellDevices.FromString(Path(path).read_bytes())
    return {c.cell.lower(): sorted(c.devices) for c in message.cells}


class CellDevicesTest(unittest.TestCase):
    def test_each_subcircuit_cell_lists_what_ngspice_builds_of_it(self) -> None:
        for name in _PDKS:
            with self.subTest(pdk=name):
                pdk = pdk_testing.load(name)
                bench, cells = _bench(pdk)
                listed = _listed(pdk)
                # One entry of each subcircuit cell, and of no other.
                self.assertEqual(
                    sorted(listed), sorted({cell.lower() for cell in cells.values()})
                )
                (condition,) = nominal.resolve(pdk)
                (planned,) = compiled(
                    fixture_proto(bench),
                    [simulation_proto(Simulation(analyses=(Op(),)))],
                    condition,
                )
                # The compiled deck with a listing of every device that
                # ngspice built, `show all`, which no deck that the compiler
                # writes holds, and which the solver kernel, running no deck
                # of a command that the compiler doesn't write
                # (ledare/toolbox/ngspice/solver/commands.rs), refuses: the
                # test runs the pinned ngspice on it itself, as the kernel
                # would, of the models' root and the session's directory in
                # place of the deck's placeholders and its startup lines in
                # its `.spiceinit`.
                deck = planned.request.deck.replace(
                    ".endc\n",
                    f"set show_exact\nshow all > {kernel.OUTPUT}/all.show\n.endc\n",
                )
                ngspice, environment = kernel.ngspice()
                with tempfile.TemporaryDirectory() as directory:
                    where = Path(directory)
                    (where / "deck.cir").write_text(
                        deck.replace(kernel.OUTPUT, ".").replace(
                            kernel.MODELS, str(pdk_lib.models_root(pdk))
                        )
                    )
                    (where / ".spiceinit").write_text(
                        "".join(f"{line}\n" for line in planned.request.spiceinit)
                    )
                    ran = subprocess.run(
                        [ngspice, "-b", "deck.cir"],
                        cwd=where,
                        env={
                            **environment,
                            "HOME": str(where),
                            "PATH": "/usr/bin:/bin",
                        },
                        capture_output=True,
                        timeout=300,
                        check=False,
                    )
                    self.assertEqual(ran.returncode, 0, ran.stderr.decode())
                    shown = (where / "all.show").read_bytes()
                # Each device's name, "<letter>.<path>.<name>", by its path.
                built: dict[str, list[str]] = defaultdict(list)
                for line in shown.decode().split("\n"):
                    words = line.split()
                    if words[:1] != ["device"]:
                        continue
                    for device in words[1:]:
                        if "." in device:
                            path, inner = device.split(".", 1)[1].rsplit(".", 1)
                            built[path].append(inner)
                self.assertEqual(
                    {path: sorted(devices) for path, devices in built.items()},
                    {path: listed[cell.lower()] for path, cell in cells.items()},
                )


if __name__ == "__main__":
    unittest.main()
