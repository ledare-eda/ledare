"""A block that is unfinished on one PDK, for testing what marks a block
unfinished in `ledare_block`: one transistor, a least gate, whose source,
drain and body join its substrate tap, and whose gate's wire runs on m1 to
its pin. Its parameters make the wire long enough to break the PDK's
antenna rules, add a stub of m1 narrower than the PDK's least, which breaks
DRC's width rule, and make its spec ask for what only the schematic meets,
on gf180mcuD, where its target lists each (`antenna`, `drc` and
`postlayout`); on sky130A it breaks none."""

from __future__ import annotations

from ic.ledare import units
from ic.ledare.known_failure_test.unfinished_pb2 import UnfinishedParameters
from ic.ledare.layout.layout import Layout, Rect, layout, row, tap
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.schematic import Netlist, generator, ground, inp

# The length of the stub of m1 that the parameters may add.
STUB_NM = 1000


@generator(parameters=UnfinishedParameters, ports=[ground("b"), inp("g")])
def unfinished(p: UnfinishedParameters, pdk: Pdk, netlist: Netlist) -> None:
    nmos = pdk.device_class("core").nmos(w=p.w, l=p.l)
    netlist.add("M1", nmos, d="b", g="g", s="b", b="b")


@layout(schematic=unfinished)
def unfinished_layout(p: UnfinishedParameters, layout: Layout) -> None:
    """The transistor over its substrate tap, its source and drain joined to
    the tap's rail on m1, as the conformance suite's antenna fixture draws
    it (ic/ledare/layout/signoff/fixtures.py), and its gate's strap on m1
    continued up beyond everything that the rows draw, then `antenna` to the
    right, to the gate's pin at its end; with a stub `stub` wide, upward
    from the middle of that run."""
    native = layout.place_rows(
        row("M1", name="nmos", sd="down"), tap("b", name="ground")
    )
    tech = layout.tech
    width = tech.width("m1")
    rail = native.pins["ground.rail"].rect
    for key, region in native.pins.items():
        if key.startswith("nmos.b.sd."):
            x = region.rect.cx
            layout.wire("b", "m1", (x, region.rect.y1 - width // 2), (x, rail.cy))
    layout.pin("b", "m1", rail)
    (gate,) = [shape for key, shape in native.pins.items() if key.startswith("nmos.g.")]
    x = gate.rect.cx
    # Beyond the rows' wells and implants, and so their metal too.
    y = tech.snap_up(native.bbox.y1 + tech.space("m1") + width)
    end = x + tech.snap_up(units.length_nm(p.antenna))
    layout.wire("g", "m1", (x, gate.rect.y1 - width // 2), (x, y), (end, y))
    if p.HasField("stub"):
        stub = units.length_nm(p.stub)
        middle = tech.snap_up((x + end) // 2)
        layout.add("m1", Rect(middle, y, middle + stub, y + width // 2 + STUB_NM), "g")
    half = tech.snap_up(width // 2)
    layout.pin("g", "m1", Rect(end - half, y - half, end + half, y + half))
