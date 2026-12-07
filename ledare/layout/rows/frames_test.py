# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Frames side by side in native placement (`Layout.place_frames`, as
`testing.place_frames` places them): each frame's rows placed as one
frame's are (`testing.place`), the frames
aligned at their top rows' tops, their bottom rows' bottoms or the
middles of a named row's rail in each, each as near the frames before it
as the rules between their shapes allow, but at least the gap stated from
the one before, pinned or at least a value; and placed again, wider,
where a lowering widens their gaps."""

from __future__ import annotations

import itertools
import unittest
from collections.abc import Sequence
from dataclasses import replace
from typing import Any, cast

from ledare import units
from ledare.circuit import circuit_pb2
from ledare.layout.cell import Shape
from ledare.layout.geometry import Rect
from ledare.layout.rows import facing, native, testing
from ledare.layout.rows.declarations import (
    DeclarationError,
    RowsError,
    ring,
    row,
    tap,
)
from ledare.layout.spacing import clearance
from ledare.layout.tech import Tech
from ledare.schematic.schematic import Netlist, ground, inp, out, supply

_Devices = tuple[
    dict[str, circuit_pb2.Mosfet],
    dict[str, circuit_pb2.PdkResistor],
    dict[str, circuit_pb2.PdkCapacitor],
]


def _devices(tech: Tech, wide: bool = False) -> _Devices:
    """A two-stage amplifier's: a first stage of 2 um wide transistors, a
    second of 4 um wide ones, and a MIM capacitor, 6 by 5 um, and a
    resistor between them; with ``wide``, the capacitor 5 by 6 um and the
    resistor twelve strips in parallel, wider than it."""
    pdk = tech.pdk
    core = pdk.device_class("core")
    least = core.min_length_nm
    netlist = Netlist()
    for name, kind, w, d, g, s in (
        ("MP1", "pmos", 2, "x", "bias", "vdd"),
        ("MN1", "nmos", 2, "x", "inp", "vss"),
        ("MP2", "pmos", 4, "out", "bias", "vdd"),
        ("MN2", "nmos", 4, "out", "x", "vss"),
    ):
        make = core.pmos if kind == "pmos" else core.nmos
        device = make(w=units.um(w), l=least, fingers=2)
        netlist.add(name, device, d=d, g=g, s=s, b=s)
    across, up = (5, 6) if wide else (6, 5)
    cap = pdk.capacitor_class("mim").capacitor(w=units.um(across), l=units.um(up))
    netlist.add("CC", cap, a="z", b="out")
    unit = pdk.resistor_class("poly_high").resistor(
        l=units.um(4), multiplier=12 if wide else 1
    )
    netlist.add("RZ", unit, a="x", b="z", body="vss")
    block = netlist.build(
        "frames", [supply("vdd"), inp("bias"), inp("inp"), out("out"), ground("vss")]
    )
    devices = block.module.netlist.devices
    return (
        {d.name: d.mosfet for d in devices if d.HasField("mosfet")},
        {d.name: d.pdk_resistor for d in devices if d.HasField("pdk_resistor")},
        {d.name: d.pdk_capacitor for d in devices if d.HasField("pdk_capacitor")},
    )


def _first() -> native.Frame:
    return native.frame(
        "first",
        tap("vdd", name="power"),
        row("MP1", name="load", sd="up"),
        row("MN1", name="input", sd="down"),
        tap("vss", name="ground"),
    )


def _second() -> native.Frame:
    return native.frame(
        "second",
        tap("vdd", name="power2"),
        row("MP2", name="source", sd="up"),
        row("MN2", name="driver", sd="down"),
        tap("vss", name="ground2"),
    )


def _compensation() -> native.Frame:
    return native.frame(
        "compensation",
        native.Capacitors(("CC",), "cc", "left"),
        native.resistors("RZ", name="rz", tap="down", flipped=("RZ",)),
    )


def _between(placed: native.NativeRows) -> list[int]:
    """The gaps between ``placed``'s frames, left to right, as placed."""
    envelopes = [f.envelope for f in placed.frames]
    return [b.x0 - a.x1 for a, b in zip(envelopes, envelopes[1:])]


def _frames(
    tech: Tech,
    frames: Sequence[native.Frame] | None = None,
    gaps: Sequence[native.Gap] = (0, 0),
    align: str | tuple[str, ...] = "top",
) -> native.NativeRows:
    mosfets, resistors, capacitors = _devices(tech)
    return testing.place_frames(
        tech,
        [_first(), _second(), _compensation()] if frames is None else frames,
        mosfets,
        resistors=resistors,
        capacitors=capacitors,
        gaps=gaps,
        align=align,
    )


def _alone(tech: Tech, frame: native.Frame) -> native.NativeRows:
    mosfets, resistors, capacitors = _devices(tech)
    return testing.place(
        tech,
        frame.rows,
        mosfets,
        resistors=resistors,
        capacitors=capacitors,
        gaps=frame.gaps,
    )


def _overlap(a: Rect, b: Rect) -> bool:
    return a.x0 < b.x1 and b.x0 < a.x1 and a.y0 < b.y1 and b.y0 < a.y1


class PlacementTest(unittest.TestCase):
    def test_declared_rail_widths_survive_frame_reconstruction(self) -> None:
        for pdk in testing.PDKS:
            with self.subTest(pdk=pdk):
                tech = testing.tech(pdk)
                devices, _, _ = _devices(tech)
                frames = tuple(
                    replace(
                        f,
                        rows=tuple(
                            replace(r, rail_width=900)
                            if isinstance(r, native.Taps)
                            else r
                            for r in f.rows
                        ),
                    )
                    for f in (_first(), _second())
                )
                original = testing.place_frames(
                    tech, frames, devices, align=("ground", "ground2")
                )
                at = ((500, 1000, 500), (500, 1000, 500))
                again = testing.place_frames(
                    tech,
                    frames,
                    devices,
                    align=("ground", "ground2"),
                    at=at,
                    apart=(3000,),
                )
                legacy = testing.place_frames(
                    tech,
                    (_first(), _second()),
                    devices,
                    align=("ground", "ground2"),
                    at=at,
                    apart=(3000,),
                    rail_widths={
                        "power": 900,
                        "ground": 900,
                        "power2": 900,
                        "ground2": 900,
                    },
                )
                self.assertEqual(again.shapes, legacy.shapes)
                self.assertFalse(again.rail_widths)
                self.assertEqual(again.stated, original.stated)
                self.assertEqual(again.frames_free, (True,))
                self.assertTrue(all(again.free))
                with self.assertRaisesRegex(RowsError, "state a tap row's width once"):
                    testing.place_frames(
                        tech,
                        frames,
                        devices,
                        align="bottom",
                        rail_widths={"ground2": 900},
                    )

    def test_tap_description_points_move_with_frames(self) -> None:
        # The second frame moves in x and y when aligned at the first
        # frame's top rail. Its checked distance is unchanged, and its
        # point must be in the final frame, including after wider gaps.
        for pdk in testing.PDKS:
            tech = testing.tech(pdk)
            for widened in (False, True):
                with self.subTest(pdk=pdk, widened=widened):
                    frames = (_first(), _second(), _compensation())
                    if widened:
                        frames = tuple(
                            replace(
                                f, gaps=(native.at_least(1000),) * (len(f.rows) - 1)
                            )
                            for f in frames
                        )
                    placed = _frames(
                        tech, frames=frames, align=("power", "ground2", "rz")
                    )
                    for f, position in zip(frames, placed.frames, strict=True):
                        alone = _alone(tech, f)
                        for before, after in zip(
                            alone.rows,
                            (r for r in placed.rows if r.frame == f.name),
                            strict=True,
                        ):
                            if before.tap_distance is None:
                                self.assertIsNone(after.tap_distance)
                                continue
                            assert after.tap_distance is not None
                            dx, dy = position.offset, after.offset - before.offset
                            self.assertEqual(
                                after.tap_distance,
                                testing.tap_distance_moved(before.tap_distance, dx, dy),
                            )
                            far = after.tap_distance.furthest
                            self.assertLessEqual(after.active.x0, far.x)
                            self.assertLessEqual(far.x, after.active.x1)
                            self.assertLessEqual(after.active.y0, far.y)
                            self.assertLessEqual(far.y, after.active.y1)
                            self.assertIn(
                                testing.tap_distance_words(after.tap_distance),
                                placed.description,
                            )

    def test_each_frame_is_placed_as_place_rows_places_its_rows(self) -> None:
        # Its rows, their shapes and their gaps are those that place gives
        # the frame alone, moved as a whole: the first not at all.
        for pdk in testing.PDKS:
            for align in ("top", "bottom"):
                with self.subTest(pdk=pdk, align=align):
                    tech = testing.tech(pdk)
                    placed = _frames(tech, align=align)
                    by_name = {r.declaration.name: r for r in placed.rows}
                    for k, frame in enumerate((_first(), _second(), _compensation())):
                        alone = _alone(tech, frame)
                        within = placed.frames[k]
                        self.assertEqual(within.name, frame.name)
                        self.assertEqual(within.rows, tuple(r.name for r in frame.rows))
                        rows = [by_name[r.name] for r in frame.rows]
                        dy = rows[0].offset - alone.rows[0].offset
                        if k == 0:
                            self.assertEqual((within.offset, dy), (0, 0))
                        for mine, its in zip(rows, alone.rows, strict=True):
                            self.assertEqual(mine.frame, frame.name)
                            self.assertEqual(
                                mine.active, its.active.moved(within.offset, dy)
                            )
                            self.assertEqual(mine.offset, its.offset + dy)
                            self.assertEqual(
                                [c.shape.rect for c in mine.contacts],
                                [
                                    c.shape.rect.moved(within.offset, dy)
                                    for c in its.contacts
                                ],
                            )
                        self.assertEqual(
                            sorted((s.layer, s.rect) for s in within.shapes),
                            sorted(
                                (s.layer, s.rect.moved(within.offset, dy))
                                for s in alone.shapes
                            ),
                        )

    def test_frames_are_aligned_at_their_top_or_bottom_rows(self) -> None:
        for pdk in testing.PDKS:
            tech = testing.tech(pdk)
            with self.subTest(pdk=pdk, align="top"):
                placed = _frames(tech, align="top")
                tops = {
                    placed.rows[
                        [r.declaration.name for r in placed.rows].index(f.rows[0])
                    ].envelope.y1
                    for f in placed.frames
                }
                self.assertEqual(len(tops), 1)
                self.assertEqual(placed.align, "top")
            with self.subTest(pdk=pdk, align="bottom"):
                placed = _frames(tech, align="bottom")
                bottoms = {
                    placed.rows[
                        [r.declaration.name for r in placed.rows].index(f.rows[-1])
                    ].envelope.y0
                    for f in placed.frames
                }
                self.assertEqual(len(bottoms), 1)
                self.assertEqual(placed.align, "bottom")

    def test_frames_are_aligned_at_named_rows_rails(self) -> None:
        # Named rows, one of each frame, stand with their rails' middles
        # level, wherever they are in their frames: the stages' ground rails
        # and the resistor's tap's, or the first stage's top rail and the
        # second's ground rail; each frame's rows as it places them alone.
        # The resistor row's envelope holds its tap's implant, which reaches
        # further below its rail than a tap row's envelope, its rail, does,
        # 150 nm on gf180mcuD and 50 on sky130A, so aligned at their bottoms
        # its rail stands that much higher.
        for pdk in testing.PDKS:
            tech = testing.tech(pdk)
            for align in (("ground", "ground2", "rz"), ("power", "ground2", "rz")):
                with self.subTest(pdk=pdk, align=align):
                    placed = _frames(tech, align=align)
                    rows = {r.declaration.name: r for r in placed.rows}
                    middles = set()
                    for name in align:
                        rail = rows[name].rail
                        assert rail is not None
                        middles.add(rail.shape.rect.y0 + rail.shape.rect.y1)
                    self.assertEqual(len(middles), 1)
                    self.assertEqual(placed.align, align)
                    self.assertEqual(
                        [placed.rows[i].declaration.name for i in placed.aligned],
                        list(align),
                    )
                    self.assertIn(
                        f"aligned at the middles of rows {', '.join(align)}'s rails",
                        placed.description,
                    )
                    for f in (_first(), _second(), _compensation()):
                        moved = {
                            rows[r.declaration.name].offset - r.offset
                            for r in _alone(tech, f).rows
                        }
                        self.assertEqual(len(moved), 1, f.name)
            with self.subTest(pdk=pdk, align="bottom"):
                rows = {
                    r.declaration.name: r for r in _frames(tech, align="bottom").rows
                }
                ground, rz = rows["ground"].rail, rows["rz"].rail
                assert ground is not None and rz is not None
                apart = rz.shape.rect.cy - ground.shape.rect.cy
                self.assertEqual(apart, {"gf180mcuD": 150, "sky130A": 50}[pdk])

    def test_tap_rows_aligned_at_their_rails_are_aligned_at_their_bottoms(
        self,
    ) -> None:
        # Two tap rows of one height, each its frame's bottom row: their
        # rails' middles level is their envelopes' bottoms level.
        for pdk in testing.PDKS:
            with self.subTest(pdk=pdk):
                tech = testing.tech(pdk)
                frames = [_first(), _second()]
                named = _frames(tech, frames, gaps=(0,), align=("ground", "ground2"))
                bottom = _frames(tech, frames, gaps=(0,), align="bottom")
                self.assertEqual(named.shapes, bottom.shapes)
                self.assertEqual(named.aligned, bottom.aligned)

    def test_frames_stand_as_near_as_the_rules_between_their_shapes_allow(
        self,
    ) -> None:
        # With gaps of 0, each frame stands where its shapes keep the rules
        # from those of every frame before it, a grid step further left
        # breaking them; n+ and p+ implants don't overlap, and every shape
        # keeps a resistor row's clearance from its envelope, every shape
        # on its bottom plate's layer a capacitor row's.
        for pdk in testing.PDKS:
            for align in ("top", "bottom"):
                with self.subTest(pdk=pdk, align=align):
                    tech = testing.tech(pdk)
                    placed = _frames(tech, align=align)
                    for k in range(1, len(placed.frames)):
                        left = [s for f in placed.frames[:k] for s in f.shapes]
                        right = list(placed.frames[k].shapes)
                        self.assertEqual(clearance(tech, left, right), 0)
                        nearer = facing.clearance(
                            tech,
                            [_part(placed, f.name) for f in placed.frames[:k]],
                            testing.shifted(
                                _part(placed, placed.frames[k].name), -tech.grid, 0
                            ),
                        )
                        gap = (
                            placed.frames[k].envelope.x0
                            - placed.frames[k - 1].envelope.x1
                        )
                        self.assertTrue(nearer > 0 or gap == 0, (k, nearer, gap))
                        # Kept apart by the rules between the frames' other
                        # shapes here, not by the implants' own term (see
                        # ImplantTest).
                        for a in left:
                            for b in right:
                                if {a.layer, b.layer} == {"nplus", "pplus"}:
                                    self.assertFalse(_overlap(a.rect, b.rect))
                    (rules,) = tech.rules.capacitors
                    for passive in placed.rows:
                        if not passive.clearance:
                            continue
                        box = passive.envelope.grown(passive.clearance)
                        name = passive.declaration.name
                        plates = [
                            s.rect
                            for s, r in placed.owners.items()
                            if r == name and s.layer == rules.plate
                        ]
                        for other in placed.frames:
                            if other.name == passive.frame:
                                continue
                            for s in other.shapes:
                                # A capacitor's clearance is its bottom
                                # plate's space from other metal of its
                                # layer, and no shape on a layer that its
                                # top plate mustn't straddle straddles it.
                                if not plates or s.layer == rules.bottom:
                                    self.assertFalse(_overlap(box, s.rect), s)
                                if s.layer in rules.no_straddle:
                                    for p in plates:
                                        self.assertFalse(
                                            s.rect.overlaps(p)
                                            and not s.rect.contains(p),
                                            (s, p),
                                        )

    def test_a_pinned_gap_holds_where_the_rules_allow_less(self) -> None:
        for pdk in testing.PDKS:
            with self.subTest(pdk=pdk):
                tech = testing.tech(pdk)
                placed = _frames(tech, gaps=(4000, 3000))
                envelopes = [f.envelope for f in placed.frames]
                self.assertEqual(
                    [b.x0 - a.x1 for a, b in zip(envelopes, envelopes[1:])],
                    [4000, 3000],
                )
                self.assertEqual(placed.frame_gaps, (4000, 3000))
                self.assertIn(
                    "gaps between them (nm): (4000, 3000), stated as (4000, 3000)",
                    placed.description,
                )

    def test_a_free_gap_stands_at_its_least(self) -> None:
        # auto as a 0 pinned, as near as the rules allow, and at_least(n) as
        # n pinned; omitted, every gap is auto. The frames keep the gaps as
        # stated, and which of them a lowering may widen.
        for pdk in testing.PDKS:
            for align in ("top", "bottom"):
                with self.subTest(pdk=pdk, align=align):
                    tech = testing.tech(pdk)
                    pinned = _frames(tech, gaps=(0, 3000), align=align)
                    free = _frames(
                        tech, gaps=(native.auto, native.at_least(3000)), align=align
                    )
                    omitted = _frames(tech, gaps=(), align=align)
                    near = _frames(tech, gaps=(0, 0), align=align)
                    self.assertEqual(
                        [f.offset for f in free.frames],
                        [f.offset for f in pinned.frames],
                    )
                    self.assertEqual(free.shapes, pinned.shapes)
                    self.assertEqual(
                        [f.offset for f in omitted.frames],
                        [f.offset for f in near.frames],
                    )
                    self.assertEqual(
                        free.frame_gaps, (native.auto, native.at_least(3000))
                    )
                    self.assertEqual(omitted.frame_gaps, (native.auto, native.auto))
                    self.assertEqual(pinned.frame_gaps, (0, 3000))
                    self.assertEqual(free.frames_free, (True, True))
                    self.assertEqual(pinned.frames_free, (False, False))
                    self.assertIn("stated as (auto, at_least(3000))", free.description)

    def test_frames_placed_again_stand_where_the_solve_put_them(self) -> None:
        # Where a lowering places the frames again, at the gaps between them
        # that its solve found (apart), each frame stands there, the pinned
        # too, refused where a free gap is less than its stated least or the
        # rules' there, or a pinned one is other than the larger of its
        # stated gap and the rules'.
        for pdk in testing.PDKS:
            with self.subTest(pdk=pdk):
                tech = testing.tech(pdk)
                mosfets, resistors, capacitors = _devices(tech)
                near = _frames(tech, gaps=(0, 0))
                rules = _between(near)

                def again(gaps: Sequence[native.Gap], apart: list[int]) -> list[int]:
                    return _between(
                        testing.place_frames(
                            tech,
                            [_first(), _second(), _compensation()],
                            mosfets,
                            resistors=resistors,
                            capacitors=capacitors,
                            gaps=gaps,
                            align="top",
                            apart=apart,
                        )
                    )

                auto = native.auto
                self.assertEqual(again((auto, auto), [5000, 4000]), [5000, 4000])
                self.assertEqual(again((3000, auto), [3000, 4000]), [3000, 4000])
                self.assertEqual(again((auto, auto), rules), rules)
                self.assertEqual(again((0, 0), rules), rules)
                for gaps, apart in (
                    ((3000, auto), [5000, 4000]),
                    ((native.at_least(4500), auto), [4000, 4000]),
                    ((auto, auto), [rules[0] - tech.grid, rules[1]]),
                    ((0, 0), [rules[0] + tech.grid, rules[1]]),
                ):
                    with self.subTest(gaps=gaps, apart=apart):
                        with self.assertRaisesRegex(RowsError, "placed again"):
                            again(gaps, apart)

    def test_frames_placed_again_keep_the_rules_at_their_new_heights(self) -> None:
        # A frame's rows placed further apart (at) face other shapes of the
        # frame beside it: the second stage's lower rows reach down to face
        # the wide resistor below the capacitor, which keeps them further
        # than the capacitor keeps its upper rows, so the frames placed
        # again at the gaps between them as first placed (apart) break the
        # rules there and are refused, and stand at the gaps that the rules
        # ask there. Its gates' heads keep one cut (`single`): two make the
        # stage's rows taller, which face the resistor as first placed. The
        # resistor stands at least 1.2 um below the capacitor, out of their
        # reach as first placed: at the least that the rows ask, its own
        # clearance from the capacitor's box, it would face the stage's
        # lowest row on sky130A already.
        compensation = native.frame(
            "compensation", *_compensation().rows, gaps=(native.at_least(1200),)
        )
        for pdk in testing.PDKS:
            with self.subTest(pdk=pdk):
                tech = testing.tech(pdk)
                mosfets, resistors, capacitors = _devices(tech, wide=True)
                frames = [_first(), _second(), compensation]

                def placed(**kwargs: Any) -> native.NativeRows:
                    return testing.place_frames(
                        tech,
                        frames,
                        mosfets,
                        resistors=resistors,
                        capacitors=capacitors,
                        align="top",
                        single=("bias", "x"),
                        **kwargs,
                    )

                first = placed()
                gaps = [
                    first.rows[u].envelope.y0 - first.rows[v].envelope.y1
                    for u, v in first.adjacent
                ]
                taller = [gaps[0:3], [g + 1000 for g in gaps[3:6]], gaps[6:]]
                with self.assertRaisesRegex(RowsError, "ask at least"):
                    placed(at=taller, apart=_between(first))
                rules = _between(placed(at=taller))
                again = placed(at=taller, apart=rules)
                self.assertEqual(_between(again), rules)
                self.assertGreater(_between(again)[1], _between(first)[1])

                def faces(placed: native.NativeRows) -> bool:
                    # The second stage's lowest row within the resistor's
                    # clearance of its envelope, across y.
                    rows = {r.declaration.name: r for r in placed.rows}
                    resistor, lowest = rows["rz"], rows["ground2"]
                    return (
                        lowest.envelope.y0 < resistor.envelope.y1 + resistor.clearance
                    )

                self.assertFalse(faces(first))
                self.assertTrue(faces(again))

    def test_rows_and_their_gaps_stand_frame_by_frame(self) -> None:
        tech = testing.tech("gf180mcuD")
        placed = _frames(
            tech,
            [
                native.frame(
                    "first", *_first().rows, gaps=(native.auto, 500, native.auto)
                ),
                _second(),
                _compensation(),
            ],
        )
        self.assertEqual(
            [r.declaration.name for r in placed.rows],
            [
                "power",
                "load",
                "input",
                "ground",
                "power2",
                "source",
                "driver",
                "ground2",
                "cc",
                "rz",
            ],
        )
        self.assertEqual(
            placed.adjacent,
            ((0, 1), (1, 2), (2, 3), (4, 5), (5, 6), (6, 7), (8, 9)),
        )
        self.assertEqual(
            placed.stated,
            (native.auto, 500, native.auto, *(native.auto,) * 3, native.auto),
        )
        self.assertEqual(placed.free, (True, False, True, True, True, True, True))
        gaps = [
            placed.rows[u].envelope.y0 - placed.rows[v].envelope.y1
            for u, v in placed.adjacent
        ]
        self.assertEqual(gaps[1], 500)
        self.assertEqual(
            [r.clearance > 0 for r in placed.rows], [False] * 8 + [True, True]
        )

    def test_frames_placed_again_keep_their_alignment(self) -> None:
        # A lowering that widens a frame's gaps places every frame again
        # (`at`): the frame's rows apart as given, the alignment as stated,
        # the gaps between the frames as stated or as the rules at the new
        # heights ask.
        for pdk in testing.PDKS:
            for align in ("top", "bottom", ("power", "ground2", "rz")):
                with self.subTest(pdk=pdk, align=align):
                    tech = testing.tech(pdk)
                    mosfets, resistors, capacitors = _devices(tech)
                    frames = [_first(), _second(), _compensation()]
                    again = testing.place_frames(
                        tech,
                        frames,
                        mosfets,
                        resistors=resistors,
                        capacitors=capacitors,
                        gaps=(3000, 3000),
                        align=align,
                        at=[[1000, 2000, 1000], [500, 500, 500], [1500]],
                    )
                    self.assertEqual(
                        [
                            again.rows[u].envelope.y0 - again.rows[v].envelope.y1
                            for u, v in again.adjacent
                        ],
                        [1000, 2000, 1000, 500, 500, 500, 1500],
                    )
                    self.assertEqual(again.stated, (native.auto,) * 7)
                    held = [again.rows[i] for i in again.aligned]
                    if isinstance(align, tuple):
                        edge = {
                            r.rail.shape.rect.y0 + r.rail.shape.rect.y1
                            for r in held
                            if r.rail is not None
                        }
                        self.assertEqual(len(held), 3)
                    else:
                        edge = {
                            r.envelope.y1 if align == "top" else r.envelope.y0
                            for r in held
                        }
                    self.assertEqual(len(edge), 1)
                    envelopes = [f.envelope for f in again.frames]
                    self.assertEqual(
                        [b.x0 - a.x1 for a, b in zip(envelopes, envelopes[1:])],
                        [3000, 3000],
                    )


def _part(placed: native.NativeRows, name: str) -> native.NativeRows:
    """The frame ``name`` of ``placed``, as a placement of its own."""
    frame = next(f for f in placed.frames if f.name == name)
    rows = tuple(r for r in placed.rows if r.frame == name)
    return replace(placed, rows=rows, shapes=frame.shapes)


def _still(*shapes: Shape) -> native.NativeRows:
    """A placement of ``shapes`` alone, of no row's, each standing where it
    is."""
    edges = {s: (("", s.rect.y0), ("", s.rect.y1)) for s in shapes}
    return native.NativeRows((), shapes, {}, (), {}, {}, "", {}, edges=edges)


def _pair(kind: str, rings: int) -> native.Frame:
    """Two rows of one implant, the upper and the lower, of ``kind``
    ("pmos" or "nmos") between their bulk's taps; in a guard ring of them
    where ``rings`` is 1 or more, and in a ring of the other region's taps
    around that where it is 2."""
    net, other = ("vdd", "vss") if kind == "pmos" else ("vss", "vdd")
    first, second = ("MP1", "MP2") if kind == "pmos" else ("MN1", "MN2")
    rows = (
        tap(net, name="top"),
        row(first, name="upper", sd="up"),
        row(second, name="lower", sd="up"),
        tap(net, name="bottom"),
    )
    if rings:
        rows = ring(*rows, name="guard")
    if rings > 1:
        rows = ring(
            tap(other, name="outer_top"),
            *rows,
            tap(other, name="outer_bottom"),
            name="outer",
        )
    return native.frame("pair", *rows)


class ImplantTest(unittest.TestCase):
    def test_an_implants_edge_stands_with_the_row_that_sets_it(self) -> None:
        # Two rows of one implant beside the compensation, alone, in a guard
        # ring and in a ring around that ring, on each PDK. Placed again
        # with the gap between the two pinned 1 um wider, each shape that
        # no row owns, an implant, a well or a ring's tap, has its edges by
        # the rows that set them (`NativeRows.edges`), cut by a ring's
        # columns or drawn by its second ring too, and stands within them,
        # exactly where no implant meets the other halfway, where it stands
        # between the two rows' reaches; and each piece of a ring's columns
        # that reaches the next row has its edges too, exactly its own, its
        # top by that row. On sky130A the rows' gate
        # contacts, below each, cut the PMOS rows' p+ into bands: the lower
        # row's band's top, which the upper row's contacts set, moves with
        # the upper row. sky130A's deck allows a hole in an n-well only over
        # a deep n-well, so it rings no ring of the substrate's taps.
        for pdk, kind, rings in itertools.product(
            testing.PDKS, ("pmos", "nmos"), (0, 1, 2)
        ):
            if (pdk, kind, rings) == ("sky130A", "nmos", 2):
                continue
            with self.subTest(pdk=pdk, kind=kind, rings=rings):
                self.assert_edges_hold(testing.tech(pdk), kind, rings)

    def assert_edges_hold(self, tech: Tech, kind: str, rings: int) -> None:
        """The unowned shapes of `_pair`'s ``kind`` and ``rings``, beside
        the compensation, have their edges, and stand within them placed
        again with the gap between its upper and its lower row 1 um
        wider."""
        mosfets, resistors, capacitors = _devices(tech)
        pair = _pair(kind, rings)

        def placed(at: Any = None) -> native.NativeRows:
            return testing.place_frames(
                tech,
                [pair, _compensation()],
                mosfets,
                resistors=resistors,
                capacitors=capacitors,
                align="top",
                at=at,
            )

        first = placed()
        names = [r.declaration.name for r in first.rows]
        gaps = [
            first.rows[u].envelope.y0 - first.rows[v].envelope.y1
            for u, v in first.adjacent
        ]
        widened = first.adjacent.index((names.index("upper"), names.index("lower")))
        gaps[widened] += 1000
        own = len(pair.rows) - 1
        again = placed([gaps[:own], gaps[own:]])
        drawn = [s for s in first.shapes if s not in first.owners]
        moved = [s for s in again.shapes if s not in again.owners]
        self.assertEqual([s for s in drawn if s not in first.edges], [])
        self.assertEqual(len(drawn), len(moved))
        offset = {r.declaration.name: r.offset for r in again.rows}
        by_contact = 0
        for before, after in zip(drawn, moved, strict=True):
            edges = first.edges[before]
            (low, bottom), (high, top) = edges
            self.assertEqual(again.edges[after], edges)
            self.assertLessEqual(offset[low] + bottom, after.rect.y0)
            self.assertGreaterEqual(offset[high] + top, after.rect.y1)
            if before.layer == "pplus" and offset[high] + top == after.rect.y1:
                by_contact += high == "upper" and after.rect.y1 < offset["upper"]
        # A band below the upper row whose top that row's contacts set.
        cut = bool(tech.rules.mos.poly_contact_to_pplus_nm) and kind == "pmos"
        self.assertEqual(by_contact > 0, cut)
        # A ring's conductor piece that reaches the next row, which a row
        # owns: its edges are its rectangle's, exactly, both as first placed
        # and placed again, its bottom by its owner and its top by the row
        # above, and the same distances above them; the piece beside the
        # widened gap stretches by as much as the rows part.
        start = {r.declaration.name: r.offset for r in first.rows}
        pieces = [s for s in first.shapes if s in first.owners and s in first.edges]
        spread = [s for s in again.shapes if s in again.owners and s in again.edges]
        self.assertEqual(bool(pieces), rings > 0)
        stretched = 0
        for before, after in zip(pieces, spread, strict=True):
            self.assertEqual(again.edges[after], first.edges[before])
            for rows, at, shape in ((first, start, before), (again, offset, after)):
                (low, bottom), (high, top) = rows.edges[shape]
                self.assertEqual(low, rows.owners[shape])
                self.assertNotEqual(high, low)
                self.assertEqual(at[low] + bottom, shape.rect.y0)
                self.assertEqual(at[high] + top, shape.rect.y1)
            (low, _), (high, _) = first.edges[before]
            if (low, high) == ("lower", "upper"):
                parted = (offset["upper"] - offset["lower"]) - (
                    start["upper"] - start["lower"]
                )
                grown = after.rect.height - before.rect.height
                self.assertEqual(grown, parted)
                stretched += parted > 0
        self.assertEqual(stretched > 0, rings > 0)

    def test_frames_face_where_an_implants_farther_row_reads_it(self) -> None:
        # An n+ implant whose bottom meets the p+ below it halfway, at 0 nm,
        # read at the farther row's reach, 200 nm lower: a p+ implant of the
        # frame beside it from 400 to 100 nm below faces it there, which its
        # drawn edge doesn't, and the frames keep their implants from
        # overlapping by the reach that the required gap reads.
        tech = testing.tech("gf180mcuD")
        nplus = Shape("nplus", Rect(0, 0, 1000, 1000))
        left = replace(_still(nplus), edges={nplus: (("", -200), ("", 1000))})
        right = _still(Shape("pplus", Rect(500, -400, 1500, -100)))
        self.assertEqual(facing.clearance(tech, [left], right), 500)
        self.assertEqual(facing.clearance(tech, [_still(nplus)], right), 0)

    def test_implants_of_two_kinds_dont_overlap(self) -> None:
        # No placement of rows and taps on these PDKs is set by it (see
        # rows/facing.rs's `IMPLANTS`): two frames of an implant alone each show it.
        # No rule spaces n+ from p+, so `spacing.clearance` keeps nothing
        # between them; the frames' clearance keeps them from overlapping,
        # touching allowed, and an implant of one kind its own space.
        tech = testing.tech("gf180mcuD")

        def alone(layer: str, rect: Rect) -> native.NativeRows:
            return _still(Shape(layer, rect))

        left = alone("nplus", Rect(0, 0, 1000, 1000))
        for layer, x0, need in (
            ("pplus", 500, 500),  # overlapping by 500 nm
            ("pplus", 1000, 0),  # touching
            ("nplus", 500, 1000 + tech.space("nplus") - 500),
        ):
            with self.subTest(layer=layer, x0=x0):
                right = alone(layer, Rect(x0, 200, x0 + 1000, 800))
                self.assertEqual(
                    clearance(tech, [*left.shapes], [*right.shapes]),
                    need if layer == "nplus" else 0,
                )
                self.assertEqual(facing.clearance(tech, [left], right), need)


class _Nm(int):
    """An int of a subclass of int's, which `isinstance(value, int)` takes."""


class IntSubclassTest(unittest.TestCase):
    def test_a_gap_between_frames_may_be_an_int_s_subclass_s(self) -> None:
        # As native.py took `isinstance(gap, int)`, a bool not: placed as
        # the int, written by its repr; one below 0 refused as an int is.
        tech = testing.tech("gf180mcuD")
        frames = [_first(), _second()]
        plain = _frames(tech, frames, gaps=(300,))
        found = _frames(tech, frames, gaps=(_Nm(300),))
        self.assertEqual(found.shapes, plain.shapes)
        self.assertEqual(found.description, plain.description)
        with self.assertRaisesRegex(RowsError, "is -1; a gap between frames"):
            _frames(tech, frames, gaps=(_Nm(-1),))
        with self.assertRaisesRegex(RowsError, "is True; a gap between frames"):
            _frames(tech, frames, gaps=(True,))

    def test_a_pinned_gap_of_an_int_s_subclass_s_holds_when_placed_again(
        self,
    ) -> None:
        # Pinned above the rules' least, the frames placed again at the gap
        # stated stand there, as at a plain int's, and nearer are refused.
        tech = testing.tech("gf180mcuD")
        mosfets, resistors, capacitors = _devices(tech)

        def again(gap: native.Gap, apart: list[int]) -> native.NativeRows:
            return testing.place_frames(
                tech,
                [_first(), _second(), _compensation()],
                mosfets,
                resistors=resistors,
                capacitors=capacitors,
                gaps=(gap, native.auto),
                align="top",
                apart=apart,
            )

        plain = again(3000, [3000, 4000])
        found = again(_Nm(3000), [3000, 4000])
        self.assertEqual(_between(found), [3000, 4000])
        self.assertEqual(found.shapes, plain.shapes)
        rules = _between(_frames(tech, gaps=(0, 0)))
        with self.assertRaisesRegex(RowsError, "placed again"):
            again(_Nm(3000), rules)


class MisuseTest(unittest.TestCase):
    def test_what_place_frames_refuses(self) -> None:
        tech = testing.tech("gf180mcuD")
        first, second, compensation = _first(), _second(), _compensation()
        cases: list[tuple[str, dict[str, Any], str]] = [
            (
                "one frame",
                {"frames": [first], "gaps": ()},
                "place_frames places two frames or more side by side; one "
                "frame's rows are place_rows's",
            ),
            (
                "a row, not a frame",
                {"frames": [first, cast(Any, tap("vss", name="t"))], "gaps": (0,)},
                r"place_frames accepts only frame\(\.\.\.\) declarations",
            ),
            (
                "a frame's name twice",
                {
                    "frames": [first, native.frame("first", *second.rows)],
                    "gaps": (0,),
                },
                "place_frames repeats frame name 'first'",
            ),
            (
                "a row in two frames",
                {
                    "frames": [
                        first,
                        native.frame("second", tap("vdd", name="power")),
                    ],
                    "gaps": (0,),
                },
                "place_frames places row 'power' in frames 'first' and 'second': "
                "a row's name is unique across the frames",
            ),
            (
                "a capacitor in two frames",
                {
                    "frames": [
                        compensation,
                        native.frame("again", native.Capacitors(("CC",), "c2", "left")),
                    ],
                    "gaps": (0,),
                },
                "place_frames draws CC in frames 'compensation' and 'again'; a "
                "resistor or a capacitor is drawn once",
            ),
            (
                "too few gaps",
                {"gaps": (0,)},
                "place_frames needs one gap between each two neighbouring frames, "
                "left to right: 2 for 3 frames, not 1",
            ),
            (
                "a negative gap",
                {"gaps": (0, -5)},
                "the gap between frames 'second' and 'compensation' is -5; a gap "
                "between frames is a nonnegative whole number of nm, pinned, or at "
                r"least one \(auto, at_least\(n\)\)",
            ),
            (
                "a gap that isn't a number",
                {"gaps": (cast(Any, 1.5), native.auto)},
                "the gap between frames 'first' and 'second' is 1.5; a gap between "
                "frames is a nonnegative whole number of nm",
            ),
            (
                "placed again apart, with too few gaps",
                {"gaps": (native.auto, native.auto), "apart": [1000]},
                "place_frames is placed again with one gap between each two frames",
            ),
            (
                "no alignment",
                {"align": "middle"},
                "place_frames align='middle': frames are aligned at their top "
                "rows' tops",
            ),
            (
                "named rows as a list",
                {"align": ["ground", "ground2", "rz"]},
                r"place_frames align=\['ground', 'ground2', 'rz'\]: frames are "
                "aligned at their top rows' tops",
            ),
            (
                "a named row for each frame but one",
                {"align": ("ground", "ground2")},
                r"place_frames align=\('ground', 'ground2'\) names 2 rows for 3 "
                "frames",
            ),
            (
                "a named row of another frame",
                {"align": ("ground", "ground", "rz")},
                "frame 'second' has no row 'ground' "
                r"\(its rows are power2, source, driver, ground2\)",
            ),
            (
                "a named row without a rail",
                {"align": ("ground", "ground2", "cc")},
                "row 'cc' of frame 'compensation' has no rail; frames align at "
                "named rows' rails",
            ),
            (
                "a rail that isn't a tap row's",
                {"rail_widths": {"load": 600}},
                "place_frames rail_widths names 'load', which is no tap row's name",
            ),
            (
                "a frame's own row twice",
                {
                    "frames": [
                        native.frame(
                            "first", tap("vdd", name="t"), tap("vss", name="t")
                        ),
                        second,
                    ],
                    "gaps": (0,),
                },
                "frame 'first' repeats row name 't'",
            ),
            (
                "a frame's gaps",
                {
                    "frames": [native.frame("first", *first.rows, gaps=(0,)), second],
                    "gaps": (0,),
                },
                "frame 'first' needs one gap per adjacent row pair",
            ),
        ]
        mosfets, resistors, capacitors = _devices(tech)
        for name, given, message in cases:
            arguments: dict[str, Any] = {
                "frames": [first, second, compensation],
                "gaps": (0, 0),
                "align": "top",
            } | given
            with self.subTest(name), self.assertRaisesRegex(RowsError, message):
                testing.place_frames(
                    tech,
                    arguments.pop("frames"),
                    mosfets,
                    resistors=resistors,
                    capacitors=capacitors,
                    **arguments,
                )

    def test_an_error_names_a_frame_and_numbers_its_rows_within_it(self) -> None:
        # A row's problem in the second frame: its path and the listing
        # number the rows as place_frames takes them, frames[1].rows[k], the
        # resistors' row among them, and the listing names the frame.
        tech = testing.tech("gf180mcuD")
        mosfets, resistors, capacitors = _devices(tech)
        second = native.frame(
            "second",
            native.resistors("RZ", name="rz", tap="down"),
            tap("vdd", name="power2"),
            row("MP2 MX", name="source", sd="up"),
            row("MN2", name="driver", sd="down"),
            tap("vss", name="ground2"),
        )
        with self.assertRaises(DeclarationError) as raised:
            testing.place_frames(
                tech,
                [_first(), second],
                mosfets,
                resistors=resistors,
                capacitors=capacitors,
                gaps=(0,),
                align="top",
            )
        self.assertEqual(
            [p.path for p in raised.exception.problems], ["frames[1].rows[2]"]
        )
        problem, listing = str(raised.exception).split("\n\n", 1)
        self.assertIn(
            'row("MP2 MX", sd="up", name="source"): MX is not a MOSFET of the '
            "schematic",
            problem,
        )
        self.assertEqual(
            listing,
            "Rows of frame('second', ...):\n"
            "    resistors('RZ', name='rz', tap='down'),  # frames[1].rows[0]\n"
            '    tap("vdd", name="power2"),  # frames[1].rows[1]\n'
            '    row("MP2 MX", sd="up", name="source"),  # frames[1].rows[2]\n'
            '    row("MN2", sd="down", name="driver"),  # frames[1].rows[3]\n'
            '    tap("vss", name="ground2"),  # frames[1].rows[4]',
        )
        # A problem of a frame's rows as a whole is the frame's, by its name:
        # a frame of tap rows alone, which stand beside no transistor and no
        # passive row.
        alone = native.frame("compensation", tap("vss", name="ground2"))
        with self.assertRaises(DeclarationError) as raised:
            testing.place_frames(
                tech,
                [_first(), alone],
                mosfets,
                resistors=resistors,
                capacitors=capacitors,
                gaps=(0,),
                align="top",
            )
        self.assertEqual([p.path for p in raised.exception.problems], ["frames[1]"])
        self.assertEqual(
            str(raised.exception),
            "frame('compensation', ...): no row has transistors; list the "
            "schematic's MOSFETs in rows\n"
            "\n"
            "Rows of frame('compensation', ...):\n"
            '    tap("vss", name="ground2"),  # frames[1].rows[0]',
        )

    def test_what_a_frame_refuses(self) -> None:
        for name, rows, message in (
            ("1st", (tap("vdd", name="t"),), "a frame's name is a letter or _"),
            ("core", (), "frame\\('core'\\): a frame holds one row or more"),
        ):
            with self.subTest(name), self.assertRaisesRegex(RowsError, message):
                native.frame(name, *rows)
        self.assertEqual(
            repr(native.frame("core", tap("vdd", name="top"), gaps=())),
            'frame(\'core\', tap("vdd", name="top"))',
        )


if __name__ == "__main__":
    unittest.main()
