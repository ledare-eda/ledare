"""The capacitor DAC of a SAR ADC and the comparator that stands on it.

The DAC is fully differential: two capacitor arrays (ic/blocks/cdac), XP
and XN, whose top plates, `topp` and `topn`, are the StrongARM
comparator's inputs (ic/blocks/strongarm), XC. A SAR's switches drive the
arrays' bottom plates, `b0p` ... `bdp` and `b0n` ... `bdn`, from below, and
its logic takes the comparator's outputs and drives its clock from above
(sar_adc.py). The two halves are mirror images, the comparator on their
axis, so the schematic declares the arrays a symmetric pair, and the
comparator maps its own inputs and outputs by its own symmetry.

The layout composes the blocks as a designer does by hand, each block's
pins fixed by its own layout before this one places it:

* The comparator stands on the arrays, its bottom edge on their top edges.
  Its parameters state where its inputs' pins stand along its bottom edge,
  beside its tail's column (`StrongArmParams.pins`), and it abuts its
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
be 20 um apart or merged (DE.4): NDMY over the gap between the arrays
merges them.

There is no spec yet, of what the DAC and the comparator do together; the
layout is checked with DRC, LVS and the symmetry check
(dac_comparator_check_test.py).
"""

from __future__ import annotations

from ic.blocks.cdac.cdac import bottom_plates, cdac
from ic.blocks.cdac.cdac_layout import cdac_layout
from ic.blocks.dac_comparator.dac_comparator_pb2 import DacComparatorParams
from ic.blocks.strongarm.strongarm import strongarm
from ic.blocks.strongarm.strongarm_picture import strongarm_picture_layout
from ic.ledare.layout.layout import Instance, Layout, Rect, layout
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.intents import ParasiticSymmetry, Symmetric
from ic.ledare.schematic.schematic import (
    Netlist,
    PortSpec,
    clock,
    generator,
    ground,
    inp,
    out,
    supply,
)


def _ports(p: DacComparatorParams) -> list[PortSpec]:
    plates = bottom_plates(p.dac.bits)
    return [
        inp("topp", edge="bottom"),
        inp("topn", edge="bottom"),
        *(inp(f"{b}p", edge="bottom") for b in plates),
        *(inp(f"{b}n", edge="bottom") for b in plates),
        clock("clk", edge="top"),
        out("outp", edge="top"),
        out("outn", edge="top"),
        supply("vdd"),
        ground("vss"),
    ]


@generator(params=DacComparatorParams, ports=_ports)
def dac_comparator(p: DacComparatorParams, pdk: Pdk, netlist: Netlist) -> None:
    array = cdac(p.dac, pdk)
    plates = bottom_plates(p.dac.bits)
    for name, side in (("XP", "p"), ("XN", "n")):
        connections = {b: f"{b}{side}" for b in plates}
        netlist.add(name, array, top=f"top{side}", vss="vss", **connections)
    netlist.add(
        "XC",
        strongarm(p.comparator, pdk),
        inp="topp",
        inn="topn",
        clk="clk",
        outp="outp",
        outn="outn",
        vdd="vdd",
        vss="vss",
    )
    # The arrays are mirror images, the comparator on the axis; their
    # parasitics are to match, but for the outputs' to the supplies, which
    # the comparator's own schematic lets differ (its README, "Electrical
    # contract and crossing choice").
    netlist.add_intents(
        Symmetric(("XP", "XN")),
        ParasiticSymmetry(exclude_capacitances=(("outp", "vdd"), ("outp", "vss"))),
    )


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
def dac_comparator_layout(p: DacComparatorParams, layout: Layout) -> None:
    """The arrays side by side, the left one mirrored, under the comparator
    on their axis, their top plates' columns under its inputs; its rails
    taken on to this cell's edges."""
    if not p.comparator.pins:
        raise ValueError(
            "the comparator states no places for its inputs' pins (pins), so it "
            "doesn't abut the arrays: give it the StrongARM's own "
            "(ic/blocks/strongarm/params)"
        )
    comparator = layout.instance("XC", strongarm_picture_layout)
    # Mirrored about the y axis: about the x axis, then a half turn.
    left = layout.instance("XP", cdac_layout).orient(rotation=180, mirror=True)
    right = layout.instance("XN", cdac_layout)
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
    layout.exclude_fill(arrays)

    # The comparator's rails, on to this cell's edges, are its supplies'
    # pins there.
    for net in ("vdd", "vss"):
        for pin in comparator.pins(net):
            r = pin.rect
            rail = (
                Rect(box.x0, r.y0, r.x1, r.y1)
                if r.x1 <= 0
                else Rect(r.x0, r.y0, box.x1, r.y1)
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
        layout.via("vss", x, y, "m1", pin.layer)

    # The other pins are the blocks', where a parent joins them.
    for port in ("clk", "outp", "outn"):
        pin = comparator.pin(port)
        _pin(layout, port, pin.rect, pin.layer)
    for array, side in ((left, "p"), (right, "n")):
        for port in ("top", *bottom_plates(p.dac.bits)):
            pin = array.pin(port)
            _pin(layout, f"{port}{side}", pin.rect, pin.layer)
