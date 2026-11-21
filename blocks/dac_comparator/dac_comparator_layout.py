"""The layout of the capacitor DAC of a SAR ADC and the comparator that
stands on it (dac_comparator.schi.star).

The layout composes the blocks as a designer does by hand, each block's
pins fixed by its own layout before this one places it:

* The comparator stands on the arrays, its bottom edge on their top edges.
  Its parameters state where its inputs' pins stand along its bottom edge,
  beside its tail's column (`StrongArmParameters.pins`), and it abuts its
  neighbours (Layout.abut).
* Each array's top plate's pin is a column at one side of its cell, which
  its own layout places. The left array is mirrored, so that its top
  plate's column faces the axis, and each array is moved so that the
  column stands under the comparator's input and reaches up to it: the
  pins meet by abutment, with no wire between them.
* The supplies' rails, which the comparator draws to its left and right
  edges, go on across the arrays' tops to this cell's edges, where they
  are its supplies' pins; the arrays' ground columns, at the cell's outer
  edges, rise to the ground rail.

GF180MCU's arrays keep the foundry's fill out with NDMY, whose shapes must
be 20 um apart or merged (DE.4): there the arrays' areas, stated together
(`Layout.exclude_fill`), merge over the gap between them and the strips
between them and the arrays' edges, where the arrays' own fill doesn't
stand. SKY130's waffle drops ask no space, and stay apart.

There is no spec yet, of what the DAC and the comparator do together
(BUILD.bazel); the layout is checked with the block's DRC, LVS, symmetry
and matching tests, and its placement with dac_comparator_layout_test.py.
"""

from __future__ import annotations

from blocks.dac_comparator.dac_comparator import dac_comparator
from blocks.dac_comparator.dac_comparator_pb2 import DacComparatorParameters
from ledare.layout.layout import Instance, Layout, Rect, layout


def _place_under(array: Instance, comparator: Instance, port: str) -> None:
    """Moves `array` so that its top plate's column stands under the
    comparator's input `port` and reaches its pin at the comparator's
    bottom edge."""
    array.place(top=comparator.bbox.y0)
    pin, top = comparator.pin(port).rect, array.pin("top").rect
    array.move((pin.x0 + pin.x1 - top.x0 - top.x1) // 2, 0)


def _pin(layout: Layout, net: str, shape: Rect, layer: str) -> None:
    """A pin of `net` over a placed block's pin: its shape, drawn in this
    cell, where a parent joins it."""
    layout.add(layer, shape, net)
    layout.pin(net, layer, shape)


@layout(schematic=dac_comparator)
def dac_comparator_layout(p: DacComparatorParameters, layout: Layout) -> None:
    """The arrays side by side, the left one mirrored, under the comparator
    on their axis, their top plates' columns under its inputs; its rails
    taken on to this cell's edges."""
    if not p.comparator.pins:
        raise ValueError(
            "the comparator states no places for its inputs' pins (pins), so it "
            "doesn't abut the arrays: give it the StrongARM's own "
            "(blocks/strongarm/params)"
        )
    comparator = layout.instance("XC")
    # Mirrored about the y axis: about the x axis, then a half turn.
    left = layout.instance("XP").orient(rotation=180, mirror=True)
    right = layout.instance("XN")
    _place_under(left, comparator, "inp")
    _place_under(right, comparator, "inn")
    if left.bbox.x1 >= right.bbox.x0:
        raise ValueError(
            "the comparator's inputs are too near its axis for the arrays' top "
            f"plates' columns: the arrays overlap from x = {right.bbox.x0 / 1000:g} "
            f"to {left.bbox.x1 / 1000:g} um"
        )
    arrays = Rect.bounding([left.bbox, right.bbox])
    box = Rect.bounding([arrays, comparator.bbox])
    # Where the PDK asks the shapes of its diffusion fill's exclusion to
    # stand further apart than the arrays' areas do, or merge, they merge
    # over the gap between them.
    layout.exclude_fill(
        "XP",
        "XN",
        why=(
            "the arrays keep the fill out, and their areas, nearer each other "
            "than the layer's space, merge over the gap between them"
        ),
    )

    # The comparator's rails, each its pin from its left edge to its right,
    # on to this cell's edges, are its supplies' pins there.
    edge = comparator.bbox
    for net in ("vdd", "vss"):
        for pin in comparator.pins(net):
            r = pin.rect
            rail = Rect(
                box.x0 if r.x0 == edge.x0 else r.x0,
                r.y0,
                box.x1 if r.x1 == edge.x1 else r.x1,
                r.y1,
            )
            _pin(layout, net, rail, pin.layer)
    # The arrays' ground columns, at this cell's outer edges, up to the
    # ground rail.
    (rail, *_) = comparator.pins("vss")
    y = (rail.rect.y0 + rail.rect.y1) // 2
    for array in (left, right):
        column = array.pin("vss").rect
        x = (column.x0 + column.x1) // 2
        pin = array.pin("vss")
        layout.add(
            pin.layer, Rect(column.x0, column.y1 - column.width, column.x1, y), "vss"
        )
        if layout.pdk.name == "gf180mcuD":
            # The API keeps Via1's pair inside the rail's cell edge;
            # Via2 stays on the narrow ground column.
            layout.via(
                "vss",
                x,
                y,
                rail.layer,
                pin.layer,
                cuts=2,
                along={"via1": "x", "via2": "y"},
            )
        else:
            # On sky130A, both cuts run along the column, where the next
            # column stands too near for them across it.
            layout.via("vss", x, y, rail.layer, pin.layer, cuts=2, along="y")

    # The other pins are the blocks', where a parent joins them: clkb's
    # two, at the comparator's sides, as its own.
    for port in ("clk", "clkb", "outp", "outn"):
        for pin in comparator.pins(port):
            _pin(layout, port, pin.rect, pin.layer)
    # The arrays' top plates and bottom plates: their ports but the
    # substrate, in their order, as the schematic places them.
    ports = [pin for pin in layout.schematic.instance("XP").pins if pin != "vss"]
    for array, side in ((left, "p"), (right, "n")):
        for port in ports:
            pin = array.pin(port)
            _pin(layout, f"{port}{side}", pin.rect, pin.layer)
