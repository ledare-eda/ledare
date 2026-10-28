"""Tests that rows of transistors, via stacks and wires between blocks pass
DRC and LVS on a PDK, over the range of devices that blocks use, and that
mirror images in rows get the same parasitics.

Each case is a block laid out on its own and checked with the PDK's DRC
deck and with LVS against its schematic, and, if it has symmetric or
mirrored pairs, extracted and compared with its mirror image, as blocks'
layout and symmetry tests do, unless its mirrored halves are drawn unalike
on purpose; a case with dummies at its rows' ends is extracted all the
same, so that the extraction's names are checked against the dummies
that its cell reports. The cases run in parallel; their GDS files are in the
test's outputs, and the tools' reports too for a case that fails.

Usage: rows_check_test.py <pdk> <magic rlocation> <netgen rlocation>
       <strmrun rlocation>
"""

from __future__ import annotations

import dataclasses
import functools
import os
import shutil
import sys
import tempfile
import unittest
from collections.abc import Callable, Mapping, Sequence
from concurrent.futures import Future, ThreadPoolExecutor
from dataclasses import dataclass
from pathlib import Path
from typing import Literal, cast

from python.runfiles import runfiles

from ic.ledare import units, units_pb2
from ic.ledare.circuit import symmetry
from ic.ledare.layout import check, dummies, eda, gds, mirror, mos, verification_pb2
from ic.ledare.layout import rows as rows_lib
from ic.ledare.layout.cell import Cell
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import (
    Columns,
    Group,
    Item,
    Layout,
    LayoutError,
    PartialRow,
    Stack,
    crossing,
    layout,
    tap,
)
from ic.ledare.layout.rows import testing
from ic.ledare.layout.rows.plan import Spacing, stack
from ic.ledare.layout.tech import Tech
from ic.ledare.parameters_pb2 import NoParameters
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic import parts
from ic.ledare.schematic.intents import (
    Mirrored,
    ParasiticSymmetry,
    Symmetric,
    precise_match,
)
from ic.ledare.schematic.schematic import (
    Block,
    Edge,
    Netlist,
    PortSpec,
    generator,
    ground,
    inout,
    inp,
    out,
    supply,
)

PDK = ""
MAGIC = ""
NETGEN = ""
STRMRUN = ""

# Cases checked at once. Each runs Magic, netgen and KLayout, one after the
# other.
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
        # The narrowest fingers that take a contact.
        self.narrow = max(self.core.min_width_nm, d.contact + 2 * d.diff_ends)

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
    edges: Mapping[str, Edge] | None = None,
    precise: tuple[str, ...] = (),
) -> Block:
    """A block of `devices`, whose nets are all ports except `internal`:
    "vdd" a supply, "vss" ground, and a parent joins those in `edges` at the
    cell's top or bottom edge; with symmetric `pairs` and `mirrored`
    pairs, and the devices `precise`, if any, a precise matched group."""
    netlist = Netlist()
    nets: set[str] = set()
    for device, (mosfet, d, g, s, b) in devices.items():
        netlist.add(device, mosfet, d=d, g=g, s=s, b=b)
        nets |= {d, g, s, b}
    for a, b in pairs:
        netlist.add_intents(Symmetric((a, b)), ParasiticSymmetry())
    for a, b in mirrored:
        netlist.add_intents(Mirrored((a, b)), ParasiticSymmetry())
    if precise:
        netlist.add_intents(*precise_match(precise))
    ports: list[PortSpec] = []
    for net in sorted(nets - set(internal)):
        edge = (edges or {}).get(net)
        if net == "vdd":
            ports.append(supply(net, edge=edge))
        elif net == "vss":
            ports.append(ground(net, edge=edge))
        else:
            ports.append(inout(net, edge=edge))
    return netlist.build(name, ports)


@dataclass(frozen=True)
class _Rows:
    """A block to lay out as a picture of rows, or as the picture's plan
    changed by `edit`, or as the picture's rows with crossings' places
    among them: `places`, each the index among the rows where a
    `crossing(...)` of a net stands, those at one index in the order
    given; with `dummies` at the ends of some rows, each the index of
    a row of the picture and its dummies (`Transistors.dummies`); and with
    some rows in `groups`, each a name, the first and the last of the
    picture's rows that it holds and its columns, a group inside another
    where its rows are among the other's. If it has
    symmetric or mirrored pairs, its parasitics are compared with their
    mirror images', as a block's symmetry test compares them, unless
    `asymmetric` says why its layout gives them different ones on
    purpose."""

    block: Block
    picture: str
    asymmetric: str = ""
    edit: Callable[[Stack], Stack] | None = None
    places: tuple[tuple[int, str], ...] = ()
    dummies: tuple[tuple[int, int], ...] = ()
    groups: tuple[tuple[str, int, int, Columns], ...] = ()
    shields: tuple[tuple[str, str], ...] = ()
    spacings: tuple[Spacing, ...] = ()


def _in_groups(
    rows: Sequence[Item],
    groups: Sequence[tuple[str, int, int, Columns]],
    first: int = 0,
) -> list[Item]:
    """`rows`, the picture's from its row `first` on, with each of `groups`
    around its rows: the one that holds the most around those that hold
    fewer, from the same row."""
    items: list[Item] = []
    k = 0
    while k < len(rows):
        here = [g for g in groups if g[1] == first + k]
        if not here:
            items.append(rows[k])
            k += 1
            continue
        outer = max(here, key=lambda g: g[2])
        name, a, b, columns = outer
        inner = [g for g in groups if g != outer and a <= g[1] and g[2] <= b]
        held = _in_groups(rows[k : k + b - a + 1], inner, a)
        rows_held = cast("tuple[PartialRow, ...]", tuple(held))
        items.append(Group(name, rows_held, extent="shared", columns=columns))
        k += b - a + 1
    return items


@dataclass(frozen=True)
class _Case:
    """A case's block and layout, whether its parasitics are compared with
    their mirror images', and whether it is extracted even if they aren't,
    which checks that the extraction names its nets and devices as its
    schematic and the dummies that its cell reports do (`names.check`), as
    every compared case's is."""

    block: Block
    cell: Cell
    compared: bool = False
    extracted: bool = False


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
    head (on gate b) between its groups; and MA's and MB's tracks below,
    mirror images too close to share a height, with MC's strap on o2 rising
    to its track between theirs. The circuit isn't symmetric, so the pairs
    are mirrored ones."""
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
    internal = ("o1", "o2", "u")
    mirrored = (("M7", "M8"), ("MA", "MB"))
    block = _block(f"unalike_{t.name}", devices, internal=internal, mirrored=mirrored)
    return _Rows(block, picture, asymmetric="its halves are drawn unalike")


def _no_twins(t: _Kind) -> _Rows:
    """Mirrored rows whose left transistors' drains are x where the right
    ones' are y and z, so that x would mirror to both: none of the three
    has a twin, and their columns go where their terminals are, but their
    tracks are their own mirror images, beyond p's and q's. M5 and M6, on
    x and y, keep x's drains apart, so that the halves share diffusion
    alike."""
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


def _gap(t: _Kind) -> _Rows:
    """A mirrored row whose left half is, from the axis outwards, M1, M3's
    four multipliers and M5, and whose right half their images: M1's and
    M5's drains are x where M2's and M6's are z and y, so that none of the
    three has a twin, and x's terminals are at both ends of p's track where
    z's and y's are at the two ends of q's. The lost nets' tracks are their
    own mirror images, beyond p's and q's, so that those have the same
    beside them on both sides, and the halves' parasitics don't differ
    (0.000 of the tolerance). With the tracks beyond them but only as far
    as their terminals reach, x's covered p's and nothing covered q's, and
    their capacitances to the bulk differed by 3.5 and 4.3 times the
    tolerance on SKY130 and GF180MCU with NMOS, and to the substrate and
    the n-well by 3.7 and 4.5 with PMOS; where their terminals were, by up
    to 2.0 and 2.0, and 1.9 and 1.8. M1's gate is p and M2's q, so that
    the circuit isn't symmetric, and the pairs are mirrored ones."""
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
    internal = ("p", "q", "x", "y", "z")
    block = _block(f"gap_{t.name}", devices, internal=internal, mirrored=mirrored)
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


def _dummies_at_bulk(t: _Kind) -> _Rows:
    """Dummies at the ends of mirrored rows that end on their bulk: all
    their terminals on it, tied where they are, so that nothing is routed
    to them. A device that is its own image, its sources on the bulk at the
    row's ends, with a dummy at each, and a pair whose halves share the
    bulk across the axis, with two at each end."""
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
    gates on the bulk, which routing joins to its rail or track. A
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
    gates are routed to the bulk, and one whose devices' sources are the
    bulk at both ends, with one at each, tied where they are."""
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
    where their gates are routed to the bulk, with one and two at each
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
    gate routed to the bulk: on sky130A, 390 nm from the end finger, whose
    head reaches past its gate as the dummy's does."""
    b = t.bulk
    devices = {
        "M1": (t(1000), "x1", "h", b, b),
        "M2": (t(1000), "x2", "h", b, b),
    }
    picture = f"tap {b}\nM1 | M2\ntap {b}"
    block = _block(f"dummies_one_finger_pair_{t.name}", devices, pairs=(("M1", "M2"),))
    return _Rows(block, picture, dummies=((1, 1),))


# --- Cases of both polarities ----------------------------------------------


def _stack(n: _Kind, p: _Kind) -> _Rows:
    """Rows of each polarity, with taps above, below and between them, and
    nets on many rows (clk, o1), whose columns cross many channels."""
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


def _taps_between(n: _Kind, p: _Kind) -> _Rows:
    """The taps between the rows, back to back, as in standard cells turned
    inside out: the well ends at its tap, next to the substrate's."""
    devices = {
        "MP": (p(2000, fingers=2), "y", "a", "vdd", "vdd"),
        "MN": (n(1000, fingers=2), "y", "a", "vss", "vss"),
    }
    return _Rows(_block("taps_between", devices), testing.TAPS_BETWEEN)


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


def _latch_two_tracks(n: _Kind, p: _Kind) -> _Rows:
    """The latch's outputs on two tracks, with unequal supply coupling."""
    return dataclasses.replace(
        _latch(n, p),
        edit=lambda plan: plan.crossing("q", style="two_tracks"),
        asymmetric="one track per output puts them at different distances from the supplies",
    )


def _quad_mixed_tracks(n: _Kind, p: _Kind) -> _Rows:
    """Two-track inputs between a clear quad's rows, four-track outputs
    above the rows, and both columns of each input pinned."""
    return dataclasses.replace(
        _quad(n, p),
        edit=lambda plan: plan.crossing(
            "i1", style="two_tracks", pins="both", channel=3
        )._group_indices("quad", 2, 3, columns="clear"),
        asymmetric="the inputs cross on one track each between the quad's rows",
    )


def _latch_in_a_row(n: _Kind, p: _Kind) -> _Rows:
    """A cross-coupled pair with its outputs' transistors in one row: q and
    qb are on one side only in the channel above it, where they cross."""
    devices = {
        "M1": (n(1000), "q", "qb", "vss", "vss"),
        "M2": (n(1000), "qb", "q", "vss", "vss"),
        "M3": (n(1000), "o1", "q", "vss", "vss"),
        "M4": (n(1000), "o2", "qb", "vss", "vss"),
    }
    pairs = (("M1", "M2"), ("M3", "M4"))
    block = _block("latch_in_a_row", devices, internal=("q", "qb"), pairs=pairs)
    return _Rows(block, testing.LATCH_IN_A_ROW)


def _quad(n: _Kind, p: _Kind) -> _Rows:
    """A cross-coupled quad: a differential pair whose devices are each on
    both sides of the axis, with its loads, so that two pairs of nets, its
    gates and its drains, cross the axis above the rows."""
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


def _quad_at_edges(n: _Kind, p: _Kind) -> _Rows:
    """The quad, whose parent joins its inputs and bias at the bottom edge
    and its outputs at the top: the inputs' pins reach the bottom from the
    quad's gates, the bias's from the tail's, and both columns of each
    output are pins, reaching the top from the quad's drains."""
    quad = _quad(n, p)
    edges: dict[str, Literal["top", "bottom"]] = {
        "i1": "bottom",
        "i2": "bottom",
        "bias": "bottom",
    }
    edges.update({"o1": "top", "o2": "top"})
    pair = n(1000, fingers=2, multiplier=4)
    devices = {
        "M0": (n(1000, fingers=2), "t", "bias", "vss", "vss"),
        "M1": (pair, "o1", "i1", "t", "vss"),
        "M2": (pair, "o2", "i2", "t", "vss"),
        "M3": (p(1000), "o1", "b", "vdd", "vdd"),
        "M4": (p(1000), "o2", "b", "vdd", "vdd"),
    }
    pairs = (("M1", "M2"), ("M3", "M4"))
    block = _block("quad_at_edges", devices, ("t",), pairs, edges=edges)

    def edit(plan: Stack) -> Stack:
        for net, edge in edges.items():
            plan = plan.port(net, reach=edge)
        return plan.crossing("o1", pins="both")

    return _Rows(block, quad.picture, edit=edit)


def _quad_block(n: _Kind, p: _Kind, name: str) -> Block:
    """`_quad`'s block, named `name`."""
    pair = n(1000, fingers=2, multiplier=4)
    devices = {
        "M0": (n(1000, fingers=2), "t", "bias", "vss", "vss"),
        "M1": (pair, "o1", "i1", "t", "vss"),
        "M2": (pair, "o2", "i2", "t", "vss"),
        "M3": (p(1000), "o1", "b", "vdd", "vdd"),
        "M4": (p(1000), "o2", "b", "vdd", "vdd"),
    }
    return _block(name, devices, internal=("t",), pairs=(("M1", "M2"), ("M3", "M4")))


def _quad_crossing_between(n: _Kind, p: _Kind) -> _Rows:
    """The quad, its inputs crossing between its rows, where the straps of
    the upper row pass the crossing, and its outputs above the rows."""
    block = _quad_block(n, p, "quad_crossing_between")
    return _Rows(block, _quad(n, p).picture, places=((3, "i1"),))


def _quad_crossing_beside(n: _Kind, p: _Kind) -> _Rows:
    """The quad, both of its pairs crossing next to its rows: the inputs
    between them, as an edit of the generator's plan, and the outputs
    between the quad and the loads above it, which their drains join."""
    block = _quad_block(n, p, "quad_crossing_beside")

    def edit(plan: Stack) -> Stack:
        return plan.crossing("i1", channel=3).crossing("o1", channel=2)

    return _Rows(block, _quad(n, p).picture, edit=edit)


def _quad_crossing_below_tail(n: _Kind, p: _Kind) -> _Rows:
    """The quad, its inputs crossing between its tail and the ground's tap
    row, where the tail's straps to the tap's rail, at the axis among
    them, pass the crossing."""
    block = _quad_block(n, p, "quad_crossing_below_tail")
    return _Rows(block, _quad(n, p).picture, places=((5, "i1"),))


def _quad_crossings_together(n: _Kind, p: _Kind) -> _Rows:
    """The quad, both of its pairs crossing between its rows, in one
    channel: the outputs' crossing above the inputs', as their places
    stand."""
    block = _quad_block(n, p, "quad_crossings_together")
    return _Rows(block, _quad(n, p).picture, places=((3, "o1"), (3, "i1")))


def _pair_kept_clear(n: _Kind, p: _Kind) -> _Rows:
    """A precise pair, M1 and M2, in a row of its own whose columns are
    clear, in a group with its loads above it that shares: the loads'
    gates' column, b, a port's pin over the cell's height that would be on
    the axis between the pair's halves, and the bias's and the supply's,
    stand beside the pair's diffusion; its own (its gates', its drains',
    its tail's and the substrate's) may cross it."""
    pair = n(1000, fingers=2, multiplier=4)
    devices = {
        "M0": (n(1000, fingers=2), "t", "bias", "vss", "vss"),
        "M1": (pair, "o1", "i1", "t", "vss"),
        "M2": (pair, "o2", "i2", "t", "vss"),
        "M3": (p(1000), "o1", "b", "vdd", "vdd"),
        "M4": (p(1000), "o2", "b", "vdd", "vdd"),
    }
    pairs = (("M1", "M2"), ("M3", "M4"))
    block = _block(
        "pair_kept_clear", devices, internal=("t",), pairs=pairs, precise=("M1", "M2")
    )
    picture = "tap vdd\nM3 | M4\nM1 | M2\nM0 | M0\ntap vss"
    groups: tuple[tuple[str, int, int, Columns], ...] = (
        ("core", 1, 2, "any"),
        ("pair", 2, 2, "clear"),
    )
    return _Rows(block, picture, groups=groups)


def _quad_kept_clear(n: _Kind, p: _Kind) -> _Rows:
    """The quad, its two rows in a group whose columns are clear: the
    loads' gates' column, b, and the bias's and the supply's stand beside
    it, and its own cross it, the inputs' over each other's gates."""
    block = _quad_block(n, p, "quad_kept_clear")
    groups: tuple[tuple[str, int, int, Columns], ...] = (("quad", 2, 3, "clear"),)
    return _Rows(block, _quad(n, p).picture, groups=groups)


def _strongarm_kept_clear(n: _Kind, p: _Kind) -> _Rows:
    """`_strongarm`, its input pair's row in a group whose columns are
    clear: on gf180mcuD the clock's column, which joins the tail to the
    reset switches across the pair on the axis, and the supply's pins
    stand beside it; on sky130A, at the earlier sizes, they stand beside
    it already, and the group moves no column off it."""
    return _strongarm(n, p, "strongarm_kept_clear", (("pair", 4, 4, "clear"),))


def _latch_with_both_pins(n: _Kind, p: _Kind) -> _Rows:
    """The latch with both columns of each output pins, over the cell's
    height, as before one pin per crossing net."""
    latch = _latch(n, p)
    block = _block(
        "latch_with_both_pins",
        {
            "M1": (n(1000), "q", "qb", "vss", "vss"),
            "M2": (n(1000), "qb", "q", "vss", "vss"),
            "M3": (p(2000), "q", "qb", "vdd", "vdd"),
            "M4": (p(2000), "qb", "q", "vdd", "vdd"),
        },
        pairs=(("M1", "M2"), ("M3", "M4")),
    )
    return _Rows(
        block, latch.picture, edit=lambda plan: plan.crossing("q", pins="both")
    )


def _latch_below_resets(n: _Kind, p: _Kind) -> _Rows:
    """A latch with its resets on top, a row of transistors: the clock's
    track, which crosses the axis, is just below where q and qb cross."""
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


def _two_quads(n: _Kind, p: _Kind) -> _Rows:
    """Two cross-coupled differential pairs sharing their loads, so that
    three pairs of nets, both pairs' gates and their drains, cross the
    axis above the rows."""
    pair = n(1000, fingers=2, multiplier=4)
    devices = {
        "M0": (n(1000, fingers=2), "t", "bias", "vss", "vss"),
        "M1": (pair, "o1", "i1", "t", "vss"),
        "M2": (pair, "o2", "i2", "t", "vss"),
        "M3": (p(1000), "o1", "b", "vdd", "vdd"),
        "M4": (p(1000), "o2", "b", "vdd", "vdd"),
        "M5": (pair, "o1", "j1", "t", "vss"),
        "M6": (pair, "o2", "j2", "t", "vss"),
    }
    picture = (
        "tap vdd\nM3 | M4\nM1 M2 | M1 M2\nM2 M1 | M2 M1\ntap vss\n"
        "M5 M6 | M5 M6\nM6 M5 | M6 M5\nM0 | M0\ntap vss"
    )
    pairs = (("M1", "M2"), ("M3", "M4"), ("M5", "M6"))
    return _Rows(_block("two_quads", devices, internal=("t",), pairs=pairs), picture)


def _mirror_load(n: _Kind, p: _Kind) -> _Rows:
    """A five-transistor OTA: a differential pair with a current-mirror
    load, whose diode is on one side, so that the pairs are mirrored ones,
    and x, the diode's node, and the output have no mirror image. They are
    twins, so their columns are each other's mirror images, x's over the
    whole height of the cell, as the output's pin is. With their columns
    where their terminals are, the output's pin ran beside inn's column
    only, and inn's and inp's capacitances differed by up to 11
    (GF180MCU) and 16 (SKY130) times the tolerance."""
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


def _two_stages(n: _Kind, p: _Kind) -> _Rows:
    """`_mirror_load` with a second stage below it, in a row that isn't
    mirrored: a common source on the first stage's output, o, whose
    column reaches further down than its twin x needs, so that x's
    reaches as far, and whose track to the second stage's gates is alone
    in its channel, so that x has a track there that is its mirror image.
    Its two fingers put its drain on the axis, so that the row is its own
    mirror image: with one, the drain's strap is on one side, and inn's
    and inp's capacitances to the second stage's output differ by 0.95
    times the tolerance on SKY130, whatever the twins do."""
    pair = n(2000, 2 * n.length, fingers=4)
    load = p(2000, 2 * p.length)
    devices = {
        "M0": (n(1000, fingers=2), "t", "bias", "vss", "vss"),
        "M1": (pair, "x", "inp", "t", "vss"),
        "M2": (pair, "o", "inn", "t", "vss"),
        "M3": (load, "x", "x", "vdd", "vdd"),
        "M4": (load, "o", "x", "vdd", "vdd"),
        "M5": (n(1000, fingers=2), "out", "o", "vss", "vss"),
    }
    picture = "tap vdd\nM3 | M4\nM1 | M2\nM0 | M0\ntap vss\nM5\ntap vss"
    mirrored = (("M1", "M2"), ("M3", "M4"))
    internal = ("t", "x", "o")
    block = _block("two_stages", devices, internal=internal, mirrored=mirrored)
    return _Rows(block, picture)


def _cascode(n: _Kind, p: _Kind) -> _Rows:
    """A telescopic OTA: a differential pair, cascodes, and a current-mirror
    load whose diode is on one side, so that x and the output are twins.
    The load's gates, on x, are alone in their channel, so x's track there,
    from the axis to its column, runs under inp's column, and the output
    has a track from its column that is its mirror image, under inn's.
    Without it, inn's and inp's capacitances to the cascodes' gates
    differed by 1.02 times the tolerance on SKY130 (0.64 on GF180MCU)."""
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


def _crossed_gates(n: _Kind, p: _Kind) -> _Rows:
    """`_mirror_load` with a mirrored pair between the input pair and the
    tail whose gates are on the output on the left and on x on the right,
    so that each twin has a terminal on the other's side, and their tracks
    in that channel overlap. Each twin's track there is then its own mirror
    image, next to the row its straps come from: where their terminals
    were, inn's and inp's capacitances to vss differed by 1.41 times the
    tolerance on SKY130 (0.54 on GF180MCU)."""
    pair = n(2000, 2 * n.length, fingers=4)
    load = p(2000, 2 * p.length)
    crossed = n(2000, 2 * n.length, fingers=2)
    devices = {
        "M0": (n(1000, fingers=2), "t", "bias", "vss", "vss"),
        "M1": (pair, "x", "inp", "t", "vss"),
        "M2": (pair, "out", "inn", "t", "vss"),
        "M3": (load, "x", "x", "vdd", "vdd"),
        "M4": (load, "out", "x", "vdd", "vdd"),
        "M5": (crossed, "p", "out", "vss", "vss"),
        "M6": (crossed, "q", "x", "vss", "vss"),
    }
    picture = "tap vdd\nM3 | M4\nM1 | M2\nM5 | M6\nM0 | M0\ntap vss"
    mirrored = (("M1", "M2"), ("M3", "M4"), ("M5", "M6"))
    block = _block("crossed_gates", devices, internal=("t", "x"), mirrored=mirrored)
    return _Rows(block, picture)


def _above_no_twins(n: _Kind, p: _Kind) -> _Rows:
    """`_mirror_load` above `_no_twins`'s row of NMOS, sharing the tail's
    tap: u, y and z have no twin, and x's column over the whole height,
    the image of the output's pin, moves the columns beside it outwards.
    The lost nets' tracks are their own mirror images, beyond those of
    nets with images, but for u's and y's below the tail's, t's, whose
    straps from above meet theirs: where their terminals were, one ran
    beside a's track and not b's, and a's and b's capacitances to vss
    differed by 1.04 times the tolerance on GF180MCU, and p's and q's by
    2.75 times on SKY130."""
    pair = n(2000, 2 * n.length, fingers=4)
    load = p(2000, 2 * p.length)
    devices = {
        "M0": (n(1000, fingers=2), "t", "bias", "vss", "vss"),
        "M1": (pair, "x", "inp", "t", "vss"),
        "M2": (pair, "out", "inn", "t", "vss"),
        "M3": (load, "x", "x", "vdd", "vdd"),
        "M4": (load, "out", "x", "vdd", "vdd"),
        "N1": (n(1000), "u", "a", "vss", "vss"),
        "N2": (n(1000), "u", "c", "vss", "vss"),
        "N3": (n(1000), "y", "e", "vss", "vss"),
        "N4": (n(1000), "z", "b", "vss", "vss"),
        "N5": (n(1000), "p", "u", "vss", "vss"),
        "N6": (n(1000), "q", "y", "vss", "vss"),
    }
    picture = "tap vdd\nM3 | M4\nM1 | M2\nM0 | M0\nN1 N5 N2 | N3 N6 N4\ntap vss"
    mirrored = (("M1", "M2"), ("M3", "M4"), ("N1", "N4"), ("N2", "N3"), ("N5", "N6"))
    block = _block("above_no_twins", devices, internal=("t", "x"), mirrored=mirrored)
    return _Rows(block, picture)


def _mirror_load_at_edges(n: _Kind, p: _Kind) -> _Rows:
    """The five-transistor OTA, whose parent joins its inputs at the
    bottom edge and its output at the top: the output's pin reaches the top
    from the load's drains, and x's column, its twin, as far, as its mirror
    image."""
    load = _mirror_load(n, p)
    edges: dict[str, Literal["top", "bottom"]] = {
        "inp": "bottom",
        "inn": "bottom",
        "out": "top",
    }
    pair = n(2000, 2 * n.length, fingers=4)
    mirror = p(2000, 2 * p.length)
    devices = {
        "M0": (n(1000, fingers=2), "t", "bias", "vss", "vss"),
        "M1": (pair, "x", "inp", "t", "vss"),
        "M2": (pair, "out", "inn", "t", "vss"),
        "M3": (mirror, "x", "x", "vdd", "vdd"),
        "M4": (mirror, "out", "x", "vdd", "vdd"),
    }
    mirrored = (("M1", "M2"), ("M3", "M4"))
    block = _block(
        "mirror_load_at_edges",
        devices,
        internal=("t", "x"),
        mirrored=mirrored,
        edges=edges,
    )

    def edit(plan: Stack) -> Stack:
        for net, edge in edges.items():
            plan = plan.port(net, reach=edge)
        return plan

    return _Rows(block, load.picture, edit=edit)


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


def _strongarm(
    n: _Kind,
    p: _Kind,
    name: str = "strongarm",
    groups: tuple[tuple[str, int, int, Columns], ...] = (),
) -> _Rows:
    """A StrongARM-style clocked comparator of the test's own, with the
    internal nodes' reset switches in a row of their own and sizes per PDK
    (on sky130A two input multipliers, a 1 um NMOS latch and a tail of two
    4 um fingers); named `name`, with its rows in `groups` (see `_Rows`),
    its input pair precise if it has any."""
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
    precise = ("M1", "M2") if groups else ()
    internal = ("x", "y", "tail")
    block = _block(name, devices, internal, pairs=pairs, precise=precise)
    return _Rows(block, picture, groups=groups)


# --- Via stacks, and wires between blocks ----------------------------------


def _vias(pdk: pdk_lib.Pdk) -> _Case:
    """An inverter with via stacks from the ground rail's "m1" and from the
    output's "m3" column up to "m5", where they have their pins."""
    n, p = _Kind(pdk, nmos=True), _Kind(pdk, nmos=False)
    devices = {
        "MP": (p(2000), "y", "a", "vdd", "vdd"),
        "MN": (n(1000), "y", "a", "vss", "vss"),
    }
    block = _block("vias", devices)
    layout = Layout(block, pdk)
    box = layout.rows(
        stack(
            "core",
            rows=(
                tap("vdd"),
                "MP",
                "MN",
                tap("vss"),
            ),
        )
    ).bbox
    rail = max(
        (s.rect for s in layout.cell.shapes if s.layer == "m1" and s.net == "vss"),
        key=lambda r: r.width,
    )
    # A stack beside the rows, on the rail drawn out to it.
    x = box.x1 + 3000
    layout.add("m1", Rect(rail.x0, rail.y0, x + 500, rail.y1), "vss")
    layout.via("vss", x, rail.cy, "m1", "m5")
    # A stack above the output's column, on the column drawn up to it.
    column = next(pin.rect for pin in layout.cell.pins if pin.net == "y")
    layout.add("m3", Rect(column.x0, column.y0, column.x1, column.y1 + 2500), "y")
    layout.via("y", column.cx, column.y1 + 2000, "m3", "m5")
    width = layout.tech.width("m5")
    for net in ("vss", "y"):
        pad = max(
            (s.rect for s in layout.cell.shapes if s.layer == "m5" and s.net == net),
            key=lambda r: r.area,
        )
        layout.pin(net, "m5", Rect.centered(pad.cx, pad.cy, width, width))
    return _Case(block, layout.finish())


_STAGE_PORTS = [inp("a"), out("y"), supply("vdd"), ground("vss")]


@generator(parameters=units_pb2.Length, ports=_STAGE_PORTS)
def stage(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """An inverter whose NMOS is `p` wide."""
    n, pmos = _Kind(pdk, nmos=True), _Kind(pdk, nmos=False)
    width = units.length_nm(p)
    netlist.add("MP", pmos(2 * width), d="y", g="a", s="vdd", b="vdd")
    netlist.add("MN", n(width), d="y", g="a", s="vss", b="vss")


@layout(schematic=stage)
def stage_layout(p: units_pb2.Length, layout: Layout) -> None:
    layout.rows(
        stack(
            "core",
            rows=(
                tap("vdd"),
                "MP",
                "MN",
                tap("vss"),
            ),
        )
    )


@generator(parameters=NoParameters, ports=_STAGE_PORTS)
def chain(p: NoParameters, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """Two stages, one driving the other."""
    block = stage(units.um(1), pdk)
    netlist.add("X1", block, a="a", y="mid", vdd="vdd", vss="vss")
    netlist.add("X2", block, a="mid", y="y", vdd="vdd", vss="vss")


@layout(schematic=chain)
def chain_layout(p: NoParameters, layout: Layout) -> None:
    """The stages side by side, their wells apart, joined by "m4" wires."""
    x1 = layout.instance("X1", stage_layout)
    x2 = layout.instance("X2", stage_layout)
    x2.place(left=x1.bbox.x1 + layout.tech.space("nwell"), bottom=x1.bbox.y0)
    for net in ("a", "mid", "y", "vdd", "vss"):
        layout.connect(net)


_EDGE_PORTS = [
    inp("a", edge="bottom"),
    out("y", edge="top"),
    supply("vdd"),
    ground("vss"),
]


@generator(parameters=units_pb2.Length, ports=_EDGE_PORTS)
def edge_stage(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """`stage`, whose parent joins its input at the bottom edge and its
    output at the top."""
    n, pmos = _Kind(pdk, nmos=True), _Kind(pdk, nmos=False)
    width = units.length_nm(p)
    netlist.add("MP", pmos(2 * width), d="y", g="a", s="vdd", b="vdd")
    netlist.add("MN", n(width), d="y", g="a", s="vss", b="vss")


@layout(schematic=edge_stage)
def edge_stage_layout(p: units_pb2.Length, layout: Layout) -> None:
    """The input's pin from the bottom edge to the gates, and the
    output's from the NMOS drain to the top edge."""
    plan = layout.plan(
        stack(
            "core",
            rows=(
                tap("vdd"),
                "MP",
                "MN",
                tap("vss"),
            ),
        )
    ).placement
    layout.rows(plan.port("a", reach="bottom").port("y", reach="top"))


@generator(parameters=NoParameters, ports=_STAGE_PORTS)
def edge_chain(p: NoParameters, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """Two `edge_stage`s, one driving the other."""
    block = edge_stage(units.um(1), pdk)
    netlist.add("X1", block, a="a", y="mid", vdd="vdd", vss="vss")
    netlist.add("X2", block, a="mid", y="y", vdd="vdd", vss="vss")


@layout(schematic=edge_chain)
def edge_chain_layout(p: NoParameters, layout: Layout) -> None:
    """The stages side by side, their wells apart, joined by "m4" wires at
    heights that their pins reach: mid's between X1's NMOS drain and X2's
    gates."""
    x1 = layout.instance("X1", edge_stage_layout)
    x2 = layout.instance("X2", edge_stage_layout)
    x2.place(left=x1.bbox.x1 + layout.tech.space("nwell"), bottom=x1.bbox.y0)
    for net in ("a", "mid", "y", "vdd", "vss"):
        layout.connect(net)


# --- Running the cases -----------------------------------------------------


# Cases of one polarity, each checked with NMOS ("<name>_n") and PMOS
# ("<name>_p"), and cases of both.
def _shielded(t: _Kind, *, mode: str) -> _Rows:
    """An axis column, a mirrored pair, or neighbours sharing shield metal."""
    mirrored = mode == "pair"
    devices = {
        "M1": (t(2000, fingers=2), "outp", "inp" if mirrored else "a", t.bulk, t.bulk),
        "M2": (t(2000, fingers=2), "outn", "inn" if mirrored else "b", t.bulk, t.bulk),
    }
    middle = "M1 | M2" if mirrored else "M1 | M1\nM2 | M2"
    nets = ("inp",) if mirrored else (("a", "b") if mode == "shared" else ("a",))
    return _Rows(
        _block(
            f"shield_{mode}_{t.name}",
            devices,
            pairs=(("M1", "M2"),) if mirrored else (),
        ),
        f"tap {t.bulk}\n{middle}\ntap {t.bulk}",
        shields=tuple((n, t.bulk) for n in nets),
    )


def _spaced(t: _Kind, *, mode: str) -> _Rows:
    mirrored = mode in ("pair", "sets")
    case = _shielded(t, mode="pair" if mirrored else "axis")
    a, b = (
        (("inp", "inn"), ("outp", "outn"))
        if mode == "sets"
        else ("inp", "outn")
        if mirrored
        else ("a", "b")
    )
    return dataclasses.replace(
        case,
        shields=case.shields if mode == "shield" else (),
        spacings=(Spacing(a, b, pitches=4),),
    )


_ONE: dict[str, Callable[[_Kind], _Rows]] = {
    **{
        f"spacing_{mode}": functools.partial(_spaced, mode=mode)
        for mode in ("axis", "pair", "sets", "shield")
    },
    "shield_axis": functools.partial(_shielded, mode="axis"),
    "shield_pair": functools.partial(_shielded, mode="pair"),
    "shield_shared": functools.partial(_shielded, mode="shared"),
    "fingers": _fingers,
    "widths": _widths,
    "lengths": _lengths,
    "multipliers": _multipliers,
    "interdigitated": _interdigitated,
    "symmetric": _symmetric,
    "unalike": _unalike,
    "no_twins": _no_twins,
    "gap": _gap,
    "mixed": _mixed,
    "dummies_at_bulk": _dummies_at_bulk,
    "dummies_at_net": _dummies_at_net,
    "dummies_unmirrored": _dummies_unmirrored,
    "dummies_one_finger": _dummies_one_finger,
    "dummies_one_finger_pair": _dummies_one_finger_pair,
}
_BOTH: dict[str, Callable[[_Kind, _Kind], _Rows]] = {
    "quad_spaced": lambda n, p: dataclasses.replace(
        _quad(n, p), spacings=(Spacing(("o1", "o2"), ("i1", "i2"), pitches=3),)
    ),
    "quad_clear_spaced": lambda n, p: dataclasses.replace(
        _quad_kept_clear(n, p), spacings=(Spacing("bias", "i1", pitches=3),)
    ),
    "mirror_load_spaced": lambda n, p: dataclasses.replace(
        _mirror_load(n, p), spacings=(Spacing("out", "inp", pitches=3),)
    ),
    "stack": _stack,
    "taps_between": _taps_between,
    "latch": _latch,
    "latch_two_tracks": _latch_two_tracks,
    "quad_mixed_tracks": _quad_mixed_tracks,
    "latch_in_a_row": _latch_in_a_row,
    "latch_below_resets": _latch_below_resets,
    "latch_with_both_pins": _latch_with_both_pins,
    "quad": _quad,
    "quad_at_edges": _quad_at_edges,
    "quad_crossing_between": _quad_crossing_between,
    "quad_crossing_beside": _quad_crossing_beside,
    "quad_crossing_below_tail": _quad_crossing_below_tail,
    "quad_crossings_together": _quad_crossings_together,
    "two_quads": _two_quads,
    "mirror_load": _mirror_load,
    "mirror_load_at_edges": _mirror_load_at_edges,
    "two_stages": _two_stages,
    "cascode": _cascode,
    "crossed_gates": _crossed_gates,
    "above_no_twins": _above_no_twins,
    "diodes": _diodes,
    "current_mirror": _current_mirror,
    "strongarm": _strongarm,
    "pair_kept_clear": _pair_kept_clear,
    "quad_kept_clear": _quad_kept_clear,
    "strongarm_kept_clear": _strongarm_kept_clear,
}


def _cases(pdk: pdk_lib.Pdk) -> dict[str, Callable[[], _Case]]:
    """Every case, by name: a function that makes its block and layout."""
    n, p = _Kind(pdk, nmos=True), _Kind(pdk, nmos=False)

    def rows(make: Callable[[], _Rows]) -> Callable[[], _Case]:
        def lay_out() -> _Case:
            case = make()
            layout = Layout(case.block, pdk)
            rows = list(rows_lib.picture_rows(rows_lib.parse(case.picture)))
            for k, count in case.dummies:
                rows[k] = dataclasses.replace(rows[k], dummies=count)
            items: list[Item] = list(rows)
            # From the last, so that each index is among the picture's rows,
            # and places at one index stand in the order given.
            for k, net in reversed(sorted(case.places, key=lambda place: place[0])):
                items.insert(k, crossing(net))
            if case.groups:
                assert not case.places, "groups of rows with places among them"
                items = _in_groups(items, case.groups)
            if case.edit is None:
                core = stack("core", rows=(*items,))
                for net, by in case.shields:
                    core = core.shield(net, by=by)
                for spacing in case.spacings:
                    core = core.spacing(spacing.a, spacing.b, pitches=spacing.pitches)
                layout.rows(core)
            else:
                layout.rows(
                    case.edit(layout.plan(stack("core", rows=(*items,))).placement)
                )
            module = case.block.module
            pairs = symmetry.pairs(module) or symmetry.mirrored(module)
            return _Case(
                case.block,
                layout.finish(),
                bool(pairs) and not case.asymmetric,
                # The names check takes the dummies that the cell reports.
                extracted=bool(case.dummies) or bool(case.asymmetric),
            )

        return lay_out

    def chained() -> _Case:
        return _Case(chain(NoParameters(), pdk), chain_layout(NoParameters(), pdk))

    def edge_chained() -> _Case:
        return _Case(
            edge_chain(NoParameters(), pdk), edge_chain_layout(NoParameters(), pdk)
        )

    cases: dict[str, Callable[[], _Case]] = {}
    for name, one in _ONE.items():
        for t in (n, p):
            cases[f"{name}_{t.name}"] = rows(functools.partial(one, t))
    for name, both in _BOTH.items():
        cases[name] = rows(functools.partial(both, n, p))
    cases["vias"] = functools.partial(_vias, pdk)
    cases["chain"] = chained
    cases["chain_at_edges"] = edge_chained
    return cases


@dataclass
class _Result:
    """A case's layout and what DRC, LVS and, if they are compared, the
    comparison of its parasitics with their mirror images' said of it, or
    why it has no layout."""

    error: str = ""
    cell: Cell | None = None
    drc: verification_pb2.DrcReport | None = None
    lvs: verification_pb2.LvsReport | None = None
    symmetry: verification_pb2.SymmetryReport | None = None
    # Why the extracted netlist's nets can't be compared, if they can't.
    unnamed: str = ""


def _check(
    pdk: pdk_lib.Pdk,
    name: str,
    make: Callable[[], _Case],
    workdir: Path,
    outputs: Path,
) -> _Result:
    """Lays out case `name`, runs DRC and LVS on it in `workdir` and, if
    it is extracted or its parasitics are compared, extracts it, which
    checks its names, and compares its mirror images if they are, with its
    GDS, and the tools' reports if it fails, in `outputs`."""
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
    drc = check.drc_report(pdk, path, workdir / "drc", magic, _runfile(STRMRUN))
    spice = workdir / "schematic.spice"
    drawn = dummies.by_module(cell)
    spice.write_text(dummies.netlist(block.package, drawn, pdk.descriptor))
    lvs = check.lvs_report(magic, _runfile(NETGEN), pdk, path, spice, workdir / "lvs")
    result = _Result(cell=cell, drc=drc, lvs=lvs)
    if case.compared or case.extracted:
        pex = eda.extract_parasitics(
            magic, pdk, path, workdir / "pex", block.package, drawn
        )
        extracted = pex.read_text()
        result.unnamed = eda.naming_error(extracted) or ""
        if case.compared and not result.unnamed:
            result.symmetry = check.symmetry_report(
                pdk, extracted, block.package, without=mirror.NO_SPEC
            )
    if (
        drc.violations
        or not (lvs.netlists_match and lvs.properties_match)
        or result.unnamed
        or (result.symmetry and result.symmetry.mismatches)
    ):
        shutil.copytree(workdir, outputs / name, ignore=shutil.ignore_patterns("*.gds"))
    return result


class RowsCheckTest(unittest.TestCase):
    pool: ThreadPoolExecutor
    results: dict[str, Future[_Result]]

    @classmethod
    def setUpClass(cls) -> None:
        pdk = pdk_lib.load(PDK)
        workdir = Path(tempfile.mkdtemp())
        outputs = Path(
            os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR") or tempfile.mkdtemp()
        )
        cls.pool = ThreadPoolExecutor(_WORKERS)
        cls.results = {
            name: cls.pool.submit(_check, pdk, name, make, workdir / name, outputs)
            for name, make in _cases(pdk).items()
        }

    @classmethod
    def tearDownClass(cls) -> None:
        cls.pool.shutdown(cancel_futures=True)

    def _passes(self, *names: str) -> None:
        """Cases `names` lay out, without DRC violations, match their
        schematics, and their mirror images, if they are compared, have the
        same parasitics."""
        for name in names:
            with self.subTest(name):
                result = self.results[name].result()
                if result.error:
                    self.fail(f"{name} can't be laid out: {result.error}")
                assert result.drc is not None and result.lvs is not None
                # The GDS and the tools' reports are in the test's outputs.
                rules = "; ".join(
                    f"{rule.violations} x {rule.description}"
                    for rule in result.drc.rules
                )
                self.assertEqual(
                    result.drc.violations, 0, f"{name} fails DRC on {PDK}: {rules}"
                )
                lvs = result.lvs
                self.assertTrue(
                    lvs.netlists_match and lvs.properties_match,
                    f"{name} fails LVS on {PDK}: {lvs.result}",
                )
                if result.unnamed:
                    self.fail(
                        f"{name}'s extracted nets aren't named as the schematic's "
                        f"on {PDK}: {result.unnamed}"
                    )
                if result.symmetry is not None and result.symmetry.mismatches:
                    differ = "; ".join(
                        f"{m.quantity} {m.value:.4g} {m.unit}, but {m.mirror} "
                        f"{m.mirror_value:.4g} {m.unit}"
                        for m in result.symmetry.mismatches
                    )
                    self.fail(f"{name}'s mirror images differ on {PDK}: {differ}")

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
        self._passes("symmetric_n", "symmetric_p", "unalike_n", "unalike_p")

    def test_dummies_at_the_rows_ends(self) -> None:
        """Dummy fingers at the ends of rows that end on their bulk, tied
        where they are, of rows that end on other nets, whose gates are
        routed to the bulk, and of rows that end on one at one end and on
        another net at the other, beside end fingers of one finger: LVS
        compares them with the schematic's devices and the dummies that the
        cell reports, and the extraction names them as those dummies, with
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

    def test_mixed_widths_and_lengths(self) -> None:
        self._passes("mixed_n", "mixed_p")

    def test_rows_of_both_polarities(self) -> None:
        self._passes("stack", "taps_between", "latch", "latch_in_a_row", "diodes")

    def test_nets_without_an_image(self) -> None:
        self._passes(
            "mirror_load",
            "two_stages",
            "cascode",
            "crossed_gates",
            "no_twins_n",
            "no_twins_p",
            "gap_n",
            "gap_p",
            "above_no_twins",
        )

    def test_nets_crossing_the_axis(self) -> None:
        self._passes("latch_below_resets", "quad", "two_quads")

    def test_two_tracks_and_mixed_styles(self) -> None:
        self._passes("latch_two_tracks", "quad_mixed_tracks")

    def test_nets_crossing_the_axis_between_rows(self) -> None:
        """Pairs that cross in a channel between rows, as their places
        among the rows or an edit of the plan say: the straps of the row
        above, at the axis among them, pass the crossing to their tracks or
        rail below it."""
        self._passes(
            "quad_crossing_between",
            "quad_crossing_beside",
            "quad_crossing_below_tail",
            "quad_crossings_together",
        )

    def test_blocks(self) -> None:
        self._passes("current_mirror", "strongarm")

    def test_columns_kept_off_clear_groups(self) -> None:
        """Groups whose columns are clear: a precise pair in a group inside
        one that shares, whose loads' gates' column, which would be on the
        axis between its halves, the library moves beside it; the quad,
        whose own inputs' columns cross each other's gates; and the
        StrongARM's input pair, beside which the clock's column runs. Each
        passes DRC, LVS and the symmetry test, and `finish`'s check from
        the cell (`techniques.uncleared`), which the layout ran."""
        self._passes("pair_kept_clear", "quad_kept_clear", "strongarm_kept_clear")

    def test_via_stacks(self) -> None:
        self._passes("vias")

    def test_shielded_columns(self) -> None:
        self._passes(
            "shield_axis_n",
            "shield_axis_p",
            "shield_pair_n",
            "shield_pair_p",
            "shield_shared_n",
            "shield_shared_p",
        )

    def test_spaced_columns(self) -> None:
        self._passes(
            *(
                f"spacing_{mode}_{polarity}"
                for mode in ("axis", "pair", "sets", "shield")
                for polarity in ("n", "p")
            ),
            "quad_spaced",
            "quad_clear_spaced",
            "mirror_load_spaced",
        )

    def test_wires_between_blocks(self) -> None:
        self._passes("chain")

    def test_pins_that_reach_an_edge(self) -> None:
        """Pins from what their columns join to the edge where a parent
        joins their ports, twins' columns reaching as far, crossing ports
        with pins on both sides, and blocks whose such pins a parent
        joins."""
        self._passes(
            "quad_at_edges",
            "latch_with_both_pins",
            "mirror_load_at_edges",
            "chain_at_edges",
        )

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
    PDK, MAGIC, NETGEN, STRMRUN = sys.argv[1:5]
    del sys.argv[1:5]
    unittest.main()
