"""Native geometry, spacing and validation independent of automatic routing."""

from __future__ import annotations

import dataclasses
import math
import unittest
from unittest import mock

from ic.ledare.layout.rows import native, testing
from ic.ledare.layout.rows.declarations import RowsError, Transistors, row, tap
from ic.ledare.layout.signoff import taps as distance


class NativeTest(unittest.TestCase):
    def test_inverter_body_geometry_and_explicit_gaps(self) -> None:
        for pdk in testing.PDKS:
            with self.subTest(pdk=pdk):
                tech = testing.tech(pdk)
                declarations = (
                    tap("vdd", name="power"),
                    row("MP", name="pmos", sd="down", dummies=1),
                    row("MN", name="nmos", sd="up", dummies=1),
                    tap("vss", name="ground"),
                )
                gaps = (1001, 2003, 3007)
                result = native.place(
                    tech, declarations, testing.inverter(tech.pdk), gaps=gaps
                )
                self.assertEqual(result.fingers, {"MP": 1, "MN": 1})
                self.assertEqual(sum(d.fingers for d in result.dummies), 4)
                for upper, lower, gap in zip(result.rows, result.rows[1:], gaps):
                    self.assertGreaterEqual(upper.envelope.y0 - lower.envelope.y1, gap)
                wells = [s.rect for s in result.shapes if s.layer == "nwell"]
                self.assertEqual(len(wells), 1)
                self.assertTrue(wells[0].contains(result.row(declarations[1]).active))
                self.assertFalse(wells[0].overlaps(result.row(declarations[2]).active))
                for r in result.rows:
                    contacts = (*r.contacts, *((r.rail,) if r.rail else ()))
                    for c in contacts:
                        self.assertTrue(c.region.contains(c.shape.rect), c)
                        self.assertTrue(
                            any(
                                s.layer == c.shape.layer
                                and s.net == c.shape.net
                                and s.rect.contains(c.shape.rect)
                                for s in result.shapes
                            ),
                            c,
                        )
                        self.assertEqual(result.pins[c.name], c.shape)
                for r, up in ((result.rows[1], False), (result.rows[2], True)):
                    for c in r.contacts:
                        self.assertEqual(c.up, up if c.kind == "sd" else not up)
                with self.assertRaisesRegex(RowsError, "does not belong"):
                    result.row(dataclasses.replace(declarations[0]))

    def test_what_moves_with_each_row(self) -> None:
        # Each pin, object and shape of a row is named by it, with the
        # offset that the row was moved up by, the bottom row's 0; the
        # implants and wells, which span rows, by none. Each transistor row
        # may move as far from the tap that holds it alone as keeps its
        # diffusion's furthest point within its latch-up distance of the
        # tap's contacts, less the measure's tolerance.
        for pdk in testing.PDKS:
            with self.subTest(pdk=pdk):
                tech = testing.tech(pdk)
                declarations = (
                    tap("vdd", name="power"),
                    row("MP", name="pmos", sd="down"),
                    row("MN", name="nmos", sd="up"),
                    tap("vss", name="ground"),
                )
                result = native.place(
                    tech, declarations, testing.inverter(tech.pdk), gaps=(0, 500, 0)
                )
                power, pmos, nmos, ground = result.rows
                self.assertEqual(ground.offset, 0)
                self.assertLess(nmos.offset, pmos.offset)
                for r in result.rows:
                    name = r.declaration.name
                    for c in (*r.contacts, *((r.rail,) if r.rail else ())):
                        self.assertEqual(result.anchors[c.name], name)
                        self.assertEqual(result.anchors[c.obstacle], name)
                    self.assertEqual(result.anchors[r.obstacle], name)
                self.assertEqual(set(result.objects) - set(result.anchors), set())
                implants = [
                    s for s in result.shapes if s.layer in ("nwell", "nplus", "pplus")
                ]
                self.assertTrue(implants)
                self.assertEqual(set(result.shapes) - set(result.owners), set(implants))
                # The furthest point of each row's diffusion from the
                # contacts of the tap row beside it alone, as the sign-off
                # check measures it, and what is left of its latch-up
                # distance at its space to an n-well, less the tolerance by
                # which the check may measure the rows placed again above
                # their furthest point.
                drawn = distance.Drawing.of(result.shapes)
                spaces = distance.Distances(drawn)
                by_name = {r.declaration.name: r for r in result.rows}
                expected = []
                for r, t, lower, upper in (
                    (nmos, ground, "ground", "nmos"),
                    (pmos, power, "pmos", "power"),
                ):
                    alone = distance.Distances(
                        distance.Drawing(
                            drawn.wells,
                            tuple(c for c in drawn.contacts if t.active.contains(c)),
                            drawn.ncomp,
                        )
                    )
                    far = alone.furthest(r.active).distance
                    limit, _, _ = distance.limit(tech, spaces, r.active, "core")
                    slack = math.floor(limit - distance.TOLERANCE_NM - far)
                    expected.append(
                        native.Reach(
                            lower,
                            upper,
                            by_name[upper].offset - by_name[lower].offset + slack,
                            f"row {r.declaration.name} within {tech.name}'s "
                            f"latch-up distance, {limit / 1000:g} um, of tap row "
                            f"{t.declaration.name}: {lower} and {upper} at most "
                            f"{slack / 1000:g} um further apart than placed",
                        )
                    )
                self.assertEqual(result.reaches, tuple(expected))

    def test_gaps_at_least_a_value_place_as_that_value(self) -> None:
        # at_least(n) and auto place the rows as n and 0 do, and say which
        # gaps a lowering may widen; the description gives the gaps as
        # placed and as stated, where some may widen.
        tech = testing.tech("gf180mcuD")
        declarations = (
            tap("vdd", name="power"),
            row("MP", name="pmos", sd="down"),
            row("MN", name="nmos", sd="up"),
            tap("vss", name="ground"),
        )
        devices = testing.inverter(tech.pdk)
        pinned = native.place(tech, declarations, devices, gaps=(0, 500, 0))
        free = native.place(
            tech, declarations, devices, gaps=(native.auto, native.at_least(500), 0)
        )
        self.assertEqual(free.shapes, pinned.shapes)
        self.assertEqual(pinned.stated, (0, 500, 0))
        self.assertEqual(pinned.free, (False, False, False))
        self.assertEqual(free.free, (True, True, False))
        self.assertIn("minimum gaps (nm): (0, 500, 0)", pinned.description)
        gaps = tuple(
            upper.envelope.y0 - lower.envelope.y1
            for upper, lower in zip(free.rows, free.rows[1:], strict=False)
        )
        self.assertIn(
            f"gaps (nm): {gaps}, stated as (auto, at_least(500), 0)", free.description
        )
        for wrong in (-1, True):
            with (
                self.subTest(wrong=wrong),
                self.assertRaisesRegex(RowsError, "nonnegative integer nanometres"),
            ):
                native.at_least(wrong)

    def test_mirrored_rows_split_fingers_and_expose_dummy_gates(self) -> None:
        for pdk in testing.PDKS:
            tech = testing.tech(pdk)
            pair = row("M1 | M2", name="pair", sd="up", dummies=1)
            tail = row("M0 | M0", name="tail", sd="down")
            result = native.place(
                tech, (pair, tail, tap("vss", name="ground")), testing.pair(tech.pdk)
            )
            self.assertEqual(result.fingers, {"M0": 2, "M1": 2, "M2": 2})
            self.assertEqual(len(result.row(pair).sources("vss", kind="gate")), 2)
            self.assertEqual(sum(d.fingers for d in result.dummies), 2)
            for r in result.rows:
                xs = [c.shape.rect.cx for c in r.contacts]
                self.assertEqual(xs, sorted(xs))

    def test_taps_span_the_transistor_rows(self) -> None:
        # A mirrored row of one 1 um finger each side is narrower than the
        # 1 um placeholder taps, from x = 0, that the rows are built with:
        # the taps span the row's diffusion, as far left of the axis as
        # right of it, not the placeholders'.
        for pdk in testing.PDKS:
            with self.subTest(pdk=pdk):
                tech = testing.tech(pdk)
                devices = testing.nmos(
                    tech.pdk, ("M1", "q", "qb", "vss", 1), ("M2", "qb", "q", "vss", 1)
                )
                latch = row("M1 | M2", name="latch", sd="up")
                result = native.place(
                    tech,
                    (tap("vss", name="top"), latch, tap("vss", name="bottom")),
                    devices,
                )
                active = result.row(latch).active
                self.assertLess(active.x1, 1000)
                for r in (result.rows[0], result.rows[2]):
                    assert r.rail is not None
                    rail = r.rail.shape.rect
                    self.assertEqual(rail.x0 + rail.x1, active.x0 + active.x1)

    def test_a_rows_bound_stands_for_the_rows_own_layers(self) -> None:
        # Its diffusion, poly, contacts and metal: what the row's shapes
        # conduct on or join, not its well and implants. The other objects,
        # rails and contacts' supports, stand for every layer.
        for pdk in testing.PDKS:
            with self.subTest(pdk=pdk):
                tech = testing.tech(pdk)
                declarations = (
                    tap("vdd", name="power"),
                    row("MP", name="pmos", sd="down"),
                    row("MN", name="nmos", sd="up"),
                    tap("vss", name="ground"),
                )
                result = native.place(tech, declarations, testing.inverter(tech.pdk))
                self.assertEqual(
                    set(result.object_layers), {f"row.{d.name}" for d in declarations}
                )
                for d in declarations:
                    layers = set(result.object_layers[f"row.{d.name}"])
                    self.assertIn("m1", layers)
                    self.assertIn("contact", layers)
                    self.assertFalse(layers & {"nwell", "nplus", "pplus", "m2"})
                    self.assertTrue(
                        all(tech.is_conductor(x) or tech.is_cut(x) for x in layers)
                    )
                for name in ("row.pmos", "row.nmos"):
                    self.assertTrue({"diff", "poly"} <= set(result.object_layers[name]))

    def test_reject_invalid_placement_before_building(self) -> None:
        tech = testing.tech("gf180mcuD")
        devices = testing.mirror(tech.pdk)
        transistors = row("M1 M2", name="mirror", sd="down")
        ground = tap("vss", name="ground")
        for declarations, gaps, message in (
            ((), (), "no row has transistors"),
            ((row("M1 M2", sd="down"), ground), (), "requires each row"),
            (
                (Transistors(("M1", "M2"), sd=None, name="mirror"), ground),
                (),
                "requires sd",
            ),
            ((transistors, tap("vss", name="mirror")), (), "repeats row name"),
            ((transistors,), (), "tap"),
            ((transistors, ground), (0, 0), "one gap"),
            ((transistors, ground), (-1,), "nonnegative integer"),
            ((transistors, ground), (True,), "nonnegative integer"),
            ((transistors, ground), (1_000_000,), "nearest.*tap"),
            ((row("missing", name="bad", sd="up"), ground), (), "not a MOSFET"),
            ((row("M1 M1", name="bad", sd="up"), ground), (), "can't be split"),
        ):
            with self.subTest(declarations=declarations, gaps=gaps):
                with self.assertRaisesRegex(RowsError, message):
                    native.place(tech, declarations, devices, gaps=gaps)


class RailWidthTest(unittest.TestCase):
    def test_declared_rail_widths_preserve_geometry_and_reconstruction(self) -> None:
        for pdk in testing.PDKS:
            tech = testing.tech(pdk)
            devices = testing.inverter(tech.pdk)
            for width in (None, 900, 1100, 2400):
                for matched in ((), ("MP", "MN")):
                    with self.subTest(pdk=pdk, width=width, matched=matched):
                        rows = (
                            tap("vdd", name="power", rail_width=width),
                            row("MP", name="pmos", sd="down"),
                            row("MN", name="nmos", sd="up"),
                            tap("vss", name="ground", rail_width=width),
                        )
                        legacy_rows = tuple(
                            dataclasses.replace(r, rail_width=None)
                            if isinstance(r, native.Taps)
                            else r
                            for r in rows
                        )
                        legacy = native.place(
                            tech,
                            legacy_rows,
                            devices,
                            matched=matched,
                            rail_widths=(
                                {"power": width, "ground": width}
                                if width is not None
                                else {}
                            ),
                        )
                        placed = native.place(tech, rows, devices, matched=matched)
                        self.assertEqual(placed.shapes, legacy.shapes)
                        self.assertFalse(placed.rail_widths)
                        for r in (placed.rows[0], placed.rows[-1]):
                            assert r.rail is not None
                            height = r.rail.shape.rect.height
                            self.assertEqual(height % (2 * tech.grid), 0)
                            if width is not None:
                                self.assertGreaterEqual(height, width)
                        widened = native.place(
                            tech,
                            [r.declaration for r in placed.rows],
                            devices,
                            gaps=(500, 1000, 500),
                            stated=placed.stated,
                            matched=matched,
                        )
                        old_widened = native.place(
                            tech,
                            legacy_rows,
                            devices,
                            gaps=(500, 1000, 500),
                            stated=legacy.stated,
                            matched=matched,
                            rail_widths=legacy.rail_widths,
                        )
                        self.assertEqual(widened.shapes, old_widened.shapes)
                        self.assertEqual(widened.free, (True, True, True))

    def test_one_width_per_tap(self) -> None:
        tech = testing.tech("gf180mcuD")
        rows = (
            row("M1 M2", name="mirror", sd="down"),
            tap("vss", name="ground", rail_width=900),
        )
        for width in (900, 1100):
            with self.subTest(width=width):
                with self.assertRaisesRegex(RowsError, "state a tap row's width once"):
                    native.place(
                        tech,
                        rows,
                        testing.mirror(tech.pdk),
                        rail_widths={"ground": width},
                    )

    def test_declared_width_keeps_minimum_and_grid_errors(self) -> None:
        for pdk in testing.PDKS:
            tech = testing.tech(pdk)
            devices = testing.mirror(tech.pdk)
            for width in (1, 901, 2401):
                with self.subTest(pdk=pdk, width=width):
                    rows = (
                        row("M1 M2", name="mirror", sd="down"),
                        tap("vss", name="ground", rail_width=width),
                    )
                    with self.assertRaises(RowsError) as declared:
                        native.place(tech, rows, devices)
                    with self.assertRaises(RowsError) as legacy:
                        native.place(
                            tech,
                            (rows[0], tap("vss", name="ground")),
                            devices,
                            rail_widths={"ground": width},
                        )
                    self.assertEqual(str(declared.exception), str(legacy.exception))
                    self.assertIn("a rail_width of", str(declared.exception))

    def test_a_matched_net_s_rail_grows_only_as_far_as_its_first_vias_need(
        self,
    ) -> None:
        """On gf180mcuD a tap's rail on a matched group's net holds as many
        rows of a first via1's cuts at the figure as of another's: the least,
        0.38 um, grows to 0.50 um for one, a stated 0.9 um to 1.02 um for
        two, and 1.1 um, which holds two already, stays; others stay as
        stated, and sky130A, which holds no figure, never grows them."""
        tech = testing.tech("gf180mcuD")
        for stated, matched, drawn in (
            (0, True, 500),
            (900, True, 1020),
            (1100, True, 1100),
            (0, False, 0),
            (900, False, 900),
        ):
            with self.subTest(stated=stated, matched=matched):
                self.assertEqual(native._rail_width(tech, stated, matched), drawn)
        self.assertEqual(native._rail_width(testing.tech("sky130A"), 0, True), 0)


class TapDescriptionTest(unittest.TestCase):
    def test_description_reuses_checked_distances_at_actual_gaps(self) -> None:
        for pdk in testing.PDKS:
            tech = testing.tech(pdk)
            rows = (
                tap("vdd", name="power"),
                row("MP", name="pmos", sd="down"),
                row("MN", name="nmos", sd="up"),
                tap("vss", name="ground"),
            )
            devices = testing.inverter(tech.pdk)
            original = native.place(tech, rows, devices)
            with mock.patch.object(
                native, "check_distances", wraps=native.check_distances
            ) as checked:
                widened = native.place(
                    tech, rows, devices, gaps=(1000, 0, 1000), stated=original.stated
                )
                self.assertEqual(checked.call_count, 1)
                for i, name in ((1, "power"), (2, "ground")):
                    before = original.rows[i].tap_distance
                    after = widened.rows[i].tap_distance
                    assert before is not None and after is not None
                    self.assertGreater(
                        after.furthest.distance, before.furthest.distance
                    )
                    self.assertEqual(after.taps, (name,))
                    self.assertIn(after.describe(), widened.description)
                    self.assertIn("furthest point (", after.describe())
                    self.assertIn(f"limit {after.limit / 1000:g} um", after.describe())
                    self.assertEqual(checked.call_count, 1)
                self.assertIsNone(widened.rows[0].tap_distance)
                self.assertIsNone(widened.rows[-1].tap_distance)


if __name__ == "__main__":
    unittest.main()
