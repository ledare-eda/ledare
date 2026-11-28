"""A native port's window on real metal, and contacts' cuts at native
accesses' heads and pins, lowered on native metal drawn by hand. The
native accesses' joins, notches and fills, and their collectors' bounds,
are the lowering's Rust cases' (routing/lowering/cases/native_access.rs,
proposals/layout_in_rust.md, step 17)."""

from __future__ import annotations

import unittest
from collections.abc import Sequence
from dataclasses import dataclass
from itertools import pairwise
from typing import Literal

from ledare.layout import cell_pb2
from ledare.layout.cell import CellError, Shape
from ledare.layout.devices import primitives
from ledare.layout.geometry import Rect
from ledare.layout.layout import (
    Layout,
    LayoutError,
    Stated,
    cut_choices,
    single_cuts,
    two_cuts,
)
from ledare.layout.native_ports import vertical_window
from ledare.layout.routing import graph as core
from ledare.layout.routing import segment_cases
from ledare.layout.routing.lowered import apply_lowering
from ledare.layout.routing.lowering.metric import UnspecifiedGeometry
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdks
from ledare.pdk import pdk_pb2


class NativeAccessTest(unittest.TestCase):
    def test_native_binding_uses_real_metal_and_rejects_empty_or_wrong_net(
        self,
    ) -> None:
        tech = segment_cases.prepare(pdks.load("gf180mcuD"), "bend").layout.tech
        native = Shape("m1", Rect(-300, 0, 300, 2000), "link")
        nominal = Shape("m1", Rect(-300, -1000, 300, 3000), "link")
        window, support = vertical_window("port", nominal, [native], tech)
        self.assertEqual(support, native.rect)
        self.assertTrue(support.contains(window.rect))
        self.assertEqual((window.rect.y0, window.rect.y1), (0, 2000))
        for shapes in ([], [native.replace(net="b0")], [native.replace(layer="m2")]):
            with self.assertRaisesRegex(CellError, "port: no covered"):
                vertical_window("port", nominal, shapes, tech)


class ContactCutsTest(unittest.TestCase):
    """A contact's via, an access's landing, is as many cuts as fit within
    the native metal that it lands on and the segment that it joins (the
    crates `cuts` and `cut_room`), and two where only one fits there, the
    lowering making room for the second (the crate `passes`): a gate's head
    of the tests' own, as tall as a track of m2 along it and m1's enclosure
    of a via1's ends either side, on sky130A over the li and mcons under it
    that the rows draw, its accesses up to the track."""

    def test_a_head_with_room_for_two_under_a_track_along_it_holds_two(
        self,
    ) -> None:
        for name in PDKS:
            with self.subTest(name):
                tech = Tech(pdks.load(name))
                drawn = _head(pdks.load(name), _room(tech, 2), [0])
                (cuts,) = drawn.cuts.values()
                self.assertEqual(len(cuts), 2)
                # The rows' mcons under the head stay as they were drawn.
                self.assertEqual(drawn.native_cuts, drawn.native_cuts_drawn)
                if tech.end_pad_layers(drawn.via1.name):
                    # Where the PDK asks for end pads at the cut, the room
                    # stands along the line that the access's landing
                    # stands on, y, whose ends a room across it would need
                    # (the crate `via_choices`): the landing's own
                    # pads hold the cuts past the head.
                    self.assertEqual(len({c.cx for c in cuts}), 1)
                    continue
                for cut in cuts:
                    self.assertEqual(cut.width, drawn.via1.size_nm)
                    self.assertEqual(cut.height, drawn.via1.size_nm)
                    # Within the head and the track, each enclosing it by its
                    # layer's enclosure of via1.
                    for layer, outer in (("m1", drawn.head), ("m2", drawn.track)):
                        self.assertTrue(
                            _enclosed(tech, layer, drawn.via1.name, cut, outer),
                            (layer, cut, outer),
                        )
                first, second = sorted(cuts, key=lambda r: r.x0)
                self.assertGreaterEqual(second.x0 - first.x1, drawn.via1.space_nm)

    def test_a_head_a_grid_step_short_of_two_holds_two_past_it(self) -> None:
        """A head a grid step short of two cuts holds one within it, which
        the lowering makes two about the access, along x, as its wires run
        along both axes, its escape and its track, so that the graph's
        order takes x where either way holds, the landing's own pads
        holding them past the head; where the PDK asks for end pads at the
        cut, along y, the line that the access's landing stands on, whose
        ends a room across it would need (the crate `via_choices`);
        on a net that keeps single cuts (`single_cuts`), the one."""
        for name in PDKS:
            for single in (False, True):
                with self.subTest(name, single=single):
                    tech = Tech(pdks.load(name))
                    drawn = _head(
                        pdks.load(name),
                        _room(tech, 2) - tech.grid,
                        [0],
                        single=single,
                    )
                    (cuts,) = drawn.cuts.values()
                    self.assertEqual(len(cuts), 1 if single else 2)
                    box = Rect.bounding(cuts)
                    self.assertEqual(box.cx, 0)
                    ends = tech.end_pad_layers(drawn.via1.name)
                    self.assertEqual(
                        box.width if ends else box.height, drawn.via1.size_nm
                    )

    def test_two_gates_accesses_on_one_head_share_it_by_no_order(self) -> None:
        """Two accesses on one head under one track fill it each to its side
        of the line halfway between them, less half the space, whichever
        the graph names first; and another via1 drawn on the head before
        the lowering keeps the space from their cuts."""
        for name in PDKS:
            with self.subTest(name):
                pdk = pdks.load(name)
                tech = Tech(pdk)
                via1 = tech.cut_between("m1", "m2")
                pitch = via1.size_nm + via1.space_nm
                at = 2 * pitch
                drawn = _head(pdk, 14 * pitch, [-at, at], other=at + 3 * pitch)
                left, right = drawn.cuts["landing0"], drawn.cuts["landing1"]
                self.assertGreaterEqual(min(len(left), len(right)), 2)
                self.assertLessEqual(
                    max(c.x1 for c in left), -tech.snap_up(via1.space_nm // 2)
                )
                self.assertGreaterEqual(
                    min(c.x0 for c in right), tech.snap_up(via1.space_nm // 2)
                )
                assert drawn.other is not None
                other = drawn.other
                for cut in [*left, *right]:
                    # Apart from the other via1 by the cuts' space, along x
                    # or along y, as the lowering keeps cuts apart.
                    apart = max(
                        other.x0 - cut.x1,
                        cut.x0 - other.x1,
                        other.y0 - cut.y1,
                        cut.y0 - other.y1,
                    )
                    self.assertGreaterEqual(apart, via1.space_nm, (cut, other))
                reversed_ = _head(
                    pdk, 14 * pitch, [-at, at], other=at + 3 * pitch, reverse=True
                )
                self.assertEqual(reversed_.cuts, drawn.cuts)


class CutChoicesTest(unittest.TestCase):
    """The lowering makes room for a second cut at every via that would
    make a connection by one, its solve choosing the cuts
    (the crate `passes`; decisions/routing.md, "The
    lowering makes room for a second cut at every via ..."): two along
    whichever axis holds, mirror images alike, one cut where neither way
    does; or in the mode or with the value that the layout states."""

    def test_a_vias_cuts_stand_along_the_pin_that_it_stands_on(self) -> None:
        # A pin as wide as one cut's pad across and three two cuts' pads
        # long: the cuts stand along it, upright or level, the one way
        # whose pads its window holds; in the heuristic mode, which takes
        # two cuts along the line's axis or one where the PDK asks for end
        # pads at the cut, the pin's longer side
        # (the crate `via_choices`), so too; else along the wires'
        # axis or one, along the m2 wire, which runs along x, so that the
        # upright pin's via keeps one cut.
        for name in PDKS:
            tech = Tech(pdks.load(name))
            ends = tech.end_pad_layers(tech.cut_between("m1", "m2").name)
            for shape in ("upright", "level"):
                for mode in ("auto", "heuristic"):
                    with self.subTest(name, shape=shape, mode=mode):
                        layout, cuts = _at_pin(
                            pdks.load(name), shape, (cut_choices(mode),)
                        )
                        if mode == "heuristic" and shape == "upright" and not ends:
                            self.assertEqual(len(cuts), 1)
                            self.assertIn("v", layout._cuts_kept)
                            continue
                        self.assertGreaterEqual(len(cuts), 2)
                        if shape == "upright":
                            self.assertEqual(len({c.cx for c in cuts}), 1)
                        else:
                            self.assertEqual(len({c.cy for c in cuts}), 1)
                        self.assertEqual(layout._cuts_kept, {})
                        # Its cuts chosen, where its one cut's shapes held
                        # one: those that hold two fill them after the solve.
                        axis = "y" if shape == "upright" else "x"
                        self.assertEqual(_ways(layout).get("v", axis), axis)

    def test_a_stated_axis_is_drawn_or_refused(self) -> None:
        # Stated along the pin, the cuts stand so; stated across it, whose
        # window their pads don't fit, the lowering fails, saying so.
        for name in PDKS:
            with self.subTest(name):
                pdk = pdks.load(name)
                _, cuts = _at_pin(pdk, "upright", (two_cuts("v", along="y"),))
                self.assertGreaterEqual(len(cuts), 2)
                self.assertEqual(len({c.cx for c in cuts}), 1)
                with self.assertRaisesRegex(
                    UnspecifiedGeometry, "pin window holds no pad of x"
                ):
                    _at_pin(pdk, "upright", (two_cuts("v", along="x"),))

    def test_a_statement_of_a_via_that_chooses_nothing_is_refused(self) -> None:
        # A name of the routing's that is no via whose cuts the solve
        # chooses: a wire, a pin, a via kept single.
        for name in PDKS:
            pdk = pdks.load(name)
            for named, word in (
                ("v-far", "wire"),
                ("far", "pin"),
            ):
                with self.subTest(name, named=named):
                    with self.assertRaisesRegex(LayoutError, f"{named} is a {word}"):
                        _at_pin(pdk, "upright", (two_cuts(named, along="y"),))
            with (
                self.subTest(name, named="v"),
                self.assertRaisesRegex(LayoutError, "already named"),
            ):
                _at_pin(
                    pdk,
                    "upright",
                    (
                        two_cuts("v", along="y"),
                        single_cuts("link", at="v", why="a test"),
                    ),
                )

    def test_the_stated_ways_draw_what_the_solve_chose(self) -> None:
        # Pinned equals derived: each via's way as the solve chose it,
        # stated, draws the same shapes.
        for name in PDKS:
            for shape in ("upright", "level", "square"):
                with self.subTest(name, shape=shape):
                    pdk = pdks.load(name)
                    derived, _ = _at_pin(pdk, shape)
                    chosen = _ways(derived)
                    pinned_by = tuple(
                        two_cuts(via, along=way)
                        for via, way in chosen.items()
                        if way != "one"
                    )
                    pinned, _ = _at_pin(pdk, shape, pinned_by)
                    self.assertEqual(
                        sorted(pinned.cell.shapes, key=_shape_key),
                        sorted(derived.cell.shapes, key=_shape_key),
                    )

    def test_a_via_that_fits_neither_way_keeps_one_cut(self) -> None:
        # On a pin as wide as one cut's pad either way, a second cut's pad
        # fits neither way: the via keeps one cut, which the check
        # reports, with why.
        for name in PDKS:
            with self.subTest(name):
                layout, cuts = _at_pin(pdks.load(name), "square")
                self.assertEqual(len(cuts), 1)
                self.assertEqual(
                    layout._cuts_kept,
                    {"v": "the solve finds no room for a second cut"},
                )
                self.assertEqual(_ways(layout), {"v": "one"})

    def test_mirror_images_take_mirrored_cuts(self) -> None:
        # Two accesses on one head, at each other's images about the
        # native pins' middle: paired by the correspondence, or not, where
        # it pairs only the track's ends, their cuts are mirror images.
        for name in PDKS:
            pdk = pdks.load(name)
            tech = Tech(pdk)
            via1 = tech.cut_between("m1", "m2")
            pitch = via1.size_nm + via1.space_nm
            at = 2 * pitch
            for pairs in (
                (("west", "east"), ("landing0", "landing1")),
                (("west", "east"),),
            ):
                with self.subTest(name, pairs=pairs):
                    drawn = _head(pdk, 14 * pitch, [-at, at], mirrored=pairs)
                    left, right = drawn.cuts["landing0"], drawn.cuts["landing1"]
                    self.assertGreaterEqual(len(left), 2)
                    self.assertEqual(
                        sorted((-c.x1, c.y0, -c.x0, c.y1) for c in left),
                        sorted((c.x0, c.y0, c.x1, c.y1) for c in right),
                    )


def _shape_key(shape: Shape) -> tuple[str, int, int, int, int, str]:
    r = shape.rect
    return (shape.layer, r.x0, r.y0, r.x1, r.y1, shape.net)


def _ways(layout: Layout) -> dict[str, str]:
    """The way of each via's cuts that ``layout``'s lowerings took, by
    via, as they reported them (`Layout.lowered_choices`)."""
    found: dict[str, str] = {}
    for choices in layout.lowered_choices:
        found.update(choices.ways())
    return found


def _at_pin(
    pdk: pdks.Pdk,
    shape: Literal["upright", "level", "square"],
    stated: Sequence[Stated] = (),
) -> tuple[Layout, list[Rect]]:
    """A via from m1 up to m2 at a pin of m1, upright or level, as wide as
    one via1's pad across and three two via1s' pads long, or square, as
    wide as one via1's pad either way, at the origin,
    which a wire on m2 joins to a pin far to its right: the layout, and
    the via's cuts, from the left and the bottom, as many as fit along the
    pin where it stands two or more."""
    fixture = segment_cases.prepare(pdk, "bend")
    tech = fixture.layout.tech
    grid = tech.grid
    via1 = tech.cut_between("m1", "m2")
    m1 = tech.enclosure("m1", via1.name)
    m2 = tech.enclosure("m2", via1.name)
    # A pad's enclosure of its cut, as the pin's window holds it, the PDK's
    # figure for a matched device's cuts at least.
    enclosure = max(
        m1.sides, m1.ends, tech.snap_up(tech.matched_enclosure("m1", via1.name))
    )
    across = -(-(via1.size_nm + 2 * enclosure) // (2 * grid)) * 2 * grid
    along = 3 * (2 * via1.size_nm + via1.space_nm + 2 * enclosure)
    along = -(-along // (2 * grid)) * 2 * grid
    w, h = {
        "upright": (across, along),
        "level": (along, across),
        "square": (across, across),
    }[shape]
    wide = -(-max(tech.width("m2"), via1.size_nm + 2 * m2.sides) // (2 * grid)) * (
        2 * grid
    )
    far = 4 * along
    pins = {
        "pin": Shape("m1", Rect.centered(0, 0, w, h), "link"),
        "far": Shape("m2", Rect.centered(far, 0, wide, wide), "link"),
    }
    layout = Layout(fixture.block, pdk)
    layout.cell.add("m1", pins["pin"].rect, "link", cell_pb2.Shape.BLOCK)
    if stated:
        layout.state(*stated)
    graph = core.Graph(
        (
            core.Pin("pin", "pin"),
            core.Via("v", "m1", "m2", at="pin"),
            core.Pin("far", "far"),
        ),
        (core.Segment("v-far", "m2", "v", "far", "right", width=wide),),
    )
    drawn = apply_lowering(layout, graph, pins)
    cuts = sorted(
        (s.rect for n, s in drawn.shapes if s.layer == via1.name and n.startswith("v")),
        key=lambda r: (r.x0, r.y0),
    )
    return layout, cuts


PDKS = ("gf180mcuD", "sky130A")


def _enclosed(tech: Tech, layer: str, cut: str, rect: Rect, outer: Rect) -> bool:
    """Whether ``outer`` of ``layer`` encloses ``rect``, a cut of ``cut``, by
    the layer's enclosure of it: its sides along one axis and its ends along
    the other, either way round."""
    enclosure = tech.enclosure(layer, cut)
    sides, ends = enclosure.sides, enclosure.ends
    return any(
        outer.contains(rect.grown(x, y)) for x, y in ((sides, ends), (ends, sides))
    )


def _room(tech: Tech, count: int) -> int:
    """How long a head holds `count` via1s in a row, their spaces and m1's
    enclosure of their sides at its ends."""
    via1 = tech.cut_between("m1", "m2")
    sides = tech.enclosure("m1", via1.name).sides
    return count * via1.size_nm + (count - 1) * via1.space_nm + 2 * sides


@dataclass(frozen=True)
class _Drawn:
    """A head's lowering: the via1, the head, the track
    as drawn, the landings' via1s by landing, the other via1 drawn before
    the lowering, and the cuts under the head as drawn and after it."""

    via1: pdk_pb2.Cut
    head: Rect
    track: Rect
    cuts: dict[str, list[Rect]]
    other: Rect | None
    native_cuts_drawn: list[Rect]
    native_cuts: list[Rect]


def _head(
    pdk: pdks.Pdk,
    length: int,
    xs: Sequence[int],
    *,
    other: int | None = None,
    reverse: bool = False,
    single: bool = False,
    mirrored: Sequence[tuple[str, str]] | None = None,
) -> _Drawn:
    """A gate's head of m1 `length` long, centred on x = 0, and as tall as
    a track of m2 along it that encloses a via1 across and m1's enclosure of
    a via1's ends either side, on sky130A over li and a row of mcons, as the
    rows draw a head; an access up from it at each of `xs` to a landing on
    the track, which runs through the landings to either side, beyond the
    head; with another via1 of the net on the head at `other`, drawn before
    the lowering; the graph's nodes, segments and accesses in reverse
    order if `reverse`; its net keeping single cuts if `single`; and with
    `mirrored`, a correspondence that mirrors x about the first and last
    native pins' middle, pairing those nodes."""
    fixture = segment_cases.prepare(pdk, "bend")
    tech = fixture.layout.tech
    grid = tech.grid
    via1 = tech.cut_between("m1", "m2")
    m1 = tech.enclosure("m1", via1.name)
    m2 = tech.enclosure("m2", via1.name)
    half = -(-tech.width("m1") // (2 * grid)) * grid
    wide = -(-max(tech.width("m2"), via1.size_nm + 2 * m2.sides) // (2 * grid)) * (
        2 * grid
    )
    height = -(-(wide + 2 * m1.ends) // (2 * grid)) * (2 * grid)
    x0 = -(length // (2 * grid)) * grid
    head = Rect(x0, 0, x0 + length, height)
    y = height // 2
    layout = Layout(fixture.block, pdk)
    if single:
        layout.state(single_cuts("link", why="the test's subject is the cuts' room"))
    native_cuts: list[Rect] = []
    if tech.conductors[0] == "li":
        mcon = tech.cut_between("li", "m1")
        inset = tech.enclosure("m1", mcon.name).ends
        layout.cell.add("li", head, "link", cell_pb2.Shape.BLOCK)
        for c in primitives.cuts(tech, mcon.name, head.grown(-inset), "link"):
            layout.cell.add(c.layer, c.rect, c.net, cell_pb2.Shape.BLOCK)
            native_cuts.append(c.rect)
    layout.cell.add("m1", head, "link", cell_pb2.Shape.BLOCK)
    placed = None
    if other is not None:
        placed = Rect.centered(other, y, via1.size_nm, via1.size_nm)
        layout.cell.add(via1.name, placed, "link", cell_pb2.Shape.BLOCK)
    far = max(abs(x) for x in xs) + length
    pins = {
        "west": Shape("m2", Rect.centered(-far, y, wide, wide), "link"),
        "east": Shape("m2", Rect.centered(far, y, wide, wide), "link"),
    }
    nodes: list[core.Node] = [core.Pin("west", "west"), core.Pin("east", "east")]
    segments: list[core.Segment] = []
    accesses: list[core.NativeAccess] = []
    for i, x in enumerate(xs):
        pins[f"native{i}"] = Shape("m1", Rect(x - half, 0, x + half, height), "link")
        nodes += [
            core.Pin(f"native{i}", f"native{i}", native_area=True),
            core.Via(f"landing{i}", "m1", "m2"),
        ]
        segments.append(
            core.Segment(f"escape{i}", "m1", f"native{i}", f"landing{i}", "up")
        )
        accesses.append(
            core.NativeAccess(f"access{i}", f"native{i}", f"landing{i}", "up")
        )
    ends = ["west", *(f"landing{i}" for i in range(len(xs))), "east"]
    for a, b in pairwise(ends):
        segments.append(core.Segment(f"{a}-{b}", "m2", b, a, "left", width=wide))
    if reverse:
        nodes, segments, accesses = nodes[::-1], segments[::-1], accesses[::-1]
    correspondences: tuple[core.Correspondence, ...] = ()
    if mirrored is not None:
        correspondences = (
            core.Correspondence(
                "mirror",
                tuple(mirrored),
                ("native0", f"native{len(xs) - 1}"),
                "mirror_x",
            ),
        )
    graph = core.Graph(
        tuple(nodes),
        tuple(segments),
        accesses=tuple(accesses),
        correspondences=correspondences,
    )
    drawn = apply_lowering(layout, graph, pins)
    track = Rect.bounding(
        s.rect
        for n, s in drawn.shapes
        if s.layer == "m2" and not n.startswith("landing")
    )
    cuts: dict[str, list[Rect]] = {}
    for n, s in sorted(drawn.shapes, key=lambda item: (item[0], item[1].rect.x0)):
        if s.layer == via1.name and n.startswith("landing"):
            cuts.setdefault(n, []).append(s.rect)
    return _Drawn(
        via1,
        head,
        track,
        cuts,
        placed,
        native_cuts,
        [s.rect for s in layout._drawn_shapes() if s.layer in ("mcon",)],
    )


if __name__ == "__main__":
    unittest.main()
