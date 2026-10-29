"""The conformance suite's fixtures (conformance_test.py): for a hazard of
the catalogue (`Signoff` in ic/ledare/pdk/pdk.proto), a layout that breaks
it, drawn with Ledare's API from a PDK's rules, so that one fixture serves
every PDK. Each is a function of the PDK that returns the finished cell, in
`FIXTURES` by the hazard's field; a step of
ic/ledare/docs/proposals/signoff.md that builds a check adds its hazard's.
"""

from __future__ import annotations

from collections.abc import Callable, Mapping

from ic.ledare.layout import mos
from ic.ledare.layout.cell import Cell
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import Layout, row, tap
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.schematic import Block, Netlist, inp

# The antenna's wire: long enough that a least gate on it is far over every
# PDK's limit for m1, by its sidewall: on sky130A, 8.6 of Magic's 400; on
# gf180mcuD, whose least gate that the rows draw is 0.36 by 0.28 um, about
# 8 of ANT.2's 400.
ANTENNA_WIRE_NM = 300_000


def _least_gate(pdk: Pdk) -> Block:
    """An NMOS of one finger of the least length of the PDK's core devices,
    and the least width that the PDK allows and Ledare's rows draw, with a
    contact in its source and drain, a capacitor: its gate the module's one
    port, `g`, its source, drain and body `b`."""
    core = pdk.device_class("core")
    least = core.descriptor.nmos
    tech = Tech(pdk)
    rows = mos.dimensions(tech, least.min_length_nm)
    contacted = tech.snap_up(rows.contact + 2 * rows.diff_ends)
    width = max(least.min_finger_width_nm, contacted)
    netlist = Netlist()
    nmos = core.nmos(w=width, l=least.min_length_nm)
    netlist.add("M1", nmos, d="b", g="g", s="b", b="b")
    return netlist.build("antenna", [inp("g")])


def antenna(pdk: Pdk) -> Cell:
    """A least gate on a long m1 wire: an NMOS of the least size over its
    substrate tap, its source and drain joined to the tap's rail on m1, and
    its gate's strap on m1 continued up beyond everything that the rows
    draw, then ANTENNA_WIRE_NM to the right, to the gate's pin at its end.
    The gate's node reaches no diffusion, which a deck could credit as a
    diode."""
    layout = Layout(_least_gate(pdk), pdk)
    native = layout.place_rows(
        row("M1", name="nmos", sd="down"), tap("b", name="ground")
    )
    tech = Tech(pdk)
    width = tech.width("m1")
    rail = native.pins["ground.rail"].rect
    for key, region in native.pins.items():
        if key.startswith("nmos.b.sd."):
            x = region.rect.cx
            layout.wire("b", "m1", (x, region.rect.y1 - width // 2), (x, rail.cy))
    (gate,) = [shape for key, shape in native.pins.items() if key.startswith("nmos.g.")]
    x = gate.rect.cx
    # Beyond the rows' wells and implants, and so their metal too.
    y = tech.snap_up(native.bbox.y1 + tech.space("m1") + width)
    end = x + ANTENNA_WIRE_NM
    layout.wire("g", "m1", (x, gate.rect.y1 - width // 2), (x, y), (end, y))
    half = tech.snap_up(width // 2)
    layout.pin("g", "m1", Rect(end - half, y - half, end + half, y + half))
    return layout.finish()


# The fixture of each hazard that has one, by its field of `Signoff`.
FIXTURES: Mapping[str, Callable[[Pdk], Cell]] = {
    "antenna": antenna,
}
