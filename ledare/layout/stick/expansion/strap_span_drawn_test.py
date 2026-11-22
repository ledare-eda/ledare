"""A strap's pin between columns landed among bracketed sets drawn to
`Layout.finish` and landed on by a parent, in the test's process as a tool
draws a diagram (`diagram.drawn`), on gf180mcuD and sky130A: a child
(fixtures/strap_span_drawn.stk) whose `mid` strap takes two resistors'
bracketed terminals with two columns landed among them, its pin the run's
own piece between the terminals' vias, which holds both landings, 3 um wide
by the strap's own `width`; and a parent
(fixtures/strap_span_parent.stk) that places it and lands a strap on that
pin. Each is drawn with the order completion's rule and with it reversed,
as framework_tests's proof_soundness_test perturbs it, and each must
finish, its routed metal no narrower than its layer's least width and no
nearer another net's than the layout draws them (`connectivity`).

Usage: strap_span_drawn_test.py --stick_declarations=<rlocation>
    --stick_expand=<rlocation> --descriptors=<rlocation>
    --pdk-descriptors=<rlocation> --child=<rlocation> --parent=<rlocation>
"""

from __future__ import annotations

import argparse
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from python.runfiles import runfiles

from ledare import units
from ledare.layout import connectivity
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

# The pin, the `mid` strap's run's piece between R1's and R2's `mid`
# terminals, which its columns `a` and `b` land between.
PIECE = "strap.mid.chain-b/chain.R1.b-chain.R2.a"

# Its width, the strap's own: so wide that a parent's landing on it
# stands clear of the child's own landings' pads above it, at `a` and `b`,
# which stand as near each other as the two resistors' terminals do.
WIDE = 3000


def _file(flag: str) -> Path:
    found = runfiles.Create()
    assert found is not None
    path = found.Rlocation(FILES[flag])
    assert path is not None, flag
    return Path(path)


def child(pdk: pdk_lib.Pdk) -> Block:
    """Two resistors R1, from outp to mid, and R2, from mid to vss, on a
    body of vss, each 6 um long, so that the pin's 3 um across on m2 at
    their top ends stands clear of the vss strap at R2's bottom: each net a
    port."""
    netlist = Netlist()
    unit = pdk.resistor_class("poly_high").resistor(l=units.um(6))
    netlist.add("R1", unit, a="outp", b="mid", body="vss")
    netlist.add("R2", unit, a="mid", b="vss", body="vss")
    return netlist.build("strap_span_drawn", [out("outp"), out("mid"), ground("vss")])


def parent(block: Block) -> Block:
    """`block` placed as X1, its ports the parent's."""
    netlist = Netlist()
    netlist.add("X1", block, outp="outp", mid="mid", vss="vss")
    return netlist.build("strap_span_parent", [out("outp"), out("mid"), ground("vss")])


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


class StrapSpanDrawnTest(unittest.TestCase):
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

    def test_a_wide_pin_between_landings_is_its_parents_landing(self) -> None:
        rules: tuple[Rule, ...] = (lowered.RULE, "reversed")
        for name in ("gf180mcuD", "sky130A"):
            for rule in rules:
                with (
                    self.subTest(pdk=name, rule=rule),
                    mock.patch.object(lowered, "RULE", rule),
                ):
                    pdk = pdk_lib.load(name)
                    block = child(pdk)
                    inner = drawn(block, pdk, "--child")
                    self.sound(inner.lowered.routed)
                    # The pin is the run's piece as drawn, on m2, 3 um across.
                    (pin,) = [p for p in inner.layout.cell.pins if p.net == "mid"]
                    (span,) = [s for o, s in inner.lowered.shapes if o == PIECE]
                    self.assertEqual((pin.layer, pin.rect), (span.layer, span.rect))
                    self.assertEqual(span.layer, "m2")
                    self.assertEqual(span.rect.height, WIDE)
                    # The parent lands on it, and finishes: its strap on mid
                    # joins the child's pin, as `finish` holds each net to
                    # one piece.
                    library = inner.layout.cell.library(name)
                    cells = ChildCells(
                        [ChildCell.of_library(library, "strap_span_drawn.stk")]
                    )
                    outer = drawn(parent(block), pdk, "--parent", cells)
                    self.sound(outer.lowered.routed)
                    self.assertEqual(
                        {p.net for p in outer.layout.cell.pins},
                        {"outp", "mid", "vss"},
                    )


def main() -> None:
    parser = argparse.ArgumentParser()
    flags = [
        "--stick_declarations",
        "--stick_expand",
        "--descriptors",
        "--pdk-descriptors",
        "--child",
        "--parent",
    ]
    for flag in flags:
        parser.add_argument(flag, required=True)
    args, rest = parser.parse_known_args()
    for flag in flags:
        FILES[flag] = getattr(args, flag.lstrip("-").replace("-", "_"))
    unittest.main(argv=[sys.argv[0], *rest])


if __name__ == "__main__":
    main()
