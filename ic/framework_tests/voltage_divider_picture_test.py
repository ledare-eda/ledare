"""Ledare's pictures, routing and lowering on the voltage divider's
pictures, its layout (ic/blocks/voltage_divider/voltage_divider_layout.py):
a row of resistors alone, drawn without the rows engine, its terminals
joined by runs between their labels, landed on and exported, a picture of
each chain that its targets declare; the orders that draw() completes,
that names move nothing, and that each picture keeps its routing through
every edit that the edit tools accept.

The block's own layout tests are in
ic/blocks/voltage_divider/voltage_divider_layout_test.py.
"""

import unittest
from collections.abc import Callable, Sequence
from unittest import mock

from ic.blocks.voltage_divider import (
    voltage_divider_layout,
    voltage_divider_parameters,
    voltage_divider_units2_2_parameters,
)
from ic.blocks.voltage_divider.voltage_divider import voltage_divider
from ic.blocks.voltage_divider.voltage_divider_layout import (
    UNITS2_1,
    UNITS2_2,
    draw_divider,
    place_divider,
)
from ic.blocks.voltage_divider.voltage_divider_pb2 import VoltageDividerParameters
from ic.ledare.layout.layout import Layout, NativeRows
from ic.ledare.layout.routing import lowering
from ic.ledare.layout.routing.pictures import (
    Expansion,
    Picture,
    Symmetry,
    draw,
    expand,
    parse,
)
from ic.ledare.layout.routing.pictures.testing import (
    Composition,
    assert_edits_keep_routing,
    completed_digest,
)
from ic.ledare.layout.routing.renaming import (
    drawn,
    fingerprints,
    relabelled_fingerprints,
    relabelling,
)
from ic.ledare.pdk import pdk as pdks

PDKS = voltage_divider_parameters.PROCESSES

# Each picture, by its constant's name, with the parameters of the target
# whose chain it draws, from their parameters libraries.
_TARGETS: dict[str, tuple[str, Callable[[str], VoltageDividerParameters]]] = {
    "UNITS2_1": (UNITS2_1, voltage_divider_parameters.parameters),
    "UNITS2_2": (UNITS2_2, voltage_divider_units2_2_parameters.parameters),
}

# The lowerings that draw() makes and the orders that it completes, with
# their digest, which the failure lists to re-pin, for each picture on each
# PDK: one lowering, completing none, as the orders that the picture
# states keep everything apart.
DRAWS = (1, 0, "e3b0c44298fc1c14")

# How many edits the tools accept on each picture, and what they do. One
# changes UNITS2_1's orders: deleting the spacer between the row's first
# line and its lower terminals' line drops the order between the row and
# the upper wire of vss's strap (S), which only the spacer's bracket faced
# on its left; the strap's via, beyond the bracket on the lower
# terminals' line, keeps it right of the row still.
EDITS = """
UNITS2_1
  UNITS2_1: 38 same, 1 changed
    moves and swaps: 7 same
    changed: delete_lines 4 (orders lost 1, gained 0)
UNITS2_2
  UNITS2_2: 52 same
    moves and swaps: 12 same
"""


def placed(name: str, pdk_name: str) -> tuple[Layout, NativeRows]:
    """The row that the picture ``name`` routes, placed at its target's
    parameters."""
    pdk = pdks.load(pdk_name)
    p = _TARGETS[name][1](pdk_name)
    layout = Layout(voltage_divider(p, pdk), pdk)
    return layout, place_divider(p, layout)


def chain_of(picture: Picture) -> str:
    """The picture that draws the chain whose units ``picture`` labels: an
    edited picture keeps its labels, which the edit tools neither delete
    nor rename."""
    units = {label.device[0] for label in picture.labels if label.kind == "terminal"}
    return {3: "UNITS2_1", 4: "UNITS2_2"}[len(units)]


class VoltageDividerPictureTest(unittest.TestCase):
    maxDiff = None

    def test_drawn_without_automatic_routing(self) -> None:
        # A row of resistors, placed natively, and authored routing:
        # neither the rows engine's completion, drawing nor routing draws
        # any of it, and the native placement draws none of the routing's
        # layers.
        with (
            mock.patch(
                "ic.ledare.layout.rows.generating.complete",
                side_effect=AssertionError("automatic completion called"),
            ),
            mock.patch(
                "ic.ledare.layout.rows.drawing.draw",
                side_effect=AssertionError("automatic drawing called"),
            ),
            mock.patch(
                "ic.ledare.layout.rows.routing.routed",
                side_effect=AssertionError("automatic routing called"),
            ),
        ):
            for name, (_, parameters) in _TARGETS.items():
                for pdk_name in PDKS:
                    with self.subTest(picture=name, pdk=pdk_name):
                        p = parameters(pdk_name)
                        result = voltage_divider_layout.voltage_divider_layout.draw(
                            p, pdks.load(pdk_name)
                        )
                        native = result.native_rows
                        assert native is not None
                        units = p.top_units + p.bottom_units
                        self.assertEqual(
                            native.strips, {f"R{k}": 1 for k in range(units)}
                        )
                        self.assertFalse(
                            any(s.layer in ("m2", "via1") for s in native.shapes)
                        )

    def test_draws(self) -> None:
        lowerings, count, digest = DRAWS
        for name, (_, parameters) in _TARGETS.items():
            for pdk_name in PDKS:
                with self.subTest(picture=name, pdk=pdk_name):
                    pdk = pdks.load(pdk_name)
                    p = parameters(pdk_name)
                    layout = Layout(voltage_divider(p, pdk), pdk)
                    counted = mock.patch(
                        "ic.ledare.layout.routing.pictures.expansion.lower",
                        wraps=lowering.lower,
                    )
                    with counted as lower:
                        result = draw_divider(p, layout)
                    self.assertEqual(lower.call_count, lowerings)
                    self.assertEqual(len(result.completed), count)
                    got, listed = completed_digest(result.completed)
                    self.assertEqual(got, digest, listed)

    def test_reversed_names_draw_the_same(self) -> None:
        # The lowering draws each picture's graph the same whatever its
        # objects are called (ic/ledare/layout/routing/renaming.py).
        for name, (text, _) in _TARGETS.items():
            for pdk_name in PDKS:
                with self.subTest(picture=name, pdk=pdk_name):

                    def again(
                        name: str = name, pdk_name: str = pdk_name
                    ) -> tuple[Layout, NativeRows]:
                        return placed(name, pdk_name)

                    layout, native = again()
                    expansion = expand(parse(text), native, name="voltage_divider")
                    first, renamed = fingerprints(
                        again, drawn(layout, expansion, native)
                    )
                    self.assertEqual(renamed, first)

    def test_relabelled_columns_draw_the_same(self) -> None:
        # Each picture's columns relabelled so that their names sort the
        # other way round draw the same layout
        # (ic/ledare/layout/routing/renaming.py); its one line's name is its
        # row's, which names the placed row.
        for name, (text, _) in _TARGETS.items():
            for pdk_name in PDKS:
                with self.subTest(picture=name, pdk=pdk_name):

                    def draws(
                        texts: Sequence[str],
                        symmetry: Sequence[Symmetry],
                        name: str = name,
                        pdk_name: str = pdk_name,
                    ) -> str:
                        layout, native = placed(name, pdk_name)
                        (picture,) = texts
                        expansion = expand(
                            parse(picture),
                            native,
                            name="voltage_divider",
                            symmetry=symmetry,
                        )
                        draw(layout, expansion, native)
                        return layout.cell.fingerprint()

                    first, relabelled = relabelled_fingerprints(
                        draws, [text], (), relabelling(text)
                    )
                    self.assertEqual(relabelled, first)

    def test_accepted_edits_keep_the_routing(self) -> None:
        rows = {name: placed(name, "gf180mcuD")[1] for name in _TARGETS}

        def expanded(picture: Picture, symmetry: Sequence[Symmetry]) -> Expansion:
            return expand(
                picture,
                rows[chain_of(picture)],
                name="voltage_divider",
                symmetry=symmetry,
            )

        assert_edits_keep_routing(
            self,
            voltage_divider_layout,
            [
                (Composition((name,)), parse(text))
                for name, (text, _) in _TARGETS.items()
            ],
            expanded,
            expected=EDITS,
        )


if __name__ == "__main__":
    unittest.main()
