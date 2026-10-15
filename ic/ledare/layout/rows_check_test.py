"""Tests that rows of transistors, via stacks and wires between blocks pass
DRC and LVS on a PDK, over the range of devices that blocks use, and that
mirror images in rows get the same parasitics.

Each case is a block laid out on its own and checked with the PDK's DRC
deck and with LVS against its schematic, and, if it has symmetric pairs,
extracted and compared with its mirror image, as blocks' layout and
symmetry tests do. The cases run in parallel; their GDS files are in the
test's outputs, and the tools' reports too for a case that fails.

Usage: rows_check_test.py <pdk> <magic rlocation> <netgen rlocation>
       <strmrun rlocation>
"""

from __future__ import annotations

import functools
import os
import shutil
import sys
import tempfile
import unittest
from collections.abc import Callable, Mapping
from concurrent.futures import Future, ThreadPoolExecutor
from dataclasses import dataclass
from pathlib import Path

from python.runfiles import runfiles

from ic.ledare import units, units_pb2
from ic.ledare.circuit import symmetry
from ic.ledare.layout import check, eda, gds, mos, verification_pb2
from ic.ledare.layout.cell import Cell
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import Layout, LayoutError, layout
from ic.ledare.layout.tech import Tech
from ic.ledare.parameters_pb2 import NoParameters
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic import parts
from ic.ledare.schematic.schematic import (
    Block,
    Netlist,
    PortSpec,
    generator,
    ground,
    inout,
    inp,
    out,
    supply,
)
from ic.ledare.sim import netlister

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
    matched: tuple[tuple[str, str], ...] = (),
) -> Block:
    """A block of `devices`, whose nets are all ports except `internal`:
    "vdd" a supply, "vss" ground; with symmetric `pairs` and `matched`
    pairs."""
    netlist = Netlist()
    nets: set[str] = set()
    for device, (mosfet, d, g, s, b) in devices.items():
        netlist.add(device, mosfet, d=d, g=g, s=s, b=b)
        nets |= {d, g, s, b}
    for a, b in pairs:
        netlist.symmetric(a, b)
    for a, b in matched:
        netlist.matched(a, b)
    ports: list[PortSpec] = []
    for net in sorted(nets - set(internal)):
        ports.append(
            supply(net) if net == "vdd" else ground(net) if net == "vss" else inout(net)
        )
    return netlist.build(name, ports)


@dataclass(frozen=True)
class _Rows:
    """A block to lay out as a picture of rows."""

    block: Block
    picture: str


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
    are matched ones."""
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
    matched = (("M7", "M8"), ("MA", "MB"))
    block = _block(f"unalike_{t.name}", devices, internal=internal, matched=matched)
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
    picture = "MP\ntap vdd\ntap vss\nMN"
    return _Rows(_block("taps_between", devices), picture)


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


def _latch_in_a_row(n: _Kind, p: _Kind) -> _Rows:
    """A cross-coupled pair with its outputs' transistors in one row: q and
    qb are on one side only in the channel above it, where they cross."""
    devices = {
        "M1": (n(1000), "q", "qb", "vss", "vss"),
        "M2": (n(1000), "qb", "q", "vss", "vss"),
        "M3": (n(1000), "o1", "q", "vss", "vss"),
        "M4": (n(1000), "o2", "qb", "vss", "vss"),
    }
    picture = "M3 M1 | M2 M4\ntap vss"
    pairs = (("M1", "M2"), ("M3", "M4"))
    block = _block("latch_in_a_row", devices, internal=("q", "qb"), pairs=pairs)
    return _Rows(block, picture)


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
    """ic/blocks/current_mirror with its parameters, M1 between M2's two
    multipliers. (It has no PMOS.)"""
    devices = {
        "M1": (n(2000, 1000, fingers=2), "iin", "iin", "vss", "vss"),
        "M2": (n(2000, 1000, fingers=2, multiplier=2), "iout", "iin", "vss", "vss"),
    }
    return _Rows(_block("current_mirror", devices), "M2 M1 M2\ntap vss")


def _strongarm(n: _Kind, p: _Kind) -> _Rows:
    """ic/blocks/strongarm, with its parameters on each PDK, in its
    picture."""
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
    block = _block("strongarm", devices, internal=("x", "y", "tail"), pairs=pairs)
    return _Rows(block, picture)


# --- Via stacks, and wires between blocks ----------------------------------


def _vias(pdk: pdk_lib.Pdk) -> tuple[Block, Cell]:
    """An inverter with via stacks from the ground rail's "m1" and from the
    output's "m3" column up to "m5", where they have their pins."""
    n, p = _Kind(pdk, nmos=True), _Kind(pdk, nmos=False)
    devices = {
        "MP": (p(2000), "y", "a", "vdd", "vdd"),
        "MN": (n(1000), "y", "a", "vss", "vss"),
    }
    block = _block("vias", devices)
    layout = Layout(block, pdk)
    box = layout.rows("tap vdd\nMP\nMN\ntap vss")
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
    return block, layout.finish()


_STAGE_PORTS = [inp("a"), out("y"), supply("vdd"), ground("vss")]


@generator(params=units_pb2.Length, ports=_STAGE_PORTS)
def stage(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """An inverter whose NMOS is `p` wide."""
    n, pmos = _Kind(pdk, nmos=True), _Kind(pdk, nmos=False)
    width = units.length_nm(p)
    netlist.add("MP", pmos(2 * width), d="y", g="a", s="vdd", b="vdd")
    netlist.add("MN", n(width), d="y", g="a", s="vss", b="vss")


@layout(schematic=stage)
def stage_layout(p: units_pb2.Length, layout: Layout) -> None:
    layout.rows("tap vdd\nMP\nMN\ntap vss")


@generator(params=NoParameters, ports=_STAGE_PORTS)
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
}
_BOTH: dict[str, Callable[[_Kind, _Kind], _Rows]] = {
    "stack": _stack,
    "taps_between": _taps_between,
    "latch": _latch,
    "latch_in_a_row": _latch_in_a_row,
    "latch_below_resets": _latch_below_resets,
    "quad": _quad,
    "two_quads": _two_quads,
    "diodes": _diodes,
    "current_mirror": _current_mirror,
    "strongarm": _strongarm,
}


def _cases(pdk: pdk_lib.Pdk) -> dict[str, Callable[[], tuple[Block, Cell]]]:
    """Every case, by name: a function that makes its block and layout."""
    n, p = _Kind(pdk, nmos=True), _Kind(pdk, nmos=False)

    def rows(make: Callable[[], _Rows]) -> Callable[[], tuple[Block, Cell]]:
        def lay_out() -> tuple[Block, Cell]:
            case = make()
            layout = Layout(case.block, pdk)
            layout.rows(case.picture)
            return case.block, layout.finish()

        return lay_out

    def chained() -> tuple[Block, Cell]:
        return chain(NoParameters(), pdk), chain_layout(NoParameters(), pdk)

    cases: dict[str, Callable[[], tuple[Block, Cell]]] = {}
    for name, one in _ONE.items():
        for t in (n, p):
            cases[f"{name}_{t.name}"] = rows(functools.partial(one, t))
    for name, both in _BOTH.items():
        cases[name] = rows(functools.partial(both, n, p))
    cases["vias"] = functools.partial(_vias, pdk)
    cases["chain"] = chained
    return cases


@dataclass
class _Result:
    """A case's layout and what DRC, LVS and, if it has symmetric pairs,
    the comparison of its parasitics with their mirror images' said of it,
    or why it has no layout."""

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
    make: Callable[[], tuple[Block, Cell]],
    workdir: Path,
    outputs: Path,
) -> _Result:
    """Lays out case `name`, runs DRC and LVS on it in `workdir` and, if it
    has symmetric pairs, extracts it and compares its mirror images, with
    its GDS, and the tools' reports if it fails, in `outputs`."""
    try:
        block, cell = make()
    except LayoutError as error:
        return _Result(error=str(error))
    workdir.mkdir(parents=True)
    path = workdir / f"{name}.gds"
    gds.write(cell, Tech(pdk), path)
    shutil.copy(path, outputs)
    magic = _runfile(MAGIC)
    drc = check.drc_report(pdk, path, workdir / "drc", magic, _runfile(STRMRUN))
    spice = workdir / "schematic.spice"
    spice.write_text(netlister.subcircuits(block.package, pdk.descriptor))
    lvs = check.lvs_report(magic, _runfile(NETGEN), pdk, path, spice, workdir / "lvs")
    result = _Result(cell=cell, drc=drc, lvs=lvs)
    # Only cases with symmetric pairs: `_unalike`'s matched pairs are drawn
    # unalike on purpose.
    if symmetry.pairs(block.module):
        pex = eda.extract_parasitics(magic, pdk, path, workdir / "pex", block.package)
        extracted = pex.read_text()
        result.unnamed = eda.naming_error(extracted) or ""
        if not result.unnamed:
            result.symmetry = check.symmetry_report(pdk, extracted, block.package)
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
        schematics, and their mirror images, if they have symmetric pairs,
        have the same parasitics."""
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

    def test_mixed_widths_and_lengths(self) -> None:
        self._passes("mixed_n", "mixed_p")

    def test_rows_of_both_polarities(self) -> None:
        self._passes("stack", "taps_between", "latch", "latch_in_a_row", "diodes")

    def test_nets_crossing_the_axis(self) -> None:
        self._passes("latch_below_resets", "quad", "two_quads")

    def test_blocks(self) -> None:
        self._passes("current_mirror", "strongarm")

    def test_via_stacks(self) -> None:
        self._passes("vias")

    def test_wires_between_blocks(self) -> None:
        self._passes("chain")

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
