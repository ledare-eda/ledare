# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests that rows of transistors, as native placement places them, pass
DRC on a PDK, over the range of devices that blocks use.

Each case of rows (`_Rows`) is a block's picture of rows placed in a
layout of the block as native placement places them (`_placed`), with
the dummies that the case states, and nothing routed, which leaves each
transistor's terminals apart, so that it can't match its schematic: it is
checked with the PDK's DRC decks alone, against every rule but the least
area of "m1", which a contact's "m1" has only once routing lands on it.
The cases' check tests (ledare/layout/stick/cases) and the blocks' own
check routed rows with LVS. Wires between blocks and via stacks up to
m5 are Ledare's shared chain fixture's (ledare/tests/chain_fixture), its
`chain` and its `vias`, which their own DRC and LVS check. The cases run
in parallel; their GDS files are in the test's outputs, and the tools'
reports too for a case that fails.

Usage: rows_check_test.py <pdk>
"""

from __future__ import annotations

import functools
import os
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from collections.abc import Callable, Mapping
from concurrent.futures import Future, ThreadPoolExecutor
from dataclasses import dataclass
from pathlib import Path

from ledare.layout import gds, placed_rows_testing
from ledare.layout.cell import Cell
from ledare.layout.devices import mos
from ledare.layout.draw import placed_pb2 as draw_placed_pb2
from ledare.layout.errors import LayoutError
from ledare.layout.rows.taps.tap_distance_testing import fixture_pdk
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.runfiles import own_path
from ledare.schematic import parts
from ledare.schematic.intents import (
    Mirrored,
    ParasiticSymmetry,
    Symmetric,
    moderate_match,
)
from ledare.schematic.schematic import (
    Block,
    Netlist,
    PortSpec,
    ground,
    inout,
    no_connect,
    supply,
)
from ledare.signoff import reports_pb2
from ledare.toolbox.drc import drc_check

PDK = ""

_TESTDATA = Path(__file__).parent / "testdata"
_CASES_DESCRIPTORS = own_path("ledare/layout/stick/cases/cases_descriptors.binpb")
_CHECK_PLACED_ROWS = own_path("ledare/layout/draw/check_placed_rows")
_TAPS_BETWEEN = "MP\ntap vdd\ntap vss\nMN"
_LATCH_IN_A_ROW = "M3 M1 | M2 M4\ntap vss"

# Cases checked at once. Each runs the PDK's DRC decks one after the other.
_WORKERS = 4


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
    matched: tuple[tuple[str, ...], ...] = (),
) -> Block:
    """A block of `devices`, whose nets are all ports except `internal`
    and `left_open`, each a connection left open (`no_connect`): "vdd" a supply and
    "vss" ground; with symmetric `pairs`, `mirrored` pairs, and `matched`
    groups, which native placement checks against the mirrored rows; and
    ground ports `tied`, which no device's terminal is on, that a substrate tie
    ties."""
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
    for group in matched:
        netlist.add_intents(*moderate_match(group))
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
    the indices of its top and bottom tap rows (`declarations.ring`). When
    `stick` is set, it supplies the stick diagram text directly (e.g., for
    `statements` such as `allow_min_space` or `exact_gap`, or explicit `sd`)."""

    block: Block
    picture: str
    dummies: tuple[tuple[int, int], ...] = ()
    contact_rows: tuple[tuple[int, int], ...] = ()
    butted: tuple[int, ...] = ()
    rings: tuple[tuple[int, int], ...] = ()
    stick: str | None = None


def _stick(rows: _Rows) -> str:
    """`rows`' picture as a stick diagram of rows alone, each row of
    transistors turned the other way from the one above it, the first with
    its sources and drains up, so that neighbouring rows face each other
    both ways, gates to gates and sources and drains to sources and drains;
    with the dummies, the butted rows, the rails' rows of contacts and the
    guard rings that `rows` states (`placed_rows_testing.picture`)."""
    if rows.stick is not None:
        return rows.stick
    return placed_rows_testing.picture(
        rows.picture,
        alternate=True,
        dummies=dict(rows.dummies),
        contact_rows=dict(rows.contact_rows),
        butted=rows.butted,
        rings=rows.rings,
    )


def _placed(rows: _Rows, pdk: pdk_lib.Pdk) -> tuple[Cell, draw_placed_pb2.Placed]:
    """`rows` placed through Stick's and the drawing program's Rust binaries
    (`stick_declarations`, `place_rows`, `draw --placed`), and nothing routed:
    the cell, frozen, with the dummies that the rows drew reported in it,
    named as `finish` names them; and the placed message."""
    name = f"{rows.block.name}.stk"
    placed = placed_rows_testing.stick_placed(
        rows.block,
        pdk,
        label=f"//ledare/layout:{rows.block.name}",
        descriptors=placed_rows_testing.runfile(_CASES_DESCRIPTORS),
        text=_stick(rows),
        name=name,
    )
    return placed_rows_testing.cell_of_placed(rows.block, placed), placed


def _place_and_check(
    rows: _Rows,
    pdk: pdk_lib.Pdk,
    *,
    path: Path | None = None,
    name: str | None = None,
) -> tuple[Cell, draw_placed_pb2.Placed, list[str]]:
    """Places `rows` (from `path` or `_stick(rows)`) through Rust and runs
    `check_placed_rows` for the unfinished-placement checks (off-grid shapes,
    dummies, butted taps, sharing marks, guard rings, connectivity shorts,
    and unlanded m1 least area)."""
    diagram_name = name or f"{rows.block.name}.stk"
    checker = placed_rows_testing.runfile(_CHECK_PLACED_ROWS)
    descriptors = placed_rows_testing.runfile(_CASES_DESCRIPTORS)
    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        run = placed_rows_testing.run_stick_placed(
            work,
            rows.block,
            pdk,
            label=f"//ledare/layout:{diagram_name.removesuffix('.stk')}",
            descriptors=descriptors,
            path=path,
            text=None if path is not None else _stick(rows),
            name=diagram_name,
        )
        out_path = work / "problems.txt"
        ran = subprocess.run(
            [
                str(checker),
                f"--placed={run.placed_path}",
                f"--declarations={run.prepared.declared}",
                f"--circuit={run.prepared.circuit}",
                f"--pdk-descriptor={run.prepared.descriptor}",
                f"--output={out_path}",
            ],
            capture_output=True,
            text=True,
            check=False,
        )
        if ran.returncode != 0:
            output = (ran.stderr or ran.stdout).strip()
            raise LayoutError(
                f"check_placed_rows on {diagram_name} exited {ran.returncode}: {output}"
            )
        problems = out_path.read_text().splitlines()
    return (
        placed_rows_testing.cell_of_placed(rows.block, run.placed),
        run.placed,
        problems,
    )


@dataclass(frozen=True)
class _Case:
    """A case's block and layout."""

    block: Block
    cell: Cell
    # What an unrouted case fails of `finish`'s checks (`check_placed_rows`).
    problems: tuple[str, ...] = ()
    # When True, DRC checks "m1"'s least area (`M1.3` / `met1.6`) without
    # exempting unlanded contacts (for routed untaken-pad cases).
    strict_m1_area: bool = False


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
        "M1": (t(1000, multiplier=2), "xa", "g1", "t1", t.bulk),
        "M2": (t(1000, multiplier=2), "xb", "g2", "t1", t.bulk),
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
        "MA": (t(1000), "xa", "o1", "u", t.bulk),
        "MB": (t(1000), "xb", "o2", "u", t.bulk),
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
        "M7": (t(n), "xa", "h", "n1", b),
        "M8": (t(2000), "n1", "k", "t", b),
        "M9": (t(2000), "n2", "k", "t", b),
        "M10": (t(n), "xb", "h", "n2", b),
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
        "M3": (t(1000, fingers=2), "xa", "h1", b, b),
        "M4": (t(1000, fingers=2), "xb", "h2", b, b),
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
        "M1": (t(1000), "xa", "h", b, b),
        "M2": (t(1000), "xb", "h", b, b),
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
    contacts' space, no array (mos.rs's `tap_row`)."""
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
    the right, their columns facing across the gap between the frames."""
    devices = {
        "MN": (n(1000, fingers=2), "y", "a", "vss", "vss"),
        "MP": (p(2000, fingers=2), "y", "a", "vdd", "vdd"),
    }
    return _Rows(_block("rings_in_frames", devices), "")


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
    return _Rows(_block("taps_between", devices), _TAPS_BETWEEN)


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
    return _Rows(block, _LATCH_IN_A_ROW)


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


# --- Narrow flared finger cases (gf180mcuD) and straight guards (sky130A) --

_BOUNDARY_WIDTHS = (220, 225, 300, 355, 360, 415, 420)


def _flared_boundaries(t: _Kind) -> _Rows:
    """Ordinary boundary widths (220, 225, 300, 355, 360, 415, 420 nm),
    1-finger and 2-finger, alternating sd="up" and sd="down"."""
    b = t.bulk
    devices: dict[str, _Device] = {}
    lines = [f"tap {b}"]
    for k, width in enumerate(_BOUNDARY_WIDTHS, 1):
        devices[f"M{k}"] = (t(width, fingers=2), f"d{k}", f"g{k}", b, b)
        devices[f"S{k}"] = (t(width, fingers=1), f"sd{k}", f"sg{k}", f"ss{k}", b)
        lines.append(f"M{k}")
        lines.append(f"S{k}")
        if k % 3 == 0:
            lines.append(f"tap {b}")
    lines.append(f"tap {b}")
    return _Rows(_block(f"flared_boundaries_{t.name}", devices), "\n".join(lines))


def _flared_butted_boundaries(t: _Kind) -> _Rows:
    """Butted boundary widths (220, 225, 300, 355, 360, 415, 420 nm),
    2-finger rows separated by taps so no two butted rows abut."""
    b = t.bulk
    devices: dict[str, _Device] = {}
    lines = [f"tap {b}"]
    butted_indices: list[int] = []
    for k, width in enumerate(_BOUNDARY_WIDTHS, 1):
        devices[f"M{k}"] = (t(width, fingers=2), f"d{k}", f"g{k}", b, b)
        butted_indices.append(len(lines))
        lines.append(f"M{k}")
        lines.append(f"tap {b}")
    return _Rows(
        _block(f"flared_butted_boundaries_{t.name}", devices),
        "\n".join(lines),
        butted=tuple(butted_indices),
    )


def _flared_odd_and_single_butts(t: _Kind) -> _Rows:
    """Odd multi-finger narrow rows and single-sided butts: left-only butts
    (1-finger and 3-finger with source on bulk at the left outer end) and
    right-only butts (a two-group series row whose right outer end alone is
    on bulk, at 1 finger and 3 fingers)."""
    b = t.bulk
    devices: dict[str, _Device] = {
        # Ordinary odd multi-finger (3 fingers).
        "MO1": (t(220, fingers=3), "do1", "go1", b, b),
        "MO2": (t(355, fingers=3), "do2", "go2", "so2", b),
        # Left-only butts: 1-finger and 3-finger with source on bulk (left).
        "ML1": (t(220, fingers=1), "dl1", "gl1", b, b),
        "ML3": (t(220, fingers=3), "dl3", "gl3", b, b),
        # Right-only butts: shared middle net puts bulk on the right outer end.
        "MRA": (t(220, fingers=1), "dr1", "gr1a", "mr1", b),
        "MRB": (t(220, fingers=1), "mr1", "gr1b", b, b),
        "MRC": (t(220, fingers=1), "dr3", "gr3a", "mr3", b),
        "MRD": (t(355, fingers=3), "mr3", "gr3b", b, b),
    }
    stick = placed_rows_testing.frame_of(
        f't0 := rail(net("{b}"))',
        'odd_ord := row("MO1", sd = "up")',
        'odd_ord2 := row("MO2", sd = "down")',
        f't1 := rail(net("{b}"))',
        'left_one := row("ML1", sd = "up", butted = True)',
        f't2 := rail(net("{b}"))',
        'left_three := row("ML3", sd = "down", butted = True)',
        f't3 := rail(net("{b}"))',
        'right_one := row("MRA . MRB", sd = "up", butted = True)',
        f't4 := rail(net("{b}"))',
        'right_three := row("MRC ~ MRD", sd = "down", butted = True)',
        f't5 := rail(net("{b}"))',
    )
    return _Rows(
        _block(f"flared_odd_and_single_butts_{t.name}", devices),
        "",
        stick=stick,
    )


def _flared_dummies_butted_matched(t: _Kind) -> _Rows:
    """Narrow flared rows combining dummies > 0, butted=True, and matched
    groups (moderate_match), unmirrored and mirrored, 1-finger and 2-finger."""
    b = t.bulk
    devices: dict[str, _Device] = {
        "M1": (t(220, fingers=2), "d1", "g1", b, b),
        "M2": (t(220, fingers=2), "d2", "g2", b, b),
        "M3": (t(355, fingers=2), "d3", "g3", b, b),
        "M4": (t(355, fingers=2), "d4", "g4", b, b),
        "M5": (t(220, fingers=1), "d5", "g5", b, b),
        "M6": (t(220, fingers=1), "d6", "g6", b, b),
    }
    block = _block(
        f"flared_dummies_butted_matched_{t.name}",
        devices,
        pairs=(("M3", "M4"), ("M5", "M6")),
        matched=(("M1", "M2"), ("M3", "M4"), ("M5", "M6")),
    )
    picture = f"tap {b}\nM1 M2\ntap {b}\nM3 | M4\ntap {b}\nM5 | M6\ntap {b}"
    return _Rows(
        block,
        picture,
        dummies=((1, 1), (3, 2), (5, 1)),
        butted=(1, 3, 5),
    )


def _flared_mixed_run_385_joined_head(t: _Kind) -> _Rows:
    """Mixed-run 3-group 385 nm axis='shared' butted row with joined gate head:
    left has unmarked non-sharing boundaries (isolated ordinary middle group
    L1), right shares r1 and r2 into one butted run reaching the shared axis
    net tail, and L2/R2 share gate net g2 across the axis."""
    b = t.bulk
    devices: dict[str, _Device] = {
        "L0": (t(385), "la", "gl0", b, b),
        "L1": (t(385), "lc", "gl1", "lb", b),
        "L2": (t(385), "tail", "g2", "ld", b),
        "R2": (t(385), "tail", "g2", "r2", b),
        "R1": (t(385), "r2", "gr1", "r1", b),
        "R0": (t(385), "r1", "gr0", b, b),
    }
    block = _block(
        f"flared_mixed_run_385_joined_head_{t.name}",
        devices,
        mirrored=(("L0", "R0"), ("L1", "R1"), ("L2", "R2")),
    )
    return _Rows(
        block,
        f"tap {b}\nL0 L1 L2 | R2 R1 R0\ntap {b}",
        butted=(1,),
    )


def _flared_mixed_run_385_830_axis(t: _Kind) -> _Rows:
    """Newly admitted mixed-run straight-axis row 385 385 ~ 830 nm: bulk-facing
    outer ends, unmarked first boundary sharing s1 on the left half only, and
    deduplicated centered 830 nm shared-axis cut at y = 305-525 nm."""
    b = t.bulk
    devices: dict[str, _Device] = {
        "L0": (t(385), "s1", "gl0", b, b),
        "L1": (t(385), "s2", "gl1", "s1", b),
        "L2": (t(830), "tail", "g2", "s2", b),
        "R2": (t(830), "tail", "g2", "rc", b),
        "R1": (t(385), "rc", "gr1", "rb", b),
        "R0": (t(385), "ra", "gr0", b, b),
    }
    block = _block(
        f"flared_mixed_run_385_830_axis_{t.name}",
        devices,
        mirrored=(("L0", "R0"), ("L1", "R1"), ("L2", "R2")),
    )
    stick = placed_rows_testing.frame_of(
        f'top := rail(net("{b}"))',
        'mid := row("L0 L1 ~ L2 | R2 ~ R1 R0", sd = "up", butted = True)',
        f'bot := rail(net("{b}"))',
    )
    return _Rows(block, "", stick=stick)


def _flared_mixed_run_500_385_830_axis(t: _Kind) -> _Rows:
    """Case A-only newly admitted mixed-run straight-axis row
    500 500 ~ 385 ~ 830 nm (zero flared pads emitted anywhere in the row):
    bulk-facing outer ends, unmarked first boundary sharing `a` on the left half
    only, and deduplicated centered 830 nm shared-axis cut at y = 305-525 nm."""
    b = t.bulk
    devices: dict[str, _Device] = {
        "L0": (t(500), "a", "gl0", b, b),
        "L1": (t(500), "b", "gl1", "a", b),
        "L2": (t(385), "c", "gl2", "b", b),
        "L3": (t(830), "tail", "g3", "c", b),
        "R3": (t(830), "tail", "g3", "rd", b),
        "R2": (t(385), "rd", "gr2", "rc", b),
        "R1": (t(500), "rc", "gr1", "rb", b),
        "R0": (t(500), "ra", "gr0", b, b),
    }
    block = _block(
        f"flared_mixed_run_500_385_830_axis_{t.name}",
        devices,
        mirrored=(("L0", "R0"), ("L1", "R1"), ("L2", "R2"), ("L3", "R3")),
    )
    stick = placed_rows_testing.frame_of(
        f'top := rail(net("{b}"))',
        'mid := row("L0 L1 ~ L2 ~ L3 | R3 ~ R2 ~ R1 R0", sd = "up", butted = True)',
        f'bot := rail(net("{b}"))',
    )
    return _Rows(block, "", stick=stick)


def _flared_stepped_joins(t: _Kind) -> _Rows:
    """`~` and `.` stepped joins across Case B (220 ~ 300, 300 ~ 220, 220 . 300)
    and Case A (220 ~ 700, 220 . 700 ordinary; 220 ~ 830, 220 . 830, 385 ~ 890,
    385 . 890 butted), plus equal-width 220 . 220 forced-contact join."""
    b = t.bulk
    devices: dict[str, _Device] = {
        # Case B ordinary (~ and .) in both orientations.
        "BA1": (t(220), "mb1", "gb1", "sa1", b),
        "BA2": (t(300), "da2", "gb1", "mb1", b),
        "BB1": (t(300), "mb2", "gb2", "sb1", b),
        "BB2": (t(220), "db2", "gb2", "mb2", b),
        "BC1": (t(220), "mb3", "gb3", "sc1", b),
        "BC2": (t(300), "dc2", "gb3", "mb3", b),
        # Case A ordinary (220 ~ 700 and 220 . 700).
        "AO1": (t(220), "mo1", "go1", "so1", b),
        "AO2": (t(700), "do2", "go1", "mo1", b),
        "AO3": (t(220), "mo2", "go2", "so3", b),
        "AO4": (t(700), "do4", "go2", "mo2", b),
        # Equal-width forced contact (220 . 220 on internal series node).
        "EQ1": (t(220), "meq", "geq1", "seq1", b),
        "EQ2": (t(220), "deq2", "geq2", "meq", b),
        # Case B butted (220 ~ 300).
        "BT1": (t(220), "mbt1", "gbt1a", b, b),
        "BT2": (t(300), "mbt1", "gbt1b", b, b),
        # Case A butted (220 ~ 830, 220 . 830, 385 ~ 890, 385 . 890).
        "B8A": (t(220), "mb8a", "gb8aa", b, b),
        "B8B": (t(830), "mb8a", "gb8ab", b, b),
        "B8C": (t(220), "mb8c", "gb8ca", b, b),
        "B8D": (t(830), "mb8c", "gb8cb", b, b),
        "B9A": (t(385), "mb9a", "gb9aa", b, b),
        "B9B": (t(890), "mb9a", "gb9ab", b, b),
        "B9C": (t(385), "mb9c", "gb9ca", b, b),
        "B9D": (t(890), "mb9c", "gb9cb", b, b),
    }
    block = _block(
        f"flared_stepped_joins_{t.name}",
        devices,
        internal=("meq", "mb3", "mo2", "mb8c", "mb9c"),
    )
    picture = "\n".join(
        [
            f"tap {b}",
            "BA1 ~ BA2",
            "BB1 ~ BB2",
            "BC1 . BC2",
            "AO1 ~ AO2",
            "AO3 . AO4",
            "EQ1 . EQ2",
            f"tap {b}",
            "BT1 ~ BT2",
            f"tap {b}",
            "B8A ~ B8B",
            f"tap {b}",
            "B8C . B8D",
            f"tap {b}",
            "B9A ~ B9B",
            f"tap {b}",
            "B9C . B9D",
            f"tap {b}",
        ]
    )
    return _Rows(block, picture, butted=(8, 10, 12, 14, 16))


def _flared_bare_joins(t: _Kind) -> _Rows:
    """Bare uncontacted joins between narrow fingers (internal series nodes
    without `.` or `/`): ordinary 220 nm, butted 220 nm, and ordinary 355 nm
    turned down."""
    b = t.bulk
    devices: dict[str, _Device] = {
        "M1": (t(220), "mid1", "g1", "s1", b),
        "M2": (t(220), "d2", "g2", "mid1", b),
        "M3": (t(220), "mid2", "g3", b, b),
        "M4": (t(220), "mid2", "g4", b, b),
        "M5": (t(355), "mid3", "g5", "s5", b),
        "M6": (t(355), "d6", "g6", "mid3", b),
    }
    block = _block(
        f"flared_bare_joins_{t.name}",
        devices,
        internal=("mid1", "mid2", "mid3"),
    )
    stick = placed_rows_testing.frame_of(
        f't0 := rail(net("{b}"))',
        'r1 := row("M1 M2", sd = "up")',
        f't1 := rail(net("{b}"))',
        'r2 := row("M3 M4", sd = "up", butted = True)',
        f't2 := rail(net("{b}"))',
        'r3 := row("M5 M6", sd = "down")',
        f't3 := rail(net("{b}"))',
    )
    return _Rows(block, "", stick=stick)


def _flared_allow_min_space(t: _Kind, layers: tuple[str, ...]) -> _Rows:
    """Narrow flared equal-width and stepped rows under `allow_min_space` for
    `poly`, `diff`, or both."""
    b = t.bulk
    tag = "_".join(layers)
    devices: dict[str, _Device] = {
        "M1": (t(220, fingers=2), "d1", "g1", "s1", b),
        "M2": (t(220, fingers=2), "d2", "g2", b, b),
        "S1": (t(220), "ms1", "gs1", "ss1", b),
        "S2": (t(300), "ds2", "gs1", "ms1", b),
        "S3": (t(300), "ms2", "gs2", "ss3", b),
        "S4": (t(220), "ds4", "gs2", "ms2", b),
        "B1": (t(220), "mb1", "gb1a", b, b),
        "B2": (t(300), "mb1", "gb1b", b, b),
        "A1": (t(220), "ma1", "ga1", "sa1", b),
        "A2": (t(700), "da2", "ga1", "ma1", b),
    }
    layers_arg = ", ".join(f'"{layer}"' for layer in layers)
    stick = placed_rows_testing.frame_of(
        f't0 := rail(net("{b}"))',
        'ord := row("M1", sd = "up")',
        'step_up := row("S1 ~ S2", sd = "down")',
        'step_dn := row("S3 ~ S4", sd = "up")',
        'case_a := row("A1 ~ A2", sd = "down")',
        f't1 := rail(net("{b}"))',
        'butt := row("M2", sd = "up", butted = True)',
        f't2 := rail(net("{b}"))',
        'butt_step := row("B1 ~ B2", sd = "down", butted = True)',
        f't3 := rail(net("{b}"))',
        statements=[
            f'allow_min_space(layers = [{layers_arg}], why = "narrow flare test")'
        ],
    )
    return _Rows(
        _block(f"flared_allow_min_space_{tag}_{t.name}", devices),
        "",
        stick=stick,
    )


def _flared_sd_down(t: _Kind) -> _Rows:
    """Narrow flared rows explicitly turned `sd = "down"`: 220 and 355 nm
    ordinary and butted, single- and multi-finger, plus a Case B step."""
    b = t.bulk
    devices: dict[str, _Device] = {
        "M1": (t(220, fingers=1), "d1", "g1", "s1", b),
        "M2": (t(220, fingers=2), "d2", "g2", b, b),
        "M3": (t(355, fingers=3), "d3", "g3", "s3", b),
        "M4": (t(220, fingers=2), "d4", "g4", b, b),
        "S1": (t(220), "ms", "gs", "ss1", b),
        "S2": (t(300), "ds2", "gs", "ms", b),
    }
    stick = placed_rows_testing.frame_of(
        f't0 := rail(net("{b}"))',
        'r1 := row("M1", sd = "down")',
        'r2 := row("M2", sd = "down")',
        'r3 := row("M3", sd = "down")',
        'r4 := row("S1 ~ S2", sd = "down")',
        f't1 := rail(net("{b}"))',
        'r5 := row("M4", sd = "down", butted = True)',
        f't2 := rail(net("{b}"))',
    )
    return _Rows(_block(f"flared_sd_down_{t.name}", devices), "", stick=stick)


def _flared_opposite_implant(n: _Kind, p: _Kind) -> _Rows:
    """Opposite-implant narrow flared neighbors: butted 220 nm PMOS beside
    ordinary 220 nm NMOS, butted 220 nm NMOS beside ordinary 220 nm PMOS, and
    ordinary 220 nm PMOS beside ordinary 220 nm NMOS."""
    devices: dict[str, _Device] = {
        "MP1": (p(220, fingers=2), "y1", "a1", "vdd", "vdd"),
        "MN1": (n(220, fingers=2), "y1", "a1", "vss", "vss"),
        "MN2": (n(220, fingers=2), "y2", "a2", "vss", "vss"),
        "MP2": (p(220, fingers=2), "y2", "a2", "vdd", "vdd"),
        "MP3": (p(355, fingers=2), "y3", "a3", "vdd", "vdd"),
        "MN3": (n(220, fingers=2), "y3", "a3", "vss", "vss"),
    }
    picture = "tap vdd\nMP1\nMN1\ntap vss\nMN2\nMP2\ntap vdd\nMP3\nMN3\ntap vss"
    return _Rows(_block("flared_opposite_implant", devices), picture, butted=(1, 4))


def _flared_ring_tap_distance(n: _Kind) -> _Rows:
    """A 220 nm flared NMOS row inside a guard ring near gf180mcuD's 20 um
    tap-distance limit (DF.13/DF.14): 50 fingers (~43 um wide > 2 * 20 um)
    spaced 18 um from top and bottom guard-ring rails."""
    devices: dict[str, _Device] = {
        "MN1": (n(220, fingers=50), "out", "inp", "vss", "vss"),
    }
    stick = placed_rows_testing.frame_of(
        'top_ring := rail(net("vss"))',
        'nmos := row("MN1", sd = "up")',
        'bot_ring := rail(net("vss"), ring = top_ring)',
        statements=[
            "exact_gap(top_ring, nmos, 18000)",
            "exact_gap(nmos, bot_ring, 18000)",
        ],
    )
    return _Rows(_block("flared_ring_tap_distance", devices), "", stick=stick)


_UNTAKEN_OUTER_220_SCRIPT = """
def layout():
    nmos = row("nmos", "MNA | MNB", sd = "down")
    place_rows([
        nmos,
        rail("ground", net("vss")),
    ])
    g_acc = access("nmos.g.gate.access", gate(nmos, net("g"))[0], layer = "m2", side = "up")
    for k, contact in enumerate(contacts(nmos, net("vss"))):
        r = route_point("ground.rail.%d" % k, source = "ground.rail")
        name = "nmos.vss.sd.strap" if k == 0 else "nmos.vss.sd.strap.%d" % (k + 1)
        segment(name, contact, r, layer = "m1", direction = "down")
    g_end = route_point("ground.rail.right.end", source = "ground.rail")
    g_land = via("ground.landing", bottom = "m1", top = "m3")
    via_g = via("via.G.top+2", bottom = "m2", top = "m3")
    eg_t = boundary("edge.G.top", layer = "m3", side = "top")
    es_t = boundary("edge.S.top", layer = "m3", side = "top")
    eg_b = boundary("edge.G.bottom", layer = "m3", side = "bottom")
    es_b = boundary("edge.S.bottom", layer = "m3", side = "bottom")
    segment("rail.ground.right", g_end, g_land, layer = "m1", direction = "right", continues = True)
    segment("wire.top+2.G", via_g, g_acc.landing, layer = "m2", direction = "right")
    wg_t = segment("wire.G.top", via_g, eg_t, layer = "m3", direction = "up")
    ws_t = segment("wire.S.top", g_land, es_t, layer = "m3", direction = "up")
    wg_b = segment("wire.G.bottom", eg_b, via_g, layer = "m3", direction = "up")
    ws_b = segment("wire.S.bottom", es_b, g_land, layer = "m3", direction = "up")
    top_to_bottom(via_g, bound(nmos), name = "order.nmos.via_g")
    left_to_right(wg_b, g_land, layers = ["m3"], name = "order.wg_b.g_land")
    left_to_right(wg_b, ws_b, layers = ["m3"], name = "order.wg_b.ws_b")
    left_to_right(wg_b, ws_t, layers = ["m3"], name = "order.wg_b.ws_t")
    left_to_right(wg_t, ws_t, layers = ["m3"], name = "order.wg_t.ws_t")
    return interface(
        exports = [
            expose(port("g"), run(wg_t)),
            expose(port("vss"), run(ws_t)),
        ],
    )
"""


def _flared_untaken_outer_220(pdk: pdk_lib.Pdk) -> _Case:
    """Routed 220 nm mirrored pair on gf180mcuD whose outer flared drains are
    left open (`no_connect`) and untaken: verifies untaken_pads grows their m1
    pads within the flared region's bounding box to satisfy M1.3 (strict DRC
    with no M1.3 exemption)."""
    n = _Kind(pdk, nmos=True)
    devices: dict[str, _Device] = {
        "MNA": (n(220), "da", "g", "vss", "vss"),
        "MNB": (n(220), "db", "g", "vss", "vss"),
    }
    block = _block(
        "flared_untaken_outer_220",
        devices,
        pairs=(("MNA", "MNB"),),
        left_open=("da", "db"),
    )
    cell, _ = placed_rows_testing.draw_script(
        block,
        pdk,
        _UNTAKEN_OUTER_220_SCRIPT,
        label="//ledare/layout:flared_untaken_outer_220",
        descriptors=placed_rows_testing.runfile(_CASES_DESCRIPTORS),
        name="flared_untaken_outer_220.stk.star",
    )
    return _Case(block, cell, strict_m1_area=True)


def _sky130_straight_420_guard(t: _Kind) -> _Rows:
    """Legal straight 420 nm NMOS/PMOS ordinary and butted guard on sky130A."""
    b = t.bulk
    devices: dict[str, _Device] = {
        "M1": (t(420, fingers=1), "d1", "g1", b, b),
        "M2": (t(420, fingers=2), "d2", "g2", b, b),
        "M3": (t(420, fingers=3), "d3", "g3", "s3", b),
        "B1": (t(420, fingers=2), "db1", "gb1", b, b),
        "B2": (t(420, fingers=1), "db2", "gb2", b, b),
    }
    picture = f"tap {b}\nM1\nM2\nM3\ntap {b}\nB1\ntap {b}\nB2\ntap {b}"
    return _Rows(
        _block(f"straight_420_guard_{t.name}", devices),
        picture,
        dummies=((5, 1),),
        butted=(5, 7),
    )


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
            cell, _, problems = _place_and_check(case, pdk)
            return _Case(case.block, cell, problems=tuple(problems))

        return lay_out

    cases: dict[str, Callable[[], _Case]] = {}
    for name, one in _ONE.items():
        for t in (n, p):
            cases[f"{name}_{t.name}"] = rows(functools.partial(one, t))
    for name, both in _BOTH.items():
        cases[name] = rows(functools.partial(both, n, p))

    def framed() -> _Case:
        case = _framed(n, p)
        cell, placed, problems = _place_and_check(
            case,
            pdk,
            path=_TESTDATA / "rows_check_framed.stk",
            name="rows_check_framed.stk",
        )
        # A diagram's ring is named by its top rail.
        self_rings = [r.name for r in placed.rows.rings]
        if self_rings != ["lt", "rt"]:
            problems.append(f"the frames' rings are {self_rings}")
        return _Case(case.block, cell, problems=tuple(problems))

    cases["rings_in_frames"] = framed

    if pdk.name == "gf180mcuD":
        for t in (n, p):
            cases[f"flared_boundaries_{t.name}"] = rows(
                functools.partial(_flared_boundaries, t)
            )
            cases[f"flared_butted_boundaries_{t.name}"] = rows(
                functools.partial(_flared_butted_boundaries, t)
            )
            cases[f"flared_odd_and_single_butts_{t.name}"] = rows(
                functools.partial(_flared_odd_and_single_butts, t)
            )
            cases[f"flared_dummies_butted_matched_{t.name}"] = rows(
                functools.partial(_flared_dummies_butted_matched, t)
            )
            cases[f"flared_mixed_run_385_joined_head_{t.name}"] = rows(
                functools.partial(_flared_mixed_run_385_joined_head, t)
            )
            cases[f"flared_stepped_joins_{t.name}"] = rows(
                functools.partial(_flared_stepped_joins, t)
            )
            cases[f"flared_bare_joins_{t.name}"] = rows(
                functools.partial(_flared_bare_joins, t)
            )
            cases[f"flared_sd_down_{t.name}"] = rows(
                functools.partial(_flared_sd_down, t)
            )
        cases["flared_mixed_run_385_830_axis_n"] = rows(
            functools.partial(_flared_mixed_run_385_830_axis, n)
        )
        cases["flared_mixed_run_500_385_830_axis_n"] = rows(
            functools.partial(_flared_mixed_run_500_385_830_axis, n)
        )
        for layers in (("poly",), ("diff",), ("poly", "diff")):
            tag = "_".join(layers)
            cases[f"flared_allow_min_space_{tag}_n"] = rows(
                functools.partial(_flared_allow_min_space, n, layers)
            )
        cases["flared_opposite_implant"] = rows(
            functools.partial(_flared_opposite_implant, n, p)
        )
        cases["flared_ring_tap_distance"] = rows(
            functools.partial(_flared_ring_tap_distance, n)
        )
        cases["flared_untaken_outer_220"] = functools.partial(
            _flared_untaken_outer_220, pdk
        )
    elif pdk.name == "sky130A":
        for t in (n, p):
            cases[f"straight_420_guard_{t.name}"] = rows(
                functools.partial(_sky130_straight_420_guard, t)
            )
    return cases


# The cases whose rows sky130A's 6 um refuses, 7.03 and 7.14 um from their
# taps, which draw it at Magic's 15 um, which its DRC checks; every other
# case draws at the descriptor's (decisions/rows.md, "A fixture of
# Ledare's whose subject isn't the tap distance ...").
AT_15_UM = frozenset({"cascode", "strongarm"})


def case_pdk(name: str, case: str) -> pdk_lib.Pdk:
    """PDK `name` as case `case` draws it."""
    return fixture_pdk(name) if case in AT_15_UM else pdk_testing.load(name)


def _drawn_cases(name: str) -> dict[str, tuple[pdk_lib.Pdk, Callable[[], _Case]]]:
    """Every case on PDK `name`, by name, with the PDK that it draws."""
    descriptor, fifteen = _cases(pdk_testing.load(name)), _cases(fixture_pdk(name))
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
# count, not where, so `check_placed_rows` checks that every "m1" below the
# least area is a contact's, and nothing else of "m1" is exempt (not
# SKY130's least area of holes, met1.7).
_UNLANDED = re.compile(r"\b(met1\.6|m1\.6|M1\.3)\b")


@dataclass
class _Result:
    """A case's layout and what DRC said of it, or why it has no layout."""

    error: str = ""
    cell: Cell | None = None
    drc: reports_pb2.DrcReport | None = None
    problems: tuple[str, ...] = ()
    strict_m1_area: bool = False

    def broken(self) -> list[reports_pb2.DrcRule]:
        """The DRC rules that the layout breaks, exempting "m1"'s least area
        (`_UNLANDED`) on unrouted cases alone."""
        if self.drc is None:
            return []
        return [
            rule
            for rule in self.drc.rules
            if rule.violations
            and (self.strict_m1_area or not _UNLANDED.search(rule.description))
        ]


def _check(
    pdk: pdk_lib.Pdk,
    name: str,
    make: Callable[[], _Case],
    workdir: Path,
    outputs: Path,
) -> _Result:
    """Lays out case `name` and runs DRC on it in `workdir`, with its GDS,
    and the tools' reports if it fails, in `outputs`."""
    try:
        case = make()
    except LayoutError as error:
        return _Result(error=str(error))
    cell = case.cell
    workdir.mkdir(parents=True)
    path = workdir / f"{name}.gds"
    gds.write(cell, Tech(pdk), path)
    shutil.copy(path, outputs)
    drc = drc_check.drc_report(pdk, path, workdir / "drc")
    result = _Result(
        cell=cell,
        drc=drc,
        problems=case.problems,
        strict_m1_area=case.strict_m1_area,
    )
    if result.broken():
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
        """Cases `names` lay out, without DRC violations but of "m1"'s
        least area."""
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

    def test_flared_narrow_rows(self) -> None:
        """Flared narrow rows on gf180mcuD (boundary widths, ordinary and
        butted, odd multi-finger and left-/right-only butts, dummies + butted
        + matched, mixed-run 385 nm axis='shared' with joined head, mixed-run
        385 385 ~ 830 and Case A-only 500 500 ~ 385 ~ 830 straight-axis rows,
        untaken outer contact M1.3, ~ and . stepped joins, bare uncontacted
        joins, allow_min_space, sd='down', opposite-implant neighbors, and guard
        ring near tap-distance limit), and straight 420 nm guards on sky130A."""
        if PDK == "sky130A":
            self._passes("straight_420_guard_n", "straight_420_guard_p")
            for name in ("straight_420_guard_n", "straight_420_guard_p"):
                cell = self.results[name].result().cell
                assert cell is not None
                diff_heights = {
                    s.rect.height for _, s in cell.flat() if s.layer == "diff"
                }
                self.assertEqual(diff_heights, {420}, name)
            return
        if PDK != "gf180mcuD":
            self.skipTest(
                f"narrow flared qualification cases are for gf180mcuD ({PDK})"
            )
        self._passes(
            "flared_boundaries_n",
            "flared_boundaries_p",
            "flared_butted_boundaries_n",
            "flared_butted_boundaries_p",
            "flared_odd_and_single_butts_n",
            "flared_odd_and_single_butts_p",
            "flared_dummies_butted_matched_n",
            "flared_dummies_butted_matched_p",
            "flared_mixed_run_385_joined_head_n",
            "flared_mixed_run_385_joined_head_p",
            "flared_mixed_run_385_830_axis_n",
            "flared_mixed_run_500_385_830_axis_n",
            "flared_stepped_joins_n",
            "flared_stepped_joins_p",
            "flared_bare_joins_n",
            "flared_bare_joins_p",
            "flared_allow_min_space_poly_n",
            "flared_allow_min_space_diff_n",
            "flared_allow_min_space_poly_diff_n",
            "flared_sd_down_n",
            "flared_sd_down_p",
            "flared_opposite_implant",
            "flared_ring_tap_distance",
            "flared_untaken_outer_220",
        )
        # Mixed-run newly admitted straight-axis rows: single deduplicated
        # centered 830 nm shared-axis cut at y = 305-525 nm relative to row y0.
        for name, zero_flared in (
            ("flared_mixed_run_385_830_axis_n", False),
            ("flared_mixed_run_500_385_830_axis_n", True),
        ):
            cell = self.results[name].result().cell
            assert cell is not None
            tail_cuts = [
                s.rect
                for _, s in cell.flat()
                if s.layer == "contact" and s.net == "tail"
            ]
            self.assertEqual(len(tail_cuts), 1, f"{name}: {tail_cuts}")
            diff_y0 = min(s.rect.y0 for _, s in cell.flat() if s.layer == "diff")
            cut = tail_cuts[0]
            self.assertEqual(
                (cut.y0 - diff_y0, cut.y1 - diff_y0),
                (305, 525),
                f"{name}: expected centered 830 nm cut at y=305..525",
            )
            if zero_flared:
                heights = {s.rect.height for _, s in cell.flat() if s.layer == "diff"}
                self.assertEqual(heights, {385, 500, 830}, name)
        # Bare joins have zero contacts on their internal series nets.
        for name in ("flared_bare_joins_n", "flared_bare_joins_p"):
            cell = self.results[name].result().cell
            assert cell is not None
            for net in ("mid1", "mid2", "mid3"):
                cuts = [
                    s.rect
                    for _, s in cell.flat()
                    if s.layer == "contact" and s.net == net
                ]
                self.assertEqual(cuts, [], f"{name}: {net} must be bare uncontacted")
        # Untaken outer 220 nm contacts: strict M1.3 DRC clean and grown pads.
        untaken_result = self.results["flared_untaken_outer_220"].result()
        assert untaken_result.drc is not None
        assert untaken_result.cell is not None
        self.assertEqual(untaken_result.drc.violations, 0, untaken_result.drc)
        min_area = Tech(pdk_testing.load(PDK)).area("m1")
        for net in ("da", "db"):
            pads = [
                s.rect
                for _, s in untaken_result.cell.flat()
                if s.layer == "m1" and s.net == net
            ]
            self.assertEqual(len(pads), 1, f"{net}: {pads}")
            self.assertGreaterEqual(pads[0].area, min_area, f"{net}: {pads[0]}")
        # Left-only and right-only butts each have exactly one butted tap on
        # their respective side (identified by taps that touch diff).
        odd_cell = self.results["flared_odd_and_single_butts_n"].result().cell
        assert odd_cell is not None
        diffs = [s.rect for _, s in odd_cell.flat() if s.layer == "diff"]
        butted_taps = [
            s.rect
            for _, s in odd_cell.flat()
            if s.layer == "tap" and any(s.rect.touches(d) for d in diffs)
        ]
        left_butts = [
            t for t in butted_taps if any(t.x1 == d.x0 and t.touches(d) for d in diffs)
        ]
        right_butts = [
            t for t in butted_taps if any(t.x0 == d.x1 and t.touches(d) for d in diffs)
        ]
        self.assertEqual(
            len(left_butts), 2, f"expected 2 left-only butts: {butted_taps}"
        )
        self.assertEqual(
            len(right_butts), 2, f"expected 2 right-only butts: {butted_taps}"
        )

    def test_nitride_poly_cuts_are_apart(self) -> None:
        """SKY130's npc, which Magic's DRC ignores, is merged or apart
        (npc.2), also where mirrored halves of a row meet."""
        tech = Tech(pdk_testing.load(PDK))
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
    PDK = sys.argv[1]
    del sys.argv[1]
    unittest.main()
