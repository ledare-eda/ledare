"""Declared connections: graph semantics, edits and checks of actual geometry."""

import unittest
from dataclasses import replace
from typing import Any, cast

from ic.ledare.layout import (
    composition_cases,
    connection_cases,
    connections,
    connectivity,
)
from ic.ledare.layout.cell import Cell, Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import Layout, LayoutError, PlanError
from ic.ledare.layout.rows import plan as plan_module
from ic.ledare.layout.rows.plan import Terminal, from_proto, to_proto
from ic.ledare.layout.rows.testing import tech


class ConnectionTest(unittest.TestCase):
    def test_minimum_gap_checks_actual_wells_and_reconstructed_envelopes(self) -> None:
        for pdk in ("sky130A", "gf180mcuD"):
            with self.subTest(pdk=pdk):
                original, prior = composition_cases.unequal(tech(pdk).pdk)
                layout = Layout(original.schematic, original.pdk)
                plan = prior.plan.with_placement(
                    replace(prior.plan.placement, min_gap=4000)
                )
                drawn = layout.rows(plan)
                composition_cases.strap_supplies(layout, drawn)
                layout.finish()
                left, right = drawn.stacks
                well = next(
                    s
                    for s in layout.cell.shapes
                    if s.layer == "nwell" and left.bbox.contains(s.rect)
                )
                grown = replace(
                    well,
                    rect=Rect(
                        well.rect.x0, well.rect.y0, left.bbox.x1 + 2000, well.rect.y1
                    ),
                )
                damaged = Cell(layout.cell.name)
                damaged.shapes = [grown if s is well else s for s in layout.cell.shapes]
                damaged.pins = list(layout.cell.pins)
                self.assertTrue(
                    any(
                        "minimum gap" in p
                        for p in connections.check(
                            layout.tech, damaged, drawn, layout.schematic.module
                        )
                    )
                )
                # Shrinking metadata cannot justify a larger required gap.
                required = drawn.plan.with_placement(
                    replace(
                        drawn.plan.placement,
                        min_gap=right.bbox.x0 - left.bbox.x1 + 100,
                    )
                )
                box = right.local.bbox
                forged = replace(
                    drawn,
                    plan=required,
                    stacks=(
                        left,
                        replace(
                            right,
                            local=replace(
                                right.local,
                                bbox=Rect(box.x0 + 100, box.y0, box.x1, box.y1),
                            ),
                        ),
                    ),
                )
                problems = connections.check(
                    layout.tech, layout.cell, forged, layout.schematic.module
                )
                self.assertTrue(any("frame envelope" in p for p in problems), problems)
                self.assertTrue(any("minimum gap" in p for p in problems), problems)

    def test_same_net_cuts_may_coincide_but_must_not_partly_overlap(self) -> None:
        for pdk in ("sky130A", "gf180mcuD"):
            with self.subTest(pdk=pdk):
                layout, drawn = connection_cases.stages(tech(pdk).pdk)
                signal = drawn.plan.routes[0]
                assert signal.lane is not None
                x = drawn.corridors[0].x(signal.lane)
                cut = next(
                    s
                    for s in layout.cell.shapes
                    if s.layer == "via2" and s.net == signal.net and s.rect.cx == x
                )
                layout.cell.shapes.append(cut)
                self.assertEqual(
                    connections.check(
                        layout.tech, layout.cell, drawn, layout.schematic.module
                    ),
                    [],
                )
                layout.cell.shapes.append(
                    replace(cut, rect=cut.rect.moved(layout.tech.grid, 0))
                )
                problems = connections.check(
                    layout.tech, layout.cell, drawn, layout.schematic.module
                )
                self.assertTrue(any("via2 conflicts" in p for p in problems), problems)

    def test_shields_compose_with_declared_exits(self) -> None:
        for pdk in ("sky130A", "gf180mcuD"):
            with self.subTest(pdk=pdk):
                layout, drawn = connection_cases.stages(tech(pdk).pdk, shielded=True)
                self.assertTrue(all(f.stack.shields for f in drawn.stacks))
                layout.finish()
                self.assertEqual(
                    to_proto(from_proto(to_proto(drawn.plan))), to_proto(drawn.plan)
                )

    def test_filled_facing_gap_is_a_join_but_unfilled_notch_is_not(self) -> None:
        arm = Rect(0, 0, 1000, 200)
        strap = Rect(1100, 100, 1300, 2000)
        rail = Rect(0, 0, 1500, 200)
        self.assertTrue(connections.joined(arm, strap, [arm, strap, rail]))
        self.assertTrue(connections.joined(strap, arm, [arm, strap, rail]))
        self.assertFalse(connections.joined(arm, strap, [arm, strap]))
        # The same relation rotated through 90 degrees.
        vertical = Rect(0, 0, 200, 1000)
        horizontal = Rect(100, 1100, 2000, 1300)
        bridge = Rect(0, 0, 200, 1500)
        self.assertTrue(
            connections.joined(vertical, horizontal, [vertical, horizontal, bridge])
        )
        self.assertFalse(
            connections.joined(vertical, horizontal, [vertical, horizontal])
        )

    def test_stages(self) -> None:
        for pdk in ("sky130A", "gf180mcuD"):
            for fanout in (False, True):
                with self.subTest(pdk=pdk, fanout=fanout):
                    layout, drawn = connection_cases.stages(
                        tech(pdk).pdk, fanout=fanout
                    )
                    layout.finish()
                    self.assertFalse(any(p.net == "link" for p in drawn.pins))
                    self.assertFalse(
                        any(
                            s.net == "link" for f in drawn.stacks for s in f.local.reach
                        )
                    )
                    self.assertEqual(
                        to_proto(from_proto(to_proto(drawn.plan))), to_proto(drawn.plan)
                    )

    def test_authored_lane_order(self) -> None:
        for pdk in ("sky130A", "gf180mcuD"):
            with self.subTest(pdk=pdk):
                layout, _ = connection_cases.opposing(tech(pdk).pdk)
                with self.assertRaises(LayoutError):
                    layout.finish()
                layout, _ = connection_cases.opposing(tech(pdk).pdk, authored=True)
                layout.finish()

    def test_description_and_storage_preserve_choices_and_geometry(self) -> None:
        for pdk in ("sky130A", "gf180mcuD"):
            layout, drawn = connection_cases.opposing(tech(pdk).pdk, authored=True)
            plan = drawn.plan
            self.assertEqual(to_proto(layout.plan(plan)), to_proto(plan))
            described = eval(plan.describe(), vars(plan_module))
            self.assertEqual(described, plan)
            for restored in (described, from_proto(to_proto(plan))):
                other = Layout(layout.schematic, layout.pdk)
                rebuilt = other.rows(restored)
                self.assertEqual(rebuilt.shapes, drawn.shapes)
                self.assertEqual(rebuilt.pins, drawn.pins)
                other.finish()
            _, again = connection_cases.opposing(tech(pdk).pdk, authored=True)
            self.assertEqual(to_proto(again.plan), to_proto(plan))

    def test_edits_rewrite_internal_references_and_reject_stale_variables(self) -> None:
        layout, drawn = connection_cases.stages(tech("sky130A").pdk)
        plan = drawn.plan
        owner = drawn.stacks[0].stack
        selected = owner.row("n")
        changed = replace(
            owner,
            rows=tuple(
                replace(r, name="output") if r is selected else r for r in owner.rows
            ),
        )
        edited = plan.with_placement(plan.placement.with_child(owner, changed))
        anchor = edited.accesses[0].anchor
        assert isinstance(anchor, Terminal)
        self.assertIs(anchor.row, changed.row("output"))
        self.assertIs(edited.routes[0].endpoints[0], edited.accesses[0])
        self.assertIs(edited.corridors[0].between[0], changed)
        for old, new in zip(plan.accesses, edited.accesses, strict=True):
            self.assertEqual(plan.id_of(old), edited.id_of(new))
        with self.assertRaisesRegex(PlanError, "does not belong"):
            edited.id_of(plan.accesses[0])
        with self.assertRaisesRegex(PlanError, "current access"):
            edited.with_access(plan.accesses[0], replace(plan.accesses[0], name="old"))
        with self.assertRaises(PlanError):
            replace(edited, accesses=plan.accesses)
        with self.assertRaises(PlanError):
            replace(plan, accesses=plan.accesses[1:])
        with self.assertRaisesRegex(PlanError, "removed"):
            plan.with_placement(
                plan.placement.with_child(
                    owner,
                    replace(
                        owner, rows=tuple(r for r in owner.rows if r is not selected)
                    ),
                )
            )
        fresh = Layout(layout.schematic, layout.pdk)
        fresh.rows(edited)
        fresh.finish()

    def test_wrong_exit_net_and_incomplete_shared_connectivity_fail(self) -> None:
        layout, drawn = connection_cases.stages(tech("sky130A").pdk)
        plan = drawn.plan
        first = plan.accesses[0]
        wrong = plan.with_access(first, replace(first, exit="left"))
        with self.assertRaisesRegex(LayoutError, "exits left, away"):
            Layout(layout.schematic, layout.pdk).plan(wrong)
        assert isinstance(first.anchor, Terminal)
        wrong = plan.with_access(
            first, replace(first, anchor=replace(first.anchor, pin="g"))
        )
        with self.assertRaisesRegex(LayoutError, "MN0.g is on in, expected link"):
            Layout(layout.schematic, layout.pdk).plan(wrong)
        ground = plan.routes[-1]
        partial = replace(
            plan,
            routes=plan.routes[:-1],
            accesses=tuple(
                a for a in plan.accesses if not any(a is e for e in ground.endpoints)
            ),
        )
        with self.assertRaisesRegex(LayoutError, "shared net vss"):
            Layout(layout.schematic, layout.pdk).plan(partial)

    def test_serialized_bad_references_and_unknown_choices_fail(self) -> None:
        _, drawn = connection_cases.stages(tech("sky130A").pdk)
        for kind in (
            "missing",
            "wrong_kind",
            "duplicate",
            "exit",
            "technique",
            "balance",
            "lane",
        ):
            message = to_proto(drawn.plan)
            if kind == "missing":
                message.routes[0].endpoints[0] = message.next_id + 1
            elif kind == "wrong_kind":
                message.accesses[0].terminal.row = message.beside.id
            elif kind == "duplicate":
                message.corridors[0].lanes[0].id = message.accesses[0].id
            elif kind == "lane":
                message.routes[0].lane = message.accesses[0].id
            else:
                setattr(cast(Any, message.accesses[0]), kind, 99)
            with self.subTest(kind=kind), self.assertRaises(PlanError):
                from_proto(message)

    def test_resizing_keeps_logical_choices_and_moves_bounded_landing(self) -> None:
        for pdk in ("sky130A", "gf180mcuD"):
            small, before = connection_cases.stages(tech(pdk).pdk, fingers=8)
            large, after = connection_cases.stages(tech(pdk).pdk, fingers=32)
            small.finish()
            large.finish()
            self.assertEqual(
                [(a.name, a.net, a.exit, a.technique) for a in before.plan.accesses],
                [(a.name, a.net, a.exit, a.technique) for a in after.plan.accesses],
            )
            self.assertGreater(after.stacks[1].bbox.width, before.stacks[1].bbox.width)
            self.assertEqual(
                [before.plan.id_of(a) for a in before.plan.accesses],
                [after.plan.id_of(a) for a in after.plan.accesses],
            )

    def test_unknown_fields_in_new_nested_messages_are_rejected(self) -> None:
        _, drawn = connection_cases.stages(tech("sky130A").pdk)
        for kind in ("access", "terminal", "corridor", "lane", "route"):
            message = to_proto(drawn.plan)
            target = {
                "access": message.accesses[0],
                "terminal": message.accesses[0].terminal,
                "corridor": message.corridors[0],
                "lane": message.corridors[0].lanes[0],
                "route": message.routes[0],
            }[kind]
            target.MergeFromString(b"\xa0\x06\x01")  # unknown field 100 = 1
            with (
                self.subTest(kind=kind),
                self.assertRaisesRegex(PlanError, "doesn't know"),
            ):
                from_proto(message)

    def test_nested_corridors_and_exposed_boundary_stacks(self) -> None:
        for pdk in ("sky130A", "gf180mcuD"):
            layout, drawn = connection_cases.stages(tech(pdk).pdk, nested=True)
            self.assertEqual(len(drawn.corridors), 2)
            layout.finish()
            plan = drawn.plan
            first = drawn.stacks[0].stack
            endpoint = plan.routes[-1].endpoints[0]
            hidden = plan.with_access(
                endpoint, replace(endpoint, within=first, anchor=first.tap("ground"))
            )
            with self.assertRaisesRegex(LayoutError, "hidden behind a child"):
                Layout(layout.schematic, layout.pdk).plan(hidden)

    def test_balanced_exit_and_poisoned_binding(self) -> None:
        for pdk in ("sky130A", "gf180mcuD"):
            layout, drawn = connection_cases.balanced(tech(pdk).pdk)
            frame = drawn.stacks[0]
            landing = frame.local.accesses[0]
            assert landing.mate is not None
            self.assertEqual(landing.mate[0], "aL")
            self.assertNotEqual(landing.mate[0], landing.access.net)
            layout.finish()
            for poison in (
                replace(landing, origin=landing.rect),
                replace(
                    landing,
                    mate=(landing.access.net, landing.origin.union(landing.rect)),
                ),
                landing.moved(0, 1000),
            ):
                tracks = dict(frame.local.tracks)
                if poison.rect.cy != landing.rect.cy:
                    assert landing.channel is not None and landing.segment is not None
                    tracks[(landing.channel, landing.segment)] = poison.rect.cy
                wrong = replace(
                    drawn,
                    stacks=(
                        replace(
                            frame,
                            local=replace(
                                frame.local,
                                tracks=tracks,
                                accesses=(poison, *frame.local.accesses[1:]),
                            ),
                        ),
                        *drawn.stacks[1:],
                    ),
                )
                self.assertTrue(
                    any(
                        "landing binding differs" in p
                        for p in connections.check(
                            layout.tech, layout.cell, wrong, layout.schematic.module
                        )
                    )
                )
            damaged = Cell(layout.cell.name)
            damaged.pins = list(layout.cell.pins)
            mate = landing.mate[1].moved(frame.transform.x, frame.transform.y)
            damaged.shapes = [
                s
                for s in layout.cell.shapes
                if not (s.layer == "m2" and s.net == "aL" and s.rect.overlaps(mate))
            ]
            self.assertTrue(
                any(
                    "missing declared m2" in p
                    for p in connections.check(
                        layout.tech, damaged, drawn, layout.schematic.module
                    )
                )
            )
            with self.assertRaisesRegex(LayoutError, "balanced exits cross"):
                connection_cases.balanced(tech(pdk).pdk, inward=True)

    def test_missing_fanout_via_is_not_hidden_by_another_same_net_path(self) -> None:
        for pdk in ("sky130A", "gf180mcuD"):
            layout, drawn = connection_cases.stages(tech(pdk).pdk, fanout=True)
            signal = drawn.plan.routes[0]
            assert signal.lane is not None
            x = drawn.corridors[0].x(signal.lane)
            sink = next(a for a in drawn.accesses if a.access is signal.endpoints[-1])
            layout.cell.shapes[:] = [
                s
                for s in layout.cell.shapes
                if not (
                    s.layer == "via2"
                    and s.net == "link"
                    and s.rect.x0 <= x <= s.rect.x1
                    and s.rect.y0 <= sink.rect.cy <= s.rect.y1
                )
            ]
            self.assertEqual(connectivity.check(layout.cell.shapes, layout.tech), [])
            self.assertTrue(
                any(
                    "route signal" in p and "missing declared via2" in p
                    for p in connections.check(
                        layout.tech, layout.cell, drawn, layout.schematic.module
                    )
                )
            )

    def test_same_net_capacitor_plate_remains_an_obstacle(self) -> None:
        # SKY130's m3 MIM bottom overlaps the route layers. GF180's is m4.
        for pdk in ("sky130A",):
            layout, drawn = connection_cases.stages(tech(pdk).pdk)
            rules = next(
                r for r in layout.tech.rules.capacitors if r.bottom in ("m2", "m3")
            )
            signal = drawn.plan.routes[0]
            assert signal.lane is not None
            x = drawn.corridors[0].x(signal.lane)
            y = next(
                a.rect.cy for a in drawn.accesses if a.access is signal.endpoints[0]
            )
            layout.cell.add(rules.plate, Rect.centered(x, y, 100, 100))
            problems = connections.check(
                layout.tech, layout.cell, drawn, layout.schematic.module
            )
            self.assertTrue(any("conflicts with link" in p for p in problems), problems)

    def test_root_pin_cannot_be_shortened_to_its_local_stack(self) -> None:
        layout, drawn = connection_cases.stages(tech("sky130A").pdk)
        frame = drawn.stacks[0]
        pin = next(p for p in layout.cell.pins if p.net == "in")
        self.assertGreater(pin.rect.y1, frame.bbox.y1)
        layout.cell.pins[:] = [
            replace(p, rect=replace(p.rect, y1=frame.bbox.y1)) if p is pin else p
            for p in layout.cell.pins
        ]
        layout.cell.shapes[:] = [
            replace(s, rect=replace(s.rect, y1=frame.bbox.y1))
            if s.layer == pin.layer and s.net == "in" and s.rect.y1 > frame.bbox.y1
            else s
            for s in layout.cell.shapes
        ]
        self.assertTrue(
            any(
                "root pin in does not reach" in p
                for p in connections.check(
                    layout.tech, layout.cell, drawn, layout.schematic.module
                )
            )
        )

    def test_root_pins_follow_the_final_envelope_with_or_without_routes(self) -> None:
        for pdk in ("sky130A", "gf180mcuD"):
            for declared in (False, True):
                with self.subTest(pdk=pdk, declared=declared):
                    layout, drawn = (
                        connection_cases.stages(tech(pdk).pdk)
                        if declared
                        else composition_cases.unequal(tech(pdk).pdk)
                    )
                    self.assertEqual(
                        connections.check(
                            layout.tech, layout.cell, drawn, layout.schematic.module
                        ),
                        [],
                    )
                    pin = next(p for p in layout.cell.pins if p.net == "vss")
                    # A connected supply extension adds no open/short but moves
                    # the final edge beyond the pins reserved during composition.
                    layout.wire(
                        "vss",
                        pin.layer,
                        (pin.rect.cx, pin.rect.cy),
                        (pin.rect.cx, drawn.bbox.y0 - 1000),
                    )
                    with self.assertRaisesRegex(LayoutError, "final cell envelope"):
                        layout.finish()

    def test_internal_local_exports_need_no_root_pins(self) -> None:
        layout, drawn = composition_cases.unequal(tech("sky130A").pdk)
        module = type(layout.schematic.module)()
        module.CopyFrom(layout.schematic.module)
        # Keep the shared local vdd exports but remove vdd from the interface.
        for i, port in enumerate(module.ports):
            if port.name == "vdd":
                del module.ports[i]
                break
        layout.cell.pins[:] = [p for p in layout.cell.pins if p.net != "vdd"]
        self.assertTrue(
            all(any(p.net == "vdd" for p in f.local.pins) for f in drawn.stacks)
        )
        self.assertEqual(connections.check(layout.tech, layout.cell, drawn, module), [])

    def test_split_terminal_requires_a_selected_segment(self) -> None:
        for pdk in ("sky130A", "gf180mcuD"):
            layout, drawn = connection_cases.balanced(tech(pdk).pdk, split=True)
            layout.finish()
            access = drawn.plan.accesses[0]
            assert isinstance(access.anchor, Terminal)
            whole = drawn.plan.with_access(
                access, replace(access, anchor=replace(access.anchor, segment="whole"))
            )
            with self.assertRaisesRegex(LayoutError, "is split"):
                Layout(layout.schematic, layout.pdk).plan(whole)

    def test_transformed_child_metal_is_an_obstacle_but_not_path_evidence(self) -> None:
        layout, drawn = connection_cases.stages(tech("sky130A").pdk)
        signal = drawn.plan.routes[0]
        assert signal.lane is not None
        x = drawn.corridors[0].x(signal.lane)
        source = next(a for a in drawn.accesses if a.access is signal.endpoints[0])
        trunk = next(
            s
            for s in layout.cell.shapes
            if s.layer == "m3" and s.net == "link" and s.rect.x0 < x < s.rect.x1
        )
        child = Cell("later_child")
        width = layout.tech.width("m3")
        child.add("m3", Rect(0, 0, width, width), "X/obstacle")
        child.freeze()
        layout.cell.place("X", child).move(
            trunk.rect.x1 + layout.tech.grid, source.rect.cy
        )
        problems = connections.check(
            layout.tech,
            layout.cell,
            drawn,
            layout.schematic.module,
            obstacle_shapes=[s for _, s in layout.cell.flat()],
        )
        self.assertTrue(
            any("conflicts with X/obstacle" in p for p in problems), problems
        )
        removed = [
            s
            for s in layout.cell.shapes
            if s.layer == "via2"
            and s.net == "link"
            and s.rect.x0 < x < s.rect.x1
            and s.rect.y0 < source.rect.cy < s.rect.y1
        ]
        self.assertTrue(removed)
        layout.cell.shapes[:] = [s for s in layout.cell.shapes if s not in removed]
        substitute = Cell("substitute")
        substitute.shapes = removed
        substitute.freeze()
        layout.cell.place("Y", substitute)
        problems = connections.check(
            layout.tech,
            layout.cell,
            drawn,
            layout.schematic.module,
            obstacle_shapes=[s for _, s in layout.cell.flat()],
        )
        self.assertTrue(any("missing declared via2" in p for p in problems), problems)

    def test_actual_shape_mutations_fail_even_with_unchanged_generator_output(
        self,
    ) -> None:
        for pdk in ("sky130A", "gf180mcuD"):
            layout, drawn = connection_cases.stages(tech(pdk).pdk, fanout=True)
            signal = drawn.plan.routes[0]
            gap = drawn.corridors[0]
            assert signal.lane is not None
            x = gap.x(signal.lane)
            endpoint = next(
                a for a in drawn.accesses if a.access is signal.endpoints[0]
            )
            for layer in ("via2", "m2", "m3"):
                damaged = Cell(layout.cell.name)
                # Remove every rectangle covering the chosen point, including
                # coincident pads. Keep DrawnComposition.shapes unchanged.
                damaged.shapes = [
                    s
                    for s in layout.cell.shapes
                    if not (
                        s.layer == layer
                        and s.net == signal.net
                        and s.rect.x0 <= x <= s.rect.x1
                        and s.rect.y0 <= endpoint.rect.cy <= s.rect.y1
                    )
                ]
                with self.subTest(pdk=pdk, layer=layer):
                    self.assertNotEqual(damaged.shapes, layout.cell.shapes)
                    problems = connections.check(
                        layout.tech, damaged, drawn, layout.schematic.module
                    )
                    self.assertTrue(
                        any(f"missing declared {layer}" in p for p in problems),
                        problems,
                    )
            damaged = Cell(layout.cell.name)
            damaged.shapes = list(layout.cell.shapes)
            damaged.add("m3", Rect.centered(x, endpoint.rect.cy, 100, 100), "obstacle")
            self.assertTrue(
                any(
                    "conflicts with obstacle" in p
                    for p in connections.check(
                        layout.tech, damaged, drawn, layout.schematic.module
                    )
                )
            )
            shifted = replace(
                drawn, corridors=(replace(gap, xs=tuple(v + 500 for v in gap.xs)),)
            )
            self.assertTrue(
                connections.check(
                    layout.tech, layout.cell, shifted, layout.schematic.module
                )
            )
            missing_lanes = replace(drawn, corridors=(replace(gap, xs=()),))
            self.assertTrue(
                any(
                    "lane placement" in p
                    for p in connections.check(
                        layout.tech, layout.cell, missing_lanes, layout.schematic.module
                    )
                )
            )
            frame = drawn.stacks[0]
            changed = replace(frame.local, accesses=frame.local.accesses[1:])
            missing = replace(
                drawn, stacks=(replace(frame, local=changed), *drawn.stacks[1:])
            )
            self.assertTrue(
                any(
                    "bindings" in p
                    for p in connections.check(
                        layout.tech, layout.cell, missing, layout.schematic.module
                    )
                )
            )
            # Fracturing conductors does not invalidate an otherwise identical
            # landing or route; coverage is a union of actual rectangles.
            fractured = Cell(layout.cell.name)
            fractured.pins = list(layout.cell.pins)
            for s in layout.cell.shapes:
                if s.layer in ("m1", "m2", "m3"):
                    fractured.shapes.extend(
                        (
                            Shape(
                                s.layer,
                                Rect(s.rect.x0, s.rect.y0, s.rect.cx, s.rect.y1),
                                s.net,
                            ),
                            Shape(
                                s.layer,
                                Rect(s.rect.cx, s.rect.y0, s.rect.x1, s.rect.y1),
                                s.net,
                            ),
                        )
                    )
                else:
                    fractured.shapes.append(s)
            self.assertEqual(
                connections.check(
                    layout.tech, fractured, drawn, layout.schematic.module
                ),
                [],
            )


if __name__ == "__main__":
    unittest.main()
