"""The voltage divider's authored construction: its unit resistors joined
with the authored routing API (`ledare.layout.routing`; routing.md),
`voltage_divider_procedural`'s layout until its procedural layout
(voltage_divider_procedural_layout.star) took its place (proposals/
procedural_layouts.md, step 5b). Test code now (`testonly`): the parity
test (voltage_divider_procedural_parity_test.py) holds the script's graph,
rows and statements to what this Python gives, byte for byte, until
`Design` goes (step 8), which deletes it. No block's layout draws it.

It shows:

* `place_rows` of one row of resistors, `chain`, as the voltage divider's
  layout places the units: the matched units side by side in the order
  of the chain, each turned over or not as `flipped` says, above a
  substrate tap, whose pins (`NativeRows.pins`) are each placed
  terminal's window, named by the row's names:
  `chain.R0.a`, `chain.R0.b`, ... on m1, and `chain.rail`, the tap's m1
  rail;
* a `Design` with a `pin` for each placed terminal, named by its unit's
  terminal ("R0.a", "body") and bound by its source, the row's name of it,
  and two pins of one source where a terminal takes two vias;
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
  `DividerRouting`), and `lower`, which takes its `graph()` on a snapshot
  of the layout with the rows' pins and objects, as the drawing step
  lowers a stick diagram's graph, `lower(layout.snapshot(),
  routing.graph(), native.pins, objects_of(native))`, and sizes and places
  it on the placed geometry by the PDK's rules, checking its clearances,
  drawing nothing: the layout draws what it returns (`layout.apply`). It
  chooses no layer, detour or topology: those are the construction's.

Its one choice that depends on the parameters is the voltage divider's
layout's too, which units turn over (`turned`), which its stick diagram writes:
the last unit is upright for every chain length, and an even chain turns
the first unit over, so that every wire, the ground return down to the
rail among them, is straight at every size. The PDK chooses the layer of
its chain, as the pictures', one for each PDK, do. Unlike the pictures,
each drawn for one chain, it draws a chain of any length.

Its graph is the one that the divider's procedural layout writes, call
for call (proposals/procedural_layouts.md, "The format"), but for the
names that no message holds: the routing's, the exports' and the orders'
groups'.
"""

from __future__ import annotations

from collections.abc import Sequence
from dataclasses import dataclass

from blocks.voltage_divider.voltage_divider import voltage_divider
from blocks.voltage_divider.voltage_divider_pb2 import VoltageDividerParameters
from ledare import units as lengths
from ledare.layout.layout import Layout, LayoutError, NativeRows, layout, resistors
from ledare.layout.routing import (
    Design,
    DrawnGraph,
    Routing,
    Terminal,
    Via,
    Wire,
    lower,
    objects_of,
)


def units(p: VoltageDividerParameters) -> list[str]:
    """The unit resistors in the order of the chain, from vin to vss, as
    the schematic names them."""
    return [f"R{k}" for k in range(p.top_units + p.bottom_units)]


def turned(names: Sequence[str]) -> tuple[str, ...]:
    """The units turned over: every other one, so that each meets the next
    at the end they share, and the last upright, its ground end at the
    bottom, above the tap's rail; an even chain turns the first."""
    return tuple(names[len(names) % 2 :: 2])


@dataclass(frozen=True)
class DividerRouting:
    """The placed row and retained routing for inspection and regression tests."""

    native: NativeRows
    routing: Routing
    drawn: DrawnGraph


def route_authored(
    p: VoltageDividerParameters,
    layout: Layout,
    names: Sequence[str],
    flipped: Sequence[str],
) -> DividerRouting:
    """The matched unit resistors ``names`` in one row of resistors,
    `chain`, as the pictures place them, in the order of the chain, those
    of ``flipped`` turned over, so that each meets the next at the end they
    share, where a straight wire joins them: on m1 on sky130A
    (`_chain_on_m1`), on m2 from two landings on each head on gf180mcuD
    (`_chain_on_m2`). The last unit is upright, so that its ground end is at
    the bottom, above the substrate tap's rail, which a straight m1 wire
    joins. The input's pin is the first unit's free terminal, on m1; the
    output's is the wire where the legs meet, and the ground's the wire to
    the rail on sky130A and the last head's m2 on gf180mcuD."""
    if p.top_units < 1 or p.bottom_units < 1:
        raise LayoutError("the divider needs at least one unit in each leg")
    native = layout.place_rows(
        resistors(" ".join(names), name="chain", flipped=tuple(flipped))
    )

    d = Design("divider")
    if layout.pdk.name == "gf180mcuD":
        _chain_on_m2(d, p, names)
    else:
        _chain_on_m1(d, p, names)
    # The construction is complete: lower its graph onto the placed row, its
    # pins bound to the row's terminals by their sources and its orders
    # kept from the row's objects, as the drawing step lowers a diagram's.
    # A construction that doesn't fit raises a LayoutError for its author
    # to change, rather than being routed some other way.
    routing = d.finish()
    drawn = lower(layout.snapshot(), routing.graph(), native.pins, objects_of(native))
    layout.apply(drawn.routed)
    return DividerRouting(native, routing, drawn)


def _end(d: Design, name: str, terminal: str | None = None) -> Terminal:
    """A pin on the row's terminal ``terminal`` of a unit, "R0.a", named
    ``name``, by default the terminal itself; its source is the row's name
    of it, "chain.R0.a"."""
    return d.pin(name, source=f"chain.{terminal or name}")


def _chain_on_m1(d: Design, p: VoltageDividerParameters, names: Sequence[str]) -> None:
    """The chain on m1, as sky130A's pictures run it, whose limits its
    current is well within, a pin on each of the row's terminals, the
    units' and the tap's rail's."""
    terminals = {
        name: _end(d, name) for name in (f"{n}.{t}" for n in names for t in "ab")
    }
    terminals["body"] = d.pin("body", source="chain.rail")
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
    d.export("input_port", "vin", _end(d, f"{names[0]}.a"))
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
        "body_return",
        other,
        d.pin("body", source="chain.rail"),
        layer="m1",
        direction="down",
    )
    d.order("body_return.side", "left_to_right", [down, end], layers=["m1"])
    d.export("ground_port", "vss", ground)


def _left(names: Sequence[str]) -> list[str]:
    """The heads that the chain leaves, each a unit's terminal: all but the
    first unit's free terminal, the input's pin."""
    return [f"{name}.{t}" for name in names for t in ("a", "b")][1:]


def _head(d: Design, head: str, width: int) -> tuple[Via, Via, Wire]:
    """``head`` left by two landings, a cut of via1 each, ordered left to
    right, and joined on m2 between them, so that the two cuts share its
    current."""
    left = d.via(
        f"{head}.left", bottom="m1", top="m2", at=_end(d, f"{head}.left.pin", head)
    )
    right = d.via(
        f"{head}.right", bottom="m1", top="m2", at=_end(d, f"{head}.right.pin", head)
    )
    # The pads join on the head's m1 and the bridge's m2; only the cuts
    # need a space between them.
    d.order(f"{head}.landings", "left_to_right", [left, right], layers=["via1"])
    bridge = d.wire(
        f"{head}.bridge", left, right, layer="m2", direction="right", width=width
    )
    return left, right, bridge


def draw_authored(p: VoltageDividerParameters, layout: Layout) -> DividerRouting:
    """Place the units and join them by the authored construction, turned
    so that each meets the next at the end they share (`turned`): on
    sky130A on m1, its pins at the units' heads; on gf180mcuD on m2 from two
    landings on each head, the output's and the ground's pins on m2."""
    names = units(p)
    return route_authored(p, layout, names, turned(names))


@layout(schematic=voltage_divider)
def voltage_divider_authored_layout(
    p: VoltageDividerParameters, layout: Layout
) -> None:
    """The units in one row, joined by the authored construction
    (`draw_authored`): `voltage_divider_procedural`'s layout as it was
    before its port, which its action drew, and the parity test draws."""
    draw_authored(p, layout)
