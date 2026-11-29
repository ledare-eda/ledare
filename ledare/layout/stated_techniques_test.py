# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Statement constructors (`statements.*`).

The domain statement-checking, spacing-lowering, and finishing tests live in
`//ledare/layout/draw:draw_stated_techniques_test`."""

from __future__ import annotations

import re
import unittest
from typing import cast

from ledare.layout import statements
from ledare.layout.errors import LayoutError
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

WHY = "the column of x stands where its contact does"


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


if __name__ == "__main__":
    unittest.main()
