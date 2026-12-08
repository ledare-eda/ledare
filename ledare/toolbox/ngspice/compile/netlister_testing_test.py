# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""`netlister_testing`, the deck compiler's netlister for Ledare's tests
through its extension `_netlister`, held to what ledare/sim/netlister.py
wrote of the same circuits on main (`716cb8b5c`), recorded there before
step 8 of proposals/done/measurement_api.md deleted it: a testbench of a cell
of fingered MOSFETs and a child placed twice on each PDK
(testdata/netlister_cell_<pdk>.spice), and the units of each draw of its
Monte Carlo sample; a testbench of ideal parts on no PDK; a module of SPICE
text at a scale of Ledare's estimate of its fingers' stress
(testdata/netlister_stressed_gf180mcuD.spice), and refused without one;
and the extension's refusal of messages that don't decode."""

from __future__ import annotations

import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.circuit import cards_testing, circuit_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.runfiles import own_path
from ledare.schematic import parts
from ledare.schematic.schematic import Block, Netlist, ground, inout
from ledare.toolbox.ngspice import simulation as simulation_lib
from ledare.toolbox.ngspice.compile import _netlister, netlister_testing

# The units of each draw that netlister.py's `Dealer` dealt of a sample of
# `_bench(_cell(pdk))`, in their order.
_DRAWS = {
    "gf180mcuD": [
        ("DUT/MN#0:mis_k", "DUT/MN#1:mis_k"),
        ("DUT/MN#0:mis_vth", "DUT/MN#1:mis_vth"),
        ("DUT/MP#0:mis_k", "DUT/MP#1:mis_k"),
        ("DUT/MP#0:mis_vth", "DUT/MP#1:mis_vth"),
    ],
    "sky130A": [
        ("DUT/MN#0:nfactor", "DUT/MN#1:nfactor"),
        ("DUT/MN#0:toxe", "DUT/MN#1:toxe"),
        ("DUT/MN#0:voff", "DUT/MN#1:voff"),
        ("DUT/MN#0:vth0", "DUT/MN#1:vth0"),
        ("DUT/MP#0:nfactor", "DUT/MP#1:nfactor"),
        ("DUT/MP#0:toxe", "DUT/MP#1:toxe"),
        ("DUT/MP#0:voff", "DUT/MP#1:voff"),
        ("DUT/MP#0:vth0", "DUT/MP#1:vth0"),
        ("DUT/X1/R#0:res_match",),
        ("DUT/X1/R#0:rend",),
        ("DUT/X2/R#0:res_match",),
        ("DUT/X2/R#0:rend",),
    ],
}

# What netlister.py wrote of `_ideal()`.
_IDEAL = """* testbench ideal_96d0bf7a21c0
CC1 out 0 1e-12
RR1 in out 1000.0
VVIN in 0 DC 1.0
"""

# netlister.py's words of `_extracted()` on gf180mcuD without a scale.
_UNSCALED = (
    "ext: X0 is an instance of a MOSFET of the PDK's classes without "
    "a scale of Ledare's estimate of the stress, which the PDK's subcircuits "
    "would take as 0, its models without the estimate, whatever the block "
    "chose: give the extracted block the block's choice (Block.stress_scale; "
    "ledare/spec/dut/block.py, `with_stress`)"
)


def _cell(pdk: pdk_lib.Pdk) -> Block:
    """A cell of the core class's NMOS and PMOS of two fingers each, and a
    child of a resistor of the PDK's first class placed twice."""
    core = pdk.device_class("core")
    (resistor_class, *_) = pdk.descriptor.resistor_classes
    resistor = pdk.resistor_class(resistor_class.name).resistor(
        l=resistor_class.min_length_nm
    )
    child = Netlist()
    child.add("R", resistor, a="a", b="b", body="b")
    placed = child.build("child", [inout("a"), inout("b")])
    netlist = Netlist()
    width, length = 2 * core.min_width_nm, core.min_length_nm
    netlist.add(
        "MN", core.nmos(w=width, l=length, fingers=2), d="out", g="in", s="vss", b="vss"
    )
    netlist.add(
        "MP", core.pmos(w=width, l=length, fingers=2), d="out", g="in", s="vdd", b="vdd"
    )
    netlist.add("X1", placed, a="in", b="vss")
    netlist.add("X2", placed, a="out", b="vdd")
    return netlist.build("cell", [inout(net) for net in ("in", "out", "vdd", "vss")])


def _bench(dut: Block) -> circuit_pb2.Package:
    """A testbench of `dut` between sources, with a load."""
    bench = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    bench.add("VDD", parts.vsource(1.8), p="vdd", n="gnd")
    bench.add("VIN", parts.vsource(0.9), p="in", n="gnd")
    bench.add("DUT", dut, **{"in": "in", "out": "out", "vdd": "vdd", "vss": "gnd"})
    bench.add("CL", parts.capacitor(1e-15), a="out", b="gnd")
    return bench.build("bench", [ground("gnd")]).package


def _ideal() -> circuit_pb2.Package:
    """A testbench of a source, a resistor and a capacitor, ideal all."""
    bench = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    bench.add("VIN", parts.vsource(1.0), p="in", n="gnd")
    bench.add("R1", parts.resistor(1e3), a="in", b="out")
    bench.add("C1", parts.capacitor(1e-12), a="out", b="gnd")
    return bench.build("ideal", [ground("gnd")]).package


def _extracted() -> circuit_pb2.Package:
    """A testbench of a module of cards, `ext`, of one gf180mcuD
    MOSFET, as an extraction writes one."""
    module = circuit_pb2.Module(
        name="ext",
        kind=circuit_pb2.Module.MANUFACTURABLE,
        ports=[
            circuit_pb2.Port(name=pin, direction=circuit_pb2.Port.INOUT)
            for pin in ("a", "b")
        ],
        cards=cards_testing.cards(
            ".subckt ext a b\n"
            "X0 b a b b nfet_03v3 w=1u l=2.8e-07 sa=3e-07 sb=3e-07\n"
            ".ends\n"
        ),
    )
    bench = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    bench.add("VA", parts.vsource(1.0), p="a", n="gnd")
    bench.add(
        "DUT", Block(circuit_pb2.Package(top="ext", modules=[module])), a="a", b="gnd"
    )
    return bench.build("bench", [ground("gnd")]).package


def _golden(name: str) -> str:
    files = runfiles.Create()
    assert files is not None
    path = files.Rlocation(
        own_path(f"ledare/toolbox/ngspice/compile/testdata/{name}.spice")
    )
    assert path is not None
    # The SPDX notice belongs to the checked-in fixture.
    return (
        Path(path)
        .read_text()
        .removeprefix(
            "* SPDX-FileCopyrightText: Lumiary AB\n"
            "* SPDX-License-Identifier: GPL-3.0-only\n\n"
        )
    )


class NetlisterTestingTest(unittest.TestCase):
    def test_a_cell_and_its_samples_draws_on_each_pdk(self) -> None:
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=name):
                pdk = pdk_testing.load(name)
                package = _bench(_cell(pdk))
                self.assertEqual(
                    netlister_testing.circuit(package, pdk),
                    _golden(f"netlister_cell_{name}"),
                )
                self.assertEqual(netlister_testing.dealt(package, pdk), _DRAWS[name])

    def test_ideal_parts_on_no_pdk(self) -> None:
        self.assertEqual(netlister_testing.circuit(_ideal(), None), _IDEAL)

    def test_a_module_of_cards_at_a_scale_of_stress(self) -> None:
        pdk = pdk_testing.load("gf180mcuD")
        self.assertEqual(
            netlister_testing.circuit(_extracted(), pdk, {"ext": 0.5}),
            _golden("netlister_stressed_gf180mcuD"),
        )
        with self.assertRaises(ValueError) as raised:
            netlister_testing.circuit(_extracted(), pdk)
        self.assertEqual(str(raised.exception), _UNSCALED)

    def test_messages_that_dont_decode_are_refused(self) -> None:
        pdk = pdk_testing.load("gf180mcuD")
        descriptor = pdk.descriptor.SerializeToString()
        simulation = simulation_lib.simulation_of(pdk).SerializeToString()
        cards = simulation_lib.cards_of(pdk).SerializeToString()
        ideal = _ideal().SerializeToString()
        with self.assertRaisesRegex(ValueError, "^the circuit doesn't decode: "):
            _netlister.circuit(b"\x0a", descriptor, simulation, cards)
        with self.assertRaisesRegex(
            ValueError, "^the PDK's descriptor doesn't decode: "
        ):
            _netlister.circuit(ideal, b"\x0a", simulation, cards)
        with self.assertRaisesRegex(
            ValueError, "^the PDK's simulator's configuration doesn't decode: "
        ):
            _netlister.circuit(ideal, descriptor, b"\x0a", cards)
        with self.assertRaisesRegex(
            ValueError, "^the PDK's cards' facts don't decode: "
        ):
            _netlister.circuit(ideal, descriptor, simulation, b"\x0a")
        for given in ((descriptor,), (descriptor, simulation)):
            with self.assertRaisesRegex(
                ValueError,
                "^a PDK's descriptor goes with its simulator's configuration and "
                "its cards' facts",
            ):
                _netlister.circuit(ideal, *given)


if __name__ == "__main__":
    unittest.main()
