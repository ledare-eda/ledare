"""Tests single cuts stated at the routing's vias (`single_cuts`'s `at`):
the lowering makes no room for a second cut at the vias that a block
names, as it makes room at every other via of their nets, records the cuts
that they draw for the redundant cuts' check (`Layout.finish`,
`Cell.named_cuts`), and refuses a name that isn't a via of the statement's
nets or leaves a mirror image out; `finish` refuses a name that no
lowering found (routing.md, "Single cuts"). On `segment_cases.three_vias`:
a via that takes two cuts and two on pads that a second cut's pad fits
neither way, of one net. The options by which the bounds at a pin's
window, an access's envelope or a cell's edge read the pads of the choices
that meet there are held by the crate `via_rows`' tests."""

from __future__ import annotations

import unittest

from ic.ledare.layout.cell import NamedCut, SingleCutsStatement
from ic.ledare.layout.layout import Layout, LayoutError, single_cuts
from ic.ledare.layout.routing import segment_cases
from ic.ledare.layout.routing.graph import Graph
from ic.ledare.layout.routing.lowered import DrawnGraph, apply_lowering, lower
from ic.ledare.pdk import pdk as pdks

PDKS = ("gf180mcuD", "sky130A")
WHY = "the test's subject"


def _lowered(name: str, *at: str, mirrored: bool = False) -> tuple[Layout, DrawnGraph]:
    """`three_vias` on PDK `name`, its link's single cuts stated at the vias
    `at`, if any, lowered."""
    prepared, graph = segment_cases.three_vias(pdks.load(name), mirrored=mirrored)
    layout = prepared.layout
    if at:
        layout.state(single_cuts("link", at=at, why=WHY))
    drawn = apply_lowering(layout, graph, prepared.pins, prepared.objects)
    return layout, drawn


def _cuts(layout: Layout, drawn: DrawnGraph) -> dict[str, int]:
    """How many via1s each via drew."""
    via1 = layout.tech.cut_between("m1", "m2").name
    found: dict[str, int] = {}
    for owner, shape in drawn.shapes:
        if shape.layer == via1:
            found[owner] = found.get(owner, 0) + 1
    return found


def _by_via(named: NamedCut) -> tuple[str, str, int, int]:
    return named.via, named.cut.layer, named.cut.rect.x0, named.cut.rect.y0


class NamedViasTest(unittest.TestCase):
    def test_the_named_vias_keep_one_cut_and_the_others_take_two(self) -> None:
        """Unstated, the lowering makes room for a second cut at every via,
        and keeps the pads' one cut, which it says why it kept; stated at
        the pads, it doesn't try there, and the corner's via takes two all
        the same. `finish` records the statement and the cuts that the
        named vias drew in the cell, for the redundant cuts' check."""
        for name in PDKS:
            with self.subTest(name):
                unstated, drawn = _lowered(name)
                self.assertGreaterEqual(_cuts(unstated, drawn)["vj"], 2)
                self.assertEqual(sorted(unstated._cuts_kept), ["vp", "vq"])
                layout, drawn = _lowered(name, "vp", "vq")
                cuts = _cuts(layout, drawn)
                self.assertGreaterEqual(cuts["vj"], 2)
                self.assertEqual((cuts["vp"], cuts["vq"]), (1, 1))
                self.assertEqual(layout._cuts_kept, {})
                cell = layout.finish()
                self.assertEqual(
                    cell.single_cuts,
                    [SingleCutsStatement(("link",), WHY, ("vp", "vq"))],
                )
                via1 = layout.tech.cut_between("m1", "m2").name
                named = [
                    NamedCut(owner, shape)
                    for owner, shape in drawn.shapes
                    if owner in ("vp", "vq") and shape.layer == via1
                ]
                self.assertEqual(
                    sorted(cell.named_cuts, key=_by_via),
                    sorted(named, key=_by_via),
                )

    def test_a_named_via_that_would_take_two_keeps_one(self) -> None:
        # The corner's via, named, is drawn as the first solve drew it,
        # one cut, where unnamed it takes two.
        for name in PDKS:
            with self.subTest(name):
                layout, drawn = _lowered(name, "vj", "vp", "vq")
                self.assertEqual(_cuts(layout, drawn)["vj"], 1)

    def test_a_via_named_without_its_mirror_image_is_refused(self) -> None:
        """The pads' vias paired as mirror images take their cuts alike, so
        a statement that names one names the other, as the lowering takes
        them (`mirror_groups`)."""
        for name in PDKS:
            with self.subTest(name):
                with self.assertRaisesRegex(
                    LayoutError,
                    r"names vp but not its mirror image vq, at which the lowering "
                    r"would make room for a second cut: name it too",
                ):
                    _lowered(name, "vp", mirrored=True)
                layout, drawn = _lowered(name, "vp", "vq", mirrored=True)
                self.assertEqual(_cuts(layout, drawn)["vp"], 1)

    def test_a_name_of_no_via_of_the_nets_is_refused(self) -> None:
        for name in PDKS:
            for statement, message in (
                (
                    single_cuts("link", at="link.rise", why=WHY),
                    r"link.rise is a wire of the routing, not a via",
                ),
                (
                    single_cuts("link", at="p", why=WHY),
                    r"p is a pin of the routing, not a via",
                ),
                (
                    single_cuts("b0", at="vp", why=WHY),
                    r"vp is a via of link, not of the statement's nets",
                ),
            ):
                with self.subTest(name, statement=str(statement)):
                    prepared, graph = segment_cases.three_vias(pdks.load(name))
                    prepared.layout.state(statement)
                    with self.assertRaisesRegex(LayoutError, message):
                        apply_lowering(
                            prepared.layout, graph, prepared.pins, prepared.objects
                        )

    def test_a_name_that_no_lowering_found_is_refused(self) -> None:
        """A name that is no routing object of the layout, as a picture edit
        that renames a via leaves it, fails `finish`, which knows that no
        other lowering will find it; and one where no lowering drew, on a
        layout drawn directly, which has no routing objects to name."""
        for name in PDKS:
            with self.subTest(name):
                layout, _ = _lowered(name, "vp", "vq", "via.E.sink1+3")
                with self.assertRaisesRegex(
                    LayoutError,
                    r"via\.E\.sink1\+3 is no routing object of the layout",
                ):
                    layout.finish()
                prepared, _ = segment_cases.three_vias(pdks.load(name))
                prepared.layout.state(single_cuts("link", at="vp", why=WHY))
                with self.assertRaisesRegex(
                    LayoutError, r"names vias, but the layout lowers no routing"
                ):
                    prepared.layout.finish()

    def test_stated_after_a_lowering_is_refused(self) -> None:
        # The lowering that drew the vias has made room at them already.
        for name in PDKS:
            with self.subTest(name):
                layout, _ = _lowered(name)
                with self.assertRaisesRegex(
                    LayoutError,
                    r"state single cuts at vias before lowering the routing",
                ):
                    layout.state(single_cuts("link", at="vp", why=WHY))
                self.assertEqual(layout.single_cuts(), ())


class StaleSnapshotTest(unittest.TestCase):
    def test_a_lowering_applied_since_a_snapshot_makes_it_stale(self) -> None:
        """A lowering applied after a snapshot, even of an empty graph,
        makes the snapshot stale: the lowering's own result applies once,
        and a lowering on the earlier snapshot, which states there single
        cuts at vias that the layout refuses after that lowering, is
        refused."""
        prepared, _ = segment_cases.three_vias(pdks.load("gf180mcuD"))
        layout = prepared.layout
        empty = Graph(nodes=(), segments=())
        before = layout.snapshot()
        drawn = lower(layout.snapshot(), empty, {})
        layout.apply(drawn.routed)
        with self.assertRaisesRegex(LayoutError, "changed since the snapshot"):
            layout.apply(drawn.routed)
        late = single_cuts("link", at="vj", why=WHY)
        with self.assertRaisesRegex(LayoutError, "before lowering the routing"):
            layout.state(late)
        staged = lower(before.state(late), empty, {})
        with self.assertRaisesRegex(LayoutError, "changed since the snapshot"):
            layout.apply(staged.routed)


if __name__ == "__main__":
    unittest.main()
