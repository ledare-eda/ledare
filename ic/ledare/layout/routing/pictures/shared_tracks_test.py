"""One track for two rows' contacts: a run between labels of one bundle
of the two rows either side of its line collects both rows' contacts,
each escaping towards it on its label's side; a •'s contact is the
track's, both rows' contacts together; explain names each contact's row;
the edit tools keep what it says; and it lowers."""

from __future__ import annotations

import re
import unittest
from collections.abc import Sequence
from dataclasses import dataclass, replace

from ic.ledare import units
from ic.ledare.layout.layout import Layout, NativeRows, row, tap
from ic.ledare.layout.routing import graph as core
from ic.ledare.layout.routing import lowered
from ic.ledare.layout.routing.lowering import Lack
from ic.ledare.layout.routing.lowering.metric import ConstraintError
from ic.ledare.layout.routing.lowering.results import Limits
from ic.ledare.layout.routing.pictures import (
    Expansion,
    Picture,
    PictureError,
    Symmetry,
    draw,
    expand,
    mirror_x,
    parse,
)
from ic.ledare.layout.routing.pictures import expansion as expansions
from ic.ledare.layout.routing.pictures.explain import between
from ic.ledare.layout.routing.pictures.sources import Source
from ic.ledare.layout.routing.pictures.testing import Composition, edit_outcomes
from ic.ledare.pdk import pdk as pdks
from ic.ledare.schematic.intents import Symmetric
from ic.ledare.schematic.schematic import Block, Netlist, ground, inout

_PDKS = ("gf180mcuD", "sky130A")

# The tail's drains and the pair's sources on one track between the two
# rows: the pair's escape down to it, the tail's up. The vias at its ends
# are the track's first and last contacts, the pair's on both PDKs; the
# column on the axis rises from its middle, the pair's middle contact. The
# gates' accesses give mirror_x its centre.
SHARED = """
          A          T          B
             i1.g↑ • ║ • i2.g↑
pair    [            ║            ]  # M1 | M2
          • t.sd↓ ━━━•━━━ t.sd↑ •
tail    [                         ]  # M0 | M0
vss     [────────── vss ──────────]
"""

MIRROR = mirror_x(o1="o2", i1="i2", A="B")


@dataclass(frozen=True)
class Tail:
    """The row below the pair: as its row writes it, its transistor's
    fingers and how much longer it is than the least length; or, ``alike``,
    a pair alike, whose sources are t too."""

    row: str = "M0 | M0"
    fingers: int = 2
    longer: int = 0
    alike: bool = False


# The pair's sources at the middle and a pitch either side, the tail's
# drains between them: x -1.60, 0, 1.60 and -0.80, 0.80 on gf180mcuD, and
# -0.86, 0, 0.86 and -0.43, 0.43 on sky130A.
TAIL = Tail()
# A tail of one finger, whose drain stands next to the pair's middle source,
# 0.40 µm off on gf180mcuD and 0.215 µm on sky130A: nearer than a via's
# pitch; and four contacts in all.
ONE = Tail("M0", fingers=1)
# A longer tail, whose drains stand outside the pair's sources, at -2.40
# and 2.40 on gf180mcuD.
FAR = Tail(longer=1600)
# A pair alike, whose sources face the pair's, at one x each.
ALIKE = Tail("M3 | M4", alike=True)


def _block(pdk: pdks.Pdk, tail: Tail) -> Block:
    core_class = pdk.device_class("core")
    least = core_class.min_length_nm
    netlist = Netlist()
    pair = core_class.nmos(w=units.um(2), l=least, fingers=2)
    netlist.add("M1", pair, d="o1", g="i1", s="t", b="vss")
    netlist.add("M2", pair, d="o2", g="i2", s="t", b="vss")
    if tail.alike:
        netlist.add("M3", pair, d="p1", g="j1", s="t", b="vss")
        netlist.add("M4", pair, d="p2", g="j2", s="t", b="vss")
        netlist.add_intents(Symmetric(("M3", "M4")))
    else:
        device = core_class.nmos(
            w=units.um(tail.fingers), l=least + tail.longer, fingers=tail.fingers
        )
        netlist.add("M0", device, d="t", g="bias", s="vss", b="vss")
    netlist.add_intents(Symmetric(("M1", "M2")))
    nets = ["o1", "o2", "i1", "i2", "t"]
    nets += ["p1", "p2", "j1", "j2"] if tail.alike else ["bias"]
    return netlist.build("shared", [*(inout(net) for net in nets), ground("vss")])


def _placed(pdk_name: str, tail: Tail = TAIL) -> tuple[Layout, NativeRows]:
    pdk = pdks.load(pdk_name)
    layout = Layout(_block(pdk, tail), pdk)
    rows = (
        row("M1 | M2", name="pair", sd="down"),
        row(tail.row, name="tail", sd="up"),
        tap("vss", name="vss"),
    )
    return layout, layout.place_rows(*rows, gaps=[1500, 600])


def _expanded(
    pdk_name: str,
    text: str = SHARED,
    symmetry: Sequence[Symmetry] = (MIRROR,),
    tail: Tail = TAIL,
) -> Expansion:
    _, native = _placed(pdk_name, tail)
    return expand(parse(text), native, name="shared", symmetry=symmetry)


class ExpandTest(unittest.TestCase):
    def test_one_track_takes_both_rows_contacts_left_to_right(self) -> None:
        for pdk_name in _PDKS:
            with self.subTest(pdk=pdk_name):
                expansion = _expanded(pdk_name)
                native = expansion.native
                assert native is not None
                accesses = [
                    a
                    for a in expansion.graph.accesses
                    if a.name.startswith("pair+tail.t.sd.collect.")
                ]
                # The pair's three sources and the tail's two drains, in
                # order of x, each escaping towards the track.
                xs = [native.pins[_source(expansion, a.pin)].rect.cx for a in accesses]
                self.assertEqual(xs, sorted(xs))
                self.assertEqual(
                    [(_row(expansion, a.pin), a.side) for a in accesses],
                    [
                        ("pair", "down"),
                        ("tail", "up"),
                        ("pair", "down"),
                        ("tail", "up"),
                        ("pair", "down"),
                    ],
                )
                # Its vias are on one wire after another, left to right.
                buses = [
                    s for s in expansion.graph.segments if ".collect.bus" in s.name
                ]
                self.assertEqual(len(buses), 4)
                self.assertEqual({s.direction for s in buses}, {"right"})
                self.assertEqual(expansion.contradictions(pdk_name), ())

    def test_a_via_is_the_tracks_contact_both_rows_together(self) -> None:
        # The vias at the labels are the track's first and last contacts,
        # and the column between them rises from its middle one, the third
        # of five: the pair's second. Each label stands for its row's.
        for pdk_name in _PDKS:
            with self.subTest(pdk=pdk_name):
                notes = dict(_expanded(pdk_name).notes)
                self.assertRegex(
                    notes[(2, 10)],
                    r"^• pair\+tail\.t\.sd\.collect's via at contact 1 of 5, "
                    r"pair's contact 1 of 3 \(x -[\d.]+\)$",
                )
                self.assertRegex(
                    notes[(2, 32)],
                    r"^• pair\+tail\.t\.sd\.collect's via at contact 5 of 5, "
                    r"pair's contact 3 of 3 \(x [\d.]+\)$",
                )
                self.assertEqual(
                    notes[(2, 21)],
                    "• spine of pair+tail.t.sd.collect, rising on m3 at contact 3 "
                    "of 5, pair's contact 2 of 3 (x 0.00)",
                )
                self.assertEqual(
                    notes[(2, 12)],
                    "t.sd↓: collector pair+tail.t.sd.collect: pair's 3 t sd "
                    "contacts on m2, below them, on one track with tail's",
                )
                self.assertEqual(
                    notes[(2, 26)],
                    "t.sd↑: collector pair+tail.t.sd.collect: tail's 2 t sd "
                    "contacts on m2, above them, on one track with pair's",
                )

    def test_explain_lists_each_labels_contacts_under_its_row(self) -> None:
        text = _expanded("gf180mcuD").explain("gf180mcuD")
        listing = text[text.index("Contacts on gf180mcuD") :]
        pair = listing[listing.index("  pair sd") : listing.index("  pair gate")]
        tail = listing[listing.index("  tail sd") : listing.index("  tail gate")]
        self.assertEqual(pair.count("L3C13 t.sd"), 3)
        self.assertEqual(tail.count("L3C27 t.sd"), 2)
        self.assertNotIn("L3C27", pair)
        self.assertNotIn("L3C13", tail)

    def test_an_even_track_rises_from_the_gap_between_its_middle_two(
        self,
    ) -> None:
        # With a tail of one finger, the track has four contacts: the column
        # rises between the second and the third, the pair's middle source
        # and the tail's drain.
        for pdk_name, x in (("gf180mcuD", "0.40"), ("sky130A", "0.215")):
            with self.subTest(pdk=pdk_name):
                notes = dict(_expanded(pdk_name, tail=ONE).notes)
                self.assertEqual(
                    notes[(2, 21)],
                    "• spine of pair+tail.t.sd.collect, rising on m3 at the gap "
                    "between contacts 2 and 3 of 4, pair's contact 2 of 3 and "
                    f"tail's contact 1 of 1 (x 0.00 and {x})",
                )

    def test_each_rows_members_are_where_its_label_is(self) -> None:
        # The tail's escape is drawn at the tail's label, the pair's at the
        # pair's, which messages and added orders name them by.
        expansion = _expanded("gf180mcuD")
        escapes = {
            _row(expansion, s.start): s.name
            for s in expansion.graph.segments
            if s.name.startswith("pair+tail.t.sd.collect.escape")
        }
        self.assertEqual(expansion.where(escapes["pair"]), (2, 12))
        self.assertEqual(expansion.where(escapes["tail"]), (2, 26))

    def test_explain_compares_the_pdks_apart_from_positions(self) -> None:
        # The same rows' contacts at the track's ends and middle on both
        # PDKs: the same apart from positions and counts.
        self.assertEqual(
            between({pdk: _expanded(pdk) for pdk in _PDKS}),
            "Between PDKs (gf180mcuD, sky130A): the same, apart from positions\n",
        )

    def test_explain_reports_a_row_that_differs(self) -> None:
        # Which row's contact a via is stands outside its position, so the
        # comparison reports it: here the track's ends are the tail's with a
        # longer tail, as they might be on another PDK.
        found = between(
            {"near": _expanded("gf180mcuD"), "far": _expanded("gf180mcuD", tail=FAR)}
        )
        self.assertIn(
            "L3C11  • pair+tail.t.sd.collect's via at contact 1 of 5, {near: "
            "pair's contact 1 of 3 | far: tail's contact 1 of 2}\n",
            found,
        )

    def test_which_label_stands_left_means_nothing(self) -> None:
        # Each label names its row's contacts by its arrow; the track takes
        # them all, so its mirror image, the labels swapped, says the same.
        swapped = SHARED.replace("t.sd↓ ━━━•━━━ t.sd↑", "t.sd↑ ━━━•━━━ t.sd↓")
        for pdk_name in _PDKS:
            with self.subTest(pdk=pdk_name):
                one, other = _expanded(pdk_name), _expanded(pdk_name, swapped)
                self.assertEqual(one.graph, other.graph)
                self.assertEqual(one.asymmetric, ())
                # The track's ends, and the gates' accesses; and on the
                # axis, held there, the column's via on the track and its
                # top.
                self.assertEqual([n[1:] for n in one.symmetry], [(2, 2)])

    def test_contacts_whose_windows_overlap_are_refused(self) -> None:
        # Below the pair, a pair alike: their sources face each other, two
        # at each x, which would need one via for both, where a track draws
        # a via for each contact. So do contacts 100 nm apart, with the tail
        # 700 nm longer on gf180mcuD.
        for tail, xs in (
            (ALIKE, "-1.60 and -1.60"),
            (Tail(longer=700), "-1.60 and -1.50"),
        ):
            with (
                self.subTest(tail=tail),
                self.assertRaisesRegex(
                    PictureError,
                    re.escape(
                        "line 3, column 13: t.sd↓ and t.sd↑ collect pair's t sd "
                        f"contact 1 of 3 and tail's t sd contact 1 of "
                        f"{3 if tail.alike else 2}, at x {xs}, whose windows overlap "
                        "across x: one track takes a via for each contact, which "
                        "can't stand on both. Collect the two rows' contacts on two "
                        "tracks"
                    ),
                ),
            ):
                _expanded("gf180mcuD", tail=tail)

    def test_mixed_arrows_on_one_rows_collector_are_refused(self) -> None:
        # On the pair's line, both labels name the pair's contacts, which
        # escape to one track on one side.
        mixed = """
pair    [  t.sd↑ ━━━━━━━━━ t.sd↓  ]  # M1 | M2
tail    [                         ]  # M0 | M0
vss     [────────── vss ──────────]
"""
        with self.assertRaisesRegex(
            PictureError,
            re.escape(
                "line 1, column 28: t.sd↓ and t.sd↑ name pair's contacts on one "
                "collector, escaping on sides that differ"
            ),
        ):
            _expanded("gf180mcuD", mixed, ())

    def test_a_track_takes_two_rows_from_a_run_between_their_labels(self) -> None:
        # A via between the run and the second label: the run ends at the
        # via, which the second label touches, so it doesn't say where the
        # track ends.
        apart = SHARED.replace("━━━ t.sd↑ •", "━━━•t.sd↑ •")
        with self.assertRaisesRegex(
            PictureError,
            re.escape(
                "t.sd↑ names tail's contacts, but the collector's first label, "
                "t.sd↓, names pair's: one track takes two rows' contacts from a "
                "run between their labels"
            ),
        ):
            _expanded("gf180mcuD", apart, ())

    def test_a_label_of_another_bundle_ending_the_track_is_refused(self) -> None:
        # The pair's sources and the tail's gates of one net: on one run, the
        # track would take the first label's bundle and draw nothing of the
        # second's; past a via, each would collect its own, which nothing
        # joins; at the via, the second would take nothing.
        rows = """
pair    [                         ]  # M1 | M2
{}
tail    [                         ]  # M0 | M0
vss     [────────── vss ──────────]
"""
        for line, what in (
            ("            t.sd↓ ━━━━━━━ t.g↑", "run that t.sd↓ collects t.sd on"),
            ("            t.sd↓ ━━━•━━━ t.g↑", "run that t.sd↓ collects t.sd on"),
            ("            t.sd↓ ━━━━━━• t.g↑", "via that t.sd↓ collects t.sd at"),
        ):
            with (
                self.subTest(line=line),
                self.assertRaisesRegex(
                    PictureError,
                    re.escape(
                        f"line 2, column 27: t.g↑ ends the {what}: a track collects "
                        "one bundle"
                    ),
                ),
            ):
                _expanded("gf180mcuD", rows.format(line), ())


class DrawTest(unittest.TestCase):
    def test_the_track_lowers_between_the_rows(self) -> None:
        # Its vias on one y, between the rows; each escape reaches from its
        # contact to the track, from above or below.
        for pdk_name in _PDKS:
            with self.subTest(pdk=pdk_name):
                layout, native = _placed(pdk_name)
                expansion = expand(
                    parse(SHARED), native, name="shared", symmetry=[MIRROR]
                )
                drawn = draw(layout, expansion, native)
                at = {n: y for n, _, y in drawn.lowered.points}
                vias = [
                    y
                    for n, y in at.items()
                    if re.fullmatch(r"pair\+tail\.t\.sd\.collect\.via\d", n)
                ]
                self.assertEqual(len(set(vias)), 1)
                pair, tail = native.objects["row.pair"], native.objects["row.tail"]
                self.assertLess(tail.y1, vias[0])
                self.assertLess(vias[0], pair.y0)
                escapes = [
                    s.rect
                    for n, s in drawn.lowered.shapes
                    if ".collect.escape" in n and s.layer == "m1"
                ]
                self.assertEqual(sum(r.y1 > pair.y0 for r in escapes), 3)
                self.assertEqual(sum(r.y0 < tail.y1 for r in escapes), 2)

    def test_contacts_nearer_than_a_vias_pitch_are_refused(self) -> None:
        # The tail's one drain next to the pair's middle source: their
        # windows apart, but too near for a via each, which the lowering's
        # proof finds, and no order the picture states can help. Without
        # the mirror, as the tail's drain off the axis stands where its image
        # has no contact, and the column on the axis, which the mirror holds
        # there, rises right of the pair's middle source.
        for pdk_name, x in (("gf180mcuD", "0.40"), ("sky130A", "0.215")):
            with self.subTest(pdk=pdk_name):
                layout, native = _placed(pdk_name, ONE)
                expansion = expand(parse(SHARED), native, name="shared")
                with self.assertRaisesRegex(
                    PictureError,
                    re.escape(
                        "pair+tail.t.sd.collect: pair's t sd contact 2 of 3, at x "
                        f"0.00, and tail's t sd contact 1 of 1, at x {x}, are {x} "
                        f"µm apart on {pdk_name}, too near for a via each on one "
                        "track: the lowering's proof lacks "
                    )
                    + r".*(L3C13|L3C27).* apart on .*, which no order can give, as "
                    r"the contacts fix their x\. Collect the two rows' contacts on "
                    r"two tracks",
                ) as raised:
                    draw(layout, expansion, native)
                # Raised in place of the lowering's Unproven, it names the
                # limits that the lowering met it at, a build's.
                self.assertEqual(
                    lowered.limits_of(raised.exception), Limits(10.0, 100_000, 110.0)
                )

    def test_a_column_on_the_axis_over_an_asymmetric_row_contradicts_the_mirror(
        self,
    ) -> None:
        # The one-finger tail under the mirror: the column on the axis is its
        # own image, which the mirror holds there, but its via on the track
        # stands at the gap between the pair's middle source, on the axis,
        # and the tail's drain right of it, so it must stand right of the
        # axis, wherever the tail's drain stands right of it. The lowering
        # says so before its proof could find the two contacts too near,
        # which the expansion can't tell without the rules' via pitch, and
        # draw notes where the axis is and the contacts either side.
        for pdk_name, x in (("gf180mcuD", "0.40"), ("sky130A", "0.215")):
            with self.subTest(pdk=pdk_name):
                layout, native = _placed(pdk_name, ONE)
                expansion = expand(
                    parse(SHARED), native, name="shared", symmetry=[MIRROR]
                )
                with self.assertRaisesRegex(
                    ConstraintError,
                    re.escape(
                        "shared.mirror_x.0: mirror_x pair+tail.t.sd.collect.spine "
                        "(L3C22), its own image, about pair.i1.gate.0 (L1C14), "
                        "pair.i2.gate.1 (L1C26) (x): 2 "
                        "pair+tail.t.sd.collect.spine.x = 0 um\n"
                        "pair+tail.t.sd.collect.spine (L3C22) is its own image under "
                        "mirror_x, which holds it on its axis, at x 0.00, midway "
                        "between pair's i1 gate contact 1 of 1 and pair's i2 gate "
                        "contact 1 of 1; the picture draws it in the gap between "
                        "pair's t sd contact 2 of 3, at x 0.00, and tail's t sd "
                        f"contact 1 of 1, at x {x}"
                    ),
                ):
                    draw(layout, expansion, native)

    def test_only_two_contacts_of_one_track_are_too_near(self) -> None:
        # What the proof lacks apart between members of two tracks, or of one
        # contact, an order may give: draw goes on to add it.
        expansion = _expanded("gf180mcuD")
        via0, via1 = (f"pair+tail.t.sd.collect.via{i}" for i in (0, 1))
        _, contact = expansion.shared[via0]
        other = replace(
            expansion,
            shared={**expansion.shared, "other.collect.via0": ("other", contact)},
        )
        for lack in (
            Lack(via0, "via1", "other.collect.via0", "via1"),
            Lack(via0, "via1", "pair+tail.t.sd.collect.escape0", "m1"),
        ):
            expansions._crowded(other, [lack], "gf180mcuD")
        with self.assertRaisesRegex(PictureError, "too near for a via each"):
            expansions._crowded(other, [Lack(via0, "via1", via1, "via1")], "gf180mcuD")


class EditTest(unittest.TestCase):
    def test_every_accepted_edit_keeps_the_routing(self) -> None:
        for pdk_name in _PDKS:
            _, native = _placed(pdk_name)

            def expanded(picture: Picture, symmetry: Sequence[Symmetry]) -> Expansion:
                return expand(picture, native, name="shared", symmetry=symmetry)

            outcomes = edit_outcomes(
                [Source("SHARED", SHARED, "m2", "m3")],
                Composition(("SHARED",)),
                expanded,
                [MIRROR],
            )
            with self.subTest(pdk=pdk_name):
                self.assertTrue(outcomes)
                wrong = [str(o) for o in outcomes if o.verdict in ("changed", "error")]
                self.assertEqual(wrong, [])


def _source(expansion: Expansion, pin: str) -> str:
    return next(
        n.source
        for n in expansion.graph.nodes
        if isinstance(n, core.Pin) and n.name == pin
    )


def _row(expansion: Expansion, pin: str) -> str:
    """The row of the contact that a pin is: its binding name's first
    part."""
    return _source(expansion, pin).split(".")[0]


if __name__ == "__main__":
    unittest.main()
