# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The routing over resistors' fixtures (fixture_files.py): each PDK's
poly_high resistor R, 10 um long, from a to b, its body on vss, as the PDK's
device library draws it (`passives.resistors`), unrouted, with a shape
across the middle of its strip, as wide as its body, a fifth of its length,
for each of the case's (layer, net):

- `m3_x`: another net's metal; `m3_a_m2_vss`, its own terminal's and its
  body's;
- `shorted_m3_x`, `shorted_m3_a_m2_vss`: the same over R from a to a, as a
  dummy strip is;
- `diff_x_m4_y`: another net's diffusion under the strip, and another's
  metal over it.

Their reports are written by each PDK's answer, but on gf180mcuD, which
leaves the hazard unchecked, by the poly_high class held by the tests' own
source, as the Rust tests hold it (`_held`).
"""

from __future__ import annotations

from collections.abc import Sequence

from ledare import units
from ledare.layout.cell import Cell
from ledare.layout.devices import passives
from ledare.layout.geometry import Rect
from ledare.layout.tech import Tech
from ledare.pdk import signoff as signoff_lib
from ledare.pdk import signoff_pb2
from ledare.pdk import testing as pdk_testing
from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Block, Netlist, ground, inout
from ledare.signoff import fixture_files
from ledare.signoff.fixture_files import Fixture
from ledare.signoff.passive_units import units as found_units


def _resistor(pdk: Pdk, shorted: bool) -> Block:
    """R, of `pdk`'s poly_high, 10 um long, from a to b, its body on vss;
    `shorted`, from a to a."""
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


def _held(pdk: Pdk) -> signoff_pb2.HazardAnswers | None:
    """The answers that `pdk`'s reports are written by: on gf180mcuD, its
    catalogue with the routing over poly_high resistors held, a guideline, by
    the tests' own source; else none, the PDK's own."""
    if pdk.name != "gf180mcuD":
        return None
    answers = signoff_pb2.HazardAnswers()
    answers.CopyFrom(signoff_lib.answers(pdk))
    answers.routing_over_resistors.Clear()
    answers.routing_over_resistors.limits.classes.append("poly_high")
    answers.routing_over_resistors.source = "a test's"
    answers.routing_over_resistors.guideline = True
    return answers


def _over(
    shapes: Sequence[tuple[str, str]], shorted: bool = False
) -> fixture_files.Case:
    def case(name: str) -> Fixture:
        pdk = pdk_testing.load(name)
        block = _resistor(pdk, shorted)
        tech = Tech(pdk)
        (device,) = block.module.netlist.devices
        drawing = passives.matched_heads(
            tech, passives.resistors(tech, [("R", device.pdk_resistor)], tap="down")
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
        return Fixture(cell.library(pdk.name), block.package, pdk, _held(pdk))

    return case


CASES: dict[str, fixture_files.Case] = {
    "m3_x": _over([("m3", "x")]),
    "m3_a_m2_vss": _over([("m3", "a"), ("m2", "vss")]),
    "shorted_m3_x": _over([("m3", "x")], shorted=True),
    "shorted_m3_a_m2_vss": _over([("m3", "a"), ("m2", "vss")], shorted=True),
    "diff_x_m4_y": _over([("diff", "x"), ("m4", "y")]),
}


if __name__ == "__main__":
    fixture_files.main(CASES)
