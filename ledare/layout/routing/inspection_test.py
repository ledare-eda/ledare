# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Geometry evidence is union-aware, scoped, intent-selected and nonmutating."""

import unittest
from copy import deepcopy
from dataclasses import replace
from itertools import product

from ledare import units
from ledare.layout.cell import Shape
from ledare.layout.errors import LayoutError
from ledare.layout.geometry import Rect
from ledare.layout.routing import inspection_pb2
from ledare.layout.routing.inspection import Frame, describe, difference, inspect
from ledare.layout.routing.lowering import lowering_pb2
from ledare.layout.routing.lowering.results import Drawn
from ledare.layout.rows import placed_pb2
from ledare.pdk import testing as pdk_testing
from ledare.schematic.intents import ParasiticSymmetry, Symmetric
from ledare.schematic.schematic import Block, Netlist, ground, inout


def block() -> Block:
    n = Netlist()
    resistor = (
        pdk_testing.load("gf180mcuD")
        .resistor_class("poly_high")
        .resistor(l=units.um(6))
    )
    for name, net in (("R1", "a"), ("R2", "b")):
        n.add(name, resistor, a=net, b="vss", body="vss")
    n.add_intents(Symmetric(("R1", "R2")), ParasiticSymmetry())
    return n.build("inspection", [inout("a"), inout("b"), ground("vss")])


def drawn(*shapes: tuple[str, Shape]) -> Drawn:
    """What a lowering drew of `shapes`, each with its owner, as the
    lowering's `Drawn` holds it, as the drawing program writes it
    (``--drawn``)."""
    return Drawn((), shapes, 0)


class InspectionTest(unittest.TestCase):
    def test_boolean_geometry_matches_independent_grid_oracle(self) -> None:
        rects = [Rect(-2, -1, 2, 2), Rect(0, 0, 3, 3), Rect(2, -2, 4, 1)]
        for mask in product((False, True), repeat=6):
            a = [r for r, enabled in zip(rects, mask[:3]) if enabled]
            b = [r for r, enabled in zip(rects, mask[3:]) if enabled]
            result = difference(a, b)
            expected = {
                (x, y)
                for x in range(-2, 4)
                for y in range(-2, 3)
                if any(r.x0 <= x < r.x1 and r.y0 <= y < r.y1 for r in a)
                and not any(r.x0 <= x < r.x1 and r.y0 <= y < r.y1 for r in b)
            }
            actual = [
                (x, y)
                for r in result
                for x in range(r.x0, r.x1)
                for y in range(r.y0, r.y1)
            ]
            self.assertEqual(set(actual), expected)
            self.assertEqual(len(actual), len(expected), "cover must not double count")

    def test_splitting_and_duplicate_pads_do_not_invent_differences(self) -> None:
        a = Shape("m2", Rect(-10, 0, -8, 10), "a")
        source = drawn(
            ("a", a),
            ("b.lower", Shape("m2", Rect(8, 0, 10, 5), "b")),
            ("b.upper", Shape("m2", Rect(8, 5, 10, 10), "b")),
            ("b.pad", Shape("m2", Rect(8, 4, 10, 6), "b")),
        )
        result = inspect(
            block(),
            source,
            (),
            net="a",
            frame=Frame("mirror_x", 0, 0),
            layers=("m2",),
            radius_nm=1,
        )
        self.assertFalse(any(c.differences for c in result.comparisons))
        self.assertEqual(result.comparisons[0].area_nm2, 20)
        self.assertEqual(result.comparisons[0].counterpart_area_nm2, 20)
        self.assertEqual(result.counterpart, "b")

    def test_equal_routes_can_have_unequal_surroundings(self) -> None:
        source = drawn(
            ("a", Shape("m2", Rect(-10, 0, -8, 10), "a")),
            ("b", Shape("m2", Rect(8, 0, 10, 10), "b")),
            ("supply", Shape("m3", Rect(-12, -100, -11, 100), "vss")),
            ("far", Shape("m3", Rect(-100, 0, -90, 10), "vss")),
            ("unknown", Shape("m3", Rect(-11, 0, -10, 10), "unmapped")),
        )
        schematic = block()
        original = deepcopy(schematic.package)
        result = inspect(
            schematic,
            source,
            (),
            net="a",
            frame=Frame("mirror_x", 0, 0),
            layers=("m2", "m3"),
            radius_nm=3,
        )
        self.assertEqual(schematic.package, original)
        self.assertFalse(result.comparisons[0].differences)
        c = next(c for c in result.comparisons if c.net == "vss")
        self.assertEqual(c.role, inspection_pb2.Comparison.ENVIRONMENT)
        self.assertEqual(c.area_nm2, 16, "clip long neighbors to observation window")
        self.assertEqual(c.counterpart_area_nm2, 0)
        self.assertEqual(list(c.differences[0].owners), ["supply"])
        self.assertEqual(list(result.unmapped_nets), ["unmapped"])
        # The pair is named as a reference joins a set's members, a + b,
        # where "/" would read as a path; a net that is its own
        # counterpart, vss, by its one name.
        lines = describe(result).split("\n")
        self.assertEqual(lines[0], "a+b: mirror_x, radius 3 nm")
        self.assertTrue(
            any(line.startswith("  nearby vss m3: ") for line in lines), lines
        )
        self.assertFalse(any("/" in line for line in lines), lines)
        self.assertEqual(
            result,
            inspect(
                schematic,
                drawn(*reversed(source.shapes)),
                (),
                net="a",
                frame=Frame("mirror_x", 0, 0),
                layers=("m3", "m2"),
                radius_nm=3,
            ),
        )

    def test_only_the_lowerings_drawn_is_inspected(self) -> None:
        # Any other drawing than the lowering's `Drawn` refused, naming it:
        # its message as the drawing program writes it, not decoded
        # (``--drawn``), as the Python lowering's `DrawnGraph` is.
        with self.assertRaisesRegex(
            TypeError, r"\(DrawnLayout.lowered\), not a Drawn$"
        ):
            inspect(
                block(),
                lowering_pb2.Drawn(),  # ty: ignore[invalid-argument-type]
                [],
                net="a",
                frame=Frame("mirror_x", 0, 0),
                layers=("m1",),
                radius_nm=0,
            )

    def test_rows_that_place_a_subcell_are_refused(self) -> None:
        # Its metal is in neither the rows' shapes nor the lowering's, so two
        # routes that differ inside it alone would be said to agree.
        source = drawn(
            ("a", Shape("m3", Rect(-10, 0, -8, 10), "a")),
            ("b", Shape("m3", Rect(8, 0, 10, 10), "b")),
        )
        rows = placed_pb2.Rows(
            rows=[
                placed_pb2.Row(
                    name="core",
                    placed_instances=[
                        placed_pb2.PlacedInstance(instance="half", is_subcell=True)
                    ],
                )
            ]
        )
        with self.assertRaisesRegex(LayoutError, r"^a\+b: .* subcells \(half\)"):
            inspect(
                block(),
                source,
                rows,
                net="a",
                frame=Frame("mirror_x", 0, 0),
                layers=("m3",),
                radius_nm=0,
            )
        del rows.rows[0].placed_instances[:]
        report = inspect(
            block(),
            source,
            rows,
            net="a",
            frame=Frame("mirror_x", 0, 0),
            layers=("m3",),
            radius_nm=0,
        )
        self.assertFalse(report.comparisons[0].differences)

    def test_normalized_runs_keep_all_candidate_owners(self) -> None:
        source = replace(
            drawn(
                ("run", Shape("m2", Rect(-10, 0, -8, 10), "a")),
                ("b", Shape("m2", Rect(8, 0, 10, 5), "b")),
            ),
            runs=(("run", ("arm.lower", "arm.upper")),),
        )
        report = inspect(
            block(),
            source,
            (),
            net="a",
            frame=Frame("mirror_x", 0, 0),
            layers=("m2",),
            radius_nm=0,
        )
        residual = report.comparisons[0].differences[0]
        self.assertEqual(list(residual.owners), ["arm.lower", "arm.upper"])
        self.assertEqual(
            (residual.x0, residual.y0, residual.x1, residual.y1), (-10, 5, -8, 10)
        )
        self.assertEqual(report.comparisons[0].area_nm2, 20)

    def test_scope_errors_do_not_look_like_matching_geometry(self) -> None:
        source = drawn(("a", Shape("m2", Rect(-10, 0, -8, 10), "a")))
        with self.assertRaisesRegex(ValueError, r"^a\+b: both nets need geometry"):
            inspect(
                block(),
                source,
                (),
                net="a",
                frame=Frame("mirror_x", 0, 0),
                layers=("m2",),
                radius_nm=0,
            )
        for radius, layers in ((-1, ("m2",)), (0, ()), (0, ("m2", "m2"))):
            with self.assertRaisesRegex(
                ValueError, "nonnegative radius and distinct layers"
            ):
                inspect(
                    block(),
                    source,
                    (),
                    net="a",
                    frame=Frame("mirror_x", 0, 0),
                    layers=layers,
                    radius_nm=radius,
                )

    def test_transform_is_explicit_and_intent_is_required(self) -> None:
        r = Rect(-3, 2, -1, 7)
        self.assertEqual(Frame("mirror_x", 3, 11).rect(r), Rect(4, 2, 6, 7))
        self.assertEqual(Frame("mirror_y", 3, 11).rect(r), Rect(-3, 4, -1, 9))
        self.assertEqual(Frame("half_turn", 3, 11).rect(r), Rect(4, 4, 6, 9))
        schematic = block()
        del schematic.module.netlist.intents[:]
        with self.assertRaises(LayoutError):
            inspect(
                schematic,
                drawn(),
                (),
                net="a",
                frame=Frame("mirror_x", 0, 0),
                layers=("m2",),
                radius_nm=3,
            )


if __name__ == "__main__":
    unittest.main()
