"""Native geometry, spacing and validation independent of automatic routing."""

from __future__ import annotations

import dataclasses
import enum
import functools
import itertools
import math
import unittest
from collections.abc import Callable, Mapping, Sequence

from ic.ledare.layout.cell import Shape
from ic.ledare.layout.devices import mos
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.rows import native, testing
from ic.ledare.layout.rows.declarations import (
    DeclarationError,
    RowsError,
    Sd,
    Transistors,
    row,
    tap,
)
from ic.ledare.layout.taps import taps as distance
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk_pb2

# The height of gf180mcuD's rail of a tap of two rows of contacts on a
# matched group's net: its least, grown to hold a first via's cuts at the
# PDK's figure (rows/native.rs's `rail_width`).
MATCHED_TWO_ROWS = 700


class _Nm(int):
    """An int of a subclass of int's, which `isinstance(value, int)` takes."""


class _Lengths(enum.IntEnum):
    """Lengths as an IntEnum's, whose repr is its own."""

    NONE = 0
    TWO = 2
    HALF = 500
    RAIL = 900
    WIDE = 2000


class IntSubclassTest(unittest.TestCase):
    """An int of a subclass of int's, an IntEnum's among them, is an int to
    the rows wherever Python's checks took `isinstance(value, int)`, a bool
    not: a gap, a legacy rail width, a row's dummies, a tap's rail width,
    contact rows and width. The rows place as they do of plain ints, and the
    description writes each by its repr, as Python's did."""

    def setUp(self) -> None:
        self.tech = testing.tech("gf180mcuD")
        self.devices = testing.inverter(self.tech.pdk)

    def placed(
        self,
        ground: native.Taps,
        dummies: int = 0,
        gaps: Sequence[native.Gap] = (),
        rail_widths: Mapping[str, int] | None = None,
    ) -> native.NativeRows:
        rows = (
            tap("vdd", name="power"),
            row("MP", name="pmos", sd="down", dummies=dummies),
            row("MN", name="nmos", sd="up"),
            ground,
        )
        return native.place(
            self.tech, rows, self.devices, gaps=gaps, rail_widths=rail_widths
        )

    def test_gaps_and_legacy_rail_widths(self) -> None:
        ground = tap("vss", name="ground")
        plain = self.placed(ground, gaps=(0, 500, 0), rail_widths={"ground": 900})
        kinds: tuple[Callable[[int], int], ...] = (_Nm, _Lengths)
        for kind in kinds:
            with self.subTest(kind=kind):
                found = self.placed(
                    ground,
                    gaps=(kind(0), kind(500), kind(0)),
                    rail_widths={"ground": kind(900)},
                )
                self.assertEqual(found.shapes, plain.shapes)
        found = self.placed(
            ground,
            gaps=(_Lengths.NONE, _Lengths.HALF, _Lengths.NONE),
            rail_widths={"ground": _Lengths.RAIL},
        )
        self.assertIn(
            "minimum gaps (nm): (<_Lengths.NONE: 0>, <_Lengths.HALF: 500>, "
            "<_Lengths.NONE: 0>)",
            found.description,
        )
        self.assertIn(
            "rail widths (nm): {'ground': <_Lengths.RAIL: 900>}", found.description
        )
        free = self.placed(ground, gaps=(native.auto, _Lengths.HALF, native.auto))
        self.assertIn("stated as (auto, <_Lengths.HALF: 500>, auto)", free.description)
        with self.assertRaisesRegex(RowsError, "gaps must be nonnegative"):
            self.placed(ground, gaps=(_Nm(-1), 0, 0))
        with self.assertRaisesRegex(RowsError, "gaps must be nonnegative"):
            self.placed(ground, gaps=(True, 0, 0))
        with self.assertRaisesRegex(RowsError, "gaps must be nonnegative"):
            self.placed(ground, gaps=(2**64, 0, 0))

    def test_dummies_and_a_tap_s_options(self) -> None:
        plain = self.placed(
            tap("vss", name="ground", rail_width=900, contact_rows=2), dummies=1
        )
        wide = self.placed(tap("vss", name="ground", width=2000))
        kinds: tuple[Callable[[int], int], ...] = (_Nm, _Lengths)
        for kind in kinds:
            with self.subTest(kind=kind):
                found = self.placed(
                    tap(
                        "vss",
                        name="ground",
                        rail_width=kind(900),
                        contact_rows=kind(2),
                    ),
                    dummies=_Nm(1),
                )
                self.assertEqual(found.shapes, plain.shapes)
                found = self.placed(tap("vss", name="ground", width=kind(2000)))
                self.assertEqual(found.shapes, wide.shapes)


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
                # A row is found by its name: an equal copy is its, one of
                # another name none of these.
                self.assertIs(
                    result.row(dataclasses.replace(declarations[0])), result.rows[0]
                )
                with self.assertRaisesRegex(RowsError, "does not belong"):
                    result.row(dataclasses.replace(declarations[0], name="other"))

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
                # check measures it, with every gap at its least, and what
                # is left of its latch-up distance there, less the tolerance
                # by which the check may measure the rows placed again above
                # their furthest point: at the largest step of the distance
                # that a wider space to an n-well reaches, which every step
                # holds, where it steps (`NativeRows.stepped`).
                least = native.place(tech, declarations, testing.inverter(tech.pdk))
                drawn = distance.Drawing.of(least.shapes)
                spaces = distance.Distances(drawn)
                by_name = {r.declaration.name: r for r in least.rows}
                expected = []
                stepped = []
                for lower, upper, name, tap_name in (
                    ("ground", "nmos", "nmos", "ground"),
                    ("pmos", "power", "pmos", "power"),
                ):
                    r, t = by_name[name], by_name[tap_name]
                    alone = distance.Distances(
                        distance.Drawing(
                            drawn.wells,
                            tuple(c for c in drawn.contacts if t.active.contains(c)),
                            drawn.ncomp,
                        )
                    )
                    far = alone.furthest(r.active).distance
                    steps = tech.tap_limits(
                        "core", functools.partial(spaces.well_space, r.active)
                    )
                    limit = steps[-1][0]
                    slack = math.floor(limit - distance.TOLERANCE_NM - far)
                    held = (
                        f"row {name} within its latch-up distance at every step of it"
                        if len(steps) > 1
                        else f"row {name} within {tech.name}'s latch-up distance, "
                        f"{limit / 1000:g} um, of tap row {tap_name}"
                    )
                    expected.append(
                        native.Reach(
                            lower,
                            upper,
                            by_name[upper].offset - by_name[lower].offset + slack,
                            f"{held}: {lower} and {upper} at most "
                            f"{slack / 1000:g} um further apart than at their least",
                        )
                    )
                    if len(steps) > 1:
                        stepped.append((name, tuple(limit for limit, _ in steps)))
                self.assertEqual(result.reaches, tuple(expected))
                self.assertEqual(
                    [(s.row, tuple(t.limit for t in s.steps)) for s in result.stepped],
                    stepped,
                )
                self.assertEqual(
                    (result.reaches, result.stepped), (least.reaches, least.stepped)
                )

    def test_a_step_needs_its_space_as_a_difference_of_rows_offsets(self) -> None:
        # The inverter's rows at their least on gf180mcuD, where its
        # n-diffusion stands under 1 um from the PMOS row's n-well, at which
        # LU.4 allows 15 um and, from 1 um, DF.14 20 um: the NMOS row's step
        # to 20 um needs the PMOS row's offset at least so far above its
        # own, exact as the rows' x is fixed. Placed so, the PDK allows the
        # NMOS row 20 um; a grid step nearer, 15 um.
        tech = testing.tech("gf180mcuD")
        declarations = (
            tap("vdd", name="power"),
            row("MP", name="pmos", sd="down"),
            row("MN", name="nmos", sd="up"),
            tap("vss", name="ground"),
        )
        devices = testing.inverter(tech.pdk)
        least = native.place(tech, declarations, devices)
        (stepped,) = [s for s in least.stepped if s.row == "nmos"]
        low, high = stepped.steps
        self.assertEqual((low.limit, high.limit, low.apart), (15_000, 20_000, ()))
        (apart,) = high.apart
        self.assertEqual((apart.lower, apart.upper), ("nmos", "pmos"))
        _, pmos, nmos, _ = least.rows
        # How far apart the two rows' offsets stand beyond the gap between
        # their envelopes.
        beyond = (pmos.offset - nmos.offset) - (pmos.envelope.y0 - nmos.envelope.y1)
        for nearer, limit in ((0, 20_000), (tech.grid, 15_000)):
            with self.subTest(nearer=nearer):
                gap = apart.least - nearer - beyond
                placed = native.place(tech, declarations, devices, gaps=(0, gap, 0))
                _, upper, lower, _ = placed.rows
                self.assertEqual(upper.offset - lower.offset, apart.least - nearer)
                spaces = distance.Distances(distance.Drawing.of(placed.shapes))
                allowed, _, _ = distance.limit(tech, spaces, lower.active, "core")
                self.assertEqual(allowed, limit)
                # The steps, measured with every gap at its least, are the
                # same however the rows are placed.
                self.assertEqual(placed.stepped, least.stepped)

    def test_a_request_that_python_s_declarations_cant_hold_is_refused(self) -> None:
        # A request that no declaration of Python's writes, as another
        # writer's may be: a gap at least -1, and a tap of "two" rows of
        # contacts, each refused as `AtLeast` and `Taps` refuse them, with
        # their classes and words (rows/messages_tests.rs has the rest).
        tech = testing.tech("gf180mcuD")
        declarations = (
            tap("vdd", name="power"),
            row("MP", name="pmos", sd="down"),
            row("MN", name="nmos", sd="up"),
            tap("vss", name="ground"),
        )
        devices = testing.inverter(tech.pdk)

        def placed(change: str) -> None:
            found = native.request(
                tech, native._module(devices, {}, {}), rows=declarations
            )
            frame = found.declarations.frames[0]
            if change == "gap":
                for _ in range(3):
                    frame.gaps.add(at_least=0)
                frame.gaps[1].at_least = -1
            else:
                frame.rows[3].taps.contact_rows.str = "two"
            native.placed(found, rows=declarations, mosfets=devices)

        with self.assertRaisesRegex(RowsError, r"^at_least\(-1\): a gap is"):
            placed("gap")
        with self.assertRaises(DeclarationError) as refused:
            placed("taps")
        self.assertIn('contact_rows is "two"', str(refused.exception))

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


class ContactRowsTest(unittest.TestCase):
    """A tap row's `contact_rows`: as many rows of contacts along the tap,
    the tap as tall as holds them, its strap stack over all of them."""

    @staticmethod
    def _tap(
        pdk: str,
        ground: native.Taps,
        matched: tuple[str, ...] = (),
        sd: Sd = "down",
    ) -> tuple[native.NativeRow, list[Shape]]:
        """The tap row `ground` placed below a mirror's row on `pdk`, turned
        `sd`, and the shapes over its tap."""
        drawn, _, shapes = ContactRowsTest._placed(pdk, ground, matched, sd)
        return drawn, shapes

    @staticmethod
    def _placed(
        pdk: str, ground: native.Taps, matched: tuple[str, ...], sd: Sd
    ) -> tuple[native.NativeRow, list[Rect], list[Shape]]:
        """As `_tap`, with the contacts of the mirror's row too."""
        tech = testing.tech(pdk)
        rows = (row("M1 M2", name="mirror", sd=sd), ground)
        placed = native.place(tech, rows, testing.mirror(tech.pdk), matched=matched)
        drawn = placed.rows[-1]
        others = [
            s.rect
            for s in placed.shapes
            if s.layer == "contact" and not s.rect.overlaps(drawn.active)
        ]
        return (
            drawn,
            others,
            [s for s in placed.shapes if s.rect.overlaps(drawn.active)],
        )

    @staticmethod
    def _contacts(shapes: list[Shape]) -> list[Rect]:
        return sorted(s.rect for s in shapes if s.layer == "contact")

    def test_the_default_draws_one_row_as_before(self) -> None:
        """One row of contacts across the tap's middle, the tap and its rail
        as tall as before `contact_rows`: 0.36 um and 0.38 um on gf180mcuD,
        and 0.17 um and 0.32 um on sky130A."""
        for pdk, height, rail in (("gf180mcuD", 360, 380), ("sky130A", 170, 320)):
            with self.subTest(pdk=pdk):
                drawn, shapes = self._tap(pdk, tap("vss", name="ground"))
                stated, stated_shapes = self._tap(
                    pdk, tap("vss", name="ground", contact_rows=1)
                )
                self.assertEqual(shapes, stated_shapes)
                self.assertEqual(drawn.active.height, height)
                size = testing.tech(pdk).cut("contact").size_nm
                middle = drawn.active.y0 + (height - size) // 2
                self.assertEqual({c.y0 for c in self._contacts(shapes)}, {middle})
                assert drawn.rail is not None
                self.assertEqual(drawn.rail.shape.rect.height, rail)

    def test_a_tap_draws_its_rows_of_contacts(self) -> None:
        for pdk in testing.PDKS:
            tech = testing.tech(pdk)
            cut = tech.cut("contact")
            enclosure = tech.enclosure("tap", "contact")
            first = mos.dimensions(tech, tech.width("poly")).straps[0]
            one, _ = self._tap(pdk, tap("vss", name="ground"))
            for n in (1, 2, 3):
                with self.subTest(pdk=pdk, rows=n):
                    drawn, shapes = self._tap(
                        pdk, tap("vss", name="ground", contact_rows=n)
                    )
                    contacts = self._contacts(shapes)
                    rows = sorted({c.y0 for c in contacts})
                    self.assertEqual(len(rows), n)
                    pitch = cut.size_nm + cut.space_nm
                    self.assertEqual(
                        [b - a for a, b in itertools.pairwise(rows)], [pitch] * (n - 1)
                    )
                    self.assertEqual(len(contacts), n * len({c.x0 for c in contacts}))
                    span = n * cut.size_nm + (n - 1) * cut.space_nm
                    self.assertEqual(
                        drawn.active.height,
                        tech.snap_up(
                            max(tech.width("tap"), span + 2 * enclosure.sides)
                        ),
                    )
                    self.assertEqual(drawn.active.width, one.active.width)
                    self.assertTrue(all(drawn.active.contains(c) for c in contacts))
                    (strap,) = [s.rect for s in shapes if s.layer == first]
                    self.assertTrue(all(strap.contains(c) for c in contacts))
                    assert drawn.rail is not None and one.rail is not None
                    self.assertGreaterEqual(
                        drawn.rail.shape.rect.height, one.rail.shape.rect.height
                    )

    def test_a_rail_width_holds_the_rows(self) -> None:
        """On gf180mcuD, whose contacts land on m1, a stated rail shorter
        than the m1 over the rows is an error; a taller one is drawn as
        stated over the same contacts; and a matched net's rail grows from
        the rows' least as from one row's."""
        two, shapes = self._tap("gf180mcuD", tap("vss", name="ground", contact_rows=2))
        assert two.rail is not None
        least = two.rail.shape.rect.height
        self.assertGreater(least, 380)
        with self.assertRaisesRegex(RowsError, "the least that holds its contacts"):
            self._tap(
                "gf180mcuD", tap("vss", name="ground", rail_width=500, contact_rows=2)
            )
        wide, wide_shapes = self._tap(
            "gf180mcuD",
            tap("vss", name="ground", rail_width=least + 400, contact_rows=2),
        )
        assert wide.rail is not None
        self.assertEqual(wide.rail.shape.rect.height, least + 400)
        self.assertEqual(self._contacts(wide_shapes), self._contacts(shapes))
        matched, _ = self._tap(
            "gf180mcuD", tap("vss", name="ground", contact_rows=2), ("M1", "M2")
        )
        assert matched.rail is not None
        self.assertEqual(
            matched.rail.shape.rect.height,
            MATCHED_TWO_ROWS,
        )

    def test_neighbours_keep_the_array_s_pitch_from_several_rows(self) -> None:
        """On gf180mcuD, whose contacts keep a larger space in an array,
        the mirror's contacts, its heads' or its sources' and drains', stand
        at least the array's pitch, 0.50 um, from a tap's of two rows, and
        its heads nearer to one row's, at the contacts' space, as before.
        sky130A has no array rule, so its rows keep their layers' rules
        alone."""
        cut = testing.tech("gf180mcuD").cut("contact")
        for sd in ("up", "down"):
            gaps = {}
            for n in (1, 2):
                _, others, shapes = self._placed(
                    "gf180mcuD", tap("vss", name="ground", contact_rows=n), (), sd
                )
                top = max(c.y1 for c in self._contacts(shapes))
                gaps[n] = min(c.y0 for c in others) - top
            with self.subTest(sd=sd):
                self.assertGreaterEqual(gaps[2], cut.size_nm + cut.array_space_nm)
                if sd == "up":
                    self.assertLess(gaps[1], cut.size_nm + cut.space_nm)
        self.assertFalse(testing.tech("sky130A").cut("contact").array_space_nm)

    def test_a_tap_too_short_for_an_array_keeps_its_layers_rules(self) -> None:
        """On gf180mcuD a tap shorter than the deck's least array, 1.5 um,
        three contacts and three array spaces, can't hold one with the
        contacts beside it, which stand within its length: an inverter's
        tap of two rows keeps the NMOS's heads at the contacts' space, as
        one row does, where the mirror's, longer, keeps them the array's
        pitch away."""
        tech = testing.tech("gf180mcuD")
        cut = tech.cut("contact")
        least = (cut.array_cuts - 1) * (cut.size_nm + cut.array_space_nm)
        gaps = {}
        for n in (1, 2):
            rows = (
                row("MN", name="nmos", sd="up"),
                tap("vss", name="ground", contact_rows=n),
            )
            placed = native.place(tech, rows, testing.inverter(tech.pdk))
            drawn = placed.rows[-1]
            self.assertLess(drawn.active.width, least)
            contacts = [s.rect for s in placed.shapes if s.layer == "contact"]
            mine = [c for c in contacts if drawn.active.contains(c)]
            others = [c for c in contacts if not drawn.active.contains(c)]
            gaps[n] = min(c.y0 for c in others) - max(c.y1 for c in mine)
        self.assertLess(gaps[2], cut.size_nm + cut.array_space_nm)
        self.assertLess(gaps[1], cut.size_nm + cut.array_space_nm)
        mirror, _ = self._tap("gf180mcuD", tap("vss", name="ground", contact_rows=2))
        self.assertGreaterEqual(mirror.active.width, least)

    def test_rows_of_the_array_rule_keep_its_space(self) -> None:
        """Rows as many as the PDK's contact array rule counts, on a tap of
        as many columns, keep the array's space: GF180MCU's CO.2b, 0.28 um
        in an array of 4 x 4 or more."""
        tech = testing.tech("gf180mcuD")
        cut = tech.cut("contact")
        self.assertTrue(cut.array_space_nm)
        _, shapes = self._tap(
            "gf180mcuD", tap("vss", name="ground", contact_rows=cut.array_cuts)
        )
        contacts = self._contacts(shapes)
        self.assertGreaterEqual(len({c.x0 for c in contacts}), cut.array_cuts)
        rows = sorted({c.y0 for c in contacts})
        self.assertEqual(len(rows), cut.array_cuts)
        self.assertEqual(rows[1] - rows[0], cut.size_nm + cut.array_space_nm)


class TapDescriptionTest(unittest.TestCase):
    def test_description_gives_the_distances_at_actual_gaps(self) -> None:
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
            widened = native.place(
                tech, rows, devices, gaps=(1000, 0, 1000), stated=original.stated
            )
            for i, name in ((1, "power"), (2, "ground")):
                before = original.rows[i].tap_distance
                after = widened.rows[i].tap_distance
                assert before is not None and after is not None
                self.assertGreater(after.furthest.distance, before.furthest.distance)
                self.assertEqual(after.taps, (name,))
                self.assertIn(after.describe(), widened.description)
                self.assertIn("furthest point (", after.describe())
                self.assertIn(f"limit {after.limit / 1000:g} um", after.describe())
            self.assertIsNone(widened.rows[0].tap_distance)
            self.assertIsNone(widened.rows[-1].tap_distance)


def _placed(
    tech: Tech, rows: Sequence[native.Native], gaps: Sequence[int], width: int = 0
) -> native.NativeRows:
    """The inverter's rows placed at `gaps`, MN's fingers `width` wide where
    it states one."""
    devices = testing.inverter(tech.pdk)
    if width:
        devices["MN"].finger_width_nm = width
    return native.place(tech, rows, devices, gaps=gaps)


def _measured(tech: Tech, placed: native.NativeRows, name: str) -> distance.Measured:
    """Row `name`'s tap distance in the placed rows, as the sign-off check
    measures it in a cell of their shapes."""
    (r,) = [r for r in placed.rows if r.declaration.name == name]
    distances = distance.Distances(distance.Drawing.of(placed.shapes))
    return distance.measure(tech, distances, r.active, "core")


class TapDistanceTest(unittest.TestCase):
    """What the placement says of each transistor row's distance to its
    taps, around wells, against what the PDK allows at its space to an
    n-well: what it refuses, the reaches that hold the rows as a lowering
    moves them apart, the options at each step of a row's limit, and the
    description. How the rows' taps measure and hold a row, on rows built
    by the stages, is rows/taps_tests.rs's."""

    def test_a_tap_reaches_as_far_as_the_pdk_allows(self) -> None:
        """The rows allow a row as far from its tap as the sign-off check
        does, to within a grid step, whether the tap is below the row or
        above it, and a grid step more is refused."""
        for name in testing.PDKS:
            tech = testing.tech(name)
            for rows, line in (
                ((row("MN", name="n", sd="up"), tap("vss", name="t")), "MN"),
                ((tap("vss", name="t"), row("MN", name="n", sd="down")), "MN"),
            ):
                with self.subTest(name=name, rows=line):
                    low, high = 0, 40_000
                    while high - low > tech.grid:
                        gap = tech.snap_down((low + high) // 2)
                        if gap in (low, high):
                            break
                        try:
                            _placed(tech, rows, (gap,))
                            low = gap
                        except RowsError:
                            high = gap
                    measured = _measured(tech, _placed(tech, rows, (low,)), "n")
                    self.assertLessEqual(measured.furthest.distance, measured.limit)
                    self.assertGreater(
                        measured.furthest.distance, measured.limit - 3 * tech.grid
                    )
                    with self.assertRaisesRegex(
                        RowsError,
                        rf"allows {measured.limit / 1000:g} um( \(.*\))?\. Add a "
                        r'`tap\("vss"\)` row nearer',
                    ):
                        _placed(tech, rows, (low + tech.grid,))

    def test_taps_on_both_sides_hold_a_row_together(self) -> None:
        """A row between two tap rows, each too far to hold it alone, is
        held by both: its furthest point is between them, nearer than the
        far edge is to either, and it is the two tap rows that may move
        apart by what is left."""
        tech = testing.tech("sky130A")
        rows = (
            tap("vss", name="above"),
            row("MN", name="n", sd="up"),
            tap("vss", name="below"),
        )
        limit = tech.tap_distance("core", lambda _: math.inf)
        # sky130A's 6 um. A row 7 um tall, each tap row as near as the rules
        # let it, the rows at their least, as the reaches measure them: more
        # than 6 um from its far edge, and less from the line between them.
        placed = _placed(tech, rows, (0, 0), width=7000)
        measured = _measured(tech, placed, "n")
        self.assertLessEqual(measured.furthest.distance, limit)
        above, n, below = placed.rows
        self.assertGreater(above.active.y0 - n.active.y0, limit)
        self.assertGreater(n.active.y1 - below.active.y1, limit)
        (reach,) = placed.reaches
        self.assertEqual((reach.lower, reach.upper), ("below", "above"))
        self.assertIn("of tap rows below and above", reach.reason)
        self.assertGreaterEqual(reach.most, above.offset - below.offset)
        assert n.tap_distance is not None
        self.assertEqual(n.tap_distance.taps, ("below", "above"))
        self.assertEqual(n.tap_distance.furthest, measured.furthest)
        self.assertEqual(n.tap_distance.limit, limit)
        self.assertIn(n.tap_distance.describe(), placed.description)
        self.assertIn("held by tap rows below and above", placed.description)

    def test_a_row_held_together_at_one_step_and_alone_at_the_next(self) -> None:
        """A row 7 um tall between two tap rows, the rows at their least,
        below a PMOS row, on sky130A's rules varied to allow 6 um and 9 um
        where n-diffusion stands far enough from an n-well: at 6 um neither
        tap row holds it alone and the two together do, at 9 um the nearer
        alone, with the PMOS row's well that far from its diffusion. Each
        step is an option of the solve's (`NativeRows.stepped`), and the
        reaches have what both hold: the rows that both steps' reaches span
        at most the larger slack further apart than at their least."""
        rows = (
            tap("vdd", name="power"),
            row("MP", name="p", sd="down"),
            tap("vss", name="above"),
            row("MN", name="n", sd="up"),
            tap("vss", name="below"),
        )
        flat = _placed(testing.tech("sky130A"), rows, (0, 0, 0, 0), width=7000)
        spaces = distance.Distances(distance.Drawing.of(flat.shapes))
        step = math.ceil(spaces.well_space(flat.rows[3].active, 50_000)) + 500

        def change(descriptor: pdk_pb2.Pdk) -> None:
            rules = descriptor.signoff.tap_distance.limits.rules
            del rules[:]
            rule = rules.add(device_class="core", well_space_within_nm=50_000)
            rule.steps.add(distance_nm=6000)
            rule.steps.add(well_space_nm=step, distance_nm=9000)

        placed = _placed(
            testing.varied("sky130A", change=change), rows, (0,) * 4, width=7000
        )
        (stepped,) = [s for s in placed.stepped if s.row == "n"]
        low, high = stepped.steps
        self.assertEqual((low.limit, high.limit), (6000, 9000))
        self.assertEqual((low.reach.lower, low.reach.upper), ("below", "above"))
        self.assertIn("of tap rows below and above", low.reach.reason)
        self.assertEqual(low.apart, ())
        self.assertIn(
            (high.reach.lower, high.reach.upper), (("below", "n"), ("n", "above"))
        )
        self.assertIn("of tap row ", high.reach.reason)
        self.assertTrue(high.apart)
        self.assertTrue(all(a.least > 0 for a in high.apart))
        offset = {r.declaration.name: r.offset for r in placed.rows}
        lower, upper = high.reach.lower, high.reach.upper
        slack = max(
            r.most - (offset[r.upper] - offset[r.lower])
            for r in (low.reach, high.reach)
        )
        self.assertIn(
            native.Reach(
                lower,
                upper,
                offset[upper] - offset[lower] + slack,
                f"row n within its latch-up distance at every step of it: {lower} "
                f"and {upper} at most {slack / 1000:g} um further apart than at "
                "their least",
            ),
            placed.reaches,
        )

    def test_description_measures_both_taps_independently_of_the_limit(self) -> None:
        """The same symmetric geometry reports the same joint distance
        whether neither tap holds alone or each does: the row's furthest
        point from both tap rows, as the sign-off check measures it. How
        the rows' taps hold it at each limit, one-sided or two-sided, is
        rows/taps_tests.rs's."""
        rows = (
            tap("vss", name="above"),
            row("MN", name="n", sd="up"),
            tap("vss", name="below"),
        )
        tech = testing.tech("sky130A")
        above, n, below = _placed(tech, rows, (2000, 2000), width=5000).rows
        lower_gap = n.active.y0 - below.active.y1
        upper_gap = above.active.y0 - n.active.y1
        # Compensate for the gate heads below the diffusion, so that both
        # tap rows stand equally far from the diffusion's nearer edge.
        gaps = (
            2000 + max(0, lower_gap - upper_gap),
            2000 + max(0, upper_gap - lower_gap),
        )
        described: list[distance.Furthest] = []
        for limit in (6000, 10_000):
            with self.subTest(limit=limit):

                def change(descriptor: pdk_pb2.Pdk) -> None:
                    for rule in descriptor.signoff.tap_distance.limits.rules:
                        for step in rule.steps:
                            step.distance_nm = limit

                varied = testing.varied("sky130A", change=change)
                placed = _placed(varied, rows, gaps, width=5000)
                above, n, below = placed.rows
                self.assertEqual(
                    n.active.y0 - below.active.y1, above.active.y0 - n.active.y1
                )
                description = n.tap_distance
                assert description is not None
                self.assertEqual(
                    description.furthest, _measured(varied, placed, "n").furthest
                )
                self.assertEqual(description.limit, limit)
                self.assertEqual(description.taps, ("below", "above"))
                self.assertIn(description.describe(), placed.description)
                described.append(description.furthest)
        self.assertEqual(described[0], described[1])

    def test_a_well_within_1_um_holds_gf180_to_15_um(self) -> None:
        """On gf180mcuD, an NMOS row 17 um from its tap is allowed with a
        PMOS row's well 2 um from its diffusion, by DF.13 and DF.14's 20 um,
        and refused with the well at the rows' least space, under 1 um,
        where LU.3 and LU.4 allow 15 um."""
        tech = testing.tech("gf180mcuD")
        rows = (
            tap("vdd", name="power"),
            row("MP", name="p", sd="down"),
            row("MN", name="n", sd="up"),
            tap("vss", name="ground"),
        )
        placed = _placed(tech, rows, (0, 2000, 15_500))
        measured = _measured(tech, placed, "n")
        assert measured.well_space is not None
        self.assertGreater(measured.well_space, 1000)
        self.assertEqual(measured.limit, 20_000)
        self.assertGreater(measured.furthest.distance, 15_000)
        with self.assertRaisesRegex(
            RowsError,
            r"gf180mcuD allows 15 um \(n-well 0\.\d\d um from n-diffusion\)",
        ):
            _placed(tech, rows, (0, 0, 15_500))

    def test_a_pdk_that_gives_no_latch_up_distance_is_refused(self) -> None:
        """Rather than allowing any distance: the rows draw their taps by
        the figure, and the placement refuses rows on a PDK that gives
        none."""

        def unlimited(descriptor: pdk_pb2.Pdk) -> None:
            descriptor.signoff.tap_distance.unchecked.reason = "a test's"

        tech = testing.varied("sky130A", change=unlimited)
        with self.assertRaisesRegex(
            RowsError, "tap distance .* is answered as unchecked"
        ):
            _placed(tech, (row("MN", name="n", sd="up"), tap("vss", name="t")), (0,))


class PlacedImplantsTest(unittest.TestCase):
    def test_placed_rows_hold_contact_clearance_and_implant_enclosure(self) -> None:
        """Finished placement holds the descriptor's clearance, including
        one larger than SKY130's, for both turnings and dummy heads.
        Implants still enclose every diffusion and tap, without overlap.
        How the stacking draws the implants, on rows made for each case, is
        rows/stacking_tests.rs's."""
        for clearance in (110, 160):
            tech = testing.varied(
                "sky130A",
                change=lambda d: setattr(
                    d.layout.mos, "poly_contact_to_pplus_nm", clearance
                ),
            )
            for picture in (testing.INVERTER, testing.TAPS_BETWEEN):
                for sd in ("up", "down"):
                    for dummies in (0, 1):
                        with self.subTest(
                            clearance=clearance, picture=picture, sd=sd, dummies=dummies
                        ):
                            placed = testing.placed(
                                tech,
                                picture,
                                testing.inverter(tech.pdk),
                                sd=sd,
                                dummies=dummies,
                            )
                            shapes = placed.shapes
                            pplus = [s.rect for s in shapes if s.layer == "pplus"]
                            nplus = [s.rect for s in shapes if s.layer == "nplus"]
                            poly = [s.rect for s in shapes if s.layer == "poly"]
                            for s in shapes:
                                if s.layer == "contact" and any(
                                    p.overlaps(s.rect) for p in poly
                                ):
                                    self.assertTrue(
                                        all(
                                            s.rect.distance(p) >= clearance
                                            for p in pplus
                                        )
                                    )
                                if s.layer in ("diff", "tap"):
                                    self.assertTrue(
                                        any(
                                            p.contains(s.rect.grown(125))
                                            for p in pplus + nplus
                                        )
                                    )
                            for p in pplus:
                                self.assertGreaterEqual(
                                    min(p.width, p.height),
                                    tech.layer("pplus").min_width_nm,
                                )
                                self.assertTrue(all(not p.overlaps(n) for n in nplus))


if __name__ == "__main__":
    unittest.main()
