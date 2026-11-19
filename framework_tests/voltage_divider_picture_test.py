"""Ledare's pictures, routing and lowering on the voltage divider's
pictures, its layout (blocks/voltage_divider/voltage_divider_layout.py):
a row of resistors alone, its terminals joined by runs between their
labels, landed on and exported, a picture of each chain that its targets
declare on each PDK, gf180mcuD's with two overlays drawn one over the
other; the orders that draw() completes, that names move nothing, and that
each picture keeps its routing through every edit that the edit tools
accept.

The block's own layout tests are in
blocks/voltage_divider/voltage_divider_layout_test.py.
"""

import unittest
from collections.abc import Callable, Mapping, Sequence
from unittest import mock

from blocks.voltage_divider import (
    voltage_divider_layout,
    voltage_divider_parameters,
    voltage_divider_units2_2_parameters,
)
from blocks.voltage_divider.voltage_divider import voltage_divider
from blocks.voltage_divider.voltage_divider_layout import (
    draw_divider,
    place_divider,
    routing,
    techniques,
)
from blocks.voltage_divider.voltage_divider_pb2 import VoltageDividerParameters
from ledare.layout.layout import Layout, NativeRows, parameters_single_cuts
from ledare.layout.routing import lowered
from ledare.layout.routing.pictures import (
    Expansion,
    Picture,
    Symmetry,
    draw,
    expand,
    overlay,
    parse,
)
from ledare.layout.routing.pictures.testing import (
    Composition,
    Expand,
    assert_edits_keep_routing,
    completed_digest,
)
from ledare.layout.routing.renaming import (
    drawn,
    fingerprints,
    relabelled_fingerprints,
    relabelled_statements,
    relabelling,
)
from ledare.pdk import pdk as pdks

# Each picture, by its constant's name: the PDK that it is drawn for, the
# parameters of the target whose chain it draws, from their parameters
# libraries, and the overlays that the layout draws over it, in order.
_PICTURES: dict[
    str, tuple[str, Callable[[str], VoltageDividerParameters], tuple[str, ...]]
] = {
    "UNITS2_1_SKY130A": ("sky130A", voltage_divider_parameters.parameters, ()),
    "UNITS2_2_SKY130A": (
        "sky130A",
        voltage_divider_units2_2_parameters.parameters,
        (),
    ),
    "UNITS2_1_GF180MCUD": (
        "gf180mcuD",
        voltage_divider_parameters.parameters,
        ("HEADS2_1_GF180MCUD", "ENDS2_1_GF180MCUD"),
    ),
    "UNITS2_2_GF180MCUD": (
        "gf180mcuD",
        voltage_divider_units2_2_parameters.parameters,
        ("HEADS2_2_GF180MCUD", "ENDS2_2_GF180MCUD"),
    ),
}

# The orders that draw()'s one lowering takes of those that the picture
# leaves out, with their digest, which the failure lists to re-pin, for
# each picture, drawn as the block's layout draws it, with the via that its
# target's parameters name keeping one cut (the same as with none named):
# sky130A's none, as the orders that the picture states keep everything
# apart; gf180mcuD's each head's two landings on m1 and the cuts that its
# overlays don't join them on (via1, and on vin's and vss's heads, via2),
# which the differences prove apart on no side, and which the solve orders
# left to right, as drawn.
DRAWS = {
    "UNITS2_1_SKY130A": (0, "e3b0c44298fc1c14"),
    "UNITS2_2_SKY130A": (0, "e3b0c44298fc1c14"),
    "UNITS2_1_GF180MCUD": (6, "f56bbd8a675f903c"),
    "UNITS2_2_GF180MCUD": (8, "32015d294a871499"),
}

# How many edits the tools accept on each picture, and what they do: none
# changes the routing. The spacer between UNITS2_1_SKY130A's row's first
# line and its lower terminals' line is the only line where nothing stands
# between the row and the upper wire of vss's strap (S); the row is ordered
# against it past what stands within its brackets on the other lines too,
# so that deleting the spacer keeps the order. On gf180mcuD's, most edits
# of one constant move it against the two others, which draw on its lines
# (misaligned), and are made in all three alike. Eight moves in each ENDS
# picture the tool takes, checking ENDS alone, and the composition reads
# otherwise (unchecked): the outer via moved onto the HEADS picture's m2
# beside it (16>(19 20) and 46>(43 44) in UNITS2_1's) cuts the m3 run off
# that landing, so that a strap's whole current passes one via2 again, at
# about 1.42 of its limit; the inner via moved onto the joint (21>(18 19)
# and 41>(44 45)) takes the second via2 off its landing. The tool, which
# checks one picture, takes them, and this test pins them as it pins any
# move that changes what a composition says, so an author who makes one
# isn't stopped here: the electromigration test and the golden catch what
# it draws.
EDITS = """
UNITS2_1_SKY130A
  UNITS2_1_SKY130A: 39 same
    moves and swaps: 7 same
UNITS2_2_SKY130A
  UNITS2_2_SKY130A: 52 same
    moves and swaps: 11 same
UNITS2_1_GF180MCUD under HEADS2_1_GF180MCUD under ENDS2_1_GF180MCUD
  UNITS2_1_GF180MCUD: 10 same, 46 misaligned
    moves and swaps: 15 same, 15 misaligned
  HEADS2_1_GF180MCUD: 1 same, 75 misaligned
    moves and swaps: 48 misaligned
  ENDS2_1_GF180MCUD: 1 same, 78 misaligned
    moves and swaps: 71 misaligned, 8 unchecked
    unchecked: move_column 16>(19 20) 46>(43 44) (nodes lost 0, gained 1), move_column 21>(18 19) 41>(44 45) (nodes lost 1, gained 2)
  all alike: 33 same, 13 misaligned
    moves and swaps: 30 same
UNITS2_2_GF180MCUD under HEADS2_2_GF180MCUD under ENDS2_2_GF180MCUD
  UNITS2_2_GF180MCUD: 8 same, 39 misaligned
    moves and swaps: 13 same, 25 misaligned
  HEADS2_2_GF180MCUD: 1 same, 81 misaligned
    moves and swaps: 48 misaligned
  ENDS2_2_GF180MCUD: 1 same, 86 misaligned
    moves and swaps: 56 misaligned, 8 unchecked
    unchecked: move_column 16>(19 20) 50>(47 48) (nodes lost 0, gained 1), move_column 21>(18 19) 45>(48 49) (nodes lost 1, gained 2)
  all alike: 26 same, 13 misaligned
    moves and swaps: 38 same
"""


def texts(name: str) -> list[str]:
    """The constants that the layout composes for the picture ``name``: it
    and its overlays, in order."""
    return [getattr(voltage_divider_layout, n) for n in (name, *_PICTURES[name][2])]


def composed(*pictures: str) -> Picture:
    """Pictures drawn one over another, as the layout draws them."""
    picture = parse(pictures[0])
    for top in pictures[1:]:
        picture = overlay(picture, parse(top))
    return picture


def params(name: str) -> tuple[pdks.Pdk, VoltageDividerParameters]:
    """The PDK that the picture ``name`` is drawn for, and the parameters
    of the target whose chain it draws."""
    pdk_name, parameters, _ = _PICTURES[name]
    return pdks.load(pdk_name), parameters(pdk_name)


def placed(
    name: str, names: Mapping[str, str] | None = None
) -> tuple[Layout, NativeRows]:
    """The row that the picture ``name`` routes, placed at its target's
    parameters on its PDK, the vias that they name stated to keep one cut,
    as the block's layout states them, named as the picture relabelled by
    ``names`` names them (`relabelled_statements`)."""
    pdk, p = params(name)
    layout = Layout(voltage_divider(p, pdk), pdk)
    layout.state(*relabelled_statements(parameters_single_cuts(p), names or {}))
    return layout, place_divider(p, layout)


class VoltageDividerPictureTest(unittest.TestCase):
    maxDiff = None

    def test_drawn_on_a_native_row(self) -> None:
        # A row of resistors, placed natively, and authored routing: the
        # native placement draws none of the routing's layers.
        for name in _PICTURES:
            with self.subTest(picture=name):
                pdk, p = params(name)
                result = voltage_divider_layout.voltage_divider_layout.draw(p, pdk)
                native = result.native_rows
                assert native is not None
                units = p.top_units + p.bottom_units
                self.assertEqual(native.strips, {f"R{k}": 1 for k in range(units)})
                self.assertFalse(any(s.layer in ("m2", "via1") for s in native.shapes))

    def test_the_layout_composes_each_pdks_picture(self) -> None:
        for name in _PICTURES:
            with self.subTest(picture=name):
                pdk, p = params(name)
                self.assertEqual(routing(p, pdk.name), composed(*texts(name)))

    def test_draws(self) -> None:
        for name, (count, digest) in DRAWS.items():
            with self.subTest(picture=name):
                pdk, p = params(name)
                layout = Layout(voltage_divider(p, pdk), pdk)
                # As the block's layout draws it, with the via that its
                # target's parameters name keeping one cut.
                layout.state(*parameters_single_cuts(p))
                counted = mock.patch(
                    "ledare.layout.routing.pictures.expansion.lower",
                    wraps=lowered.lower,
                )
                with counted as lower:
                    result = draw_divider(p, layout)
                self.assertEqual(lower.call_count, 1)
                self.assertEqual(len(result.completed), count)
                got, listed = completed_digest(result.completed)
                self.assertEqual(got, digest, listed)

    def test_reversed_names_draw_the_same(self) -> None:
        # The lowering draws each picture's graph the same whatever its
        # objects are called (ledare/layout/routing/renaming.py), the
        # via that its target's parameters name renamed with it.
        for name in _PICTURES:
            with self.subTest(picture=name):

                def again(name: str = name) -> tuple[Layout, NativeRows]:
                    return placed(name)

                pdk, p = params(name)
                layout, native = again()
                expansion = expand(
                    composed(*texts(name)),
                    native,
                    name="voltage_divider",
                    techniques=techniques(
                        p, pdk.name, layout.schematic.module.netlist.nets
                    ),
                )
                first, renamed = fingerprints(again, drawn(layout, expansion, native))
                self.assertEqual(renamed, first)

    def test_relabelled_columns_draw_the_same(self) -> None:
        # Each picture's columns relabelled so that their names sort the
        # other way round, in it and its overlays alike, draw the same
        # layout (ledare/layout/routing/renaming.py), with the via that
        # its target's parameters name, relabelled, which the lowering
        # finds, so that a name that the relabelling left behind fails by
        # name: on sky130A the fingerprints would differ too, as
        # via.S.chain+4 can take a second cut unnamed, and on gf180mcuD
        # chain.landing, which can't, is named after its row, which the
        # relabelling keeps. Its one line's name is its row's, which names
        # the placed row.
        for name in _PICTURES:
            with self.subTest(picture=name):

                def draws(
                    pictures: Sequence[str],
                    symmetry: Sequence[Symmetry],
                    names: Mapping[str, str],
                    name: str = name,
                ) -> str:
                    pdk, p = params(name)
                    layout, native = placed(name, names)
                    expansion = expand(
                        composed(*pictures),
                        native,
                        name="voltage_divider",
                        symmetry=symmetry,
                        techniques=techniques(
                            p, pdk.name, layout.schematic.module.netlist.nets
                        ),
                    )
                    draw(layout, expansion, native)
                    self.assertEqual(
                        sorted(set(layout._single_vias()) - layout._vias_found),
                        [],
                    )
                    return layout.cell.fingerprint()

                mine = texts(name)
                first, relabelled = relabelled_fingerprints(
                    draws, mine, (), relabelling(*mine)
                )
                self.assertEqual(relabelled, first)

    def test_accepted_edits_keep_the_routing(self) -> None:
        def expander(name: str) -> Expand:
            pdk, p = params(name)
            layout, native = placed(name)

            def expanded(picture: Picture, symmetry: Sequence[Symmetry]) -> Expansion:
                return expand(
                    picture,
                    native,
                    name="voltage_divider",
                    symmetry=symmetry,
                    techniques=techniques(
                        p, pdk.name, layout.schematic.module.netlist.nets
                    ),
                )

            return expanded

        assert_edits_keep_routing(
            self,
            voltage_divider_layout,
            [
                (
                    Composition((name,), overlays or None),
                    composed(*texts(name)),
                )
                for name, (_, _, overlays) in _PICTURES.items()
            ],
            {
                Composition((name,), overlays or None): expander(name)
                for name, (_, _, overlays) in _PICTURES.items()
            },
            expected=EDITS,
        )


if __name__ == "__main__":
    unittest.main()
