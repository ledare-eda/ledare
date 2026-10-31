"""The voltage divider's authored construction: its unit resistors joined
with the authored routing API (`ic.ledare.layout.routing`; routing.md)
rather than from a picture.

The block keeps it beside its pictures, though they are its layout, as
Ledare's small example of authored routing on placed passive terminals,
without rows, beside the double tail's on transistor rows (decisions/
blocks.md, "The voltage divider's layout is its picture, ..."). It shows:

* `Layout.resistors`, which places the matched units side by side, each
  turned over or not as `flipped` says, above a substrate tap, and whose
  `terminal` gives each placed terminal's window: "a" and "b" on m1, and
  "body", the tap's m1 rail;
* a `Design` with a `pin` for each placed terminal, named by its source,
  which `lower` binds to that terminal's window, and two pins of one source
  where a terminal takes two vias;
* on sky130A (`_chain_on_m1`), straight m1 `wire`s from terminal to
  terminal, each running in one direction, and no orders, as nothing
  crosses anything; among them the ground return on m1 from the last
  unit's end to the tap's rail, which a picture can't draw, as it lands on
  a rail with a via;
* on gf180mcuD (`_chain_on_m2`), as its pictures run the chain there, each
  head that the chain leaves left by two `via`s, ordered apart on their
  cut layer and joined on m2 (`_head`), m2 wires as wide as the parameters
  state the chain's (`wire_width`) between neighbouring heads, orders
  between the units' heads and against the m1 wire from the last head to
  the tap's rail;
* `export` of a wire as a port's pin, and of a native terminal, whose placed
  window is then the pin, without a wire of its own (`vin`, the first
  unit's m1 head on both PDKs). A parent's `connect` joins a pin only
  where the pad of its via fits the pin's height: on sky130A, whose pins
  stay on m1, `vss`'s wire down to the rail and `vin`'s head, but not
  `out`'s joint, an m1 wire of the least width; on gf180mcuD, `vin`'s head
  (since the m1 that encloses a matched resistor's contacts made it taller
  than the pad) and the m2 of `out`'s joint and of `vss`'s last head (the
  pictures' pins are m3, which it joins);
* `finish`, which returns the construction as a `Routing` (kept in
  `DividerRouting`), and `lower`, which takes its `graph()` with the placed
  windows, `lower(layout, routing.graph(), pins)`, and sizes and places it on
  the placed geometry by the PDK's rules, checking its clearances. It
  chooses no layer, detour or topology: those are the construction's.

Its one choice that depends on the parameters is the pictures' too, which
units turn over (`turned`, in voltage_divider_layout.py, which gives it the
units and those turned): the last unit is upright for every chain length,
and an even chain turns the first unit over, so that every wire, the
ground return down to the rail among them, is straight at every size. The
PDK chooses the layer of its chain, as the pictures', one for each PDK,
do.
Unlike the pictures, each drawn for one chain, it draws a chain of any
length.

The block's layout draws it where the parameters choose it (`routing:
AUTHORED`), as the variants voltage_divider_authored and
voltage_divider_units2_2_authored do, at the parameter files' chain and at
voltage_divider_units2_2's, an even one, the other side of its one choice:
their whole suites check it, and :voltage_divider_authored_layout_test
checks where it puts the pins, and which of them a parent's connect joins.
"""

from __future__ import annotations

from collections.abc import Iterable, Sequence
from dataclasses import dataclass
from typing import cast

from ic.blocks.voltage_divider.voltage_divider_pb2 import VoltageDividerParameters
from ic.ledare import units as lengths
from ic.ledare.layout.layout import Devices, Layout, LayoutError
from ic.ledare.layout.routing import (
    Design,
    DrawnGraph,
    Layer,
    Routing,
    Via,
    Wire,
    lower,
)


@dataclass(frozen=True)
class DividerRouting:
    """Placed resistors and retained routing for inspection and regression tests."""

    resistors: Devices
    routing: Routing
    drawn: DrawnGraph


def route_authored(
    p: VoltageDividerParameters,
    layout: Layout,
    names: Sequence[str],
    flipped: Sequence[str],
) -> DividerRouting:
    """The matched unit resistors ``names`` in one row, in the order of the
    chain, those of ``flipped`` turned over, so that each meets the next at
    the end they share, where a straight wire joins them: on m1 on sky130A
    (`_chain_on_m1`), on m2 from two landings on each head on gf180mcuD
    (`_chain_on_m2`). The last unit is upright, so that its ground end is at
    the bottom, beside the substrate tap's rail, which a straight m1 wire
    joins. The input's pin is the first unit's free terminal, on m1; the
    output's is the wire where the legs meet, and the ground's the wire to
    the rail on sky130A and the last head's m2 on gf180mcuD."""
    if p.top_units < 1 or p.bottom_units < 1:
        raise LayoutError("the divider needs at least one unit in each leg")
    r = layout.resistors(*names, flipped=tuple(flipped))
    # The placed terminals by source name ("R0.a", ..., "body"): the m1
    # windows, each already on its net, that `lower` binds the pins to.
    pins = {f"{n}.{t}": r.terminal(n, t) for n in names for t in ("a", "b")}
    pins["body"] = r.terminal(names[-1], "body")

    d = Design("divider")
    if layout.pdk.name == "gf180mcuD":
        _chain_on_m2(d, p, names)
    else:
        _chain_on_m1(d, p, names, pins)
    # The construction is complete: lower its graph onto the placed
    # terminals. A construction that doesn't fit raises a LayoutError for
    # its author to change, rather than being routed some other way.
    routing = d.finish()
    drawn = lower(layout, routing.graph(), pins)
    return DividerRouting(r, routing, drawn)


def _chain_on_m1(
    d: Design,
    p: VoltageDividerParameters,
    names: Sequence[str],
    pins: Iterable[str],
) -> None:
    """The chain on m1, as sky130A's pictures run it, whose limits its
    current is well within, a pin on each of ``pins``, the placed
    terminals."""
    terminals = {name: d.pin(name, source=name) for name in pins}
    # The input has nothing to join inside the cell, so its port's pin is
    # the first unit's free terminal itself.
    d.export("input_port", "vin", terminals[f"{names[0]}.a"])
    # Neighbouring units meet at the end they share, both terminals at one
    # height, so one straight wire joins them, left to right.
    for i, (left, right) in enumerate(zip(names, names[1:])):
        joint = d.wire(
            f"join{i}",
            terminals[f"{left}.b"],
            terminals[f"{right}.a"],
            layer="m1",
            direction="right",
        )
        # The joint between the legs is the output's pin.
        if right == names[p.top_units]:
            d.export("output_port", "out", joint)
    # The last unit is upright, its b end at the bottom, above the tap's
    # rail: one straight wire down to the rail, which is the ground's pin.
    ground = d.wire(
        "body_return",
        terminals[f"{names[-1]}.b"],
        terminals["body"],
        layer="m1",
        direction="down",
    )
    d.export("ground_port", "vss", ground)


def _chain_on_m2(d: Design, p: VoltageDividerParameters, names: Sequence[str]) -> None:
    """The chain on m2, as gf180mcuD's pictures run it, whose limits at
    125 C a head's current falls short of in an m1 run at its least width
    and in one cut: each head that the chain leaves is left by two landings
    (`_head`), and an m2 wire as wide as the parameters state the chain's
    wires (`wire_width`) joins neighbouring units' heads, from the left
    one's right landing to the right one's left, the joint between the legs
    the output's pin."""
    width = lengths.length_nm(p.wire_width) if p.HasField("wire_width") else 0
    # The input has nothing to join inside the cell, so its port's pin is
    # the first unit's free terminal itself.
    d.export("input_port", "vin", d.pin(f"{names[0]}.a", source=f"{names[0]}.a"))
    heads = {name: _head(d, name, width) for name in _left(names)}
    for i, (left, right) in enumerate(zip(names, names[1:])):
        joint = d.wire(
            f"join{i}",
            heads[f"{left}.b"][1],
            heads[f"{right}.a"][0],
            layer="m2",
            direction="right",
            width=width,
        )
        if right == names[p.top_units]:
            d.export("output_port", "out", joint)
    # Each unit's heads' m2 left of the next unit's, on either line.
    for left, right in zip(names, names[1:]):
        for one in (f"{left}.a", f"{left}.b"):
            for two in (f"{right}.a", f"{right}.b"):
                if one in heads and two in heads:
                    d.order(
                        f"{one}.{two}",
                        "left_to_right",
                        [heads[one][2], heads[two][2]],
                        layers=["m2"],
                    )
    # The last unit's b head, at the bottom above the tap's rail: the
    # ground's pin is its landings' m2, and one straight m1 wire down from
    # its left landing joins the head to the rail, which takes the tap's
    # current alone.
    other, end, ground = heads[f"{names[-1]}.b"]
    down = d.wire(
        "body_return", other, d.pin("body", source="body"), layer="m1", direction="down"
    )
    d.order("body_return.side", "left_to_right", [down, end], layers=["m1"])
    d.export("ground_port", "vss", ground)


def _left(names: Sequence[str]) -> list[str]:
    """The heads that the chain leaves, each a unit's terminal: all but the
    first unit's free terminal, the input's pin."""
    return [f"{name}.{t}" for name in names for t in ("a", "b")][1:]


# The layer of the landings' cuts, on which `_head` orders a head's two
# landings: their pads join on the head's m1 and on the bridge's m2, so
# only the cuts are kept a space apart, which an order on m1 doesn't prove
# of them. An order's layers are typed as metals (`Layer`), though the
# lowering keeps the shapes on any layer that it names apart
# (framework_feedback.md, "An order's layers can't name a cut layer").
_CUTS = cast(Layer, "via1")


def _head(d: Design, head: str, width: int) -> tuple[Via, Via, Wire]:
    """``head`` left by two landings, a cut of via1 each, ordered left to
    right, and joined on m2 between them, so that the two cuts share its
    current."""
    left = d.via(
        f"{head}.left", bottom="m1", top="m2", at=d.pin(f"{head}.left.pin", source=head)
    )
    right = d.via(
        f"{head}.right",
        bottom="m1",
        top="m2",
        at=d.pin(f"{head}.right.pin", source=head),
    )
    d.order(f"{head}.landings", "left_to_right", [left, right], layers=[_CUTS])
    bridge = d.wire(
        f"{head}.bridge", left, right, layer="m2", direction="right", width=width
    )
    return left, right, bridge
