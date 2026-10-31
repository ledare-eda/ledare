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
  which `lower` binds to that terminal's window;
* straight m1 `wire`s from terminal to terminal, each running in one
  direction, and no orders, as nothing crosses anything; among them the
  ground return on m1 from the last unit's end to the tap's rail, which a
  picture can't draw, as it lands on a rail with a via;
* `export` of a wire as a port's pin, and of a native terminal, whose placed
  window is then the pin, without a wire of its own (`vin`). Every pin stays
  on m1, at the units' heads, which a parent's `connect` joins only where
  the pad of its via fits a pin's height: `vss`'s wire down to the rail and
  `vin`'s head on both PDKs (on gf180mcuD since the m1 that encloses a
  matched resistor's contacts made the head taller than the pad), but not
  `out`'s joint, an m1 wire of the least width (the pictures' pins are m3,
  which it joins);
* `finish`, which returns the construction as a `Routing` (kept in
  `DividerRouting`), and `lower`, which takes its `graph()` with the placed
  windows, `lower(layout, routing.graph(), pins)`, and sizes and places it on
  the placed geometry by the PDK's rules, checking its clearances. It
  chooses no layer, detour or topology: those are the construction's.

Its one choice that depends on the parameters is the pictures' too, which
units turn over (`turned`, in voltage_divider_layout.py): the last unit is
upright for every chain length, and an even chain turns the first unit
over, so that every wire, the ground return down to the rail among them,
is straight at every size. Unlike the pictures, each drawn for one chain,
it draws a chain of any length, but no variant selects it, as a variant
runs its block's layout: scratch code draws it, and a sweep that names it
with `--layout=` after its file, for all of the run's variants (sweeps.md,
"Things to know").

It isn't the block's layout, so the block's own targets don't check it:
:voltage_divider_authored_check_test_<pdk> runs DRC and LVS at the
block's sizes and at voltage_divider_units2_2's, an even chain, the other
side of its one choice; :voltage_divider_authored_layout_golden and
:voltage_divider_units2_2_authored_layout_golden pin what it draws there;
and :voltage_divider_authored_layout_test checks where it puts the pins,
and which of them a parent's connect joins.
"""

from __future__ import annotations

from dataclasses import dataclass

from ic.blocks.voltage_divider.voltage_divider import voltage_divider
from ic.blocks.voltage_divider.voltage_divider_layout import turned, units
from ic.blocks.voltage_divider.voltage_divider_pb2 import VoltageDividerParameters
from ic.ledare.layout.layout import Devices, Layout, LayoutError, layout
from ic.ledare.layout.routing import Design, DrawnGraph, Routing, lower


@dataclass(frozen=True)
class DividerRouting:
    """Placed resistors and retained routing for inspection and regression tests."""

    resistors: Devices
    routing: Routing
    drawn: DrawnGraph


def draw_authored(p: VoltageDividerParameters, layout: Layout) -> DividerRouting:
    """The matched unit resistors in one row, in the order of the chain,
    turned alternately so that each meets the next at the end they share,
    where a straight M1 wire joins them. The last unit is upright, so that
    its ground end is at the bottom, beside the substrate tap's rail, which
    a straight M1 wire joins. Every port's pin is on M1: the input's on the
    first unit's free terminal, the output's on the wire where the legs
    meet and the ground's on the wire to the rail."""
    if p.top_units < 1 or p.bottom_units < 1:
        raise LayoutError("the divider needs at least one unit in each leg")
    names = units(p)
    r = layout.resistors(*names, flipped=turned(names))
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
def voltage_divider_authored_layout(
    p: VoltageDividerParameters, layout: Layout
) -> None:
    """Join the unit resistors with authored M1 routing; pins stay on M1."""
    draw_authored(p, layout)
