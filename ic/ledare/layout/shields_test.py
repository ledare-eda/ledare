"""Column shielding, plan persistence and checks against corrupted cell shapes."""

from __future__ import annotations

import dataclasses
import unittest

from ic.ledare.layout import techniques
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import (
    Layout,
    LayoutError,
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
from ic.ledare.layout.rows.plan import Plan, PlanError, Shield, Stack
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.intents import Mirrored, Symmetric
from ic.ledare.schematic.schematic import Block, Netlist, ground, inout, supply


def _example(pdk: Pdk, *, mirrored: bool = False) -> tuple[Block, Stack]:
    netlist = Netlist()
    nmos = pdk.device_class("core").nmos(w=4000, l=1000, fingers=2)
    nets = {"vss"}
    for k in (1, 2):
        gate = ("inp" if k == 1 else "inn") if mirrored else ("a" if k == 1 else "b")
        drain = "outp" if k == 1 else "outn"
        netlist.add(f"M{k}", nmos, d=drain, g=gate, s="vss", b="vss")
        nets |= {gate, drain}
    if mirrored:
        netlist.add_intents(Symmetric(("M1", "M2")))
    block = netlist.build(
        "shield_example", [ground("vss"), *[inout(n) for n in sorted(nets - {"vss"})]]
    )
    rows = ("M1 | M2",) if mirrored else ("M1 | M1", "M2 | M2")
    return block, stack("core", rows=(tap("vss"), *rows, tap("vss")))


class ShieldsTest(unittest.TestCase):
    def test_shield_applies_only_to_its_own_translated_stack(self) -> None:
        for pdk in testing.PDKS:
            with self.subTest(pdk=pdk):
                tech = testing.tech(pdk)
                netlist = Netlist()
                nmos = tech.pdk.device_class("core").nmos(w=4000, l=1000, fingers=2)
                for k in (0, 1):
                    netlist.add(f"M{k}", nmos, d=f"out{k}", g="a", s="vss", b="vss")
                block = netlist.build(
                    "shared_victim",
                    [ground("vss"), inout("a"), inout("out0"), inout("out1")],
                )
                children = tuple(
                    stack(
                        name,
                        rows=(
                            tap("vss"),
                            row(f"M{k}", name="n"),
                            tap("vss", name="ground"),
                        ),
                    )
                    for k, name in enumerate(("left", "right"))
                )
                left, right = children[0], children[1].shield("a", by="vss")
                accesses = []
                routes = []
                for net in ("a", "vss"):
                    endpoints = tuple(
                        access(
                            net,
                            within=child,
                            net=net,
                            anchor=child.row("n").terminal(f"M{k}", "g")
                            if net == "a"
                            else child.tap("ground"),
                            exit="right" if k == 0 else "left",
                        )
                        for k, child in enumerate((left, right))
                    )
                    accesses.extend(endpoints)
                    routes.append(route(net, net=net, endpoints=endpoints))
                layout = Layout(block, tech.pdk)
                plan = layout.plan(
                    Plan(
                        placement=beside("pair", left, right),
                        accesses=tuple(accesses),
                        routes=tuple(routes),
                    )
                )
                drawn = layout.rows(plan)
                self.assertFalse(drawn.stacks[0].stack.shields)
                self.assertTrue(drawn.stacks[1].stack.shields)
                layout.finish()
                bad = beside("pair", left, children[1].shield("a", by="out0"))
                with self.assertRaisesRegex(LayoutError, "not a supply or ground"):
                    Layout(block, tech.pdk).plan(bad)

    def test_editor_and_storage_preserve_rows_and_plan_ids(self) -> None:
        pdk = testing.tech("sky130A").pdk
        block, core = _example(pdk)
        plan = Plan(placement=core)
        edited = core.shield("a", by="vss")
        self.assertIs(edited.rows[1], core.rows[1])
        self.assertIs(edited.shield("a", by="vss"), edited)
        changed = plan.with_placement(edited)
        self.assertEqual(
            changed.id_of(edited.cell_rows()[1]), plan.id_of(core.cell_rows()[1])
        )
        completed = Layout(block, pdk).plan(changed)
        self.assertEqual(plan_lib.from_proto(plan_lib.to_proto(completed)), completed)
        self.assertEqual(eval(edited.describe(), vars(plan_lib)), edited)
        with self.assertRaisesRegex(PlanError, "already shielded"):
            edited.shield("a", by="vdd")
        self.assertFalse(core.shields)

    def test_axis_and_mirror_images_are_shielded(self) -> None:
        for pdk in testing.PDKS:
            for mirrored in (False, True):
                with self.subTest(pdk=pdk, mirrored=mirrored):
                    tech = testing.tech(pdk)
                    block, core = _example(tech.pdk, mirrored=mirrored)
                    core = core.shield("inp" if mirrored else "a", by="vss")
                    layout = Layout(block, tech.pdk)
                    drawn = layout.rows(core)
                    layout.finish()
                    self.assertEqual(
                        techniques.unshielded(
                            tech,
                            drawn.shapes,
                            drawn.bbox,
                            drawn.plan.placement,
                            layout._mosfets(),
                        ),
                        [],
                    )
                    self.assertIn(
                        "shield inp" if mirrored else "shield a", drawn.description
                    )
                    if mirrored:
                        self.assertIn("shield inn", drawn.description)

    def test_neighbouring_victims_share_a_shield(self) -> None:
        for pdk in testing.PDKS:
            with self.subTest(pdk=pdk):
                tech = testing.tech(pdk)
                block, core = _example(tech.pdk)
                layout = Layout(block, tech.pdk)
                drawn = layout.rows(core.shield("a", by="vss").shield("b", by="vss"))
                layout.finish()
                pitch = dimensions(tech).column_pitch
                self.assertEqual(drawn.column("a"), (0,))
                self.assertEqual(drawn.column("b"), (-2 * pitch, 2 * pitch))
                self.assertIn(f"by vss at x = {pitch / 1000:g} um", drawn.description)

    def test_routing_twins_and_crossing_columns_keep_their_shields(self) -> None:
        for pdk in testing.PDKS:
            tech = testing.tech(pdk)
            for name, net in (("mirror_load", "out"), ("quad", "o1")):
                with self.subTest(pdk=pdk, picture=name):
                    picture, devices, ports = testing.pictures(tech.pdk)[name]
                    core = stack("core", rows=testing.rows_of(picture)).shield(
                        net, by="vdd" if name == "quad" else "vss"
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
                        techniques.unshielded(
                            tech, drawn.shapes, drawn.bbox, plan.placement, devices
                        ),
                        [],
                    )

    def test_bad_declarations_and_extents_fail_before_drawing(self) -> None:
        tech = testing.tech("sky130A")
        block, core = _example(tech.pdk)
        for net, by, message in (
            ("typo", "vss", "typo has no column"),
            ("a", "a", "not a supply or ground"),
            ("a", "typo", "not a supply or ground"),
            ("vss", "vss", "cannot shield itself"),
        ):
            with self.subTest(net=net, by=by):
                with self.assertRaisesRegex(LayoutError, message):
                    Layout(block, tech.pdk).rows(core.shield(net, by=by))
        duplicate = dataclasses.replace(
            core, shields=(Shield("a", by="vss"), Shield("a", by="vss"))
        )
        with self.assertRaisesRegex(LayoutError, "shielded twice"):
            Layout(block, tech.pdk).rows(duplicate)
        # Make a's column internal, joining two adjacent channels without a tap
        # between them. The only tap rows lie outside its extent.
        netlist = Netlist()
        nmos = tech.pdk.device_class("core").nmos(w=4000, l=1000, fingers=2)
        for k in (1, 2):
            netlist.add(f"M{k}", nmos, d=f"out{k}", g="a", s="vss", b="vss")
        internal = netlist.build(
            "internal", [ground("vss"), inout("out1"), inout("out2")]
        )
        core = stack(
            "core",
            rows=(
                tap("vss"),
                row("M1 | M1", sd="up"),
                row("M2 | M2", sd="up"),
                tap("vss"),
            ),
        )
        with self.assertRaisesRegex(LayoutError, "no vss tap rail in its extent"):
            Layout(internal, tech.pdk).rows(core.shield("a", by="vss"))

    def test_shields_compose_with_clear_groups_and_completed_plans(self) -> None:
        for pdk in testing.PDKS:
            with self.subTest(pdk=pdk):
                tech = testing.tech(pdk)
                block, core = _example(tech.pdk)
                held = core.cell_rows()[1]
                core = core.group_rows("first", held, held, columns="clear")
                layout = Layout(block, tech.pdk)
                completed = layout.plan(core)
                # A completed plan retains its explicit ordering, while the
                # library reserves the shield's flanks in the same column search.
                edited = completed.with_placement(
                    completed.placement.shield("b", by="vss")
                )
                drawn = layout.rows(edited)
                layout.finish()
                self.assertEqual(
                    techniques.uncleared(
                        drawn.shapes, drawn.bbox, edited.placement, layout._mosfets()
                    ),
                    [],
                )
                self.assertEqual(
                    techniques.unshielded(
                        tech,
                        drawn.shapes,
                        drawn.bbox,
                        edited.placement,
                        layout._mosfets(),
                    ),
                    [],
                )

    def test_mapped_shield_net_must_also_be_a_supply_or_ground(self) -> None:
        for pdk in testing.PDKS:
            tech = testing.tech(pdk)
            devices = tech.pdk.device_class("core")
            pmos = devices.pmos(w=2000, l=1000)
            nmos = devices.nmos(w=2000, l=1000)
            for power in (False, True):
                with self.subTest(pdk=pdk, mapped_power=power):
                    netlist = Netlist()
                    netlist.add("MP1", pmos, d="a", g="vss", s="vdd", b="vdd")
                    netlist.add("MP2", pmos, d="b", g="vb", s="vdd", b="vdd")
                    netlist.add("MN", nmos, d="c", g="d", s="vss", b="vss")
                    netlist.add("MP3", pmos, d="e", g="f", s="vb", b="vb")
                    netlist.add_intents(Mirrored(("MP1", "MP2")))
                    block = netlist.build(
                        "mapped_power",
                        [
                            ground("vss"),
                            supply("vdd"),
                            supply("vb") if power else inout("vb"),
                            *[inout(n) for n in ("a", "b", "c", "d", "e", "f")],
                        ],
                    )
                    core = stack(
                        "core",
                        rows=(
                            tap("vdd"),
                            "MP1 | MP2",
                            tap("vdd"),
                            "MN",
                            tap("vss"),
                            "MP3",
                            tap("vb"),
                        ),
                    ).shield("a", by="vss")
                    layout = Layout(block, tech.pdk)
                    if power:
                        drawn = layout.rows(core)
                        layout.finish()
                        self.assertIn("shield b", drawn.description)
                        self.assertIn("by vb", drawn.description)
                    else:
                        with self.assertRaisesRegex(
                            LayoutError, "effective shield vb is not a supply or ground"
                        ):
                            layout.rows(core)

    def test_missing_metal_gaps_wrong_net_and_missing_vias_are_rejected(self) -> None:
        for pdk in testing.PDKS:
            tech = testing.tech(pdk)
            block, core = _example(tech.pdk)
            layout = Layout(block, tech.pdk)
            drawn = layout.rows(core.shield("a", by="vss"))
            pitch = dimensions(tech).column_pitch
            column = next(
                s
                for s in drawn.shapes
                if s.layer == "m3"
                and s.net == "vss"
                and s.rect.cx == pitch
                and s.rect.height > s.rect.width
            )
            for damage in ("missing", "gap", "wrong_net", "via1", "via2"):
                with self.subTest(pdk=pdk, damage=damage):
                    shapes = list(drawn.shapes)
                    if damage in ("via1", "via2"):
                        # Remove only one rail connection; other rails keep this
                        # shield connected globally, so a local check is needed.
                        cut = next(
                            s
                            for s in shapes
                            if s.layer == damage
                            and s.net == "vss"
                            and s.rect.cx == pitch
                        )
                        shapes = [s for s in shapes if s != cut]
                    else:
                        shapes = [
                            s
                            for s in shapes
                            if not (
                                s.layer == "m3"
                                and s.net == "vss"
                                and s.rect.cx == pitch
                            )
                        ]
                        if damage == "gap":
                            r = column.rect
                            shapes += [
                                Shape(
                                    "m3",
                                    Rect(r.x0, r.y0, r.x1, r.cy - tech.grid),
                                    "vss",
                                ),
                                Shape(
                                    "m3",
                                    Rect(r.x0, r.cy + tech.grid, r.x1, r.y1),
                                    "vss",
                                ),
                            ]
                        elif damage == "wrong_net":
                            shapes.append(Shape("m3", column.rect, "outp"))
                    problems = techniques.unshielded(
                        tech,
                        shapes,
                        drawn.bbox,
                        drawn.plan.placement,
                        layout._mosfets(),
                    )
                    self.assertTrue(problems, damage)
                    self.assertTrue(
                        any(
                            "via stack" in p
                            if damage.startswith("via")
                            else "continuous m3" in p
                            for p in problems
                        ),
                        problems,
                    )
                    layout.cell.shapes[:] = shapes
                    with self.assertRaisesRegex(LayoutError, "shield a by vss"):
                        layout.finish()


if __name__ == "__main__":
    unittest.main()
