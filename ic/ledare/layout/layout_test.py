from __future__ import annotations

import unittest

import numpy as np

from ic.ledare import units
from ic.ledare.layout.layout import Layout, LayoutError, Port, layout
from ic.ledare.parameters_pb2 import NoParameters
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic.schematic import (
    Block,
    Generator,
    Netlist,
    ground,
    inout,
    inp,
)


def _nfet_block(pdk: pdk_lib.Pdk) -> Block:
    netlist = Netlist()
    core = pdk.device_class("core")
    netlist.add(
        "M1",
        core.nmos(w=units.um(1), l=units.um(0.5), fingers=2),
        d="d",
        g="g",
        s="s",
        b="s",
    )
    netlist.add(
        "R1",
        pdk.resistor_class("poly_high").resistor(l=units.um(10)),
        a="d",
        b="g",
        body="s",
    )
    return netlist.build("nfet", [inout("d"), inp("g"), ground("s")])


def _nfet(params: NoParameters, pdk: pdk_lib.Pdk) -> Block:
    return _nfet_block(pdk)


def _pair_block(
    pdk: pdk_lib.Pdk, width_um: float = 0.5, fingers: int = 1, multiplier: int = 2
) -> Block:
    netlist = Netlist()
    core = pdk.device_class("core")
    for name, width in (("M1", 0.5), ("M2", width_um)):
        netlist.add(
            name,
            core.nmos(
                w=units.um(width * fingers),
                l=units.um(0.5),
                fingers=fingers,
                multiplier=multiplier,
            ),
            d=f"d{name[1]}",
            g=f"g{name[1]}",
            s="s",
            b="s",
        )
    return netlist.build(
        "pair", [inout("d1"), inout("d2"), inp("g1"), inp("g2"), ground("s")]
    )


def _center(port: Port) -> tuple[float, float]:
    x, y = np.asarray(port.center, dtype=float)
    return round(float(x), 6), round(float(y), 6)


nfet = Generator("nfet", NoParameters, _nfet)


class LayoutTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_lib.load("gf180mcuD")
        self.layout = Layout(_nfet_block(self.pdk), self.pdk)

    def test_mosfet_has_the_schematic_size(self) -> None:
        mosfet = self.layout.mosfet("M1")
        # Two fingers: three source/drain contacts and two gates.
        gates = [
            name
            for name in mosfet.ports
            if name.endswith("_gate_E") and "row0_col" in name
        ]
        self.assertEqual(len(gates), 2)

    def test_mosfet_size_comes_from_the_schematic(self) -> None:
        with self.assertRaisesRegex(LayoutError, "width come from the schematic"):
            self.layout.mosfet("M1", width=2.0)

    def test_mosfet_must_be_a_mosfet_in_the_schematic(self) -> None:
        with self.assertRaisesRegex(LayoutError, "no device 'M2'"):
            self.layout.mosfet("M2")
        with self.assertRaisesRegex(LayoutError, "R1 is not a MOSFET"):
            self.layout.mosfet("R1")

    def test_pin_must_be_a_port(self) -> None:
        mosfet = self.layout.top << self.layout.mosfet("M1")
        with self.assertRaisesRegex(LayoutError, "no port 'x'"):
            self.layout.pin(mosfet.ports["gate_W"], "x")

    def test_pin_must_be_on_metal(self) -> None:
        mosfet = self.layout.top << self.layout.mosfet("M1")
        poly = next(p for name, p in mosfet.ports.items() if "col0_gate_W" in name)
        with self.assertRaisesRegex(LayoutError, "not a metal"):
            self.layout.pin(poly, "g")

    def test_pair_is_symmetric_about_its_centre(self) -> None:
        pair = Layout(_pair_block(self.pdk), self.pdk).pair("M1", "M2")
        for terminal in ("source", "drain", "gate"):
            ax, ay = _center(pair.ports[f"A_{terminal}_W"])
            bx, by = _center(pair.ports[f"B_{terminal}_E"])
            self.assertEqual((ax, ay), (-bx, -by), terminal)
        # Each device's wires are on its own side.
        self.assertGreater(_center(pair.ports["A_drain_W"])[1], 0)

    def test_pair_must_have_one_size(self) -> None:
        layout = Layout(_pair_block(self.pdk, width_um=1), self.pdk)
        with self.assertRaisesRegex(LayoutError, "M1 and M2 differ in size"):
            layout.pair("M1", "M2")

    def test_pair_has_a_column_per_multiplier(self) -> None:
        g = self.layout.glayout
        for fingers, multiplier in ((1, 2), (2, 1), (2, 3)):
            block = _pair_block(self.pdk, fingers=fingers, multiplier=multiplier)
            pair = Layout(block, self.pdk).pair("M1", "M2")
            layers = pair.flatten().get_polygons(by_spec=True)

            def polygons(layer: str) -> list[np.ndarray]:
                return [np.asarray(p, dtype=float) for p in layers[g.get_glayer(layer)]]

            gates = np.concatenate(polygons("poly"))
            low, high = gates.min(axis=0), gates.max(axis=0)
            # Diffusion across the gates, not the tie ring's.
            rows = [
                p
                for p in polygons("active_diff")
                if low[1] < p[:, 1].min()
                and p[:, 1].max() < high[1]
                and low[0] < p[:, 0].mean() < high[0]
            ]
            self.assertEqual(len(rows), 2 * multiplier, (fingers, multiplier))

    def test_wires_join_ports_facing_one_way(self) -> None:
        layout = Layout(_pair_block(self.pdk), self.pdk)
        pair = layout.top << layout.pair("M1", "M2")
        with self.assertRaisesRegex(LayoutError, "all face east or all west"):
            layout.wires([[pair.ports["A_drain_W"], pair.ports["A_drain_E"]]])
        with self.assertRaisesRegex(LayoutError, "two or more ports"):
            layout.wires([[pair.ports["A_drain_W"]]])
        with self.assertRaisesRegex(LayoutError, "not below met2"):
            layout.wires(
                [[pair.ports["A_drain_W"], pair.ports["B_drain_W"]]], layer="met2"
            )

    def test_wires_keep_nets_apart(self) -> None:
        layout = Layout(_pair_block(self.pdk), self.pdk)
        pair = layout.top << layout.pair("M1", "M2")
        before = {ref.name for ref in layout.top.references}
        layout.wires(
            [
                [pair.ports["A_source_W"], pair.ports["B_source_W"]],
                [pair.ports["A_drain_W"], pair.ports["A_gate_W"]],
            ],
            mirror=[
                [pair.ports["B_source_E"], pair.ports["A_source_E"]],
                [pair.ports["B_drain_E"], pair.ports["B_gate_E"]],
            ],
        )
        # A via where each wire meets its track.
        vias = [ref for ref in layout.top.references if ref.name not in before]
        xs = sorted({round(float(np.asarray(ref.center)[0]), 6) for ref in vias})
        self.assertEqual(len(xs), 4)
        # Two tracks a side, mirrored, a pitch apart.
        self.assertEqual(xs[:2], sorted(-x for x in xs[2:]))
        self.assertAlmostEqual(xs[1] - xs[0], layout.wire_pitch())

    def test_every_port_needs_a_pin(self) -> None:
        mosfet = self.layout.top << self.layout.mosfet("M1")
        self.layout.pin(mosfet.ports["gate_W"], "g")
        with self.assertRaisesRegex(LayoutError, "port d, s has no pin"):
            self.layout.finish()

    def test_finished_layout_is_named_after_the_module(self) -> None:
        @layout(schematic=nfet)
        def nfet_layout(params: NoParameters, layout: Layout) -> None:
            mosfet = layout.top << layout.mosfet("M1")
            for port, net in (("gate_W", "g"), ("drain_E", "d"), ("source_E", "s")):
                layout.pin(mosfet.ports[port], net)

        component = nfet_layout(NoParameters(), self.pdk)
        self.assertEqual(component.name, nfet(NoParameters(), self.pdk).name)
        self.assertEqual(
            sorted(label.text for label in component.labels), ["d", "g", "s"]
        )


if __name__ == "__main__":
    unittest.main()
