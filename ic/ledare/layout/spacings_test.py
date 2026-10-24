"""Column spacing, routing images, persistence and independent metal checks."""

from __future__ import annotations

import dataclasses
import unittest
from collections import Counter
from itertools import product
from typing import Literal, cast

from ic.ledare.layout import techniques
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import (
    DrawnComposition,
    Layout,
    LayoutError,
    Spacing,
    access,
    beside,
    route,
    row,
    stack,
    tap,
)
from ic.ledare.layout.rows import drawing, generating, testing
from ic.ledare.layout.rows import plan as plan_lib
from ic.ledare.layout.rows.dimensions import dimensions
from ic.ledare.layout.rows.mirroring import spacing_pairs
from ic.ledare.layout.rows.plan import Plan, PlanError, Seg, Stack
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.intents import Symmetric
from ic.ledare.schematic.schematic import Block, Netlist, ground, inout


def _example(
    pdk: Pdk, *, mirrored: bool = False, internal: bool = False
) -> tuple[Block, Stack]:
    netlist = Netlist()
    nmos = pdk.device_class("core").nmos(w=4000, l=1000, fingers=2)
    gates = ("inp", "inn") if mirrored else ("a", "b")
    for k, gate in enumerate(gates, 1):
        netlist.add(f"M{k}", nmos, d=f"out{k}", g=gate, s="vss", b="vss")
    if mirrored:
        netlist.add_intents(Symmetric(("M1", "M2")))
    nets = [*gates, "out1", "out2"]
    block = netlist.build(
        "spacing_example",
        [ground("vss"), *[inout(n) for n in nets if not (internal and n == "a")]],
    )
    rows = ("M1 | M2",) if mirrored else ("M1 | M1", "M2 | M2")
    return block, stack("core", rows=(tap("vss"), *rows, tap("vss")))


def _exported_example(
    pdk: Pdk, align: Literal["bottom", "top"], *, pitches: int = 4
) -> tuple[Layout, DrawnComposition]:
    """A short constrained stack exports its columns past its local frame."""
    netlist = Netlist()
    nmos = pdk.device_class("core").nmos(w=4000, l=1000, fingers=2)
    for k, gate in enumerate(("a", "b"), 1):
        netlist.add(f"M{k}", nmos, d=f"out{k}", g=gate, s="vss", b="vss")
    big = pdk.device_class("core").nmos(w=24000, l=1000, fingers=12)
    netlist.add("M3", big, d="out3", g="c", s="vss", b="vss")
    block = netlist.build(
        "spacing_exports",
        [ground("vss"), *[inout(n) for n in ("a", "b", "out1", "out2", "c", "out3")]],
    )
    short = stack("short", rows=(tap("vss"), "M1 | M1", "M2 | M2", tap("vss"))).spacing(
        "a", "b", pitches=pitches
    )
    tall = stack("tall", rows=(tap("vss"), *("M3 | M3" for _ in range(6)), tap("vss")))
    layout = Layout(block, pdk)
    drawn = layout.rows(beside("pair", tall, short, align=align))
    # Join the shared ground on the parent's layer without changing the
    # envelope or exported root pins.
    y = drawn.bbox.y0 + layout.tech.snap_up(max(layout.tech.width("m4"), 1000))
    xs = [p.rect.cx for p in drawn.pins if p.net == "vss"]
    for x in xs:
        layout.via("vss", x, y, "m3", "m4", landed=("m3", "m4"))
    layout.wire("vss", "m4", (min(xs), y), (max(xs), y))
    return layout, drawn


class SpacingsTest(unittest.TestCase):
    def test_editor_storage_and_describe_preserve_rows_and_plan_ids(self) -> None:
        pdk = testing.tech("sky130A").pdk
        block, core = _example(pdk)
        plan = Plan(placement=core)
        edited = core.spacing("b", "a", pitches=3)
        self.assertIs(edited.rows[1], core.rows[1])
        self.assertIs(edited.spacing("a", "b", pitches=3), edited)
        changed = plan.with_placement(edited)
        self.assertEqual(
            changed.id_of(edited.cell_rows()[1]), plan.id_of(core.cell_rows()[1])
        )
        completed = Layout(block, pdk).plan(changed)
        self.assertEqual(plan_lib.from_proto(plan_lib.to_proto(completed)), completed)
        self.assertEqual(eval(edited.describe(), vars(plan_lib)), edited)
        self.assertFalse(core.spacings)
        # Editing completed routing retains its authored orders. A weaker
        # additional bound composes by maximum and leaves the actual cell alone.
        weaker = completed.with_placement(
            completed.placement.spacing("a", "b", pitches=2)
        )
        original = Layout(block, pdk)
        original.rows(completed)
        drawing_again = Layout(block, pdk)
        drawn = drawing_again.rows(weaker)
        self.assertEqual(
            Counter(original.finish().shapes), Counter(drawing_again.finish().shapes)
        )
        self.assertEqual(drawn.plan.placement.columns, completed.placement.columns)
        self.assertEqual(drawn.plan.placement.channels, completed.placement.channels)
        self.assertIn('Spacing("a", "b", pitches=3)', drawn.description)

    def test_bad_declarations_fail_with_the_statement(self) -> None:
        for pitches in (0, -1, True, 1.5, 2**32):
            with self.subTest(pitches=pitches):
                with self.assertRaisesRegex(PlanError, "Spacing.*positive uint32"):
                    Spacing("a", "b", pitches=cast(int, pitches))
        for a, b in (((), "b"), ("a", ()), ("", "b"), ("a", "a"), (("a", "b"), "b")):
            with self.subTest(a=a, b=b):
                with self.assertRaises(PlanError):
                    Spacing(a, b, pitches=2)
        tech = testing.tech("sky130A")
        for net, internal in (("typo", False), ("a", True)):
            block, core = _example(tech.pdk, internal=internal)
            with self.subTest(net=net):
                with self.assertRaisesRegex(LayoutError, f"{net} has no column"):
                    Layout(block, tech.pdk).rows(core.spacing(net, "b", pitches=2))
        block, core = _example(tech.pdk)
        with self.assertRaisesRegex(
            LayoutError, "spacing conflicts with a one-pitch shield"
        ):
            Layout(block, tech.pdk).rows(
                core.shield("a", by="vss").spacing("a", "vss", pitches=2)
            )

    def test_axis_columns_and_multiple_bounds(self) -> None:
        for pdk in testing.PDKS:
            with self.subTest(pdk=pdk):
                tech = testing.tech(pdk)
                block, core = _example(tech.pdk)
                first = core.spacing("a", "b", pitches=2).spacing("b", "a", pitches=5)
                reverse = core.spacing("a", "b", pitches=5).spacing("b", "a", pitches=2)
                cells = []
                for choice in (first, reverse):
                    layout = Layout(block, tech.pdk)
                    drawn = layout.rows(choice)
                    pitch = dimensions(tech).column_pitch
                    self.assertEqual(drawn.column("a"), (0,))
                    self.assertEqual(drawn.column("b"), (-5 * pitch, 5 * pitch))
                    cells.append(layout.finish())
                self.assertEqual(Counter(cells[0].shapes), Counter(cells[1].shapes))

    def test_joint_images_and_all_pairs_across_sets(self) -> None:
        image = {
            Seg(a): Seg(b)
            for a, b in (
                ("out1", "out2"),
                ("out2", "out1"),
                ("inp", "inn"),
                ("inn", "inp"),
            )
        }
        self.assertEqual(
            spacing_pairs((Spacing("out1", "inn", pitches=4),), image),
            {("inn", "out1"): 4, ("inp", "out2"): 4},
        )
        for pdk in testing.PDKS:
            for groups in (("out1", "inn"), (("out1", "out2"), ("inp", "inn"))):
                with self.subTest(pdk=pdk, groups=groups):
                    tech = testing.tech(pdk)
                    block, core = _example(tech.pdk, mirrored=True)
                    statement = Spacing(*groups, pitches=4)
                    layout = Layout(block, tech.pdk)
                    drawn = layout.rows(core.spacing(*groups, pitches=4))
                    layout.finish()
                    for a, b in spacing_pairs((statement,), image):
                        self.assertGreaterEqual(
                            min(
                                abs(x - y)
                                for x in drawn.column(a)
                                for y in drawn.column(b)
                            ),
                            4 * dimensions(tech).column_pitch,
                        )

    def test_crossings_and_routing_twins(self) -> None:
        for pdk in testing.PDKS:
            for name, a, b in (("mirror_load", "out", "inp"), ("quad", "o1", "i1")):
                with self.subTest(pdk=pdk, name=name):
                    tech = testing.tech(pdk)
                    picture, devices, ports = testing.pictures(tech.pdk)[name]
                    core = stack("core", rows=testing.rows_of(picture)).spacing(
                        a, b, pitches=3
                    )
                    plan = generating.complete(
                        tech, Plan(placement=core), devices, ports
                    )
                    drawn = drawing.draw(tech, plan, devices, ports)
                    self.assertTrue(
                        plan.placement.twins
                        if name == "mirror_load"
                        else plan.placement.crossings
                    )
                    self.assertEqual(
                        techniques.unspaced(
                            tech, drawn.shapes, drawn.bbox, plan.placement, devices
                        ),
                        [],
                    )

    def test_clear_groups_and_shields_use_the_same_search(self) -> None:
        for pdk in testing.PDKS:
            with self.subTest(pdk=pdk):
                tech = testing.tech(pdk)
                block, core = _example(tech.pdk)
                first = core.cell_rows()[1]
                core = (
                    core.group_rows("first", first, first, columns="clear")
                    .shield("a", by="vss")
                    .spacing("a", "b", pitches=4)
                )
                layout = Layout(block, tech.pdk)
                drawn = layout.rows(core)
                layout.finish()
                for check in (techniques.unspaced, techniques.unshielded):
                    self.assertEqual(
                        check(
                            tech,
                            drawn.shapes,
                            drawn.bbox,
                            drawn.plan.placement,
                            layout._mosfets(),
                        ),
                        [],
                    )
                self.assertEqual(
                    techniques.uncleared(
                        drawn.shapes,
                        drawn.bbox,
                        drawn.plan.placement,
                        layout._mosfets(),
                    ),
                    [],
                )

    def test_spacing_against_a_shield_net_includes_its_added_columns(self) -> None:
        for pdk in testing.PDKS:
            with self.subTest(pdk=pdk):
                tech = testing.tech(pdk)
                block, core = _example(tech.pdk)
                layout = Layout(block, tech.pdk)
                drawn = layout.rows(
                    core.shield("a", by="vss").spacing("b", "vss", pitches=3)
                )
                pitch = dimensions(tech).column_pitch
                self.assertEqual(drawn.column("a"), (0,))
                # b must stand three pitches from a's ground flanks, even
                # though those columns are absent from the plan's order.
                self.assertEqual(drawn.column("b"), (-4 * pitch, 4 * pitch))
                layout.finish()

    def test_shape_check_uses_each_rectangles_vertical_extent(self) -> None:
        tech = testing.tech("gf180mcuD")
        block, core = _example(tech.pdk)
        plan = core.spacing("a", "b", pitches=4)
        width, pitch = dimensions(tech).column, dimensions(tech).column_pitch
        bounds = Rect(-pitch, 0, pitch, 12 * pitch)
        a = Shape("m3", Rect(0, 0, width, 5 * pitch), "a")
        b = Shape("m3", Rect(0, 6 * pitch, width, 12 * pitch), "b")
        devices = Layout(block, tech.pdk)._mosfets()
        self.assertEqual(techniques.unspaced(tech, (a, b), bounds, plan, devices), [])
        overlap = dataclasses.replace(b, rect=Rect(0, 4 * pitch, width, 12 * pitch))
        self.assertTrue(techniques.unspaced(tech, (a, overlap), bounds, plan, devices))

    def test_checks_actual_metal_and_tiled_export_extensions(self) -> None:
        for pdk in testing.PDKS:
            tech = testing.tech(pdk)
            block, core = _example(tech.pdk)
            layout = Layout(block, tech.pdk)
            drawn = layout.rows(core.spacing("a", "b", pitches=4))
            pitch, width = dimensions(tech).column_pitch, dimensions(tech).column
            b = next(
                s
                for s in drawn.shapes
                if s.layer == "m3"
                and s.net == "b"
                and s.rect.cx > 0
                and s.rect.height > s.rect.width
            )
            for damage in ("shift", "widen", "added_column", "export"):
                with self.subTest(pdk=pdk, damage=damage):
                    shapes = list(drawn.shapes)
                    if damage == "shift":
                        shapes[shapes.index(b)] = dataclasses.replace(
                            b,
                            rect=Rect(
                                b.rect.x0 - pitch,
                                b.rect.y0,
                                b.rect.x1 - pitch,
                                b.rect.y1,
                            ),
                        )
                    elif damage == "widen":
                        shapes[shapes.index(b)] = dataclasses.replace(
                            b,
                            rect=Rect(
                                b.rect.x0 - pitch,
                                b.rect.y0,
                                b.rect.x1 + pitch,
                                b.rect.y1,
                            ),
                        )
                    elif damage == "added_column":
                        shapes.append(
                            Shape(
                                "m3",
                                Rect(
                                    2 * pitch - width // 2,
                                    b.rect.y0,
                                    2 * pitch + width // 2,
                                    b.rect.y1,
                                ),
                                "a",
                            )
                        )
                    else:
                        # These two tiles lie beyond the frame. They attach at
                        # the existing column centres; only the new portion of
                        # b is too wide. Neither local metal nor pins moved.
                        y, high = b.rect.y1, b.rect.y1 + 8 * pitch
                        shapes.extend(
                            (
                                Shape(
                                    "m3", Rect(-width // 2, y, width // 2, high), "a"
                                ),
                                Shape(
                                    "m3",
                                    Rect(b.rect.x0 - pitch, y, b.rect.x1 + pitch, high),
                                    "b",
                                ),
                            )
                        )
                    self.assertTrue(
                        techniques.unspaced(
                            tech,
                            shapes,
                            drawn.bbox,
                            drawn.plan.placement,
                            layout._mosfets(),
                        )
                    )
            layout.cell.shapes.append(
                Shape(
                    "m3",
                    Rect(
                        2 * pitch - width // 2,
                        b.rect.y0,
                        2 * pitch + width // 2,
                        b.rect.y1,
                    ),
                    "a",
                )
            )
            with self.assertRaisesRegex(
                LayoutError, "spacing a/b needs 4 column pitches"
            ):
                layout.finish()

    def test_asymmetric_export_widening_is_checked_in_both_alignments(self) -> None:
        alignments: tuple[Literal["bottom", "top"], ...] = ("bottom", "top")
        for pdk in testing.PDKS:
            for align in alignments:
                with self.subTest(pdk=pdk, align=align):
                    tech = testing.tech(pdk)
                    baseline, _ = _exported_example(tech.pdk, align)
                    baseline.finish()
                    layout, drawn = _exported_example(tech.pdk, align)
                    pins = tuple(layout.cell.pins)
                    frame = drawn.stacks[1]
                    x = frame.local.column("b")[-1]
                    routing = dimensions(tech)
                    half = routing.column // 2
                    low, high = (
                        (frame.local.bbox.y1, drawn.bbox.y1 - frame.transform.y)
                        if align == "bottom"
                        else (drawn.bbox.y0 - frame.transform.y, frame.local.bbox.y0)
                    )
                    # Only the export tile widens, on one side. Its centre
                    # differs from the original column, while root pins and
                    # all local geometry remain intact.
                    tile = Rect(
                        x - half - tech.snap_up(routing.column_pitch // 4),
                        low,
                        x + half,
                        high,
                    )
                    self.assertNotEqual(tile.cx, x)
                    layout.add("m3", frame.transform.rect(tile), net="b")
                    self.assertEqual(tuple(layout.cell.pins), pins)
                    with self.assertRaisesRegex(
                        LayoutError, "stack short: spacing a/b needs 4 column pitches"
                    ):
                        layout.finish()

    def test_via_connected_export_landings_are_checked(self) -> None:
        alignments: tuple[Literal["bottom", "top"], ...] = ("bottom", "top")
        for pdk, align, detour in product(testing.PDKS, alignments, (False, True)):
            with self.subTest(pdk=pdk, align=align, detour=detour):
                tech = testing.tech(pdk)
                baseline, _ = _exported_example(tech.pdk, align, pitches=8)
                baseline.finish()
                layout, drawn = _exported_example(tech.pdk, align, pitches=8)
                pins = tuple(layout.cell.pins)
                frame = drawn.stacks[1]
                pitch = dimensions(tech).column_pitch
                x = frame.transform.x + 6 * pitch
                bx = frame.column("b")[-1]
                side = 1 if align == "bottom" else -1
                edge = frame.bbox.y1 if align == "bottom" else frame.bbox.y0
                y = edge + side * 2 * pitch
                start = len(layout.cell.shapes)
                layout.via("b", bx, y, "m3", "m4")
                if detour:
                    # The only bridge between the two horizontal runs lies
                    # entirely outside the frame's x projection.
                    outside = frame.bbox.x1 + 4 * pitch
                    far = edge + side * 6 * pitch
                    layout.wire("b", "m4", (bx, y), (outside, y))
                    layout.wire("b", "m4", (outside, y), (outside, far))
                    self.assertGreater(layout.cell.shapes[-1].rect.x0, frame.bbox.x1)
                    layout.wire("b", "m4", (outside, far), (x, far))
                    y = far
                else:
                    layout.wire("b", "m4", (bx, y), (x, y))
                layout.via("b", x, y, "m3", "m4")
                landing = next(
                    s.rect
                    for s in layout.cell.shapes[start:]
                    if s.layer == "m3" and s.rect.cx == x
                )
                self.assertFalse(landing.overlaps(frame.bbox))
                self.assertEqual(tuple(layout.cell.pins), pins)
                # Crossing m4 alone does not join a landing: actual cuts
                # must connect it to the exported column.
                without_via = [
                    s
                    for s in layout.cell.shapes
                    if not (tech.is_cut(s.layer) and s.rect.overlaps(landing))
                ]
                self.assertEqual(
                    techniques.unspaced(
                        tech, without_via, frame.bbox, frame.stack, layout._mosfets()
                    ),
                    [],
                )
                with self.assertRaisesRegex(
                    LayoutError, "stack short: spacing a/b needs 8 column pitches"
                ):
                    layout.finish()

    def test_translated_scopes_with_shared_nets_and_unequal_heights(self) -> None:
        for pdk in testing.PDKS:
            for align in ("bottom", "top"):
                with self.subTest(pdk=pdk, align=align):
                    tech = testing.tech(pdk)
                    netlist = Netlist()
                    nmos = tech.pdk.device_class("core").nmos(w=4000, l=1000, fingers=2)
                    for k in (0, 1):
                        netlist.add(f"M{k}", nmos, d="b", g=f"a{k}", s="vss", b="vss")
                    block = netlist.build(
                        "shared_spacing",
                        [ground("vss"), inout("a0"), inout("a1"), inout("b")],
                    )
                    left = stack(
                        "left",
                        rows=(
                            tap("vss", name="gnd"),
                            row("M0", name="n"),
                            row("M0"),
                            tap("vss"),
                        ),
                    )
                    right = stack(
                        "right",
                        rows=(tap("vss", name="gnd"), row("M1", name="n"), tap("vss")),
                    ).spacing("b", "vss", pitches=4)
                    accesses = []
                    routes = []
                    for net in ("b", "vss"):
                        endpoints = tuple(
                            access(
                                net,
                                within=child,
                                net=net,
                                anchor=child.tap("gnd")
                                if net == "vss"
                                else child.row("n").terminal(
                                    f"M{k}", "g" if net == "a" else "d"
                                ),
                                exit="right" if k == 0 else "left",
                            )
                            for k, child in enumerate((left, right))
                        )
                        accesses.extend(endpoints)
                        routes.append(route(net, net=net, endpoints=endpoints))
                    layout = Layout(block, tech.pdk)
                    completed = layout.plan(
                        Plan(
                            placement=beside("pair", left, right, align=align),
                            accesses=tuple(accesses),
                            routes=tuple(routes),
                        )
                    )
                    drawn = layout.rows(completed)
                    self.assertFalse(drawn.stacks[0].stack.spacings)
                    self.assertTrue(drawn.stacks[1].stack.spacings)
                    pitch = dimensions(tech).column_pitch
                    local = drawn.stacks[0].local
                    self.assertLess(
                        min(
                            abs(x - y)
                            for x in local.column("vss")
                            for y in local.column("b")
                        ),
                        4 * pitch,
                    )
                    layout.finish()
                    bad = Layout(block, tech.pdk)
                    frame = bad.rows(completed).stacks[1]
                    x = frame.local.column("b")[0] - pitch
                    half = dimensions(tech).column // 2
                    bad.add(
                        "m3",
                        frame.transform.rect(
                            Rect(
                                x - half,
                                frame.local.bbox.y0,
                                x + half,
                                frame.local.bbox.y1,
                            )
                        ),
                        net="vss",
                    )
                    with self.assertRaisesRegex(
                        LayoutError, "stack right: spacing b/vss"
                    ):
                        bad.finish()


if __name__ == "__main__":
    unittest.main()
