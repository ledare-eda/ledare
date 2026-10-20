"""The public single-stack graph: authoring, identity, edits and storage."""

from __future__ import annotations

import dataclasses
import unittest
from typing import Any, cast

from ic.ledare.layout.rows import drawing, generating, plan_pb2, testing
from ic.ledare.layout.rows import plan as plan_module
from ic.ledare.layout.rows.plan import (
    Plan,
    PlanError,
    RowsError,
    Stack,
    from_proto,
    group,
    row,
    stack,
    tap,
    to_proto,
)


def inverter() -> Stack:
    return stack(
        "driver",
        rows=(
            tap("vdd", name="supply"),
            group(
                name="devices",
                rows=(row("MP", name="pmos"), row("MN", name="nmos")),
            ),
            tap("vss", name="ground"),
        ),
    )


def completed() -> Plan:
    tech = testing.tech("sky130A")
    return generating.complete(
        tech,
        Plan(placement=inverter()),
        testing.inverter(tech.pdk),
        ("a", "y", "vdd", "vss"),
    )


class GraphTest(unittest.TestCase):
    def test_selectors_follow_annotations_and_return_owned_objects(self) -> None:
        pmos = row("MP", name="rows")
        supply = tap("vdd", name="tap")
        core = stack("core", rows=(supply, group(name="pair", rows=(pmos,))))
        self.assertIs(core.row("rows"), pmos)
        self.assertIs(core.tap("tap"), supply)
        self.assertEqual(core.index(pmos), 1)
        self.assertEqual(core.rows, (supply, core.group("pair")))
        with self.assertRaisesRegex(PlanError, "Taps, not Transistors"):
            core.row("tap")
        with self.assertRaisesRegex(PlanError, "stack 'core'.*available: 'rows'"):
            core.row("missing")

    def test_namespace_and_duplicate_placement_are_checked_at_construction(
        self,
    ) -> None:
        first = row("MP", name="load")
        with self.assertRaisesRegex(PlanError, "duplicate label 'load'"):
            stack(
                "core",
                rows=(first, group(name="pair", rows=(tap("vdd", name="load"),))),
            )
        with self.assertRaisesRegex(PlanError, "placed twice"):
            stack("core", rows=(first, first))
        with self.assertRaisesRegex(PlanError, "placed twice"):
            stack("core", rows=(first, dataclasses.replace(first, name="other")))
        # Independent helpers can reuse all their local labels.
        self.assertEqual(inverter(), inverter())

    def test_same_values_and_labels_do_not_make_references_interchangeable(
        self,
    ) -> None:
        core = inverter()
        foreign = inverter()
        self.assertEqual(core.row("pmos"), foreign.row("pmos"))
        with self.assertRaisesRegex(PlanError, "does not belong"):
            core.with_row(foreign.row("pmos"), sd="up")
        with self.assertRaisesRegex(PlanError, "does not belong"):
            core.with_group(foreign.group("devices"), columns="clear")
        with self.assertRaisesRegex(PlanError, "does not belong"):
            Plan(placement=core).id_of(foreign.row("pmos"))

    def test_terminal_anchor_keeps_the_selected_occurrence(self) -> None:
        upper = row("M1 M2 | M1 M2", name="upper")
        lower = row("M2 M1 | M2 M1", name="lower")
        core = stack("core", rows=(upper, lower))
        anchor = core.row("lower").terminal("M1", "d", segment="left")
        self.assertIs(anchor.row, lower)
        self.assertEqual(
            (anchor.device, anchor.pin, anchor.segment), ("M1", "d", "left")
        )
        with self.assertRaisesRegex(PlanError, "has no M3"):
            upper.terminal("M3", "g")
        with self.assertRaisesRegex(PlanError, "only a whole"):
            row("M1").terminal("M1", "g", segment="left")

    def test_completion_preserves_logical_ids_and_local_ownership(self) -> None:
        tech = testing.tech("sky130A")
        initial = Plan(placement=inverter())
        ready = generating.complete(
            tech,
            initial,
            testing.inverter(tech.pdk),
            ("a", "y", "vdd", "vss"),
        )
        self.assertEqual(ready.placement.name, "driver")
        self.assertEqual(ready.id_of(ready.placement), initial.id_of(initial.placement))
        self.assertEqual(
            ready.id_of(ready.placement.row("pmos")),
            initial.id_of(initial.placement.row("pmos")),
        )
        self.assertIsNone(initial.placement.row("pmos").sd)
        self.assertIsNotNone(ready.placement.row("pmos").sd)
        with self.assertRaisesRegex(PlanError, "does not belong"):
            ready.id_of(initial.placement.row("pmos"))
        self.assertIs(
            generating.complete(
                tech, ready, testing.inverter(tech.pdk), ("a", "y", "vdd", "vss")
            ),
            ready,
        )

    def test_edits_keep_ids_without_rebinding_old_references(self) -> None:
        original = completed()
        core = original.placement
        old = core.row("pmos")
        edited = original.with_placement(core.with_row(old, dummies=1))
        new = edited.placement.row("pmos")
        self.assertIsNot(old, new)
        self.assertEqual(original.id_of(old), edited.id_of(new))
        self.assertEqual(old.dummies, 0)
        self.assertEqual(new.dummies, 1)
        with self.assertRaisesRegex(PlanError, "does not belong"):
            edited.placement.with_row(old, dummies=2)
        with self.assertRaisesRegex(PlanError, "does not belong"):
            edited.id_of(old)

    def test_annotations_preserve_row_references_and_get_their_own_ids(self) -> None:
        first, last = row("MP", name="pmos"), row("MN", name="nmos")
        original = Plan(placement=stack("core", rows=(first, last)))
        grouped = original.with_placement(
            original.placement.group_rows("devices", first, last)
        )
        annotation = grouped.placement.group("devices")
        self.assertIs(grouped.placement.row("pmos"), first)
        self.assertEqual(grouped.id_of(first), original.id_of(first))
        self.assertGreater(grouped.id_of(annotation), original.id_of(last))
        cleared = grouped.with_placement(
            grouped.placement.with_group(annotation, columns="clear")
        )
        self.assertEqual(
            cleared.id_of(cleared.placement.group("devices")),
            grouped.id_of(annotation),
        )
        self.assertIs(cleared.placement.row("nmos"), last)
        with self.assertRaisesRegex(PlanError, "does not belong"):
            cleared.placement.with_group(annotation, columns="any")

    def test_insertions_renaming_and_removal_do_not_recycle_ids(self) -> None:
        original = completed()
        core = original.placement
        before = core.row("pmos")
        renamed = dataclasses.replace(before, name="load")
        annotation = dataclasses.replace(
            core.group("devices"),
            rows=(renamed, core.row("nmos")),
        )
        changed = original.with_placement(
            dataclasses.replace(
                core,
                rows=(core.tap("supply"), annotation, core.tap("ground")),
            )
        )
        self.assertEqual(changed.id_of(renamed), original.id_of(before))
        added = tap("vss", name="extra")
        inserted = changed.with_placement(
            dataclasses.replace(
                changed.placement,
                rows=(*changed.placement.rows, added),
            )
        )
        added_id = inserted.id_of(added)
        removed = inserted.with_placement(
            dataclasses.replace(
                inserted.placement,
                rows=inserted.placement.rows[:-1],
            )
        )
        restored = from_proto(to_proto(removed))
        fresh = tap("vss", name="fresh")
        later = restored.with_placement(
            dataclasses.replace(
                restored.placement,
                rows=(*restored.placement.rows, fresh),
            )
        )
        self.assertGreater(later.id_of(fresh), added_id)

    def test_storage_is_deterministic_and_restores_owned_references(self) -> None:
        first, second = completed(), completed()
        self.assertEqual(to_proto(first), to_proto(second))
        listed = eval(first.describe(), vars(plan_module))
        self.assertEqual(listed, first)
        self.assertEqual(to_proto(listed), to_proto(first))
        message = to_proto(first)
        self.assertEqual(message.placement.id, 1)
        self.assertEqual(message.placement.rows[0].id, 2)
        loaded = from_proto(plan_pb2.Plan.FromString(message.SerializeToString()))
        self.assertEqual(to_proto(loaded), message)
        selected = loaded.placement.row("pmos")
        self.assertIs(selected, loaded.placement.group("devices").rows[0])
        self.assertEqual(
            loaded.id_of(selected), first.id_of(first.placement.row("pmos"))
        )
        with self.assertRaisesRegex(PlanError, "does not belong"):
            loaded.id_of(first.placement.row("pmos"))

    def test_invalid_graph_ids_are_rejected(self) -> None:
        for field in ("missing", "duplicate", "next"):
            with self.subTest(field=field):
                message = to_proto(completed())
                if field == "missing":
                    message.placement.rows[0].id = 0
                elif field == "duplicate":
                    message.placement.rows[0].id = message.placement.id
                else:
                    message.next_id = 1
                with self.assertRaisesRegex(PlanError, "graph IDs"):
                    from_proto(message)
        with self.assertRaisesRegex(PlanError, "no placement"):
            from_proto(plan_pb2.Plan())

    def test_only_the_graph_is_a_public_storage_format(self) -> None:
        with self.assertRaisesRegex(PlanError, "expected Plan"):
            to_proto(cast(Any, completed().placement))
        with self.assertRaisesRegex(PlanError, "expected ledare.Plan"):
            from_proto(cast(Any, plan_pb2.Stack()))

    def test_completion_does_not_discard_partial_routing(self) -> None:
        tech = testing.tech("sky130A")
        ready = completed()
        partial = ready.with_placement(
            dataclasses.replace(ready.placement, channels=())
        )
        with self.assertRaisesRegex(RowsError, "partial local routing"):
            generating.complete(
                tech, partial, testing.inverter(tech.pdk), ("a", "y", "vdd", "vss")
            )

    def test_round_trip_and_equivalent_regeneration_preserve_geometry(self) -> None:
        for pdk in testing.PDKS:
            with self.subTest(pdk=pdk):
                tech = testing.tech(pdk)
                devices = testing.inverter(tech.pdk)
                ports = ("a", "y", "vdd", "vss")
                ready = generating.complete(
                    tech, Plan(placement=inverter()), devices, ports
                )
                before = drawing.draw(tech, ready, devices, ports)
                loaded = from_proto(to_proto(ready))
                after = drawing.draw(tech, loaded, devices, ports)
                self.assertIs(after.plan, loaded)
                self.assertEqual(before.shapes, after.shapes)
                self.assertEqual(before.pins, after.pins)
                self.assertEqual(before.bbox, after.bbox)


if __name__ == "__main__":
    unittest.main()
