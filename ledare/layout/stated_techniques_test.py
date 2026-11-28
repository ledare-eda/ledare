"""Statement constructors (`statements.*`), and the three Python-`Layout`
stateful API checks kept until Python `Layout` is deleted in MR 10:
`Layout.state` atomicity, `Layout.state` before `place_rows` / after
`finish`, and `Layout.finish` skipping `techniques.uncleared_rows` when no
clearance is stated.

The domain statement-checking, spacing-lowering, and finishing tests live in
`//ledare/layout/draw:draw_stated_techniques_test`."""

from __future__ import annotations

import re
import unittest
from typing import Any, cast
from unittest import mock

from ledare import units
from ledare.layout import statements, techniques
from ledare.layout.errors import LayoutError
from ledare.layout.geometry import Rect
from ledare.layout.layout import Layout
from ledare.layout.rows.declarations import row, tap
from ledare.layout.statements import (
    alike,
    allow_unrelated_conductors,
    clear,
    no_end_pads,
    same_metal,
    shield,
    spacing,
    width,
)
from ledare.pdk import pdk as pdks
from ledare.schematic.schematic import Block, Netlist, ground, inp, no_connect, out

WHY = "the column of x stands where its contact does"


def _block(pdk: pdks.Pdk) -> Block:
    """M1, the pair, and M2, the other row, whose gate is port y."""
    netlist = Netlist()
    nmos = pdk.device_class("core").nmos(w=units.um(2), l=units.um(1), fingers=2)
    netlist.add("M1", nmos, d="out", g="ina", s="vss", b="vss")
    netlist.add("M2", nmos, d=no_connect("x"), g="y", s="vss", b="vss")
    ports = [inp("ina"), inp("y"), out("out"), ground("vss")]
    return netlist.build("stated", ports)


def _placed() -> Layout:
    """`_block`'s rows on gf180mcuD via Python `Layout.place_rows`."""
    pdk = pdks.load("gf180mcuD")
    layout = Layout(_block(pdk), pdk)
    layout.place_rows(
        tap("vss", name="top"),
        row("M1", name="pair", sd="down"),
        row("M2", name="other", sd="up"),
        gaps=[3000, 2000],
    )
    return layout


def _add_via_stack(
    layout: Layout, cx: int, cy: int, net: str, *, to_m4: bool = False
) -> None:
    """Adds a centered via1 + m2 pad + via2 stack (and optionally m3 + via3
    up to m4) on gf180mcuD at ``(cx, cy)``."""
    cut = Rect(cx - 130, cy - 130, cx + 130, cy + 130)
    pad = Rect(cx - 190, cy - 190, cx + 190, cy + 190)
    layout.cell.add("via1", cut, net)
    layout.cell.add("m2", pad, net)
    layout.cell.add("via2", cut, net)
    if to_m4:
        layout.cell.add("m3", pad, net)
        layout.cell.add("via3", cut, net)


def _route(layout: Layout) -> None:
    """Routes `_placed()`'s ports cleanly on gf180mcuD so `layout.finish()`
    succeeds with both `shield("ina", by="vss")` and `clear("pair")`."""
    m1 = [s for s in layout.cell.shapes if s.layer == "m1"]
    (ina_m1,) = (s.rect for s in m1 if s.net == "ina")
    (out_m1,) = (s.rect for s in m1 if s.net == "out")
    (y_m1,) = (s.rect for s in m1 if s.net == "y")
    vss_m1 = sorted((s.rect for s in m1 if s.net == "vss"), key=lambda r: r.y0)
    top_vss = vss_m1[-1]

    # Pin out, y, and vss on their m1 straps / tap rail.
    layout.cell.pin("out", "m1", out_m1)
    layout.cell.pin("y", "m1", y_m1)
    layout.cell.pin("vss", "m1", top_vss)

    # Vertical m3 column for ina, landed on its gate strap and pinned on m3.
    ina_cx = (ina_m1.cx // 5) * 5
    ina_cy = (ina_m1.cy // 5) * 5
    top_cy = (top_vss.cy // 5) * 5
    col_half = 190
    col_space = 280
    ina_m3 = Rect(ina_cx - col_half, ina_cy - col_half, ina_cx + col_half, top_vss.y1)
    layout.cell.add("m3", ina_m3, "ina")
    _add_via_stack(layout, ina_cx, ina_cy, "ina")
    layout.cell.pin("ina", "m3", ina_m3)

    # Left and right vss shield columns on m3, landed on the top tap rail,
    # and the left column also joining pair's and other's vss source straps.
    left_cx = ina_cx - 2 * col_half - col_space
    right_cx = ina_cx + 2 * col_half + col_space
    left_m3 = Rect(left_cx - col_half, vss_m1[0].y0, left_cx + col_half, top_vss.y1)
    right_m3 = Rect(right_cx - col_half, ina_m3.y0, right_cx + col_half, top_vss.y1)
    layout.cell.add("m3", left_m3, "vss")
    layout.cell.add("m3", right_m3, "vss")
    _add_via_stack(layout, left_cx, top_cy, "vss")
    _add_via_stack(layout, right_cx, top_cy, "vss")

    for strap in vss_m1[:-1]:
        cy = (strap.cy // 5) * 5
        sx = (strap.cx // 5) * 5
        layout.cell.add("via1", Rect(sx - 130, cy - 130, sx + 130, cy + 130), "vss")
        layout.cell.add(
            "m2",
            Rect(
                min(sx, left_cx) - col_half,
                cy - col_half,
                max(sx, left_cx) + col_half,
                cy + col_half,
            ),
            "vss",
        )
        layout.cell.add(
            "via2", Rect(left_cx - 130, cy - 130, left_cx + 130, cy + 130), "vss"
        )


class ConstructorsTest(unittest.TestCase):
    """Statement constructors: the text that names what each states, its
    normal form, and its refusals, each a LayoutError."""

    def test_a_shield_and_a_clear_name_what_they_state(self) -> None:
        self.assertEqual(str(shield("clk", by="vss")), 'shield("clk", by="vss")')
        self.assertEqual(str(clear("pair")), 'clear("pair")')
        self.assertEqual(str(clear("latch", "pair")), 'clear("latch", "pair")')

    def test_a_shield_or_a_clear_that_means_nothing_is_refused(self) -> None:
        for make, message in (
            (lambda: shield("vss", by="vss"), "a net can't shield itself"),
            (lambda: shield("", by="vss"), r'shield\("", by="vss"\): name the net to'),
            (lambda: shield("clk", by=" "), "name the net that shields it"),
            (lambda: clear(), r"clear\(\): name the rows to keep clear"),
            (lambda: clear("pair", ""), "'' names no row"),
            (lambda: clear("pair", "pair"), "names pair twice"),
        ):
            with self.subTest(message), self.assertRaisesRegex(LayoutError, message):
                make()

    def test_a_spacing_reads_one_way_whichever_set_comes_first(self) -> None:
        stated = spacing(("outp", "outn"), "clk", times=2)
        self.assertEqual(str(stated), 'spacing("clk", ("outn", "outp"), times=2)')
        self.assertEqual(stated, spacing("clk", ["outn", "outp", "outn"], times=2))
        self.assertNotEqual(stated, spacing("clk", ("outn", "outp"), times=3))

    def test_a_spacing_that_means_nothing_is_refused(self) -> None:
        for make, message in (
            (lambda: spacing("clk", (), times=2), "name a net, or nets, on each side"),
            (lambda: spacing("", "out", times=2), "name a net, or nets, on each side"),
            (lambda: spacing("clk", ("clk", "out"), times=2), "clk is on both sides"),
            (lambda: spacing("clk", "out", times=1), "times=1: a whole number"),
            (lambda: spacing("clk", "out", times=0), "times=0: a whole number"),
            # Factors that aren't whole numbers are deferred.
            (
                lambda: spacing("clk", "out", times=cast(int, 2.5)),
                "times=2.5: a whole number",
            ),
            (lambda: spacing("clk", "out", times=True), "times=True: a whole number"),
        ):
            with self.subTest(message), self.assertRaisesRegex(LayoutError, message):
                make()

    def test_an_opt_out_of_g13_says_why(self) -> None:
        with self.assertRaisesRegex(LayoutError, "why"):
            no_end_pads("clk", why="")

    def test_a_same_metal_names_what_it_states(self) -> None:
        for coverage in statements.COVERAGES:
            self.assertEqual(
                str(same_metal("M1", "M2", coverage=coverage)),
                f'same_metal("M1", "M2", coverage="{coverage}")',
            )

    def test_a_same_metal_that_means_nothing_is_refused(self) -> None:
        for members, coverage, message in (
            ((), "none", "at least one device"),
            (("M1", "M1"), "none", "names M1 twice"),
            (("M1", "M2", "M1"), "none", "names M1 twice"),
            (("M1", ""), "none", "name each member"),
            (("M1", "M2"), "some", "coverage='some': say \"none\""),
        ):
            with self.subTest(members=members, coverage=coverage):
                with self.assertRaisesRegex(LayoutError, message):
                    same_metal(*members, coverage=coverage)

    def test_a_waiver_names_what_it_states(self) -> None:
        self.assertEqual(
            str(allow_unrelated_conductors("M2", "M1", why=WHY)),
            f"allow_unrelated_conductors('M1', 'M2', why={WHY!r})",
        )

    def test_a_waiver_that_means_nothing_is_refused(self) -> None:
        for members, why, message in (
            (("M1",), WHY, "by all its members"),
            (("M1", "M2", "M1"), WHY, "names M1 twice"),
            (("M1", ""), WHY, "name valid devices"),
            (("M1", "M2"), " ", "say why"),
        ):
            with self.subTest(members=members, why=why):
                with self.assertRaisesRegex(LayoutError, message):
                    allow_unrelated_conductors(*members, why=why)


class AlikeTest(unittest.TestCase):
    """Constructor validation for `statements.alike`."""

    def test_gaps_held_equal_refusals(self) -> None:
        why = "the test's subject"
        for gaps, said, refused in (
            ((("top", "pair"),), why, "name two gaps or more"),
            ((("top", "pair"), ("top", "pair")), why, "names top to pair twice"),
            ((("top", "pair"), ("pair", "other")), " ", "say why"),
        ):
            with self.subTest(gaps=gaps, why=said):
                with self.assertRaisesRegex(LayoutError, re.escape(refused)):
                    alike(*gaps, why=said)


class WidthsTest(unittest.TestCase):
    """Constructor validation for `statements.width`."""

    def test_the_statement_reads_one_way(self) -> None:
        # Its layers sorted, whatever collection names them, one bare.
        stated = width(("vss", "out"), 2400, layers=("m3", "m2"))
        self.assertEqual(
            str(stated), 'width(("out", "vss"), 2400, layers=("m2", "m3"))'
        )
        for layers in (
            ["m2", "m3"],
            {"m3", "m2"},
            frozenset(("m2", "m3")),
            (k for k in ("m3", "m2")),
            ("m3", "m2", "m3"),
        ):
            with self.subTest(layers=layers):
                self.assertEqual(width(("out", "vss"), 2400, layers=layers), stated)
        self.assertEqual(
            str(width("out", 2400, layers="m3")), 'width("out", 2400, layers="m3")'
        )
        self.assertEqual(
            width("out", 2400, layers=("m3",)), width("out", 2400, layers="m3")
        )
        # Without layers, every metal from m2 up.
        self.assertEqual(str(width("out", 2400)), 'width("out", 2400)')
        self.assertEqual(width("out", 2400, layers=None).layers, ())

    def test_layers_that_name_no_layer_are_refused(self) -> None:
        # An empty collection would read as the default, every metal from
        # m2 up, and isn't taken for it, nor is what isn't a layer's name.
        for layers, written in (
            ((), "()"),
            ([], "()"),
            (set(), "()"),
            (frozenset(), "()"),
            (iter(()), "()"),
            (("m3", 3), '("m3", 3)'),
            (("m3", ""), '("m3", "")'),
            (3, "3"),
        ):
            with self.subTest(layers=layers):
                message = re.escape(
                    f"layers={written}: name a metal, or metals, from m2 up"
                )
                with self.assertRaisesRegex(LayoutError, message):
                    width("out", 2400, layers=cast(tuple[str, ...], layers))

    def test_statements_written_wrongly(self) -> None:
        written: tuple[tuple[str | tuple[str, ...], object, object, str], ...] = (
            ((), 600, None, "name a net"),
            ("out", 0, None, "a width is a whole number of nm"),
            ("out", 1.5, None, "a width is a whole number of nm"),
            ("out", 600, ("",), "name a metal, or metals, from m2 up"),
            ("out", 600, (3,), "name a metal, or metals, from m2 up"),
        )
        for nets, nm, layers, message in written:
            with self.subTest(nets=nets, nm=nm, layers=layers):
                with self.assertRaisesRegex(LayoutError, message):
                    width(
                        nets,
                        cast(int, nm),
                        layers=cast("tuple[str, ...] | None", layers),
                    )


class PythonLayoutStateTest(unittest.TestCase):
    """Python `Layout.state` and `Layout.finish` API contracts kept until
    Python `Layout` is deleted in MR 10."""

    def test_it_states_none_of_them_if_one_cant_hold(self) -> None:
        def add_y_over_pair(layout: Layout) -> None:
            native = layout.native_rows
            assert native is not None
            (y_m1,) = (
                s.rect for s in layout.cell.shapes if s.layer == "m1" and s.net == "y"
            )
            yx = (y_m1.cx // 5) * 5
            yy = (y_m1.cy // 5) * 5
            _add_via_stack(layout, yx, yy, "y", to_m4=True)
            pair = native.rows[1].active
            layout.cell.add(
                "m4",
                Rect(
                    min(yx - 190, pair.x0),
                    min(yy - 190, pair.y0),
                    max(yx + 190, pair.x1),
                    max(yy + 190, pair.y1),
                ),
                "y",
            )

        layout = _placed()
        with self.assertRaisesRegex(LayoutError, "no row named load"):
            layout.state(clear("pair"), clear("load"))
        # So finish doesn't check the pair kept clear: y's connected m4 over
        # pair finishes cleanly.
        _route(layout)
        add_y_over_pair(layout)
        layout.finish()

        # Control: stating clear("pair") on the same routed layout catches y's m4.
        control = _placed()
        control.state(clear("pair"))
        _route(control)
        add_y_over_pair(control)
        with self.assertRaisesRegex(LayoutError, re.escape('clear("pair"): m4 of y')):
            control.finish()

    def test_only_on_native_rows_before_finish(self) -> None:
        pdk = pdks.load("gf180mcuD")
        with self.assertRaisesRegex(LayoutError, "state techniques after place_rows"):
            Layout(_block(pdk), pdk).state(clear("pair"))
        layout = _placed()
        _route(layout)
        layout.finish()
        with self.assertRaisesRegex(LayoutError, "is finished and can't change"):
            layout.state(clear("pair"))

    def test_a_frame_that_states_no_clearance_isnt_read_for_one(self) -> None:
        """`finish` checks a frame's clearances only where it states one, as
        with a shield alone it reads no frame's metal for them; with one it
        checks it once (!1205's review)."""
        calls: list[object] = []
        real = techniques.uncleared_rows

        def counted(*args: Any, **kwargs: Any) -> list[str]:
            calls.append(args)
            return real(*args, **kwargs)

        with mock.patch.object(techniques, "uncleared_rows", counted):
            layout = _placed()
            layout.state(shield("ina", by="vss"))
            _route(layout)
            layout.finish()
            self.assertEqual(calls, [])
            layout = _placed()
            layout.state(shield("ina", by="vss"), clear("pair"))
            _route(layout)
            layout.finish()
            self.assertEqual(len(calls), 1)


if __name__ == "__main__":
    unittest.main()
