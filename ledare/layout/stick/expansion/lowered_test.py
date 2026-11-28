"""Remaining 12 tests of the expansion's fixtures expanded by `stick_expand` and
lowered (9 `LoweredTest` cases and 3 `SubcellReservedTest` cases; the first 110
cases have moved to Rust in `//ledare/layout/draw/lowering_cases` as
`expansion_e2_test`, `expansion_e3_test`, and `expansion_e4_test`):

- lone_terminal.stk: a wire that takes one terminal alone on its own metal,
  which `stick_expand` refuses, as the lowering refuses its pin that nothing
  meets;
- ends_when.stk: one diagram of both PDKs, a column within a row's ends on
  gf180mcuD and left of them on sky130A, by two `left_end` entries, each under
  its `when`, as the crossings' quad needs;
- strap_width.stk: a ground strap 1 um wide on m2 beside a narrow wire of its
  net on m2;
- strap_width_rows.stk: a strap 1 um wide between a capacitor and a resistor,
  one above the other;
- strap_pin_mim.stk: a strap on a MIM capacitor's bottom terminal alone, its
  pin, whose metal holds a via's pad from the metal above on gf180mcuD and not
  on sky130A, where `stick_expand` refuses it;
- strap_pins.stk: straps that are pins: a diode's and a strap between two rows'
  pieces, a strap beside a rail's piece between two columns, and a strap on one
  terminal alone, whose pin is the terminal's own metal;
- strap_span_joined.stk: a strap's pin between two columns that land among two
  resistors' bracketed terminals, the run's own piece between their vias;
- wire_pin_landed.stk: a wire's pin between two columns that land among two
  resistors' bracketed terminals, the run's own piece between their vias;
- cells_rail_pin_columns.stk: a wire on m1 that continues a row of cells' rail
  pin out through three columns on m2 beyond the cells, `a`, `c` and `b`, its
  pin between `a` and `b`: each piece of it a pin of its own, as pieces that
  continue a rail are;
- testdata/subcell_reserved.stk and testdata/subcell_mixed.stk: a row of cells
  that places a subcell holds the routing off the blocks that the subcell
  places, at any depth, each on the layers that its own cell fills, and off
  nothing of the subcell's own box.

Nothing is finished: the fixtures route a few nets of their blocks, so `finish`
would find the others open. That the lowering draws them is what the test
holds.
"""

from __future__ import annotations

import argparse
import subprocess
import sys
import tempfile
import unittest
from collections.abc import Sequence
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from ledare import units
from ledare.layout import abutment, cell_pb2, statements_pb2
from ledare.layout.cell import Edge
from ledare.layout.child_cells import ChildCell, ChildCells
from ledare.layout.fill import fill_exclusion
from ledare.layout.geometry import Rect, Transform
from ledare.layout.layout import Layout, NativeRows
from ledare.layout.model import part_pb2
from ledare.layout.routing.graph import Graph, Pin
from ledare.layout.routing.graph_messages import graph_of_message
from ledare.layout.routing.lowered import DrawnGraph, apply_lowering, objects_of
from ledare.layout.rows import placement_pb2
from ledare.layout.rows.declarations_pb2 import Declarations
from ledare.layout.statements import Stated
from ledare.layout.statements_messages import statement_of_message
from ledare.layout.stick import diagram
from ledare.layout.stick.expansion import expansion_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.intents import Mirrored, Symmetric
from ledare.schematic.schematic import (
    Block,
    Netlist,
    bias,
    ground,
    inp,
    out,
    supply,
)

PARAMETERS = "ledare.stick_expansion_test.ExpansionTestParameters"

# The test's files, by flag: set from the command line in `main` or by
# `//framework_tests:lowering_requests_record`.
FILES: dict[str, str] = {}


def _file(flag: str) -> str:
    found = runfiles.Create()
    assert found is not None
    path = found.Rlocation(FILES[flag])
    assert path is not None, flag
    return path


# The mirrored pairs that a fixture's rows mirror beyond the differential
# pair's, by fixture, which the test's block declares for it alone.
_PAIRS: dict[str, tuple[tuple[str, str], ...]] = {
    "gates_facing_mirrored": (("MA", "MB"), ("MC", "MD")),
    "frames_mirrored": (("MA", "MB"),),
}


def block(
    pdk: pdk_lib.Pdk,
    *,
    mirrored: bool = False,
    pairs: tuple[tuple[str, str], ...] = (),
) -> Block:
    """The fixtures' devices and nets (fixtures/circuit.txtpb), at the
    PDK's devices: a differential pair M1 and M2 on a tail M0, their loads
    M3 and M4, resistors R1 from outp to mid and R2 from mid to vss, a MIM
    capacitor C1 from outp to vss, and the NMOS MA to MD from outp and outn
    to vss, their gates on bias, as M0's are; the pair mirrored where
    ``mirrored``, and each of ``pairs``, as a row that mirrors them needs."""
    core = pdk.device_class("core")
    nmos = core.nmos(w=units.um(2), l=units.nm(500), fingers=2)
    pmos = core.pmos(w=units.um(2), l=units.nm(500), fingers=2)
    netlist = Netlist()
    netlist.add("M0", nmos, d="tail", g="bias", s="vss", b="vss")
    netlist.add(
        "M9",
        core.nmos(w=units.um(1), l=units.nm(500)),
        d="tail",
        g="bias",
        s="vss",
        b="vss",
    )
    netlist.add("M1", nmos, d="outn", g="inp", s="tail", b="vss")
    netlist.add("M2", nmos, d="outp", g="inn", s="tail", b="vss")
    netlist.add("M3", pmos, d="outn", g="outn", s="vdd", b="vdd")
    netlist.add("M4", pmos, d="outp", g="outn", s="vdd", b="vdd")
    for name, drain in (("MA", "outp"), ("MB", "outn"), ("MC", "outp"), ("MD", "outn")):
        netlist.add(name, nmos, d=drain, g="bias", s="vss", b="vss")
    unit = pdk.resistor_class("poly_high").resistor(l=units.um(2))
    netlist.add("R1", unit, a="outp", b="mid", body="vss")
    netlist.add("R2", unit, a="mid", b="vss", body="vss")
    cap = pdk.capacitor_class("mim").capacitor(w=units.um(5), l=units.um(5))
    netlist.add("C1", cap, a="outp", b="vss")
    if mirrored:
        netlist.add_intents(Mirrored(("M1", "M2")))
    for pair in pairs:
        netlist.add_intents(Mirrored(pair))
    return netlist.build(
        "stick_lowered",
        [
            inp("inp"),
            inp("inn"),
            bias("bias"),
            out("outp"),
            out("outn"),
            out("mid"),
            supply("vdd"),
            ground("vss"),
        ],
    )


# The fixtures whose rows of cells place the child block `stage`, of
# `cells_block`'s layout.
_CELLS = (
    "cells_flush",
    "cells_flush_unordered",
    "cells_half_turn_unordered",
    "cells_flush_both",
    "cells_flush_both_open",
    "cells_flush_pair",
    "cells_flush_wide",
    "cells_layers",
    "cells_lowered",
    "cells_through",
    "cells_upright",
    "cells_upright_between",
    "cells_upright_blocked",
    "cells_reserved",
    "cells_over_terminal",
    "cells_outside_ends",
    "cells_unordered_open",
    "cells_unordered_beside",
    "cells_unordered_across",
    "cells_mixed_layers",
    "cells_order_pin",
    "cells_most_gap_pin",
    "cells_most_gap_pin_tight",
    "cells_order_pin_shared",
    "cells_order_pin_shared_reversed",
    "cells_order_pin_via",
    "cells_twin_columns",
    "cells_twin_columns_turned",
    "cells_twin_mixed",
    "cells_pin_terminal",
    "cells_pin_wide",
    "cells_pin_wide_gap",
    "cells_rail_pin_columns",
)


# The fixtures' rows of cells' instances (`cells_block`): each one's child,
# by its name in fixtures/library.txtpb, and its ports' nets.
_INSTANCES: dict[str, tuple[str, dict[str, str]]] = {
    "X1": ("stage", {"a": "bias", "y": "mid", "vdd": "vdd", "vss": "vss"}),
    "X2": ("stage", {"a": "mid", "y": "tail", "vdd": "vdd", "vss": "vss"}),
    "X3": ("plug", {"vss": "vss"}),
    "X4": ("bar", {"vss": "vss"}),
    "X5": ("big", {"p": "bias"}),
    "X6": ("tab", {"vss": "vss"}),
    "X7": ("twin", {"l": "outp", "r": "outn", "p": "inp", "q": "inn"}),
    "XK": ("plank", {"p": "bias"}),
    "XS": ("strip", {"d": "tail", "h": "mid", "o": "bias", "s": "vss"}),
    "XU": ("strip", {"d": "tail", "h": "mid", "o": "bias", "s": "vss"}),
    "XV": ("strip", {"d": "tail", "h": "mid", "o": "bias", "s": "vss"}),
    "XW": ("strip", {"d": "tail", "h": "mid", "o": "bias", "s": "vss"}),
}


def cells_block(
    pdk: pdk_lib.Pdk, only: Sequence[str] | None = None
) -> tuple[Block, dict[str, str]]:
    """The block of the fixtures' rows of cells (fixtures/circuit.txtpb's
    instances) and the names of its children's modules, which their blocks'
    digests name, by their names in fixtures/library.txtpb: `stage`, an
    inverter of ports a, y, vdd and vss, placed as X1 from bias to mid and
    as X2 from mid to tail; `plug`, `bar` and `tab`, of a port vss, placed
    as X3, X4 and X6; `big`, of a port p, placed as X5 on bias; `twin`, of
    ports l, r, p and q, placed as X7 on outp, outn, inp and inn; `strip`,
    of ports s, h, d and o, placed as XS, XU, XV and XW on vss, mid, tail
    and bias, XS and XU a pair; `plank`, of a port p, placed as XK on
    bias; and `turn`, of ports u and w, and `tie`, of a port c, which the
    expansion's fixtures alone place.
    Each child's devices are its own business: the parent's rows place its
    cell. Where `only` names some of the instances, the block holds those
    alone, and the ports of their nets, as a diagram with subcells, which
    places every instance of its block, draws one (stick_format.md,
    "Subcells")."""
    core = pdk.device_class("core")
    nmos = core.nmos(w=units.um(1), l=units.nm(500))
    stage = Netlist()
    stage.add(
        "MP", core.pmos(w=units.um(2), l=units.nm(500)), d="y", g="a", s="vdd", b="vdd"
    )
    stage.add("MN", nmos, d="y", g="a", s="vss", b="vss")
    blocks = {
        "stage": stage.build(
            "stage", [inp("a"), out("y"), supply("vdd"), ground("vss")]
        )
    }
    for name, port in (
        ("plug", ground("vss")),
        ("bar", ground("vss")),
        ("tab", ground("vss")),
        ("big", out("p")),
    ):
        one = Netlist()
        net = port.name
        one.add("MN", nmos, d=net, g=net, s=net, b=net)
        blocks[name] = one.build(name, [port])
    twin = Netlist()
    twin.add("MN", nmos, d="p", g="l", s="q", b="r")
    blocks["twin"] = twin.build("twin", [inp("l"), inp("r"), out("p"), out("q")])
    turn = Netlist()
    turn.add("MN", nmos, d="u", g="w", s="u", b="u")
    blocks["turn"] = turn.build("turn", [inp("u"), out("w")])
    tie = Netlist()
    tie.add("MN", nmos, d="c", g="c", s="c", b="c")
    blocks["tie"] = tie.build("tie", [inp("c")])
    plank = Netlist()
    plank.add("MN", nmos, d="p", g="p", s="p", b="p")
    blocks["plank"] = plank.build("plank", [inp("p")])
    strip = Netlist()
    strip.add("MN", nmos, d="s", g="h", s="o", b="d")
    blocks["strip"] = strip.build("strip", [inp("d"), inp("h"), inp("o"), inp("s")])
    netlist = Netlist()
    placed = [name for name in _INSTANCES if only is None or name in only]
    for name in placed:
        child, nets = _INSTANCES[name]
        netlist.add(name, blocks[child], **nets)
    # The two strips a pair of the schematic's, which a row mirrors.
    if {"XS", "XU"} <= set(placed):
        netlist.add_intents(Symmetric(("XS", "XU")))
    used = {net for name in placed for net in _INSTANCES[name][1].values()}
    ports = [
        bias("bias"),
        inp("inp"),
        inp("inn"),
        out("outp"),
        out("outn"),
        out("mid"),
        out("tail"),
        supply("vdd"),
        ground("vss"),
    ]
    parent = netlist.build(
        "stick_lowered_cells", [port for port in ports if port.name in used]
    )
    return parent, {name: b.name for name, b in blocks.items()}


def children(modules: dict[str, str], pdk: str) -> ChildCells:
    """The children's cells, fixtures/library.txtpb's, drawn on gf180mcuD,
    each as a Library of its own of its module of `modules`, by its name
    there, given by its module alone, as a diagram parent's draw step is
    given it, on `pdk`: on sky130A the same shapes, which its rules take
    too."""
    library = cell_pb2.Library()
    with open(_file("--library")) as f:
        text_format.Parse(f.read(), library)
    found = []
    for cell in library.cells:
        alone = cell_pb2.Library(pdk=pdk, top=modules[cell.name])
        alone.cells.add().CopyFrom(cell)
        alone.cells[0].name = modules[cell.name]
        found.append(
            ChildCell.of_library(alone, f"fixtures/library.txtpb's {cell.name}")
        )
    return ChildCells(found)


def _edges(words: Sequence[str]) -> tuple[Edge, ...]:
    """The edges that `words` name, as `Layout.abut` takes them: a
    ValueError for a word that names none."""
    found: list[Edge] = []
    for word in words:
        edge = next((e for e in abutment.SIDES if e == word), None)
        if edge is None:
            raise ValueError(f"{word!r} is no edge of a cell")
        found.append(edge)
    return tuple(found)


def _variant(work: Path, pdk: str, layout: Layout) -> str:
    """The `--variant` of `layout`'s block on `pdk`, its files written into
    `work`, as `stick_check` and its siblings take it."""
    (work / "circuit.binpb").write_bytes(layout.schematic.package.SerializeToString())
    # No net's image matters to the expansion so far, nor does a parameter.
    (work / "images.binpb").write_bytes(b"")
    (work / "parameters.binpb").write_bytes(b"")
    files = [work / f"{name}.binpb" for name in ("parameters", "circuit", "images")]
    return ":".join(["fixture", pdk, *map(str, files), _file(f"--{pdk}")])


def _program(name: str, fixture: str, *flags: str) -> list[str]:
    """The command line of program `name` on fixture `fixture`, with
    `flags` after its own, which name its variant."""
    return [
        _file(f"--{name}"),
        f"--diagram={_file(f'--{fixture}')}",
        f"--descriptors={_file('--descriptors')}",
        f"--message={PARAMETERS}",
        # Both PDKs, so that a fixture can choose by `pdk()`; the variant
        # names the one that it is on.
        "--pdks=gf180mcuD,sky130A",
        f"--pdk-descriptors={_file('--pdk-descriptors')}",
        *flags,
    ]


def declared(
    fixture: str, pdk: str, layout: Layout, work: Path
) -> tuple[Declarations, list[Stated]]:
    """The declarations of fixture `fixture`'s rows in the variant of
    `layout`'s block on `pdk`, and the statements that the rows draw by, as
    `stick_declarations` writes them."""
    output = work / "declarations.binpb"
    statements = work / "statements.binpb"
    variant = _variant(work, pdk, layout)
    subprocess.run(
        _program(
            "stick_declarations",
            fixture,
            f"--variant={variant}",
            f"--output={output}",
            f"--statements={statements}",
        ),
        check=True,
    )
    drawn_by = statements_pb2.Statements.FromString(statements.read_bytes())
    return Declarations.FromString(output.read_bytes()), [
        statement_of_message(m) for m in drawn_by.statements
    ]


def expand(
    fixture: str, pdk: str, layout: Layout, native: NativeRows, work: Path
) -> subprocess.CompletedProcess[str]:
    """`stick_expand` on fixture `fixture` in the variant of `layout`'s
    block on `pdk`, on its rows `native`, writing into `work`."""
    assert native.placed is not None
    variant = _variant(work, pdk, layout)
    (work / "rows.binpb").write_bytes(native.placed.rows.SerializeToString())
    return subprocess.run(
        _program(
            "stick_expand",
            fixture,
            f"--variant={variant}",
            f"--rows={work / 'rows.binpb'}",
            f"--output={work / 'expanded.binpb'}",
        ),
        capture_output=True,
        text=True,
        check=False,
    )


class LoweredTest(unittest.TestCase):
    # The rows that the last lowering of `lowered` drew on.
    rows: NativeRows
    # The statements of the last expansion that `lowered` lowered.
    statements: list[Stated]
    # The statements that the rows of the last that `placed` placed draw by.
    drawn_by: list[Stated]
    # What the last lowering of `lowered` drew.
    drawn: DrawnGraph
    # The last expansion that `lowered` lowered.
    expanded: expansion_pb2.Expanded

    def placed(
        self, fixture: str, pdk_name: str, *, mirrored: bool = False
    ) -> tuple[Layout, NativeRows]:
        """`fixture`'s rows on `pdk_name`, its diagram's declarations placed
        in a layout of the test's block, its pair mirrored where
        `mirrored`."""
        pdk = pdk_lib.load(pdk_name)
        if fixture in _CELLS:
            parent, modules = cells_block(pdk)
            layout = Layout(parent, pdk, children(modules, pdk_name))
        else:
            layout = Layout(
                block(pdk, mirrored=mirrored, pairs=_PAIRS.get(fixture, ())), pdk
            )
        with tempfile.TemporaryDirectory() as work:
            declarations, self.drawn_by = declared(
                fixture, pdk_name, layout, Path(work)
            )
        layout.state(*self.drawn_by)
        return layout, layout.place_declarations(declarations)

    def lowered(
        self, fixture: str, pdk_name: str, *, mirrored: bool = False
    ) -> tuple[Graph, Layout, dict[str, tuple[int, int]]]:
        """Fixture `fixture` on `pdk_name`, its rows placed, its pair
        mirrored where `mirrored`, expanded and lowered: its graph, its
        layout and where the lowering put each node."""
        layout, native = self.placed(fixture, pdk_name, mirrored=mirrored)
        with tempfile.TemporaryDirectory() as work:
            ran = expand(fixture, pdk_name, layout, native, Path(work))
            self.assertEqual(ran.returncode, 0, ran.stdout + ran.stderr)
            expanded = expansion_pb2.Expanded.FromString(
                (Path(work) / "expanded.binpb").read_bytes()
            )
        self.expanded = expanded
        self.statements = [statement_of_message(m) for m in expanded.statements]
        graph = graph_of_message(expanded.graph)
        # The statements, the gaps that the symmetry statements hold equal
        # among them, stated as the drawing step states them, and the abutting
        # edges.
        if expanded.abut:
            layout.abut(*_edges(expanded.abut))
        layout.state(*self.statements)
        drawn = apply_lowering(layout, graph, native.pins, objects_of(native))
        self.assertTrue(drawn.shapes)
        self.drawn = drawn
        # The rows as the lowering drew on them, placed again wider where it
        # widened a gap.
        self.rows = drawn.native or native
        return graph, layout, {name: (x, y) for name, x, y in drawn.points}

    def test_straps_that_are_pins_lower_their_pieces_and_a_lone_terminals_metal(
        self,
    ) -> None:
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, _, _ = self.lowered("strap_pins", pdk)
                self.assertEqual(
                    sorted((e.net, e.segment) for e in graph.exports if e.net != "vdd"),
                    [
                        ("mid", "chain.R1.b"),
                        ("outn", "strap.outn.load-load.gate/load.outn.sd.1"),
                        (
                            "outn",
                            "strap.outn.load-load.gate/load.outn.sd.1-load.outn.gate.0",
                        ),
                        ("outp", "strap.outp.load-pair/pair.outp.sd.3-load.outp.sd.2"),
                        ("vss", "strap.vss.ground-vss_b/vss_a-vss_b"),
                    ],
                )
                # A strap beside a rail, `pin = True`, is a pin of its whole
                # straight run, as a wire's is.
                self.assertEqual(
                    [(e.segment, e.run) for e in graph.exports if e.net == "vdd"],
                    [("strap.vdd.top-vdd_a/top-vdd_a", True)],
                )
                pins = dict(self.drawn.routed.pins)
                # The lone terminal's pin is its own metal, with no segment:
                # the terminal as the rows placed it.
                terminal = self.rows.pins["chain.R1.b"]
                self.assertEqual(
                    (pins["mid"].layer, pins["mid"].rect),
                    (terminal.layer, terminal.rect),
                )
                self.assertEqual(
                    {net for net, _ in self.drawn.routed.pins},
                    {"mid", "outn", "outp", "vdd", "vss"},
                )

    def test_a_straps_pin_between_landings_is_its_runs_own_piece(self) -> None:
        # `a` and `b` land on the strap's run among R1's and R2's `mid`
        # terminals: the pin between them is the run's own piece between
        # the two terminals' vias, which holds both landings, with no metal
        # of its own over the run, which the separation proof would hold
        # apart from the vias' pads, on sky130A too, where two resistor
        # terminals one unit apart leave no room for it.
        piece = "strap.mid.chain-b/chain.R1.b-chain.R2.a"
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, _, points = self.lowered("strap_span_joined", pdk)
                self.assertEqual(
                    [(e.net, e.segment) for e in graph.exports], [("mid", piece)]
                )
                (pin,) = [p for net, p in self.drawn.routed.pins if net == "mid"]
                # The pin is the piece as drawn, on m2, from `a`'s landing
                # to `b`'s and beyond.
                drawn = [s for owner, s in self.drawn.shapes if owner == piece]
                self.assertEqual(
                    [(s.layer, s.rect) for s in drawn], [(pin.layer, pin.rect)]
                )
                self.assertEqual(pin.layer, "m2")
                a, b = (
                    points[next(n for n in points if n.startswith(f"{c}@"))][0]
                    for c in ("a", "b")
                )
                self.assertLess(a, b)
                self.assertLessEqual(pin.rect.x0, a)
                self.assertGreaterEqual(pin.rect.x1, b)

    def test_a_pin_on_pieces_that_continue_a_rail_is_each_piece(self) -> None:
        # a, c and b stand left of the cells, on the vss rail pin that the
        # wire continues leftward: the pieces between a and b both continue
        # it, and the lowering holds an export's parts that continue a rail
        # to a pin of the rail among them, which the pin between two columns
        # beyond the rail doesn't take. So each piece is a pin of its own,
        # and the lowering draws both.
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, _, _ = self.lowered("cells_rail_pin_columns", pdk)
                exports = [(e.segment, e.parts) for e in graph.exports]
                self.assertEqual(len(exports), 2, exports)
                self.assertTrue(all(parts == () for _, parts in exports), exports)
                continuing = {s.name for s in graph.segments if s.continues}
                self.assertTrue(
                    all(segment in continuing for segment, _ in exports), exports
                )
                pins = [p for net, p in self.drawn.routed.pins if net == "vss"]
                self.assertEqual(len(pins), 2, pins)

    def test_a_wires_pin_between_landings_is_its_runs_own_piece(self) -> None:
        # `a` and `b` land on the wire's run among R1's and R2's `mid`
        # terminals: the pin between them is the run's own piece between the
        # two terminals' vias, as a strap's is, on sky130A too, where a span
        # of its own over the run, which the proof held apart from the vias'
        # pads, had no room.
        piece = "t.mid/chain.R1.b-chain.R2.a"
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, _, points = self.lowered("wire_pin_landed", pdk)
                self.assertEqual(
                    [(e.net, e.segment) for e in graph.exports], [("mid", piece)]
                )
                (pin,) = [p for net, p in self.drawn.routed.pins if net == "mid"]
                drawn = [s for owner, s in self.drawn.shapes if owner == piece]
                self.assertEqual(
                    [(s.layer, s.rect) for s in drawn], [(pin.layer, pin.rect)]
                )
                a, b = (
                    points[next(n for n in points if n.startswith(f"{c}@"))][0]
                    for c in ("a", "b")
                )
                self.assertLess(a, b)
                self.assertLessEqual(pin.rect.x0, a)
                self.assertGreaterEqual(pin.rect.x1, b)

    def test_a_lone_terminal_is_its_pin_only_where_its_metal_holds_a_vias_pad(
        self,
    ) -> None:
        # gf180mcuD's MIM bottom terminal holds a via's pad from the metal
        # above, and is the pin; sky130A's, a 330 nm strip of m4 where a
        # via4's pad is 1180 nm, holds none, and the strap is refused.
        layout, native = self.placed("strap_pin_mim", "gf180mcuD")
        with tempfile.TemporaryDirectory() as work:
            ran = expand("strap_pin_mim", "gf180mcuD", layout, native, Path(work))
            self.assertEqual(ran.returncode, 0, ran.stdout + ran.stderr)
            expanded = expansion_pb2.Expanded.FromString(
                (Path(work) / "expanded.binpb").read_bytes()
            )
        graph = graph_of_message(expanded.graph)
        self.assertEqual(
            [(e.net, e.segment) for e in graph.exports], [("vss", "cc.C1.b")]
        )
        # It draws no shape, its pin the terminal as the rows placed it.
        drawn = apply_lowering(layout, graph, native.pins, objects_of(native))
        terminal = native.pins["cc.C1.b"]
        self.assertEqual(
            [(net, pin.layer, pin.rect) for net, pin in drawn.routed.pins],
            [("vss", terminal.layer, terminal.rect)],
        )
        layout, native = self.placed("strap_pin_mim", "sky130A")
        with tempfile.TemporaryDirectory() as work:
            ran = expand("strap_pin_mim", "sky130A", layout, native, Path(work))
        self.assertEqual(ran.returncode, 1, ran.stdout + ran.stderr)
        self.assertIn(
            "are 330 by 5130 nm of m4, which holds no pad of a via from the metal above, "
            "1180 by 1180 nm",
            ran.stdout,
        )

    def test_a_rows_end_under_when_places_a_column_by_the_variant(self) -> None:
        # The variant's one `left_end` of the pair stands after `a` on
        # sky130A, which puts `a` left of the pair, and before it on
        # gf180mcuD, which puts it within the pair's width; its one
        # `right_end` stands before `d` on sky130A, which puts `d` right of
        # the pair, and after it on gf180mcuD, within.
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, _, points = self.lowered("ends_when", pdk)
                x = {
                    c: points[next(n for n in points if n.startswith(f"{c}@"))][0]
                    for c in ("a", "d")
                }
                (pair,) = [r for r in self.rows.rows if r.declaration.name == "pair"]
                x0, x1 = pair.envelope.x0, pair.envelope.x1
                orders = {o.label for o in graph.orders}
                if pdk == "gf180mcuD":
                    self.assertTrue(x0 <= x["a"] <= x1, (x, pair))
                    self.assertTrue(x0 <= x["d"] <= x1, (x, pair))
                    self.assertNotIn("left_of(pair, d)", orders)
                else:
                    self.assertLess(x["a"], x0, (x, pair))
                    self.assertGreater(x["d"], x1, (x, pair))
                    # The bound that the variant's right end gives: the pair
                    # left of `d`.
                    self.assertIn("left_of(pair, d)", orders)

    def test_a_straps_own_width_sizes_its_pieces_beside_its_nets_narrow_wires(
        self,
    ) -> None:
        # The ground strap's pieces on m2 are 1 um across, and its net's
        # wire on m2 beside them its layer's least.
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=name):
                graph, layout, _ = self.lowered("strap_width", name)
                widths = {s.name: s.width for s in graph.segments}
                strap = [n for n in widths if n.startswith("strap.vss.")]
                self.assertTrue(strap, widths)
                self.assertEqual({widths[n] for n in strap}, {1000})
                self.assertEqual(widths["t.vss/va-vb"], 0)

                def across(pieces: list[str]) -> set[int]:
                    # The pieces' shapes on their layer, a straight run of
                    # them drawn as one by its first piece.
                    found = {
                        min(s.rect.x1 - s.rect.x0, s.rect.y1 - s.rect.y0)
                        for owner, s in self.drawn.shapes
                        if owner in pieces and s.layer == "m2"
                    }
                    self.assertTrue(
                        found, (pieces, sorted({o for o, _ in self.drawn.shapes}))
                    )
                    return found

                least = layout.tech.width("m2")
                self.assertEqual(across(strap), {1000})
                self.assertEqual(across(["t.vss/va-vb"]), {least})

    def test_a_straps_width_sizes_its_pieces_one_above_the_other(self) -> None:
        # The strap between the capacitor and the resistor, one above the
        # other, is 1 um wide, drawn so.
        for name in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=name):
                graph, _, _ = self.lowered("strap_width_rows", name)
                widths = {s.name: s.width for s in graph.segments}
                vertical = [n for n in widths if n.startswith("strap.outp.")]
                self.assertTrue(vertical, widths)
                self.assertEqual({widths[n] for n in vertical}, {1000})
                layer = {s.name: s.layer for s in graph.segments}[vertical[0]]
                across = {
                    min(s.rect.x1 - s.rect.x0, s.rect.y1 - s.rect.y0)
                    for owner, s in self.drawn.shapes
                    if owner in vertical and s.layer == layer
                }
                self.assertEqual(across, {1000})

    def test_a_wire_that_takes_one_terminal_alone_on_its_metal_is_refused(
        self,
    ) -> None:
        layout, native = self.placed("lone_terminal", "gf180mcuD")
        with tempfile.TemporaryDirectory() as work:
            ran = expand("lone_terminal", "gf180mcuD", layout, native, Path(work))
        self.assertEqual(ran.returncode, 1, ran.stderr)
        self.assertIn("so it draws nothing beyond the terminal", ran.stdout)
        # The graph that it would make, the terminal's pin alone, which the
        # lowering refuses.
        lone = Graph(nodes=(Pin("chain.R1.b", "chain.R1.b"),), segments=())
        with self.assertRaisesRegex(Exception, "chain.R1.b"):
            apply_lowering(layout, lone, native.pins, objects_of(native))


def _subcell_cells(
    block: Block,
    kids: ChildCells,
    name: str,
    placed: Sequence[tuple[str, Transform]],
    pdk: str,
    opened: Sequence[str] = (),
    own: Sequence[cell_pb2.Shape] = (),
) -> cell_pb2.Library:
    """The cells of `block`'s subcell `name` drawn by hand, as its own
    drawing would leave them once it flattened what it calls, as the rows'
    fixture of a subcell is (rows/testdata/subcell_chain.txtpb): each
    instance of `placed` at its transform, its child's cell among the
    Library's, and as the subcell's pins each of its blocks' pins on the
    block's net, as its `pass_through` would pass them, of a cell marked a
    subcell's, which leaves `opened` open, as its `leave_open` would, and
    draws the shapes `own` of its own, as its routing would. The fixtures'
    children's cells are drawn by hand for the lowering alone, and finish no
    drawing of their own."""
    library = cell_pb2.Library(pdk=pdk, top=f"{block.name}/{name}")
    top = library.cells.add(name=library.top)
    top.geometry.subcell = True
    top.geometry.shapes.extend(own)
    if opened:
        top.geometry.open_layers.add(
            layers=opened, why="its placer's track joins its pins over it"
        )
    by_module = {c.library.top: c.library for c in kids}
    instances = {i.name: i for i in block.module.netlist.instances}
    copied: set[str] = set()
    for instance, t in placed:
        module = instances[instance].module
        child = by_module[module]
        if module not in copied:
            library.cells.extend(child.cells)
            copied.add(module)
        top.geometry.placements.add(
            name=instance,
            cell=module,
            x=t.x,
            y=t.y,
            rotation=t.rotation,
            mirror=t.mirror,
        )
        nets = {c.port: c.net for c in instances[instance].connections}
        (cell,) = [c for c in child.cells if c.name == module]
        for pin in cell.geometry.pins:
            top.geometry.pins.add(
                net=nets[pin.net],
                layer=pin.layer,
                rect=t.rect(Rect.of(pin.rect)).proto(),
            )
    return library


class SubcellReservedTest(unittest.TestCase):
    """A row of cells that places a subcell holds the routing off the blocks
    that the subcell places, at any depth, each on the layers that its own
    cell fills, where its fill may reach, and off nothing of the subcell's
    own box (placed.proto's `Object.cells`; stick_format.md, "Subcells"): a
    diagram with a subcell read by the front end given its subcells'
    directories at the block's depth, its rows placed, its subcells' cells
    drawn by hand (`_subcell_cells`), and its own layout's derived source
    expanded on them and lowered, as the drawing step lowers it."""

    # The rows that the last lowering of `lowered` drew on.
    rows: NativeRows

    def lowered(
        self,
        text: str,
        pdk_name: str,
        only: Sequence[str],
        cells: dict[str, Sequence[tuple[str, Transform]]],
        depth: int = 1,
        opened: Sequence[str] = (),
        shapes: Sequence[cell_pb2.Shape] = (),
    ) -> tuple[Layout, DrawnGraph]:
        """The diagram `text` placed and expanded as `placed` does it, and
        its own layout lowered: its layout and what the lowering drew."""
        layout, native, expanded = self.placed(
            text, pdk_name, only, cells, depth, opened, shapes
        )
        if expanded.abut:
            layout.abut(*_edges(expanded.abut))
        layout.state(*(statement_of_message(m) for m in expanded.statements))
        drawn = apply_lowering(
            layout, graph_of_message(expanded.graph), native.pins, objects_of(native)
        )
        self.rows = drawn.native or native
        return layout, drawn

    def placed(
        self,
        text: str,
        pdk_name: str,
        only: Sequence[str],
        cells: dict[str, Sequence[tuple[str, Transform]]],
        depth: int = 1,
        opened: Sequence[str] = (),
        shapes: Sequence[cell_pb2.Shape] = (),
    ) -> tuple[Layout, NativeRows, expansion_pb2.Expanded]:
        """The diagram `text`, of the fixtures' block of the instances
        `only`, on `pdk_name` at the depth `depth`, each subcell of level 1
        that `cells` names drawn by hand as its instances placed so, leaving
        `opened` open and drawing `shapes` of its own: its layout, its rows
        placed and its own layout's derived source expanded on them."""
        pdk = pdk_lib.load(pdk_name)
        block, modules = cells_block(pdk, only)
        kids = children(modules, pdk_name)
        descriptors = Path(_file("--descriptors"))
        programs = diagram.Programs(
            Path(_file("--stick_declarations")),
            Path(_file("--stick_expand")),
            Path(_file("--pdk-descriptors")),
        )
        parameters = diagram.parameters_of(descriptors, PARAMETERS, b"")
        pdks = ("gf180mcuD", "sky130A")
        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory)
            path = work / "block.stk"
            path.write_text(text)
            for kind, data in (
                ("parameters", b""),
                ("circuit", block.package.SerializeToString(deterministic=True)),
                ("images", b""),
            ):
                (work / f"{kind}.binpb").write_bytes(data)
            variant = diagram.Variant(
                name="fixture",
                pdk=pdk_name,
                message=PARAMETERS,
                parameters=work / "parameters.binpb",
                circuit=work / "circuit.binpb",
                images=work / "images.binpb",
                descriptor=Path(_file(f"--{pdk_name}")),
            )
            given = diagram.Subcells(work / "subcells", work / "parts", work / "source")
            declared, statements = (
                work / "declarations.binpb",
                work / "statements.binpb",
            )
            diagram.declarations(
                programs,
                diagram.Diagram(path, descriptors, pdks, "fixture"),
                variant,
                declared,
                statements,
                depth,
                given,
            )
            subcells = [
                placement_pb2.Subcell(
                    part=part_pb2.Part.FromString(
                        (given.directory / "level_1" / name / "part.binpb").read_bytes()
                    ),
                    cells=_subcell_cells(
                        block, kids, name, placed, pdk_name, opened, shapes
                    ),
                )
                for name, placed in cells.items()
            ]
            layout = Layout(block, pdk, kids, subcells)
            native = diagram.place(
                layout,
                parameters,
                Declarations.FromString(declared.read_bytes()),
                statements_pb2.Statements.FromString(statements.read_bytes()),
                "fixture",
            )
            rows = work / "rows.binpb"
            rows.write_bytes(diagram.rows_of(native))
            output = work / "expanded.binpb"
            own = diagram.Diagram(
                diagram.derived_source(given.source), descriptors, pdks, "fixture"
            )
            diagram.expand(programs, own, variant, rows, output, subcells=given.parts)
            expanded = expansion_pb2.Expanded.FromString(output.read_bytes())
        self.rows = native
        return layout, native, expanded

    def test_a_column_across_a_block_that_a_subcell_places_is_refused_naming_the_block(
        self,
    ) -> None:
        # The column of bias on m3, standing on XK's pin above, run down
        # across the row that places `held`, which places X5, which fills
        # m3: the lowering refuses it, naming the column, the row and X5, as
        # it refuses the column across X5 placed by the block itself; with
        # `held` mirrored, turned 180 and a quarter, and one level deeper, `held`
        # placed by `wrap`, which the row places, at a depth of 2.
        text = Path(_file("--subcell_reserved")).read_text()
        outer = (
            "def wrap():\n"
            "    return layout(\n"
            "        frames = [\n"
            "            frame(\n"
            "                columns = [\n"
            "                    left_end(r),\n"
            "                    right_end(r),\n"
            "                ],\n"
            "                rows = [\n"
            "                    r := cells(held()),\n"
            "                ],\n"
            "            ),\n"
            "        ],\n"
            "        statements = [\n"
            "            pass_through(r),\n"
            "        ],\n"
            "    )\n\n\n"
        )
        cases = (
            ("held", "upright", text, 1),
            (
                "held",
                "mirrored",
                text.replace("cells(held())", 'cells(held(), mirrored = ["held"])'),
                1,
            ),
            (
                "held",
                "turned",
                text.replace("cells(held())", 'cells(held(), turned = {"held": 180})'),
                1,
            ),
            (
                "held",
                "quarter",
                text.replace("cells(held())", 'cells(held(), turned = {"held": 90})'),
                1,
            ),
            (
                "wrap",
                "nested",
                text.replace("\nlayout(\n", "\n" + outer + "layout(\n", 1).replace(
                    "wide := cells(held())", "wide := cells(wrap())"
                ),
                2,
            ),
        )
        for pdk in ("gf180mcuD", "sky130A"):
            for name, label, case, depth in cases:
                with (
                    self.subTest(pdk=pdk, case=label),
                    self.assertRaisesRegex(
                        Exception,
                        r"c/\S+ \(m3, bias\) and row\.wide \(m3, \) lack a proven "
                        r"separation, as the first stands over X5, a cell of row\.wide "
                        r"that fills m3, .*no order can keep them apart",
                    ),
                ):
                    self.lowered(
                        case, pdk, ("XK", "X5"), {name: (("X5", Transform()),)}, depth
                    )

    def test_a_column_across_a_subcells_empty_interior_lowers(self) -> None:
        # The same column, `held` drawn by hand with a stub of its own on m1
        # at its origin and X5 60 um right of it, so that its box, 90 um
        # across, holds 59.6 um that no block fills: the rows give X5 alone
        # for `held`'s row, its box where `held` stands it, upright and
        # mirrored, and the column, held over XK's pin, runs down through
        # `held`'s empty interior, off X5, and lowers; `finish`'s check of
        # the assembled cell finds nothing over a block. On sky130A, as the
        # mixed case below.
        text = Path(_file("--subcell_reserved")).read_text()
        stub = cell_pb2.Shape(
            layer="m1", net="bias", rect=cell_pb2.Rect(x0=0, y0=0, x1=400, y1=400)
        )
        for case in (
            text,
            text.replace("cells(held())", 'cells(held(), mirrored = ["held"])'),
        ):
            with self.subTest(mirrored="mirrored" in case):
                layout, drawn = self.lowered(
                    case,
                    "sky130A",
                    ("XK", "X5"),
                    {"held": (("X5", Transform(60000, 0)),)},
                    shapes=(stub,),
                )
                ((name, box, layers),) = self.rows.object_cells["row.wide"]
                self.assertEqual(name, "X5")
                self.assertIn("m3", layers)
                self.assertNotIn("m4", layers)
                assert self.rows.placed is not None
                (placement,) = [
                    p
                    for r in self.rows.placed.placed_rows
                    for p in r.placements
                    if p.name == "held"
                ]
                t = Transform(
                    placement.x, placement.y, placement.rotation, placement.mirror
                )
                self.assertEqual(box, t.rect(Rect(60000, 0, 90000, 30000)))
                held = t.rect(Rect(0, 0, 90000, 30000))
                run = [
                    s.rect
                    for o, s in drawn.shapes
                    if o.startswith("c/") and s.layer == "m3"
                ]
                inside = [
                    r
                    for r in run
                    if held.x0 <= r.x0
                    and r.x1 <= held.x1
                    and r.y0 < held.y1
                    and held.y0 < r.y1
                ]
                self.assertTrue(inside, (run, held))
                for r in run:
                    self.assertFalse(
                        box.x0 < r.x1
                        and r.x0 < box.x1
                        and box.y0 < r.y1
                        and r.y0 < box.y1,
                        (r, box),
                    )
                rings = {
                    f.layer: f.edge_nm
                    for f in layout.pdk.descriptor.verification.fill.layers
                }
                self.assertEqual(
                    fill_exclusion.over_reserved(layout._assembled(), rings), []
                )

    def test_a_column_over_a_block_of_a_subcell_that_leaves_its_layer_open_lowers(
        self,
    ) -> None:
        # XK, which leaves m3 open, beside XV, which fills it, in `held`'s
        # one row of cells: the column of bias on m3, joined to XK's pin by a
        # track on m4 over the row, runs down over XK, as `held`'s box
        # reserves nothing of its own and XK reserves no m3, though the row's
        # bound stands for m3 as XV fills it; and `finish`'s check of the
        # assembled cell finds nothing over a block. On sky130A, whose fill
        # keeps 5 nm from a cell's edge, where gf180mcuD's 6 um would leave
        # both cells no fill.
        text = Path(_file("--subcell_mixed")).read_text()
        # XK, 2400 nm across, at held's origin, and XV 3000 nm to its right.
        layout, drawn = self.lowered(
            text,
            "sky130A",
            ("XK", "XV"),
            {"held": (("XK", Transform()), ("XV", Transform(3000, 0)))},
            opened=("m4",),
        )
        self.assertIn("m3", self.rows.object_layers["row.mixed"])
        boxes = {i: r for i, r, _ in self.rows.object_cells["row.mixed"]}
        self.assertEqual(sorted(boxes), ["XK", "XV"])
        layers = {i: ls for i, _, ls in self.rows.object_cells["row.mixed"]}
        self.assertNotIn("m3", layers["XK"])
        self.assertIn("m3", layers["XV"])
        run = [
            s.rect for o, s in drawn.shapes if o.startswith("c/") and s.layer == "m3"
        ]
        self.assertTrue(run, "c draws nothing on m3")
        xk = boxes["XK"]
        self.assertTrue(
            any(xk.x0 < r.x1 and r.x0 < xk.x1 and r.y0 < xk.y1 for r in run),
            (run, xk),
        )
        rings = {
            f.layer: f.edge_nm for f in layout.pdk.descriptor.verification.fill.layers
        }
        self.assertEqual(fill_exclusion.over_reserved(layout._assembled(), rings), [])


def main() -> None:
    parser = argparse.ArgumentParser()
    flags = [
        "--stick_expand",
        "--stick_declarations",
        "--descriptors",
        "--pdk-descriptors",
        "--gf180mcuD",
        "--sky130A",
        "--contacts",
        "--shared_too_near",
        "--shared_too_near_mirrored",
        "--gates_facing",
        "--gates_facing_mirrored",
        "--capacitor",
        "--terminals",
        "--lone_terminal",
        "--column_within",
        "--columns",
        "--edges_both",
        "--edges_both_mirror_x",
        "--edges_sides",
        "--edges_sides_mirror_x",
        "--edges_mirror_y",
        "--edges_mirror_y_plain",
        "--edges_half_turn",
        "--layer_change",
        "--landings",
        "--over",
        "--rails",
        "--rail_gates",
        "--straps",
        "--ends_when",
        "--strap_width",
        "--strap_width_rows",
        "--strap_pins",
        "--strap_pin_mim",
        "--strap_span_joined",
        "--wire_pin_landed",
        "--rail_landings",
        "--rail_landing_brackets",
        "--rail_landing_cuts",
        "--passive_straps",
        "--over_shared",
        "--part_over_outer",
        "--part_left_of_supports",
        "--part_cuts_lowered",
        "--pin_landings",
        "--substrate_tie",
        "--frames_ordered",
        "--frames_per_variant",
        "--order_columns",
        "--order_ends",
        "--order_tracks",
        "--order_straps",
        "--order_strap_body",
        "--order_unpassing",
        "--order_row_track",
        "--order_row_track_far",
        "--left_of",
        "--above",
        "--order_frames",
        "--left_of_layers",
        "--left_of_bound",
        "--order_trunk",
        "--order_landings",
        "--order_through",
        "--mirror_x",
        "--mirror_y",
        "--half_turn",
        "--half_turns",
        "--junction_within",
        "--passive_mirror",
        "--pinned_images",
        "--ends",
        "--own_image_set",
        "--half_turn_swapped_refused",
        "--frames_mirrored",
        "--frames_mirror_y",
        "--image_gaps",
        "--centroids_off_middle",
        "--centroids_unlike",
        "--image_gaps_pinned",
        "--image_gaps_pinned_short",
        "--image_gaps_apart",
        "--cuts",
        "--cuts_shared",
        "--via_cuts",
        "--spacing",
        "--width",
        "--clear",
        "--shield",
        "--least_spaces",
        "--no_end_pads_at",
        "--single_cuts",
        "--abut",
        "--cells_lowered",
        "--cells_rail_pin_columns",
        "--cells_flush",
        "--cells_flush_both",
        "--cells_flush_both_open",
        "--cells_flush_pair",
        "--cells_flush_wide",
        "--cells_layers",
        "--cells_through",
        "--cells_upright",
        "--cells_upright_between",
        "--cells_upright_blocked",
        "--cells_reserved",
        "--cells_over_terminal",
        "--cells_outside_ends",
        "--cells_unordered_open",
        "--cells_unordered_beside",
        "--cells_unordered_across",
        "--cells_mixed_layers",
        "--cells_flush_unordered",
        "--most_gap_conflict",
        "--most_gap_free",
        "--most_gap_loose",
        "--most_gap_mirrored",
        "--most_gap_mirrored_free",
        "--most_gap_tight",
        "--cells_half_turn_unordered",
        "--cells_most_gap_pin",
        "--cells_most_gap_pin_tight",
        "--cells_order_pin",
        "--cells_order_pin_shared",
        "--cells_order_pin_shared_reversed",
        "--cells_order_pin_via",
        "--cells_twin_columns",
        "--cells_twin_columns_turned",
        "--cells_twin_mixed",
        "--cells_pin_terminal",
        "--cells_pin_wide",
        "--cells_pin_wide_gap",
        "--unordered",
        "--library",
        "--subcell_reserved",
        "--subcell_mixed",
    ]
    for flag in flags:
        parser.add_argument(flag, required=True)
    found, rest = parser.parse_known_args()
    for flag in flags:
        FILES[flag] = vars(found)[flag.removeprefix("--").replace("-", "_")]
    unittest.main(argv=[sys.argv[0], *rest])


if __name__ == "__main__":
    main()
