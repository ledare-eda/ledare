"""Some of the expansion's fixtures expanded by `stick_expand` and lowered
(proposals/stick_blocks.md, "Where the tests go", "Ledare's own,
lowered"), on blocks of the test's own, which copy no block, with the
fixtures' devices and nets: each fixture's rows placed by `Layout`, as
the diagram declares them, the graph that `stick_expand` writes on them
converted by graph_messages.py and lowered by routing/lowered.py, as
`draw` lowers a picture's.

- contacts.stk: two rows whose contacts face each other on one track,
  sharing their vias, and a wire that takes one contact;
- capacitor.stk: a capacitor's terminal a taken by a wire of a
  neighbouring frame on m5, on its own metal on gf180mcuD and landed on
  from m4 on sky130A;
- terminals.stk: a resistor's terminal landed on from m1;
- lone_terminal.stk: a wire that takes one terminal alone on its own
  metal, which `stick_expand` refuses, as the lowering refuses its pin
  that nothing meets.
- columns.stk: columns joined by wires above, below and on their own
  layer, run on to the cell's edges, their pins there and whole;
- layer_change.stk: a column of no height where a run changes layer, and
  a wire to the cell's edge with its pin there;
- landings.stk: a column landed on a track between two contacts, and one
  on a track of one gate via (`Via.on`);
- over.stk: a column over a set's middle contact, whose via rises to it,
  and one over the gap between the middle two;
- rails.stk: a rail's contacts strapped to it, a column landed on it and
  columns beyond its ends on its metal taken on, on to the cell's edges;
- straps.stk: straps between two rows, on m1, a diode, and a strap beside
  a rail on m2 to columns beyond it;
- passive_straps.stk: a capacitor's and a resistor's terminals joined one
  above the other, and terminals and a body joined to columns beside them;
- over_shared.stk: a column over the lower row's contact that shares the
  upper row's via, which rises to the column;
- pin_landings.stk: a pin between two columns that land among a set, a
  span of its own, and a rail's own pin, where it has none;
- frames_ordered.stk: a column joined in two frames, in the order that
  its `above` states.

A column over an even set of a transistor's contacts that an m1 strap
takes (over_strap_even.stk) expands but doesn't lower here: the strap
between the middle two runs over the contact of another net between them,
as any two of a net's contacts in the test's rows have one between them.

A free end lowers only where a correspondence holds it, which 2e states,
so no case here has one (stick_blocks.md, "Contacts").

The rows are written in the test, as `Layout.place_rows` and
`place_frames` take them, until `Layout` places a diagram's declarations
itself (stick_blocks.md, 2c). So that they can't drift from the diagram,
each case first holds the declarations that Python's API makes of them,
captured at the rows' placement's request (rows/declared.py), to the
diagram's own, which `stick_declarations` writes in the same variant, both
in their normal form, and fails with the difference.

Nothing is finished: the fixtures route a few nets of their blocks, so
`finish` would find the others open. That the lowering draws them is what
the test holds.
"""

from __future__ import annotations

import argparse
import subprocess
import sys
import tempfile
import unittest
from collections.abc import Callable
from pathlib import Path
from typing import Literal

from google.protobuf import text_format
from python.runfiles import runfiles

from ic.ledare import units
from ic.ledare.layout.layout import (
    Layout,
    NativeRows,
    capacitors,
    frame,
    resistors,
    row,
    tap,
)
from ic.ledare.layout.routing.graph import Graph, Pin, Via
from ic.ledare.layout.routing.graph_messages import graph_of_message
from ic.ledare.layout.routing.lowered import apply_lowering, objects_of
from ic.ledare.layout.rows.declared import Declarations, captured, normal, same
from ic.ledare.layout.stick.expansion import expansion_pb2
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic.schematic import (
    Block,
    Netlist,
    bias,
    ground,
    inp,
    out,
    supply,
)

PARAMETERS = "ledare.stick_expansion_test.ExpansionTestParameters"

# The test's files, by flag: set from the command line in `main`.
FILES: dict[str, str] = {}


def _file(flag: str) -> str:
    found = runfiles.Create()
    assert found is not None
    path = found.Rlocation(FILES[flag])
    assert path is not None, flag
    return path


def block(pdk: pdk_lib.Pdk) -> Block:
    """The fixtures' devices and nets (fixtures/circuit.txtpb), at the
    PDK's devices: a differential pair M1 and M2 on a tail M0, their loads
    M3 and M4, a resistor R1 from outp to mid, and a MIM capacitor C1 from
    outp to vss."""
    core = pdk.device_class("core")
    nmos = core.nmos(w=units.um(2), l=units.nm(500), fingers=2)
    pmos = core.pmos(w=units.um(2), l=units.nm(500), fingers=2)
    netlist = Netlist()
    netlist.add("M0", nmos, d="tail", g="bias", s="vss", b="vss")
    netlist.add("M1", nmos, d="outn", g="inp", s="tail", b="vss")
    netlist.add("M2", nmos, d="outp", g="inn", s="tail", b="vss")
    netlist.add("M3", pmos, d="outn", g="outn", s="vdd", b="vdd")
    netlist.add("M4", pmos, d="outp", g="outn", s="vdd", b="vdd")
    unit = pdk.resistor_class("poly_high").resistor(l=units.um(2))
    netlist.add("R1", unit, a="outp", b="mid", body="vss")
    cap = pdk.capacitor_class("mim").capacitor(w=units.um(5), l=units.um(5))
    netlist.add("C1", cap, a="outp", b="vss")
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


def _contacts_rows(layout: Layout) -> NativeRows:
    return layout.place_rows(
        row("M1 M2", name="pair", sd="down"),
        row("M0", name="tail", sd="up"),
        tap("vss", name="ground"),
    )


def _capacitor_rows(layout: Layout) -> NativeRows:
    return layout.place_frames(
        frame(
            "pair",
            row("M1 M2", name="pair", sd="up"),
            tap("vss", name="ground"),
        ),
        frame("cc", capacitors("C1", name="cc", contacts="right")),
        align="bottom",
    )


def _terminal_rows(layout: Layout) -> NativeRows:
    return layout.place_frames(
        frame(
            "pair",
            row("M1 M2", name="pair", sd="up"),
            row("M0", name="tail", sd="up"),
            tap("vss", name="ground"),
        ),
        frame("chain", resistors("R1", name="chain")),
        align="top",
    )


def _columns_rows(layout: Layout) -> NativeRows:
    return layout.place_rows(
        row("M1 M2", name="pair", sd="up"),
        row("M0", name="tail", sd="up"),
        tap("vss", name="ground"),
    )


def _layer_change_rows(layout: Layout) -> NativeRows:
    return layout.place_rows(
        row("M1 M2", name="pair", sd="up"),
        tap("vss", name="ground"),
    )


def _landings_rows(layout: Layout) -> NativeRows:
    return layout.place_rows(
        row("M1 M2 | M2 M1", name="pair", sd="down"),
        row("M0", name="tail", sd="up"),
        tap("vss", name="ground"),
    )


def _over_rows(layout: Layout) -> NativeRows:
    return layout.place_rows(
        tap("vdd", name="top"),
        row("M3 M4 M3", name="load", sd="up"),
        row("M1 M2", name="pair", sd="down"),
        row("M0", name="tail", sd="up"),
        tap("vss", name="ground"),
    )


def _four_rows(
    layout: Layout, load: Literal["up", "down"], tail: Literal["up", "down"]
) -> NativeRows:
    return layout.place_rows(
        tap("vdd", name="top"),
        row("M3 M4", name="load", sd=load),
        row("M1 M2", name="pair", sd="up"),
        row("M0", name="tail", sd=tail),
        tap("vss", name="ground"),
    )


def _load_rows(layout: Layout) -> NativeRows:
    return layout.place_rows(
        tap("vdd", name="top"),
        row("M3 M4", name="load", sd="down"),
    )


def _frames_rows(layout: Layout) -> NativeRows:
    return layout.place_frames(
        frame(
            "pair",
            row("M1 M2", name="pair", sd="up"),
            tap("vss", name="ground"),
        ),
        frame(
            "roof",
            tap("vss", name="roof"),
            row("M0", name="tail", sd="down"),
        ),
        align="bottom",
    )


def _passive_rows(layout: Layout) -> NativeRows:
    return layout.place_rows(
        capacitors("C1", name="cc", contacts="right"),
        resistors("R1", name="chain"),
    )


def _variant(work: Path, pdk: str, layout: Layout) -> str:
    """The `--variant` of `layout`'s block on `pdk`, its files written into
    `work`, as `stick_check` and its siblings take it."""
    (work / "circuit.binpb").write_bytes(layout.schematic.package.SerializeToString())
    # No net's image matters to the expansion so far, nor does a parameter.
    (work / "images.binpb").write_bytes(b"")
    (work / "parameters.binpb").write_bytes(b"")
    files = [work / f"{name}.binpb" for name in ("parameters", "circuit", "images")]
    return ":".join(["fixture", pdk, *map(str, files), _file(f"--{pdk}")])


def _program(name: str, fixture: str, pdk: str, *flags: str) -> list[str]:
    """The command line of program `name` on fixture `fixture` on `pdk`,
    with `flags` after its own."""
    return [
        _file(f"--{name}"),
        f"--diagram={_file(f'--{fixture}')}",
        f"--descriptors={_file('--descriptors')}",
        f"--message={PARAMETERS}",
        f"--pdks={pdk}",
        f"--pdk-descriptors={_file('--pdk-descriptors')}",
        *flags,
    ]


def declared(fixture: str, pdk: str, layout: Layout, work: Path) -> Declarations:
    """The declarations of fixture `fixture`'s rows in the variant of
    `layout`'s block on `pdk`, as `stick_declarations` writes them."""
    output = work / "declarations.binpb"
    variant = _variant(work, pdk, layout)
    subprocess.run(
        _program(
            "stick_declarations",
            fixture,
            pdk,
            f"--variant={variant}",
            f"--output={output}",
        ),
        check=True,
    )
    return Declarations.FromString(output.read_bytes())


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
            pdk,
            f"--variant={variant}",
            f"--rows={work / 'rows.binpb'}",
            f"--output={work / 'expanded.binpb'}",
        ),
        capture_output=True,
        text=True,
        check=False,
    )


class LoweredTest(unittest.TestCase):
    # The whole difference between two declarations.
    maxDiff = None

    def placed(
        self, fixture: str, pdk_name: str, place: Callable[[Layout], NativeRows]
    ) -> tuple[Layout, NativeRows]:
        """`fixture`'s rows on `pdk_name`, placed by `place` in a layout of
        the test's block, once their declarations are held to the
        diagram's."""
        pdk = pdk_lib.load(pdk_name)
        layout = Layout(block(pdk), pdk)
        with captured(stop=False) as made:
            native = place(layout)
        with tempfile.TemporaryDirectory() as work:
            diagram = declared(fixture, pdk_name, layout, Path(work))
        python, _ = normal(made[0])
        diagram, _ = normal(diagram)
        if not same(python, diagram):
            self.assertMultiLineEqual(
                text_format.MessageToString(python),
                text_format.MessageToString(diagram),
                f"{fixture}.stk: the test's rows' declarations, then the diagram's",
            )
            self.fail(f"{fixture}.stk: the declarations differ but in their text")
        return layout, native

    def lowered(
        self, fixture: str, pdk_name: str, place: Callable[[Layout], NativeRows]
    ) -> tuple[Graph, Layout]:
        """Fixture `fixture` on `pdk_name`, its rows placed by `place`,
        expanded and lowered: its graph and its layout."""
        layout, native = self.placed(fixture, pdk_name, place)
        with tempfile.TemporaryDirectory() as work:
            ran = expand(fixture, pdk_name, layout, native, Path(work))
            self.assertEqual(ran.returncode, 0, ran.stdout + ran.stderr)
            expanded = expansion_pb2.Expanded.FromString(
                (Path(work) / "expanded.binpb").read_bytes()
            )
        graph = graph_of_message(expanded.graph)
        drawn = apply_lowering(layout, graph, native.pins, objects_of(native))
        self.assertTrue(drawn.shapes)
        return graph, layout

    def test_facing_contacts_lower_on_their_shared_vias(self) -> None:
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, _ = self.lowered("contacts", pdk, _contacts_rows)
                landings = [a.landing for a in graph.accesses]
                # Two contacts share a via.
                self.assertLess(len(set(landings)), len(landings))

    def test_a_capacitors_terminal_a_lowers_on_its_metal_or_landed_on(
        self,
    ) -> None:
        for pdk, on_run in (("gf180mcuD", True), ("sky130A", False)):
            with self.subTest(pdk=pdk):
                graph, _ = self.lowered("capacitor", pdk, _capacitor_rows)
                landed = [
                    n for n in graph.nodes if isinstance(n, Via) and n.at == "cc.C1.a"
                ]
                self.assertEqual(not landed, on_run, graph.nodes)

    def test_a_resistors_terminal_lowers_landed_on(self) -> None:
        self.lowered("terminals", "gf180mcuD", _terminal_rows)

    def test_columns_lower_through_their_joins_to_the_edges(self) -> None:
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, _ = self.lowered("columns", pdk, _columns_rows)
                self.assertTrue(any(e.run for e in graph.exports))

    def test_a_wire_to_an_edge_lowers_with_its_pin_there(self) -> None:
        graph, _ = self.lowered("layer_change", "gf180mcuD", _layer_change_rows)
        self.assertIn(
            "t_outp.outp.change/outp_col-right", [e.segment for e in graph.exports]
        )

    def test_a_column_lowers_landed_between_two_contacts(self) -> None:
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, _ = self.lowered("landings", pdk, _landings_rows)
                landing = next(
                    n
                    for n in graph.nodes
                    if isinstance(n, Via) and n.name == "tail_col@t_tail"
                )
                assert landing.on is not None
                self.assertNotEqual(landing.on[0], landing.on[1])

    def test_a_column_over_contacts_lowers_on_the_middle_or_between_two(
        self,
    ) -> None:
        graph, _ = self.lowered("over", "gf180mcuD", _over_rows)
        vias = {n.name: n for n in graph.nodes if isinstance(n, Via)}
        self.assertEqual(vias["odd@t_tail"].bottom, "m1")
        self.assertIsNotNone(vias["even@t_outn"].on)

    def test_a_rails_contacts_landings_and_metal_beyond_its_ends_lower(
        self,
    ) -> None:
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, _ = self.lowered(
                    "rails", pdk, lambda layout: _four_rows(layout, "up", "down")
                )
                self.assertTrue(any(s.continues for s in graph.segments))

    def test_straps_between_rows_a_diode_and_beside_a_rail_lower(self) -> None:
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                self.lowered(
                    "straps", pdk, lambda layout: _four_rows(layout, "down", "up")
                )

    def test_passive_terminals_joined_by_straps_lower(self) -> None:
        self.lowered("passive_straps", "gf180mcuD", _passive_rows)

    def test_a_column_over_a_contact_that_shares_a_via_rises_from_it(
        self,
    ) -> None:
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, _ = self.lowered("over_shared", pdk, _contacts_rows)
                rises = next(
                    n
                    for n in graph.nodes
                    if isinstance(n, Via) and n.name == "c@t_tail"
                )
                self.assertEqual((rises.bottom, rises.top), ("m1", "m3"))

    def test_a_pin_between_two_landings_and_a_rails_own_pin_lower(self) -> None:
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, _ = self.lowered("pin_landings", pdk, _load_rows)
                self.assertEqual(
                    sorted(e.segment for e in graph.exports),
                    ["t_vdd.vdd/a-b", "top.pin"],
                )

    def test_a_column_across_frames_lowers_in_the_order_stated(self) -> None:
        for pdk in ("gf180mcuD", "sky130A"):
            with self.subTest(pdk=pdk):
                graph, _ = self.lowered("frames_ordered", pdk, _frames_rows)
                link = next(s for s in graph.segments if s.name == "link/ground-roof")
                self.assertEqual((link.start, link.end), ("link_ground", "link_roof"))

    def test_a_wire_that_takes_one_terminal_alone_on_its_metal_is_refused(
        self,
    ) -> None:
        layout, native = self.placed("lone_terminal", "gf180mcuD", _terminal_rows)
        with tempfile.TemporaryDirectory() as work:
            ran = expand("lone_terminal", "gf180mcuD", layout, native, Path(work))
        self.assertEqual(ran.returncode, 1, ran.stderr)
        self.assertIn("so it draws nothing beyond the terminal", ran.stdout)
        # The graph that it would make, the terminal's pin alone, which the
        # lowering refuses.
        lone = Graph(nodes=(Pin("chain.R1.b", "chain.R1.b"),), segments=())
        with self.assertRaisesRegex(Exception, "chain.R1.b"):
            apply_lowering(layout, lone, native.pins, objects_of(native))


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
        "--capacitor",
        "--terminals",
        "--lone_terminal",
        "--columns",
        "--layer_change",
        "--landings",
        "--over",
        "--rails",
        "--straps",
        "--passive_straps",
        "--over_shared",
        "--pin_landings",
        "--frames_ordered",
    ]
    for flag in flags:
        parser.add_argument(flag, required=True)
    found, rest = parser.parse_known_args()
    for flag in flags:
        FILES[flag] = vars(found)[flag.removeprefix("--").replace("-", "_")]
    unittest.main(argv=[sys.argv[0], *rest])


if __name__ == "__main__":
    main()
