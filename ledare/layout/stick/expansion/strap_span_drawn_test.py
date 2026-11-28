"""Pins between columns landed among bracketed sets, drawn to
`Layout.finish` and landed on by parents, in the test's process as a tool
draws a diagram (`diagram.drawn`), on gf180mcuD and sky130A: a strap's and a
wire's, each over three contacts, so that the pin is two pieces of its run,
which the expansion exports as one pin (`Export.parts`), one rectangle from
the first of the set's vias to the last.

- The strap: a child (fixtures/strap_span_drawn.stk) whose `mid` strap takes
  three resistors' bracketed terminals with two columns landed among them,
  3 um wide by the strap's own `width`; and a parent
  (fixtures/strap_span_parent.stk) that places it and lands a strap on that
  pin.
- The wire: a child (fixtures/wire_pin_drawn.stk) whose `vss` wire takes two
  transistors' three source contacts with two columns landed among them; and
  a parent (fixtures/wire_pin_parent.stk) that places it and lands a strap on
  that pin.

A Python parent finds the child's pin by `Instance.pin`, which takes one
rectangle of a port, and a Stick parent lands on it. Each is drawn with the
order completion's rule reversed, as framework_tests's proof_soundness_test
perturbs it, and must finish, its routed metal no narrower than its layer's
least width and no nearer another net's than the layout draws them
(`connectivity`). The rule reversed is lowered.py's, which the drawing
program takes no input of, so this half stays on the Python's lowering
until step 17 of proposals/layout_in_rust.md, with proof_soundness_test;
at the rule itself, draw/'s drawers_test draws the same by the drawing
program (`StrapsDrawnTest`).

Usage: strap_span_drawn_test.py --stick_declarations=<rlocation>
    --stick_expand=<rlocation> --descriptors=<rlocation>
    --pdk-descriptors=<rlocation> --child=<rlocation> --parent=<rlocation>
    --wire-child=<rlocation> --wire-parent=<rlocation>
"""

from __future__ import annotations

import argparse
import sys
import tempfile
import unittest
from collections.abc import Callable
from dataclasses import dataclass
from pathlib import Path
from unittest import mock

from python.runfiles import runfiles

from ledare import units
from ledare.layout import connectivity
from ledare.layout.cell import Cell, Instance
from ledare.layout.child_cells import ChildCell, ChildCells
from ledare.layout.layout import Layout
from ledare.layout.routing import lowered
from ledare.layout.routing.lowered import Routed
from ledare.layout.routing.lowering.request import Rule
from ledare.layout.stick import diagram
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.schematic import Block, Netlist, ground, out

PARAMETERS = "ledare.stick_expansion_test.ExpansionTestParameters"

# The test's files, by flag: set from the command line in `main`.
FILES: dict[str, str] = {}

# The strap's width, its own: so wide that a parent's landing on it stands
# clear of the child's own landings' pads above it, at `a` and `b`, which
# stand as near each other as the resistors' terminals do.
WIDE = 3000


def _file(flag: str) -> Path:
    found = runfiles.Create()
    assert found is not None
    path = found.Rlocation(FILES[flag])
    assert path is not None, flag
    return Path(path)


def resistors(pdk: pdk_lib.Pdk) -> Block:
    """Three resistors R1, from outp to mid, and R2 and R3, from mid to vss,
    on a body of vss, each 6 um long, so that the pin's 3 um across on m2 at
    their top ends stands clear of the vss strap at their bottom: each net a
    port."""
    netlist = Netlist()
    unit = pdk.resistor_class("poly_high").resistor(l=units.um(6))
    netlist.add("R1", unit, a="outp", b="mid", body="vss")
    netlist.add("R2", unit, a="mid", b="vss", body="vss")
    netlist.add("R3", unit, a="mid", b="vss", body="vss")
    return netlist.build("strap_span_drawn", [out("outp"), out("mid"), ground("vss")])


def transistors(pdk: pdk_lib.Pdk) -> Block:
    """Two diode-connected NMOS M1 and M2 of two fingers each, their drains
    and gates on x and their sources on vss, the port: three source
    contacts in one row."""
    netlist = Netlist()
    nmos = pdk.device_class("core").nmos(w=units.um(2), l=units.nm(500), fingers=2)
    netlist.add("M1", nmos, d="x", g="x", s="vss", b="vss")
    netlist.add("M2", nmos, d="x", g="x", s="vss", b="vss")
    return netlist.build("wire_pin_drawn", [ground("vss")])


def resistors_parent(block: Block) -> Block:
    """The resistors' `block` placed as X1, its ports the parent's."""
    netlist = Netlist()
    netlist.add("X1", block, outp="outp", mid="mid", vss="vss")
    return netlist.build("strap_span_parent", [out("outp"), out("mid"), ground("vss")])


def transistors_parent(block: Block) -> Block:
    """The transistors' `block` placed as X1, its port the parent's."""
    netlist = Netlist()
    netlist.add("X1", block, vss="vss")
    return netlist.build("wire_pin_parent", [ground("vss")])


def drawn(
    block: Block, pdk: pdk_lib.Pdk, flag: str, children: ChildCells | None = None
) -> diagram.Drawn:
    """`block` drawn on `pdk` from the diagram that `flag` names, given the
    cells `children`, and finished."""
    with tempfile.TemporaryDirectory() as temporary:
        work = Path(temporary)
        layout = Layout(block, pdk, children)
        parameters = diagram.parameters_of(_file("--descriptors"), PARAMETERS, b"")
        variant = diagram.variant_files(block, pdk, parameters, work, "fixture")
        programs = diagram.Programs(
            declarations=_file("--stick_declarations"),
            expand=_file("--stick_expand"),
            pdk_descriptors=_file("--pdk-descriptors"),
        )
        stick = diagram.Diagram(
            _file(flag),
            _file("--descriptors"),
            ("gf180mcuD", "sky130A"),
            "fixture",
        )
        return diagram.drawn(programs, stick, variant, layout, parameters, work)


@dataclass(frozen=True)
class Case:
    """A child whose pin lies between columns landed among three contacts,
    and its parent: the child's block, the parent's block of it, their
    ports, the child's diagram's and its parent's flags,
    the pin's net, its layer, the prefix of its run's pieces and vias, and
    the pin's width across where it has one of its own."""

    block: Callable[[pdk_lib.Pdk], Block]
    placing: Callable[[Block], Block]
    ports: frozenset[str]
    child: str
    parent: str
    net: str
    layer: str
    run: str
    across: int | None


STRAP = Case(
    resistors,
    resistors_parent,
    frozenset({"outp", "mid", "vss"}),
    "--child",
    "--parent",
    "mid",
    "m2",
    "strap.mid.chain-b/",
    WIDE,
)
WIRE = Case(
    transistors,
    transistors_parent,
    frozenset({"vss"}),
    "--wire-child",
    "--wire-parent",
    "vss",
    "m2",
    "t.vss/",
    None,
)


class PinsBetweenLandingsDrawnTest(unittest.TestCase):
    def sound(self, routed: Routed) -> None:
        """`routed`'s metal no narrower than its layer's least width and no
        nearer another net's than the layout draws two nets' metal apart."""
        everything = (*routed.snapshot.shapes, *routed.shapes)
        tech = routed.snapshot.tech
        problems = [
            *connectivity.narrow(routed.shapes, everything, tech),
            *connectivity.unspaced(
                routed.shapes, everything, tech, lambda a, b, layer: False
            ),
        ]
        self.assertEqual([p.message for p in problems], [])

    def check(self, case: Case) -> None:
        rules: tuple[Rule, ...] = ("reversed",)
        for name in ("gf180mcuD", "sky130A"):
            for rule in rules:
                with (
                    self.subTest(pdk=name, rule=rule),
                    mock.patch.object(lowered, "RULE", rule),
                ):
                    pdk = pdk_lib.load(name)
                    block = case.block(pdk)
                    inner = drawn(block, pdk, case.child)
                    self.sound(inner.lowered.routed)
                    # One pin of the net, as a Python parent takes it: one
                    # rectangle on the run's layer, from the first of the
                    # set's vias to the last, within the run as drawn.
                    placed = Instance("X1", inner.layout.cell, Cell("parent"))
                    pin = placed.pin(case.net)
                    self.assertEqual(pin.layer, case.layer)
                    vias = [
                        x
                        for n, x, _ in inner.lowered.points
                        if n.startswith(case.run) and n.endswith(".via")
                    ]
                    self.assertEqual(len(vias), 3, vias)
                    self.assertLessEqual(pin.rect.x0, min(vias))
                    self.assertGreaterEqual(pin.rect.x1, max(vias))
                    runs = [
                        s.rect
                        for o, s in inner.lowered.shapes
                        if o.startswith(case.run) and s.layer == case.layer
                    ]
                    self.assertTrue(any(r.contains(pin.rect) for r in runs), runs)
                    if case.across is not None:
                        self.assertEqual(pin.rect.height, case.across)
                    # A Stick parent lands on it, and finishes: its strap
                    # joins the child's pin, as `finish` holds each net to
                    # one piece.
                    library = inner.layout.cell.library(name)
                    cells = ChildCells([ChildCell.of_library(library, case.child)])
                    outer = drawn(case.placing(block), pdk, case.parent, cells)
                    self.sound(outer.lowered.routed)
                    self.assertEqual(
                        {p.net for p in outer.layout.cell.pins}, case.ports
                    )

    def test_a_straps_pin_over_three_contacts_is_one_pin_for_its_parents(
        self,
    ) -> None:
        self.check(STRAP)

    def test_a_wires_pin_over_three_contacts_is_one_pin_for_its_parents(
        self,
    ) -> None:
        self.check(WIRE)


def main() -> None:
    parser = argparse.ArgumentParser()
    flags = [
        "--stick_declarations",
        "--stick_expand",
        "--descriptors",
        "--pdk-descriptors",
        "--child",
        "--parent",
        "--wire-child",
        "--wire-parent",
    ]
    for flag in flags:
        parser.add_argument(flag, required=True)
    args, rest = parser.parse_known_args()
    for flag in flags:
        FILES[flag] = getattr(args, flag.lstrip("-").replace("-", "_"))
    unittest.main(argv=[sys.argv[0], *rest])


if __name__ == "__main__":
    main()
