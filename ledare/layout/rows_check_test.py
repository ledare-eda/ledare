"""Tests that rows of transistors, as native placement places them, pass
DRC on a PDK, over the range of devices that blocks use, and that via
stacks and wires between blocks pass DRC and LVS.

Each case of rows (`_Rows`) is a block's picture of rows placed in a
layout of the block as `Layout.place_rows` places them (`_placed`), with
the dummies that the case states, and nothing routed, which leaves each
transistor's terminals apart, so that it can't match its schematic: it is
checked with the PDK's DRC decks alone, against every rule but the least
area of "m1", which a contact's "m1" has only once routing lands on it.
The routing pictures' check tests (routing/pictures) and the blocks' own
check routed rows with LVS. The other cases, an inverter with via stacks
and two chains of two inverters joined by `Layout.connect`, one with its
pins at the top edge, the other with an output's pin over its whole
column, are finished layouts, each inverter routed from a graph kept as
text (`inverter_case`), checked with the DRC decks and with LVS against
their schematics. The cases run in parallel; their GDS files are in the
test's outputs, and the tools' reports too for a case that fails.

Usage: rows_check_test.py <pdk> <magic rlocation> <netgen rlocation>
"""

from __future__ import annotations

import dataclasses
import functools
import os
import re
import shutil
import sys
import tempfile
import unittest
from collections.abc import Callable, Mapping
from concurrent.futures import Future, ThreadPoolExecutor
from dataclasses import dataclass
from pathlib import Path

from python.runfiles import runfiles

from ledare import units, units_pb2
from ledare.circuit import circuit_pb2
from ledare.layout import (
    child_cells,
    connectivity,
    dummies,
    gds,
    inverter_case,
    techniques,
)
from ledare.layout.cell import Cell, Shape
from ledare.layout.devices import mos
from ledare.layout.geometry import Rect, union_area
from ledare.layout.layout import (
    Layout,
    LayoutError,
    NativeRows,
    frame,
    layout,
    ring,
    row,
    tap,
)
from ledare.layout.rows import testing
from ledare.layout.rows.declarations import CellRow, Transistors
from ledare.layout.taps.tap_distance_testing import fixture_pdk
from ledare.layout.tech import Tech
from ledare.parameters_pb2 import NoParameters
from ledare.pdk import pdk as pdk_lib
from ledare.schematic import parts
from ledare.schematic.intents import Mirrored, ParasiticSymmetry, Symmetric
from ledare.schematic.schematic import (
    Block,
    Netlist,
    PortSpec,
    generator,
    ground,
    inout,
    inp,
    no_connect,
    out,
    supply,
)
from ledare.signoff import verification_pb2
from ledare.signoff.drc import drc_check
from ledare.signoff.lvs import lvs_check

PDK = ""
MAGIC = ""
NETGEN = ""

# Cases checked at once. Each runs Magic and KLayout, and netgen if it is
# routed, one after the other.
_WORKERS = 4


def _runfile(path: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(path) if files is not None else None
    assert located is not None, path
    return Path(located)


class _Kind:
    """Transistors of one polarity of the PDK's core class, and their bulk
    net."""

    def __init__(self, pdk: pdk_lib.Pdk, nmos: bool) -> None:
        self.core = pdk.device_class("core")
        self.nmos = nmos
        self.name = "n" if nmos else "p"
        self.bulk = "vss" if nmos else "vdd"
        self.length = self.core.min_length_nm
        d = mos.dimensions(Tech(pdk), self.length)
        # The narrowest fingers that take a contact, and a butted row's
        # contacts, within their diffusion by the PDK's figure for them.
        self.narrow = max(self.core.min_width_nm, d.contact + 2 * d.diff_ends)
        butted = Tech(pdk).rules.mos.butted.contact_space_nm
        self.butted_narrow = max(self.narrow, d.contact + 2 * butted)

    def __call__(
        self, width: int, length: int = 0, fingers: int = 1, multiplier: int = 1
    ) -> parts.Mosfet:
        """A transistor of `fingers` fingers `width` nm wide, of the minimum
        length by default."""
        make = self.core.nmos if self.nmos else self.core.pmos
        return make(
            w=width * fingers,
            l=length or self.length,
            fingers=fingers,
            multiplier=multiplier,
        )


# A device: the transistor, and its drain, gate, source and bulk nets.
_Device = tuple[parts.Mosfet, str, str, str, str]


def _block(
    name: str,
    devices: Mapping[str, _Device],
    internal: tuple[str, ...] = (),
    pairs: tuple[tuple[str, str], ...] = (),
    mirrored: tuple[tuple[str, str], ...] = (),
    left_open: tuple[str, ...] = (),
    tied: tuple[str, ...] = (),
) -> Block:
    """A block of `devices`, whose nets are all ports except `internal`
    and `left_open`, each a pin left open (`no_connect`): "vdd" a supply and
    "vss" ground; with symmetric `pairs` and `mirrored` pairs, which
    `Layout.place_rows` checks against the mirrored rows; and ground ports
    `tied`, which no device's pin is on, that a substrate tie ties."""
    netlist = Netlist()
    nets: set[str] = set()
    for device, (mosfet, d, g, s, b) in devices.items():
        pins = {"d": d, "g": g, "s": s, "b": b}
        netlist.add(
            device,
            mosfet,
            **{
                pin: no_connect(net) if net in left_open else net
                for pin, net in pins.items()
            },
        )
        nets |= {d, g, s, b} - set(left_open)
    for a, b in pairs:
        netlist.add_intents(Symmetric((a, b)), ParasiticSymmetry())
    for a, b in mirrored:
        netlist.add_intents(Mirrored((a, b)), ParasiticSymmetry())
    ports: list[PortSpec] = []
    for net in sorted(nets - set(internal)):
        if net == "vdd":
            ports.append(supply(net))
        elif net == "vss":
            ports.append(ground(net))
        else:
            ports.append(inout(net))
    ports += [ground(net, no_connect=True) for net in tied]
    return netlist.build(name, ports)


@dataclass(frozen=True)
class _Rows:
    """A block to place as a picture of rows (`testing.rows_of`), with
    `dummies` at the ends of some rows, each the index of a row of the
    picture and its dummies (`Transistors.dummies`), `contact_rows` in
    some taps, each the index of a tap row and its rows of contacts
    (`Taps.contact_rows`), the rows of transistors that are `butted`
    (`Transistors.butted`), by their indices, and the guard `rings`, each
    the indices of its top and bottom tap rows (`declarations.ring`)."""

    block: Block
    picture: str
    dummies: tuple[tuple[int, int], ...] = ()
    contact_rows: tuple[tuple[int, int], ...] = ()
    butted: tuple[int, ...] = ()
    rings: tuple[tuple[int, int], ...] = ()


def _declared(rows: _Rows) -> list[CellRow]:
    """The rows of `rows`' picture, from the top down, as a layout declares
    them: each row of transistors turned the other way from the one above
    it, the first with its sources and drains up, so that neighbouring
    rows face each other both ways, gates to gates and sources and drains
    to sources and drains; with the dummies and the taps' rows of contacts
    that `rows` states."""
    found = list(testing.rows_of(rows.picture))
    dummies = dict(rows.dummies)
    contact_rows = dict(rows.contact_rows)
    turned = 0
    for k, declared in enumerate(found):
        if isinstance(declared, Transistors):
            sd = "up" if turned % 2 == 0 else "down"
            found[k] = dataclasses.replace(
                declared, sd=sd, dummies=dummies.get(k, 0), butted=k in rows.butted
            )
            turned += 1
        elif k in contact_rows:
            found[k] = dataclasses.replace(declared, contact_rows=contact_rows[k])
    for i, (top, bottom) in enumerate(rows.rings):
        found[top : bottom + 1] = ring(*found[top : bottom + 1], name=f"ring{i}")
    return found


def _placed(rows: _Rows, pdk: pdk_lib.Pdk) -> tuple[Cell, NativeRows]:
    """`rows` placed in a layout of its block as `Layout.place_rows` places
    them (`_declared`), and nothing routed: the layout's cell, frozen, with
    the dummies that the rows drew reported in it, named as `finish` names
    them; and the rows as placed."""
    layout = Layout(rows.block, pdk)
    native = layout.place_rows(*_declared(rows))
    for k, mosfet in enumerate(layout.dummies, start=1):
        layout.cell.dummy(circuit_pb2.Device(name=f"dummy{k}", mosfet=mosfet))
    layout.cell.freeze()
    return layout.cell, native


def _unfinished(
    rows: _Rows, pdk: pdk_lib.Pdk, cell: Cell, native: NativeRows
) -> list[str]:
    """What of `finish`'s checks an unrouted placement of `rows` fails,
    which `finish` itself can't run, the rows' nets being open: its shapes
    off the grid, the rows' dummies other than they state
    (`techniques.undummied`), their butted taps other than they state
    (`techniques.unbutted`), their diffusion between neighbours other than
    their marks state (`techniques.unmarked_sharing`), and shapes of
    different nets that touch,
    through a cut or a well (`connectivity`'s shorts)."""
    tech = Tech(pdk)
    grid = tech.grid
    problems = [
        f"off the {grid} nm grid: {s.layer} {s.rect} ({s.net})"
        for s in cell.shapes
        if any(v % grid for v in (s.rect.x0, s.rect.y0, s.rect.x1, s.rect.y1))
    ]
    mosfets = {
        d.name: d.mosfet
        for d in rows.block.module.netlist.devices
        if d.WhichOneof("kind") == "mosfet"
    }
    rows_only = techniques.without_columns(cell.shapes, native)
    # Each frame's rows among its own shapes, where frames stand side by
    # side, as `finish` reads them.
    stacks = [
        (
            [
                r.declaration
                for r in native.rows
                if isinstance(r.declaration, CellRow) and r.frame == placed.name
            ],
            [s for s in rows_only if s in set(placed.shapes)],
            placed.envelope,
        )
        for placed in native.frames
    ] or [
        (
            [r.declaration for r in native.rows if isinstance(r.declaration, CellRow)],
            rows_only,
            native.bbox,
        )
    ]
    for cells, own, box in stacks:
        problems += techniques.undummied(own, box, cells, mosfets)
        problems += techniques.unbutted(own, box, cells, mosfets)
        problems += techniques.unmarked_sharing(tech, own, box, cells, mosfets)
    problems += techniques.unringed(cell.shapes, native)
    problems += [
        p.message for p in connectivity.check(cell.shapes, tech) if p.kind == "short"
    ]
    contacts = [c.region for r in native.rows for c in r.contacts]
    least = tech.area("m1")
    for net, piece in _pieces([s for s in cell.shapes if s.layer == "m1"]):
        if union_area(piece) < least and not any(
            r.overlaps(c) for r in piece for c in contacts
        ):
            box = Rect.bounding(piece)
            problems.append(
                f"m1 of {net} at {box} is below m1's least area and is no contact's"
            )
    return problems


def _pieces(shapes: list[Shape]) -> list[tuple[str, list[Rect]]]:
    """The pieces of `shapes`, one layer's: each net's rectangles joined
    where they touch."""
    parent = list(range(len(shapes)))

    def find(i: int) -> int:
        while parent[i] != i:
            parent[i] = parent[parent[i]]
            i = parent[i]
        return i

    for i, a in enumerate(shapes):
        for j in range(i):
            b = shapes[j]
            if a.net == b.net and a.rect.touches(b.rect):
                parent[find(i)] = find(j)
    pieces: dict[int, list[Shape]] = {}
    for i, shape in enumerate(shapes):
        pieces.setdefault(find(i), []).append(shape)
    return [(p[0].net, [s.rect for s in p]) for p in pieces.values()]


@dataclass(frozen=True)
class _Case:
    """A case's block and layout, and whether it is routed, so that LVS
    compares it with its schematic."""

    block: Block
    cell: Cell
    routed: bool = False
    # What an unrouted case fails of `finish`'s checks (`_unfinished`).
    problems: tuple[str, ...] = ()


# --- Cases of one polarity -------------------------------------------------


def _fingers(t: _Kind) -> _Rows:
    """One to four fingers, sources on the bulk or on nets of their own."""
    devices: dict[str, _Device] = {}
    for k in range(1, 5):
        source = t.bulk if k % 2 else f"s{k}"
        devices[f"M{k}"] = (t(1000, fingers=k), f"d{k}", f"g{k}", source, t.bulk)
    picture = f"tap {t.bulk}\nM1\nM2\nM3\nM4\ntap {t.bulk}"
    return _Rows(_block(f"fingers_{t.name}", devices), picture)


def _widths(t: _Kind) -> _Rows:
    """Fingers from the narrowest that take a contact to 10 um wide."""
    sizes = ((t.narrow, 1), (t.narrow, 3), (1000, 2), (3000, 2), (10000, 2))
    devices = {
        f"M{k}": (t(width, fingers=fingers), f"d{k}", f"g{k}", t.bulk, t.bulk)
        for k, (width, fingers) in enumerate(sizes, 1)
    }
    b = t.bulk
    picture = f"tap {b}\nM1\nM2\nM3\ntap {b}\nM4\ntap {b}\nM5\ntap {b}"
    return _Rows(_block(f"widths_{t.name}", devices), picture)


def _lengths(t: _Kind) -> _Rows:
    """Gates of the minimum length, twice that, and 2 um."""
    devices = {
        f"M{k}": (t(1000, length, fingers=2), f"d{k}", f"g{k}", f"s{k}", t.bulk)
        for k, length in enumerate((t.length, 2 * t.length, 2000), 1)
    }
    picture = f"tap {t.bulk}\nM1\nM2\nM3\ntap {t.bulk}"
    return _Rows(_block(f"lengths_{t.name}", devices), picture)


def _multipliers(t: _Kind) -> _Rows:
    """Multipliers in one group, and split between groups and rows."""
    devices = {
        "M1": (t(1000, fingers=2, multiplier=3), "d1", "g1", t.bulk, t.bulk),
        "M2": (t(1000, multiplier=4), "d2", "g2", "s2", t.bulk),
    }
    picture = f"tap {t.bulk}\nM1\nM2 M2\nM2 M2\ntap {t.bulk}"
    return _Rows(_block(f"multipliers_{t.name}", devices), picture)


def _interdigitated(t: _Kind) -> _Rows:
    """Two pairs interdigitated, sharing their sources."""
    devices = {
        "M1": (t(1000, multiplier=2), "a", "ga", "tail", t.bulk),
        "M2": (t(1000, multiplier=2), "b", "gb", "tail", t.bulk),
        "M3": (t(2000, fingers=2, multiplier=2), "c", "gc", "tail", t.bulk),
        "M4": (t(2000, fingers=2, multiplier=2), "e", "ge", "tail", t.bulk),
    }
    picture = f"tap {t.bulk}\nM1 M2 M2 M1\nM3 M4 M4 M3\ntap {t.bulk}"
    return _Rows(_block(f"interdigitated_{t.name}", devices), picture)


def _symmetric(t: _Kind) -> _Rows:
    """Rows mirrored about an axis: with diffusion shared across it and
    separate heads (M1, M2), shared with one head across the axis (M3, M4,
    whose gate net is its own image), a gap at the axis with separate gate
    nets (M5, M6) and with one (M8, M9), and a device that is its own image
    (M7)."""
    devices = {
        "M1": (t(1000, multiplier=2), "x1", "g1", "t1", t.bulk),
        "M2": (t(1000, multiplier=2), "x2", "g2", "t1", t.bulk),
        "M3": (t(1000, fingers=2), "y1", "clk", "t2", t.bulk),
        "M4": (t(1000, fingers=2), "y2", "clk", "t2", t.bulk),
        "M5": (t(1000), "z1", "h1", "u1", t.bulk),
        "M6": (t(1000), "z2", "h2", "u2", t.bulk),
        "M7": (t(1000, fingers=2, multiplier=2), "t1", "clk", t.bulk, t.bulk),
        "M8": (t(1000, fingers=2), "w1", "clk", "v1", t.bulk),
        "M9": (t(1000, fingers=2), "w2", "clk", "v2", t.bulk),
    }
    b = t.bulk
    picture = (
        f"tap {b}\nM1 | M2\nM3 | M4\ntap {b}\nM5 | M6\nM7 | M7\ntap {b}\n"
        f"M8 | M9\ntap {b}"
    )
    pairs = (("M1", "M2"), ("M3", "M4"), ("M5", "M6"), ("M8", "M9"))
    block = _block(f"symmetric_{t.name}", devices, internal=("t1",), pairs=pairs)
    return _Rows(block, picture)


def _unalike(t: _Kind) -> _Rows:
    """Mirrored rows whose halves aren't drawn alike: M8's and M9's drains
    are d, but M7's isn't, so only the right half shares diffusion and a
    head (on gate b) between its groups; and below, MA and MB, mirror
    images, above MC, whose row isn't mirrored. The circuit isn't
    symmetric, so the pairs are mirrored ones. o1, MA's gate, is a port, as
    nothing else drives it, where MC drives o2."""
    devices = {
        "M7": (t(1000, fingers=4), "f", "a", "c", t.bulk),
        "M8": (t(1000, fingers=4), "e", "b", "d", t.bulk),
        "M9": (t(1000, fingers=2), t.bulk, "b", "d", t.bulk),
        "MA": (t(1000), "x1", "o1", "u", t.bulk),
        "MB": (t(1000), "x2", "o2", "u", t.bulk),
        "MC": (t(1000, fingers=2), "o2", "bias", t.bulk, t.bulk),
    }
    b = t.bulk
    picture = f"tap {b}\nM7 M9 | M9 M8\ntap {b}\nMA | MB\nMC\ntap {b}"
    internal = ("o2", "u")
    mirrored = (("M7", "M8"), ("MA", "MB"))
    block = _block(f"unalike_{t.name}", devices, internal=internal, mirrored=mirrored)
    return _Rows(block, picture)


def _mixed(t: _Kind) -> _Rows:
    """Neighbouring groups on a net of different widths (which can't share
    diffusion), and of different lengths (which do)."""
    devices = {
        "M1": (t(1000, fingers=2), "a", "g1", "m", t.bulk),
        "M2": (t(2000, fingers=2), "b", "g2", "m", t.bulk),
        "M3": (t(1000), "c", "g3", "k", t.bulk),
        "M4": (t(1000, 2 * t.length), "k", "g4", "e", t.bulk),
        "M5": (t(1000, 4 * t.length, fingers=2), "e", "g4", "f", t.bulk),
    }
    picture = f"tap {t.bulk}\nM1 M2\nM3 M4 M5\ntap {t.bulk}"
    return _Rows(_block(f"mixed_{t.name}", devices, internal=("k", "e")), picture)


def _marked(t: _Kind) -> _Rows:
    """Neighbours that a sharing mark joins at two widths, sharing a region
    stepped between them: the wider of one finger on the left, beside the
    narrowest fingers that take a contact; the wider of two fingers on the
    right, on one gate net with the narrower, whose head then spans the
    step; and halves of a mirrored row that step alike, the wider beside
    the axis. And neighbours of one width that a break mark keeps apart."""
    b, n = t.bulk, t.narrow
    devices = {
        "M1": (t(2000), "a", "g1", "m1", b),
        "M2": (t(n), "m1", "g2", "c", b),
        "M3": (t(n, fingers=2), "m2", "g3", "e", b),
        "M4": (t(3000, fingers=2), "m2", "g3", "f", b),
        "M5": (t(1000), "p", "g5", "q", b),
        "M6": (t(1000), "q", "g6", "r", b),
        "M7": (t(n), "x1", "h", "n1", b),
        "M8": (t(2000), "n1", "k", "t", b),
        "M9": (t(2000), "n2", "k", "t", b),
        "M10": (t(n), "x2", "h", "n2", b),
    }
    picture = (
        f"tap {b}\nM1 ~ M2\nM3 ~ M4\ntap {b}\nM5 / M6\nM7 ~ M8 | M9 ~ M10\ntap {b}"
    )
    internal = ("m1", "m2", "q", "n1", "n2", "t")
    pairs = (("M7", "M10"), ("M8", "M9"))
    block = _block(f"marked_{t.name}", devices, internal=internal, pairs=pairs)
    return _Rows(block, picture)


def _gap(t: _Kind) -> _Rows:
    """A mirrored row whose left half is, from the axis outwards, M1, M3's
    four multipliers and M5, and whose right half their images, M2, M4 and
    M6: M1's and M5's drains are x where M2's and M6's are z and y, so that
    those nets have no image, and the halves end on different nets at the
    axis, where their diffusion keeps apart. M1's gate is p and M2's q, so
    that the circuit isn't symmetric, and the pairs are mirrored ones."""
    b = t.bulk
    devices = {
        "M1": (t(1000), "x", "p", b, b),
        "M2": (t(1000), "z", "q", b, b),
        "M3": (t(1000, multiplier=4), "p", "g", b, b),
        "M4": (t(1000, multiplier=4), "q", "g", b, b),
        "M5": (t(1000), "x", "g", b, b),
        "M6": (t(1000), "y", "g", b, b),
    }
    picture = f"tap {b}\nM5 M3 M3 M3 M3 M1 | M2 M4 M4 M4 M4 M6\ntap {b}"
    mirrored = (("M1", "M2"), ("M3", "M4"), ("M5", "M6"))
    block = _block(
        f"gap_{t.name}",
        devices,
        internal=("p", "q", "x"),
        mirrored=mirrored,
        left_open=("y", "z"),
    )
    return _Rows(block, picture)


def _no_twins(t: _Kind) -> _Rows:
    """A mirrored row whose left transistors' drains are x where the right
    ones' are y and z, so that x would mirror to both, and none of the
    three has an image; M5 and M6, on x and y, keep x's drains apart, so
    that the halves share diffusion alike."""
    devices = {
        "M1": (t(1000), "x", "a", t.bulk, t.bulk),
        "M2": (t(1000), "x", "c", t.bulk, t.bulk),
        "M3": (t(1000), "y", "e", t.bulk, t.bulk),
        "M4": (t(1000), "z", "b", t.bulk, t.bulk),
        "M5": (t(1000), "p", "x", t.bulk, t.bulk),
        "M6": (t(1000), "q", "y", t.bulk, t.bulk),
    }
    picture = f"tap {t.bulk}\nM1 M5 M2 | M3 M6 M4\ntap {t.bulk}"
    mirrored = (("M1", "M4"), ("M2", "M3"), ("M5", "M6"))
    return _Rows(_block(f"no_twins_{t.name}", devices, mirrored=mirrored), picture)


def _dummies_at_bulk(t: _Kind) -> _Rows:
    """Dummies at the ends of mirrored rows that end on their bulk: all
    their terminals on it, tied where they are, so that nothing needs
    routing to them. A device that is its own image, its sources on the
    bulk at the row's ends, with a dummy at each, and a pair whose halves
    share the bulk across the axis, with two at each end."""
    b = t.bulk
    devices = {
        "M1": (t(1000, fingers=4), "a", "g", b, b),
        "M3": (t(1000, fingers=2), "x1", "h1", b, b),
        "M4": (t(1000, fingers=2), "x2", "h2", b, b),
    }
    picture = f"tap {b}\nM1 | M1\nM3 | M4\ntap {b}"
    block = _block(f"dummies_at_bulk_{t.name}", devices, pairs=(("M3", "M4"),))
    return _Rows(block, picture, dummies=((1, 1), (2, 2)))


def _dummies_at_net(t: _Kind) -> _Rows:
    """Dummies at the ends of a mirrored row that ends on a net other than
    its bulk: their sources and drains on the end region's net, and their
    gates a terminal on the bulk, which a layout routes to its rail. A
    differential pair whose halves end on the tail, with a dummy at each
    end, above its tail, whose row ends on the bulk."""
    b = t.bulk
    devices = {
        "M0": (t(1000, fingers=2), "t", "bias", b, b),
        "M1": (t(1000, fingers=2), "o1", "i1", "t", b),
        "M2": (t(1000, fingers=2), "o2", "i2", "t", b),
    }
    picture = f"tap {b}\nM1 | M2\nM0 | M0\ntap {b}"
    pairs = (("M1", "M2"),)
    block = _block(f"dummies_at_net_{t.name}", devices, internal=("t",), pairs=pairs)
    return _Rows(block, picture, dummies=((1, 1),))


def _dummies_unmirrored(t: _Kind) -> _Rows:
    """Dummies at the ends of rows that aren't mirrored: one that ends on a
    source at one end and a drain at the other, with two at each, whose
    gates are a terminal on the bulk, and one whose devices' sources are
    the bulk at both ends, with one at each, tied where they are."""
    b = t.bulk
    devices = {
        "M5": (t(1000, fingers=3), "d5", "g5", "s5", b),
        "M6": (t(1000, fingers=2), "a", "g", b, b),
        "M7": (t(1000, fingers=2), "c", "g", b, b),
    }
    picture = f"tap {b}\nM5\nM6 M7\ntap {b}"
    block = _block(f"dummies_unmirrored_{t.name}", devices)
    return _Rows(block, picture, dummies=((1, 2), (2, 1)))


def _dummies_one_finger(t: _Kind) -> _Rows:
    """Dummies beside end fingers of one finger of the minimum length,
    whose heads reach past their gates on sky130A, so that the region a
    dummy shares with the end finger is wider than the row's pitch: rows
    of one finger, as an inverter's, ending on the bulk at one end, where
    the dummies are tied where they are, and on a drain at the other,
    where their gates are a terminal on the bulk, with one and two at each
    end."""
    b = t.bulk
    devices = {
        "M1": (t(1000), "y1", "a1", b, b),
        "M2": (t(1000), "y2", "a2", b, b),
    }
    picture = f"tap {b}\nM1\nM2\ntap {b}"
    block = _block(f"dummies_one_finger_{t.name}", devices)
    return _Rows(block, picture, dummies=((1, 1), (2, 2)))


def _dummies_one_finger_pair(t: _Kind) -> _Rows:
    """A mirror's outputs, a finger of the minimum length each side of the
    axis, whose row ends on their drains, with a dummy at each end, its
    gate a terminal on the bulk: on sky130A, 390 nm from the end finger,
    whose head reaches past its gate as the dummy's does."""
    b = t.bulk
    devices = {
        "M1": (t(1000), "x1", "h", b, b),
        "M2": (t(1000), "x2", "h", b, b),
    }
    picture = f"tap {b}\nM1 | M2\ntap {b}"
    block = _block(f"dummies_one_finger_pair_{t.name}", devices, pairs=(("M1", "M2"),))
    return _Rows(block, picture, dummies=((1, 1),))


def _contact_rows(t: _Kind) -> _Rows:
    """Taps of one to four rows of contacts, each between rows of four
    fingers 1 um wide, so that four rows on a tap of as many columns keep
    the array's space where the PDK has that rule (GF180MCU's CO.2b)."""
    devices = {
        f"M{k}": (t(1000, fingers=4), f"d{k}", f"g{k}", t.bulk, t.bulk)
        for k in range(1, 4)
    }
    b = t.bulk
    picture = f"tap {b}\nM1\ntap {b}\nM2\ntap {b}\nM3\ntap {b}"
    block = _block(f"contact_rows_{t.name}", devices)
    return _Rows(block, picture, contact_rows=((2, 2), (4, 3), (6, 4)))


def _short_contact_rows(t: _Kind) -> _Rows:
    """Taps of two and three rows of contacts too short for an array of
    them, beside a transistor of one finger, its heads facing the lower:
    their neighbours keep the layers' rules alone (`stacking`)."""
    devices = {"M1": (t(1000), "d1", "g1", t.bulk, t.bulk)}
    b = t.bulk
    block = _block(f"short_contact_rows_{t.name}", devices)
    return _Rows(block, f"tap {b}\nM1\ntap {b}", contact_rows=((0, 2), (2, 3)))


def _narrow_array_contact_rows(t: _Kind) -> _Rows:
    """Taps of four rows of contacts about 1.8 um long, beside a gate
    0.92 um long: on gf180mcuD four columns fit there at the contacts'
    space and three at CO.2b's array space, so the rows draw three at the
    contacts' space, no array (`mos.tap_row`)."""
    devices = {"M1": (t(1000, length=920), "d1", "g1", t.bulk, t.bulk)}
    b = t.bulk
    block = _block(f"narrow_array_contact_rows_{t.name}", devices)
    return _Rows(block, f"tap {b}\nM1\ntap {b}", contact_rows=((0, 4), (2, 4)))


def _butted(t: _Kind) -> _Rows:
    """Rows whose outer ends are sources on their bulk, butted to taps of
    the other implant: one of two fingers 1 um wide, turned up, a mirrored
    pair below it, turned down, each half of one finger 1 um wide, and two
    of the narrowest fingers that take a butted tap, with a dummy at each
    end, and one of a single finger, its source at one end alone, butted
    there, each between tap rows of its bulk."""
    b = t.bulk
    devices = {
        "M1": (t(1000, fingers=2), "d1", "g1", b, b),
        "M2": (t(1000), "d2", "g2", b, b),
        "M3": (t(1000), "d3", "g3", b, b),
        "M4": (t(t.butted_narrow, fingers=2), "d4", "g4", b, b),
        "M5": (t(1000), "d5", "g5", b, b),
    }
    picture = f"tap {b}\nM1\ntap {b}\nM2 | M3\ntap {b}\nM4\ntap {b}\nM5\ntap {b}"
    block = _block(f"butted_{t.name}", devices, pairs=(("M2", "M3"),))
    return _Rows(block, picture, dummies=((5, 1),), butted=(1, 3, 5, 7))


def _butted_runs(t: _Kind) -> _Rows:
    """A butted row of three runs of diffusion, which "/" keeps apart: the
    outer two's devices, of two fingers 1 um wide, butted at the row's
    ends, and the middle one's, of the narrowest fingers that take a
    contact, narrower than a butted run's contacts take, whose own run no
    tap butts."""
    b = t.bulk
    devices = {
        "MA": (t(1000, fingers=2), "da", "ga", b, b),
        "MX": (t(t.narrow, fingers=2), "dx", "gx", b, b),
        "MB": (t(1000, fingers=2), "db", "gb", b, b),
    }
    block = _block(f"butted_runs_{t.name}", devices)
    return _Rows(block, f"tap {b}\nMA / MX / MB\ntap {b}", butted=(1,))


def _ringed(t: _Kind) -> _Rows:
    """A guard ring around a row of two fingers, its tap rows above and
    below it joined by columns of taps at its ends."""
    b = t.bulk
    devices = {"M1": (t(1000, fingers=2), "d", "g", b, b)}
    block = _block(f"ringed_{t.name}", devices)
    return _Rows(block, f"tap {b}\nM1\ntap {b}", rings=((0, 2),))


def _ringed_pair(t: _Kind) -> _Rows:
    """A guard ring around a mirrored pair of two fingers each, two rows of
    contacts in its taps, and a row outside it, below its bottom tap."""
    b = t.bulk
    devices = {
        "M1": (t(1000, fingers=2), "d1", "g1", "s", b),
        "M2": (t(1000, fingers=2), "d2", "g2", "s", b),
        "M3": (t(2000, fingers=2), "s", "g3", b, b),
    }
    block = _block(
        f"ringed_pair_{t.name}", devices, internal=("s",), pairs=(("M1", "M2"),)
    )
    return _Rows(
        block,
        f"tap {b}\nM1 | M2\ntap {b}\nM3\ntap {b}",
        contact_rows=((0, 2), (2, 2)),
        rings=((0, 2),),
    )


def _ringed_turned(t: _Kind) -> _Rows:
    """A guard ring around two rows turned the other way from each other,
    a tap row of its net between them, which its columns' contacts keep
    their space from."""
    b = t.bulk
    devices = {
        "M1": (t(1000, fingers=2), "d1", "g1", b, b),
        "M2": (t(2000, fingers=3), "d2", "g2", b, b),
    }
    block = _block(f"ringed_turned_{t.name}", devices)
    return _Rows(block, f"tap {b}\nM1\ntap {b}\nM2\ntap {b}", rings=((0, 4),))


def _ringed_arrays(t: _Kind) -> _Rows:
    """A guard ring of taps of four rows of contacts around a short row and
    a long one, a tap row of its net between them: on gf180mcuD, whose
    contacts keep CO.2b's larger space in an array of 4 x 4 or more, its
    columns' span beside the short row too short for an array and the span
    beside the long one long enough, both at one width (`mos::tap_column`)."""
    b = t.bulk
    devices = {
        "M1": (t(1000, fingers=2), "d1", "g1", b, b),
        "M2": (t(8000, fingers=2), "d2", "g2", b, b),
    }
    block = _block(f"ringed_arrays_{t.name}", devices)
    return _Rows(
        block,
        f"tap {b}\nM1\ntap {b}\nM2\ntap {b}",
        contact_rows=((0, 4), (2, 4), (4, 4)),
        rings=((0, 4),),
    )


def _ringed_spans(t: _Kind) -> _Rows:
    """A guard ring of taps of four rows of contacts around five rows of
    fingers 0.5 to 2.5 um wide, a tap row of its net between each two, so
    that its columns' spans, of as many lengths, meet the tap rows'
    contacts at as many alignments, some long enough for four contacts
    along at the contacts' space and not at the array's (GF180MCU's
    CO.2b)."""
    b = t.bulk
    widths = (1000, 2000, 3000, 4000, 5000)
    devices = {
        f"M{k}": (t(w, fingers=2), f"d{k}", f"g{k}", b, b)
        for k, w in enumerate(widths, start=1)
    }
    block = _block(f"ringed_spans_{t.name}", devices)
    picture = f"tap {b}\n" + "".join(f"M{k}\ntap {b}\n" for k in range(1, 6))
    return _Rows(
        block,
        picture.rstrip("\n"),
        contact_rows=tuple((2 * k, 4) for k in range(6)),
        rings=((0, 10),),
    )


def _ringed_butted(t: _Kind) -> _Rows:
    """A guard ring around a butted row, whose taps face its columns."""
    b = t.bulk
    devices = {"M1": (t(1000, fingers=2), "d", "g", b, b)}
    block = _block(f"ringed_butted_{t.name}", devices)
    return _Rows(block, f"tap {b}\nM1\ntap {b}", butted=(1,), rings=((0, 2),))


def _ringed_dummies(t: _Kind) -> _Rows:
    """A guard ring around a row with a dummy at each end, which faces its
    columns."""
    b = t.bulk
    devices = {"M1": (t(1000, fingers=2), "d", "g", b, b)}
    block = _block(f"ringed_dummies_{t.name}", devices)
    return _Rows(block, f"tap {b}\nM1\ntap {b}", dummies=((1, 1),), rings=((0, 2),))


# --- Cases of both polarities ----------------------------------------------


def _framed(n: _Kind, p: _Kind) -> _Rows:
    """Rings in frames side by side, a ring of the substrate's taps around
    an NMOS row in the left frame and one of a well's around a PMOS row in
    the right, their columns facing across the gap between the frames
    (`_framed_layout` places them)."""
    devices = {
        "MN": (n(1000, fingers=2), "y", "a", "vss", "vss"),
        "MP": (p(2000, fingers=2), "y", "a", "vdd", "vdd"),
    }
    return _Rows(_block("rings_in_frames", devices), "")


def _framed_layout(rows: _Rows, pdk: pdk_lib.Pdk) -> tuple[Cell, NativeRows]:
    """`_framed`'s rows in two frames side by side, each a ring, aligned at
    their bottoms, nothing routed."""
    layout = Layout(rows.block, pdk)
    native = layout.place_frames(
        frame(
            "left",
            *ring(
                tap("vss", name="lt"),
                row("MN", name="n", sd="up"),
                tap("vss", name="lb"),
                name="nring",
            ),
        ),
        frame(
            "right",
            *ring(
                tap("vdd", name="rt"),
                row("MP", name="p", sd="up"),
                tap("vdd", name="rb"),
                name="pring",
            ),
        ),
        align="bottom",
    )
    layout.cell.freeze()
    return layout.cell, native


def _rings_beside(n: _Kind, p: _Kind) -> _Rows:
    """A guard ring around an NMOS row, a PMOS row in its well above it,
    beyond its top tap, wider than it, and a ring around the PMOS row."""
    devices = {
        "MP": (p(3000, fingers=4), "y", "a", "vdd", "vdd"),
        "MN": (n(1000, fingers=2), "y", "a", "vss", "vss"),
    }
    return _Rows(
        _block("rings_beside", devices),
        "tap vdd\nMP\ntap vdd\ntap vss\nMN\ntap vss",
        rings=((0, 2), (3, 5)),
    )


def _stack(n: _Kind, p: _Kind) -> _Rows:
    """Rows of each polarity, with taps above, below and between them."""
    devices = {
        "MP1": (p(1000, fingers=2), "o1", "clk", "vdd", "vdd"),
        "MP2": (p(2000), "o2", "o1", "vdd", "vdd"),
        "MP3": (p(1000, fingers=2), "o3", "clk", "o2", "vdd"),
        "MN1": (n(1000, fingers=2), "o3", "clk", "n1", "vss"),
        "MN2": (n(2000), "n1", "o1", "vss", "vss"),
        "MN3": (n(1000, fingers=4), "o1", "clk", "vss", "vss"),
    }
    picture = "tap vdd\nMP1\ntap vdd\nMP2\nMP3\nMN1\ntap vss\nMN2\nMN3\ntap vss"
    return _Rows(_block("stack", devices, internal=("o2", "n1")), picture)


def _tied(n: _Kind, p: _Kind) -> _Rows:
    """PMOS rows alone, in their well, and a tap row of the ground port
    vss, which no transistor's bulk is: a substrate tie, of the substrate's
    taps, outside the well above its taps, as the power switch's
    (decisions/rows.md, "Taps are rows. ...")."""
    devices = {
        "MP1": (p(2000, fingers=2), "o", "g", "vdd", "vdd"),
        "MP2": (p(2000, fingers=2), "o2", "g2", "vdd", "vdd"),
    }
    block = _block("tied", devices, tied=("vss",))
    return _Rows(block, "tap vss\ntap vdd\nMP1\ntap vdd\nMP2\ntap vdd")


def _taps_between(n: _Kind, p: _Kind) -> _Rows:
    """The taps between the rows, back to back, as in standard cells turned
    inside out: the well ends at its tap, next to the substrate's."""
    devices = {
        "MP": (p(2000, fingers=2), "y", "a", "vdd", "vdd"),
        "MN": (n(1000, fingers=2), "y", "a", "vss", "vss"),
    }
    return _Rows(_block("taps_between", devices), testing.TAPS_BETWEEN)


def _butted_beside(n: _Kind, p: _Kind) -> _Rows:
    """A butted PMOS row beside an NMOS row that isn't, and a butted NMOS
    row beside a PMOS row that isn't, each of two fingers 1 um wide with its
    sources on its bulk: each butted row's taps' implant meets its
    neighbour's whole band."""
    devices = {
        "MP1": (p(1000, fingers=2), "y1", "a1", "vdd", "vdd"),
        "MN1": (n(1000, fingers=2), "y1", "a1", "vss", "vss"),
        "MN2": (n(1000, fingers=2), "y2", "a2", "vss", "vss"),
        "MP2": (p(1000, fingers=2), "y2", "a2", "vdd", "vdd"),
    }
    picture = "tap vdd\nMP1\nMN1\ntap vss\nMN2\nMP2\ntap vdd"
    return _Rows(_block("butted_beside", devices), picture, butted=(1, 4))


def _latch(n: _Kind, p: _Kind) -> _Rows:
    """A cross-coupled latch: gates on the other rows' drains."""
    devices = {
        "M1": (n(1000), "q", "qb", "vss", "vss"),
        "M2": (n(1000), "qb", "q", "vss", "vss"),
        "M3": (p(2000), "q", "qb", "vdd", "vdd"),
        "M4": (p(2000), "qb", "q", "vdd", "vdd"),
    }
    picture = "tap vdd\nM3 | M4\nM1 | M2\ntap vss"
    return _Rows(_block("latch", devices, pairs=(("M1", "M2"), ("M3", "M4"))), picture)


def _quad(n: _Kind, p: _Kind) -> _Rows:
    """A cross-coupled quad, as the preamplifier, the low-offset OTA, the
    folded cascode and the resistor-load preamplifier draw theirs: a
    differential pair whose devices are each on both sides of the axis, in
    two rows, over their tail and under their loads."""
    pair = n(1000, fingers=2, multiplier=4)
    devices = {
        "M0": (n(1000, fingers=2), "t", "bias", "vss", "vss"),
        "M1": (pair, "o1", "i1", "t", "vss"),
        "M2": (pair, "o2", "i2", "t", "vss"),
        "M3": (p(1000), "o1", "b", "vdd", "vdd"),
        "M4": (p(1000), "o2", "b", "vdd", "vdd"),
    }
    picture = "tap vdd\nM3 | M4\nM1 M2 | M1 M2\nM2 M1 | M2 M1\nM0 | M0\ntap vss"
    block = _block("quad", devices, internal=("t",), pairs=(("M1", "M2"), ("M3", "M4")))
    return _Rows(block, picture)


def _mirror_load(n: _Kind, p: _Kind) -> _Rows:
    """A five-transistor OTA: a differential pair of twice the least length
    with a current-mirror load, whose diode is on one side, so that the
    pairs are mirrored ones and the load's halves end on different
    drains."""
    pair = n(2000, 2 * n.length, fingers=4)
    load = p(2000, 2 * p.length)
    devices = {
        "M0": (n(1000, fingers=2), "t", "bias", "vss", "vss"),
        "M1": (pair, "x", "inp", "t", "vss"),
        "M2": (pair, "out", "inn", "t", "vss"),
        "M3": (load, "x", "x", "vdd", "vdd"),
        "M4": (load, "out", "x", "vdd", "vdd"),
    }
    picture = "tap vdd\nM3 | M4\nM1 | M2\nM0 | M0\ntap vss"
    mirrored = (("M1", "M2"), ("M3", "M4"))
    block = _block("mirror_load", devices, internal=("t", "x"), mirrored=mirrored)
    return _Rows(block, picture)


def _cascode(n: _Kind, p: _Kind) -> _Rows:
    """A telescopic OTA: a differential pair, cascodes and a current-mirror
    load whose diode is on one side, four rows between two taps, three of
    them NMOS rows on one substrate tap."""
    pair = n(2000, 2 * n.length, fingers=2)
    load = p(2000, 2 * p.length)
    devices = {
        "M0": (n(1000, fingers=2), "t", "bias", "vss", "vss"),
        "M1": (pair, "a", "inp", "t", "vss"),
        "M2": (pair, "b", "inn", "t", "vss"),
        "M5": (pair, "x", "c", "a", "vss"),
        "M6": (pair, "out", "c", "b", "vss"),
        "M3": (load, "x", "x", "vdd", "vdd"),
        "M4": (load, "out", "x", "vdd", "vdd"),
    }
    picture = "tap vdd\nM3 | M4\nM5 | M6\nM1 | M2\nM0 | M0\ntap vss"
    mirrored = (("M1", "M2"), ("M3", "M4"), ("M5", "M6"))
    internal = ("t", "x", "a", "b")
    block = _block("cascode", devices, internal=internal, mirrored=mirrored)
    return _Rows(block, picture)


def _latch_below_resets(n: _Kind, p: _Kind) -> _Rows:
    """A latch with its resets on top: two PMOS rows above their well's
    tap, with no tap above them, so that the top row's diffusion and the
    well end the rows."""
    devices = {
        "M1": (n(1000), "q", "qb", "vss", "vss"),
        "M2": (n(1000), "qb", "q", "vss", "vss"),
        "M3": (p(2000), "q", "qb", "vdd", "vdd"),
        "M4": (p(2000), "qb", "q", "vdd", "vdd"),
        "M7": (p(1000), "q", "clk", "vdd", "vdd"),
        "M8": (p(1000), "qb", "clk", "vdd", "vdd"),
    }
    picture = "M7 | M8\nM3 | M4\ntap vdd\nM1 | M2\ntap vss"
    pairs = (("M1", "M2"), ("M3", "M4"), ("M7", "M8"))
    return _Rows(_block("latch_below_resets", devices, pairs=pairs), picture)


def _latch_in_a_row(n: _Kind, p: _Kind) -> _Rows:
    """A cross-coupled pair with its outputs' transistors in one mirrored
    row."""
    devices = {
        "M1": (n(1000), "q", "qb", "vss", "vss"),
        "M2": (n(1000), "qb", "q", "vss", "vss"),
        "M3": (n(1000), "o1", "q", "vss", "vss"),
        "M4": (n(1000), "o2", "qb", "vss", "vss"),
    }
    pairs = (("M1", "M2"), ("M3", "M4"))
    block = _block("latch_in_a_row", devices, internal=("q", "qb"), pairs=pairs)
    return _Rows(block, testing.LATCH_IN_A_ROW)


def _diodes(n: _Kind, p: _Kind) -> _Rows:
    """Diode-connected transistors (gate on drain) mirrored, in one row
    with their mirrors."""
    devices = {
        "M1": (n(2000, fingers=2), "iin", "iin", "vss", "vss"),
        "M2": (n(2000, fingers=2, multiplier=2), "iout", "iin", "vss", "vss"),
        "M3": (p(2000), "bias", "bias", "vdd", "vdd"),
        "M4": (p(2000), "iin", "bias", "vdd", "vdd"),
    }
    picture = "tap vdd\nM3 M4\nM2 M1 M2\ntap vss"
    return _Rows(_block("diodes", devices, internal=("bias",)), picture)


def _current_mirror(n: _Kind, p: _Kind) -> _Rows:
    """An NMOS mirror of the test's own, M1 between M2's two multipliers.
    (It has no PMOS.)"""
    devices = {
        "M1": (n(2000, 1000, fingers=2), "iin", "iin", "vss", "vss"),
        "M2": (n(2000, 1000, fingers=2, multiplier=2), "iout", "iin", "vss", "vss"),
    }
    return _Rows(_block("current_mirror", devices), "M2 M1 M2\ntap vss")


def _strongarm(n: _Kind, p: _Kind) -> _Rows:
    """A StrongARM-style clocked comparator of the test's own, with the
    internal nodes' reset switches in a row of their own and sizes per PDK
    (on sky130A two input multipliers, a 1 um NMOS latch and a tail of two
    4 um fingers)."""
    gf180 = n.core.pdk.name == "gf180mcuD"
    input_ = n(2000, 500, multiplier=6) if gf180 else n(2000, 300, multiplier=2)
    tail = n(2000, fingers=2) if gf180 else n(4000, fingers=2)
    latch_n, latch_p, reset = n(1000), p(2000 if gf180 else 1000), p(1000)
    devices = {
        "M0": (tail, "tail", "clk", "vss", "vss"),
        "M1": (input_, "x", "inp", "tail", "vss"),
        "M2": (input_, "y", "inn", "tail", "vss"),
        "M3": (latch_n, "outn", "outp", "x", "vss"),
        "M4": (latch_n, "outp", "outn", "y", "vss"),
        "M5": (latch_p, "outn", "outp", "vdd", "vdd"),
        "M6": (latch_p, "outp", "outn", "vdd", "vdd"),
        "M7": (reset, "outn", "clk", "vdd", "vdd"),
        "M8": (reset, "outp", "clk", "vdd", "vdd"),
        "M9": (reset, "x", "clk", "vdd", "vdd"),
        "M10": (reset, "y", "clk", "vdd", "vdd"),
    }
    picture = "tap vdd\nM7 M5 | M6 M8\nM9 | M10\nM3 | M4\nM1 | M2\nM0 | M0\ntap vss"
    pairs = (("M1", "M2"), ("M3", "M4"), ("M5", "M6"), ("M7", "M8"), ("M9", "M10"))
    block = _block("strongarm", devices, ("x", "y", "tail"), pairs=pairs)
    return _Rows(block, picture)


# --- Via stacks, and wires between blocks ----------------------------------


_STAGE_PORTS = [inp("a"), out("y"), supply("vdd"), ground("vss")]


def _inverter(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    n, pmos = _Kind(pdk, nmos=True), _Kind(pdk, nmos=False)
    width = units.length_nm(p)
    netlist.add("MP", pmos(2 * width), d="y", g="a", s="vdd", b="vdd")
    netlist.add("MN", n(width), d="y", g="a", s="vss", b="vss")


@generator(parameters=units_pb2.Length, ports=_STAGE_PORTS)
def stage(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """An inverter whose NMOS is `p` wide."""
    _inverter(p, pdk, netlist)


@layout(schematic=stage)
def stage_layout(p: units_pb2.Length, layout: Layout) -> None:
    """The inverter, routed from its graph kept as text
    (`inverter_case.draw_inverter`): its input's and output's pins at the
    top edge, and its supplies' from the bottom edge to the top."""
    inverter_case.draw_inverter(layout)


@generator(parameters=NoParameters, ports=_STAGE_PORTS)
def chain(p: NoParameters, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """Two stages, one driving the other."""
    block = stage(units.um(1), pdk)
    netlist.add("X1", block, a="a", y="mid", vdd="vdd", vss="vss")
    netlist.add("X2", block, a="mid", y="y", vdd="vdd", vss="vss")


@layout(schematic=chain)
def chain_layout(p: NoParameters, layout: Layout) -> None:
    """The stages side by side, their wells apart, joined by "m4" wires."""
    x1 = layout.instance("X1")
    x2 = layout.instance("X2")
    x2.place(left=x1.bbox.x1 + layout.tech.space("nwell"), bottom=x1.bbox.y0)
    for net in ("a", "mid", "y", "vdd", "vss"):
        layout.connect(net)


# A stage whose parent joins its input at its bottom edge and its output
# at its top, as one stage of a chain drives the next beside it.
_EDGE_PORTS = [
    inp("a", edge="bottom"),
    out("y", edge="top"),
    supply("vdd"),
    ground("vss"),
]


@generator(parameters=units_pb2.Length, ports=_EDGE_PORTS)
def edged(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """The inverter, joined at its bottom and top edges."""
    _inverter(p, pdk, netlist)


@layout(schematic=edged)
def edged_layout(p: units_pb2.Length, layout: Layout) -> None:
    """The inverter, routed from `inverter_case.draw_stage`: its input's pin
    from the gates down to the bottom edge, its output's the whole of its
    column, from the NMOS's drain up to the top edge (`@y↕`)."""
    inverter_case.draw_stage(layout)


@generator(parameters=NoParameters, ports=_STAGE_PORTS)
def stages(p: NoParameters, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """Two stages, one driving the other, joined at their edges."""
    block = edged(units.um(1), pdk)
    netlist.add("X1", block, a="a", y="mid", vdd="vdd", vss="vss")
    netlist.add("X2", block, a="mid", y="y", vdd="vdd", vss="vss")


@layout(schematic=stages)
def stages_layout(p: NoParameters, layout: Layout) -> None:
    """The stages side by side, their wells apart, joined by "m4" wires:
    `mid`'s across the first's output's pin and the second's input's, which
    overlap only as the first's runs from its NMOS's drain, below the
    second's gates."""
    x1 = layout.instance("X1")
    x2 = layout.instance("X2")
    x2.place(left=x1.bbox.x1 + layout.tech.space("nwell"), bottom=x1.bbox.y0)
    for net in ("a", "mid", "y", "vdd", "vss"):
        layout.connect(net)


@generator(parameters=NoParameters, ports=_STAGE_PORTS)
def vias(p: NoParameters, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """A stage, whose parent draws via stacks to its pins (`vias_layout`)."""
    netlist.add("X1", stage(units.um(1), pdk), a="a", y="y", vdd="vdd", vss="vss")


@layout(schematic=stage)
def railed_stage_layout(p: units_pb2.Length, layout: Layout) -> None:
    """`stage_layout`'s, leaving m1 open too, where `vias_layout` draws
    the stage's ground rail out across its edge."""
    layout.leave_open("m1", why="its parent draws its ground rail out across its edge")
    inverter_case.draw_inverter(layout)


@layout(schematic=vias)
def vias_layout(p: NoParameters, layout: Layout) -> None:
    """The stage, with via stacks up to "m5" from its ground rail's "m1",
    drawn out beside it, and from its output's "m3" pin, drawn up above it,
    whose top pads are their nets' pins; its input's and its supply's pins
    are joined by `Layout.connect`. The stacks are the parent's, outside
    the stage, whose picture takes its rails and columns to its edges."""
    x1 = layout.instance("X1")
    box = x1.bbox
    rail = max(
        (
            x1.transform.rect(s.rect)
            for s in x1.cell.shapes
            if s.layer == "m1" and s.net == "vss"
        ),
        key=lambda r: r.width,
    )
    # A stack beside the stage, on its rail drawn out to it.
    x = box.x1 + 3000
    layout.add("m1", Rect(rail.x0, rail.y0, x + 500, rail.y1), "vss")
    layout.via("vss", x, rail.cy, "m1", "m5")
    # A stack above the output's pin, on its column drawn up to it.
    (column,) = [pin.rect for pin in x1.pins("y") if pin.layer == "m3"]
    layout.add("m3", Rect(column.x0, column.y0, column.x1, column.y1 + 2500), "y")
    layout.via("y", column.cx, column.y1 + 2000, "m3", "m5")
    width = layout.tech.width("m5")
    for net in ("vss", "y"):
        pad = max(
            (s.rect for s in layout.cell.shapes if s.layer == "m5" and s.net == net),
            key=lambda r: r.area,
        )
        layout.pin(net, "m5", Rect.centered(pad.cx, pad.cy, width, width))
    for net in ("a", "vdd"):
        layout.connect(net)


# --- Running the cases -----------------------------------------------------


# Cases of one polarity, each checked with NMOS ("<name>_n") and PMOS
# ("<name>_p"), and cases of both.
_ONE: dict[str, Callable[[_Kind], _Rows]] = {
    "fingers": _fingers,
    "widths": _widths,
    "lengths": _lengths,
    "multipliers": _multipliers,
    "interdigitated": _interdigitated,
    "symmetric": _symmetric,
    "unalike": _unalike,
    "mixed": _mixed,
    "marked": _marked,
    "gap": _gap,
    "no_twins": _no_twins,
    "dummies_at_bulk": _dummies_at_bulk,
    "dummies_at_net": _dummies_at_net,
    "dummies_unmirrored": _dummies_unmirrored,
    "dummies_one_finger": _dummies_one_finger,
    "dummies_one_finger_pair": _dummies_one_finger_pair,
    "contact_rows": _contact_rows,
    "short_contact_rows": _short_contact_rows,
    "narrow_array_contact_rows": _narrow_array_contact_rows,
    "butted": _butted,
    "butted_runs": _butted_runs,
    "ringed": _ringed,
    "ringed_pair": _ringed_pair,
    "ringed_turned": _ringed_turned,
    "ringed_butted": _ringed_butted,
    "ringed_arrays": _ringed_arrays,
    "ringed_dummies": _ringed_dummies,
    "ringed_spans": _ringed_spans,
}
# The guard rings' cases of one polarity.
_RINGS = (
    "ringed",
    "ringed_pair",
    "ringed_turned",
    "ringed_butted",
    "ringed_arrays",
    "ringed_dummies",
    "ringed_spans",
)
_BOTH: dict[str, Callable[[_Kind, _Kind], _Rows]] = {
    "stack": _stack,
    "taps_between": _taps_between,
    "tied": _tied,
    "butted_beside": _butted_beside,
    "rings_beside": _rings_beside,
    "latch": _latch,
    "latch_below_resets": _latch_below_resets,
    "latch_in_a_row": _latch_in_a_row,
    "quad": _quad,
    "mirror_load": _mirror_load,
    "cascode": _cascode,
    "diodes": _diodes,
    "current_mirror": _current_mirror,
    "strongarm": _strongarm,
}


def _cases(pdk: pdk_lib.Pdk) -> dict[str, Callable[[], _Case]]:
    """Every case, by name: a function that makes its block and layout."""
    n, p = _Kind(pdk, nmos=True), _Kind(pdk, nmos=False)

    def rows(make: Callable[[], _Rows]) -> Callable[[], _Case]:
        def lay_out() -> _Case:
            case = make()
            cell, native = _placed(case, pdk)
            problems = _unfinished(case, pdk, cell, native)
            return _Case(case.block, cell, problems=tuple(problems))

        return lay_out

    def stacked() -> _Case:
        cell = child_cells.draw(
            vias_layout, NoParameters(), pdk, [railed_stage_layout]
        ).cell
        return _Case(vias(NoParameters(), pdk), cell, routed=True)

    def chained() -> _Case:
        cell = child_cells.draw(chain_layout, NoParameters(), pdk, [stage_layout]).cell
        return _Case(chain(NoParameters(), pdk), cell, routed=True)

    def staged() -> _Case:
        cell = child_cells.draw(stages_layout, NoParameters(), pdk, [edged_layout]).cell
        return _Case(stages(NoParameters(), pdk), cell, routed=True)

    cases: dict[str, Callable[[], _Case]] = {}
    for name, one in _ONE.items():
        for t in (n, p):
            cases[f"{name}_{t.name}"] = rows(functools.partial(one, t))
    for name, both in _BOTH.items():
        cases[name] = rows(functools.partial(both, n, p))

    def framed() -> _Case:
        case = _framed(n, p)
        cell, native = _framed_layout(case, pdk)
        problems = _unfinished(case, pdk, cell, native)
        self_rings = [r.name for r in native.rings]
        if self_rings != ["nring", "pring"]:
            problems.append(f"the frames' rings are {self_rings}")
        return _Case(case.block, cell, problems=tuple(problems))

    cases["rings_in_frames"] = framed
    cases["vias"] = stacked
    cases["chain"] = chained
    cases["stages"] = staged
    return cases


# The cases whose rows sky130A's 6 um refuses, 7.03 and 7.14 um from their
# taps, which draw it at Magic's 15 um, which its DRC checks; every other
# case draws at the descriptor's (decisions/rows.md, "A fixture of
# Ledare's whose subject isn't the tap distance ...").
AT_15_UM = frozenset({"cascode", "strongarm"})


def case_pdk(name: str, case: str) -> pdk_lib.Pdk:
    """PDK `name` as case `case` draws it."""
    return fixture_pdk(name) if case in AT_15_UM else pdk_lib.load(name)


def _drawn_cases(name: str) -> dict[str, tuple[pdk_lib.Pdk, Callable[[], _Case]]]:
    """Every case on PDK `name`, by name, with the PDK that it draws."""
    descriptor, fifteen = _cases(pdk_lib.load(name)), _cases(fixture_pdk(name))
    return {
        case: (
            case_pdk(name, case),
            (fifteen if case in AT_15_UM else descriptor)[case],
        )
        for case in descriptor
    }


# The rule of "m1"'s least area, by its name in the PDKs' DRC decks
# (SKY130's met1.6 in Magic's deck, m1.6 in KLayout's; GF180MCU's M1.3),
# which the "m1" of a contact that nothing is routed to breaks: routing
# lands on it with a pad of that area at least. The decks report a rule's
# count, not where, so `_unfinished` checks that every "m1" below the
# least area is a contact's, and nothing else of "m1" is exempt (not
# SKY130's least area of holes, met1.7).
_UNLANDED = re.compile(r"\b(met1\.6|m1\.6|M1\.3)\b")


@dataclass
class _Result:
    """A case's layout and what DRC and, if it is routed, LVS said of it,
    or why it has no layout."""

    error: str = ""
    cell: Cell | None = None
    drc: verification_pb2.DrcReport | None = None
    lvs: verification_pb2.LvsReport | None = None
    routed: bool = False
    problems: tuple[str, ...] = ()

    def broken(self) -> list[verification_pb2.DrcRule]:
        """The DRC rules that the layout breaks: of an unrouted one, those
        but "m1"'s least area (`_UNLANDED`)."""
        if self.drc is None:
            return []
        return [
            rule
            for rule in self.drc.rules
            if rule.violations
            and (self.routed or not _UNLANDED.search(rule.description))
        ]


def _check(
    pdk: pdk_lib.Pdk,
    name: str,
    make: Callable[[], _Case],
    workdir: Path,
    outputs: Path,
) -> _Result:
    """Lays out case `name` and runs DRC on it in `workdir`, and LVS if it
    is routed, with its GDS, and the tools' reports if it fails, in
    `outputs`."""
    try:
        case = make()
    except LayoutError as error:
        return _Result(error=str(error))
    block, cell = case.block, case.cell
    workdir.mkdir(parents=True)
    path = workdir / f"{name}.gds"
    gds.write(cell, Tech(pdk), path)
    shutil.copy(path, outputs)
    magic = _runfile(MAGIC)
    drc = drc_check.drc_report(pdk, path, workdir / "drc")
    result = _Result(cell=cell, drc=drc, routed=case.routed, problems=case.problems)
    if case.routed:
        spice = workdir / "schematic.spice"
        drawn = dummies.by_module(cell)
        spice.write_text(dummies.netlist(block.package, drawn, pdk.descriptor))
        result.lvs = lvs_check.lvs_report(
            magic, _runfile(NETGEN), pdk, path, spice, workdir / "lvs"
        )
    lvs = result.lvs
    if result.broken() or (lvs and not (lvs.netlists_match and lvs.properties_match)):
        shutil.copytree(workdir, outputs / name, ignore=shutil.ignore_patterns("*.gds"))
    return result


class RowsCheckTest(unittest.TestCase):
    pool: ThreadPoolExecutor
    results: dict[str, Future[_Result]]

    @classmethod
    def setUpClass(cls) -> None:
        workdir = Path(tempfile.mkdtemp())
        outputs = Path(
            os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR") or tempfile.mkdtemp()
        )
        cls.pool = ThreadPoolExecutor(_WORKERS)
        cls.results = {
            name: cls.pool.submit(_check, pdk, name, make, workdir / name, outputs)
            for name, (pdk, make) in _drawn_cases(PDK).items()
        }

    @classmethod
    def tearDownClass(cls) -> None:
        cls.pool.shutdown(cancel_futures=True)

    def _passes(self, *names: str) -> None:
        """Cases `names` lay out, without DRC violations (but of "m1"'s
        least area, if they are unrouted), and those that are routed match
        their schematics."""
        for name in names:
            with self.subTest(name):
                result = self.results[name].result()
                if result.error:
                    self.fail(f"{name} can't be laid out: {result.error}")
                self.assertEqual(result.problems, (), name)
                assert result.drc is not None
                # The GDS and the tools' reports are in the test's outputs.
                broken = result.broken()
                rules = "; ".join(
                    f"{rule.violations} x {rule.description}" for rule in broken
                )
                self.assertFalse(broken, f"{name} fails DRC on {PDK}: {rules}")
                lvs = result.lvs
                if lvs is not None:
                    self.assertTrue(
                        lvs.netlists_match and lvs.properties_match,
                        f"{name} fails LVS on {PDK}: {lvs.result}",
                    )

    def test_rings(self) -> None:
        self._passes(
            *(f"{case}_{t}" for case in _RINGS for t in ("n", "p")),
            "rings_beside",
            "rings_in_frames",
        )

    def test_fingers(self) -> None:
        self._passes("fingers_n", "fingers_p")

    def test_widths(self) -> None:
        self._passes("widths_n", "widths_p")

    def test_lengths(self) -> None:
        self._passes("lengths_n", "lengths_p")

    def test_multipliers(self) -> None:
        self._passes("multipliers_n", "multipliers_p")

    def test_interdigitated(self) -> None:
        self._passes("interdigitated_n", "interdigitated_p")

    def test_symmetric(self) -> None:
        self._passes(
            "symmetric_n",
            "symmetric_p",
            "unalike_n",
            "unalike_p",
            "gap_n",
            "gap_p",
            "no_twins_n",
            "no_twins_p",
        )

    def test_dummies_at_the_rows_ends(self) -> None:
        """Dummy fingers at the ends of rows that end on their bulk, tied
        where they are, of rows that end on other nets, whose gates are a
        terminal on the bulk, and of rows that end on one at one end and on
        another net at the other, beside end fingers of one finger, with
        mirror images or without."""
        self._passes(
            "dummies_at_bulk_n",
            "dummies_at_bulk_p",
            "dummies_at_net_n",
            "dummies_at_net_p",
            "dummies_unmirrored_n",
            "dummies_unmirrored_p",
            "dummies_one_finger_n",
            "dummies_one_finger_p",
            "dummies_one_finger_pair_n",
            "dummies_one_finger_pair_p",
        )

    def test_taps_of_rows_of_contacts(self) -> None:
        """Taps of two, three and four rows of contacts, four on a tap of as
        many columns, which GF180MCU's CO.2b spaces as an array, taps of
        two and three rows too short for an array, beside a transistor's
        heads and its sources and drains, and taps of four rows with room
        for an array's columns at the contacts' space alone."""
        self._passes(
            "contact_rows_n",
            "contact_rows_p",
            "short_contact_rows_n",
            "short_contact_rows_p",
            "narrow_array_contact_rows_n",
            "narrow_array_contact_rows_p",
        )

    def test_butted_taps(self) -> None:
        """Rows' outer ends butted to taps of the other implant, turned up
        and down, mirrored, and with dummies, of the narrowest fingers that
        take one too, and beside a row of the other polarity."""
        self._passes(
            "butted_n", "butted_p", "butted_runs_n", "butted_runs_p", "butted_beside"
        )

    def test_mixed_widths_and_lengths(self) -> None:
        self._passes("mixed_n", "mixed_p")

    def test_marks_between_neighbours(self) -> None:
        self._passes("marked_n", "marked_p")

    def test_rows_of_both_polarities(self) -> None:
        self._passes(
            "stack",
            "taps_between",
            "latch",
            "latch_below_resets",
            "latch_in_a_row",
            "diodes",
        )

    def test_a_substrate_tie_beside_a_well(self) -> None:
        self._passes("tied")

    def test_blocks(self) -> None:
        self._passes("current_mirror", "strongarm", "quad", "mirror_load", "cascode")

    def test_via_stacks(self) -> None:
        self._passes("vias")

    def test_wires_between_blocks(self) -> None:
        self._passes("chain")

    def test_wires_between_whole_columns(self) -> None:
        """A stage's output's pin, a column marked ↕ from its NMOS's drain
        to the top edge, overlaps the next stage's input's, from the bottom
        edge to its gates, so that one "m4" wire joins them."""
        self._passes("stages")

    def test_nitride_poly_cuts_are_apart(self) -> None:
        """SKY130's npc, which Magic's DRC ignores, is merged or apart
        (npc.2), also where mirrored halves of a row meet."""
        tech = Tech(pdk_lib.load(PDK))
        if not tech.has("npc"):
            self.skipTest(f"{PDK} has no nitride poly cut")
        space = tech.space("npc")
        for name, future in self.results.items():
            cell = future.result().cell
            if cell is None:
                continue
            cuts = [s.rect for _, s in cell.flat() if s.layer == "npc"]
            for k, a in enumerate(cuts):
                for b in cuts[k + 1 :]:
                    if not a.touches(b):
                        self.assertGreaterEqual(
                            a.distance(b), space, f"{name}: npc at {a} and {b}"
                        )


if __name__ == "__main__":
    PDK, MAGIC, NETGEN = sys.argv[1:4]
    del sys.argv[1:4]
    unittest.main()
