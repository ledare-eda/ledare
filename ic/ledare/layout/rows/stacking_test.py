"""Tests placing the rows one above the other, and their implants and wells
(`stacking`)."""

from __future__ import annotations

import dataclasses
import unittest
from collections.abc import Mapping, Sequence

from ic.ledare.layout import mos
from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.rows import planning, stacking, testing
from ic.ledare.layout.rows.building import shifted
from ic.ledare.layout.rows.channels import Channel
from ic.ledare.layout.rows.dimensions import dimensions
from ic.ledare.layout.rows.picture import Line
from ic.ledare.layout.tech import Tech


def _row(
    kind: str,
    active: Rect,
    shapes: Sequence[Shape] = (),
    bottom: int | None = None,
    top: int | None = None,
) -> mos.Row:
    """A row of `kind` made for a test: its diffusion at `active`, and
    `shapes`; its extent is as far as they reach, unless `bottom` or `top`
    says otherwise."""
    rects = [active, *(s.rect for s in shapes)]
    return mos.Row(
        shapes=list(shapes),
        terminals=[],
        bottom=min(r.y0 for r in rects) if bottom is None else bottom,
        top=max(r.y1 for r in rects) if top is None else top,
        active=active,
        kind=kind,
    )


def _stack(
    tech: Tech, built: Sequence[mos.Row], counts: Mapping[int, int] | None = None
) -> list[int]:
    """The offsets that `stack` gives `built`, with `counts[i]` tracks in
    channel i (below row i), and none where it doesn't say."""
    counts = counts or {}
    channels = {c: Channel(count=counts.get(c, 0)) for c in range(len(built) + 1)}
    # `stack` needs the planned rows only to count them.
    planned = [
        planning.TapRow(Line(i + 1, tap="x"), "x", "ptap") for i in range(len(built))
    ]
    return stacking.stack(tech, planned, built, channels, dimensions(tech))


def _diffusion_gap(built: Sequence[mos.Row], offsets: Sequence[int], i: int) -> int:
    """How far row i's diffusion is above row i - 1's, once placed."""
    below, above = built[i - 1], built[i]
    return offsets[i] + above.active.y0 - offsets[i - 1] - below.active.y1


def _enclosure(tech: Tech, layer: str, other: str) -> int:
    return tech.enclosure(layer, other).sides


def _gates(past: int, below: int | None = None) -> mos.Row:
    """An NMOS row whose diffusion is 1 um tall, with poly `past` it above,
    and `below` it below (as far as above unless given)."""
    below = past if below is None else below
    poly = Shape("poly", Rect(-100, -below, 100, 1000 + past))
    return _row("nmos", Rect(-500, 0, 500, 1000), [poly])


def _reaches(tech: Tech) -> dict[int, int]:
    """How far the "nplus" implant of `_gates(past)` must reach past its
    diffusion, for each `past`. On GF180MCU, the other implant keeps off a
    gate's poly for 0.32 um from the diffusion (NP.12, PP.12): the implant
    reaches as far along the poly as that, or if the poly ends nearer, a
    grid step past its end, to keep the other implant clear of it; always
    at least as far as it encloses the diffusion. SKY130 has no such
    rule."""
    rule = tech.rules.mos.implant_gate_poly_nm
    enclosure = _enclosure(tech, "nplus", "diff")
    if not rule:
        return dict.fromkeys((100, 300, 500), enclosure)
    # On GF180MCU, 100 nm of poly is within the enclosure, 300 nm within
    # the rule, and 500 nm past it.
    return {100: enclosure, 300: 300 + tech.grid, 500: rule}


class StackTest(unittest.TestCase):
    def test_the_gap_between_rows_holds_their_channel(self) -> None:
        """The bottom row stays where it is, and each row above is on the
        grid, far enough above the one below for the channel's tracks
        between them, with a margin to each row."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                ports = ["a", "y", "vdd", "vss"]
                rows, routes = testing.routes(
                    tech, testing.INVERTER, testing.inverter(tech.pdk), ports
                )
                routing = dimensions(tech)
                offsets = stacking.stack(
                    tech, rows, routes.built, routes.channels, routing
                )
                self.assertEqual(offsets[0], 0)
                for i in range(1, len(rows)):
                    below, above = routes.built[i - 1], routes.built[i]
                    gap = offsets[i] + above.bottom - offsets[i - 1] - below.top
                    count = routes.channels[i].count
                    need = 2 * routing.margin + (count - 1) * routing.pitch
                    self.assertEqual(offsets[i] % tech.grid, 0)
                    self.assertGreaterEqual(gap, need if count else 0)

    def test_a_channel_is_as_tall_as_its_tracks_need(self) -> None:
        """With nothing else between them, two rows are as far apart as the
        tracks of the channel between them need, with a margin from each
        row to the track nearest it, whatever their own coordinates; with
        no tracks, they meet."""
        for name in testing.PDKS:
            tech = testing.tech(name)
            routing = dimensions(tech)
            active = Rect(-500, 0, 500, 1000)
            below = _row("nmos", active, bottom=-300, top=1200)
            above = _row("nmos", active, bottom=-400, top=1100)
            for count in range(4):
                with self.subTest(name, count=count):
                    offsets = _stack(tech, [below, above], {1: count})
                    self.assertEqual(offsets[0], 0)
                    need = 2 * routing.margin + (count - 1) * routing.pitch
                    self.assertEqual(
                        offsets[1] + above.bottom - below.top,
                        tech.snap_up(need) if count else 0,
                    )

    def test_rows_are_on_the_grid_no_nearer_than_they_may_be(self) -> None:
        """A row whose extent ends off the grid: the row above is on the
        grid, rounded away from it."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                routing = dimensions(tech)
                active = Rect(-500, 0, 500, 1000)
                below = _row("nmos", active, top=1203)
                above = _row("nmos", active, bottom=-400)
                offsets = _stack(tech, [below, above], {1: 1})
                self.assertEqual(offsets[1] % tech.grid, 0)
                gap = offsets[1] + above.bottom - below.top
                self.assertGreaterEqual(gap, 2 * routing.margin)
                self.assertLess(gap, 2 * routing.margin + tech.grid)

    def test_rows_keep_the_space_of_a_layer_wherever_their_shapes_are_across(
        self,
    ) -> None:
        """The highest "m1" of the row below is far left of the lowest of
        the row above, which are neither row's first: they keep the space
        of "m1" all the same, and no more."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                active = Rect(-500, 0, 500, 300)
                below = _row(
                    "nmos",
                    active,
                    [
                        Shape("m1", Rect(0, 200, 200, 600)),
                        Shape("m1", Rect(-3000, 300, -2800, 1000)),
                    ],
                )
                above = _row(
                    "nmos",
                    active,
                    [
                        Shape("m1", Rect(0, 400, 200, 900)),
                        Shape("m1", Rect(3000, 50, 3200, 500)),
                    ],
                )
                offsets = _stack(tech, [below, above])
                self.assertEqual(offsets[1] + 50 - 1000, tech.space("m1"))

    def test_rows_keep_the_rules_between_layers_either_way_round(self) -> None:
        """A rule between two layers holds whichever is in the row below,
        though the PDK gives it one way round; shapes of a cut layer keep
        the cut's space; layers with no rule between them may meet."""
        for name in testing.PDKS:
            tech = testing.tech(name)
            cases = {
                ("poly", "diff"): tech.space("poly", "diff"),
                ("diff", "poly"): tech.space("poly", "diff"),
                ("contact", "contact"): tech.cut("contact").space_nm,
                ("m1", "poly"): 0,
            }
            for (low, high), space in cases.items():
                with self.subTest(name, below=low, above=high):
                    active = Rect(-500, 0, 500, 300)
                    below = _row(
                        "nmos", active, [Shape(low, Rect(-100, 300, 100, 500))]
                    )
                    above = _row(
                        "nmos", active, [Shape(high, Rect(-100, -200, 100, 0))]
                    )
                    offsets = _stack(tech, [below, above])
                    self.assertEqual(offsets[1] - 200 - 500, space)

    def test_diffusion_of_other_implants_or_wells_keeps_apart_for_both(
        self,
    ) -> None:
        """Rows of different implants keep their diffusion apart by both
        implants' enclosures of it, and rows in a well and out of one by
        the well's enclosure of the diffusion in it and its space from the
        diffusion outside, whichever needs more (the implants on
        GF180MCU's taps, the well on SKY130's); rows of one implant in one
        well, or both outside wells, may meet."""
        for name in testing.PDKS:
            tech = testing.tech(name)
            # The implants' and the well's enclosures of diffusion and
            # taps, and the well's space from them.
            nplus, pplus, nwell = (
                {a: _enclosure(tech, layer, a) for a in ("diff", "tap")}
                for layer in ("nplus", "pplus", "nwell")
            )
            space = {a: tech.space("nwell", a) for a in ("diff", "tap")}
            cases = {
                ("nmos", "nmos"): 0,
                ("pmos", "pmos"): 0,
                ("nmos", "ptap"): nplus["diff"] + pplus["tap"],
                ("ptap", "nmos"): pplus["tap"] + nplus["diff"],
                ("pmos", "ntap"): pplus["diff"] + nplus["tap"],
                ("ptap", "pmos"): nwell["diff"] + space["tap"],
                ("pmos", "ptap"): nwell["diff"] + space["tap"],
                ("nmos", "ntap"): nwell["tap"] + space["diff"],
                ("nmos", "pmos"): max(
                    nplus["diff"] + pplus["diff"], nwell["diff"] + space["diff"]
                ),
                ("ntap", "ptap"): max(
                    nplus["tap"] + pplus["tap"], nwell["tap"] + space["tap"]
                ),
            }
            for (low, high), gap in cases.items():
                with self.subTest(name, below=low, above=high):
                    built = [
                        _row(low, Rect(-500, 0, 500, 1000)),
                        _row(high, Rect(-500, 0, 500, 1000)),
                    ]
                    offsets = _stack(tech, built)
                    self.assertEqual(_diffusion_gap(built, offsets, 1), gap)

    def test_rows_keep_their_implants_reach_along_the_gates_poly(self) -> None:
        """A transistor row's implant reaches along its gates' poly (see
        `_reaches`) above and below its diffusion, and a tap row's other
        implant keeps clear of it. The transistor row's extent is its
        diffusion's, so that only the implants keep the rows apart."""
        for name in testing.PDKS:
            tech = testing.tech(name)
            for past, reach in _reaches(tech).items():
                with self.subTest(name, past=past):
                    gates = dataclasses.replace(_gates(past), bottom=0, top=1000)
                    taps = _row("ptap", Rect(-500, 0, 500, 300))
                    for built in ([gates, taps], [taps, gates]):
                        offsets = _stack(tech, built)
                        self.assertEqual(
                            _diffusion_gap(built, offsets, 1),
                            reach + _enclosure(tech, "pplus", "tap"),
                        )

    def test_a_tap_row_keeps_clear_of_the_implants_reach_on_its_side(self) -> None:
        """A transistor row whose poly reaches 500 nm past its diffusion
        above it and 100 nm below: a tap row above it keeps clear of how
        far its implant reaches above, and one below it, of how far it
        reaches below (on GF180MCU, the rule and the enclosure)."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                reach = _reaches(tech)
                gates = dataclasses.replace(_gates(500, below=100), bottom=0, top=1000)
                taps = _row("ptap", Rect(-500, 0, 500, 300))
                tap = _enclosure(tech, "pplus", "tap")
                for built, gap in (
                    ([gates, taps], reach[500] + tap),
                    ([taps, gates], reach[100] + tap),
                ):
                    offsets = _stack(tech, built)
                    self.assertEqual(_diffusion_gap(built, offsets, 1), gap)

    def test_a_new_well_keeps_the_space_of_wells_from_the_last_one_below(
        self,
    ) -> None:
        """Between thin NMOS rows, each PMOS row's well keeps the space of
        wells from the last well below it, though they could be on one
        net; a well far enough above the last needs nothing more, and a
        row in the well of the row below starts no new well."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                reach = _enclosure(tech, "nwell", "diff")
                thin = _row("nmos", Rect(-500, 0, 500, 300))
                pmos = _row("pmos", Rect(-500, 0, 500, 1000))
                offsets = _stack(tech, [pmos, thin, pmos, thin, pmos])
                wells = [
                    (offsets[i] - reach, offsets[i] + 1000 + reach) for i in (0, 2, 4)
                ]
                for (_, top), (bottom, _) in zip(wells, wells[1:]):
                    self.assertEqual(bottom - top, tech.space("nwell"))
                # A tall NMOS row is enough: the PMOS row above it is as near
                # as their implants and the well's edge allow.
                tall = _row("nmos", Rect(-500, 0, 500, 3000))
                built = [pmos, tall, pmos]
                offsets = _stack(tech, built)
                plain = _stack(tech, built[1:])
                self.assertEqual(
                    _diffusion_gap(built, offsets, 2),
                    _diffusion_gap(built[1:], plain, 1),
                )
                # The well tap starts a well; the PMOS row above it is in it.
                ntap = _row("ntap", Rect(-500, 0, 500, 300))
                built = [pmos, thin, ntap, pmos]
                offsets = _stack(tech, built)
                self.assertEqual(
                    offsets[2] - _enclosure(tech, "nwell", "tap") - (1000 + reach),
                    tech.space("nwell"),
                )
                self.assertEqual(
                    _diffusion_gap(built, offsets, 3),
                    _enclosure(tech, "nplus", "tap")
                    + _enclosure(tech, "pplus", "diff"),
                )


class ImplantsAndWellsTest(unittest.TestCase):
    def test_a_run_of_rows_of_one_implant_is_under_one_implant(self) -> None:
        """Two NMOS rows of different widths, outside wells: one "nplus"
        shape over both, past the diffusion of either by its enclosure,
        and no well."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                placed = [
                    _row("nmos", Rect(-1000, 0, 1000, 1000)),
                    _row("nmos", Rect(-2000, 2000, 500, 3000)),
                ]
                enclosure = _enclosure(tech, "nplus", "diff")
                self.assertEqual(
                    stacking.implants_and_wells(tech, placed),
                    [Shape("nplus", Rect(-2000, 0, 1000, 3000).grown(enclosure))],
                )

    def test_a_runs_implant_reaches_across_as_far_as_any_of_its_rows_needs(
        self,
    ) -> None:
        """A well tap below an NMOS row, and a substrate tap below a PMOS
        row: each implant reaches across all the rows' diffusion, past it
        by the larger of its enclosures of the run's taps and transistors
        (on GF180MCU, the transistors', though the taps are first)."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                placed = [
                    _row("ntap", Rect(0, 0, 1000, 300)),
                    _row("nmos", Rect(-2000, 1000, 1000, 2000)),
                    _row("ptap", Rect(0, 3000, 1000, 3300)),
                    _row("pmos", Rect(-1000, 4000, 1500, 5000)),
                ]
                shapes = stacking.implants_and_wells(tech, placed)
                for layer in ("nplus", "pplus"):
                    enclosure = max(
                        _enclosure(tech, layer, "tap"), _enclosure(tech, layer, "diff")
                    )
                    (implant,) = [s.rect for s in shapes if s.layer == layer]
                    self.assertEqual(
                        (implant.x0, implant.x1), (-2000 - enclosure, 1500 + enclosure)
                    )

    def test_a_transistor_rows_implant_reaches_along_its_gates_poly(self) -> None:
        """A row alone: its implant reaches past its diffusion as far as
        `_reaches` says, above and below, and across it by its enclosure."""
        for name in testing.PDKS:
            tech = testing.tech(name)
            enclosure = _enclosure(tech, "nplus", "diff")
            for past, reach in _reaches(tech).items():
                with self.subTest(name, past=past):
                    gates = _gates(past)
                    self.assertEqual(
                        stacking.implants_and_wells(tech, [gates]),
                        [
                            Shape(
                                "nplus",
                                Rect(
                                    gates.active.x0 - enclosure,
                                    gates.active.y0 - reach,
                                    gates.active.x1 + enclosure,
                                    gates.active.y1 + reach,
                                ),
                            )
                        ],
                    )

    def test_the_implants_of_neighbouring_runs_meet_halfway(self) -> None:
        """NMOS rows below and above two rows of substrate taps: three
        implants, each across all the rows' diffusion and past it by its
        own enclosure, the taps' meeting the transistors' halfway between
        the edges each must reach. (The rows are where those are on the
        grid.)"""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                placed = [
                    _row("nmos", Rect(-1000, 0, 1000, 1000)),
                    _row("ptap", Rect(0, 2000, 1000, 2300)),
                    _row("ptap", Rect(0, 2600, 1000, 2900)),
                    _row("nmos", Rect(-2000, 4000, 500, 5000)),
                ]
                n = _enclosure(tech, "nplus", "diff")
                p = _enclosure(tech, "pplus", "tap")
                low = (1000 + n + 2000 - p) // 2
                high = (2900 + p + 4000 - n) // 2
                self.assertEqual((low % tech.grid, high % tech.grid), (0, 0))
                self.assertEqual(
                    stacking.implants_and_wells(tech, placed),
                    [
                        Shape("nplus", Rect(-2000 - n, -n, 1000 + n, low)),
                        Shape("pplus", Rect(-2000 - p, low, 1000 + p, high)),
                        Shape("nplus", Rect(-2000 - n, high, 1000 + n, 5000 + n)),
                    ],
                )

    def test_a_well_covers_each_run_of_rows_in_one_from_edge_to_edge(self) -> None:
        """Two wells, each a PMOS row and its tap, apart: an "nwell" over
        each, from its first row's diffusion to its last's, past each by
        its enclosure, and across all the rows' diffusion, from the bottom
        row's left edge to the right edge of an NMOS row outside the wells,
        past it by the most any row in a well needs."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                placed = [
                    _row("ntap", Rect(-4000, 0, 1000, 300)),
                    _row("pmos", Rect(-1000, 1000, 1000, 2000)),
                    _row("ptap", Rect(0, 3000, 1000, 3300)),
                    _row("nmos", Rect(-3000, 4000, 2000, 5000)),
                    _row("pmos", Rect(-500, 6000, 500, 7000)),
                    _row("ntap", Rect(0, 8000, 1000, 8300)),
                ]
                diff = _enclosure(tech, "nwell", "diff")
                tap = _enclosure(tech, "nwell", "tap")
                reach = max(diff, tap)
                wells = [
                    s
                    for s in stacking.implants_and_wells(tech, placed)
                    if s.layer == "nwell"
                ]
                self.assertEqual(
                    wells,
                    [
                        Shape(
                            "nwell",
                            Rect(-4000 - reach, -tap, 2000 + reach, 2000 + diff),
                        ),
                        Shape(
                            "nwell",
                            Rect(-4000 - reach, 6000 - diff, 2000 + reach, 8300 + tap),
                        ),
                    ],
                )

    def test_stacked_rows_keep_the_rules_of_their_implants_and_wells(self) -> None:
        """Real rows, routed and stacked, two wells apart and NMOS rows
        between them: each row's diffusion is in its implant, past it by
        the enclosure, and the implants meet without overlapping from the
        bottom to the top; the other implant keeps off the gates' poly as
        far as the rule (on GF180MCU); and the wells enclose the diffusion
        in them, keep their space from that outside them, and from each
        other."""
        picture = "tap vdd\nMP\nMN\ntap vss\nMP2\ntap vdd"
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                devices = testing.inverter(tech.pdk)
                devices["MP2"] = devices["MP"]
                rows, routes = testing.routes(tech, picture, devices, [])
                offsets = stacking.stack(
                    tech, rows, routes.built, routes.channels, dimensions(tech)
                )
                placed = [shifted(r, 0, dy) for r, dy in zip(routes.built, offsets)]
                shapes = stacking.implants_and_wells(tech, placed)
                implants = sorted(
                    (s for s in shapes if s.layer != "nwell"), key=lambda s: s.rect.y0
                )
                for below, above in zip(implants, implants[1:]):
                    self.assertNotEqual(below.layer, above.layer)
                    self.assertEqual(below.rect.y1, above.rect.y0)
                wells = [s.rect for s in shapes if s.layer == "nwell"]
                self.assertEqual(len(wells), 2)
                self.assertGreaterEqual(wells[1].y0 - wells[0].y1, tech.space("nwell"))
                rule = tech.rules.mos.implant_gate_poly_nm
                for r in placed:
                    layer = "tap" if r.kind.endswith("tap") else "diff"
                    implant = "nplus" if r.kind in ("nmos", "ntap") else "pplus"
                    enclosed = r.active.grown(_enclosure(tech, implant, layer))
                    self.assertTrue(
                        any(
                            s.layer == implant and s.rect.contains(enclosed)
                            for s in shapes
                        )
                    )
                    if planning.in_well(r.kind):
                        enclosed = r.active.grown(_enclosure(tech, "nwell", layer))
                        self.assertTrue(any(w.contains(enclosed) for w in wells))
                    else:
                        space = tech.space("nwell", layer)
                        for w in wells:
                            self.assertGreaterEqual(
                                max(w.y0 - r.active.y1, r.active.y0 - w.y1), space
                            )
                    if not rule:
                        continue
                    others = [s.rect for s in implants if s.layer != implant]
                    for poly in [s.rect for s in r.shapes if s.layer == "poly"]:
                        # Up to the rule from the diffusion, or to the
                        # poly's end, edges included, if it ends nearer.
                        top = min(poly.y1 + tech.grid, r.active.y1 + rule)
                        bottom = max(poly.y0 - tech.grid, r.active.y0 - rule)
                        for other in others:
                            self.assertTrue(other.y0 >= top or other.y1 <= bottom)


if __name__ == "__main__":
    unittest.main()
