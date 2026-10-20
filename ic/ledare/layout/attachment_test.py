"""Passive declarations retain identities and constrain the actual finished cell."""

import unittest
from dataclasses import replace
from typing import Any, cast

from ic.ledare.layout import connection_cases, connections, frames
from ic.ledare.layout.cell import Cell, Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import Layout, LayoutError
from ic.ledare.layout.rows import plan as plan_module
from ic.ledare.layout.rows.plan import PassiveTerminal, PlanError, from_proto, to_proto
from ic.ledare.layout.rows.testing import tech


class AttachmentTest(unittest.TestCase):
    def test_two_capacitor_terminals_cannot_share_a_straight_side_exit(self) -> None:
        # A native MIM terminal strip blocks the other terminal's straight
        # horizontal path. Contact-side changes and mirroring the placement
        # cannot repair this; the RC fixture instead takes one terminal out
        # through its vertical adjacent-device join.
        for pdk in ("sky130A", "gf180mcuD"):
            for left in (False, True):
                for contacts in ("left", "right"):
                    with self.subTest(pdk=pdk, left=left, contacts=contacts):
                        original, drawn = connection_cases.attachments(
                            tech(pdk).pdk, left=left
                        )
                        devices = original.schematic.module.netlist.devices
                        for i, device in enumerate(devices):
                            if device.name == "R":
                                del devices[i]
                                break
                        cap = next(d.pdk_capacitor for d in devices if d.name == "C")
                        cap.a = "out"
                        core = drawn.plan.placement.stack("inverter")
                        c = plan_module.capacitor("C", contacts=contacts)
                        bank = plan_module.passive_stack("capacitor", c)
                        accesses, routes = [], []
                        for net, pin in (("out", "a"), ("in", "b")):
                            source = next(
                                a
                                for a in drawn.plan.accesses
                                if a.within is core and a.net == net
                            )
                            target = plan_module.access(
                                net,
                                within=bank,
                                net=net,
                                anchor=c.terminal(pin),
                                exit="right" if left else "left",
                            )
                            accesses.extend((source, target))
                            routes.append(
                                plan_module.route(
                                    net,
                                    net=net,
                                    endpoints=(source, target),
                                )
                            )
                        order = (bank, core) if left else (core, bank)
                        layout = Layout(original.schematic, original.pdk)
                        plan = layout.plan(
                            plan_module.Plan(
                                placement=plan_module.beside("loaded", *order),
                                accesses=tuple(accesses),
                                routes=tuple(routes),
                            )
                        )
                        layout.rows(plan)
                        with self.assertRaisesRegex(
                            LayoutError, r"passive stack capacitor: m[45] conflicts"
                        ):
                            layout.finish()

    def test_actual_passive_body_expansion_reduces_the_declared_gap(self) -> None:
        for pdk in ("sky130A", "gf180mcuD"):
            with self.subTest(pdk=pdk):
                original, before = connection_cases.attachments(tech(pdk).pdk)
                layout = Layout(original.schematic, original.pdk)
                plan = before.plan.with_placement(
                    replace(before.plan.placement, min_gap=4000)
                )
                drawn = layout.rows(plan)
                layout.finish()
                frame = drawn.passives[0]
                plate_layer = layout.tech.rules.capacitors[0].plate
                for layer in ("pplus", plate_layer):
                    shape = next(
                        s
                        for s in layout.cell.shapes
                        if s.layer == layer and frame.bbox.contains(s.rect)
                    )
                    damaged = Cell(layout.cell.name)
                    damaged.shapes = list(layout.cell.shapes)
                    damaged.pins = list(layout.cell.pins)
                    # A separate abutting tile is the same physical body.
                    damaged.add(
                        layer,
                        Rect(
                            frame.bbox.x0 - 2000,
                            shape.rect.y0,
                            shape.rect.x0,
                            shape.rect.y1,
                        ),
                        shape.net,
                    )
                    problems = connections.check(
                        layout.tech, damaged, drawn, layout.schematic.module
                    )
                    self.assertTrue(any("minimum gap" in p for p in problems), problems)

    def test_minimum_gap_survives_storage_and_is_checked_against_the_cell(self) -> None:
        layout, drawn = connection_cases.attachments(tech("sky130A").pdk)
        plan = drawn.plan.with_placement(replace(drawn.plan.placement, min_gap=10000))
        restored = from_proto(to_proto(plan))
        rebuilt = Layout(layout.schematic, layout.pdk)
        spaced = rebuilt.rows(restored)
        rebuilt.finish()
        left, right = restored.placement.children
        self.assertGreaterEqual(
            spaced.frame(right).bbox.x0 - spaced.frame(left).bbox.x1, 10000
        )
        self.assertEqual(eval(plan.describe(), vars(plan_module)), plan)
        # A forged larger requirement cannot pass using the old cell and bindings.
        impossible = spaced.plan.with_placement(
            replace(spaced.plan.placement, min_gap=100000)
        )
        self.assertTrue(
            any(
                "minimum gap" in p
                for p in connections.check(
                    rebuilt.tech,
                    rebuilt.cell,
                    replace(spaced, plan=impossible),
                    rebuilt.schematic.module,
                )
            )
        )
        for invalid in (-1, True, 1.5, 2**63):
            with self.assertRaises(PlanError):
                replace(plan.placement, min_gap=invalid)

    def test_passive_bodies_share_substrate_and_passive_only_ports_are_explicit(
        self,
    ) -> None:
        layout, drawn = connection_cases.attachments(tech("sky130A").pdk)
        resistor = next(
            d for d in layout.schematic.module.netlist.devices if d.name == "R"
        )
        resistor.pdk_resistor.body = "other_bulk"
        with self.assertRaisesRegex(LayoutError, "share one substrate"):
            Layout(layout.schematic, layout.pdk).plan(drawn.plan)
        layout, drawn = connection_cases.attachments(tech("sky130A").pdk)
        layout.schematic.module.ports.add(name="n")
        with self.assertRaisesRegex(LayoutError, "passive-only root pins"):
            Layout(layout.schematic, layout.pdk).plan(drawn.plan)

    def test_feedback_on_either_side_and_after_resizing(self) -> None:
        for pdk in ("sky130A", "gf180mcuD"):
            for left in (False, True):
                for size in (10000, 18000):
                    with self.subTest(pdk=pdk, left=left, size=size):
                        layout, drawn = connection_cases.attachments(
                            tech(pdk).pdk, left=left, cap_size=size
                        )
                        layout.finish()
                        self.assertEqual(len(drawn.passives), 1)
                        self.assertEqual(set(drawn.fingers), {"MP", "MN", "R", "C"})
                        for pin in layout.cell.pins:
                            self.assertEqual(pin.rect.y1, layout.cell.bbox.y1)
                        passive = drawn.passives[0]
                        self.assertTrue(drawn.bbox.contains(passive.bbox))
                        # The root envelope includes the large passive assembly.
                        self.assertGreater(
                            drawn.bbox.height, drawn.stacks[0].local.bbox.height
                        )

    def test_plan_storage_description_and_completion_preserve_geometry(self) -> None:
        for pdk in ("sky130A", "gf180mcuD"):
            layout, drawn = connection_cases.attachments(tech(pdk).pdk)
            plan = drawn.plan
            stored = to_proto(plan)
            self.assertEqual(to_proto(layout.plan(plan)), stored)
            for restored in (
                from_proto(stored),
                eval(plan.describe(), vars(plan_module)),
            ):
                self.assertEqual(restored, plan)
                rebuilt = Layout(layout.schematic, layout.pdk)
                actual = rebuilt.rows(restored)
                self.assertEqual(actual.shapes, drawn.shapes)
                self.assertEqual(actual.pins, drawn.pins)
                rebuilt.finish()

    def test_edits_rebind_passive_terminals_and_keep_ids(self) -> None:
        _, drawn = connection_cases.attachments(tech("sky130A").pdk)
        plan = drawn.plan
        bank = plan.placement.passives("feedback")
        c = bank.device("C")
        changed = replace(c, contacts="right")
        edited_bank = bank.with_device(c, changed)
        edited = plan.with_placement(plan.placement.with_child(bank, edited_bank))
        self.assertEqual(plan.id_of(c), edited.id_of(changed))
        self.assertIs(edited_bank.joins[0][0].device, changed)
        anchor = next(
            a.anchor
            for a in edited.accesses
            if isinstance(a.anchor, PassiveTerminal) and a.anchor.device.name == "C"
        )
        assert isinstance(anchor, PassiveTerminal)
        self.assertIs(anchor.device, changed)
        self.assertEqual(to_proto(from_proto(to_proto(edited))), to_proto(edited))
        with self.assertRaises(PlanError):
            edited.id_of(c)
        with self.assertRaises(PlanError):
            edited_bank.with_device(c, changed)
        with self.assertRaises(PlanError):
            replace(bank, devices=(changed, bank.device("R")))

    def test_wrong_net_kind_orientation_and_ownership_fail(self) -> None:
        layout, drawn = connection_cases.attachments(tech("sky130A").pdk)
        plan = drawn.plan
        a = next(a for a in plan.accesses if isinstance(a.anchor, PassiveTerminal))
        assert isinstance(a.anchor, PassiveTerminal)
        wrong = plan.with_access(a, replace(a, anchor=a.anchor.device.terminal("b")))
        with self.assertRaisesRegex(LayoutError, "expected out"):
            Layout(layout.schematic, layout.pdk).plan(wrong)
        with self.assertRaises(PlanError):
            replace(a, balance="local_mate")
        with self.assertRaises(PlanError):
            replace(a, anchor=replace(a.anchor, device=plan_module.resistor("foreign")))
        bank = plan.placement.passives("feedback")
        with self.assertRaises(PlanError):
            bank.join(bank.device("R").terminal("a"), bank.device("C").terminal("b"))
        stored = to_proto(plan)
        cast("Any", stored.beside.children[1].passives.devices[0]).kind = 99
        with self.assertRaises(PlanError):
            from_proto(stored)

    def test_removed_cut_join_or_substrate_contact_cannot_hide_behind_bindings(
        self,
    ) -> None:
        for pdk in ("sky130A", "gf180mcuD"):
            layout, drawn = connection_cases.attachments(tech(pdk).pdk)
            layout.finish()
            frame = drawn.passives[0]
            for kind in ("via3", "tap", "join"):
                with self.subTest(pdk=pdk, kind=kind):
                    if kind == "join":
                        selected = frame.local.wires[-1].transformed(frame.transform)
                    elif kind == "tap":
                        part = frame.local.devices[-1]
                        selected = (
                            next(s for s in part.intrinsic.shapes if s.layer == "tap")
                            .transformed(part.transform)
                            .transformed(frame.transform)
                        )
                    else:
                        selected = next(
                            s for s in frame.local.wires if s.layer == kind
                        ).transformed(frame.transform)
                    damaged = Cell(layout.cell.name)
                    damaged.pins = list(layout.cell.pins)
                    damaged.shapes = [s for s in layout.cell.shapes if s != selected]
                    problems = connections.check(
                        layout.tech, damaged, drawn, layout.schematic.module
                    )
                    self.assertTrue(problems, kind)
                    self.assertTrue(any("missing" in p for p in problems), problems)

    def test_forged_landing_and_passive_attribution_fail(self) -> None:
        layout, drawn = connection_cases.attachments(tech("sky130A").pdk)
        layout.finish()
        frame = drawn.passives[0]
        first = frame.local.accesses[0]
        forged = replace(
            drawn,
            passives=(
                replace(
                    frame,
                    local=replace(
                        frame.local,
                        accesses=(first.moved(0, 1000), *frame.local.accesses[1:]),
                    ),
                ),
            ),
        )
        self.assertTrue(
            any(
                "bindings differ" in p
                for p in connections.check(
                    layout.tech, layout.cell, forged, layout.schematic.module
                )
            )
        )
        self.assertTrue(
            connections.check(
                layout.tech,
                layout.cell,
                replace(drawn, passives=()),
                layout.schematic.module,
            )
        )
        # Extra foreign tap geometry is still rejected by the row attribution check.
        damaged = Cell(layout.cell.name)
        damaged.pins = list(layout.cell.pins)
        damaged.shapes = list(layout.cell.shapes)
        tap = next(s for s in layout.cell.shapes if s.layer == "tap")
        damaged.shapes.append(Shape("tap", tap.rect.moved(100000, 0), tap.net))
        self.assertTrue(
            any(
                "row/frame binding" in p
                for p in frames.check(
                    layout.tech, damaged, layout.schematic.package, drawn
                )
            )
        )


if __name__ == "__main__":
    unittest.main()
