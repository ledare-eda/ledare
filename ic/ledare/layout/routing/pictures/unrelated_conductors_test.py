"""The lowering's keep-off of a matched group that asks for no unrelated
conductors (GF180MCU's MP.10): other nets' routing kept off the members'
gates, all of a member's crossings of their edges within 1 % of its gate
area; the waiver of it, `allow_unrelated_conductors(*members, why=...)`,
refused as written where it can't mean anything, and by the layout where
its members aren't one such group; and the matching test's report and the
sign-off table, which name the waiver with the group."""

from __future__ import annotations

import unittest
from collections.abc import Sequence

from ic.ledare import units
from ic.ledare.layout import cell as cells
from ic.ledare.layout import layout as layout_lib
from ic.ledare.layout import techniques
from ic.ledare.layout.layout import Layout, LayoutError, NativeRows, row, tap
from ic.ledare.layout.routing.lowering.metric import ConstraintError
from ic.ledare.layout.routing.pictures import (
    PictureError,
    Stated,
    allow_unrelated_conductors,
    draw,
    expand,
    parse,
    same_metal,
)
from ic.ledare.layout.taps.tap_distance_testing import fixture_pdk
from ic.ledare.pdk import pdk as pdks
from ic.ledare.schematic.intents import moderate_match, precise_match
from ic.ledare.schematic.schematic import Block, Netlist, ground, inout
from ic.ledare.signoff.matching import matching

_PDKS = ("gf180mcuD", "sky130A")

# x rises from the lower row's drain, accessed up, beside it on T, over
# the pair, a matched group, to the top edge. Nothing but the access's
# order places T: its x is the solve's, by T's wire length.
FREE = """
                          T
top                       ↑
                          ║@x
pair    [ a.sd+g @a       ║   b.sd+g @b ]  # M1 M2
        [ vss.sd↓         ║             ]
vss     [────── @vss ─────║─────────────]
              x.sd↑ •━━━━━•
lower   [ x.sd+g vss.sd↑                ]  # M3
"""

# T rises from the lower row's drain where it stands, its x the access's,
# over a gate of the pair.
FIXED = """
                       T
top                    ↑
                       ║@x
pair    [ a.sd+g @a    ║   b.sd+g @b ]  # M1 M2
        [ vss.sd↓      ║             ]
vss     [────── @vss ──║─────────────]
                       • x.sd↑
lower   [ x.sd+g vss.sd↑             ]  # M3
"""

WHY = "the column of x stands where its contact does"


def _block(pdk: pdks.Pdk, *, precise: bool = True) -> Block:
    """M1 and M2, diodes of two fingers each, a precise group, which asks
    for no unrelated conductors (or a moderate one, which doesn't), and
    M3, a diode of one finger, whose net, x, is no terminal of either."""
    core = pdk.device_class("core")
    pair = core.nmos(w=units.um(2), l=units.um(1), fingers=2)
    netlist = Netlist()
    netlist.add("M1", pair, d="a", g="a", s="vss", b="vss")
    netlist.add("M2", pair, d="b", g="b", s="vss", b="vss")
    netlist.add(
        "M3", core.nmos(w=units.um(2), l=units.um(1)), d="x", g="x", s="vss", b="vss"
    )
    netlist.add_intents(*(precise_match if precise else moderate_match)(("M1", "M2")))
    ports = [inout("a"), inout("b"), inout("x"), ground("vss")]
    return netlist.build("unrelated" if precise else "related", ports)


def _placed(pdk_name: str, *, precise: bool = True) -> tuple[Layout, NativeRows]:
    pdk = fixture_pdk(pdk_name)
    layout = Layout(_block(pdk, precise=precise), pdk)
    native = layout.place_rows(
        row("M1 M2", name="pair", sd="down"),
        tap("vss", name="vss"),
        row("M3", name="lower", sd="up"),
        gaps=[0, 1000],
    )
    return layout, native


def _drawn(pdk_name: str, text: str, stated: Sequence[Stated] = ()) -> Layout:
    layout, native = _placed(pdk_name)
    draw(layout, expand(parse(text), native, name="kept", techniques=stated), native)
    return layout


def _shares(layout: Layout) -> dict[str, float]:
    """Each member's share of its gate area under x's metal."""
    gates = techniques.gates(
        layout.cell.shapes, same_metal("M1", "M2", coverage="none"), layout._mosfets()
    )
    x = [
        s.rect
        for s in layout.cell.shapes
        if s.net == "x" and s.layer in ("m1", "m2", "m3")
    ]
    out: dict[str, float] = {}
    for member, channels in gates.items():
        area = sum(c.width * c.height for c in channels)
        under = 0
        for c in channels:
            for r in x:
                x0, y0 = max(r.x0, c.x0), max(r.y0, c.y0)
                x1, y1 = min(r.x1, c.x1), min(r.y1, c.y1)
                if x0 < x1 and y0 < y1:
                    under += (x1 - x0) * (y1 - y0)
        out[member] = under / area
    return out


def _over(layout: Layout) -> bool:
    gates = techniques.gates(
        layout.cell.shapes, same_metal("M1", "M2", coverage="none"), layout._mosfets()
    )
    x = [s.rect for s in layout.cell.shapes if s.net == "x" and s.layer == "m3"]
    return any(r.overlaps(g) for r in x for c in gates.values() for g in c)


class KeepOffTest(unittest.TestCase):
    def test_other_nets_routing_stays_off_the_gates_within_the_rule(self) -> None:
        # x's column, which stands over a gate of the pair where the group
        # asks for nothing of it, stands off them where it asks for no
        # unrelated conductors: each member's gates under x's metal
        # within 1 % of their area, as the matching test measures it.
        for pdk_name in _PDKS:
            with self.subTest(pdk=pdk_name):
                layout, native = _placed(pdk_name, precise=False)
                draw(layout, expand(parse(FREE), native, name="kept"), native)
                self.assertTrue(_over(layout))
                kept = _drawn(pdk_name, FREE)
                self.assertTrue(all(s <= 0.01 for s in _shares(kept).values()))
                cell = kept.finish()
                report = matching.report(cell, kept.schematic.package, pdk_name)
                (group,) = report.groups
                (rule,) = (
                    r for r in group.rules if r.rule == "no unrelated conductors"
                )
                self.assertTrue(rule.passed, rule.detail)
                self.assertEqual(group.allowed, "")

    def test_a_column_that_no_place_keeps_off_names_the_conflict(self) -> None:
        for pdk_name in _PDKS:
            with self.subTest(pdk=pdk_name):
                with self.assertRaises(ConstraintError) as raised:
                    _drawn(pdk_name, FIXED)
                self.assertIn(
                    "no unrelated conductors over M1/M2: wire.T", str(raised.exception)
                )

    def test_the_waiver_lets_the_routing_cross_and_is_reported(self) -> None:
        # Allowed, x's column stands over the gate where its contact puts
        # it; the matching test measures the group as before and reports
        # the waiver with it, which the sign-off table names.
        for pdk_name in _PDKS:
            with self.subTest(pdk=pdk_name):
                layout = _drawn(
                    pdk_name, FIXED, [allow_unrelated_conductors("M2", "M1", why=WHY)]
                )
                self.assertTrue(_over(layout))
                cell = layout.finish()
                report = matching.report(cell, layout.schematic.package, pdk_name)
                (group,) = report.groups
                self.assertEqual(group.allowed, WHY)
                (rule,) = (
                    r for r in group.rules if r.rule == "no unrelated conductors"
                )
                self.assertFalse(rule.passed)


class StatementTest(unittest.TestCase):
    def test_a_statement_names_what_it_states(self) -> None:
        self.assertEqual(
            str(allow_unrelated_conductors("M2", "M1", why=WHY)),
            f"allow_unrelated_conductors('M1', 'M2', why={WHY!r})",
        )

    def test_a_statement_that_means_nothing_is_refused(self) -> None:
        for members, why, message in (
            (("M1",), WHY, "by all its members"),
            (("M1", "M2", "M1"), WHY, "names M1 twice"),
            (("M1", ""), WHY, "name valid devices"),
            (("M1", "M2"), " ", "say why"),
        ):
            with self.subTest(members=members, why=why):
                with self.assertRaisesRegex(PictureError, message):
                    allow_unrelated_conductors(*members, why=why)
                with self.assertRaisesRegex(LayoutError, message):
                    layout_lib.allow_unrelated_conductors(*members, why=why)

    def test_the_layout_refuses_members_that_arent_one_such_group(self) -> None:
        for precise, members in (
            (True, ("M1", "M3")),
            (True, ("M1", "M2", "M3")),
            (False, ("M1", "M2")),
        ):
            with self.subTest(precise=precise, members=members):
                layout, _ = _placed("gf180mcuD", precise=precise)
                with self.assertRaisesRegex(
                    LayoutError, "aren't all the members of one matched group"
                ):
                    layout.state(
                        layout_lib.allow_unrelated_conductors(*members, why=WHY)
                    )

    def test_the_cell_records_it(self) -> None:
        # In the cell's library, which the matching test reads.
        layout = _drawn(
            "gf180mcuD", FIXED, [allow_unrelated_conductors("M1", "M2", why=WHY)]
        )
        cell = layout.finish()
        (allowed,) = cell.allow_unrelated_conductors
        self.assertEqual((allowed.members, allowed.why), (("M1", "M2"), WHY))
        back = cells.from_library(cell.library("gf180mcuD"))
        self.assertEqual(
            back.allow_unrelated_conductors, cell.allow_unrelated_conductors
        )


if __name__ == "__main__":
    unittest.main()
