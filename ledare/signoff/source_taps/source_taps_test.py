"""Tests the source's distance to its taps' check of cells (source_taps.py)
drawn with the rows on both PDKs, their rows recorded as `finish` records
them: an NMOS and a PMOS whose sources are off their bodies, each between
tap rows of its body, which the rows stack at the least gap, turned up and
down, none, each at exactly its least; a mirrored row of two gate nets,
each source at the least of the row as planned, which a row of each device
alone falls short of; the same with a gap asked for between each row and
its taps, each a finding, its distance and the least its value and limit,
and so too where an m1 wire of routing joins a gate's head to the tap, as
narrow as the head or as wide as the tap is long, and where an unmatched
head 20 nm further than the rows stack it has a wire leaving it towards
the tap; fingers of two widths in a row, each source held at its own place
in the row; a device whose source is on its body, which the butted taps
hold, not held; and the check's run by the PDK's answer. Every call of
`sources` that finds its own fingers is held to the Rust path that the sign-off
program reads the check through (`_report.Cells`, signoff/cells/sources.rs): the
same findings and devices held, or the same error (`_alike`)."""

from __future__ import annotations

import dataclasses
import sys
import types
import unittest
from collections.abc import Sequence
from typing import cast
from unittest import mock

from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2, subcells
from ledare.layout import fingers as fingers_lib
from ledare.layout import layout as layout_module
from ledare.layout.cell import (
    Cell,
    RelaxationStatement,
    Shape,
    SingleCutsStatement,
    from_library,
)
from ledare.layout.devices import mos
from ledare.layout.geometry import Rect, Transform
from ledare.layout.layout import Layout, NativeRows
from ledare.layout.tech import Tech, TechError
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import signoff as signoff_lib
from ledare.pdk import signoff_pb2
from ledare.schematic.schematic import Block, Netlist, ground, inout, supply
from ledare.signoff import _report, diagrams, measuring, report_pb2
from ledare.signoff.source_taps import source_taps

PDKS = ("gf180mcuD", "sky130A")
GF180 = pdk_lib.load("gf180mcuD")
ITEM_3 = signoff_lib.load(GF180).source_tap_distance


_python_sources = source_taps.sources


def _alike(
    cell: Cell,
    package: circuit_pb2.Package,
    tech: Tech,
    found: Sequence[fingers_lib.Finger] | None = None,
) -> list[source_taps.Source]:
    """`source_taps.sources`, held, where it finds its own fingers, to the
    Rust path's, of the cells read of their message: the findings of
    `ITEM_3` and the devices held of what it measures, or its error."""
    cells = None
    if found is None and not tech.least_rows:
        cells = _report.Cells(
            cell.library(tech.pdk.name).SerializeToString(),
            package.SerializeToString(),
            tech.pdk.descriptor.SerializeToString(),
            TechError,
        )
    try:
        measured = _python_sources(cell, package, tech, found)
    except Exception as error:
        if cells is not None:
            try:
                cells.source_taps(ITEM_3.SerializeToString())
            except Exception as rust:
                if (type(rust), str(rust)) != (type(error), str(error)):
                    raise AssertionError(f"{rust!r} where the Python raised {error!r}")
            else:
                raise AssertionError(
                    f"the Rust path measured where the Python raised {error!r}"
                )
        raise
    if cells is not None:
        found_rust, held = cells.source_taps(ITEM_3.SerializeToString())
        rust = [report_pb2.SignoffFinding.FromString(f) for f in found_rust]
        python = source_taps.findings(ITEM_3, measured)
        if rust != python or held != source_taps.held(measured):
            raise AssertionError(
                f"the Rust path found {rust}, {held} where the Python {python}"
            )
    return measured


def setUpModule() -> None:
    patched = mock.patch.object(source_taps, "sources", _alike)
    patched.start()
    unittest.addModuleCleanup(patched.stop)


def _recorded(layout: Layout, native: NativeRows) -> None:
    """`layout`'s cell with its rows `native` recorded as `finish` records
    them, its tap rows and its transistor rows' plans, which the check
    draws again."""
    layout.cell.tap_rows = layout_module._tap_rows(layout.tech, native)
    layout.cell.transistor_rows = layout_module._transistor_rows(native)


def _ringed(pdk: pdk_lib.Pdk, gap: int = 2000) -> tuple[Block, Cell]:
    """MN, an NMOS from s to d, its body vss, in a ring of vss whose tap rows
    stand `gap` above and below it, so that the ring's columns stand
    nearest its sources, and MP in a ring of vdd above it, recorded as
    `finish` records them (!1271's review)."""
    core = pdk.device_class("core")
    netlist = Netlist()
    netlist.add(
        "MN", core.nmos(w=1000, l=core.min_length_nm), d="d", g="g", s="s", b="vss"
    )
    netlist.add(
        "MP", core.pmos(w=1000, l=core.min_length_nm), d="w", g="k", s="t", b="vdd"
    )
    ports = [inout(n) for n in ("d", "g", "s", "w", "k", "t")]
    block = netlist.build("ringed", [*ports, supply("vdd"), ground("vss")])
    layout, native = diagrams.rows(
        block,
        "ringed.stk",
        pdk,
        diagrams.frame_of(
            'pring := rail("vdd")',
            'p := row("MP", sd = "up")',
            'well := rail("vdd", ring = pring)',
            'nring := rail("vss")',
            'n := row("MN", sd = "up")',
            'bottom := rail("vss", ring = nring)',
            statements=[
                f"exact_gap(nring, n, {gap})",
                f"exact_gap(n, bottom, {gap})",
                f"exact_gap(pring, p, {gap})",
                f"exact_gap(p, well, {gap})",
                "exact_gap(well, nring, 0)",
            ],
        ),
    )
    layout.cell.guard_rings = layout_module._guard_rings(native)
    _recorded(layout, native)
    layout.cell.freeze()
    return block, layout.cell


def _block(pdk: pdk_lib.Pdk) -> Block:
    """MOSFETs of two fingers 1 um wide: MN, an NMOS from s to z, its body
    vss; MP, a PMOS from t to w, its body vdd; and MS, an NMOS from y to
    vss, its source on its body."""
    core = pdk.device_class("core")
    netlist = Netlist()
    two = core.nmos(w=2000, l=core.min_length_nm, fingers=2)
    netlist.add("MN", two, d="z", g="g", s="s", b="vss")
    netlist.add(
        "MP",
        core.pmos(w=2000, l=core.min_length_nm, fingers=2),
        d="w",
        g="k",
        s="t",
        b="vdd",
    )
    netlist.add("MS", two, d="y", g="h", s="vss", b="vss")
    ports = [inout(n) for n in ("s", "z", "g", "t", "w", "k", "y", "h")]
    return netlist.build("source_taps_check", [*ports, supply("vdd"), ground("vss")])


def _drawn(pdk: pdk_lib.Pdk, up: bool = True, gap: int = 0) -> tuple[Block, Cell]:
    """MP's row between tap rows of vdd, and MN's and MS's between tap rows
    of vss, turned `up` or the other way, `gap` asked for between MP's and
    MN's rows and the taps beside them, and none between the other rows,
    or each as near as the rules let it, unrouted, as the sign-off checks
    read a cell."""
    block = _block(pdk)
    sd, other = ("up", "down") if up else ("down", "up")
    # With a gap, the gaps between rails are pinned to none, as Python's
    # place_rows pinned every gap where it was given any.
    apart = (
        ("power", "mp", gap),
        ("mp", "well", gap),
        ("well", "top", 0),
        ("top", "mn", gap),
        ("mn", "middle", gap),
        ("middle", "ms", 0),
        ("ms", "bottom", 0),
    )
    layout, native = diagrams.rows(
        block,
        "source_taps.stk",
        pdk,
        diagrams.frame_of(
            'power := rail("vdd")',
            f'mp := row("MP", sd = "{sd}")',
            'well := rail("vdd")',
            'top := rail("vss")',
            f'mn := row("MN", sd = "{other}")',
            'middle := rail("vss")',
            f'ms := row("MS", sd = "{sd}")',
            'bottom := rail("vss")',
            statements=[f"exact_gap({a}, {b}, {g})" for a, b, g in apart]
            if gap
            else [],
        ),
    )
    _recorded(layout, native)
    layout.cell.freeze()
    return block, layout.cell


# The orientations under which a subcell is flattened into its placer's
# cell: turned 180, and mirrored, each moved.
_TURNS = (Transform(40000, 30000, 180, False), Transform(40000, 30000, 0, True))


def _flattened(block: Block, cell: Cell, turn: Transform) -> Cell:
    """`cell`, of `block`, as a subcell `first` of a cell of `block` that
    places it by `turn` and flattens it, as a placer's `finish` does last
    (layout/subcells.py), finished."""
    cell.subcell = True
    top = Cell(cell.name)
    top.place("first", cell).transform = turn
    subcells.flatten(top, block.module)
    top.freeze()
    return top


def _wired(pdk: pdk_lib.Pdk, wide: bool = False) -> tuple[Block, Cell]:
    """MG, an NMOS of one finger 1 um wide from s to z, its gate and body
    on vss, its row 2 um above the tap row of vss, its gates' head facing
    the tap, and a wire on vss on each conductor up to m1 from its head's
    contact down to a contact of the tap, routing that joins the two rows;
    as wide as the tap is long where `wide`."""
    core = pdk.device_class("core")
    netlist = Netlist()
    netlist.add(
        "MG", core.nmos(w=1000, l=core.min_length_nm), d="z", g="vss", s="s", b="vss"
    )
    block = netlist.build("wired_gate", [inout("s"), inout("z"), ground("vss")])
    layout, native = diagrams.rows(
        block,
        "wired_gate.stk",
        pdk,
        diagrams.frame_of(
            'mg := row("MG", sd = "up")',
            'tap := rail("vss")',
            statements=["exact_gap(mg, tap, 2000)"],
        ),
    )
    _recorded(layout, native)
    shapes = layout.cell.shapes
    taps = [s.rect for s in shapes if s.layer == "tap"]
    poly = [s.rect for s in shapes if s.layer == "poly"]
    contacts = [s.rect for s in shapes if s.layer == "contact"]
    head = max(
        (c for c in contacts if any(p.overlaps(c) for p in poly)), key=lambda c: c.x0
    )
    below = min(
        (c for c in contacts if any(t.overlaps(c) for t in taps)),
        key=lambda c: abs(c.cx - head.cx),
    )
    wire = Rect(head.x0 - 100, below.y0 - 100, head.x1 + 100, head.y1 + 100)
    if wide:
        (whole,) = taps
        wire = Rect(whole.x0, wire.y0, whole.x1, wire.y1)
    straps = mos.dimensions(Tech(pdk), core.min_length_nm).straps
    shapes.extend(Shape(layer, wire, "vss") for layer in straps)
    layout.cell.freeze()
    return block, layout.cell


def _headed(
    pdk: pdk_lib.Pdk,
    gap: int,
    reach: int = 0,
    least_poly: bool = False,
    contact_rows: int = 1,
    width: int = 1000,
) -> tuple[Block, Cell, Rect]:
    """MH, an NMOS of one finger `width` wide from s to z, gated by g, its body
    vss, matched to nothing, its row below the tap row of vss, of
    `contact_rows` rows of contacts, its gates' head facing it, `gap`
    further from it than the rows stack them, the envelopes' least gap and
    `gap` asked for between them; poly to diffusion at the PDK's least
    where `least_poly` (`least_spaces(layers="poly")`), which the cell
    records as `finish` does; where `reach`, a wire on g on m1 from its
    head's contact `reach` towards the tap, routing that leaves the head;
    and its head's contacts' bound."""
    core = pdk.device_class("core")
    netlist = Netlist()
    netlist.add(
        "MH", core.nmos(w=width, l=core.min_length_nm), d="z", g="g", s="s", b="vss"
    )
    block = netlist.build("headed", [inout("s"), inout("z"), inout("g"), ground("vss")])
    why = "a test's poly at the PDK's least"

    def laid(gaps: Sequence[str]) -> tuple[Layout, NativeRows]:
        stated = [*gaps]
        if least_poly:
            stated.append(f'least_spaces(layers = ["poly"], why = "{why}")')
        return diagrams.rows(
            block,
            "headed.stk",
            pdk,
            diagrams.frame_of(
                f'tap := rail("vss", contact_rows = {contact_rows})',
                'mh := row("MH", sd = "down")',
                statements=stated,
            ),
        )

    placed = {r.declaration.name: r for r in laid([])[1].rows}
    least = placed["tap"].envelope.y0 - placed["mh"].envelope.y1
    layout, native = laid([f"exact_gap(tap, mh, {least + gap})"])
    _recorded(layout, native)
    if least_poly:
        layout.cell.least_rows = [RelaxationStatement((), ("poly",), why)]
    shapes = layout.cell.shapes
    poly = [s.rect for s in shapes if s.layer == "poly"]
    diff = [s.rect for s in shapes if s.layer == "diff"]
    head = Rect.bounding(
        s.rect
        for s in shapes
        if s.layer == "contact"
        and any(p.overlaps(s.rect) for p in poly)
        and not any(d.overlaps(s.rect) for d in diff)
    )
    if reach:
        shapes.append(
            Shape("m1", Rect(head.x0, head.y0, head.x1, head.y1 + reach), "g")
        )
    layout.cell.freeze()
    return block, layout.cell, head


def _framed(pdk: pdk_lib.Pdk, gap: int) -> tuple[Block, Cell]:
    """MA and MB, NMOS of one finger 1 um wide each from their own sources
    to their own drains, their body vss, each in a frame of its own below a
    tap row of vss, the frames aligned at their taps' rails: MA's sources
    and drains facing its tap, `gap` further from it than the rows stack
    them, and MB's heads facing its, as near as the rows stack them, so
    that the two rows' diffusion shares a band across."""
    core = pdk.device_class("core")
    netlist = Netlist()
    for device in ("MA", "MB"):
        low = device.lower()
        netlist.add(
            device,
            core.nmos(w=1000, l=core.min_length_nm),
            d="d" + low,
            g="g" + low,
            s="s" + low,
            b="vss",
        )
    ports = [inout(p + d) for d in ("ma", "mb") for p in ("d", "g", "s")]
    block = netlist.build("framed", [*ports, ground("vss")])

    def frames(gap: int | None) -> tuple[Layout, NativeRows]:
        # Two frames, their top rows, the taps, aligned at their tops.
        stated = f"    statements = [exact_gap(ta, ra, {gap})],\n" if gap else ""
        text = (
            "layout(\n    frames = [\n"
            "        frame(\n"
            "            columns = [left_end(ta, ra), right_end(ta, ra)],\n"
            '            rows = [ta := rail("vss"), ra := row("MA", sd = "up")],\n'
            "        ),\n"
            "        frame(\n"
            "            columns = [left_end(tb, rb), right_end(tb, rb)],\n"
            '            rows = [tb := rail("vss"), rb := row("MB", sd = "down")],\n'
            "        ),\n"
            "    ],\n"
            '    align = "top",\n'
            f"{stated})\n"
        )
        return diagrams.rows(block, "framed.stk", pdk, text)

    placed = {r.declaration.name: r for r in frames(None)[1].rows}
    least = placed["ta"].envelope.y0 - placed["ra"].envelope.y1
    layout, native = frames(least + gap)
    _recorded(layout, native)
    layout.cell.freeze()
    return block, layout.cell


def _butted(pdk: pdk_lib.Pdk) -> tuple[Block, Cell]:
    """MS, an NMOS of two fingers 1 um wide, its sources on its body vss,
    and MH, an NMOS of one finger 1 um wide from sh to dh, its body vss, in
    a butted row, "MS / MH", which butts a tap of vss to MS's outer end on
    vss; and a tap row of vss 3 um below, so that MS's butted tap stands
    nearer MH's sources than it."""
    core = pdk.device_class("core")
    netlist = Netlist()
    netlist.add(
        "MS",
        core.nmos(w=2000, l=core.min_length_nm, fingers=2),
        d="ds",
        g="gs",
        s="vss",
        b="vss",
    )
    netlist.add(
        "MH", core.nmos(w=1000, l=core.min_length_nm), d="dh", g="gh", s="sh", b="vss"
    )
    ports = [inout(n) for n in ("ds", "gs", "dh", "gh", "sh")]
    block = netlist.build("butted", [*ports, ground("vss")])
    layout, native = diagrams.rows(
        block,
        "butted_row.stk",
        pdk,
        diagrams.frame_of(
            'r := row("MS / MH", sd = "up", butted = True)',
            'far := rail("vss")',
            statements=["exact_gap(r, far, 3000)"],
        ),
    )
    _recorded(layout, native)
    layout.cell.freeze()
    return block, layout.cell


def _placed(pdk: pdk_lib.Pdk, gap: int, butted: bool = False) -> tuple[Block, Cell]:
    """MH, an NMOS of one finger 1 um wide from sh to dh, its body vss, its
    gates' head facing up, a tap row of vss 3 um below it, and X1, a placed
    block, its rows recorded as `finish` records them, above MH's row: an
    NMOS above a tap row of vss of its own, its tap row `gap` further from
    MH's diffusion than the rows would stack a tap row of vss beside it;
    or, `butted`, MC, an NMOS of two fingers whose sources are on its body,
    in a butted row below a tap row of its own 3 um above it, placed so that
    a butted tap of its row stands over MH's source, `gap` further from it
    than the check holds it to."""
    core = pdk.device_class("core")
    inner = Netlist()
    inner.add(
        "MC",
        core.nmos(w=2000, l=core.min_length_nm, fingers=2),
        d="dc",
        g="gc",
        s="vss",
        b="vss",
    )
    child = inner.build(f"child_{butted}", [inout("dc"), inout("gc"), ground("vss")])
    if butted:
        text = diagrams.frame_of(
            'cfar := rail("vss")',
            'mc := row("MC", sd = "up", butted = True)',
            statements=["exact_gap(cfar, mc, 3000)"],
        )
    else:
        text = diagrams.frame_of('mc := row("MC", sd = "up")', 'ctap := rail("vss")')
    above, child_rows = diagrams.rows(child, "child.stk", pdk, text)
    _recorded(above, child_rows)
    above.cell.freeze()
    netlist = Netlist()
    netlist.add(
        "MH", core.nmos(w=1000, l=core.min_length_nm), d="dh", g="gh", s="sh", b="vss"
    )
    netlist.add("X1", child, dc="dc", gc="gc", vss="vss")
    ports = [inout(n) for n in ("dh", "gh", "sh", "dc", "gc")]
    block = netlist.build(f"placing_{butted}", [*ports, ground("vss")])
    (mc,) = above.cell.transistor_rows
    # The tap of X1 that stands lowest, nearest MH: its tap row, or a butted
    # tap at its row's end.
    near = min(
        (
            s.rect
            for s in above.cell.shapes
            if s.layer == "tap" and (not butted or s.rect.touches(mc.active))
        ),
        key=lambda r: (r.y0, r.x0),
    )

    def laid(dy: int, dx: int) -> Layout:
        layout, native = diagrams.rows(
            block,
            "placing.stk",
            pdk,
            diagrams.frame_of(
                'mh := row("MH", sd = "down")',
                'far := rail("vss")',
                statements=["exact_gap(mh, far, 3000)"],
            ),
        )
        _recorded(layout, native)
        layout.cell.place("X1", above.cell).move(dx, dy)
        return layout

    first = laid(0, 0)
    (finger,) = [
        f for f in fingers_lib.fingers(first.cell, block.package) if not f.path
    ]
    region = source_taps._source_region(finger, [finger])
    top = finger.diffusion.y1
    dx = region.cx - near.cx if butted else 0
    if butted:
        # The least that the check holds MH's source to, X1's row placed
        # 1 um above it, where the butted tap is its nearest.
        trial = laid(top + 1000 - near.y0, dx)
        trial.cell.freeze()
        (source,) = source_taps.sources(trial.cell, block.package, Tech(pdk))
        least = source.least
    else:
        # How far the rows stack a tap row of vss beside MH's heads.
        headed, alone, _ = _headed(pdk, 0)
        (stacked,) = source_taps.sources(alone, headed.package, Tech(pdk))
        least = stacked.least
    layout = laid(top + least + gap - near.y0, dx)
    layout.cell.freeze()
    return block, layout.cell


def _mixed(pdk: pdk_lib.Pdk) -> tuple[Block, Cell]:
    """MA, an NMOS of one finger 0.5 um wide from sa to a, and MB, one of
    1 um from sb to b, their bodies vss, side by side in a row below the tap
    row of vss, their sources and drains facing it, so that MA's source
    stands 0.5 um further from the tap than MB's."""
    core = pdk.device_class("core")
    netlist = Netlist()
    netlist.add(
        "MA", core.nmos(w=500, l=core.min_length_nm), d="a", g="ga", s="sa", b="vss"
    )
    netlist.add(
        "MB", core.nmos(w=1000, l=core.min_length_nm), d="b", g="gb", s="sb", b="vss"
    )
    ports = [inout(n) for n in ("a", "ga", "sa", "b", "gb", "sb")]
    block = netlist.build("mixed_widths", [*ports, ground("vss")])
    layout, native = diagrams.rows(
        block,
        "mixed.stk",
        pdk,
        diagrams.frame_of('top := rail("vss")', 'r := row("MA MB", sd = "up")'),
    )
    _recorded(layout, native)
    layout.cell.freeze()
    return block, layout.cell


def _gates(pdk: pdk_lib.Pdk, names: str, fingers: int) -> tuple[Block, Cell]:
    """NMOS of `fingers` fingers 1 um wide each, from their own sources to
    their own drains, each gated by a net of its own, their body vss, in
    the row `names` above the tap row of vss, their gates' heads facing it,
    as near as the rows stack them, recorded as `finish` records them."""
    core = pdk.device_class("core")
    netlist = Netlist()
    devices = sorted({n for n in names.split() if n not in ("|", "~", "/")})
    for device in devices:
        low = device.lower()
        netlist.add(
            device,
            core.nmos(w=1000 * fingers, l=core.min_length_nm, fingers=fingers),
            d="d" + low,
            g="g" + low,
            s="s" + low,
            b="vss",
        )
    ports = [inout(p + d.lower()) for d in devices for p in ("d", "g", "s")]
    block = netlist.build("gates", [*ports, ground("vss")])
    layout, native = diagrams.rows(
        block,
        "gates.stk",
        pdk,
        diagrams.frame_of(f'r := row("{names}", sd = "up")', 'tap := rail("vss")'),
    )
    _recorded(layout, native)
    layout.cell.freeze()
    return block, layout.cell


def _placed_twice(
    pdk: pdk_lib.Pdk, placements: Sequence[Transform]
) -> tuple[Block, Cell, Cell]:
    """One subcell of MN's and MS's rows between a tap row of its own placed
    by each of `placements` above a far tap row of the cell's, flattened, as
    a placer's finish does, which shares the subcell's records between its
    scopes; and the same cell with each scope's records objects of its own."""
    core = pdk.device_class("core")
    two = core.nmos(w=2000, l=core.min_length_nm, fingers=2)
    netlist = Netlist()
    netlist.add("MN", two, d="z", g="g", s="s", b="vss")
    netlist.add("MS", two, d="y", g="h", s="vss", b="vss")
    nets = [*(inout(n) for n in ("s", "z", "g", "y", "h")), ground("vss")]
    block = netlist.build("source_taps_apart", nets)
    many = core.nmos(
        w=2000 * len(placements),
        l=core.min_length_nm,
        fingers=2 * len(placements),
    )
    whole = Netlist()
    whole.add("MN", many, d="z", g="g", s="s", b="vss")
    whole.add("MS", many, d="y", g="h", s="vss", b="vss")
    top_block = whole.build("source_taps_whole", nets)
    scratch, native = diagrams.rows(
        block,
        "far.stk",
        pdk,
        diagrams.frame_of('far := rail("vss")', 'ms := row("MS", sd = "up")'),
    )
    (record,) = [
        r
        for r in layout_module._tap_rows(scratch.tech, native)
        if any(
            owner == "far" and s.layer == "tap" and s.rect == r.tap
            for s, owner in native.owners.items()
        )
    ]
    far = record.tap
    drawing, rows = diagrams.rows(
        block,
        "own.stk",
        pdk,
        diagrams.frame_of(
            'mn := row("MN", sd = "up")',
            'own := rail("vss")',
            'ms := row("MS", sd = "up")',
        ),
    )
    _recorded(drawing, rows)
    (own,) = (r.tap for r in drawing.cell.tap_rows)
    rise = far.y1 + 3000 + rows.rows[0].active.y1
    drawing.cell.freeze()
    drawing.cell.subcell = True
    tops = []
    for apart in (False, True):
        top = Cell(top_block.name)
        top.shapes = [s for s, owner in native.owners.items() if owner == "far"] + [
            s
            for s in scratch.cell.shapes
            if s.layer == "pplus" and s.rect.overlaps(far)
        ]
        top.tap_rows = [record]
        for k, p in enumerate(placements):
            placed = Transform(p.x, rise + p.y, p.rotation, p.mirror)
            top.add("nwell", placed.rect(own))
            top.place(f"p{k}", drawing.cell).transform = placed
        subcells.flatten(top, top_block.module)
        if apart:
            top.subcells = [
                dataclasses.replace(
                    scope,
                    transistor_rows=tuple(
                        dataclasses.replace(r) for r in scope.transistor_rows
                    ),
                )
                for scope in top.subcells
            ]
        top.freeze()
        tops.append(top)
    return top_block, tops[0], tops[1]


class FindingsTest(unittest.TestCase):
    def test_a_mirrored_row_is_drawn_as_planned(self) -> None:
        """MA and MB, of two fingers each, gated by nets of their own, in a
        mirrored row, "MA MB | MB MA", their gates' heads facing the tap row
        beside it, as near as the rows stack them: each source at exactly
        the least of the row as the rows draw it from the plan that the
        cell records, on both PDKs; and, without that record, a
        RebuildError, as the check can't draw the row again."""
        for name in PDKS:
            with self.subTest(name):
                pdk = pdk_lib.load(name)
                tech = Tech(pdk)
                block, cell = _gates(pdk, "MA MB | MB MA", 2)
                measured = source_taps.sources(cell, block.package, tech)
                self.assertEqual(sorted({s.device for s in measured}), ["MA", "MB"])
                for source in measured:
                    self.assertEqual(source.distance, source.least, source)
                unrecorded = Cell(cell.name)
                unrecorded.shapes = list(cell.shapes)
                unrecorded.tap_rows = list(cell.tap_rows)
                unrecorded.freeze()
                with self.assertRaisesRegex(
                    source_taps.RebuildError, "fingers of MA, MB stand in no"
                ):
                    source_taps.sources(unrecorded, block.package, tech)

    def test_routing_between_the_rows_is_no_part_of_them(self) -> None:
        """MG's row 2 um from its tap row falls short, though an m1 wire
        joins its head's contact to the tap's, which neither row draws: the
        least is of the rows' own shapes, on both PDKs."""
        for name in PDKS:
            with self.subTest(name):
                pdk = pdk_lib.load(name)
                block, cell = _wired(pdk)
                (source,) = {
                    s for s in source_taps.sources(cell, block.package, Tech(pdk))
                }
                self.assertEqual(source.device, "MG")
                self.assertGreaterEqual(source.distance, 2000)
                self.assertLess(source.least, 2000)
                (finding,) = source_taps.findings(ITEM_3, [source])
                self.assertEqual(finding.item, "MG")

    def test_a_feed_as_wide_as_the_tap_is_no_part_of_it(self) -> None:
        """MG's row 2 um from its tap row, with the wire from its head's
        contact down to the tap's as wide as the tap is long, over every
        contact of the tap: the tap is the rows', its rail as tall as they
        draw it, so the least is as it was and MG falls short."""
        for name in PDKS:
            with self.subTest(name):
                pdk = pdk_lib.load(name)
                tech = Tech(pdk)
                block, narrow = _wired(pdk)
                block, wide = _wired(pdk, wide=True)
                (before,) = source_taps.sources(narrow, block.package, tech)
                (source,) = source_taps.sources(wide, block.package, tech)
                self.assertEqual(source.least, before.least)
                self.assertGreaterEqual(source.distance, 2000)
                (finding,) = source_taps.findings(ITEM_3, [source])
                self.assertEqual(finding.item, "MG")

    def test_a_wire_leaving_a_head_moves_no_limit(self) -> None:
        """MH, matched to nothing, its gates' head facing its tap row, 20 nm
        further from it than the rows stack it, with a wire on its gate's
        net from its head's contact 120 nm towards the tap, past the pad
        that the rows draw an unmatched head: the least is as it is without
        the wire, and MH falls short by the 20 nm, on both PDKs."""
        for name in PDKS:
            with self.subTest(name):
                pdk = pdk_lib.load(name)
                tech = Tech(pdk)
                block, bare, _ = _headed(pdk, 0)
                (stacked,) = source_taps.sources(bare, block.package, tech)
                self.assertEqual(stacked.distance, stacked.least)
                block, wired, _ = _headed(pdk, 20, reach=120)
                (source,) = source_taps.sources(wired, block.package, tech)
                self.assertEqual(source.least, stacked.least)
                self.assertEqual(source.distance, stacked.least + 20)
                (finding,) = source_taps.findings(ITEM_3, [source])
                self.assertEqual(finding.item, "MH")

    def test_the_rows_least_figures_are_the_cell_s(self) -> None:
        """MH, a finger 2 um wide, its gates' head facing its tap row, poly
        to diffusion at the PDK's least as the block states, which the cell
        records, 5 nm further from it than the rows stack them: the check,
        through the sign-off action's measure and the cell's library, draws
        the row at the least figures as the rows did, so MH falls short by
        the 5 nm, on both PDKs. On gf180mcuD the relaxed figure, DFM.7's,
        would stand the tap 10 nm further."""
        for name in PDKS:
            with self.subTest(name):
                pdk = pdk_lib.load(name)
                block, at, _ = _headed(pdk, 0, least_poly=True, width=2000)
                (stacked,) = source_taps.sources(at, block.package, Tech(pdk))
                self.assertEqual(stacked.distance, stacked.least)
                block, relaxed, _ = _headed(pdk, 0, width=2000)
                (wider,) = source_taps.sources(relaxed, block.package, Tech(pdk))
                if name == "gf180mcuD":
                    self.assertEqual(wider.least - stacked.least, 10)
                block, cell, _ = _headed(pdk, 5, least_poly=True, width=2000)
                found = measuring.measure(cell.library(pdk.name), block.package, pdk)
                self.assertEqual(
                    [
                        e.reason
                        for e in found.errors
                        if e.hazard == "source_tap_distance"
                    ],
                    [],
                )
                if signoff_lib.load(pdk).source_tap_distance.HasField("limits"):
                    (finding,) = [
                        f for f in found.findings if f.hazard == "source_tap_distance"
                    ]
                    self.assertEqual(finding.item, "MH")
                    self.assertAlmostEqual(finding.limit, stacked.least / 1000)
                    self.assertAlmostEqual(finding.value, (stacked.least + 5) / 1000)

    def test_a_short_tap_of_four_rows_is_drawn_along_its_row(self) -> None:
        """MH's tap row of four rows of contacts, taller than the one finger
        that it spans is long, its gates' head facing it 20 nm further than
        the rows stack them: the tap is drawn again along x, as the cell
        records a tap row, so MH falls short by the 20 nm, on both PDKs."""
        for name in PDKS:
            with self.subTest(name):
                pdk = pdk_lib.load(name)
                tech = Tech(pdk)
                block, at, _ = _headed(pdk, 0, contact_rows=4)
                (tall,) = [s.rect for s in at.shapes if s.layer == "tap"]
                self.assertGreater(tall.height, tall.width)
                (stacked,) = source_taps.sources(at, block.package, tech)
                self.assertEqual(stacked.distance, stacked.least)
                block, cell, _ = _headed(pdk, 20, contact_rows=4)
                (source,) = source_taps.sources(cell, block.package, tech)
                self.assertEqual(source.least, stacked.least)
                self.assertEqual(source.distance, stacked.least + 20)
                (finding,) = source_taps.findings(ITEM_3, [source])
                self.assertEqual(finding.item, "MH")

    def test_each_frame_s_row_is_its_own(self) -> None:
        """MA's and MB's rows, in frames of their own whose diffusion shares
        a band across, turned opposite ways, MA 20 nm further from its tap
        than the rows stack them: each row is drawn from its own plan, so MA
        falls short by the 20 nm, and MB, at its least, doesn't, on both
        PDKs."""
        for name in PDKS:
            with self.subTest(name):
                pdk = pdk_lib.load(name)
                tech = Tech(pdk)
                block, at = _framed(pdk, 0)
                stacked = {
                    s.device: s for s in source_taps.sources(at, block.package, tech)
                }
                for source in stacked.values():
                    self.assertEqual(source.distance, source.least, source)
                block, cell = _framed(pdk, 20)
                measured = {
                    s.device: s for s in source_taps.sources(cell, block.package, tech)
                }
                self.assertEqual(measured["MA"].least, stacked["MA"].least)
                self.assertEqual(measured["MA"].distance, stacked["MA"].least + 20)
                self.assertEqual(measured["MB"].distance, measured["MB"].least)
                self.assertEqual(
                    [
                        f.item
                        for f in source_taps.findings(ITEM_3, list(measured.values()))
                    ],
                    ["MA"],
                )

    def test_a_rail_recorded_taller_than_drawn_is_an_error(self) -> None:
        """MH 20 nm further from its tap row than the rows stack them, the
        tap row's rail recorded 2 um taller than the cell drew it, which
        would raise the limit past the 20 nm: the tap row drawn again
        reaches past the cell's metal, a RebuildError naming it, which the
        sign-off report gives as the check's error, not a limit."""
        for name in PDKS:
            with self.subTest(name):
                pdk = pdk_lib.load(name)
                block, cell, _ = _headed(pdk, 20)
                (record,) = cell.tap_rows
                taller = Cell(cell.name)
                taller.shapes = list(cell.shapes)
                taller.transistor_rows = list(cell.transistor_rows)
                taller.tap_rows = [
                    dataclasses.replace(record, rail_height=record.rail_height + 2000)
                ]
                taller.freeze()
                with self.assertRaisesRegex(
                    source_taps.RebuildError, "the tap row at .* isn't all drawn"
                ):
                    source_taps.sources(taller, block.package, Tech(pdk))
                found = measuring.measure(taller.library(pdk.name), block.package, pdk)
                if signoff_lib.load(pdk).source_tap_distance.HasField("limits"):
                    (error,) = [
                        e for e in found.errors if e.hazard == "source_tap_distance"
                    ]
                    self.assertIn("the tap row at", error.reason)

    def test_metal_drawn_smaller_than_the_rows_draw_it_is_an_error(self) -> None:
        """MH's row, its head's pad or a strap of its source or drain on m1
        drawn 10 nm short of what the rows draw at its edge, so that the row
        drawn again, its diffusion and contacts the cell's, reaches past the
        cell's metal: a RebuildError naming the row."""
        for name in PDKS:
            for which in ("head", "strap"):
                with self.subTest(name, which=which):
                    pdk = pdk_lib.load(name)
                    block, cell, head = _headed(pdk, 20)
                    diff = [s.rect for s in cell.shapes if s.layer == "diff"]
                    cuts = [
                        s.rect
                        for s in cell.shapes
                        if s.layer == "contact"
                        and (
                            head.contains(s.rect)
                            if which == "head"
                            else any(d.contains(s.rect) for d in diff)
                        )
                    ]
                    short = [
                        s
                        for s in cell.shapes
                        if s.layer == "m1" and any(s.rect.overlaps(c) for c in cuts)
                    ]
                    self.assertTrue(short)
                    trimmed = Cell(cell.name)
                    trimmed.shapes = [
                        Shape(
                            s.layer,
                            Rect(s.rect.x0, s.rect.y0, s.rect.x1, s.rect.y1 - 10),
                            s.net,
                        )
                        if s in short
                        else s
                        for s in cell.shapes
                    ]
                    trimmed.tap_rows = list(cell.tap_rows)
                    trimmed.transistor_rows = list(cell.transistor_rows)
                    trimmed.freeze()
                    with self.assertRaisesRegex(
                        source_taps.RebuildError, "the row of MH at .* m1 .* isn't all"
                    ):
                        source_taps.sources(trimmed, block.package, Tech(pdk))

    def test_rows_without_their_records_are_an_error(self) -> None:
        """MA's and MB's frames, MA 20 nm further from its tap than the rows
        stack them, without the transistor rows' records: no row is held to
        another's, but the check can't draw them again, a RebuildError that
        the sign-off report gives as the check's error."""
        for name in PDKS:
            with self.subTest(name):
                pdk = pdk_lib.load(name)
                block, cell = _framed(pdk, 20)
                bare = Cell(cell.name)
                bare.shapes = list(cell.shapes)
                bare.tap_rows = list(cell.tap_rows)
                bare.freeze()
                with self.assertRaisesRegex(
                    source_taps.RebuildError, "fingers of MA, MB stand in no"
                ):
                    source_taps.sources(bare, block.package, Tech(pdk))
                found = measuring.measure(bare.library(pdk.name), block.package, pdk)
                if signoff_lib.load(pdk).source_tap_distance.HasField("limits"):
                    self.assertEqual(
                        [e.hazard for e in found.errors], ["source_tap_distance"]
                    )
                    self.assertNotIn("source_tap_distance", found.checked)

    def test_diffusion_drawn_beyond_the_row_is_an_error(self) -> None:
        """MH 20 nm further from its tap row than the rows stack them, and
        diffusion on its drain's net drawn against its drain, 300 nm towards
        the tap, joined to the row along an edge alone: the row drawn again
        isn't the cell's, a RebuildError, never 300 nm more of the source's
        allowance."""
        for name in PDKS:
            with self.subTest(name):
                pdk = pdk_lib.load(name)
                block, cell, _ = _headed(pdk, 20)
                (finger,) = fingers_lib.fingers(cell, block.package)
                run = finger.diffusion
                if finger.source == "left":
                    drain = Rect(finger.channel.x1, run.y1, run.x1, run.y1 + 300)
                else:
                    drain = Rect(run.x0, run.y1, finger.channel.x0, run.y1 + 300)
                grown = Cell(cell.name)
                grown.shapes = [*cell.shapes, Shape("diff", drain, "z")]
                grown.tap_rows = list(cell.tap_rows)
                grown.transistor_rows = list(cell.transistor_rows)
                grown.freeze()
                with self.assertRaisesRegex(
                    source_taps.RebuildError, "the row of MH at .* diff isn't"
                ):
                    source_taps.sources(grown, block.package, Tech(pdk), [finger])

    def test_a_butted_tap_of_the_source_s_row_is_its_row_s(self) -> None:
        """MS's and MH's butted row, "MS / MH", MS's butted tap MH's
        source's nearest: the tap is drawn again as its row draws it, which
        butts it against the row's diffusion, so MH's source meets its
        limit, as far within the row as it stands, on both PDKs; the same
        tap drawn 20 nm off the row, past where its row draws it, isn't the
        cell's row, a RebuildError."""
        for name in PDKS:
            with self.subTest(name):
                pdk = pdk_lib.load(name)
                block, cell = _butted(pdk)
                (record,) = cell.transistor_rows
                self.assertTrue(record.butted)
                (source,) = source_taps.sources(cell, block.package, Tech(pdk))
                self.assertEqual(source.device, "MH")
                self.assertIn(source.side, ("left", "right"))
                assert source.tap is not None
                self.assertTrue(source.tap.touches(record.active))
                self.assertEqual(source.distance, source.least)
                self.assertEqual(source_taps.findings(ITEM_3, [source]), [])
                butt = source.tap
                away = -20 if butt.x1 <= record.active.x0 else 20
                off = Cell(cell.name)
                off.shapes = [
                    Shape(s.layer, s.rect.moved(away, 0), s.net)
                    if s.layer == "tap" and s.rect == butt
                    else s
                    for s in cell.shapes
                ]
                off.tap_rows = list(cell.tap_rows)
                off.transistor_rows = list(cell.transistor_rows)
                off.freeze()
                with self.assertRaises(source_taps.RebuildError):
                    source_taps.sources(off, block.package, Tech(pdk))

    def test_a_placed_block_s_taps_are_drawn_again_where_they_stand(self) -> None:
        """MH's heads facing X1, a placed block whose own tap row, or a
        butted tap of its own butted row, is MH's source's nearest: the tap
        is drawn again as the rows draw it in X1's cell, where X1's
        placement puts it, the butted tap's row stacked as the rows stack
        it; MH meets its limit where it stands at it, and falls short 20 nm
        further, on both PDKs, the tap row's limit that of a tap row that
        the rows stack beside MH's."""
        for name in PDKS:
            for butted in (False, True):
                with self.subTest(name, butted=butted):
                    pdk = pdk_lib.load(name)
                    tech = Tech(pdk)
                    block, cell = _placed(pdk, 0, butted)
                    (source,) = source_taps.sources(cell, block.package, tech)
                    self.assertEqual(source.side, "top")
                    self.assertEqual(source.distance, source.least)
                    block, further = _placed(pdk, 20, butted)
                    (source,) = source_taps.sources(further, block.package, tech)
                    self.assertEqual(source.distance, source.least + 20)
                    (finding,) = source_taps.findings(ITEM_3, [source])
                    self.assertEqual(finding.item, "MH")

    def test_a_row_drawn_again_otherwise_is_an_error(self) -> None:
        """MN's and MP's rows drawn as the rows draw them, then one of MN's
        contacts taken out, or MN's row's recorded plan flipped over: the
        row drawn again isn't the cell's, a RebuildError naming the row's
        devices, which the sign-off report gives as the check's error, not a
        limit."""
        for name in PDKS:
            with self.subTest(name):
                pdk = pdk_lib.load(name)
                tech = Tech(pdk)
                block, drawn = _drawn(pdk)
                (record,) = [
                    r for r in drawn.transistor_rows if r.groups[0].device == "MN"
                ]
                gone = next(
                    s
                    for s in drawn.shapes
                    if s.layer == "contact" and record.active.contains(s.rect)
                )
                cut = Cell(drawn.name)
                cut.shapes = [s for s in drawn.shapes if s is not gone]
                cut.tap_rows = list(drawn.tap_rows)
                cut.transistor_rows = list(drawn.transistor_rows)
                flipped = Cell(drawn.name)
                flipped.shapes = list(drawn.shapes)
                flipped.tap_rows = list(drawn.tap_rows)
                flipped.transistor_rows = [
                    dataclasses.replace(r, up=not r.up) if r is record else r
                    for r in drawn.transistor_rows
                ]
                for wrong in (cut, flipped):
                    wrong.freeze()
                    with self.assertRaisesRegex(
                        source_taps.RebuildError, "the row of MN at"
                    ):
                        source_taps.sources(wrong, block.package, tech)
                    found = measuring.measure(
                        wrong.library(pdk.name), block.package, pdk
                    )
                    if signoff_lib.load(pdk).source_tap_distance.HasField("limits"):
                        (error,) = [
                            e for e in found.errors if e.hazard == "source_tap_distance"
                        ]
                        self.assertIn("the row of MN at", error.reason)
                        self.assertNotIn("source_tap_distance", found.checked)

    def test_a_narrower_finger_s_source_keeps_its_place_in_its_row(self) -> None:
        """MA's source, 0.5 um narrower than MB's, stands 0.5 um further
        from the tap row that the rows stack beside their row, and so does
        its limit: neither falls short, on both PDKs."""
        for name in PDKS:
            with self.subTest(name):
                pdk = pdk_lib.load(name)
                block, cell = _mixed(pdk)
                measured = {
                    s.device: s
                    for s in source_taps.sources(cell, block.package, Tech(pdk))
                }
                self.assertEqual(sorted(measured), ["MA", "MB"])
                for source in measured.values():
                    self.assertEqual(source.distance, source.least, source)
                self.assertEqual(measured["MA"].least - measured["MB"].least, 500)
                self.assertEqual(
                    source_taps.findings(ITEM_3, list(measured.values())), []
                )

    def test_a_flattened_subcells_rows_are_drawn_again_in_its_frame(self) -> None:
        """The rows and taps of a subcell that the cell's drawing flattened,
        turned 180 or mirrored, are drawn again in its frame from its
        records, its fingers held by its rows, and each source measured
        where it stands as in the subcell's own cell, the nearest tap found
        among the whole cell's; with a gap between its rows and their taps,
        each falls short alike."""
        for name in PDKS:
            pdk = pdk_lib.load(name)
            tech = Tech(pdk)
            for gap in (0, 2000):
                for turn in _TURNS:
                    with self.subTest(name, gap=gap, turn=turn):
                        block, cell = _drawn(pdk, gap=gap)
                        own = source_taps.sources(cell, block.package, tech)
                        top = _flattened(block, cell, turn)
                        found = source_taps.sources(top, block.package, tech)

                        def key(s: source_taps.Source) -> tuple[str, int, int]:
                            return (s.device, s.region.x0, s.region.y0)

                        self.assertEqual(
                            sorted(
                                (
                                    key(
                                        dataclasses.replace(
                                            s, region=turn.rect(s.region)
                                        )
                                    ),
                                    s.distance,
                                    s.least,
                                )
                                for s in own
                            ),
                            sorted((key(s), s.distance, s.least) for s in found),
                        )
                        self.assertEqual(
                            [f.item for f in source_taps.findings(ITEM_3, found)],
                            [f.item for f in source_taps.findings(ITEM_3, own)],
                        )

    def test_a_subcells_source_measures_to_the_cells_tap_where_its_own_is_lost(
        self,
    ) -> None:
        """MN's row, its own tap row of vss below it and MS's row, drawn by
        a subcell `first`, which passes by itself; flattened, turned 180 or
        mirrored, 3 um above a tap row of vss of the cell's own, in a cell
        whose n-well covers the subcell's tap, which is no tap of MN's
        region there: each of MN's sources' nearest tap is the cell's,
        found among the whole cell's, further than the rows stack a tap row
        beside MN's row, a shortfall of the assembled cell alone."""
        for name in PDKS:
            pdk = pdk_lib.load(name)
            tech = Tech(pdk)
            core = pdk.device_class("core")
            netlist = Netlist()
            two = core.nmos(w=2000, l=core.min_length_nm, fingers=2)
            netlist.add("MN", two, d="z", g="g", s="s", b="vss")
            netlist.add("MS", two, d="y", g="h", s="vss", b="vss")
            block = netlist.build(
                "source_taps_apart",
                [*(inout(n) for n in ("s", "z", "g", "y", "h")), ground("vss")],
            )
            # The cell's own tap row, as the rows draw one beside MS's.
            scratch, native = diagrams.rows(
                block,
                "far.stk",
                pdk,
                diagrams.frame_of('far := rail("vss")', 'ms := row("MS", sd = "up")'),
            )
            (record,) = [
                r
                for r in layout_module._tap_rows(scratch.tech, native)
                if any(
                    owner == "far" and s.layer == "tap" and s.rect == r.tap
                    for s, owner in native.owners.items()
                )
            ]
            far = record.tap
            for turn in (180, None):
                with self.subTest(name, turn=turn):
                    drawing, rows = diagrams.rows(
                        block,
                        "own.stk",
                        pdk,
                        diagrams.frame_of(
                            'mn := row("MN", sd = "up")',
                            'own := rail("vss")',
                            'ms := row("MS", sd = "up")',
                        ),
                    )
                    _recorded(drawing, rows)
                    (own,) = (r.tap for r in drawing.cell.tap_rows)
                    active = rows.rows[0].active
                    drawing.cell.freeze()
                    alone = source_taps.sources(drawing.cell, block.package, tech)
                    self.assertTrue([s for s in alone if s.device == "MN"])
                    self.assertEqual(source_taps.findings(ITEM_3, alone), [])
                    rise = far.y1 + 3000 + active.y1
                    placed = (
                        Transform(0, rise, 180, False)
                        if turn
                        else Transform(0, rise, 0, True)
                    )
                    top = Cell(block.name)
                    # The tap row's shapes, and the implant over its tap,
                    # which the rows draw apart from it.
                    top.shapes = [
                        s for s, owner in native.owners.items() if owner == "far"
                    ] + [
                        s
                        for s in scratch.cell.shapes
                        if s.layer == "pplus" and s.rect.overlaps(far)
                    ]
                    top.tap_rows = [record]
                    top.add("nwell", placed.rect(own))
                    drawing.cell.subcell = True
                    top.place("first", drawing.cell).transform = placed
                    subcells.flatten(top, block.module)
                    top.freeze()
                    measured = source_taps.sources(top, block.package, tech)
                    held = [s for s in measured if s.device == "MN"]
                    self.assertTrue(held)
                    for source in held:
                        self.assertEqual(source.tap, far)
                        self.assertGreater(source.distance, source.least)
                    self.assertEqual(
                        [f.item for f in source_taps.findings(ITEM_3, measured)], ["MN"]
                    )

    def test_the_cells_own_rows_keep_their_single_cut_heads_by_a_subcell(
        self,
    ) -> None:
        """MH's row, below its tap row, its gate's head on g, which the
        block keeps single cuts, drawn again with one cut on its head after
        the cell flattens a subcell: the block's statement, scoped to its
        own cuts, keeps its own heads' nets still."""
        for name in PDKS:
            with self.subTest(name):
                pdk = pdk_lib.load(name)
                tech = Tech(pdk)
                core = pdk.device_class("core")
                netlist = Netlist()
                netlist.add(
                    "MH",
                    core.nmos(w=1000, l=core.min_length_nm),
                    d="z",
                    g="g",
                    s="s",
                    b="vss",
                )
                block = netlist.build(
                    "single_headed",
                    [inout("s"), inout("z"), inout("g"), ground("vss")],
                )

                def laid() -> Layout:
                    layout, native = diagrams.rows(
                        block,
                        "single_headed.stk",
                        pdk,
                        diagrams.frame_of(
                            'tap := rail("vss")',
                            'mh := row("MH", sd = "down")',
                            statements=['single_cuts(["g"])'],
                        ),
                    )
                    _recorded(layout, native)
                    layout.cell.single_cuts = [SingleCutsStatement(("g",), "one cut")]
                    return layout

                alone = laid().cell
                alone.freeze()
                own = source_taps.sources(alone, block.package, tech)
                beside = laid().cell
                sub = Cell(beside.name)
                sub.add("m1", Rect(0, 0, 1000, 1000), "s")
                sub.subcell = True
                sub.freeze()
                beside.place("first", sub).move(-50000, 0)
                subcells.flatten(beside, block.module)
                beside.freeze()
                self.assertEqual(
                    beside.single_cuts, [SingleCutsStatement(("g",), "one cut")]
                )
                found = source_taps.sources(beside, block.package, tech)
                self.assertEqual(
                    [(s.device, s.region, s.least) for s in found],
                    [(s.device, s.region, s.least) for s in own],
                )

    def test_a_scopes_rows_are_held_to_its_own_drawing(self) -> None:
        """The cell's own diffusion of z touching MN's row, which a
        flattened subcell drew: the row is held to the subcell's own
        drawing alone (`Shape.scope`), as a placed block's is to its own
        cell's, and drawn again."""
        for name in PDKS:
            with self.subTest(name):
                pdk = pdk_lib.load(name)
                tech = Tech(pdk)
                block, cell = _drawn(pdk)
                cell.subcell = True
                turn = _TURNS[0]
                top = Cell(cell.name)
                top.place("first", cell).transform = turn
                row = next(
                    r
                    for r in cell.transistor_rows
                    if any(g.device == "MN" for g in r.groups)
                )
                active = turn.rect(row.active)
                top.add(
                    "diff", Rect(active.x1, active.y0, active.x1 + 600, active.y1), "z"
                )
                subcells.flatten(top, block.module)
                top.freeze()
                measured = source_taps.sources(top, block.package, tech)
                self.assertTrue([s for s in measured if s.device == "MN"])

    def test_the_cells_own_rows_are_held_to_its_own_drawing(self) -> None:
        """A flattened subcell's diffusion against an end of MN's row, which
        the cell's own drawing drew, on the net of the region there, its
        source's at one end and its drain's at the other: the row is held
        to the cell's own drawing alone (`Shape.scope` ""), the subcell's
        diffusion no part of it nor of its fingers' runs, and drawn again,
        each source measured as without the subcell."""
        for name in PDKS:
            pdk = pdk_lib.load(name)
            tech = Tech(pdk)
            block, cell = _drawn(pdk)
            own = source_taps.sources(cell, block.package, tech)
            mn = sorted(
                (
                    f
                    for f in fingers_lib.fingers(cell, block.package)
                    if f.device == "MN"
                ),
                key=lambda f: f.channel.x0,
            )
            self.assertEqual({f.direction for f in mn}, {"y"})
            run = mn[0].diffusion
            first, last = mn[0], mn[-1]
            ends = (
                ("left", Rect(run.x0 - 600, run.y0, run.x0, run.y1), first, "left"),
                ("right", Rect(run.x1, run.y0, run.x1 + 600, run.y1), last, "right"),
            )
            # A source's region reaches an end of the run, which the
            # subcell's diffusion there would lengthen.
            self.assertTrue(any(f.source == edge for _, _, f, edge in ends))
            for side, against, finger, edge in ends:
                net = "s" if finger.source == edge else "z"
                with self.subTest(name, side=side, net=net):
                    sub = Cell(f"{cell.name}/first")
                    sub.add("diff", Rect(0, 0, against.width, against.height), net)
                    sub.subcell = True
                    sub.freeze()
                    top = Cell(cell.name)
                    top.shapes = list(cell.shapes)
                    top.tap_rows = list(cell.tap_rows)
                    top.transistor_rows = list(cell.transistor_rows)
                    top.place("first", sub).transform = Transform(
                        against.x0, against.y0
                    )
                    subcells.flatten(top, block.module)
                    top.freeze()
                    found = source_taps.sources(top, block.package, tech)

                    def key(
                        s: source_taps.Source,
                    ) -> tuple[str, int, int, float, float]:
                        return (s.device, s.region.x0, s.region.y0, s.distance, s.least)

                    self.assertEqual(sorted(map(key, found)), sorted(map(key, own)))
                    self.assertEqual(
                        [
                            f.diffusion
                            for f in fingers_lib.fingers(top, block.package)
                            if f.device == "MN"
                        ],
                        [f.diffusion for f in mn],
                    )

    def test_sources_beside_their_tap_rows_are_within_the_least(self) -> None:
        """MN's and MP's fingers, each between tap rows that the rows stack
        at the least gap, turned up and down: held, none further from its
        nearest tap than the least, which is that gap; MS not held."""
        for name in PDKS:
            for up in (True, False):
                with self.subTest(name, up=up):
                    pdk = pdk_lib.load(name)
                    block, cell = _drawn(pdk, up)
                    measured = source_taps.sources(cell, block.package, Tech(pdk))
                    self.assertEqual(sorted({s.device for s in measured}), ["MN", "MP"])
                    for source in measured:
                        self.assertIsNotNone(source.tap, source)
                        self.assertEqual(source.distance, source.least, source)
                        self.assertIn(source.side, ("top", "bottom"))
                    self.assertEqual(source_taps.findings(ITEM_3, measured), [])
                    self.assertEqual(source_taps.held(measured), 2)

    def test_a_gap_between_a_row_and_its_taps_falls_short(self) -> None:
        """With 2 um asked for between each of MN's and MP's rows and their
        taps: each a finding, by its worst finger, its distance beyond the
        least by the gap at least, citing 14.3.4 item 3."""
        for name in PDKS:
            with self.subTest(name):
                pdk = pdk_lib.load(name)
                block, cell = _drawn(pdk, gap=2000)
                measured = source_taps.sources(cell, block.package, Tech(pdk))
                found = source_taps.findings(ITEM_3, measured)
                self.assertEqual([f.item for f in found], ["MN", "MP"])
                for finding in found:
                    self.assertEqual(finding.hazard, "source_tap_distance")
                    self.assertTrue(finding.guideline)
                    self.assertEqual(finding.unit, "um")
                    self.assertGreaterEqual(finding.value, 2.0)
                    self.assertGreater(finding.value, finding.limit)
                    self.assertGreater(finding.ratio, 1)
                    self.assertIn("off its body's", finding.context)
                    self.assertIn("14.3.4 item 3", finding.context)

    def test_a_subcell_placed_twice_holds_each_placements_rows(self) -> None:
        """One subcell placed twice, turned apart, whose scopes share its
        records' objects: each placement's sources measure to its own row
        as placed, as where each scope's records are its own."""
        for name in PDKS:
            pdk = pdk_lib.load(name)
            placements = [
                Transform(1000, 0, 0, False),
                Transform(-1000, 4000, 180, False),
            ]
            with self.subTest(name):
                block, shared, apart = _placed_twice(pdk, placements)
                tech = Tech(pdk)
                found = source_taps.sources(shared, block.package, tech)
                self.assertTrue(found)
                self.assertEqual(found, source_taps.sources(apart, block.package, tech))

    def test_a_source_s_side_by_its_gate_s_axis(self) -> None:
        """A source's side is read along its gate's axis: left or right of
        one along y, below or above one along x; a side of the other axis is
        the high side's, as the Python read it."""
        run_y, run_x = Rect(0, 0, 1000, 100), Rect(0, 0, 100, 1000)
        cases = [
            ("y", "left", Rect(400, 0, 450, 100), run_y, Rect(0, 0, 400, 100)),
            ("y", "right", Rect(400, 0, 450, 100), run_y, Rect(450, 0, 1000, 100)),
            ("y", "bottom", Rect(400, 0, 450, 100), run_y, Rect(450, 0, 1000, 100)),
            ("x", "bottom", Rect(0, 400, 100, 450), run_x, Rect(0, 0, 100, 400)),
            ("x", "top", Rect(0, 400, 100, 450), run_x, Rect(0, 450, 100, 1000)),
            ("x", "left", Rect(0, 400, 100, 450), run_x, Rect(0, 450, 100, 1000)),
        ]
        for direction, side, channel, run, region in cases:
            with self.subTest(direction=direction, side=side):
                finger = cast(
                    fingers_lib.Finger,
                    types.SimpleNamespace(
                        channel=channel, diffusion=run, direction=direction, source=side
                    ),
                )
                self.assertEqual(source_taps._source_region(finger, [finger]), region)

    def test_fingers_found_once_are_read(self) -> None:
        block, cell = _drawn(GF180, gap=2000)
        found = fingers_lib.fingers(cell, block.package)
        self.assertEqual(
            source_taps.sources(cell, block.package, Tech(GF180), found),
            source_taps.sources(cell, block.package, Tech(GF180)),
        )

    def test_a_source_nearest_a_ring_s_column_is_held_to_it(self) -> None:
        """MN in a ring whose tap rows stand 2 um off: its sources' nearest
        taps are the ring's columns, beside its row, each drawn again
        between the ring's tap rows, on both PDKs (!1271's review)."""
        for name in PDKS:
            with self.subTest(name):
                pdk = pdk_lib.load(name)
                block, cell = _ringed(pdk)
                measured = source_taps.sources(cell, block.package, Tech(pdk))
                sides = {s.side for s in measured if s.device == "MN"}
                self.assertTrue(sides)
                self.assertTrue(sides <= {"left", "right"}, sides)

    def test_a_deep_chain_s_sources_are_held_as_python_holds_them_unbounded(
        self,
    ) -> None:
        """A layout that places a chain of 1,100 cells, each the next: the
        Rust path walks the parts, as a hierarchy of any depth is walked
        (decisions/layout_library.md), and finds what the Python finds with
        its recursion limit raised, where the Python raised a RecursionError
        at its own (!1271's review)."""
        block, drawn = _drawn(GF180, gap=2000)
        library = drawn.library(GF180.name)
        package = circuit_pb2.Package()
        package.CopyFrom(block.package)
        parent, parent_module = library.cells[0], block.module.name
        for level in range(1100):
            child = library.cells.add(name=f"level{level}")
            child.geometry.SetInParent()
            parent.geometry.placements.add(name="x", cell=child.name)
            package.modules.add(name=child.name).netlist.SetInParent()
            placing = next(m for m in package.modules if m.name == parent_module)
            placing.netlist.instances.add(name="x", module=child.name)
            parent, parent_module = child, child.name
        shape = parent.geometry.shapes.add(layer="m2", net="z")
        shape.rect.CopyFrom(cell_pb2.Rect(x0=3, y0=3, x1=4, y1=4))
        cell = from_library(library)
        cells = _report.Cells(
            library.SerializeToString(),
            package.SerializeToString(),
            GF180.descriptor.SerializeToString(),
            TechError,
        )
        found, held = cells.source_taps(ITEM_3.SerializeToString())
        with self.assertRaises(RecursionError):
            _python_sources(cell, package, Tech(GF180))
        limit = sys.getrecursionlimit()
        sys.setrecursionlimit(5000)
        try:
            measured = _python_sources(cell, package, Tech(GF180))
        finally:
            sys.setrecursionlimit(limit)
        self.assertTrue(measured)
        self.assertEqual(
            [report_pb2.SignoffFinding.FromString(f) for f in found],
            source_taps.findings(ITEM_3, measured),
        )
        self.assertEqual(held, source_taps.held(measured))

    def test_it_runs_by_the_pdk_s_answer(self) -> None:
        """gf180mcuD answers it by 14.3.4 item 3, which the sign-off checks'
        action runs; sky130A unchecked, which it lists without a finding."""
        for name in PDKS:
            with self.subTest(name):
                pdk = pdk_lib.load(name)
                block, cell = _drawn(pdk, gap=2000)
                found = measuring.measure(cell.library(pdk.name), block.package, pdk)
                items = [
                    f.item for f in found.findings if f.hazard == "source_tap_distance"
                ]
                if signoff_lib.load(pdk).source_tap_distance.HasField("limits"):
                    self.assertIn("source_tap_distance", found.checked)
                    self.assertEqual(items, ["MN", "MP"])
                else:
                    self.assertEqual(items, [])
                    self.assertIn(
                        "source_tap_distance", [u.hazard for u in found.unchecked]
                    )
        unchecked = signoff_pb2.SourceTapDistance()
        unchecked.unchecked.reason = "a test's"
        block, cell = _drawn(GF180, gap=2000)
        measured = source_taps.sources(cell, block.package, Tech(GF180))
        self.assertEqual(source_taps.findings(unchecked, measured), [])


if __name__ == "__main__":
    unittest.main()
