# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The source's distance to its taps' fixtures (fixture_files.py): rows that
the rows draw on both PDKs, their rows recorded as `finish` records them,
and cells made of them, as source_taps_test drew them before the check's
Python was deleted. Their reports are written by the tests' rule, gf180mcuD's
14.3.4 item 3 (`ITEM_3`), on both PDKs, as the test held both to it; but
`drawn_gap`'s, by each PDK's own answer.

- `drawn_up`, `drawn_down`, `drawn_gap`: MP's row between tap rows of vdd,
  and MN's and MS's between tap rows of vss, turned up or down, or with
  2 um asked for between MP's and MN's rows and their taps (`_drawn`);
  `drawn_cut`, `drawn_up` with one of MN's contacts taken out;
  `drawn_flipped`, with MN's row's recorded plan flipped over;
- `flat180`, `flatmirror`, `flat180_gap`, `flatmirror_gap`: `drawn_up` or
  `drawn_gap` as a subcell, `first`, that its placer's drawing flattened,
  turned 180 or mirrored; `scoped_diff`, `flat180` with diffusion of z of
  the cell's own touching MN's row; `own_left`, `own_right`, `drawn_up`
  with a flattened subcell's diffusion against MN's row's left or right
  end, on the net of the region there;
- `gates_mirrored`: MA and MB of two fingers in a mirrored row; its
  `_unrecorded`, without the rows' records;
- `wired`, `wired_wide`: MG's row 2 um from its tap row, an m1 wire from
  its head's contact to the tap's, as narrow as the head or as wide as the
  tap is long (`_wired`);
- `headed`, `headed_20`, `headed_reach`, `headed_poly`, `headed_poly_5`,
  `headed_wide`, `headed_rows4`, `headed_rows4_20`: MH below its tap row,
  its head facing it, at the least, 20 nm further, with a wire leaving the
  head, at poly's least space, 2 um wide, or of four rows of contacts
  (`_headed`); `rail_taller`, `headed_20`'s tap row's rail recorded 2 um
  taller; `trimmed_head`, `trimmed_strap`, its head's pad or a strap on m1
  drawn 10 nm short; `grown`, diffusion of its drain's net drawn against
  its drain, 300 nm towards the tap;
- `framed`, `framed_20`: MA and MB in frames of their own, MA at the least
  or 20 nm further from its tap (`_framed`); `framed_bare`, `framed_20`
  without its transistor rows' records;
- `butted`: MS's and MH's butted row (`_butted`); `butted_off`, its butted
  tap drawn 20 nm off the row;
- `placed`, `placed_20`, `placed_butted`, `placed_butted_20`: MH facing a
  placed block's tap row, or butted tap, at the least or 20 nm further
  (`_placed`);
- `mixed`: MA and MB, of 0.5 and 1 um, side by side (`_mixed`);
- `own_alone`: MN's row over its own tap row and MS's row; `lost180`,
  `lostmirror`, the same flattened, turned 180 or mirrored, 3 um above a
  tap row of the cell's own, in a cell whose n-well covers the subcell's
  tap;
- `single_alone`, `single_beside`: MH below its tap row, its head on g,
  which the block keeps single cuts, alone or after the cell flattens a
  subcell;
- `twice_shared`: one subcell placed twice, turned apart, flattened, its
  scopes sharing its records (`_placed_twice`), which the cells' message
  copies into each scope;
- `ringed`: MN in a ring whose tap rows stand 2 um off (`_ringed`);
- `deep` (gf180mcuD): `drawn_gap` placing a chain of 1,100 cells, each the
  next, an m2 shape at its bottom.
"""

from __future__ import annotations

import dataclasses
from collections.abc import Callable, Sequence

from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2, subcells
from ledare.layout import fingers as fingers_lib
from ledare.layout.cell import (
    Cell,
    RelaxationStatement,
    Shape,
    SingleCutsStatement,
    TapRowRecord,
    TransistorRowRecord,
)
from ledare.layout.devices import mos
from ledare.layout.geometry import Rect, Transform
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import signoff as signoff_lib
from ledare.pdk import signoff_pb2
from ledare.pdk import testing as pdk_testing
from ledare.schematic.schematic import Block, Netlist, ground, inout, supply
from ledare.signoff import fixture_files, placed_rows
from ledare.signoff.fixture_files import Fixture
from ledare.signoff.placed_rows import PlacedRows
from ledare.toolbox.signoff.program import measuring

# The tests' rule: gf180mcuD's answer, by 14.3.4 item 3.
ITEM_3 = signoff_lib.answers(pdk_testing.load("gf180mcuD")).source_tap_distance


def _rules(pdk: pdk_lib.Pdk) -> signoff_pb2.HazardAnswers:
    """`pdk`'s catalogue of answers, its source taps' the tests' `ITEM_3`."""
    answers = signoff_pb2.HazardAnswers()
    answers.CopyFrom(signoff_lib.answers(pdk))
    answers.source_tap_distance.CopyFrom(ITEM_3)
    return answers


def _least(cell: Cell, package: circuit_pb2.Package, pdk: pdk_lib.Pdk) -> int:
    """The least, in nm, that the check holds the one source of `cell` that
    falls short to: its finding's limit in the program's report by the
    tests' rule."""
    found = measuring.measure(cell.library(pdk.name), package, pdk, _rules(pdk))
    short = [f for f in found.findings if f.hazard == "source_tap_distance"]
    if len(short) != 1:
        raise ValueError(
            f"{pdk.name}: the trial's findings {[f.item for f in short]}, errors "
            f"{[e.reason for e in found.errors]}, checked {list(found.checked)}"
        )
    return round(short[0].limit * 1000)


def _recorded(placed: PlacedRows) -> None:
    """`placed`'s cell with its rows recorded as `finish` records them, its
    tap rows and its transistor rows' plans, which the check draws again."""
    placed.cell.tap_rows = placed.tap_rows
    placed.cell.transistor_rows = placed.transistor_rows


def _ringed(pdk: pdk_lib.Pdk, gap: int = 2000) -> tuple[Block, Cell]:
    """MN, an NMOS from s to d, its body vss, in a ring of vss whose tap rows
    stand `gap` above and below it, so that the ring's columns stand
    nearest its sources, and MP in a ring of vdd above it, recorded as
    `finish` records them (commit f70c56c76)."""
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
    placed = placed_rows.rows(
        block,
        "ringed.stk",
        pdk,
        placed_rows.frame_of(
            'pring := rail(net("vdd"))',
            'p := row("MP", sd = "up")',
            'well := rail(net("vdd"), ring = pring)',
            'nring := rail(net("vss"))',
            'n := row("MN", sd = "up")',
            'bottom := rail(net("vss"), ring = nring)',
            statements=[
                f"exact_gap(nring, n, {gap})",
                f"exact_gap(n, bottom, {gap})",
                f"exact_gap(pring, p, {gap})",
                f"exact_gap(p, well, {gap})",
                "exact_gap(well, nring, 0)",
            ],
        ),
    )
    placed.cell.guard_rings = placed.guard_rings
    _recorded(placed)
    placed.cell.freeze()
    return block, placed.cell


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
    placed = placed_rows.rows(
        block,
        "source_taps.stk",
        pdk,
        placed_rows.frame_of(
            'power := rail(net("vdd"))',
            f'mp := row("MP", sd = "{sd}")',
            'well := rail(net("vdd"))',
            'top := rail(net("vss"))',
            f'mn := row("MN", sd = "{other}")',
            'middle := rail(net("vss"))',
            f'ms := row("MS", sd = "{sd}")',
            'bottom := rail(net("vss"))',
            statements=[f"exact_gap({a}, {b}, {g})" for a, b, g in apart]
            if gap
            else [],
        ),
    )
    _recorded(placed)
    placed.cell.freeze()
    return block, placed.cell


# The orientations under which a subcell is flattened into its placer's
# cell: turned 180, and mirrored, each moved.
_TURNS = {
    "flat180": Transform(40000, 30000, 180, False),
    "flatmirror": Transform(40000, 30000, 0, True),
}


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
    placed = placed_rows.rows(
        block,
        "wired_gate.stk",
        pdk,
        placed_rows.frame_of(
            'mg := row("MG", sd = "up")',
            'tap := rail(net("vss"))',
            statements=["exact_gap(mg, tap, 2000)"],
        ),
    )
    _recorded(placed)
    shapes = placed.cell.shapes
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
    placed.cell.freeze()
    return block, placed.cell


def _headed(
    pdk: pdk_lib.Pdk,
    gap: int,
    reach: int = 0,
    least_poly: bool = False,
    contact_rows: int = 1,
    width: int = 1000,
) -> tuple[Block, Cell, Rect]:
    """MH, an NMOS of one finger `width` wide from s to z, gated by g, its
    body vss, matched to nothing, its row below the tap row of vss, of
    `contact_rows` rows of contacts, its gates' head facing it, `gap`
    further from it than the rows stack them, the envelopes' least gap and
    `gap` asked for between them; poly to diffusion at the PDK's least
    where `least_poly` (`allow_min_space(layers="poly")`), which the cell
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

    def laid(gaps: Sequence[str]) -> PlacedRows:
        stated = [*gaps]
        if least_poly:
            stated.append(f'allow_min_space(layers = ["poly"], why = "{why}")')
        return placed_rows.rows(
            block,
            "headed.stk",
            pdk,
            placed_rows.frame_of(
                f'tap := rail(net("vss"), contact_rows = {contact_rows})',
                'mh := row("MH", sd = "down")',
                statements=stated,
            ),
        )

    placed = {r.name: r for r in laid([]).rows}
    least = placed["tap"].envelope.y0 - placed["mh"].envelope.y1
    drawn = laid([f"exact_gap(tap, mh, {least + gap})"])
    _recorded(drawn)
    if least_poly:
        drawn.cell.least_rows = [RelaxationStatement((), ("poly",), why)]
    shapes = drawn.cell.shapes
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
    drawn.cell.freeze()
    return block, drawn.cell, head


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

    def frames(gap: int | None) -> PlacedRows:
        # Two frames, their top rows, the taps, aligned at their tops.
        stated = f"    statements = [exact_gap(ta, ra, {gap})],\n" if gap else ""
        text = (
            "layout(\n    frames = [\n"
            "        frame(\n"
            "            columns = [left_end(ta, ra), right_end(ta, ra)],\n"
            '            rows = [ta := rail(net("vss")), ra := row("MA", sd = "up")],\n'
            "        ),\n"
            "        frame(\n"
            "            columns = [left_end(tb, rb), right_end(tb, rb)],\n"
            '            rows = [tb := rail(net("vss")), rb := row("MB", sd = "down")],\n'
            "        ),\n"
            "    ],\n"
            '    align = "top",\n'
            f"{stated})\n"
        )
        return placed_rows.rows(block, "framed.stk", pdk, text)

    placed = {r.name: r for r in frames(None).rows}
    least = placed["ta"].envelope.y0 - placed["ra"].envelope.y1
    drawn = frames(least + gap)
    _recorded(drawn)
    drawn.cell.freeze()
    return block, drawn.cell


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
    placed = placed_rows.rows(
        block,
        "butted_row.stk",
        pdk,
        placed_rows.frame_of(
            'r := row("MS / MH", sd = "up", butted = True)',
            'far := rail(net("vss"))',
            statements=["exact_gap(r, far, 3000)"],
        ),
    )
    _recorded(placed)
    placed.cell.freeze()
    return block, placed.cell


def _region_alone(finger: fingers_lib.Finger) -> Rect:
    """`finger`'s source's region of diffusion where no other gate stands in
    its run, as the check finds it: across its channel's width, from its
    gate to the run's end on its source's side, the low side left of a gate
    along y or below one along x, any other the high side (the source taps'
    Python's `_source_region` and `_low_side`)."""
    c, d = finger.channel, finger.diffusion
    if finger.direction == "y":
        low = finger.source == "left"
        return Rect(d.x0, c.y0, c.x0, c.y1) if low else Rect(c.x1, c.y0, d.x1, c.y1)
    low = finger.source == "bottom"
    return Rect(c.x0, d.y0, c.x1, c.y0) if low else Rect(c.x0, c.y1, c.x1, d.y1)


def _placed(pdk: pdk_lib.Pdk, gap: int, butted: bool = False) -> tuple[Block, Cell]:
    """MH, an NMOS of one finger 1 um wide from sh to dh, its body vss, its
    gates' head facing up, a tap row of vss 3 um below it, and X1, a placed
    block, its rows recorded as `finish` records them, above MH's row: an
    NMOS above a tap row of vss of its own, its tap row `gap` further from
    MH's diffusion than the rows would stack a tap row of vss beside it;
    or, `butted`, MC, an NMOS of two fingers whose sources are on its body,
    in a butted row below a tap row of its own 3 um above it, placed so that
    a butted tap of its row stands over MH's source, `gap` further from it
    than the check holds it to. The least is read of the program's report
    of a trial that falls short (`_least`), where the test read it of the
    Python's sources."""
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
        text = placed_rows.frame_of(
            'cfar := rail(net("vss"))',
            'mc := row("MC", sd = "up", butted = True)',
            statements=["exact_gap(cfar, mc, 3000)"],
        )
    else:
        text = placed_rows.frame_of(
            'mc := row("MC", sd = "up")', 'ctap := rail(net("vss"))'
        )
    above = placed_rows.rows(child, "child.stk", pdk, text)
    _recorded(above)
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

    def laid(dy: int, dx: int) -> Cell:
        placed = placed_rows.rows(
            block,
            "placing.stk",
            pdk,
            placed_rows.frame_of(
                'mh := row("MH", sd = "down")',
                'far := rail(net("vss"))',
                statements=["exact_gap(mh, far, 3000)"],
            ),
        )
        _recorded(placed)
        placed.cell.place("X1", above.cell).move(dx, dy)
        return placed.cell

    first = laid(0, 0)
    (finger,) = [
        f
        for f in fingers_lib.fingers(first, block.package, pdk.descriptor.layout)
        if not f.path
    ]
    region = _region_alone(finger)
    top = finger.diffusion.y1
    dx = region.cx - near.cx if butted else 0
    if butted:
        # The least that the check holds MH's source to, X1's row placed
        # 2.5 um above it, where the butted tap is still its nearest, nearer
        # than its own tap row 3 um below, and it falls short, so that the
        # report gives the least (the test read it at 1 um, where it
        # doesn't fall short, of the Python's sources).
        trial = laid(top + 2500 - near.y0, dx)
        trial.freeze()
        least = _least(trial, block.package, pdk)
    else:
        # How far the rows stack a tap row of vss beside MH's heads, of MH
        # 20 nm further from its tap row, which falls short.
        headed, alone, _ = _headed(pdk, 20)
        least = _least(alone, headed.package, pdk)
    cell = laid(top + least + gap - near.y0, dx)
    cell.freeze()
    return block, cell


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
    placed = placed_rows.rows(
        block,
        "mixed.stk",
        pdk,
        placed_rows.frame_of('top := rail(net("vss"))', 'r := row("MA MB", sd = "up")'),
    )
    _recorded(placed)
    placed.cell.freeze()
    return block, placed.cell


def _gates(pdk: pdk_lib.Pdk, names: str, fingers: int) -> tuple[Block, Cell]:
    """NMOS of `fingers` fingers 1 um wide each, from their own sources to
    their own drains, each gated by a net of its own, their body vss, in
    the row `names` above the tap row of vss, their gates' heads facing it,
    as near as the rows stack them, recorded as `finish` records them."""
    core = pdk.device_class("core")
    netlist = Netlist()
    devices = sorted({n for n in names.split() if n not in ("|", "~", "/", ".")})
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
    placed = placed_rows.rows(
        block,
        "gates.stk",
        pdk,
        placed_rows.frame_of(
            f'r := row("{names}", sd = "up")', 'tap := rail(net("vss"))'
        ),
    )
    _recorded(placed)
    placed.cell.freeze()
    return block, placed.cell


def _apart_block(pdk: pdk_lib.Pdk) -> Block:
    """MN, an NMOS of two fingers from s to z, and MS, one from y to vss,
    its source on its body."""
    core = pdk.device_class("core")
    netlist = Netlist()
    two = core.nmos(w=2000, l=core.min_length_nm, fingers=2)
    netlist.add("MN", two, d="z", g="g", s="s", b="vss")
    netlist.add("MS", two, d="y", g="h", s="vss", b="vss")
    return netlist.build(
        "source_taps_apart",
        [*(inout(n) for n in ("s", "z", "g", "y", "h")), ground("vss")],
    )


def _far(pdk: pdk_lib.Pdk, block: Block) -> PlacedRows:
    """The cell's own tap row, as the rows draw one beside MS's."""
    return placed_rows.rows(
        block,
        "far.stk",
        pdk,
        placed_rows.frame_of('far := rail(net("vss"))', 'ms := row("MS", sd = "up")'),
    )


def _far_record(scratch: PlacedRows) -> TapRowRecord:
    (record,) = [
        r
        for r in scratch.tap_rows
        if any(
            owner == "far" and s.layer == "tap" and s.rect == r.tap
            for s, owner in scratch.owners.items()
        )
    ]
    return record


def _own(pdk: pdk_lib.Pdk, block: Block) -> PlacedRows:
    """MN's row over its own tap row of vss and MS's row, recorded."""
    drawing = placed_rows.rows(
        block,
        "own.stk",
        pdk,
        placed_rows.frame_of(
            'mn := row("MN", sd = "up")',
            'own := rail(net("vss"))',
            'ms := row("MS", sd = "up")',
        ),
    )
    _recorded(drawing)
    return drawing


def _placed_twice(
    pdk: pdk_lib.Pdk, placements: Sequence[Transform]
) -> tuple[Block, Cell]:
    """One subcell of MN's and MS's rows between a tap row of its own placed
    by each of `placements` above a far tap row of the cell's, flattened, as
    a placer's finish does, which shares the subcell's records between its
    scopes."""
    core = pdk.device_class("core")
    nets = [*(inout(n) for n in ("s", "z", "g", "y", "h")), ground("vss")]
    block = _apart_block(pdk)
    many = core.nmos(
        w=2000 * len(placements),
        l=core.min_length_nm,
        fingers=2 * len(placements),
    )
    whole = Netlist()
    whole.add("MN", many, d="z", g="g", s="s", b="vss")
    whole.add("MS", many, d="y", g="h", s="vss", b="vss")
    top_block = whole.build("source_taps_whole", nets)
    scratch = _far(pdk, block)
    record = _far_record(scratch)
    far = record.tap
    drawing = _own(pdk, block)
    (own,) = (r.tap for r in drawing.cell.tap_rows)
    rise = far.y1 + 3000 + drawing.rows[0].active.y1
    drawing.cell.freeze()
    drawing.cell.subcell = True
    top = Cell(top_block.name)
    top.shapes = [s for s, owner in scratch.owners.items() if owner == "far"] + [
        s for s in scratch.cell.shapes if s.layer == "pplus" and s.rect.overlaps(far)
    ]
    top.tap_rows = [record]
    for k, p in enumerate(placements):
        placed = Transform(p.x, rise + p.y, p.rotation, p.mirror)
        top.add("nwell", placed.rect(own))
        top.place(f"p{k}", drawing.cell).transform = placed
    subcells.flatten(top, top_block.module)
    top.freeze()
    return top_block, top


def _lost(pdk: pdk_lib.Pdk, turn: str) -> tuple[Block, Cell]:
    """`_own`'s rows as a subcell, `first`, flattened, turned 180 or
    mirrored, 3 um above a tap row of vss of the cell's own, in a cell whose
    n-well covers the subcell's tap."""
    block = _apart_block(pdk)
    scratch = _far(pdk, block)
    record = _far_record(scratch)
    far = record.tap
    drawing = _own(pdk, block)
    (own,) = (r.tap for r in drawing.cell.tap_rows)
    active = drawing.rows[0].active
    drawing.cell.freeze()
    rise = far.y1 + 3000 + active.y1
    placed = (
        Transform(0, rise, 180, False)
        if turn == "lost180"
        else Transform(0, rise, 0, True)
    )
    top = Cell(block.name)
    # The tap row's shapes, and the implant over its tap, which the rows
    # draw apart from it.
    top.shapes = [s for s, owner in scratch.owners.items() if owner == "far"] + [
        s for s in scratch.cell.shapes if s.layer == "pplus" and s.rect.overlaps(far)
    ]
    top.tap_rows = [record]
    top.add("nwell", placed.rect(own))
    drawing.cell.subcell = True
    top.place("first", drawing.cell).transform = placed
    subcells.flatten(top, block.module)
    top.freeze()
    return block, top


def _single(beside: bool) -> fixture_files.Case:
    """MH's row below its tap row, its gate's head on g, which the block
    keeps single cuts, alone or after the cell flattens a subcell of m1 on s
    placed 50 um to its left."""

    def case(name: str) -> Fixture:
        pdk = pdk_testing.load(name)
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
            "single_headed", [inout("s"), inout("z"), inout("g"), ground("vss")]
        )
        placed = placed_rows.rows(
            block,
            "single_headed.stk",
            pdk,
            placed_rows.frame_of(
                'tap := rail(net("vss"))',
                'mh := row("MH", sd = "down")',
                statements=['single_cuts([net("g")])'],
            ),
        )
        _recorded(placed)
        placed.cell.single_cuts = [SingleCutsStatement(("g",), "one cut")]
        cell = placed.cell
        if beside:
            sub = Cell(cell.name)
            sub.add("m1", Rect(0, 0, 1000, 1000), "s")
            sub.subcell = True
            sub.freeze()
            cell.place("first", sub).move(-50000, 0)
            subcells.flatten(cell, block.module)
        cell.freeze()
        return _of(cell, block, pdk)

    return case


def _of(cell: Cell, block: Block, pdk: pdk_lib.Pdk) -> Fixture:
    """`cell` of `block` on `pdk`, its report by the tests' rule."""
    return Fixture(cell.library(pdk.name), block.package, pdk, _rules(pdk))


def _copy(
    cell: Cell,
    shapes: Sequence[Shape] | None = None,
    tap_rows: Sequence[TapRowRecord] = (),
    transistor_rows: Sequence[TransistorRowRecord] = (),
) -> Cell:
    """A cell of `cell`'s name, of `shapes`, by default its own, with the tap
    rows and the transistor rows given, none by default."""
    made = Cell(cell.name)
    made.shapes = list(cell.shapes if shapes is None else shapes)
    made.tap_rows = list(tap_rows)
    made.transistor_rows = list(transistor_rows)
    made.freeze()
    return made


Made = Callable[[pdk_lib.Pdk], tuple[Block, Cell]]


def _case(made: Made) -> fixture_files.Case:
    def case(name: str) -> Fixture:
        pdk = pdk_testing.load(name)
        block, cell = made(pdk)
        return _of(cell, block, pdk)

    return case


def _headed_case(
    gap: int,
    reach: int = 0,
    least_poly: bool = False,
    contact_rows: int = 1,
    width: int = 1000,
) -> fixture_files.Case:
    def case(name: str) -> Fixture:
        pdk = pdk_testing.load(name)
        block, cell, _ = _headed(pdk, gap, reach, least_poly, contact_rows, width)
        return _of(cell, block, pdk)

    return case


def _gates_unrecorded(name: str) -> Fixture:
    pdk = pdk_testing.load(name)
    block, cell = _gates(pdk, "MA MB | MB MA", 2)
    return _of(_copy(cell, tap_rows=cell.tap_rows), block, pdk)


def _rail_taller(name: str) -> Fixture:
    pdk = pdk_testing.load(name)
    block, cell, _ = _headed(pdk, 20)
    (record,) = cell.tap_rows
    taller = [dataclasses.replace(record, rail_height=record.rail_height + 2000)]
    return _of(_copy(cell, None, taller, cell.transistor_rows), block, pdk)


def _trimmed(which: str) -> fixture_files.Case:
    """`headed_20` with its head's pad, or a strap of its source or drain,
    on m1, each shape of m1 over its contacts, 10 nm short at its top."""

    def case(name: str) -> Fixture:
        pdk = pdk_testing.load(name)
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
        if not short:
            raise ValueError(f"no m1 over {which}'s contacts")
        shapes = [
            Shape(s.layer, Rect(s.rect.x0, s.rect.y0, s.rect.x1, s.rect.y1 - 10), s.net)
            if s in short
            else s
            for s in cell.shapes
        ]
        return _of(_copy(cell, shapes, cell.tap_rows, cell.transistor_rows), block, pdk)

    return case


def _framed_bare(name: str) -> Fixture:
    pdk = pdk_testing.load(name)
    block, cell = _framed(pdk, 20)
    return _of(_copy(cell, tap_rows=cell.tap_rows), block, pdk)


def _grown(name: str) -> Fixture:
    """`headed_20` with diffusion on its drain's net drawn against its
    drain, 300 nm towards the tap, joined to the row along an edge alone."""
    pdk = pdk_testing.load(name)
    block, cell, _ = _headed(pdk, 20)
    (finger,) = fingers_lib.fingers(cell, block.package, pdk.descriptor.layout)
    run = finger.diffusion
    if finger.source == "left":
        drain = Rect(finger.channel.x1, run.y1, run.x1, run.y1 + 300)
    else:
        drain = Rect(run.x0, run.y1, finger.channel.x0, run.y1 + 300)
    shapes = [*cell.shapes, Shape("diff", drain, "z")]
    return _of(_copy(cell, shapes, cell.tap_rows, cell.transistor_rows), block, pdk)


def _butted_off(name: str) -> Fixture:
    """`butted` with MS's butted tap, MH's source's nearest, drawn 20 nm off
    the row, past where its row draws it."""
    pdk = pdk_testing.load(name)
    block, cell = _butted(pdk)
    (record,) = cell.transistor_rows
    (finger,) = [
        f
        for f in fingers_lib.fingers(cell, block.package, pdk.descriptor.layout)
        if f.device == "MH"
    ]
    region = _region_alone(finger)
    butt = min(
        (
            s.rect
            for s in cell.shapes
            if s.layer == "tap" and s.rect.touches(record.active)
        ),
        key=lambda r: r.distance(region),
    )
    away = -20 if butt.x1 <= record.active.x0 else 20
    shapes = [
        Shape(s.layer, s.rect.moved(away, 0), s.net)
        if s.layer == "tap" and s.rect == butt
        else s
        for s in cell.shapes
    ]
    return _of(_copy(cell, shapes, cell.tap_rows, cell.transistor_rows), block, pdk)


def _placed_case(gap: int, butted: bool) -> fixture_files.Case:
    def case(name: str) -> Fixture:
        pdk = pdk_testing.load(name)
        block, cell = _placed(pdk, gap, butted)
        return _of(cell, block, pdk)

    return case


def _drawn_changed(change: str) -> fixture_files.Case:
    """`drawn_up` with one of MN's contacts taken out, `cut`, or MN's row's
    recorded plan flipped over, `flipped`."""

    def case(name: str) -> Fixture:
        pdk = pdk_testing.load(name)
        block, drawn = _drawn(pdk)
        (record,) = [r for r in drawn.transistor_rows if r.groups[0].device == "MN"]
        if change == "cut":
            gone = next(
                s
                for s in drawn.shapes
                if s.layer == "contact" and record.active.contains(s.rect)
            )
            cell = _copy(
                drawn,
                [s for s in drawn.shapes if s is not gone],
                drawn.tap_rows,
                drawn.transistor_rows,
            )
        else:
            flipped = [
                dataclasses.replace(r, up=not r.up) if r is record else r
                for r in drawn.transistor_rows
            ]
            cell = _copy(drawn, None, drawn.tap_rows, flipped)
        return _of(cell, block, pdk)

    return case


def _flat(turn: str, gap: int) -> fixture_files.Case:
    def case(name: str) -> Fixture:
        pdk = pdk_testing.load(name)
        block, cell = _drawn(pdk, gap=gap)
        return _of(_flattened(block, cell, _TURNS[turn]), block, pdk)

    return case


def _scoped_diff(name: str) -> Fixture:
    """`flat180` with diffusion of z of the cell's own touching MN's row, as
    the subcell drew it, 600 nm long beyond its right end."""
    pdk = pdk_testing.load(name)
    block, cell = _drawn(pdk)
    cell.subcell = True
    turn = _TURNS["flat180"]
    top = Cell(cell.name)
    top.place("first", cell).transform = turn
    row = next(
        r for r in cell.transistor_rows if any(g.device == "MN" for g in r.groups)
    )
    active = turn.rect(row.active)
    top.add("diff", Rect(active.x1, active.y0, active.x1 + 600, active.y1), "z")
    subcells.flatten(top, block.module)
    top.freeze()
    return _of(top, block, pdk)


def _own_end(side: str) -> fixture_files.Case:
    """`drawn_up` with a flattened subcell's diffusion against the `side`
    end of MN's row, 600 nm long, on the net of the region there: the
    source's where MN's end finger's source faces it, else the drain's."""

    def case(name: str) -> Fixture:
        pdk = pdk_testing.load(name)
        block, cell = _drawn(pdk)
        mn = sorted(
            (
                f
                for f in fingers_lib.fingers(cell, block.package, pdk.descriptor.layout)
                if f.device == "MN"
            ),
            key=lambda f: f.channel.x0,
        )
        run = mn[0].diffusion
        if side == "left":
            against, finger = Rect(run.x0 - 600, run.y0, run.x0, run.y1), mn[0]
        else:
            against, finger = Rect(run.x1, run.y0, run.x1 + 600, run.y1), mn[-1]
        net = "s" if finger.source == side else "z"
        sub = Cell(f"{cell.name}/first")
        sub.add("diff", Rect(0, 0, against.width, against.height), net)
        sub.subcell = True
        sub.freeze()
        top = Cell(cell.name)
        top.shapes = list(cell.shapes)
        top.tap_rows = list(cell.tap_rows)
        top.transistor_rows = list(cell.transistor_rows)
        top.place("first", sub).transform = Transform(against.x0, against.y0)
        subcells.flatten(top, block.module)
        top.freeze()
        return _of(top, block, pdk)

    return case


def _own_alone(name: str) -> Fixture:
    pdk = pdk_testing.load(name)
    block = _apart_block(pdk)
    drawing = _own(pdk, block)
    drawing.cell.freeze()
    return _of(drawing.cell, block, pdk)


def _lost_case(turn: str) -> fixture_files.Case:
    def case(name: str) -> Fixture:
        pdk = pdk_testing.load(name)
        block, top = _lost(pdk, turn)
        return _of(top, block, pdk)

    return case


def _twice(name: str) -> Fixture:
    pdk = pdk_testing.load(name)
    placements = [Transform(1000, 0, 0, False), Transform(-1000, 4000, 180, False)]
    block, top = _placed_twice(pdk, placements)
    return _of(top, block, pdk)


def _drawn_gap(name: str) -> Fixture:
    """`drawn_gap`, its report by the PDK's own answer."""
    pdk = pdk_testing.load(name)
    block, cell = _drawn(pdk, gap=2000)
    return Fixture(cell.library(pdk.name), block.package, pdk)


def _deep(name: str) -> Fixture:
    """`drawn_gap` placing a chain of 1,100 cells, each the next, each
    module the next's, an m2 shape on z at its bottom."""
    pdk = pdk_testing.load(name)
    block, drawn = _drawn(pdk, gap=2000)
    library = drawn.library(pdk.name)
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
    return Fixture(library, package, pdk, _rules(pdk))


CASES: dict[str, fixture_files.Case] = {
    "drawn_up": _case(lambda pdk: _drawn(pdk)),
    "drawn_down": _case(lambda pdk: _drawn(pdk, up=False)),
    "drawn_gap": _drawn_gap,
    "drawn_cut": _drawn_changed("cut"),
    "drawn_flipped": _drawn_changed("flipped"),
    "flat180": _flat("flat180", 0),
    "flatmirror": _flat("flatmirror", 0),
    "flat180_gap": _flat("flat180", 2000),
    "flatmirror_gap": _flat("flatmirror", 2000),
    "scoped_diff": _scoped_diff,
    "own_left": _own_end("left"),
    "own_right": _own_end("right"),
    "gates_mirrored": _case(lambda pdk: _gates(pdk, "MA MB | MB MA", 2)),
    "gates_mirrored_unrecorded": _gates_unrecorded,
    "wired": _case(lambda pdk: _wired(pdk)),
    "wired_wide": _case(lambda pdk: _wired(pdk, wide=True)),
    "headed": _headed_case(0),
    "headed_20": _headed_case(20),
    "headed_reach": _headed_case(20, reach=120),
    "headed_poly": _headed_case(0, least_poly=True, width=2000),
    "headed_poly_5": _headed_case(5, least_poly=True, width=2000),
    "headed_wide": _headed_case(0, width=2000),
    "headed_rows4": _headed_case(0, contact_rows=4),
    "headed_rows4_20": _headed_case(20, contact_rows=4),
    "rail_taller": _rail_taller,
    "trimmed_head": _trimmed("head"),
    "trimmed_strap": _trimmed("strap"),
    "grown": _grown,
    "framed": _case(lambda pdk: _framed(pdk, 0)),
    "framed_20": _case(lambda pdk: _framed(pdk, 20)),
    "framed_bare": _framed_bare,
    "butted": _case(_butted),
    "butted_off": _butted_off,
    "placed": _placed_case(0, butted=False),
    "placed_20": _placed_case(20, butted=False),
    "placed_butted": _placed_case(0, butted=True),
    "placed_butted_20": _placed_case(20, butted=True),
    "mixed": _case(_mixed),
    "own_alone": _own_alone,
    "lost180": _lost_case("lost180"),
    "lostmirror": _lost_case("lostmirror"),
    "single_alone": _single(beside=False),
    "single_beside": _single(beside=True),
    "twice_shared": _twice,
    "ringed": _case(lambda pdk: _ringed(pdk)),
    "deep": _deep,
}


if __name__ == "__main__":
    fixture_files.main(CASES)
