"""Tests resistor_routing.py: another net's conductor over or under a
resistor's strip, of a class that the PDK's answer names, on each PDK's
poly_high resistor as the PDK's device library draws it, with shapes
added over and under it."""

from __future__ import annotations

import unittest

from ledare import units
from ledare.layout.cell import Cell
from ledare.layout.devices import passives
from ledare.layout.geometry import Rect
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import signoff as signoff_lib
from ledare.pdk import signoff_pb2
from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Block, Netlist, ground, inout
from ledare.signoff import report_pb2
from ledare.signoff.passive_units import units as found_units
from ledare.signoff.resistor_routing import resistor_routing

PDKS = ("gf180mcuD", "sky130A")

# What the check holds a PDK to here: the poly_high class, whatever the
# PDK's own answer, so that each PDK's layout of it is tried.
HELD = signoff_pb2.RoutingOverResistors(
    limits=signoff_pb2.ResistorClasses(classes=["poly_high"]),
    guideline=True,
    source="a test's",
)


def _resistor(pdk: Pdk, shorted: bool = False) -> Block:
    """R, of `pdk`'s poly_high, 10 um long, from a to b, its body on vss;
    `shorted`, from a to a, as a dummy strip is."""
    netlist = Netlist()
    netlist.add(
        "R",
        pdk.resistor_class("poly_high").resistor(l=units.um(10)),
        a="a",
        b="a" if shorted else "b",
        body="vss",
    )
    ports = [inout("a")] + ([] if shorted else [inout("b")])
    return netlist.build("resistor", [*ports, ground("vss")])


def _findings(
    pdk: Pdk,
    *shapes: tuple[str, str],
    answer: signoff_pb2.RoutingOverResistors = HELD,
    shorted: bool = False,
) -> list[report_pb2.SignoffFinding]:
    """The check's findings of R as the PDK's device library draws it
    (`passives.resistors`), unrouted, with a shape across the middle of its
    strip, as wide as its body, a fifth of its length, for each of
    `shapes`, (layer, net)."""
    block = _resistor(pdk, shorted)
    tech = Tech(pdk)
    (device,) = block.module.netlist.devices
    drawing = passives.matched_heads(
        tech, passives.resistors(tech, [("R", device.pdk_resistor)])
    )
    drawn = [(s.layer, s.rect, s.net) for s in drawing.shapes]

    def cell_of(extra: list[tuple[str, Rect, str]]) -> Cell:
        cell = Cell(block.name)
        for layer, rect, net in (*drawn, *extra):
            cell.add(layer, rect, net)
        cell.freeze()
        return cell

    (strip,) = found_units(cell_of([]), block.package, pdk.descriptor.layout)
    body = strip.body
    middle = Rect(
        body.x0, body.cy - body.height // 10, body.x1, body.cy + body.height // 10
    )
    cell = cell_of([(layer, middle, net) for layer, net in shapes])
    return resistor_routing.findings(cell, block.package, Tech(pdk), answer)


class FindingsTest(unittest.TestCase):
    def test_another_nets_wire_over_the_strip(self) -> None:
        """Another net's metal across a fifth of the strip is a finding of
        its resistor, which names the layer and the net; one of its own
        terminals', a's, or of its body's, isn't."""
        for name in PDKS:
            with self.subTest(pdk=name):
                pdk = pdk_lib.load(name)
                (finding,) = _findings(pdk, ("m3", "x"))
                self.assertEqual(finding.item, "R")
                self.assertEqual(finding.hazard, resistor_routing.HAZARD)
                self.assertEqual(finding.source, "a test's")
                self.assertTrue(finding.guideline)
                self.assertEqual(
                    finding.context, "20 % of a strip's body under m3 of x"
                )
                self.assertEqual(_findings(pdk, ("m3", "a"), ("m2", "vss")), [])

    def test_a_shorted_resistor_is_held_too(self) -> None:
        """A resistor whose ends are one net, as a dummy strip is, couples
        to what crosses its body as any does: another net's metal over it is
        a finding, its own net's isn't."""
        for name in PDKS:
            with self.subTest(pdk=name):
                pdk = pdk_lib.load(name)
                (finding,) = _findings(pdk, ("m3", "x"), shorted=True)
                self.assertEqual(finding.item, "R")
                self.assertEqual(
                    _findings(pdk, ("m3", "a"), ("m2", "vss"), shorted=True), []
                )

    def test_another_nets_diffusion_under_the_strip(self) -> None:
        """Another net's diffusion under the strip, which GF180MCU's MP.10
        names with metal and poly, is a finding too, the strip over it."""
        pdk = pdk_lib.load("sky130A")
        (finding,) = _findings(pdk, ("diff", "x"), ("m4", "y"))
        self.assertEqual(
            finding.context, "20 % of a strip's body under m4 of y and over diff of x"
        )

    def test_only_the_classes_that_the_answer_names(self) -> None:
        """A resistor of a class that the answer doesn't name, and an
        answer that leaves the hazard unchecked, as gf180mcuD's does, hold
        nothing; sky130A's own answer names poly_high."""
        pdk = pdk_lib.load("gf180mcuD")
        other = signoff_pb2.RoutingOverResistors()
        other.CopyFrom(HELD)
        other.limits.classes[:] = ["poly_p"]
        self.assertEqual(_findings(pdk, ("m3", "x"), answer=other), [])
        gf180 = signoff_lib.load(pdk).routing_over_resistors
        self.assertEqual(gf180.WhichOneof("answer"), "unchecked")
        self.assertEqual(_findings(pdk, ("m3", "x"), answer=gf180), [])
        sky130 = pdk_lib.load("sky130A")
        answer = signoff_lib.load(sky130).routing_over_resistors
        self.assertEqual(list(answer.limits.classes), ["poly_high"])
        self.assertEqual(len(_findings(sky130, ("m3", "x"), answer=answer)), 1)


if __name__ == "__main__":
    unittest.main()
