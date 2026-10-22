"""The drawn double tail is kept formatted, symmetric but for its crossing,
drawable, and keeps its routing through every edit that the edit tools
accept, on both PDKs.

It doesn't draw exactly what the authored construction draws: the picture's
generated orders differ from the authored ones in a few places, so some
tracks land tens of nanometres apart (see proposals/routing_pictures.md).
The DRC/LVS check covers both PDKs and both feedback alternatives.
"""

import textwrap
import unittest
from collections.abc import Sequence
from pathlib import Path

from python.runfiles import runfiles

from ic.blocks.double_tail import double_tail_picture
from ic.blocks.double_tail.double_tail import double_tail
from ic.blocks.double_tail.double_tail_authored_layout import place_double_tail
from ic.blocks.double_tail.double_tail_pb2 import DoubleTailParams
from ic.blocks.double_tail.double_tail_picture import (
    FEEDBACK,
    FEEDBACK_DIRECT,
    INPUT,
    LATCH,
    SYMMETRY,
    draw_double_tail_picture,
    routing,
)
from ic.ledare import parameters
from ic.ledare.layout.layout import Layout
from ic.ledare.layout.routing.pictures import (
    Expansion,
    Picture,
    Symmetry,
    expand,
    overlay,
    parse,
    stack,
)
from ic.ledare.layout.routing.pictures.testing import (
    Composition,
    assert_edits_keep_routing,
)
from ic.ledare.pdk import pdk as pdks


def params(name: str) -> DoubleTailParams:
    files = runfiles.Create()
    assert files is not None
    path = files.Rlocation(f"_main/ic/blocks/double_tail/params/{name}.textproto")
    assert path is not None
    return parameters.parse(Path(path).read_text(), DoubleTailParams)


# How many edits the tools accept on each picture, and what they do. A line
# inserted at 3, 7 or 8 of the latch adds an order between two columns that
# then face each other, which the orders before imply only where a column
# stands at its ends.
EDITS = """
LATCH + INPUT under FEEDBACK
  LATCH: 13 same, 76 misaligned
    tolerated: insert_lines 3: wire.L2C13 left of wire.L3C43
    tolerated: insert_lines 7: wire.L5C16 left of wire.L3C43
    tolerated: insert_lines 8: wire.L5C16 left of wire.L5C98
  INPUT: 10 same, 101 misaligned
  FEEDBACK: 1 same, 182 misaligned
LATCH + INPUT under FEEDBACK_DIRECT
  LATCH: 13 same, 76 misaligned
    tolerated: insert_lines 3: wire.L2C13 left of wire.L3C43
    tolerated: insert_lines 7: wire.L5C16 left of wire.L3C43
    tolerated: insert_lines 8: wire.L5C16 left of wire.L5C98
  INPUT: 10 same, 101 misaligned
  FEEDBACK_DIRECT: 1 same, 184 misaligned
"""


class DoubleTailPictureTest(unittest.TestCase):
    def test_pictures_are_kept_formatted(self) -> None:
        for text, horizontal in (
            (LATCH, "m2"),
            (INPUT, "m2"),
            (FEEDBACK, "m4"),
            (FEEDBACK_DIRECT, "m4"),
        ):
            source = textwrap.dedent(text).strip("\n") + "\n"
            self.assertEqual(parse(text, horizontal=horizontal).formatted(), source)

    def asymmetric(self, crossing: str | None) -> set[str]:
        pdk = pdks.load("gf180mcuD")
        layout = Layout(double_tail(params(pdk.name), pdk), pdk)
        picture = parse(stack(LATCH, INPUT))
        if crossing is not None:
            picture = overlay(picture, parse(crossing, horizontal="m4"))
        expansion = expand(
            picture, place_double_tail(layout), name="dt", symmetry=[SYMMETRY]
        )
        return {problem.split()[0] for problem in expansion.asymmetric}

    def test_only_the_crossing_is_asymmetric(self) -> None:
        # The stages mirror. The crossing turns at T with a corner and at U
        # with a tee, and stacks m4 on N's via on high but on P's on low; each
        # pair is reported at its left element.
        self.assertEqual(self.asymmetric(None), set())
        self.assertEqual(
            self.asymmetric(FEEDBACK), {"L8C41", "L8C46", "L10C41", "L10C46"}
        )
        # The direct crossing also lands on O's trunk on low and Q's on high.
        self.assertEqual(
            self.asymmetric(FEEDBACK_DIRECT), {"L8C46", "L8C98", "L10C16", "L10C46"}
        )

    def test_both_alternatives_draw_on_both_pdks(self) -> None:
        # The orders draw() completes from the lowering's proof, by PDK and
        # alternative: the clkb gate access above outn's lift to high, and
        # the outp m4 via on O left of the turn at T.
        clkb = ("bottom_to_top", ("via.L8C46", "latch_p.clkb.gate.access.via"))
        turn = ("left_to_right", ("via.L8C16", "wire.L9C41"))
        completed = {
            ("gf180mcuD", "balanced"): [clkb, turn],
            ("gf180mcuD", "direct"): [clkb],
            ("sky130A", "balanced"): [turn],
            ("sky130A", "direct"): [],
        }
        for (pdk_name, feedback), orders in completed.items():
            with self.subTest(pdk=pdk_name, feedback=feedback):
                pdk = pdks.load(pdk_name)
                layout = Layout(double_tail(params(pdk_name), pdk), pdk)
                drawn = draw_double_tail_picture(
                    params(pdk_name),
                    layout,
                    feedback="balanced" if feedback == "balanced" else "direct",
                )
                self.assertEqual(
                    [(o.direction, o.items) for o in drawn.completed], orders
                )
                self.assertEqual(
                    {p.net for p in layout.cell.pins},
                    {"inp", "inn", "outp", "outn", "clk", "clkb", "vdd", "vss"},
                )

    def test_accepted_edits_keep_the_routing(self) -> None:
        # An edit to one of the stacked stages or to a crossing alone may
        # move it against the others, which stack(), overlay() or expand()
        # then refuses.
        for pdk_name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk_name):
                self.edits_keep_the_routing(pdk_name)

    def edits_keep_the_routing(self, pdk_name: str) -> None:
        pdk = pdks.load(pdk_name)
        layout = Layout(double_tail(params(pdk.name), pdk), pdk)
        native = place_double_tail(layout)

        def expanded(picture: Picture, symmetry: Sequence[Symmetry]) -> Expansion:
            return expand(picture, native, name="double_tail", symmetry=symmetry)

        stages = ("LATCH", "INPUT")
        assert_edits_keep_routing(
            self,
            double_tail_picture,
            [
                (Composition(stages, "FEEDBACK"), routing("balanced")),
                (Composition(stages, "FEEDBACK_DIRECT"), routing("direct")),
            ],
            expanded,
            symmetry=[SYMMETRY],
            expected=EDITS,
        )


if __name__ == "__main__":
    unittest.main()
