"""Tests single cuts stated at the routing's vias (`single_cuts`'s `at`):
the lowering makes no room for a second cut at the vias that a block
names, as it makes room at every other via of their nets, records the cuts
that they draw for the redundant cuts' check (`Layout.finish`,
`Cell.named_cuts`), and refuses a name that isn't a via of the statement's
nets or leaves a mirror image out; `finish` refuses a name that no
lowering found (routing.md, "Single cuts"). On `segment_cases.three_vias`:
a via that takes two cuts and two on pads that a second cut's pad fits
neither way, of one net. And the options by which the bounds at a pin's
window, an access's envelope or a cell's edge read the pads of the choices
that meet there, which a statement of single cuts at a group's vias splits
into a choice of one via each (`site_picks`)."""

from __future__ import annotations

import re
import unittest
from dataclasses import replace

from ic.ledare.layout.cell import NamedCut, SingleCutsStatement
from ic.ledare.layout.layout import Layout, LayoutError, single_cuts
from ic.ledare.layout.routing import segment_cases
from ic.ledare.layout.routing.graph import Graph
from ic.ledare.layout.routing.lowering import DrawnGraph, apply_lowering, lower
from ic.ledare.layout.routing.lowering.results import CutChoice
from ic.ledare.layout.routing.lowering.via_choices import every_way, one_cut
from ic.ledare.layout.routing.lowering.via_rows import (
    free_groups,
    free_picks,
    site_picks,
)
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


def _group(name: str, *vias: str) -> CutChoice:
    """An open group of ``vias``, of one cut layer, as the decide pass
    takes it (`every_way`): x, y and one cut."""
    return every_way(
        CutChoice(
            name,
            tuple((v, frozenset({"via1"})) for v in vias),
            tuple((("via1", way),) for way in ("x", "y", None)),
        )
    )


class SitePicksTest(unittest.TestCase):
    """The picks by which a bound that couples the choices that meet at a
    site reads their pads: each combination of their options, every way of
    each, or of the ways that each keeps; refused past ``_JOINT``, where
    the model would grow as 3 to the power of the choices."""

    def test_one_choice_is_read_by_each_of_its_options(self) -> None:
        group = _group("va", "va", "vb")
        self.assertEqual(site_picks([group], "site"), [{"va": k} for k in range(3)])

    def test_several_are_read_by_each_combination_of_their_options(self) -> None:
        # A group stated at one cut at both vias is a choice of one cut at
        # each (`one_cut`), which the decide pass takes every way of: every
        # combination, or the one that the statements keep.
        va, vb = (every_way(one_cut(v, {"via1"})) for v in ("va", "vb"))
        picks = site_picks([va, vb], "site")
        self.assertEqual(len(picks), 9)
        self.assertIn({"va": 1, "vb": 2}, picks)
        self.assertEqual(site_picks([va, vb], "site", kept=True), [{"va": 2, "vb": 2}])

    def test_more_than_the_joint_limit_is_refused(self) -> None:
        # Five open choices, 243 combinations, refused naming each choice's
        # vias and the ways read, and the remedy: where the bound reads the
        # ways kept, statements of rooms; where it reads every way, fewer
        # vias. Twelve stated at one cut keep one.
        open_ = [_group(f"v{i}", f"v{i}", f"w{i}") for i in range(5)]
        each = "; ".join(f"v{i}, w{i} (x, y, one cut)" for i in range(5))
        for kept, remedy in (
            (
                True,
                "state the rooms of some of their vias (two_cuts, single_cuts), "
                "which keep one way each",
            ),
            (
                False,
                "the bound reads every way of each, whatever is stated, so draw "
                "fewer vias' pads here, of fewer choices",
            ),
        ):
            with self.subTest(kept=kept):
                message = (
                    "site: the pads of 5 choices' vias meet here, whose bound "
                    f"couples 243 combinations of their ways, more than 81: {each}; "
                    f"{remedy}"
                )
                with self.assertRaisesRegex(LayoutError, f"^{re.escape(message)}$"):
                    site_picks(open_, "site", kept=kept)
        stated = [every_way(one_cut(f"v{i}", {"via1"})) for i in range(12)]
        self.assertEqual(len(site_picks(stated, "site", kept=True)), 1)


class FreePicksTest(unittest.TestCase):
    """The picks by which what the lowering reads before the solve reads the
    pads of the choices at a site: by the groups that their vias form
    without statements, each group's choices at one way alike, so that a
    group that a statement splits reads as it does open; each group alone
    where the bound is a max or a min of the pads (`free_groups`), each
    combination of the groups' ways where it couples them (`free_picks`),
    refused past ``_JOINT``, counting groups."""

    def test_a_group_split_by_its_statement_reads_as_the_group(self) -> None:
        # va and vb, one group open; stated at one cut, a choice each, of
        # that group still: both read alike at each way, as the group's own
        # options read them, never one at x beside the other at one cut.
        group = _group("va", "va", "vb")
        split = [
            replace(every_way(one_cut(v, {"via1"})), free="va") for v in ("va", "vb")
        ]
        self.assertEqual(free_picks([group], "site"), [{"va": k} for k in range(3)])
        self.assertEqual(
            free_picks(split, "site"), [{"va": k, "vb": k} for k in range(3)]
        )

    def test_separate_groups_read_every_combination_of_their_ways(self) -> None:
        picks = free_picks([_group("va", "va"), _group("vc", "vc")], "site")
        self.assertEqual(len(picks), 9)
        self.assertIn({"va": 0, "vc": 2}, picks)

    def test_a_group_whose_choices_share_no_way_reads_their_own(self) -> None:
        # As the draw pass's may, each at the way that it took.
        x, one = (
            replace(every_way(one_cut(v, {"via1"})), free="va", options=(o,))
            for v, o in (
                ("va", (("via1", "x"),)),
                ("vb", (("via1", None),)),
            )
        )
        self.assertEqual(free_picks([x, one], "site"), [{"va": 0, "vb": 0}])

    def test_a_max_or_a_min_reads_each_group_alone(self) -> None:
        # Six groups, 729 combinations of their ways: each group's three
        # ways by itself, which an edge or a window holds the least of.
        found = free_groups([_group(f"v{i}", f"v{i}") for i in range(6)], "site")
        self.assertEqual(
            [picks for _, picks in found],
            [[{f"v{i}": k} for k in range(3)] for i in range(6)],
        )

    def test_more_than_the_joint_limit_is_refused_by_group(self) -> None:
        # Four open groups and one that a statement splits into three
        # choices, 243 combinations of five groups' ways, where a bound
        # couples them: refused counting the groups, not the split's
        # choices, each named by its vias, with a remedy that statements,
        # which the reading ignores, have no part in.
        split = [
            replace(every_way(one_cut(v, {"via1"})), free="v4")
            for v in ("v4", "w4", "x4")
        ]
        choices = [*(_group(f"v{i}", f"v{i}", f"w{i}") for i in range(4)), *split]
        each = "; ".join(
            [
                *(f"v{i}, w{i} (x, y, one cut)" for i in range(4)),
                "v4, w4, x4 (x, y, one cut)",
            ]
        )
        message = (
            "site: the pads of 5 groups' vias meet here, whose bound before the "
            f"solve couples 243 combinations of their ways, more than 81: {each}; "
            "the bound reads every way of each group, whatever is stated, so "
            "draw fewer vias' pads here, of fewer groups"
        )
        with self.assertRaisesRegex(LayoutError, f"^{re.escape(message)}$"):
            free_picks(choices, "site")


if __name__ == "__main__":
    unittest.main()
