# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The mark `.` and the refusals of a join on a region drawn without a
contact, in a stick diagram, on a PDK (step 4 of
proposals/done/uncontacted_stacks.md, "A wire that names the node", "Gates that
another row shares"; fixture_goldens.py's `UNCONTACTED`, uncontacted.py):

- a wire on the series pair's node, refused at its join with the region,
  its two transistors and the two ways out, and drawn where a `.` keeps the
  region's contact; a strap on it, and a statement that orders a column
  against its contact, refused so, each naming itself, and the order drawn
  where a `.` keeps the contact;
- a mirrored row's `.` at both mirrored places, which keeps both regions'
  contacts, and a right half without the left's marks' images, refused as
  today; a `.` where a `~` would be refused, whose neighbours' ends can't
  face on one net, refused in its own words;
- two rows' gate straps on one wire, a NAND's, whose row's region without a
  contact stands its gates off the other row's: on sky130A they still align
  on one via; on gf180mcuD each pair is a site of the construction
  catalogue's (proposals/done/lowering_construction_choices.md, step 4a), the
  lowering choosing the PMOS strap's via, which the NMOS strap reaches; it
  passes DRC on both, and its rows stand as near as marked, drawn with the
  contact;
- a wire of the block's own layout on a subcell's node: refused by the front
  end, in today's words, where the subcell doesn't export the net; and,
  where it does, by the subcell's own expansion at its join, which says that
  the join at the cut of the metal outside it finds no contact either,
  naming nothing of the block's, a column and the wire that joins the cut
  among it, as nothing of the subcell's inputs names the parent's things; the
  subcell's row draws the node without a contact as the block's module
  counts its terminals, the part's port, which the cut derives, counting for
  nothing, and draws it with its contact where a `.` keeps it;
- metal of such a node that no join asks for a contact of, a subcell's pin
  standing alone, the review's: an open at `finish`, which names the region,
  its two transistors and its row, and the two ways out, where the generic
  open says only where the pieces are; marked, it is the generic open of a
  contacted node, and the series pair's node, with no metal, passes.

Usage: uncontacted_refusals_test.py <pdk>
    --diagram=<rlocation> ... --descriptors=<rlocation>
    --stick-declarations=<rlocation> --stick-expand=<rlocation>
    --stick-check=<rlocation> --pdk-descriptors=<rlocation>
"""

from __future__ import annotations

import dataclasses
import os
import re
import sys
import tempfile
import unittest
from pathlib import Path

from ledare.layout import gds
from ledare.layout.cell import Cell
from ledare.layout.drawers import diagram_drawer
from ledare.layout.stick import diagram
from ledare.layout.stick.cases import fixture_goldens, uncontacted
from ledare.layout.stick.cases.cases_pb2 import CaseParameters
from ledare.layout.tech import Tech
from ledare.pdk.pdk import Pdk
from ledare.schematic.procedural.testing import schematic_script
from ledare.schematic.schematic import Generator
from ledare.toolbox.drc import drc_check

PDK = ""


def _case(name: str) -> fixture_goldens.WithoutContacts:
    (found,) = [c for c in fixture_goldens.UNCONTACTED if c.case.name == name]
    return found


def _edited(
    case: fixture_goldens.Fixture, name: str, *edits: tuple[str, str]
) -> fixture_goldens.Fixture:
    """`case` drawn from its diagram's text with each of `edits`, an old
    text that it holds once and its new, written apart as `name`."""
    text = fixture_goldens._FILES.diagrams[case.diagram].read_text()
    for old, new in edits:
        assert text.count(old) == 1, (case.diagram, old)
        text = text.replace(old, new)
    written = fixture_goldens.written(name, text, Path(tempfile.mkdtemp()))
    return case.with_diagram(written)


def _series_on(net: str) -> Generator[CaseParameters]:
    """uncontacted.py's `series`, its node named `net`."""

    @schematic_script(parameters=CaseParameters)
    def series(p: CaseParameters, pdk: Pdk) -> str:
        w, l = p.width, uncontacted.length(p, pdk)
        return f"""
        ports([inout("y"), inout("a"), inout("b"), ground("vss")])
        nmos("MNA", "core", d = net("{net}"), g = net("a"), s = net("vss"), b = net("vss"), w = {w}, l = {l})
        nmos("MNB", "core", d = net("y"), g = net("b"), s = net("{net}"), b = net("vss"), w = {w}, l = {l})
        """

    return series


def _rows_gap(cell: Cell) -> int:
    """How far apart, in nm, `cell`'s two transistor rows' actives stand
    across y."""
    lower, upper = sorted((r.active.y0, r.active.y1) for r in cell.transistor_rows)
    return upper[0] - lower[1]


def _passes_drc(
    test: unittest.TestCase, case: fixture_goldens.Fixture, cell: Cell
) -> None:
    """`cell`, `case` drawn on the test's PDK, passes its PDK's DRC."""
    root = Path(os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR") or tempfile.mkdtemp())
    pdk = case.pdk(PDK)
    directory = root / f"uncontacted_{case.name}"
    directory.mkdir(parents=True, exist_ok=True)
    drawing = directory / "layout.gds"
    gds.write(cell, Tech(pdk), drawing)
    drc = drc_check.drc_report(pdk, drawing, directory / "drc")
    test.assertEqual(drc.violations, 0, drc)


def _contacted(cell: Cell, net: str) -> bool:
    regions = [s.rect for s in cell.shapes if s.layer == "diff" and s.net == net]
    return any(
        s.layer == "contact" and any(s.rect.overlaps(r) for r in regions)
        for s in cell.shapes
    )


# The series pair's stub on x, on a track of its own, as the downstream
# NAND drew it.
_STUB = (
    '                t_y := track(wire(net("y"), contacts(nmos), y_pin)),\n',
    '                t_x := track(wire(net("x"), contacts(nmos))),\n'
    '                t_y := track(wire(net("y"), contacts(nmos), y_pin)),\n',
)


class UncontactedRefusalsTest(unittest.TestCase):
    def test_a_wire_on_the_node_is_refused_with_the_way_out(self) -> None:
        series = _case("series").case
        stubbed = _edited(series, "series_stubbed.stk", _STUB)
        with self.assertRaises(diagram.DiagramError) as refused:
            stubbed.drawn(PDK)
        self.assertIn(
            '`nmos`\'s contacts of "x" are none: x is drawn without a contact, between MNA '
            "and MNB in the row `nmos`, as nothing but those two transistors joins it, so "
            'the wire finds no contact of it: drop the wire, or write "." between MNA and '
            "MNB in the row's string to keep its contact",
            str(refused.exception),
        )
        # With `.` between them, the region keeps its contact, which the
        # stub takes.
        marked = _edited(
            series, "series_stubbed_marked.stk", _STUB, ('"MNA MNB"', '"MNA . MNB"')
        )
        drawn = marked.drawn(PDK)
        self.assertTrue(_contacted(drawn.cell, "x"))
        (row,) = drawn.cell.transistor_rows
        self.assertEqual(tuple(row.marks), (".",))
        self.assertEqual(tuple(row.uncontacted), ())

    def test_a_strap_or_an_order_on_the_node_is_refused_naming_itself(self) -> None:
        # What asks for x's contact names itself in the refusal, as the
        # expansion knows it: a strap on x, and a statement that orders a
        # column against x's contact.
        series = _case("series").case
        strap = (
            "            rows = [\n",
            '            straps = [strap(net("x"), contacts(nmos))],\n            rows = [\n',
        )
        order = (
            "    frames = [\n",
            '    statements = [left_to_right(a_pin, contact_set(nmos, net("x")))],\n    frames = [\n',
        )
        statement = 'the statement left_to_right(a_pin, contact_set(nmos, net("x")))'
        for name, edit, by in (
            ("series_strap.stk", strap, "the strap"),
            ("series_order.stk", order, statement),
        ):
            with self.subTest(by=by):
                with self.assertRaises(diagram.DiagramError) as refused:
                    _edited(series, name, edit).drawn(PDK)
                self.assertIn(
                    '`nmos`\'s contacts of "x" are none: x is drawn without a contact, '
                    "between MNA and MNB in the row `nmos`, as nothing but those two "
                    f"transistors joins it, so {by} finds no contact of it: drop {by}, or "
                    'write "." between MNA and MNB in the row\'s string to keep its contact',
                    str(refused.exception),
                )
                self.assertNotIn("the wire", str(refused.exception))
        # With `.`, the order stands against x's contact, and draws.
        marked = _edited(
            series, "series_order_marked.stk", order, ('"MNA MNB"', '"MNA . MNB"')
        )
        self.assertTrue(_contacted(marked.drawn(PDK).cell, "x"))

    def test_a_mirrored_row_s_marks(self) -> None:
        mirrored = _case("mirrored")
        drawn = mirrored.contacted(PDK)
        for net in ("xl", "xr"):
            self.assertTrue(_contacted(drawn.cell, net), net)
        (row,) = drawn.cell.transistor_rows
        self.assertEqual((tuple(row.marks), tuple(row.uncontacted)), ((".",), ()))
        # A right half whose marks aren't the left's images, refused as
        # today.
        unlike = _edited(
            mirrored.case,
            "mirrored_unlike.stk",
            ('"MCL MIL | MIR MCR"', '"MCL . MIL | MIR MCR"'),
        )
        with self.assertRaises(diagram.DiagramError) as refused:
            unlike.drawn(PDK)
        self.assertIn(
            "its right half's marks aren't the mirror images of its left half's",
            str(refused.exception),
        )

    def test_a_mark_where_a_tilde_would_be_refused_is_refused(self) -> None:
        # MNA's ends are on vss and x, MNC's on z and y: no turning puts one
        # net between them.
        chain = _case("chain").case
        apart = _edited(chain, "chain_apart.stk", ('"MNA MNB MNC"', '"MNB MNA . MNC"'))
        with self.assertRaises(Exception) as refused:
            apart.drawn(PDK)
        self.assertIn(
            "MNA . MNC: no way of turning the row's devices puts one net between MNA and "
            "MNC, so they can't share diffusion there: MNA's ends are on vss and x, MNC's "
            "on z and y",
            str(refused.exception),
        )

    def test_a_nands_gate_straps_join_across_its_moved_gates(self) -> None:
        # x drawn without a contact stands the NMOS row's gates off the PMOS
        # row's. On sky130A each gate's two straps still share an aligned
        # via. On gf180mcuD they stand too near across for a via each and
        # too far off for one ("they overlap by 140 nm"), and each pair is a
        # site of the construction catalogue's (stick/expansion/opposing.rs),
        # of which the lowering chooses the PMOS strap's via, which the NMOS
        # strap's escape reaches along the track: left of it for `a`, right
        # of it for `b`.
        nand = fixture_goldens.Fixture(
            "nand", "uncontacted_nand.stk", uncontacted.nand, CaseParameters()
        )
        drawn = nand.drawn(PDK)
        names = {o.name: o.what for o in drawn.expanded.provenance}
        sites = {
            f"t_ab.{gate}/pmos.{gate}.gate.{index}-nmos.{gate}.gate.{index}": reach
            for gate, index, reach in (
                ("a", 0, "reach_upper_left"),
                ("b", 1, "reach_upper_right"),
            )
        }
        if PDK == "gf180mcuD":
            self.assertEqual(sorted(drawn.expanded.constructions), sorted(sites))
            self.assertEqual(dict(drawn.lowered.choices.sites), sites)
        else:
            self.assertFalse(drawn.expanded.constructions)
            for gate, index in (("a", 0), ("b", 1)):
                with self.subTest(gate=gate):
                    nmos = f"t_ab.{gate}/nmos.{gate}.gate.{index}"
                    pmos = f"t_ab.{gate}/pmos.{gate}.gate.{index}"
                    # One via that both straps share, aligned.
                    self.assertIn("that faces it", names[f"{pmos}.via"])
                    self.assertNotIn(f"{nmos}.via", names)
        recorded = [tuple(r.uncontacted) for r in drawn.cell.transistor_rows]
        self.assertEqual(recorded, [(), (0,)])
        self.assertFalse(_contacted(drawn.cell, "x"))
        _passes_drc(self, nand, drawn.cell)
        gap = _rows_gap(drawn.cell)
        # With `.` on x, the NMOS row is drawn with its contacts and its
        # gates where they were.
        marked = _edited(nand, "nand_marked.stk", ('"MNA MNB"', '"MNA . MNB"'))
        drawn = marked.drawn(PDK)
        self.assertTrue(_contacted(drawn.cell, "x"))
        # The two rows stand as near without the contact as with it: each
        # wire's via stands over a PMOS strap, as with the contact, so that
        # `a`'s and `b`'s wires take no lane more.
        self.assertEqual(gap, _rows_gap(drawn.cell))
        if PDK == "gf180mcuD":
            # Pinning the gap between pmos and nmos too small on a site-bearing
            # diagram (with a wide gate track on t_ab) carries crossings from
            # site_decide into draw's room lookup (site_room_of), citing
            # exact_gap on the conflict line, under Where the diagram writes
            # them, and in room_words.
            wide = _edited(
                nand,
                "nand_wide.stk",
                (
                    "        ),\n    ],\n)\n",
                    "        ),\n    ],\n"
                    "    statements = [\n"
                    '        min_width([net("a"), net("b")], 3000, layers = ["m2"]),\n'
                    "    ],\n)\n",
                ),
            )
            wide_drawn = wide.drawn(PDK)
            (wide_gap,) = [
                g.nm
                for g in wide_drawn.lowered.choices.gaps
                if (g.upper, g.lower) == ("pmos", "nmos")
            ]
            pinned = _edited(
                nand,
                "nand_pinned.stk",
                (
                    "        ),\n    ],\n)\n",
                    "        ),\n    ],\n"
                    "    statements = [\n"
                    '        min_width([net("a"), net("b")], 3000, layers = ["m2"]),\n'
                    "        exact_gap(pmos, nmos, 0),\n"
                    "    ],\n)\n",
                ),
            )
            with self.assertRaises(diagram_drawer.DrawingRefused) as refused:
                pinned.drawn(PDK)
            said = str(refused.exception)
            self.assertIn("pinned by exact_gap(pmos, nmos, 0)", said)
            self.assertIn("the pinned gap between `pmos` and `nmos`", said)
            self.assertIn(
                "which the diagram pins nearer: raise each, or remove it to "
                "let the lowering derive the gap:",
                said,
            )
            matched = re.search(
                r"exact_gap\(pmos, nmos, 0\): (\d+) nm at the least \(placed (\d+)\)",
                said,
            )
            self.assertIsNotNone(matched, said)
            assert matched is not None
            at_least, placed = int(matched.group(1)), int(matched.group(2))
            self.assertGreater(at_least, placed)
            self.assertLessEqual(at_least, wide_gap)
            # Raising exact_gap to the recommended minimum lets the diagram draw.
            raised = _edited(
                nand,
                "nand_raised.stk",
                (
                    "        ),\n    ],\n)\n",
                    "        ),\n    ],\n"
                    "    statements = [\n"
                    '        min_width([net("a"), net("b")], 3000, layers = ["m2"]),\n'
                    f"        exact_gap(pmos, nmos, {at_least}),\n"
                    "    ],\n)\n",
                ),
            )
            raised.drawn(PDK)

    def test_a_parent_s_wire_on_a_subcell_s_node(self) -> None:
        cut = fixture_goldens.Fixture(
            "cut",
            "uncontacted_cut.stk",
            uncontacted.series,
            CaseParameters(),
            tuned=fixture_goldens.untaken.tuned,
        )
        # Alone, the subcell draws x without a contact: the block's module
        # counts its terminals, the pair's alone.
        drawn = cut.drawn(PDK)
        rows = [
            (tuple(r.marks), tuple(r.uncontacted))
            for c in drawn.cell.library(PDK).cells
            for scope in c.geometry.subcells
            for r in scope.transistor_rows
        ]
        self.assertEqual(rows, [((), (0,))])
        self.assertFalse(_contacted(drawn.cell, "x"))
        wire = (
            "                pair := cell(stack()),\n",
            "                pair := cell(\n"
            "                    stack(),\n"
            '                    above = [t_x := track(wire(net("x"), contacts(pair), layer = "m4"))],\n'
            "                ),\n",
        )
        # The subcell exports no x: the front end refuses the block's join,
        # as it did before the rule.
        unexported = _edited(cut, "cut_unexported.stk", wire)
        with self.assertRaises(diagram.DiagramError) as refused:
            unexported.drawn(PDK)
        self.assertIn('"x"', str(refused.exception))
        # The subcell exports x and joins it to its contacts: its own
        # expansion refuses its join, and says that the join of the metal
        # outside its cut finds no contact either. It names none of that
        # metal: a part that named the parent's things would change the
        # subcell's inputs with a parent's edit, which would draw the
        # subcell again. Of the block's wire on `t_x` alone, and of a block
        # whose metal of x is a column, `parent_x`, and the wire on
        # `t_parent` that joins it to the subcell's pin (the review's
        # fixture), where naming the first such thing named the column.
        exports = (
            (
                '                expose(net("y"), edge_part(y_col, "top")),\n',
                '                expose(net("y"), edge_part(y_col, "top")),\n'
                '                expose(net("x"), edge_part(x_col, "top")),\n',
            ),
            (
                '                    y_col := column(net("y"), min_width = pin_width, to = "top"),\n',
                '                    y_col := column(net("y"), min_width = pin_width, to = "top"),\n'
                '                    x_col := column(net("x"), min_width = pin_width, to = "top"),\n',
            ),
            (
                '                    t_y := track(wire(net("y"), contacts(nmos), y_col)),\n',
                '                    t_y := track(wire(net("y"), contacts(nmos), y_col)),\n'
                '                    t_x := track(wire(net("x"), contacts(nmos), x_col)),\n',
            ),
        )
        column = (
            "                left_end(pair),\n",
            '                parent_x := column(net("x"), to = "top", layer = "m3"),\n'
            "                left_end(pair),\n",
        )
        joined = (
            "                pair := cell(stack()),\n",
            "                pair := cell(\n"
            "                    stack(),\n"
            "                    above = [\n"
            '                        t_parent := track(wire(net("x"), contacts(pair), parent_x, layer = "m4")),\n'
            "                    ],\n"
            "                ),\n",
        )
        for name, edits, block in (
            ("cut_exported.stk", (wire, *exports), ("block's",)),
            (
                "cut_joined.stk",
                (column, joined, *exports),
                ("block's", "parent_x", "t_parent"),
            ),
        ):
            with self.subTest(name=name):
                exported = _edited(cut, name, *edits)
                with self.assertRaises(diagram.DiagramError) as refused:
                    exported.drawn(PDK)
                self.assertIn(
                    '`nmos`\'s contacts of "x" are none: x is drawn without a contact, '
                    "between MNA and MNB in the row `nmos`, as nothing but those two "
                    "transistors joins it, so the wire finds no contact of it: drop the "
                    'wire, or write "." between MNA and MNB in the row\'s string to keep its '
                    "contact; and x leaves the subcell `stack`, as metal of it outside "
                    "the subcell's cut joins it, so the join of that metal at the cut finds "
                    "no contact of it either: drop that join too, or keep the contact",
                    str(refused.exception),
                )
                for thing in block:
                    self.assertNotIn(thing, str(refused.exception))
                # With `.`, the subcell keeps x's contact, which both joins
                # take.
                marked = _edited(
                    cut, "marked_" + name, *edits, ('"MNA MNB"', '"MNA . MNB"')
                )
                self.assertTrue(_contacted(marked.drawn(PDK).cell, "x"))

    def test_metal_on_a_bare_node_that_no_join_asks_for_is_an_open_that_says_why(
        self,
    ) -> None:
        # The subcell exports x by a pin of its own that stands alone, edge
        # to edge, and joins it to nothing, which the block joins across
        # the cut (the review's): no contact lookup asks for x's contact,
        # so nothing refuses before `finish`, whose open of x says why.
        cut = fixture_goldens.Fixture(
            "cut",
            "uncontacted_cut.stk",
            uncontacted.series,
            CaseParameters(),
            tuned=fixture_goldens.untaken.tuned,
        )
        orphan = (
            (
                "                left_end(pair),\n",
                '                parent_x := column(net("x"), to = "top", layer = "m3"),\n'
                "                left_end(pair),\n",
            ),
            (
                "                pair := cell(stack()),\n",
                "                pair := cell(\n"
                "                    stack(),\n"
                "                    above = [\n"
                '                        t_parent := track(wire(net("x"), contacts(pair), parent_x, layer = "m4")),\n'
                "                    ],\n"
                "                ),\n",
            ),
            (
                '                expose(net("y"), edge_part(y_col, "top")),\n',
                '                expose(net("y"), edge_part(y_col, "top")),\n'
                '                expose(net("x"), edge_part(x_col, "top")),\n',
            ),
            (
                '                    y_col := column(net("y"), min_width = pin_width, to = "top"),\n',
                '                    y_col := column(net("y"), min_width = pin_width, to = "top"),\n'
                '                    x_col := column(net("x"), min_width = pin_width, to = ["bottom", "top"]),\n',
            ),
        )
        mark = ('"MNA MNB"', '"MNA . MNB"')
        words = (
            "{x} is drawn without a contact, between MNA and MNB in the row `nmos`, as "
            "nothing but those two transistors joins it, so no metal of {x} can reach it: "
            'write "." between MNA and MNB in the row\'s string to keep its contact, and '
            "join the metal of {x} to that contact, as a join of `contacts` on the row and "
            "{x} does; or remove the metal of {x}"
        )
        with self.assertRaises(diagram_drawer.DrawingRefused) as refused:
            _edited(cut, "cut_orphan.stk", *orphan).drawn(PDK)
        self.assertIn("x is in 2 unconnected pieces", str(refused.exception))
        self.assertIn(words.format(x="x"), str(refused.exception))
        # The same of a node named `x_b` and `MNA.d`, a name of a `.`, which
        # the open names whole (the review's); a dotted name is a pin's, the
        # first of the node's (decisions/schematics.md, "A net's name is an
        # identifier or the connection that names it, ...").
        text = fixture_goldens._FILES.diagrams[cut.diagram].read_text()
        for old, new in orphan:
            text = text.replace(old, new)
        for net in ("x_b", "MNA.d"):
            with self.subTest(net=net):
                written = fixture_goldens.written(
                    f"cut_orphan_{net.replace('.', '_')}.stk",
                    text.replace('"x"', f'"{net}"'),
                    Path(tempfile.mkdtemp()),
                )
                named = dataclasses.replace(cut, schematic=_series_on(net))
                with self.assertRaises(diagram_drawer.DrawingRefused) as refused:
                    named.with_diagram(written).drawn(PDK)
                self.assertIn(
                    f"{net} is in 2 unconnected pieces", str(refused.exception)
                )
                self.assertIn(words.format(x=net), str(refused.exception))
        # Marked, x is contacted, and its open, as nothing joins the pin to
        # the contact, keeps the generic words.
        with self.assertRaises(diagram_drawer.DrawingRefused) as refused:
            _edited(cut, "cut_orphan_marked.stk", *orphan, mark).drawn(PDK)
        self.assertIn("x is in 2 unconnected pieces", str(refused.exception))
        self.assertNotIn("drawn without a contact", str(refused.exception))
        # The contacted control, the subcell's own wire joining its pin to
        # x's contact, which `.` keeps, draws.
        joined = (
            '                    t_y := track(wire(net("y"), contacts(nmos), y_col)),\n',
            '                    t_y := track(wire(net("y"), contacts(nmos), y_col)),\n'
            '                    t_x := track(wire(net("x"), contacts(nmos), x_col)),\n',
        )
        controlled = _edited(cut, "cut_orphan_joined.stk", *orphan, joined, mark)
        self.assertTrue(_contacted(controlled.drawn(PDK).cell, "x"))
        # A node drawn without a contact and with no metal passes `finish`.
        drawn = _case("series").drawn(PDK)
        self.assertEqual(
            [tuple(r.uncontacted) for r in drawn.cell.transistor_rows], [(0,)]
        )
        self.assertFalse(_contacted(drawn.cell, "x"))


if __name__ == "__main__":
    rest = fixture_goldens.configured(sys.argv[1:])
    PDK = rest[0]
    unittest.main(argv=[sys.argv[0], *rest[1:]])
