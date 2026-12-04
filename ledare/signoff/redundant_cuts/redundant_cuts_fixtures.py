# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The redundant cuts' fixtures (fixture_files.py): shapes made up for the
check by sky130A's via1, each cell with a circuit of no module, as the
check reads none; the inverter of Ledare's layout tests drawn on both PDKs;
and a lowered layout whose statement names the vias that keep one cut.

Pads of m1 and m2 over each other, a via1 and its ends' enclosures tall, of
net a, with via1s from their left end (`_pad`):

- `pad_enough`, `pad_short`: long enough for two cuts, and a grid step too
  short for them, each with one cut; `pad_two`, 10 um long with two cuts;
  `pad_long`, 10 um long with one.
- `touching`: two m2 shapes that touch over one m1, two via1s between.
- `unlanded`: a via1 over m1 alone.
- `two_nets`: two pads of two nets that touch, each with one via1.
- `two_pads`: two pads of one net, each with one via1.
- `stated`: a pad whose cell states that a keeps single cuts.
- `placed_child`: a parent of its own pad of net b that places `stated`.
- `named_via`: a parent that places, turned a quarter, mirrored and moved,
  a pad whose statement names the via that drew its cut; `other_via`, a
  pad whose statement names another via than the one that drew it.
- `flattened_<k>_bare`, `flattened_<k>_own`: a pad of the cell's own and a
  subcell's pad whose statement covers it, flattened into the cell at the
  k-th of `TURNS`, without and with the cell's own statement.
- `vias_named_<k>`: the cell's own vias named `first/v` and `v:1`, each
  named by a statement of the cell's, and the subcell `first`'s via named
  `v`, by its own, the subcell at the k-th of `TURNS`; `vias_bare_<k>`,
  the cell's `first/v` named by no statement of the cell's.

The lowered layouts, `draw/lowering_cases/segment_cases.rs`'s `three_vias`
drawn and finished through `:three_vias_fixture`, whose statement keeps
single cuts at the vias vp and vq (`three_vias_both`), or vp alone
(`three_vias_vp`), on both PDKs, and the inverter (`inverter`).
"""

from __future__ import annotations

import os
import subprocess
import tempfile
from collections.abc import Callable
from pathlib import Path

from python.runfiles import runfiles

from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2, subcells
from ledare.layout.cell import Cell, NamedCut, Shape, SingleCutsStatement
from ledare.layout.geometry import Rect, Transform
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.runfiles import own_path
from ledare.schematic.schematic import Block, Netlist, ground, inp, out, supply
from ledare.signoff import fixture_files, placed_rows
from ledare.signoff.fixture_files import Fixture

_THREE_VIAS = own_path("ledare/layout/draw/lowering_cases/three_vias_fixture")
_THREE_VIAS_ENV = {
    "GF180MCUD": own_path("pdks/gf180mcuD/gf180mcuD.binpb"),
    "SKY130A": own_path("pdks/sky130A/sky130A.binpb"),
    "LOWER": own_path("ledare/layout/routing/lowering/program/lower"),
}

# A flattened subcell's placements: turned 180, mirrored, and turned a
# quarter, mirrored or not.
TURNS = (
    Transform(5000, 3000, 180, False),
    Transform(5000, 3000, 0, True),
    Transform(5000, 3000, 90, True),
    Transform(5000, 3000, 270, False),
)


class _Via1:
    """sky130A's via1: its size and space, and the enclosure of it by m1
    and by m2, the same on its sides and on its ends."""

    def __init__(self) -> None:
        tech = Tech(pdk_testing.load("sky130A"))
        self.size, self.space = tech.cut("via1").size_nm, tech.cut("via1").space_nm
        enclosure = tech.enclosure("m1", "via1")
        assert tech.enclosure("m2", "via1") == enclosure
        self.sides, self.ends = enclosure.sides, enclosure.ends


def _pad(
    v: _Via1,
    length: int,
    cuts: int = 1,
    stated: tuple[SingleCutsStatement, ...] = (),
    named: tuple[str, ...] = (),
) -> Cell:
    """m1 and m2 over each other, `length` long and a via1 and its ends'
    enclosures tall, of net a, with `cuts` via1s from its left end, via1's
    space apart, each enclosed by the ends along x; `stated`, the cell's
    statements of nets that keep single cuts, and `named`, the vias that
    drew its first cuts, in turn, as the cell records them."""
    cell = Cell("pad")
    height = v.size + 2 * v.sides
    for layer in ("m1", "m2"):
        cell.add(layer, Rect(0, 0, length, height), "a")
    for i in range(cuts):
        x = v.ends + i * (v.size + v.space)
        cut = Rect(x, v.sides, x + v.size, v.sides + v.size)
        cell.add("via1", cut, "a")
        if i < len(named):
            cell.named_cuts.append(NamedCut(named[i], Shape("via1", cut, "a")))
    cell.single_cuts = list(stated)
    cell.freeze()
    return cell


def _cell(make: Callable[[_Via1], Cell]) -> fixture_files.Case:
    """The cell that `make` draws by sky130A's via1, on the case's PDK, with
    a circuit of no module."""

    def case(name: str) -> Fixture:
        pdk = pdk_testing.load(name)
        return Fixture(make(_Via1()).library(pdk.name), circuit_pb2.Package(), pdk)

    return case


def _enough(v: _Via1) -> int:
    return 2 * v.ends + 2 * v.size + v.space


def _touching(v: _Via1) -> Cell:
    length = 4000
    cell = Cell("touching")
    height = v.size + 2 * v.sides
    cell.add("m1", Rect(0, 0, length, height), "a")
    cell.add("m2", Rect(0, 0, length // 2, height), "a")
    cell.add("m2", Rect(length // 2, 0, length, height), "a")
    for x in (v.ends, length - v.ends - v.size):
        cell.add("via1", Rect(x, v.sides, x + v.size, v.sides + v.size), "a")
    cell.freeze()
    return cell


def _unlanded(v: _Via1) -> Cell:
    cell = Cell("unlanded")
    cell.add("m1", Rect(0, 0, 2000, 300), "a")
    cell.add("via1", Rect(v.ends, v.sides, v.ends + v.size, v.sides + v.size), "a")
    cell.freeze()
    return cell


def _two_nets(v: _Via1) -> Cell:
    length = _enough(v)
    cell = Cell("touching_nets")
    height = v.size + 2 * v.sides
    for net, x in (("a", 0), ("b", length)):
        for layer in ("m1", "m2"):
            cell.add(layer, Rect(x, 0, x + length, height), net)
        cut = x + v.ends
        cell.add("via1", Rect(cut, v.sides, cut + v.size, v.sides + v.size), net)
    cell.freeze()
    return cell


def _two_pads(v: _Via1) -> Cell:
    cell = Cell("two")
    height = v.size + 2 * v.sides
    for y in (0, 2000):
        for layer in ("m1", "m2"):
            cell.add(layer, Rect(0, y, 1000, y + height), "a")
        cell.add(
            "via1",
            Rect(v.ends, y + v.sides, v.ends + v.size, y + v.sides + v.size),
            "a",
        )
    cell.freeze()
    return cell


def _placed_child(v: _Via1) -> Cell:
    child = _pad(v, 1000, stated=(SingleCutsStatement(("a",), "the child's reason"),))
    parent = Cell("parent")
    parent.place("X1", child)
    height = v.size + 2 * v.sides
    for layer in ("m1", "m2"):
        parent.add(layer, Rect(0, 2000, 1000, 2000 + height), "b")
    parent.add(
        "via1",
        Rect(v.ends, 2000 + v.sides, v.ends + v.size, 2000 + v.sides + v.size),
        "b",
    )
    parent.freeze()
    return parent


def _named_via(v: _Via1) -> Cell:
    child = _pad(
        v,
        1000,
        stated=(SingleCutsStatement(("a",), "the child's reason", ("v",)),),
        named=("v",),
    )
    parent = Cell("parent")
    parent.place("X1", child).orient(rotation=90, mirror=True).move(5000, 7000)
    parent.freeze()
    return parent


def _other_via(v: _Via1) -> Cell:
    return _pad(
        v, 1000, stated=(SingleCutsStatement(("a",), "a reason", ("w",)),), named=("v",)
    )


def _flattened(turn: Transform, own: bool) -> Callable[[_Via1], Cell]:
    def make(v: _Via1) -> Cell:
        height = v.size + 2 * v.sides
        sub = _pad(v, 1000, stated=(SingleCutsStatement(("a",), "the subcell's"),))
        sub.subcell = True
        top = Cell("pad")
        for layer in ("m1", "m2"):
            top.add(layer, Rect(0, 8000, 1000, 8000 + height), "a")
        top.add(
            "via1",
            Rect(v.ends, 8000 + v.sides, v.ends + v.size, 8000 + v.sides + v.size),
            "a",
        )
        top.single_cuts = [SingleCutsStatement(("a",), "the cell's")] if own else []
        top.place("first", sub).transform = turn
        subcells.flatten(top, circuit_pb2.Module())
        top.freeze()
        return top

    return make


def _vias(turn: Transform, named: bool) -> Callable[[_Via1], Cell]:
    def make(v: _Via1) -> Cell:
        height = v.size + 2 * v.sides
        sub = _pad(
            v,
            1000,
            stated=(SingleCutsStatement(("a",), "the subcell's via", ("v",)),),
            named=("v",),
        )
        sub.subcell = True
        top = Cell("pad")
        rows = ((8000, "first/v"), (12000, "v:1")) if named else ((8000, "first/v"),)
        for y, name in rows:
            for layer in ("m1", "m2"):
                top.add(layer, Rect(0, y, 1000, y + height), "a")
            cut = top.add(
                "via1",
                Rect(v.ends, y + v.sides, v.ends + v.size, y + v.sides + v.size),
                "a",
            )
            top.named_cuts.append(NamedCut(name, cut))
        if named:
            top.single_cuts = [
                SingleCutsStatement(("a",), "the cell's via", ("first/v",)),
                SingleCutsStatement(("a",), "the cell's other via", ("v:1",)),
            ]
        top.place("first", sub).transform = turn
        subcells.flatten(top, circuit_pb2.Module())
        top.freeze()
        return top

    return make


def _three_vias(at: tuple[str, ...]) -> fixture_files.Case:
    """`draw/lowering_cases/segment_cases.rs`'s `three_vias`, its statement
    keeping single cuts at the vias `at`, lowered and finished by
    `:three_vias_fixture`."""

    def case(name: str) -> Fixture:
        pdk = pdk_testing.load(name)
        files = runfiles.Create()
        located = files.Rlocation(_THREE_VIAS) if files is not None else None
        if located is None or not Path(located).exists():
            raise FileNotFoundError(f"{_THREE_VIAS} is not in the runfiles")
        assert files is not None
        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory)
            cells_path = work / "cells.binpb"
            circuit_path = work / "circuit.binpb"
            ran = subprocess.run(
                [
                    located,
                    f"--pdk={pdk.name}",
                    *(f"--at={via}" for via in at),
                    "--why=a reason",
                    f"--cells={cells_path}",
                    f"--circuit={circuit_path}",
                ],
                capture_output=True,
                text=True,
                env={**os.environ, **files.EnvVars(), **_THREE_VIAS_ENV},
                check=False,
            )
            if ran.returncode != 0:
                output = (ran.stderr or ran.stdout).strip()
                raise RuntimeError(
                    f"three_vias_fixture on {pdk.name} ({', '.join(at)}) exited "
                    f"{ran.returncode}: {output}"
                )
            library = cell_pb2.Library.FromString(cells_path.read_bytes())
            package = circuit_pb2.Package.FromString(circuit_path.read_bytes())
        return Fixture(library, package, pdk)

    return case


def _inverter_block(pdk: pdk_lib.Pdk) -> Block:
    core = pdk.device_class("core")
    netlist = Netlist()
    w, l = 1000, core.min_length_nm
    netlist.add("MP", core.pmos(w=2 * w, l=l), d="y", g="a", s="vdd", b="vdd")
    netlist.add("MN", core.nmos(w=w, l=l), d="y", g="a", s="vss", b="vss")
    return netlist.build("inverter", [inp("a"), out("y"), supply("vdd"), ground("vss")])


def _inverter(name: str) -> Fixture:
    pdk = pdk_testing.load(name)
    block = _inverter_block(pdk)
    cell = placed_rows.of_block(block, "inverter.stk", pdk)
    return Fixture(cell.library(pdk.name), block.package, pdk)


CASES: dict[str, fixture_files.Case] = {
    "pad_enough": _cell(lambda v: _pad(v, _enough(v))),
    "pad_short": _cell(lambda v: _pad(v, _enough(v) - 5)),
    "pad_two": _cell(lambda v: _pad(v, 10_000, cuts=2)),
    "pad_long": _cell(lambda v: _pad(v, 10_000)),
    "touching": _cell(_touching),
    "unlanded": _cell(_unlanded),
    "two_nets": _cell(_two_nets),
    "two_pads": _cell(_two_pads),
    "stated": _cell(
        lambda v: _pad(v, 1000, stated=(SingleCutsStatement(("a",), "a reason"),))
    ),
    "placed_child": _cell(_placed_child),
    "named_via": _cell(_named_via),
    "other_via": _cell(_other_via),
    **{
        f"flattened_{k}_{'own' if own else 'bare'}": _cell(_flattened(turn, own))
        for k, turn in enumerate(TURNS)
        for own in (False, True)
    },
    **{
        f"vias_{'named' if named else 'bare'}_{k}": _cell(_vias(turn, named))
        for k, turn in enumerate(TURNS)
        for named in (False, True)
    },
    "three_vias_both": _three_vias(("vp", "vq")),
    "three_vias_vp": _three_vias(("vp",)),
    "inverter": _inverter,
}


if __name__ == "__main__":
    fixture_files.main(CASES)
