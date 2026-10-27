"""Layout generator for the resistive voltage divider: authored routing on
resistor terminals.

This is the small example of the routing-construction API
(`ic.ledare.layout.routing`; ic/ledare/docs/routing.md) on placed passive
terminals, without transistor rows. It shows:

* `Layout.resistors`, which places the matched units side by side, each
  turned over or not as `flipped` says, above a substrate tap, and whose
  `terminal` gives each placed terminal's window: "a" and "b" on m1, and
  "body", the tap's m1 rail;
* a `Design` with a `pin` for each placed terminal, named by its source,
  which `lower` binds to that terminal's window;
* straight m1 `wire`s from terminal to terminal, each running in one
  direction, and no orders, as nothing crosses anything;
* `export` of a wire as a port's pin, and of a native terminal, whose placed
  window is then the pin, without a wire of its own (`vin`). Every pin stays
  on m1, at the units' heads, rather than on an m3 column over the cell;
* `finish`, which returns the construction as a `Routing` (kept in
  `DividerRouting`), and `lower`, which takes its `graph()` with the placed
  windows, `lower(layout, routing.graph(), pins)`, and sizes and places it on
  the placed geometry by the PDK's rules, checking its clearances. It
  chooses no layer, detour or topology: those are the construction's.

The one choice that depends on the parameters is an orientation: which
units `flipped` turns over. The last unit is upright for every chain length,
and an even chain turns the first unit over, so that every wire, the ground
return down to the rail among them, is straight at every size.

The divider keeps this construction as the small example of authored
routing, beside the double tail's on transistor rows. It is the divider's
only layout until its picture is drawn on a row of resistors, whose
terminals routing pictures route (proposals/composition.md, step 3); then
that picture is to be its default, and this construction stays beside it.
See "Voltage divider" in ic/ledare/docs/decisions/blocks.md.
"""

from __future__ import annotations

from dataclasses import dataclass

from ic.blocks.voltage_divider.voltage_divider import voltage_divider
from ic.blocks.voltage_divider.voltage_divider_pb2 import VoltageDividerParameters
from ic.ledare.layout.layout import Devices, Layout, LayoutError, layout
from ic.ledare.layout.routing import Design, DrawnGraph, Routing, lower


@dataclass(frozen=True)
class DividerRouting:
    """Placed resistors and retained routing for inspection and regression tests."""

    resistors: Devices
    routing: Routing
    drawn: DrawnGraph


def draw_divider(p: VoltageDividerParameters, layout: Layout) -> DividerRouting:
    """The matched unit resistors in one row, in the order of the chain,
    turned alternately so that each meets the next at the end they share,
    where a straight M1 wire joins them. The last unit is upright, so that
    its ground end is at the bottom, beside the substrate tap's rail, which
    a straight M1 wire joins. Every port's pin is on M1: the input's on the
    first unit's free terminal, the output's on the wire where the legs
    meet and the ground's on the wire to the rail."""
    if p.top_units < 1 or p.bottom_units < 1:
        raise LayoutError("the divider needs at least one unit in each leg")
    names = [f"R{k}" for k in range(p.top_units + p.bottom_units)]
    # Turn every unit whose index has the other parity from the last's.
    upright = (len(names) - 1) % 2
    r = layout.resistors(*names, flipped=names[1 - upright :: 2])
    # The placed terminals by source name ("R0.a", ..., "body"): the m1
    # windows, each already on its net, that `lower` binds the pins to.
    pins = {f"{n}.{t}": r.terminal(n, t) for n in names for t in ("a", "b")}
    pins["body"] = r.terminal(names[-1], "body")

    d = Design("divider")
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
    # The construction is complete: lower its graph onto the placed
    # terminals. A construction that doesn't fit raises a LayoutError for
    # its author to change, rather than being routed some other way.
    routing = d.finish()
    drawn = lower(layout, routing.graph(), pins)
    return DividerRouting(r, routing, drawn)


@layout(schematic=voltage_divider)
def voltage_divider_layout(p: VoltageDividerParameters, layout: Layout) -> None:
    """Join the unit resistors with authored M1 routing; pins stay on M1."""
    draw_divider(p, layout)
