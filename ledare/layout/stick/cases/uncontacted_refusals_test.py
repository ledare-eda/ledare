# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The mark `.` and the refusals of a join on a region drawn without a
contact, in a stick diagram, on a PDK (step 4 of
proposals/uncontacted_stacks.md, "A wire that names the node", "Gates that
another row shares"; fixture_goldens.py's `UNCONTACTED`, uncontacted.py):

- a wire on the series pair's node, refused at its join with the region,
  its two transistors and the two ways out, and drawn where a `.` keeps the
  region's contact;
- a mirrored row's `.` at both mirrored places, which keeps both regions'
  contacts, and a right half without the left's marks' images, refused as
  today; a `.` where a `~` would be refused, whose neighbours' ends can't
  face on one net, refused in its own words;
- two rows' gate straps on one wire, a NAND's, whose row's region without a
  contact stands its gates off the other row's: on gf180mcuD the expansion
  refuses each pair, as step 1 found, offering `.` on that region beside its
  own remedy; on sky130A the pairs still align and the NAND draws; marked,
  it draws on both;
- a wire of the block's own layout on a subcell's node: refused by the front
  end, in today's words, where the subcell doesn't export the net; and,
  where it does, by the subcell's own expansion at its join, which names the
  block's wire too, as the part carries it; the subcell's row draws the node
  without a contact as the block's module counts its terminals, the part's
  port, which the cut derives, counting for nothing.

Usage: uncontacted_refusals_test.py <pdk>
    --diagram=<rlocation> ... --descriptors=<rlocation>
    --stick-declarations=<rlocation> --stick-expand=<rlocation>
    --stick-check=<rlocation> --pdk-descriptors=<rlocation>
"""

from __future__ import annotations

import sys
import tempfile
import unittest
from pathlib import Path

from ledare.layout.cell import Cell
from ledare.layout.stick import diagram
from ledare.layout.stick.cases import fixture_goldens, uncontacted
from ledare.layout.stick.cases.cases_pb2 import CaseParameters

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


def _contacted(cell: Cell, net: str) -> bool:
    regions = [s.rect for s in cell.shapes if s.layer == "diff" and s.net == net]
    return any(
        s.layer == "contact" and any(s.rect.overlaps(r) for r in regions)
        for s in cell.shapes
    )


# The series pair's stub on x, on a track of its own, as the downstream
# NAND drew it.
_STUB = (
    '                t_y := track(wire("y", contacts(nmos, "y"), y_pin)),\n',
    '                t_x := track(wire("x", contacts(nmos, "x"))),\n'
    '                t_y := track(wire("y", contacts(nmos, "y"), y_pin)),\n',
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
            'the wire finds no contact of it to join: drop the wire, or write "." between '
            "MNA and MNB in the row's string to keep its contact",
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

    def test_two_rows_gate_straps_offer_the_mark(self) -> None:
        nand = fixture_goldens.Fixture(
            "nand", "uncontacted_nand.stk", uncontacted.nand, CaseParameters()
        )
        # With `.` on x, the NMOS row is drawn with its contacts and its
        # gates where they were, which each gate's two straps share a via at.
        marked = _edited(nand, "nand_marked.stk", ('"MNA MNB"', '"MNA . MNB"'))
        drawn = marked.drawn(PDK)
        self.assertTrue(_contacted(drawn.cell, "x"))
        if PDK == "sky130A":
            # sky130A's heads, moved off their gates' centres, still leave
            # each gate's straps aligned for one via that both share.
            drawn = nand.drawn(PDK)
            recorded = [tuple(r.uncontacted) for r in drawn.cell.transistor_rows]
            self.assertEqual(recorded, [(), (0,)])
            self.assertFalse(_contacted(drawn.cell, "x"))
            return
        # gf180mcuD's stand off each other too far for one via and too near
        # for two, as step 1 found ("they overlap by 140 nm"): refused, with
        # `.` offered beside a track for each row's gate straps.
        with self.assertRaises(diagram.DiagramError) as refused:
            nand.drawn(PDK)
        self.assertIn(
            "one of `pmos`'s gate straps of \"b\" and one of `nmos`'s gate straps of "
            '"b", which the wire of "b" on `t_ab` takes, stand too near across for a '
            "via each and not aligned for one via that both share: their vias can stand at "
            "most 90 nm apart across, and two vias need 520 nm, as their via1 cuts are 260 "
            "nm with 260 nm between them; and one via that both share needs their windows "
            "to overlap across by 230 nm, the width of its escapes on m1, and they overlap "
            "by 140 nm: put each row's gate straps on a track of its own, and join the two "
            "tracks' wires of \"b\" by the net's column; or, as the row `nmos` draws a "
            "region without a contact, between MNA and MNB, of x, which stands its gates "
            'nearer: write "." there, on it, to draw the row with its contacts and its '
            "gates where they were",
            str(refused.exception),
        )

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
            "                pair := cells(stack()),\n",
            "                pair := cells(\n"
            "                    stack(),\n"
            '                    above = [t_x := track(wire("x", contacts(pair, "x"), layer = "m4"))],\n'
            "                ),\n",
        )
        # The subcell exports no x: the front end refuses the block's join,
        # as it did before the rule.
        unexported = _edited(cut, "cut_unexported.stk", wire)
        with self.assertRaises(diagram.DiagramError) as refused:
            unexported.drawn(PDK)
        self.assertIn('"x"', str(refused.exception))
        # The subcell exports x and joins it to its contacts: its own
        # expansion refuses its join, naming the block's wire too.
        exported = _edited(
            cut,
            "cut_exported.stk",
            wire,
            (
                '                    y_col := column("y", width = pin_width, to = "top", pin = "top"),\n',
                '                    y_col := column("y", width = pin_width, to = "top", pin = "top"),\n'
                '                    x_col := column("x", width = pin_width, to = "top", pin = "top"),\n',
            ),
            (
                '                    t_y := track(wire("y", contacts(nmos, "y"), y_col)),\n',
                '                    t_y := track(wire("y", contacts(nmos, "y"), y_col)),\n'
                '                    t_x := track(wire("x", contacts(nmos, "x"), x_col)),\n',
            ),
        )
        with self.assertRaises(diagram.DiagramError) as refused:
            exported.drawn(PDK)
        self.assertIn(
            '`nmos`\'s contacts of "x" are none: x is drawn without a contact, between MNA '
            "and MNB in the row `nmos`, as nothing but those two transistors joins it, so "
            'the wire finds no contact of it to join: drop the wire, or write "." between '
            "MNA and MNB in the row's string to keep its contact; x crosses the cut of the "
            "subcell `stack` as the block's own layout's wire of x on the track `t_x` joins "
            "it there, which finds no contact of it either: drop that too, or keep the "
            "contact",
            str(refused.exception),
        )


if __name__ == "__main__":
    rest = fixture_goldens.configured(sys.argv[1:])
    PDK = rest[0]
    unittest.main(argv=[sys.argv[0], *rest[1:]])
