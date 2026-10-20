"""Composition, graph storage and independent physical checks."""

import unittest
from dataclasses import replace
from typing import Any, cast

from ic.ledare.layout import composition_cases, frames
from ic.ledare.layout.cell import Cell
from ic.ledare.layout.geometry import Rect, Transform
from ic.ledare.layout.layout import Layout, LayoutError, PlanError, beside
from ic.ledare.layout.rows import plan as plan_module
from ic.ledare.layout.rows.plan import Plan, TapCoverage, Taps, from_proto, to_proto
from ic.ledare.layout.rows.testing import tech


class CompositionTest(unittest.TestCase):
    def test_unequal_frames_on_both_pdks(self) -> None:
        for pdk in ("sky130A", "gf180mcuD"):
            for align in ("bottom", "top"):
                with self.subTest(pdk=pdk, align=align):
                    layout, drawn = composition_cases.unequal(
                        tech(pdk).pdk, align=align
                    )
                    left, right = drawn.stacks
                    self.assertNotEqual(left.bbox.height, right.bbox.height)
                    self.assertNotEqual(left.bbox.width, right.bbox.width)
                    self.assertLessEqual(left.bbox.x1, right.bbox.x0)
                    self.assertNotEqual(left.transform.x, right.transform.x)
                    self.assertEqual(len(drawn.plan.regions), 4)
                    self.assertEqual(len(drawn.plan.coverage), 6)
                    self.assertEqual(
                        to_proto(from_proto(to_proto(drawn.plan))), to_proto(drawn.plan)
                    )
                    self.assertEqual(
                        frames.check(
                            layout.tech, layout.cell, layout.schematic.package, drawn
                        ),
                        [],
                    )
                    layout.finish()

    def test_duplicate_frames_and_stale_refs_fail(self) -> None:
        layout, drawn = composition_cases.unequal(tech("sky130A").pdk)
        left, right = (f.stack for f in drawn.stacks)
        with self.assertRaisesRegex(PlanError, "more than once"):
            beside("bad", left, replace(left, name="another"))
        self.assertIs(drawn.stack(left), drawn.stacks[0])
        with self.assertRaisesRegex(ValueError, "does not belong"):
            drawn.stack(replace(left))
        changed = left.with_row(left.row("p0"), sd="up")
        edited = drawn.plan.with_placement(
            drawn.plan.placement.with_child(left, changed)
        )
        self.assertEqual(edited.id_of(changed), drawn.plan.id_of(left))
        self.assertTrue(
            any(m is changed.row("p0") for r in edited.regions for m in r.members)
        )
        with self.assertRaisesRegex(PlanError, "does not belong"):
            edited.id_of(left.row("p0"))

    def test_nested_frames(self) -> None:
        layout, drawn = composition_cases.unequal(tech("sky130A").pdk, nested=True)
        self.assertEqual(len(drawn.stacks), 3)
        self.assertEqual(
            to_proto(from_proto(to_proto(drawn.plan))), to_proto(drawn.plan)
        )
        layout.finish()

    def test_device_allocation_is_module_wide(self) -> None:
        for pdk in ("sky130A", "gf180mcuD"):
            layout, drawn = composition_cases.split_pair(tech(pdk).pdk)
            self.assertEqual(drawn.fingers, {"ML": 4, "MR": 4})
            for frame in drawn.stacks:
                self.assertEqual(frame.local.fingers, {"ML": 2, "MR": 2})
            layout.finish()
            first = drawn.stacks[0].stack
            extra = replace(first.row("pair"), name="extra", _identity=object())
            partial = replace(
                first,
                rows=(extra, *first.rows),
                channels=(),
                ports=(),
                columns=(),
                crossings=(),
                twins=(),
            )
            bad = drawn.plan.placement.with_child(first, partial)
            with self.assertRaisesRegex(
                LayoutError, "4 fingers.*3 places in the module"
            ):
                Layout(layout.schematic, layout.pdk).plan(bad)

    def test_body_membership_and_service_are_binding(self) -> None:
        layout, drawn = composition_cases.unequal(tech("sky130A").pdk)
        plan = drawn.plan
        a, b = drawn.stacks[0].stack, drawn.stacks[1].stack
        with self.assertRaisesRegex(LayoutError, "body regions must cover"):
            Layout(layout.schematic, layout.pdk).rows(
                replace(plan, regions=plan.regions[:1])
            )
        with self.assertRaisesRegex(LayoutError, "tap coverage must serve every"):
            Layout(layout.schematic, layout.pdk).rows(
                replace(plan, coverage=plan.coverage[:1])
            )
        foreign_tap = TapCoverage(a.row("n0"), (b.tap("ground"),))
        cover = tuple(foreign_tap if c.row is a.row("n0") else c for c in plan.coverage)
        with self.assertRaisesRegex(LayoutError, "own region"):
            Layout(layout.schematic, layout.pdk).rows(replace(plan, coverage=cover))
        with self.assertRaisesRegex(PlanError, "foreign or stale"):
            replace(
                plan, coverage=(TapCoverage(replace(a.row("n0")), (a.tap("ground"),)),)
            )
        changed = replace(plan.regions[0], bulk="another")
        with self.assertRaisesRegex(LayoutError, "body region must match"):
            Layout(layout.schematic, layout.pdk).plan(
                replace(plan, regions=(changed, *plan.regions[1:]))
            )

    def test_storage_rejects_foreign_wrong_kind_and_duplicate_ids(self) -> None:
        _, drawn = composition_cases.unequal(tech("sky130A").pdk)
        for kind in ("missing", "wrong_kind", "duplicate", "alignment", "region_kind"):
            message = to_proto(drawn.plan)
            if kind == "missing":
                message.coverage[0].row = message.next_id + 5
            elif kind == "wrong_kind":
                message.coverage[0].row = message.beside.id
            elif kind == "duplicate":
                message.regions[0].id = message.beside.id
            elif kind == "alignment":
                cast(Any, message.beside).align = 100
            else:
                cast(Any, message.regions[0]).kind = 100
            with self.subTest(kind=kind), self.assertRaises(PlanError):
                from_proto(message)

    def test_description_keeps_body_choices(self) -> None:
        _, drawn = composition_cases.unequal(tech("sky130A").pdk)
        for regions in ((), drawn.plan.regions):
            for coverage in ((), drawn.plan.coverage):
                with self.subTest(regions=bool(regions), coverage=bool(coverage)):
                    plan = Plan(
                        placement=drawn.plan.placement,
                        regions=regions,
                        coverage=coverage,
                    )
                    described = eval(plan.describe(), vars(plan_module))
                    self.assertEqual(to_proto(described), to_proto(plan))

    def test_storage_rejects_unknown_fields_at_each_composition_level(self) -> None:
        _, drawn = composition_cases.unequal(tech("sky130A").pdk, nested=True)
        for kind in (
            "beside",
            "stack_child",
            "beside_child",
            "nested_beside",
            "nested_child",
            "region",
            "coverage",
        ):
            message = to_proto(drawn.plan)
            nested = message.beside.children[1].beside
            target = {
                "beside": message.beside,
                "stack_child": message.beside.children[0],
                "beside_child": message.beside.children[1],
                "nested_beside": nested,
                "nested_child": nested.children[0],
                "region": message.regions[0],
                "coverage": message.coverage[0],
            }[kind]
            # Binary protobuf retains fields that its descriptor does not know.
            # Reading any of these must fail instead of dropping the choice.
            target.MergeFromString(b"\xa0\x06\x01")  # unknown field 100 = 1
            with (
                self.subTest(kind=kind),
                self.assertRaisesRegex(PlanError, "has field 100"),
            ):
                from_proto(message)

    def test_actual_geometry_cannot_be_certified_by_bad_metadata(self) -> None:
        layout, drawn = composition_cases.unequal(tech("sky130A").pdk)
        left, right = drawn.stacks
        shifted = replace(drawn, stacks=(left, right.moved(500, 0)))
        wrong = frames.check(
            layout.tech, layout.cell, layout.schematic.package, shifted
        )
        self.assertTrue(wrong, "a wrong local axis must fail")
        duplicated = replace(left.local, rows=(*left.local.rows, left.local.rows[1]))
        overlapping = replace(drawn, stacks=(replace(left, local=duplicated), right))
        wrong = frames.check(
            layout.tech, layout.cell, layout.schematic.package, overlapping
        )
        self.assertTrue(any("exactly once" in p for p in wrong), wrong)

    def test_rows_cannot_claim_the_same_physical_band(self) -> None:
        layout, drawn = composition_cases.unequal(tech("sky130A").pdk)
        left, right = drawn.stacks
        rows = right.local.rows
        changed = replace(rows[2], active=rows[1].active)
        overlap = replace(right.local, rows=(*rows[:2], changed, *rows[3:]))
        wrong = frames.check(
            layout.tech,
            layout.cell,
            layout.schematic.package,
            replace(drawn, stacks=(left, replace(right, local=overlap))),
        )
        self.assertTrue(any("overlap" in p for p in wrong), wrong)

    def test_body_membership_cannot_be_certified_by_row_kind_metadata(self) -> None:
        for pdk in ("sky130A", "gf180mcuD"):
            layout, drawn = composition_cases.split_pair(tech(pdk).pdk)
            cell = Cell(layout.cell.name)
            for shape in layout.cell.shapes:
                cell.add(shape.layer, shape.rect, shape.net)
            for frame in drawn.stacks:
                box = Rect.bounding(
                    frame.transform.rect(r.active) for r in frame.local.rows
                )
                cell.add("nwell", box.grown(100))
            forged = replace(
                drawn,
                stacks=tuple(
                    replace(
                        frame,
                        local=replace(
                            frame.local,
                            rows=tuple(
                                replace(
                                    r,
                                    kind="ntap" if isinstance(r.row, Taps) else "pmos",
                                )
                                for r in frame.local.rows
                            ),
                        ),
                    )
                    for frame in drawn.stacks
                ),
            )
            for claim in (drawn, forged):
                with self.subTest(pdk=pdk, forged=claim is forged):
                    wrong = frames.check(
                        layout.tech, cell, layout.schematic.package, claim
                    )
                    self.assertTrue(
                        any("declared body region" in p for p in wrong), wrong
                    )

    def test_serialized_choices_draw_identically_and_complete_idempotently(
        self,
    ) -> None:
        layout, drawn = composition_cases.unequal(tech("sky130A").pdk)
        plan = from_proto(to_proto(drawn.plan))
        other = Layout(layout.schematic, layout.pdk)
        completed = other.plan(plan)
        self.assertEqual(to_proto(completed), to_proto(plan))
        again = other.rows(plan)
        self.assertEqual(again.shapes, drawn.shapes)
        self.assertEqual(again.pins, drawn.pins)
        self.assertEqual(again.fingers, drawn.fingers)

    def test_missing_finger_tap_and_contact_and_joined_wells_fail(self) -> None:
        layout, drawn = composition_cases.unequal(tech("sky130A").pdk)
        for kind in ("finger", "tap", "contacts", "well_bridge"):
            cell = Cell(layout.cell.name)
            removed = False
            for s in layout.cell.shapes:
                omit = (
                    (kind == "finger" and s.layer == "diff" and not s.net)
                    or (kind == "tap" and s.layer == "tap")
                ) and not removed
                if kind == "contacts" and s.layer == "contact" and s.net == "vss":
                    omit = True
                removed |= omit
                if not omit:
                    cell.add(s.layer, s.rect, s.net)
            if kind == "well_bridge":
                box = Rect.bounding(s.rect for s in cell.shapes if s.layer == "nwell")
                cell.add("nwell", box)
            wrong = frames.check(layout.tech, cell, layout.schematic.package, drawn)
            with self.subTest(kind=kind):
                self.assertTrue(wrong)

    def test_translation_preserves_checks(self) -> None:
        layout, drawn = composition_cases.unequal(tech("sky130A").pdk)
        transform = Transform(20000, -10000)
        cell = Cell(layout.cell.name)
        for s in layout.cell.shapes:
            moved = s.transformed(transform)
            cell.add(moved.layer, moved.rect, moved.net)
        translated = replace(
            drawn,
            stacks=tuple(f.moved(transform.x, transform.y) for f in drawn.stacks),
            bbox=transform.rect(drawn.bbox),
            shapes=tuple(s.transformed(transform) for s in drawn.shapes),
            pins=tuple(p.transformed(transform) for p in drawn.pins),
        )
        self.assertEqual(
            frames.check(layout.tech, cell, layout.schematic.package, translated), []
        )


if __name__ == "__main__":
    unittest.main()
