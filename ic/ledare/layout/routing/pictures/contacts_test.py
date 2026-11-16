"""The contacts that explain lists, the picture's left-to-right claims
checked against them before lowering, elements that it draws side by side
at one x, what the picture means differently on each PDK, and the orders
that draw adds from the lowering's proof.

The rows are made up: MA (outp to z) and MB (z to vss) in one row over a
tap, placed "MA MB", which puts outp's contact left of vss's, or "MB MA",
which puts it right: two placements of one picture, as two PDKs' sizes
place a block's rows.
"""

import re
import unittest
from collections.abc import Callable
from dataclasses import replace
from unittest import mock

from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import Layout, Routed, Snapshot, row, tap
from ic.ledare.layout.routing import graph as core
from ic.ledare.layout.routing.lowered import DrawnGraph
from ic.ledare.layout.routing.lowering import Lack, Unproven, graph_rows, open_orders
from ic.ledare.layout.routing.lowering.failures import Unseparated
from ic.ledare.layout.routing.orders import SpatialOrder
from ic.ledare.layout.routing.pictures import (
    Expansion,
    Picture,
    PictureError,
    contacts,
    draw,
    expand,
    overlay,
    parse,
)
from ic.ledare.layout.routing.pictures.crossing_cases import CASES
from ic.ledare.layout.routing.pictures.expansion import _said
from ic.ledare.layout.routing.pictures.explain import between
from ic.ledare.layout.rows.native import NativeRows
from ic.ledare.pdk import pdk as pdks
from ic.ledare.schematic.schematic import Netlist, PortSpec

PDKS = ("gf180mcuD", "sky130A")

# outp's spine is drawn left of vss's, and their m3 columns are ordered so.
COLUMNS = """
         ║               ║
         ║@outp          ║@vss
         •━━ outp.sd↑    •━━ vss.sd↑
latch  [                            ]
vss    [──────── vss ───────────────]
"""

# outp's access is drawn left of vss's on one line; nothing orders them,
# as both are on their contacts, unless the lowering's proof asks.
ACCESSES = """
         • outp.sd↑     vss.sd↑ •
latch  [                          ]
vss    [──────── vss ─────────────]
"""

# outp's, vss's and z's accesses on one line, z's last; on "MA MB" z's
# contact is between the others, so only vss's access left of z's is
# contradicted.
THREE = """
         • outp.sd↑   • vss.sd↑   z.sd↑ •
latch  [                                  ]
vss    [──────── vss ─────────────────────]
"""


def placed(order: str, pdk: str = "gf180mcuD") -> tuple[Layout, NativeRows]:
    """The made-up row placed `order` ("MA MB" or "MB MA") over its tap."""
    loaded = pdks.load(pdk)
    core_class = loaded.device_class("core")
    l = core_class.min_length_nm
    netlist = Netlist()
    for name, d, g, s in (("MA", "outp", "a", "z"), ("MB", "vss", "b", "z")):
        netlist.add(
            name, core_class.nmos(w=1000, l=l, fingers=1), d=d, g=g, s=s, b="vss"
        )
    layout = Layout(
        netlist.build("made_up", [PortSpec(net) for net in ("a", "b", "outp", "vss")]),
        loaded,
    )
    native = layout.place_rows(
        row(order, name="latch", sd="up"), tap("vss", name="vss")
    )
    return layout, native


def x(native: NativeRows, net: str) -> str:
    """Where the row's one sd contact on `net` is, as messages say it."""
    (source,) = native.rows[0].sources(net, kind="sd")
    return contacts.um(contacts.contacts(native)[source].x)


def contradicted(native: NativeRows, pdk: str) -> str:
    """What the check says of COLUMNS where vss's contact is left of outp's."""
    return (
        "the picture puts outp.sd's spine (L3C10) left of vss.sd's spine (L3C26), "
        "ordering the m3 run at L1C10 left of the m3 run at L1C26, but on "
        f"{pdk} latch's vss sd contact 1 of 1, at x {x(native, 'vss')}, is left "
        f"of latch's outp sd contact 1 of 1, at x {x(native, 'outp')}"
    )


class ContradictionTest(unittest.TestCase):
    def test_a_claim_that_holds_on_one_placement_is_refused_on_the_other(
        self,
    ) -> None:
        for pdk in PDKS:
            with self.subTest(pdk):
                layout, native = placed("MA MB", pdk)
                drawn = draw(layout, expand(parse(COLUMNS), native, name="t"), native)
                self.assertEqual(drawn.completed, ())
                layout, native = placed("MB MA", pdk)
                expansion = expand(parse(COLUMNS), native, name="t")
                with self.assertRaises(PictureError) as caught:
                    draw(layout, expansion, native)
                self.assertEqual(str(caught.exception), contradicted(native, pdk))

    def test_explain_lists_the_contradicted_claims(self) -> None:
        _, native = placed("MB MA")
        text = expand(parse(COLUMNS), native, name="t").explain("gf180mcuD")
        self.assertIn(
            "\nClaims that the contacts contradict:\n"
            f"  {contradicted(native, 'gf180mcuD')}\n",
            text,
        )
        _, native = placed("MA MB")
        text = expand(parse(COLUMNS), native, name="t").explain("gf180mcuD")
        self.assertIn("\nClaims that the contacts contradict: none\n", text)


OUTP, VSS = "latch.outp.sd.access.via", "latch.vss.sd.access.via"


def lowerings(*errors: Exception) -> Callable[..., DrawnGraph]:
    """draw's lowering, faked: it raises each of ``errors`` in turn, and
    then draws nothing on the snapshot that it is given, which draw
    applies."""
    left = list(errors)

    def lower(snapshot: Snapshot, *_: object, **__: object) -> DrawnGraph:
        if left:
            raise left.pop(0)
        routed = Routed(snapshot, ())
        return DrawnGraph((), (), 0, native=snapshot.native_rows, routed=routed)

    return lower


def unproven(*layers: str) -> Unproven:
    """The proof's lacks between the accesses of ACCESSES: one for each two
    of ``layers``, outp's shape's and vss's."""
    pairs = list(zip(layers[::2], layers[1::2], strict=True))
    first, second = pairs[0]
    return Unproven(
        Unseparated(OUTP, first, "outp", VSS, second, "vss"),
        [Lack(OUTP, a, VSS, b) for a, b in pairs],
    )


class CompletionTest(unittest.TestCase):
    """The orders that the lowering's solve may take where the proof lacks
    separations, by the IR's rule (`order_options`): every relation of the
    two, by line first, each on the layer of the proof's two shapes; and
    draw, which lowers once."""

    def options(self, first: str, second: str) -> list[SpatialOrder]:
        layout, native = placed("MA MB")
        expansion = expand(parse(ACCESSES), native, name="t")
        return list(
            open_orders.order_options(
                layout.tech,
                graph_rows.joined_of(expansion.graph),
                Lack(OUTP, first, VSS, second),
            )
        )

    def test_every_relation_is_on_the_layer_of_the_two_shapes(self) -> None:
        orders = self.options("m2", "m2")
        self.assertEqual(
            [(o.direction, o.items) for o in orders],
            [
                ("bottom_to_top", (VSS, OUTP)),
                ("bottom_to_top", (OUTP, VSS)),
                ("left_to_right", (OUTP, VSS)),
                ("left_to_right", (VSS, OUTP)),
            ],
        )
        self.assertEqual({o.layers for o in orders}, {("m2",)})
        # A cut's order keeps apart the pads that enclose it, too.
        orders = self.options("via1", "via1")
        self.assertEqual({o.layers for o in orders}, {("via1", "m1", "m2")})
        # Shapes on two layers need every layer.
        self.assertEqual({o.layers for o in self.options("m2", "via1")}, {()})

    def test_a_lack_that_the_lowering_leaves_is_raised(self) -> None:
        # The lowering's proof lacks two apart that its solve couldn't
        # order: draw raises it, lowering once.
        layout, native = placed("MA MB")
        expansion = expand(parse(ACCESSES), native, name="t")
        lowered = mock.patch(
            "ic.ledare.layout.routing.pictures.expansion.lower",
            side_effect=lowerings(unproven("m2", "m2")),
        )
        with (
            lowered as lower,
            self.assertRaisesRegex(Unproven, "lack a proven separation"),
        ):
            draw(layout, expansion, native)
        self.assertEqual(lower.call_count, 1)

    def test_the_orders_that_the_lowering_took_are_the_layouts(self) -> None:
        # As explain prints an order, for the golden tests (Layout.completed).
        layout, native = placed("MA MB")
        expansion = expand(parse(ACCESSES), native, name="t")
        order = SpatialOrder(
            "left_to_right", ("column.a", "column.b"), own=True, layers=("m2",)
        )

        def lower(snapshot: Snapshot, *_: object, **__: object) -> DrawnGraph:
            routed = Routed(snapshot, ())
            return DrawnGraph(
                (), (), 0, native=snapshot.native_rows, orders=(order,), routed=routed
            )

        with mock.patch(
            "ic.ledare.layout.routing.pictures.expansion.lower", side_effect=lower
        ):
            completed = draw(layout, expansion, native).completed
        self.assertEqual(completed, (order,))
        self.assertEqual(layout.completed, (_said(order),))


class GraphTest(unittest.TestCase):
    """Claims of hand-built graphs over the made-up rows placed "MB MA":
    vss's contact left of outp's."""

    def setUp(self) -> None:
        _, self.native = placed("MB MA")
        row_ = self.native.rows[0]
        (self.outp,) = row_.sources("outp", kind="sd")
        (self.vss,) = row_.sources("vss", kind="sd")
        self.elements = {
            "o": ((0, 0), "outp's access"),
            "v": ((0, 20), "vss's access"),
            "r": ((0, 30), "the landing on vss's rail"),
            "run": ((0, 2), "the m2 run"),
            "column": ((1, 0), "the m3 run"),
            "row.latch": ((2, 0), "row latch"),
        }

    def graph(
        self,
        segments: tuple[core.Segment, ...] = (),
        orders: tuple[SpatialOrder, ...] = (),
    ) -> core.Graph:
        """outp's and vss's contacts, each with an access to an m2 via, and
        a via on the vss rail; with ``segments`` and ``orders`` besides."""
        return core.Graph(
            nodes=(
                core.Pin("po", self.outp),
                core.Pin("pv", self.vss),
                core.Pin("pr", "vss.rail"),
                core.Via("o", "m1", "m2"),
                core.Via("v", "m1", "m2"),
                core.Via("r", "m1", "m2", at="pr"),
                core.Junction("j", "m2"),
            ),
            segments=(
                core.Segment("eo", "m1", "po", "o", "up"),
                core.Segment("ev", "m1", "pv", "v", "up"),
                *segments,
            ),
            orders=orders,
        )

    def found(self, graph: core.Graph, native: NativeRows | None = None) -> str:
        found = contacts.contradictions(
            graph, native or self.native, self.elements, "gf180mcuD"
        )
        self.assertEqual(len(found), 1, found)
        return found[0]

    def contact(self, net: str) -> str:
        return f"latch's {net} sd contact 1 of 1, at x {x(self.native, net)}"

    def test_a_run_from_one_contact_right_to_another(self) -> None:
        run = core.Segment("run", "m2", "o", "v", "right")
        self.assertEqual(
            self.found(self.graph(segments=(run,))),
            "the picture puts outp's access (L1C1) left of vss's access (L1C21), "
            "along the m2 run at L1C3 running right, but on gf180mcuD "
            f"{self.contact('vss')}, is left of {self.contact('outp')}",
        )

    def test_a_claim_through_something_whose_x_is_free(self) -> None:
        order = SpatialOrder("left_to_right", ("o", "j", "v"))
        self.assertIn(
            "the picture puts outp's access (L1C1) left of vss's access (L1C21), "
            "ordering outp's access at L1C1, j and vss's access at L1C21 left to "
            "right, but on gf180mcuD",
            self.found(self.graph(orders=(order,))),
        )

    def test_two_contacts_at_one_x_are_in_no_order(self) -> None:
        pins = {**self.native.pins, self.vss: self.native.pins[self.outp]}
        native = replace(self.native, pins=pins)
        order = SpatialOrder("left_to_right", ("o", "v"))
        self.assertIn(
            f"latch's vss sd contact 1 of 1, at x {x(native, 'vss')}, is at the "
            f"same x as latch's outp sd contact 1 of 1, at x {x(native, 'outp')}",
            self.found(self.graph(orders=(order,)), native),
        )

    def test_a_landing_on_a_rail_is_on_the_rail(self) -> None:
        # The rail made to end left of outp's contact.
        outp = self.native.pins[self.outp].rect.cx
        rail = self.native.pins["vss.rail"]
        short = Rect(outp - 3000, rail.rect.y0, outp - 1000, rail.rect.y1)
        pins = {**self.native.pins, "vss.rail": Shape(rail.layer, short, rail.net)}
        native = replace(self.native, pins=pins)
        order = SpatialOrder("left_to_right", ("o", "r"))
        self.assertIn(
            f"but on gf180mcuD vss's rail, from x {contacts.um(outp - 3000)} to "
            f"{contacts.um(outp - 1000)}, is left of {self.contact('outp')}",
            self.found(self.graph(orders=(order,)), native),
        )

    def test_a_row_has_its_ends(self) -> None:
        order = SpatialOrder("left_to_right", ("o", "row.latch"))
        left = contacts.um(self.native.objects["row.latch"].x0)
        self.assertEqual(
            self.found(self.graph(orders=(order,))),
            "the picture puts outp's access (L1C1) left of row latch (L3C1), but "
            f"on gf180mcuD the left end of row latch, at x {left}, is left of "
            f"{self.contact('outp')}",
        )

    def test_a_column_on_two_contacts_apart(self) -> None:
        column = core.Segment("column", "m2", "v", "o", "up")
        self.assertEqual(
            self.found(self.graph(segments=(column,))),
            "the picture puts vss's access (L1C21) and outp's access (L1C1) in one "
            "column, along the m3 run at L2C1, but on gf180mcuD latch's vss sd "
            f"contact 1 of 1 is at x {x(self.native, 'vss')} and latch's outp sd "
            f"contact 1 of 1 at x {x(self.native, 'outp')}",
        )


class FreeTest(unittest.TestCase):
    """The columns that no contact fixes, of hand-built graphs over the
    made-up rows placed "MA MB": outp's contact left of vss's, each with an
    access to a via, a via on the vss rail, and junctions j and k."""

    def setUp(self) -> None:
        _, self.native = placed("MA MB")
        row_ = self.native.rows[0]
        (self.outp,) = row_.sources("outp", kind="sd")
        (self.vss,) = row_.sources("vss", kind="sd")
        self.elements = {
            "o": ((0, 0), "outp's access"),
            "v": ((0, 20), "vss's access"),
            "r": ((0, 30), "the landing on vss's rail"),
            "j": ((1, 5), "a junction"),
            "k": ((1, 10), "another junction"),
            "e": ((1, 0), "an arrow"),
        }

    def free(
        self,
        orders: tuple[SpatialOrder, ...] = (),
        correspondences: tuple[core.Correspondence, ...] = (),
    ) -> list[str]:
        graph = core.Graph(
            nodes=(
                core.Pin("po", self.outp),
                core.Pin("pv", self.vss),
                core.Pin("pr", "vss.rail"),
                core.Via("o", "m1", "m2", at="po"),
                core.Via("v", "m1", "m2", at="pv"),
                core.Via("r", "m1", "m2", at="pr"),
                core.Junction("j", "m2"),
                core.Junction("k", "m2"),
                core.Boundary("e", "m2", "left"),
            ),
            segments=(),
            orders=orders,
            correspondences=correspondences,
        )
        return [
            f"{contacts.at(cell)}  {text}"
            for cell, text in contacts.free(graph, self.native, self.elements)
        ]

    def contact(self, net: str) -> str:
        return f"latch's {net} sd contact 1 of 1 (x {x(self.native, net)})"

    def rail(self) -> str:
        rect = self.native.pins["vss.rail"].rect
        return (
            f"which vss's rail keeps from x {contacts.um(rect.x0)} to "
            f"{contacts.um(rect.x1)}"
        )

    def test_a_point_between_two_contacts(self) -> None:
        """j, ordered between outp's access and vss's, is free between their
        contacts; k and the landing on the rail are free with nothing either
        side, the landing within the rail; the arrow at the left edge is
        where the cell ends, which isn't listed."""
        order = SpatialOrder("left_to_right", ("o", "j", "v"))
        self.assertEqual(
            self.free((order,)),
            [
                "L1C31  r (L1C31), " + self.rail() + ": right of nothing; left of "
                "nothing",
                f"L2C6  j (L2C6): right of {self.contact('outp')}; left of "
                f"{self.contact('vss')}",
                "L2C11  k (L2C11): right of nothing; left of nothing",
            ],
        )

    def test_only_the_nearest_on_each_side(self) -> None:
        """outp's access, j, k and vss's access left to right: j's nearest on
        the right is k, not vss's access beyond it, and k's on the left j.
        Of two contacts that the orders keep on one side of the landing on
        the rail, with no order between them, only the nearer."""
        orders = (
            SpatialOrder("left_to_right", ("o", "j", "k", "v")),
            SpatialOrder("left_to_right", ("j", "v")),
            SpatialOrder("left_to_right", ("o", "k")),
            SpatialOrder("left_to_right", ("r", "o")),
        )
        found = self.free(orders)
        self.assertIn(
            f"L2C6  j (L2C6): right of {self.contact('outp')}; left of k (L2C11)",
            found,
        )
        self.assertIn(
            f"L2C11  k (L2C11): right of j (L2C6); left of {self.contact('vss')}",
            found,
        )
        self.assertIn(
            "L1C31  r (L1C31), " + self.rail() + ": right of nothing; left of "
            f"{self.contact('outp')}",
            found,
        )
        # Kept left of both contacts, with nothing between them, the landing
        # is bounded by the nearer, outp's.
        apart = (
            SpatialOrder("left_to_right", ("r", "o")),
            SpatialOrder("left_to_right", ("r", "v")),
        )
        self.assertIn(
            "L1C31  r (L1C31), " + self.rail() + ": right of nothing; left of "
            f"{self.contact('outp')}",
            self.free(apart),
        )

    def test_a_symmetrys_images_and_its_axis(self) -> None:
        """j and k mirrored about the contacts' midpoint: each is the other's
        image. One paired with itself is held on the axis, which isn't
        listed, and is named so beside another, unless the axis is free."""
        paired = core.Correspondence(
            "s", (("j", "k"),), (self.outp, self.vss), "mirror_x"
        )
        self.assertIn(
            "L2C6  j (L2C6), the image of k (L2C11): right of nothing; left of nothing",
            self.free(correspondences=(paired,)),
        )
        held = core.Correspondence("s", (("j", "j"),), (self.outp, self.vss))
        order = SpatialOrder("left_to_right", ("j", "k"))
        found = self.free((order,), (held,))
        self.assertFalse([f for f in found if f.startswith("L2C6 ")], found)
        self.assertIn(
            "L2C11  k (L2C11): right of j (L2C6) on the axis; left of nothing", found
        )
        free = replace(held, free=("x",))
        self.assertIn(
            "L2C6  j (L2C6): right of nothing; left of k (L2C11)",
            self.free((order,), (free,)),
        )


class ListingTest(unittest.TestCase):
    def latch(self, order: str) -> list[list[str]]:
        _, native = placed(order)
        text = expand(parse(COLUMNS), native, name="t").explain("gf180mcuD")
        listing = text.split("\nContacts on gf180mcuD, left to right: ")[1]
        rows = listing.split("\n  latch sd\n")[1].split("\n  latch gate\n")[0]
        return [line.split() for line in rows.splitlines()]

    def test_each_rows_contacts_are_listed_left_to_right_with_their_x(self) -> None:
        for order, nets in (
            ("MA MB", ["outp", "z", "vss"]),
            ("MB MA", ["vss", "z", "outp"]),
        ):
            with self.subTest(order):
                lines = self.latch(order)
                self.assertEqual([line[1] for line in lines], nets)
                xs = [float(line[0]) for line in lines]
                self.assertEqual(xs, sorted(xs))

    def test_each_contact_names_the_elements_that_take_it(self) -> None:
        self.assertEqual(
            [line[1:] for line in self.latch("MB MA")],
            [
                ["vss", "1", "of", "1", "L3C26", "•,", "L3C30", "vss.sd"],
                ["z", "1", "of", "1"],
                ["outp", "1", "of", "1", "L3C10", "•,", "L3C14", "outp.sd"],
            ],
        )

    def test_notes_give_the_contacts_x(self) -> None:
        _, native = placed("MB MA")
        notes = dict(expand(parse(COLUMNS), native, name="t").notes)
        self.assertEqual(
            notes[(2, 9)],
            "• spine of latch.outp.sd.collect, rising on m3 at contact 1 of 1 "
            f"(x {x(native, 'outp')})",
        )


class BetweenTest(unittest.TestCase):
    def test_contradicted_claims_are_listed_by_pdk(self) -> None:
        natives = {pdk: placed("MB MA", pdk)[1] for pdk in PDKS}
        explained: dict[str, Expansion | str] = {
            pdk: expand(parse(COLUMNS), native, name="t")
            for pdk, native in natives.items()
        }
        self.assertEqual(
            between(explained),
            f"Between PDKs ({', '.join(PDKS)}), apart from positions:\n"
            + "".join(f"  {contradicted(n, pdk)}\n" for pdk, n in natives.items()),
        )

    def test_only_what_a_relation_absorbs_is_marked(self) -> None:
        # Notes of the forms that the expansion writes.
        _, native = placed("MA MB")
        expansion = expand(parse(COLUMNS), native, name="t")
        spine = "• spine of pair.tail.sd.collect, rising on m3 at "
        collector = "tail.sd↓: collector pair.tail.sd.collect: pair's {} tail sd"
        stub = "m1 stub from r4's outd.sd contact {} of 3 (x 1.00) to the via"
        straps = "m1 straps from r1's clk.g contacts up to the facing ones: {}"
        via = "• r5.vss.sd.collect's via at contact {0} of {0} (x 2.00)"
        notes = {
            "gf180mcuD": (
                ((17, 29), spine + "the gap between contacts 1 and 2 of 2 (x 1 and 2)"),
                ((17, 10), collector.format(2) + " contacts on m2, below them"),
                ((20, 5), stub.format(1)),
                ((21, 5), straps.format(1)),
                ((22, 5), via.format(1)),
            ),
            "sky130A": (
                ((17, 29), spine + "contact 2 of 3 (x 1.42)"),
                ((17, 10), collector.format(3) + " contacts on m2, below them"),
                ((20, 5), stub.format(2)),
                ((21, 5), straps.format(2)),
                ((22, 5), via.format(3)),
            ),
        }
        explained: dict[str, Expansion | str] = {
            pdk: replace(expansion, notes=texts) for pdk, texts in notes.items()
        }
        explained["other"] = "line 6, column 41: an even bundle has no middle contact"
        self.assertEqual(
            between(explained),
            "Between PDKs (gf180mcuD, sky130A, other), apart from positions:\n"
            "  L18C11  tail.sd↓: collector pair.tail.sd.collect: pair's "
            "{gf180mcuD: 2 | sky130A: 3} tail sd contacts on m2, below them"
            "  (only counts differ)\n"
            "  L18C30  • spine of pair.tail.sd.collect, rising on m3 at "
            "{gf180mcuD: the gap between contacts 1 and 2 of 2 | sky130A: contact 2 "
            "of 3}\n"
            "  L21C6  m1 stub from r4's outd.sd contact "
            "{gf180mcuD: 1 | sky130A: 2} of 3 to the via\n"
            "  L22C6  m1 straps from r1's clk.g contacts up to the facing ones: "
            "{gf180mcuD: 1 | sky130A: 2}\n"
            "  L23C6  • r5.vss.sd.collect's via at contact "
            "{gf180mcuD: 1 of 1 | sky130A: 3 of 3}  (only counts differ)\n"
            "  other: line 6, column 41: an even bundle has no middle contact\n",
        )

    def test_a_picture_that_means_the_same_says_so(self) -> None:
        _, native = placed("MA MB")
        expansion = expand(parse(COLUMNS), native, name="t")
        # Two notes in one cell, which sort apart by their positions.
        notes = {
            "gf180mcuD": "• via at contact 1 of 2 (x {}) of {}",
            "sky130A": "• via at contact 1 of 2 (x {}) of {}",
        }
        explained: dict[str, Expansion | str] = {
            "gf180mcuD": replace(
                expansion,
                notes=(
                    ((4, 4), notes["gf180mcuD"].format("1.00", "a")),
                    ((4, 4), notes["gf180mcuD"].format("2.00", "b")),
                ),
            ),
            "sky130A": replace(
                expansion,
                notes=(
                    ((4, 4), notes["sky130A"].format("3.00", "a")),
                    ((4, 4), notes["sky130A"].format("0.50", "b")),
                ),
            ),
        }
        self.assertEqual(
            between(explained),
            "Between PDKs (gf180mcuD, sky130A): the same, apart from positions\n",
        )


# On the latch's rows (crossing_cases.py), whose PMOS row's vdd source and
# NMOS row's vss source are both on the axis: vss's column from its access
# below the NMOS row to the top edge, beside vdd's access above the PMOS
# row, on a line that the column passes.
SIDE_BY_SIDE = """
top       ↑
vdd     [─║────── vdd ───]
          ║ • vdd.sd↑
pmos    [ ║              ]
nmos    [ ║              ]
          • vss.sd↓
vss     [──────── vss ───]
"""

# vss's column from its access down to the bottom edge, on no line of vdd's
# access.
APART = """
vdd     [──────── vdd ───]
            • vdd.sd↑
pmos    [                ]
nmos    [                ]
          • vss.sd↓
vss     [─║────── vss ───]
          ↓
"""

# vdd's access on the axis, under vss's column, which OVER_IT draws.
UNDER = """
top
vdd     [──────── vdd ───]
          • vdd.sd↑
pmos    [                ]
nmos    [                ]
          • vss.sd↓
vss     [──────── vss ───]
"""

OVER_IT = """
top       ↑
          ║
          ║
          ║
          ║
          •
"""


class SideBySideTest(unittest.TestCase):
    """Two elements that the contacts put at one x, drawn in two columns on
    a line that both span: the lowering puts them at that x, where the
    picture drew them apart."""

    def setUp(self) -> None:
        pdk = pdks.load("gf180mcuD")
        case = CASES["latch"]
        self.layout = Layout(case.block(pdk), pdk)
        self.native = case.place(self.layout)

    def found(self, picture: Picture) -> tuple[str, ...]:
        return expand(picture, self.native, name="test").contradictions("gf180mcuD")

    def test_a_via_beside_a_column_at_its_x_is_refused(self) -> None:
        message = (
            "the picture draws the m3 run (L3C11) and vdd.sd's access (L3C13) "
            "side by side, but on gf180mcuD nmos's vss sd contact 1 of 1 and "
            "pmos's vdd sd contact 1 of 1 put both at x 0.00: draw them in one "
            "column, and the run that passes over the other in an overlay"
        )
        self.assertEqual(self.found(parse(SIDE_BY_SIDE)), (message,))
        expansion = expand(parse(SIDE_BY_SIDE), self.native, name="test")
        with self.assertRaisesRegex(PictureError, re.escape(message)):
            draw(self.layout, expansion, self.native)

    def test_drawn_in_one_column_under_an_overlay_it_isnt(self) -> None:
        self.assertEqual(self.found(overlay(parse(UNDER), parse(OVER_IT))), ())

    def test_on_lines_apart_it_isnt(self) -> None:
        self.assertEqual(self.found(parse(APART)), ())

    def test_at_another_x_it_isnt(self) -> None:
        # q's contact is left of vss's, but the picture draws its access
        # right of vss's column: drawn order between elements that nothing
        # orders isn't promised.
        beside_q = SIDE_BY_SIDE.replace("• vdd.sd↑", "• q.sd↑  ")
        self.assertEqual(self.found(parse(beside_q)), ())


if __name__ == "__main__":
    unittest.main()
