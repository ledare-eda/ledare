"""Tests placing the rows one above the other, and their implants and wells
(`stacking`)."""

from __future__ import annotations

import dataclasses
import unittest
from collections.abc import Sequence

from ic.ledare.layout.cell import Shape
from ic.ledare.layout.devices import mos
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.rows import stacking, taps, testing
from ic.ledare.layout.tech import Tech, TechError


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


def _stack(tech: Tech, built: Sequence[mos.Row]) -> list[int]:
    """The offsets that `native_offsets` gives `built`, with no gap asked
    for between them."""
    return stacking.native_offsets(tech, built, [0] * (len(built) - 1))


def _head_contacts(*contacts: Rect) -> list[Shape]:
    """Contacts inside one head's poly, in the given order."""
    return [
        Shape("poly", Rect.bounding(contacts).grown(50)),
        *(Shape("contact", c) for c in contacts),
    ]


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


def _two_wells() -> list[mos.Row]:
    """Two wells' rows, each a PMOS row and its tap, apart, and an NMOS row
    between them, wider than both."""
    return [
        _row("ntap", Rect(-4000, 0, 1000, 300)),
        _row("pmos", Rect(-1000, 1000, 1000, 2000)),
        _row("ptap", Rect(0, 3000, 1000, 3300)),
        _row("nmos", Rect(-3000, 4000, 2000, 5000)),
        _row("pmos", Rect(-500, 6000, 500, 7000)),
        _row("ntap", Rect(0, 8000, 1000, 8300)),
    ]


class StackTest(unittest.TestCase):
    def test_gate_contacts_keep_clear_of_a_neighbouring_rows_pplus(self) -> None:
        """A head facing another row keeps its contacts clear of the
        other row's enclosed diffusion, whether both implants are p+ or
        not, and whether the head faces up or down. P-diffusion has no
        contact-tap spacing rule; at 160 nm, the clearance and enclosure
        together exceed that rule at taps too."""
        for clearance in (110, 160):
            tech = testing.varied(
                "sky130A",
                change=lambda d: setattr(
                    d.layout.mos, "poly_contact_to_pplus_nm", clearance
                ),
            )
            for kind in ("nmos", "pmos"):
                for other in ("ptap", "pmos"):
                    for up in (False, True):
                        with self.subTest(
                            clearance=clearance, kind=kind, other=other, up=up
                        ):
                            contact = (
                                Rect(-85, 2000, 85, 2170)
                                if up
                                else Rect(-85, -1170, 85, -1000)
                            )
                            heads = _row(
                                kind, Rect(-500, 0, 500, 1000), _head_contacts(contact)
                            )
                            active = Rect(-500, 0, 500, 1000)
                            neighbour = _row(
                                other,
                                active,
                                [Shape("tap" if other == "ptap" else "diff", active)],
                            )
                            built = [heads, neighbour] if up else [neighbour, heads]
                            offsets = _stack(tech, built)
                            self.assertEqual(
                                _diffusion_gap(built, offsets, 1),
                                1170
                                + clearance
                                + _enclosure(
                                    tech, "pplus", "tap" if other == "ptap" else "diff"
                                ),
                            )

    def test_gate_contacts_need_no_extra_space_from_nplus(self) -> None:
        """Only p+ implant keeps off poly contacts: an n+ neighbour's
        diffusion needs the same gap with and without the rule."""
        tech = testing.tech("sky130A")
        without_rule = testing.varied(
            "sky130A",
            change=lambda d: d.layout.mos.ClearField("poly_contact_to_pplus_nm"),
        )
        for kind in ("nmos", "pmos"):
            for other in ("nmos", "ntap"):
                for up in (False, True):
                    with self.subTest(kind=kind, other=other, up=up):
                        contact = (
                            Rect(-85, 2000, 85, 2170)
                            if up
                            else Rect(-85, -1170, 85, -1000)
                        )
                        heads = _row(
                            kind, Rect(-500, 0, 500, 1000), _head_contacts(contact)
                        )
                        neighbour = _row(other, Rect(-500, 0, 500, 1000))
                        a, b = (heads, neighbour) if up else (neighbour, heads)
                        self.assertEqual(
                            stacking._active_gap(tech, a, b),
                            stacking._active_gap(without_rule, a, b),
                        )

    def test_poly_contacts_overlap_poly_whatever_the_active_bounds(self) -> None:
        """A contact without poly is ignored even outside the active
        bounds; one on poly is selected even within those bounds."""
        on_poly = Rect(-85, 600, 85, 770)
        row = _row(
            "nmos",
            Rect(-500, 0, 500, 1000),
            [
                *_head_contacts(on_poly),
                Shape("contact", Rect(-85, 2000, 85, 2170)),
                Shape("contact", Rect(135, 600, 305, 770)),
                Shape("mcon", on_poly),
            ],
        )
        self.assertEqual(stacking.poly_contacts(row), [on_poly])

    def test_rows_are_on_the_grid_no_nearer_than_they_may_be(self) -> None:
        """A row whose extent ends off the grid, with a gap asked for above
        it: the row above is on the grid, rounded away from it."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                # A gap that the rules between the rows ask for less than.
                asked = 1000
                active = Rect(-500, 0, 500, 1000)
                below = _row("nmos", active, top=1203)
                above = _row("nmos", active, bottom=-400)
                offsets = stacking.native_offsets(tech, [below, above], [asked])
                self.assertEqual(offsets[1] % tech.grid, 0)
                gap = offsets[1] + above.bottom - below.top
                self.assertGreaterEqual(gap, asked)
                self.assertLess(gap, asked + tech.grid)

    def test_rows_keep_the_space_of_a_layer_wherever_their_shapes_are_across(
        self,
    ) -> None:
        """The highest "m1" of the row below is far left of the lowest of
        the row above, which are neither row's first: they keep the drawn
        space of "m1" all the same (`Tech.drawn_space`), and no more."""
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
                self.assertEqual(offsets[1] + 50 - 1000, tech.drawn_space("m1"))

    def test_rows_keep_the_rules_between_layers_either_way_round(self) -> None:
        """A rule between two layers holds whichever is in the row below,
        at its drawn space (`Tech.drawn_space`), though the PDK gives it
        one way round; shapes of a cut layer keep the cut's space; layers
        with no rule between them may meet."""
        for name in testing.PDKS:
            tech = testing.tech(name)
            cases = {
                ("poly", "diff"): tech.drawn_space("poly", "diff"),
                ("diff", "poly"): tech.drawn_space("poly", "diff"),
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
    def test_clearance_that_leaves_a_cut_below_implant_space_is_refused(self) -> None:
        """170 nm contacts and 100 nm clearances leave 370 nm, below
        p+ implant's 380 nm space; 105 nm clearances just meet it."""
        row = _row(
            "pmos",
            Rect(-1000, 0, 1000, 1000),
            _head_contacts(Rect(-85, -405, 85, -235)),
        )
        for clearance in (100, 105):
            tech = testing.varied(
                "sky130A",
                change=lambda d: setattr(
                    d.layout.mos, "poly_contact_to_pplus_nm", clearance
                ),
            )
            with self.subTest(clearance=clearance):
                if clearance == 100:
                    with self.assertRaisesRegex(
                        TechError, "cut 370 nm tall.*380 nm space"
                    ):
                        stacking.implants_and_wells(tech, [row])
                else:
                    self.assertTrue(stacking.implants_and_wells(tech, [row]))

    def test_cutting_must_leave_each_rows_required_enclosure(self) -> None:
        """A cut that leaves no margin, too little, or no band containing
        the diffusion is a placement error, on either side of a row."""
        tech = testing.tech("sky130A")
        for margin in (-10, 0, 120, 125):
            for up in (False, True):
                with self.subTest(margin=margin, up=up):
                    contact = (
                        Rect(-85, 1110 + margin, 85, 1280 + margin)
                        if up
                        else Rect(-85, -280 - margin, 85, -110 - margin)
                    )
                    row = _row(
                        "pmos", Rect(-1000, 0, 1000, 1000), _head_contacts(contact)
                    )
                    if margin < 125:
                        with self.assertRaisesRegex(
                            AssertionError, r"p\+ implant does not enclose"
                        ):
                            stacking.implants_and_wells(tech, [row])
                    else:
                        self.assertTrue(stacking.implants_and_wells(tech, [row]))

    def test_facing_heads_leave_no_implant_in_a_diffusionless_sliver(self) -> None:
        """Two PMOS rows' heads face into one p+ run. A 260 nm sliver
        between their clearances has no diffusion and must be dropped."""
        placed = [
            _row(
                "pmos",
                Rect(-1000, 0, 1000, 1000),
                _head_contacts(Rect(-85, 1400, 85, 1570)),
            ),
            _row(
                "pmos",
                Rect(-1000, 3000, 1000, 4000),
                _head_contacts(Rect(-85, 2050, 85, 2220)),
            ),
        ]
        bands = [
            s.rect
            for s in stacking.implants_and_wells(testing.tech("sky130A"), placed)
            if s.layer == "pplus"
        ]
        self.assertEqual(
            bands, [Rect(-1125, -125, 1125, 1290), Rect(-1125, 2330, 1125, 4125)]
        )

    def test_two_contact_rows_are_cut_in_geometric_order(self) -> None:
        """A head has two rows of contacts, listed highest first. Their
        overlapping clearances make one 730 nm gap between p+ bands."""
        placed = [
            _row(
                "pmos",
                Rect(-1000, 0, 1000, 1000),
                _head_contacts(Rect(-85, 1740, 85, 1910), Rect(-85, 1400, 85, 1570)),
            ),
            _row("pmos", Rect(-1000, 3000, 1000, 4000)),
        ]
        bands = [
            s.rect
            for s in stacking.implants_and_wells(testing.tech("sky130A"), placed)
            if s.layer == "pplus"
        ]
        self.assertEqual(
            bands, [Rect(-1125, -125, 1125, 1290), Rect(-1125, 2020, 1125, 4125)]
        )

    def test_placed_rows_hold_contact_clearance_and_implant_enclosure(self) -> None:
        """Finished placement holds the descriptor's clearance, including
        one larger than SKY130's, for both turnings and dummy heads.
        Implants still enclose every diffusion and tap, without overlap.
        """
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

    def test_pplus_bands_keep_clear_of_own_and_neighbouring_gate_contacts(self) -> None:
        """A p+ run of taps and two PMOS rows has heads within it and
        NMOS heads reaching into it at both ends. No band without
        diffusion survives, even where a head leaves a narrow scrap."""
        placed = [
            _row(
                "nmos",
                Rect(-1000, 0, 1000, 1000),
                _head_contacts(Rect(-85, 1400, 85, 1570)),
            ),
            _row("ptap", Rect(-1000, 2000, 1000, 2300)),
            _row(
                "pmos",
                Rect(-1000, 4000, 1000, 5000),
                _head_contacts(Rect(-85, 3595, 85, 3765)),
            ),
            _row(
                "pmos",
                Rect(-1000, 7000, 1000, 8000),
                _head_contacts(Rect(-85, 6595, 85, 6765)),
            ),
            _row(
                "nmos",
                Rect(-1000, 10000, 1000, 11000),
                _head_contacts(Rect(-85, 8500, 85, 8670)),
            ),
        ]
        tech = testing.tech("sky130A")
        shapes = stacking.implants_and_wells(tech, placed)
        bands = [s.rect for s in shapes if s.layer == "pplus"]
        self.assertEqual(
            bands,
            [
                Rect(-1125, 1680, 1125, 3485),
                Rect(-1125, 3875, 1125, 6485),
                Rect(-1125, 6875, 1125, 8390),
            ],
        )
        for row in placed[1:4]:
            self.assertTrue(any(b.contains(row.active.grown(125)) for b in bands))
        for lower, upper in zip(bands, bands[1:]):
            self.assertGreaterEqual(upper.y0 - lower.y1, tech.space("pplus"))
        # A descriptor without the rule keeps the original rectangle.
        without_rule = testing.varied(
            "sky130A",
            change=lambda d: d.layout.mos.ClearField("poly_contact_to_pplus_nm"),
        )
        self.assertEqual(
            [
                s.rect
                for s in stacking.implants_and_wells(without_rule, placed)
                if s.layer == "pplus"
            ],
            [Rect(-1125, 1500, 1125, 9000)],
        )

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
                placed = _two_wells()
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

    def test_the_wells_alone_are_those_drawn_with_the_implants(self) -> None:
        """The wells that `wells` draws without the implants, each with its
        edges, are those that `edged` draws with them: of two wells' rows
        and an NMOS row between them."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                placed = _two_wells()
                edged = stacking.edged(tech, placed)
                wells = stacking.wells(tech, placed)
                self.assertEqual(len(wells), 2)
                self.assertEqual(wells, [w for w in edged if w[0].layer == "nwell"])


# The columns' taps, left and right, each 300 nm wide, of a ring 6 um wide
# from 0 to 4.3 um (`_ring`) and of a ring around it 10 um wide from -2 um to
# 6.3 um (`_around`).
_INNER = (Rect(-3000, 0, -2700, 4300), Rect(2700, 0, 3000, 4300))
_OUTER = (Rect(-5000, -2000, -4700, 6300), Rect(4700, -2000, 5000, 6300))


def _ring(kind: str, inside: str) -> list[mos.Row]:
    """A ring of `kind`'s taps 6 um wide around a row of `inside`."""
    return [
        _row(kind, Rect(-3000, 0, 3000, 300)),
        _row(inside, Rect(-1000, 1500, 1000, 2500)),
        _row(kind, Rect(-3000, 4000, 3000, 4300)),
    ]


def _around(kind: str, ring: list[mos.Row]) -> list[mos.Row]:
    """`ring`'s rows in a ring of `kind`'s taps 10 um wide around it."""
    return [
        _row(kind, Rect(-5000, -2000, 5000, -1700)),
        *ring,
        _row(kind, Rect(-5000, 6000, 5000, 6300)),
    ]


def _nwells(
    tech: Tech,
    placed: Sequence[mos.Row],
    columns: Sequence[stacking.RingColumns] = (),
    seconds: Sequence[stacking.Second] = (),
) -> list[tuple[Shape, tuple[stacking.Edge, stacking.Edge]]]:
    """The n-wells that `edged` draws of `placed` with these rings, each
    with its edges."""
    return [
        w
        for w in stacking.edged(tech, placed, columns, seconds)
        if w[0].layer == "nwell"
    ]


class RingWellsTest(unittest.TestCase):
    """`edged` draws its wells from `wells`, then the rings': each well and
    each edge's row is written here from the rules, and the tap distance's
    drawing (`taps.drawing`), which reads no ring's wells, reads the wells
    alone, as it read the n-wells of `implants_and_wells` before."""

    def assert_drawn_alone(
        self, tech: Tech, placed: Sequence[mos.Row], wells: Sequence[Rect]
    ) -> None:
        """`taps.drawing` reads `wells`, the n-wells of `implants_and_wells`
        with no ring."""
        drawn = taps.drawing(tech, placed).wells
        self.assertEqual(drawn, tuple(wells))
        before = stacking.implants_and_wells(tech, placed)
        self.assertEqual(drawn, tuple(s.rect for s in before if s.layer == "nwell"))

    def test_a_guard_rings_columns_leave_its_well_as_it_was(self) -> None:
        """A ring of a well's taps around a PMOS row: one well from the
        bottom tap row's diffusion to the top's, past each by the tap's
        enclosure, each edge by that row, and across the rows past them by
        the most that a row needs; the columns' implant, of their taps'
        height grown by its enclosure, from the bottom tap row to the top."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                low, _, high = placed = _ring("ntap", "pmos")
                tap = _enclosure(tech, "nwell", "tap")
                reach = max(_enclosure(tech, "nwell", "diff"), tap)
                columns = stacking.RingColumns(
                    _INNER, "nplus", (-2500, 2500), (low, high)
                )
                well = Rect(-3000 - reach, -tap, 3000 + reach, 4300 + tap)
                edges = (stacking.Edge(low, -tap), stacking.Edge(high, 4300 + tap))
                self.assertEqual(
                    _nwells(tech, placed, [columns]), [(Shape("nwell", well), edges)]
                )
                n = _enclosure(tech, "nplus", "tap")
                span = (stacking.Edge(low, -n), stacking.Edge(high, 4300 + n))
                drawn = stacking.edged(tech, placed, [columns])
                for rect in (
                    Rect(-3000 - n, -n, -2500, 4300 + n),
                    Rect(2500, -n, 3000 + n, 4300 + n),
                ):
                    self.assertIn((Shape("nplus", rect), span), drawn)
                self.assert_drawn_alone(tech, placed, [well])

    def test_a_substrate_ring_stops_the_well_inside_at_the_inner_columns(
        self,
    ) -> None:
        """A ring of the substrate's taps around a ring of a well's taps
        around a PMOS row: the well, which would stand across all the rows,
        stands past the inner ring's taps by the tap's enclosure alone, its
        edges by the inner ring's tap rows."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                placed = _around("ptap", _ring("ntap", "pmos"))
                outer_low, low, _, high, outer_high = placed
                tap = _enclosure(tech, "nwell", "tap")
                reach = max(_enclosure(tech, "nwell", "diff"), tap)
                inner = Rect(-3000, 0, 3000, 4300)
                second = stacking.Second("ptap", _OUTER, (outer_low, outer_high), inner)
                edges = (stacking.Edge(low, -tap), stacking.Edge(high, 4300 + tap))
                stopped = Rect(-3000 - tap, -tap, 3000 + tap, 4300 + tap)
                self.assertEqual(
                    _nwells(tech, placed, seconds=[second]),
                    [(Shape("nwell", stopped), edges)],
                )
                across = Rect(-5000 - reach, -tap, 5000 + reach, 4300 + tap)
                self.assertEqual(
                    stacking.wells(tech, placed), [(Shape("nwell", across), edges)]
                )
                self.assert_drawn_alone(tech, placed, [across])

    def test_a_well_ring_around_a_substrate_ring_draws_an_annulus(self) -> None:
        """A ring of a well's taps around a ring of the substrate's taps
        around an NMOS row, on each PDK whose deck allows a hole in an
        n-well (no `LayoutRules.nwell_hole_rule`; elsewhere the rows refuse
        the ring): a well over each of its tap rows, as without the ring,
        and an annulus, each side its tap grown by the tap's enclosure,
        outwards to the well's least width, each edge by the tap row that
        it stands from."""
        drew = 0
        for name in testing.PDKS:
            tech = testing.tech(name)
            if tech.rules.nwell_hole_rule:
                continue
            with self.subTest(name):
                drew += 1
                placed = _around("ntap", _ring("ptap", "nmos"))
                low, _, _, _, high = placed
                tap = _enclosure(tech, "nwell", "tap")
                second = stacking.Second(
                    "ntap", _OUTER, (low, high), Rect(-3000, 0, 3000, 4300)
                )
                side = max(tech.width("nwell"), 300 + 2 * tap)
                x0, x1 = -4700 + tap - side, 4700 - tap + side
                y0, y1 = -1700 + tap - side, 6000 - tap + side
                over_low = Rect(-5000 - tap, -2000 - tap, 5000 + tap, -1700 + tap)
                over_high = Rect(-5000 - tap, 6000 - tap, 5000 + tap, 6300 + tap)
                self.assertEqual(
                    _nwells(tech, placed, seconds=[second]),
                    [
                        (
                            Shape("nwell", over_low),
                            (
                                stacking.Edge(low, -2000 - tap),
                                stacking.Edge(low, -1700 + tap),
                            ),
                        ),
                        (
                            Shape("nwell", over_high),
                            (
                                stacking.Edge(high, 6000 - tap),
                                stacking.Edge(high, 6300 + tap),
                            ),
                        ),
                        (
                            Shape("nwell", Rect(x0, y0, -4700 + tap, y1)),
                            (stacking.Edge(low, y0), stacking.Edge(high, y1)),
                        ),
                        (
                            Shape("nwell", Rect(4700 - tap, y0, x1, y1)),
                            (stacking.Edge(low, y0), stacking.Edge(high, y1)),
                        ),
                        (
                            Shape("nwell", Rect(x0, y0, x1, -1700 + tap)),
                            (stacking.Edge(low, y0), stacking.Edge(low, -1700 + tap)),
                        ),
                        (
                            Shape("nwell", Rect(x0, 6000 - tap, x1, y1)),
                            (stacking.Edge(high, 6000 - tap), stacking.Edge(high, y1)),
                        ),
                    ],
                )
                self.assert_drawn_alone(tech, placed, [over_low, over_high])
        self.assertTrue(drew)


if __name__ == "__main__":
    unittest.main()
