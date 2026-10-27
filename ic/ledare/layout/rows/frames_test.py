"""Frames side by side in native placement (`native.place_frames`): each
frame's rows placed as `native.place` places one frame's, the frames
aligned at their top rows' tops or their bottom rows' bottoms, each as
near the frames before it as the rules between their shapes allow, or a
pinned distance from the one before."""

from __future__ import annotations

import unittest
from collections.abc import Sequence
from typing import Any, cast

from ic.ledare import units
from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.rows import native, testing
from ic.ledare.layout.rows.plan import RowsError, row, tap
from ic.ledare.layout.spacing import clearance
from ic.ledare.layout.tech import Tech
from ic.ledare.schematic.schematic import Netlist, ground, inp, out, supply

_Devices = tuple[
    dict[str, circuit_pb2.Mosfet],
    dict[str, circuit_pb2.PdkResistor],
    dict[str, circuit_pb2.PdkCapacitor],
]


def _devices(tech: Tech) -> _Devices:
    """A two-stage amplifier's: a first stage of 2 um wide transistors, a
    second of 4 um wide ones, and a MIM capacitor and a resistor between
    them."""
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
    cap = pdk.capacitor_class("mim").capacitor(w=units.um(6), l=units.um(5))
    netlist.add("CC", cap, a="z", b="out")
    unit = pdk.resistor_class("poly_high").resistor(l=units.um(4))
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
        native.capacitors("CC", name="cc", contacts="left"),
        native.resistors("RZ", name="rz", flipped=("RZ",)),
    )


def _frames(
    tech: Tech,
    frames: Sequence[native.Frame] | None = None,
    gaps: Sequence[native.Gap] = (0, 0),
    align: str = "top",
) -> native.NativeRows:
    mosfets, resistors, capacitors = _devices(tech)
    return native.place_frames(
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
    return native.place(
        tech, frame.rows, mosfets, resistors=resistors, capacitors=capacitors
    )


def _overlap(a: Rect, b: Rect) -> bool:
    return a.x0 < b.x1 and b.x0 < a.x1 and a.y0 < b.y1 and b.y0 < a.y1


class PlacementTest(unittest.TestCase):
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

    def test_frames_stand_as_near_as_the_rules_between_their_shapes_allow(
        self,
    ) -> None:
        # With gaps of 0, each frame stands where its shapes keep the rules
        # from those of every frame before it, a grid step further left
        # breaking them; n+ and p+ implants don't overlap, and every shape
        # keeps a passive row's clearance from its envelope.
        for pdk in testing.PDKS:
            for align in ("top", "bottom"):
                with self.subTest(pdk=pdk, align=align):
                    tech = testing.tech(pdk)
                    placed = _frames(tech, align=align)
                    for k in range(1, len(placed.frames)):
                        left = [s for f in placed.frames[:k] for s in f.shapes]
                        right = list(placed.frames[k].shapes)
                        self.assertEqual(clearance(tech, left, right), 0)
                        nearer = native._clearance(
                            tech,
                            [_part(placed, f.name) for f in placed.frames[:k]],
                            native._shifted(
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
                    for passive in placed.rows:
                        if not passive.clearance:
                            continue
                        box = passive.envelope.grown(passive.clearance)
                        for other in placed.frames:
                            if other.name == passive.frame:
                                continue
                            for s in other.shapes:
                                self.assertFalse(_overlap(box, s.rect), s)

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
            for align in ("top", "bottom"):
                with self.subTest(pdk=pdk, align=align):
                    tech = testing.tech(pdk)
                    mosfets, resistors, capacitors = _devices(tech)
                    frames = [_first(), _second(), _compensation()]
                    again = native.place_frames(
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
                    ends = [
                        again.rows[
                            [r.declaration.name for r in again.rows].index(
                                f.rows[0 if align == "top" else -1]
                            )
                        ].envelope
                        for f in again.frames
                    ]
                    edge = {e.y1 if align == "top" else e.y0 for e in ends}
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
    return native.NativeRows(
        rows,
        frame.shapes,
        {},
        (),
        {},
        {},
        "",
        {},
        owners={s: r for s, r in placed.owners.items() if r in frame.rows},
    )


class ImplantTest(unittest.TestCase):
    def test_implants_of_two_kinds_dont_overlap(self) -> None:
        # No placement of rows and taps on these PDKs is set by it (see
        # native._IMPLANTS): two frames of an implant alone each show it.
        # No rule spaces n+ from p+, so `spacing.clearance` keeps nothing
        # between them; the frames' clearance keeps them from overlapping,
        # touching allowed, and an implant of one kind its own space.
        tech = testing.tech("gf180mcuD")

        def alone(layer: str, rect: Rect) -> native.NativeRows:
            return native.NativeRows((), (Shape(layer, rect),), {}, (), {}, {}, "", {})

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
                self.assertEqual(native._clearance(tech, [left], right), need)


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
                        native.frame(
                            "again", native.capacitors("CC", name="c2", contacts="left")
                        ),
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
                "a free gap",
                {"gaps": (native.at_least(5000), 0)},
                r"place_frames: the gap between frames 'first' and 'second' is "
                r"at_least\(5000\), but a gap between frames is pinned, a number "
                "of nm, which the routing doesn't widen: state 5000, or 0 for as "
                "near as the rules between their shapes allow",
            ),
            (
                "auto",
                {"gaps": (0, native.auto)},
                "the gap between frames 'second' and 'compensation' is auto, but",
            ),
            (
                "a negative gap",
                {"gaps": (0, -5)},
                "the gap between frames 'second' and 'compensation' is -5; a gap "
                "between frames is a nonnegative whole number of nm",
            ),
            (
                "no alignment",
                {"align": "middle"},
                "place_frames align='middle': frames are aligned at their top "
                "rows' tops",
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
                native.place_frames(
                    tech,
                    arguments.pop("frames"),
                    mosfets,
                    resistors=resistors,
                    capacitors=capacitors,
                    **arguments,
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
