"""A block that is unfinished on one PDK, for testing what marks a block
unfinished in `ledare_block`: one transistor, a least gate, whose source
and body join its substrate tap, whose drain is a port of its own, and
whose gate's wire runs on m1 to its pin. Its parameters make the wire long enough to break the PDK's
antenna rules, add a stub of m1 narrower than the PDK's least, which breaks
DRC's width rule, put an n-well between the transistor and its tap, which
puts it beyond the PDK's tap distance, and its requirements ask for what
only the schematic meets, no coupling into the gate, on gf180mcuD, where its
target lists each (`antenna`, `drc`, `tap_distance` and `postlayout`); on
sky130A it breaks none."""

from __future__ import annotations

from ledare import units
from ledare.layout.layout import Layout, Rect, layout, row, single_cuts, tap
from ledare.pdk.pdk import Pdk
from ledare.schematic.intents import Aggressor, Sensitive
from ledare.schematic.schematic import Netlist, generator, ground, inout, inp
from ledare.tests.known_failure_test.unfinished_pb2 import UnfinishedParameters

# The length of the stub of m1 that the parameters may add.
STUB_NM = 1000

# With an n-well between the transistor and its tap: the gap between their
# rows, and the well's space to the transistor's diffusion, under the 1 um
# below which GF180MCU's LU.3 allows 15 um, and to the tap's.
LATCH_UP_GAP_NM = 3000
WELL_SPACE_NM = 600
WELL_TO_TAP_NM = 1000


@generator(parameters=UnfinishedParameters, ports=[ground("b"), inp("g"), inout("d")])
def unfinished(p: UnfinishedParameters, pdk: Pdk, netlist: Netlist) -> None:
    nmos = pdk.device_class("core").nmos(w=p.w, l=p.l)
    netlist.add("M1", nmos, d="d", g="g", s="b", b="b")
    # The gate's wiring, and the drain's beside it, whose coupling the
    # spec holds to a limit of its use's, 0 where the use asks for what
    # only the schematic meets (unfinished.spec, `schematic_only`).
    netlist.add_intents(Sensitive("g"), Aggressor("d"))


@layout(schematic=unfinished)
def unfinished_layout(p: UnfinishedParameters, layout: Layout) -> None:
    """The transistor over its substrate tap, its source joined to the
    tap's rail on m1, as the conformance suite's antenna fixture draws it
    (ledare/signoff/fixtures.py), its drain's pin on its strap, widened
    outward, and its gate's strap on m1
    continued up beyond everything that the rows draw, then `antenna` to the
    right, to the gate's pin at its end; with a stub `stub` wide, upward
    from the middle of that run; and with `latch_up`, the rows further apart
    and an n-well between them, as the conformance suite's tap distance
    fixture draws it, which the rows, placed before it, never see. Its
    source and drain, the least NMOS's, hold one cut each up to m1."""
    layout.state(
        single_cuts(
            ("b", "d"), why="the least NMOS's source and drain hold one cut each"
        )
    )
    native = layout.place_rows(
        row("M1", name="nmos", sd="down"),
        tap("b", name="ground"),
        gaps=(LATCH_UP_GAP_NM,) if p.HasField("latch_up") else (),
    )
    tech = layout.tech
    width = tech.width("m1")
    rail = native.pins["ground.rail"].rect
    (gate,) = [shape for key, shape in native.pins.items() if key.startswith("nmos.g.")]
    for key, region in native.pins.items():
        if key.startswith("nmos.b.sd."):
            x = region.rect.cx
            layout.wire("b", "m1", (x, region.rect.y1 - width // 2), (x, rail.cy))
        elif key.startswith("nmos.d.sd."):
            # The drain's strap alone is less m1 than the PDK's least area:
            # a run outward, away from the gate, as long as that area.
            strap = region.rect
            run = tech.snap_up(tech.area("m1") // width)
            out = strap.cx + (run if strap.cx > gate.rect.cx else -run)
            layout.wire("d", "m1", (strap.cx, strap.cy), (out, strap.cy))
            layout.pin("d", "m1", strap)
    layout.pin("b", "m1", rail)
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
    if p.HasField("latch_up"):
        nmos, taps = native.rows
        reach = tech.snap_up(units.length_nm(p.latch_up))
        well = Rect(
            min(nmos.active.x0, taps.active.x0) - reach,
            tech.snap_up(taps.active.y1 + WELL_TO_TAP_NM),
            max(nmos.active.x1, taps.active.x1) + reach,
            tech.snap_down(nmos.active.y0 - WELL_SPACE_NM),
        )
        layout.add("nwell", well)
