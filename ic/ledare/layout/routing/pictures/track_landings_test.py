"""Landings on a collector's track (pictures.md, "Landings on a track"): a
column lands on the track with ◆ (ASCII %) where it stands, anywhere along
the track, its pad the track's metal, taking no contact; what the
expansion and the lowering refuse, a process that doesn't stack vias
among it; a mirrored collector with its landing; and the edit tools keep
it, moving a landing's column along its track. Landing_cases.py's TRACK
draws it on the preamplifier's tail, which :landings_check_test_<pdk>
checks with DRC and LVS."""

from __future__ import annotations

import unittest
from collections.abc import Sequence
from dataclasses import replace
from typing import Literal

from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import Layout, LayoutError, NativeRows
from ic.ledare.layout.routing import Design
from ic.ledare.layout.routing import graph as core
from ic.ledare.layout.routing.lowering import apply_lowering
from ic.ledare.layout.routing.pictures import (
    Drawn,
    Expansion,
    Picture,
    PictureError,
    Symmetry,
    draw,
    expand,
    overlay,
    parse,
)
from ic.ledare.layout.routing.pictures.landing_cases import CASES, TRACK
from ic.ledare.layout.routing.pictures.sources import Source
from ic.ledare.layout.routing.pictures.testing import (
    Composition,
    edit_outcomes,
    summary,
)
from ic.ledare.pdk import pdk as pdks
from ic.ledare.pdk import pdk_pb2

_PDKS = ("gf180mcuD", "sky130A")
_CASE = CASES["track"]
_TRACK = "tail.tail.sd.collect"
_LANDINGS = ("landing.L.tail+1", "landing.R.tail+1")


def _placed(pdk: pdks.Pdk) -> tuple[Layout, NativeRows]:
    layout = Layout(_CASE.block(pdk), pdk)
    return layout, _CASE.place(layout)


def _expanded(text: str = TRACK, pdk_name: str = "gf180mcuD") -> Expansion:
    _, native = _placed(pdks.load(pdk_name))
    return expand(parse(text), native, name="track", symmetry=_CASE.symmetry)


def _drawn(pdk: pdks.Pdk) -> tuple[Drawn, list[tuple[str, Shape]]]:
    layout, native = _placed(pdk)
    expansion = expand(_CASE.routing(), native, name="track", symmetry=_CASE.symmetry)
    drawn = draw(layout, expansion, native)
    layout.finish()
    return drawn, list(drawn.lowered.shapes)


def _shape(shapes: Sequence[tuple[str, Shape]], owner: str, layer: str) -> Rect:
    (rect,) = [s.rect for o, s in shapes if o == owner and s.layer == layer]
    return rect


def _cuts(shapes: Sequence[tuple[str, Shape]], owner: str, layer: str) -> Rect:
    """The box of ``owner``'s cuts of ``layer``, one or more."""
    return Rect.bounding(s.rect for o, s in shapes if o == owner and s.layer == layer)


def _apart(a: Rect, b: Rect) -> int:
    """How far apart two rectangles are along x, negative where they
    overlap."""
    return max(b.x0 - a.x1, a.x0 - b.x1)


class ParseTest(unittest.TestCase):
    def test_written_in_ascii_and_kept_in_unicode(self) -> None:
        written = "              A\ntop  x.sd v --%-- x.sd v"
        kept = parse(written)
        self.assertEqual(kept.formatted(), "              A\ntop   x.sd↓ ━━◆━━ x.sd↓\n")
        node = kept.nodes[(0, 14)]
        self.assertTrue(node.landing and node.via)
        self.assertEqual(dict(node.arms), {"l": "m2", "r": "m2"})
        self.assertEqual(parse(kept.formatted()).formatted(), kept.formatted())

    def test_a_landing_touches_no_other_via(self) -> None:
        with self.assertRaisesRegex(PictureError, "two vias touch"):
            parse("top  x.sd↓ ━━◆•━━ x.sd↓")

    def test_an_overlays_landing_stands_on_no_via_below(self) -> None:
        base = parse("top  x.sd↓ ━━•━━ x.sd↓")
        with self.assertRaisesRegex(PictureError, "the overlay's ◆ stands on a via"):
            overlay(base, parse("top          ◆"))

    def test_an_overlays_landing_on_a_track_below_is_a_landing(self) -> None:
        # Its column drawn in the overlay, over what the track's line holds.
        base = parse("top  x.sd↓ ━━━━━ x.sd↓")
        combined = overlay(base, parse("top           ◆\n              ║"))
        node = combined.nodes[(0, 14)]
        self.assertTrue(node.landing and node.via)
        self.assertEqual(dict(node.arms), {"l": "m2", "r": "m2"})
        self.assertEqual(node.stacked, frozenset({"m3"}))


class ExpandTest(unittest.TestCase):
    def test_it_lands_on_the_track_and_takes_no_contact(self) -> None:
        expansion = _expanded()
        landings = {
            n.name: n
            for n in expansion.graph.nodes
            if isinstance(n, core.Via) and n.on is not None
        }
        self.assertEqual(sorted(landings), list(_LANDINGS))
        for landing in landings.values():
            self.assertEqual((landing.bottom, landing.top), ("m2", "m3"))
            self.assertEqual(landing.on, (f"{_TRACK}.via0", f"{_TRACK}.via5"))
        # Taking no contact, explain lists none for them.
        taken = {cell for _, cell, _ in expansion.taken}
        self.assertNotIn((3, 16), taken)
        self.assertIn(
            (
                (3, 16),
                f"◆ landing.L.tail+1: lands on {_TRACK}'s track, m2 to m3, where "
                "its column stands, from the track's first contact to its last",
            ),
            expansion.notes,
        )
        self.assertEqual(expansion.asymmetric, ())

    def test_no_order_ties_it_to_the_tracks_contacts(self) -> None:
        orders = _expanded().graph.orders
        for order in orders:
            if any(item in _LANDINGS for item in order.items):
                self.assertFalse(
                    any(item.startswith(_TRACK) for item in order.items), order
                )
        # Two landings on one track face on the column's layer only: on the
        # track's, their pads are its metal.
        between = [o for o in orders if set(o.items) == set(_LANDINGS)]
        self.assertTrue(all("m2" not in o.layers for o in between), between)

    def test_the_rules_for_vias_dont_count_it(self) -> None:
        # A • between the labels is still the middle contact, or the gap
        # between the middle two, beside two landings: here the spine of a
        # column on the axis, X, from the upper track's middle contact.
        notes = dict(_expanded(_SPINE).notes)
        self.assertEqual(
            notes[(3, 34)],
            f"• spine of {_TRACK}, rising on m3 at the gap between contacts 3 "
            "and 4 of 6 (x -1.52 and 1.52)",
        )
        self.assertIn("lands on", notes[(3, 16)])
        self.assertIn("lands on", notes[(3, 52)])

    def test_an_overlay_lands_a_column_on_the_track_below(self) -> None:
        # L's column and its landing drawn in an overlay, over TRACK without
        # them: the overlay's via stacks on the upper track's, and its ◆ on
        # the tail's track below lands there.
        lines = TRACK.split("\n")
        lines[4] = lines[4][:16] + " " + lines[4][17:]
        lines[5] = lines[5][:16] + "━" + lines[5][17:]
        top = """
                L
upper
                •
                ║
                ◆
"""
        _, native = _placed(pdks.load("gf180mcuD"))
        picture = overlay(parse("\n".join(lines)), parse(top))
        expansion = expand(picture, native, name="track")
        landing = next(n for n in expansion.graph.nodes if n.name == _LANDINGS[0])
        assert isinstance(landing, core.Via)
        self.assertEqual((landing.bottom, landing.top), ("m2", "m3"))
        self.assertEqual(landing.on, (f"{_TRACK}.via0", f"{_TRACK}.via5"))

    def test_with_one_label_it_stands_before_the_end_contact(self) -> None:
        # tail.sd↓ ━◆━━• : the track runs from the label through the landing
        # to its last contact, from whose via R rises.
        expansion = _expanded(TRACK.replace("◆━tail.sd↓", "•", 1))
        landing = next(n for n in expansion.graph.nodes if n.name == "landing.L.tail+1")
        assert isinstance(landing, core.Via)
        self.assertEqual(landing.on, (f"{_TRACK}.via0", f"{_TRACK}.via5"))
        self.assertIn(
            f"• spine of {_TRACK}, rising on m3 at contact 6 of 6",
            dict(expansion.notes)[(3, 53)],
        )


# TRACK with a column on the axis, X, from a • between the upper track's
# labels, its middle contact, to one between the tail track's, the gap
# between its middle two.
_SPINE = """
                L                 X                 R
upper   [ x.sd+g @x                                         ]  # M1 | M1
                •━• tail.sd↓ ━━━━━•━━━━━ tail.sd↓ •━•
tail    [       ║ ibias.sd+g      ║  vss.sd↓        ║       ]  # M5 M0 | M0 M5
       tail.sd↓━◆━━━━━━━━━━━━━━━━━•━━━━━━━━━━━━━━━━━◆━tail.sd↓
vss     [──────────────── @vss ─────────────────────────────]
"""


class RefuseTest(unittest.TestCase):
    def assert_refused(self, text: str, message: str) -> None:
        with self.assertRaisesRegex(PictureError, message):
            _expanded(text)

    def test_off_a_collectors_track(self) -> None:
        # On the feed past the upper track's end contact, and on a wire that
        # no label collects, from L's column to R's.
        wire = """
                L                                    R
upper   [ x.sd+g @x                                           ]  # M1 | M1
                •━• tail.sd↓ ━━━━━━━━━━━━ tail.sd↓ •━•
tail    [       ║ ibias.sd+g @ibias  vss.sd↓         ║        ]  # M5 M0 | M0 M5
                •━━━━━━━━━━━━━━━━━◆━━━━━━━━━━━━━━━━━━•
                ║                                    ║
       tail.sd↓━◆━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━◆━tail.sd↓
vss     [──────────────── @vss ───────────────────────────────]
"""
        for text, at in (
            (TRACK.replace("•━• tail.sd↓", "◆━• tail.sd↓", 1), "line 2, column 17"),
            (wire, "line 4, column 35"),
        ):
            self.assert_refused(
                text,
                rf"{at}: ◆ lands a column on a collector's track, between the "
                r"contacts that its labels collect, but this one stands on no "
                r"collector's track: on a wire that no label collects, or a feed "
                r"past a collector's via, a column lands on a via, •",
            )

    def test_a_column_at_a_labels_end_contact(self) -> None:
        # L's column from the • at the upper track's left label, its end
        # contact, rather than through the feed, •━•, that TRACK draws: the
        # via joins the track alone, which the lowering found as an end that
        # isn't on m3. With the track's right label too, and without it.
        at_end = TRACK.replace("•━• tail.sd↓ ━━", "• tail.sd↓ ━━━━", 1)
        alone = at_end.replace(" tail.sd↓ •━•", "━━━━━━━━━━•━•", 1)
        for text, spine in (
            (at_end, "a column from a • between its labels, the collector's spine"),
            (alone, "the label at the run's other end, which makes this • the "),
        ):
            self.assert_refused(
                text,
                r"line 2, column 17: a column on m3 meets the • at tail\.sd↓, "
                r"upper\.tail\.sd\.collect's end contact there, which joins only "
                rf"its track on m2: draw a run on m2 from it to the column's via "
                rf"\(•━•\), or {spine}",
            )

    def test_on_a_rail(self) -> None:
        # A rail draws no contact, so its landings are •.
        self.assert_refused(
            TRACK.replace("@vss ─────", "@vss ──◆──", 1),
            r"line 5, column 34: ◆ lands a column on a collector's track, not on "
            r"a rail: a column lands on a rail with a via, •, which can only be a "
            r"landing there, as a rail draws no contact",
        )

    def test_at_the_tracks_end(self) -> None:
        text = """
                L
upper   [ x.sd+g @x                                ]  # M1 | M1
                •━• tail.sd↓ ━ tail.sd↓ •
tail    [       ║ ibias.sd+g @ibias    vss.sd↓     ]  # M5 M0 | M0 M5
       tail.sd↓━◆
vss     [──────────────── @vss ────────────────────]
"""
        self.assert_refused(
            text,
            r"line 4, column 17: ◆ stands within its track, which is drawn on both "
            r"sides of it, on m2: a column at the track's end rises from its end "
            r"contact's via, •",
        )

    def test_with_nothing_above_the_track(self) -> None:
        text = """
upper   [ x.sd+g @x                                ]  # M1 | M1
                  tail.sd↓ ━━━━ tail.sd↓
tail    [         ibias.sd+g @ibias    vss.sd↓     ]  # M5 M0 | M0 M5
       tail.sd↓━━━◆━━━━━━━━━━━━━━━━━━━━ tail.sd↓
vss     [──────────────── @vss ────────────────────]
"""
        self.assert_refused(
            text,
            r"line 4, column 19: ◆ joins its track, on m2, to a column above it, "
            r"but nothing above m2 meets it",
        )

    def test_under_a_column_below_the_tracks_layer(self) -> None:
        # An m1 stub from a contact lands on that contact's own via.
        text = """
upper   [ x.sd+g @x                                ]  # M1 | M1
                  tail.sd↓ ━━━━ tail.sd↓
tail    [         ibias.sd+g @ibias    vss.sd↓     ]  # M5 M0 | M0 M5
        [      tail.sd                             ]
                │
       tail.sd↓━◆━━━━━━━━━━━━━━━━━━━━━━ tail.sd↓
vss     [──────────────── @vss ────────────────────]
"""
        self.assert_refused(
            text,
            r"line 6, column 17: ◆ joins its track, on m2, to a column above it, "
            r"not to m1: a contact's stub lands on the contact's own via, •",
        )

    def test_touched_by_a_label(self) -> None:
        self.assert_refused(
            TRACK.replace("◆━tail.sd↓", "◆ tail.sd↓", 1),
            r"line 4, column 56: tail.sd↓ touches ◆ at L4C54, a landing, which "
            r"takes no contact: a contact's access lands on its own via, •",
        )

    def test_mirrored_by_a_via(self) -> None:
        # A • at R's place on the track is the gap between the middle two
        # contacts: drawn unlike L's landing.
        text = TRACK.replace("━━━━━━◆━tail.sd↓", "━━━━━━•━tail.sd↓", 1)
        expansion = _expanded(text)
        self.assertEqual(
            expansion.asymmetric,
            ("landing.L.tail+1 is drawn unlike its image tail.tail.sd.collect.spine",),
        )


class LowerTest(unittest.TestCase):
    def test_it_stands_on_the_track_where_its_column_does(self) -> None:
        # On the track's line, at the x of the upper row's end contacts'
        # feeds, between the track's third and fourth contacts.
        for pdk_name in _PDKS:
            with self.subTest(pdk=pdk_name):
                drawn, shapes = _drawn(pdks.load(pdk_name))
                at = {name: (x, y) for name, x, y in drawn.lowered.points}
                taps = [at[f"{_TRACK}.via{k}"] for k in range(6)]
                left, right = (at[name] for name in _LANDINGS)
                self.assertEqual({left[1], right[1]}, {taps[0][1]})
                self.assertEqual(left[0], at["via.L.upper+1"][0])
                self.assertEqual(left[0], -right[0])
                self.assertTrue(taps[1][0] < left[0] < taps[3][0])
                self.assertEqual(drawn.completed, ())
                # Its pad joins the track's m2, as one conductor with it.
                track = _shape(shapes, f"{_TRACK}.bus0", "m2")
                pad = _shape(shapes, "landing.L.tail+1", "m2")
                self.assertLessEqual(pad.y0, track.y0)
                self.assertTrue(track.x0 <= left[0] <= track.x1)

    def test_its_cut_stands_on_a_contacts_where_vias_stack(self) -> None:
        # On gf180mcuD the landing's via2, two cuts, overlaps the third
        # contact's via1, two cuts too, which neither process's rules
        # forbid; on sky130A it stands between the third and fourth
        # contacts, one cut there, as TRACK's gaps leave its second no
        # room.
        gap = {}
        for pdk_name in _PDKS:
            _, shapes = _drawn(pdks.load(pdk_name))
            cut = _cuts(shapes, "landing.L.tail+1", "via2")
            contact = _cuts(shapes, f"{_TRACK}.via2", "via1")
            gap[pdk_name] = _apart(cut, contact)
        self.assertLess(gap["gf180mcuD"], 0)
        self.assertGreater(gap["sky130A"], 0)

    def test_where_vias_dont_stack_it_is_refused(self) -> None:
        # gf180mcuD with a rule that keeps via2 0.26 um from via1, as on a
        # process that doesn't stack them: the landing would stand in one of
        # the gaps between contacts, which nothing says.
        descriptor = pdk_pb2.Pdk()
        descriptor.CopyFrom(pdks.load("gf180mcuD").descriptor)
        descriptor.layout.rules.add(layer="via2", other="via1", space_nm=260)
        with self.assertRaisesRegex(
            LayoutError,
            r"landing.L.tail\+1: gf180mcuD's rules keep via2 0.26 um from via1, so "
            rf"this landing's via2 can't stand on {_TRACK}.via0's via1, as it may "
            r"anywhere along its track",
        ):
            _drawn(pdks.Pdk(descriptor))

    def test_a_mirrored_collector_keeps_its_landing_on_its_track(self) -> None:
        # A transform copies a collector's vias in order, so that under
        # mirror_x or a half turn the copy's first via is its rightmost, and
        # the graph names the copied landing's ends right first: the
        # lowering orders them along the track's run.
        for pdk_name in _PDKS:
            for kind in ("mirror_x", "half_turn"):
                with self.subTest(pdk=pdk_name, kind=kind):
                    self.assert_lands_on_its_image(pdk_name, kind)

    def assert_lands_on_its_image(
        self, pdk_name: str, kind: Literal["mirror_x", "half_turn"]
    ) -> None:
        layout, native = _placed(pdks.load(pdk_name))
        (tail,) = [r for r in native.rows if r.declaration.name == "tail"]
        drains = tail.sources("tail", kind="sd")
        d = Design("mirrored")
        left = d.bundle("left", sources=drains[:3], layer="m1")
        right = d.bundle("right", sources=drains[3:], layer="m1")
        track = d.collect("track", left, layer="m2", side="down")
        landing = d.land("landing", track, top="m3")
        d.transform(
            "image",
            d.group("half", [track, landing]),
            kind=kind,
            attach=dict(zip(left.contacts, reversed(right.contacts))),
            about=(left.contacts[0], right.contacts[-1]),
        )
        graph = d.finish().graph()
        (image,) = [n for n in graph.nodes if n.name == "image.landing"]
        assert isinstance(image, core.Via)
        self.assertEqual(image.on, ("image.track.via0", "image.track.via2"))
        lowered = apply_lowering(
            layout, graph, native.pins, native.objects, native.object_layers
        )
        x = {name: value for name, value, _ in lowered.points}
        self.assertEqual(x["image.landing"], -x["landing"])
        self.assertTrue(
            x["image.track.via2"] <= x["image.landing"] <= x["image.track.via0"]
        )

    def test_the_lowering_refuses_a_landing_on_no_track(self) -> None:
        # The routing IR's landing, a Via on two of a track's vias, as the
        # expansion writes it, changed into what the lowering refuses.
        layout, native = _placed(pdks.load("gf180mcuD"))
        graph = _expanded().graph
        pin = next(n.name for n in graph.nodes if isinstance(n, core.Pin))
        for changes, message in (
            (
                {"at": pin},
                "a landing stands on a track between two of its vias, at no pin",
            ),
            (
                {"on": (pin, f"{_TRACK}.via5")},
                "a landing stands on a track between two of its vias, at no pin",
            ),
            (
                {"bottom": "m3", "top": "m4"},
                rf"lands on a track of m3, which {_TRACK}.via0 doesn't reach",
            ),
            (
                {"on": (f"{_TRACK}.via0", "upper.tail.sd.collect.via0")},
                rf"lands on a track of m2 from {_TRACK}.via0 to "
                r"upper.tail.sd.collect.via0, but no straight run of m2 joins them",
            ),
        ):
            with self.subTest(changes=changes):
                changed = replace(
                    graph,
                    nodes=tuple(
                        replace(n, **changes) if n.name == _LANDINGS[0] else n
                        for n in graph.nodes
                    ),
                )
                with self.assertRaisesRegex(
                    LayoutError, "landing.L.tail.1: " + message
                ):
                    apply_lowering(
                        layout,
                        changed,
                        native.pins,
                        native.objects,
                        native.object_layers,
                    )


# TRACK with room for L's and R's columns to move: their feeds three
# columns long, the labels on their rows' lines clear of them, and the
# tail's track drawn on past them.
ROOM = """
                        L                                               R
upper   [ x.sd+g @x                                                                     ]  # M1 | M1
                        •━━━• tail.sd↓ ━━━━━━━━━━━━━━━━━━━ tail.sd↓ •━━━•
tail    [               ║         ibias.sd+g @ibias   vss.sd↓           ║               ]  # M5 M0 | M0 M5
        tail.sd↓━━━━━━━━◆━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━◆━━━━━━━tail.sd↓
vss     [─────────────────────────────── @vss ──────────────────────────────────────────]
"""

# What the edit tools' every edit, and every move and swap of a column, do
# to ROOM's routing, which none changes: L (column 25) moved to 20 to 28,
# or R (73) to 71 to 79, takes its landing along the track, and, its image
# staying, mirror_x's pairs with it; and so do columns inserted or deleted
# beside the feeds, which move one of a pair and not its image. Without the
# declaration, those are the same routing.
ROOM_EDITS = """
ROOM
  ROOM: 89 same, 25 symmetry
    moves and swaps: 14 symmetry
    symmetry: insert_columns 26-40 70-73, delete_columns 26-28 70-72, move_column 25>(20-24 27 28) 73>(71 72 75-79)
"""
ROOM_EDITS_UNDECLARED = """
ROOM
  ROOM: 114 same
    moves and swaps: 14 same
"""


class EditTest(unittest.TestCase):
    def outcomes(
        self, name: str, text: str, symmetry: Sequence[Symmetry] = _CASE.symmetry
    ) -> str:
        _, native = _placed(pdks.load("gf180mcuD"))

        def expanded(picture: Picture, symmetry: Sequence[Symmetry]) -> Expansion:
            return expand(picture, native, name="track", symmetry=symmetry)

        composition = Composition((name,))
        outcomes = edit_outcomes([Source(name, text)], composition, expanded, symmetry)
        wrong = [str(o) for o in outcomes if o.verdict in ("changed", "error")]
        self.assertEqual(wrong, [])
        return summary(composition, outcomes)

    def test_every_accepted_edit_keeps_the_routing(self) -> None:
        self.assertTrue(self.outcomes("TRACK", TRACK))

    def test_moving_a_landings_column_moves_the_landing(self) -> None:
        self.assertEqual(self.outcomes("ROOM", ROOM), ROOM_EDITS.lstrip("\n"))
        self.assertEqual(
            self.outcomes("ROOM", ROOM, ()), ROOM_EDITS_UNDECLARED.lstrip("\n")
        )


if __name__ == "__main__":
    unittest.main()
