"""A block's circuit on a process from its schematic alone: the Package
that its generator builds from its parameters, and the same bytes as the
circuit that its layout's action writes, for a block drawn by Python
(layout/generate.py) and for a parent that places others, Ledare's shared
chain, drawn from its stick diagram (layout/stick/stick_layout.py), as its
build wrote both; and a schematic that can't be built fails the action,
saying whose."""

from __future__ import annotations

import contextlib
import io
import tempfile
import unittest
from pathlib import Path

from google.protobuf import text_format

from ledare import schematic_circuit, units, units_pb2
from ledare.circuit import circuit_pb2, net_images_pb2
from ledare.layout import generate
from ledare.layout.inverter_case import draw_inverter
from ledare.layout.layout import Layout, layout
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.intents import Symmetric
from ledare.schematic.schematic import (
    Netlist,
    SchematicError,
    generator,
    ground,
    inp,
    out,
    supply,
)
from ledare.tests.chain_fixture import testing
from ledare.tests.chain_fixture.chain import chain

_PDKS = ("gf180mcuD", "sky130A")
_PORTS = [inp("a"), out("y"), supply("vdd"), ground("vss")]


@generator(parameters=units_pb2.Length, ports=_PORTS)
def inverter(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """An inverter whose NMOS is `p` wide and its PMOS twice as wide."""
    core = pdk.device_class("core")
    width, length = units.length_nm(p), core.min_length_nm
    netlist.add("MP", core.pmos(w=2 * width, l=length), d="y", g="a", s="vdd", b="vdd")
    netlist.add("MN", core.nmos(w=width, l=length), d="y", g="a", s="vss", b="vss")


@layout(schematic=inverter)
def inverter_layout(p: units_pb2.Length, layout: Layout) -> None:
    draw_inverter(layout)


@generator(
    parameters=units_pb2.Length,
    ports=[inp("inp"), inp("inn"), out("outp"), out("outn"), ground("vss")],
)
def pair(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """A differential pair whose two sides are mirror images, `p` wide."""
    core = pdk.device_class("core")
    device = core.nmos(w=units.length_nm(p), l=core.min_length_nm)
    netlist.add("M1", device, d="outn", g="inp", s="tail", b="vss")
    netlist.add("M2", device, d="outp", g="inn", s="tail", b="vss")
    netlist.add("M0", device, d="tail", g="vss", s="vss", b="vss")
    netlist.add_intents(Symmetric(("M1", "M2")))


@generator(parameters=units_pb2.Length, ports=_PORTS)
def unbuildable(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    raise SchematicError("the test's schematic can't be built")


def _main(directory: Path, reference: str, pdk: str, parameters: str = "um: 2") -> Path:
    """Runs the action on `reference`, a generator in this module or
    "module:function" elsewhere, at `parameters`, 2 um by default, on
    `pdk`: the circuit's path."""
    (directory / "parameters.txtpb").write_text(parameters)
    written = directory / f"{pdk}_schematic_circuit.binpb"
    name = reference.rpartition(":")[2]
    schematic_circuit.main(
        [
            f"--generator={reference if ':' in reference else f'{__name__}:{name}'}",
            f"--parameters-file={directory / 'parameters.txtpb'}",
            f"--pdk={pdk}",
            f"--block=//test:{name}",
            f"--circuit={written}",
            f"--images={directory / f'{pdk}_net_images.binpb'}",
        ]
    )
    return written


def _layout_circuit(directory: Path, reference: str, pdk: str) -> Path:
    """The circuit that the layout action of `reference`, a layout
    generator in this module, writes at 2 um on `pdk`."""
    outputs = {
        flag: directory / f"{pdk}_layout_{flag}"
        for flag in ("gds", "cells", "drawing", "spice", "circuit")
    }
    generate.main(
        [
            f"--layout={__name__}:{reference}",
            f"--parameters-file={directory / 'parameters.txtpb'}",
            f"--pdk={pdk}",
            f"--block=//test:{reference}",
            *(f"--{flag}={path}" for flag, path in outputs.items()),
        ]
    )
    return outputs["circuit"]


class SchematicCircuitTest(unittest.TestCase):
    def test_the_generators_package(self) -> None:
        """The shared chain's, at its built parameters, which its build
        wrote too."""
        for pdk in _PDKS:
            with self.subTest(pdk=pdk), tempfile.TemporaryDirectory() as d:
                p = testing.parameters(pdk)
                written = _main(
                    Path(d),
                    "ledare.tests.chain_fixture.chain:chain",
                    pdk,
                    text_format.MessageToString(p),
                )
                block = chain(p, pdk_lib.load(pdk))
                self.assertEqual(
                    block.package.SerializeToString(deterministic=True),
                    written.read_bytes(),
                )
                self.assertEqual(
                    testing.built("chain", pdk).schematic_circuit.read_bytes(),
                    written.read_bytes(),
                )
                # The chain's module and its two stages'.
                self.assertEqual(3, len(block.package.modules))

    def test_the_layouts_circuit(self) -> None:
        """The same bytes as the layout's action writes: of an inverter
        drawn by Python here, and of a parent, whose children's modules its
        own layout doesn't draw, the shared chain, whose diagram's draw
        step wrote its circuit in its build."""
        for pdk in _PDKS:
            with (
                self.subTest(pdk=pdk, block="inverter"),
                tempfile.TemporaryDirectory() as d,
            ):
                written = _main(Path(d), "inverter", pdk)
                drawn = _layout_circuit(Path(d), "inverter_layout", pdk)
                self.assertEqual(drawn.read_bytes(), written.read_bytes())
            with self.subTest(pdk=pdk, block="chain"):
                built = testing.built("chain", pdk)
                self.assertEqual(
                    built.circuit.read_bytes(), built.schematic_circuit.read_bytes()
                )

    def test_the_images_of_the_nets(self) -> None:
        """The nets' images under the schematic's pairs, as
        `symmetry.partial` gives them: the pair's sides', and none of the
        nets on the axis."""
        with tempfile.TemporaryDirectory() as d:
            _main(Path(d), "pair", "sky130A")
            images = net_images_pb2.NetImages.FromString(
                (Path(d) / "sky130A_net_images.binpb").read_bytes()
            )
            self.assertEqual(
                [
                    ("inn", "inp"),
                    ("inp", "inn"),
                    ("outn", "outp"),
                    ("outp", "outn"),
                ],
                [(i.net, i.image) for i in images.images],
            )
            self.assertEqual("", images.no_symmetry)

    def test_no_images_where_the_pairs_are_no_symmetry(self) -> None:
        """A package whose pairs are no symmetry, which validation refuses
        of a schematic, has no images, and says why, as `Layout.state`
        reads none."""
        package = circuit_pb2.Package()
        package.CopyFrom(pair(units.um(2), pdk_lib.load("sky130A")).package)
        (module,) = package.modules
        (m2,) = (d for d in module.netlist.devices if d.name == "M2")
        m2.mosfet.g = "tail"
        images = schematic_circuit.images(package, module.name)
        self.assertEqual([], list(images.images))
        self.assertIn("not a symmetry", images.no_symmetry)

    def test_a_schematic_that_cant_be_built_says_whose(self) -> None:
        stderr = io.StringIO()
        with (
            tempfile.TemporaryDirectory() as d,
            contextlib.redirect_stderr(stderr),
            self.assertRaisesRegex(SchematicError, "the test's schematic"),
        ):
            _main(Path(d), "unbuildable", "sky130A")
        self.assertIn(
            "The schematic of //test:unbuildable on sky130A can't be built",
            stderr.getvalue(),
        )


if __name__ == "__main__":
    unittest.main()
