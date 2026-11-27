"""A block's procedural layout drawn in the test's process as a tool draws
it (script_layout.py, `ScriptLayout`): the host's program run on the
variant's files, and the drawing step's script mode, on one transistor
below the tap of its source and body, which copies no block, and the
scripts of drawing/:

- the script draws, its ports' pins those that it exports, and the
  parameters' single cuts, which a script's block states, are stated, not
  refused as a diagram's block's are;
- a script that the host refuses fails at its places, its error shown with
  the call of the script's function that made it (drawing/refused.stk.star);
- a conflict of the lowering's names each of the script's things with its
  place, and shows each place's line and its callers, `called here`, the
  orders' among them, made by a function of the script's
  (drawing/conflict.stk.star);
- the pins' places that the parameters state are held to the script's
  `pins_at` (drawing/pinned.stk.star), and a script that places none where the
  parameters state some is refused in a script's words;
- a tap row's rail continued from each of its ends to both edges takes the
  rail's width, and the rail and its pieces are one pin, its export's `parts`
  (drawing/railed.stk.star);
- a schematic that places blocks without its children's cells is refused,
  naming what to pass, as a diagram's is;
- two mirrored rows' facing gate straps share one via, and a column
  landed between it and a via left of the rows stands on the axis, its
  own image under a `correspondence`, and left of it without that
  (drawing/facing.stk.star, Stick's gates_facing_mirrored.stk);
- two frames stand side by side, apart by their gap and aligned at their
  bottoms (drawing/frames.stk.star, as Stick's frames_mirror_y.stk);
- a conflict that a frame's offset takes part in places the offset at its
  `frame`'s call and its caller (drawing/frames_conflict.stk.star);
- what the host writes is read alone, without the drawing (`written`), and
  the drawing gives the `Expanded` that it lowered and what the lowering
  drew (`drawn`), for a tool that reads the routing or inspects the routes;
- a reference reads as the build writes it, and fails naming what it
  lacks; and the host's errors name the script by its path in the source
  tree.

    script_test --host=<rlocation> --descriptors=<rlocation>
        --script=<rlocation> ...
"""

from __future__ import annotations

import argparse
import dataclasses
import shlex
import sys
import tempfile
import unittest
from pathlib import Path
from typing import Any

from python.runfiles import runfiles

from ledare.layout import cell_pb2
from ledare.layout.errors import LayoutError
from ledare.layout.geometry import Rect
from ledare.layout.layout_test_pb2 import Pinned, Stated
from ledare.layout.procedural import script_layout
from ledare.layout.routing.lowering import messages
from ledare.layout.routing.lowering.metric import ConstraintError
from ledare.layout.routing.lowering.results import Drawn
from ledare.layout.stick import diagram
from ledare.parameters_pb2 import EdgePin, NoParameters, SingleCuts
from ledare.pdk import pdk as pdk_lib
from ledare.pdk.pdk import Pdk
from ledare.schematic.intents import Symmetric
from ledare.schematic.schematic import (
    Generator,
    Netlist,
    generator,
    ground,
    inout,
    inp,
    no_connect,
)
from ledare.tests.script_layout_test.drawn import drawn
from ledare.units import nm

_BLOCK = "//ledare/layout/procedural:transistor"

# Where the parameters state the drain's pin, along the top edge: over the
# drain's contact, from which its column rises straight.
_PIN_NM = 400


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


class _Files:
    """The test's files, from its arguments."""

    host: Path
    descriptors: Path
    scripts: dict[str, Path]


def _transistor(pdk: Pdk, netlist: Netlist) -> None:
    """The transistor, its source and body on s."""
    core = pdk.device_class("core")
    nmos = core.nmos(w=2 * core.min_length_nm, l=core.min_length_nm)
    netlist.add("M1", nmos, d="d", g="g", s="s", b="s")


@generator(parameters=Stated, ports=[inout("d"), inp("g"), ground("s")])
def stated(p: Stated, pdk: Pdk, netlist: Netlist) -> None:
    """The transistor, at parameters that may state single cuts."""
    _transistor(pdk, netlist)


@generator(
    parameters=Pinned,
    ports=[inout("d", edge="top"), inp("g", edge="bottom"), ground("s")],
)
def pinned(p: Pinned, pdk: Pdk, netlist: Netlist) -> None:
    """The transistor, at parameters that may state its pins' places."""
    _transistor(pdk, netlist)


@generator(parameters=Stated, ports=[inp("bias"), ground("vss")])
def facing(p: Stated, pdk: Pdk, netlist: Netlist) -> None:
    """Two mirrored pairs of transistors, MA and MB above MC and MD, their
    gates on bias, as Stick's gates_facing_mirrored.stk places them, of two
    fingers each, as the expansion's lowered test sizes them: each pair's
    sources on one net, which their row's own metal joins and whose
    contact at the axis they share, so that the row's gate strap spans it,
    and each drain left open."""
    core = pdk.device_class("core")
    nmos = core.nmos(w=nm(2000), l=nm(500), fingers=2)
    for name, source in (
        ("MA", "up_s"),
        ("MB", "up_s"),
        ("MC", "low_s"),
        ("MD", "low_s"),
    ):
        netlist.add(name, nmos, d=no_connect(), g="bias", s=source, b="vss")
    netlist.add_intents(Symmetric(("MA", "MB")), Symmetric(("MC", "MD")))


@generator(
    parameters=Stated,
    ports=[ground("vss"), inout("vdd"), inp("n_g"), inp("p_g")],
)
def framed(p: Stated, pdk: Pdk, netlist: Netlist) -> None:
    """An NMOS and a PMOS, each gate a port of its own and its drain and
    source left open."""
    core = pdk.device_class("core")
    w, l = 2 * core.min_length_nm, core.min_length_nm
    for name, device, gate, body in (
        ("M1", core.nmos(w=w, l=l), "n_g", "vss"),
        ("M2", core.pmos(w=w, l=l), "p_g", "vdd"),
    ):
        netlist.add(name, device, d=no_connect(), g=gate, s=no_connect(), b=body)


@generator(parameters=NoParameters, ports=[inout("d"), inp("g"), ground("s")])
def placing(p: NoParameters, pdk: Pdk, netlist: Netlist) -> None:
    """A block that places the transistor's block."""
    netlist.add("X1", stated(Stated(), pdk), d="d", g="g", s="s")


def _layout(
    name: str, schematic: Generator[Any] = stated
) -> script_layout.ScriptLayout:
    """The script drawing/`name`.stk.star as the block's procedural layout,
    laying out `schematic`, its parameters read by layout_test.proto's
    descriptors."""
    return script_layout.ScriptLayout(
        schematic,
        diagram.Diagram(
            _Files.scripts[name],
            _Files.descriptors,
            ("gf180mcuD",),
            _BLOCK,
            script=True,
        ),
        _Files.host,
    )


def _gf180() -> Pdk:
    return pdk_lib.load("gf180mcuD")


class DrawTest(unittest.TestCase):
    """The Python's drawing step, by name (`drawn_by_python`), as these tests
    held it before the drawers drew by the program: procedural/ may not
    depend on the program (draw/), so they move to it, or go where draw_test
    or 7a's comparison holds their case, at 7c-2b
    (proposals/layout_in_rust.md)."""

    def test_the_block_draws_from_its_script(self) -> None:
        layout = _layout("transistor").drawn_by_python(Stated(), _gf180()).layout
        self.assertEqual(sorted(p.net for p in layout.cell.pins), ["d", "g", "s"])

    def test_a_rail_continued_to_both_edges_is_one_pin(self) -> None:
        """A tap row's rail continued from each of its ends, each a terminal
        of its own, to the cell's left and right edges: the continuations
        take the rail's height and width, and the rail and its pieces are
        the source's one pin from edge to edge, the rectangle that the
        export's `parts` make (drawing/railed.stk.star)."""
        layout = _layout("railed").drawn_by_python(Stated(), _gf180()).layout
        assert layout.native_rows is not None
        rail = layout.native_rows.pins["ground.rail"].rect
        box = layout.cell.bbox
        (pin,) = [p for p in layout.cell.pins if p.net == "s"]
        self.assertEqual(pin.layer, "m1")
        self.assertEqual(pin.rect, Rect(box.x0, rail.y0, box.x1, rail.y1))
        pieces = [
            s.rect
            for s in layout.cell.shapes
            if s.layer == "m1"
            and s.net == "s"
            and s.rect.x0 in (box.x0, rail.x1)
            and s.rect.y0 <= rail.y0
            and rail.y1 <= s.rect.y1
        ]
        self.assertTrue(pieces)
        for rect in pieces:
            self.assertEqual((rect.y0, rect.y1), (rail.y0, rail.y1), rect)

    def test_the_parameters_single_cuts_are_stated(self) -> None:
        """A script's block states its single cuts in its parameters, which
        the host states before the script runs and the drawing states with
        the rows' statements: the cell records them, where a diagram's
        parameters that state them are refused."""
        given = Stated(single_cuts=[SingleCuts(nets=["d"], why="narrow")])
        layout = _layout("transistor").drawn_by_python(given, _gf180()).layout
        self.assertEqual(
            [(list(s.nets), s.why) for s in layout.cell.single_cuts],
            [(["d"], "narrow")],
        )

    def test_a_refusal_of_the_hosts_is_reported_at_its_place(self) -> None:
        with self.assertRaises(script_layout.ScriptError) as raised:
            _layout("refused").drawn_by_python(Stated(), _gf180())
        self.assertEqual(
            str(raised.exception),
            "//ledare/layout/procedural:transistor: its procedural layout fails in "
            "the variant:\n"
            "ledare/layout/procedural/refused.stk.star:7:12: `width` is -1: a "
            "segment's width is a whole number of nm from 0, 0 for its layer's "
            "least\n"
            "    return segment(\n"
            "           ^^^^^^^^\n"
            "ledare/layout/procedural/refused.stk.star:24:5: called here\n"
            '    _column("d_column", drain.landing, -1)\n'
            "    ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^",
        )

    def test_a_lowering_conflict_names_the_scripts_places_and_callers(self) -> None:
        """The drain's and the gate's columns, made by a function of the
        script's, ordered both ways round by another: each thing in the
        conflict is named with its place, and after the notes each place's
        line is shown with the call of the function that made it, `called
        here`, the orders' among them, which the lowering's rows name as
        their source."""
        with self.assertRaises(ConstraintError) as raised:
            _layout("conflict").drawn_by_python(Stated(), _gf180())
        said = str(raised.exception)
        self.assertIn(
            "order there: d_column (conflict.stk.star:10:12) left of g_column "
            "(conflict.stk.star:10:12) on m3",
            said,
        )
        column = 'segment(name, start, edge, layer = "m3", direction = direction)'
        d_call = '_column("d_column", drain.landing, "top", "up")'
        both = "_both_ways(d_column, g_column)"

        self.assertIn(
            "Where the script writes them:\n"
            "conflict.stk.star:10:12: d_column: the segment `d_column` on m3, from "
            "`d_reach.via` up to `d_column_edge`\n"
            f"    return {column}\n"
            f"           {'^' * len(column)}\n"
            "conflict.stk.star:28:16: called here\n"
            f"    d_column = {d_call}\n"
            f"               {'^' * len(d_call)}\n"
            "conflict.stk.star:10:12: g_column: the segment `g_column` on m3, from "
            "`g_reach.via` down to `g_column_edge`\n",
            said,
        )
        for name, line, call in (
            ("there", 14, 'left_of(one, other, layers = ["m3"], name = "there")'),
            ("back", 15, 'left_of(other, one, layers = ["m3"], name = "back")'),
        ):
            with self.subTest(order=name):
                self.assertIn(
                    f"conflict.stk.star:{line}:5: {name}: the order `{name}` of ",
                    said,
                )
                self.assertIn(
                    f"    {call}\n"
                    f"    {'^' * len(call)}\n"
                    "conflict.stk.star:37:5: called here\n"
                    f"    {both}\n"
                    f"    {'^' * len(both)}",
                    said,
                )

    def test_the_stated_pins_are_held_to_the_scripts(self) -> None:
        """The parameters' pins' places, which the script gives to
        `pins_at`, are those that the drawing places; a script that places
        no pins where the parameters state some is refused, in a script's
        words."""
        pdk = _gf180()
        given = Pinned(pins=[EdgePin(port="d", at=nm(_PIN_NM))])
        layout = _layout("pinned", pinned).drawn_by_python(given, pdk).layout
        (pin,) = [p for p in layout.cell.pins if p.net == "d"]
        self.assertEqual(pin.rect.cx, _PIN_NM)
        with self.assertRaisesRegex(
            LayoutError,
            r"//ledare/layout/procedural:transistor: the parameters state where "
            r"its pins stand, but its procedural layout, transistor.stk.star, doesn't "
            r"place them there \(`pins_at`\): give the parameters' pins to the "
            r"script's `pins_at`",
        ):
            _layout("transistor", pinned).drawn_by_python(given, pdk)

    def test_a_parent_is_given_its_childrens_cells(self) -> None:
        """A script whose schematic places blocks, drawn without their
        cells, is refused before anything runs, naming what to pass, as a
        diagram's `DiagramLayout` is; its rows of cells place the cells that
        the children's own layouts drew, given to it (`child_cells.drawn`),
        as script_layout_test's parent draws them."""
        for draw in (
            lambda layout: layout.drawn_by_python(NoParameters(), _gf180()).layout,
            lambda layout: layout(NoParameters(), _gf180()),
            lambda layout: layout.written(NoParameters(), _gf180()),
        ):
            with self.assertRaisesRegex(
                LayoutError,
                r"placing_\w+ places stated_\w+, whose cells a procedural layout "
                r"drawn in a tool's process is given, .*: pass `children`",
            ):
                draw(_layout("transistor", placing))

    def test_what_the_host_writes_is_read_alone(self) -> None:
        """The host's outputs, read as their messages, without the drawing:
        the rows that the script declares, placed, the parameters' single
        cuts among the statements that the rows draw by, and the graph."""
        given = Stated(single_cuts=[SingleCuts(nets=["d"], why="narrow")])
        written = _layout("transistor").written(given, _gf180())
        self.assertTrue(written.declarations.frames)
        self.assertTrue(written.rows.rows)
        self.assertTrue(
            any(s.HasField("single_cuts") for s in written.statements.statements)
        )
        self.assertTrue(written.expanded.graph.nodes)

    def test_each_rows_offset_is_placed_at_its_rows_word(self) -> None:
        """The provenance traces every object of the placed rows with its
        row, as Stick's expansion traces a diagram's, so that a conflict
        places each row's offset, `$row.<row>`, at the call of its row's
        word (`diagram.variables`), and each of the rows' objects that the
        lowering names, a tap's rail and a contact's support among them."""
        written = _layout("transistor").written(Stated(), _gf180())
        text = _Files.scripts["transistor"].read_bytes()
        found = diagram.variables(written.expanded)
        for row, call in (
            ("ground", b'rail("ground", "s")'),
            ("m1", b'row("m1", "M1", sd = "up")'),
        ):
            with self.subTest(row=row):
                place = found["$row." + row]
                self.assertEqual(text[place.start : place.end], call)
        traced = {o.name: o.row for o in written.expanded.provenance if o.row}
        self.assertEqual(traced["native.ground.rail"], "ground")
        self.assertEqual(traced["row.m1"], "m1")
        self.assertTrue(any(n.startswith("native.m1.d.sd.") for n in traced))

    def test_the_drawing_gives_its_graph_and_what_the_lowering_drew(self) -> None:
        """The layout, finished, with the host's `Expanded`, the one that
        `written` reads, and what the lowering drew of it: each of its
        shapes by the name of the graph's thing that drew it, and the rows
        that it drew on."""
        pdk = _gf180()
        layout = _layout("transistor")
        drawn = layout.drawn_by_python(Stated(), pdk)
        self.assertEqual(drawn.expanded, layout.written(Stated(), pdk).expanded)
        self.assertEqual(sorted(p.net for p in drawn.layout.cell.pins), ["d", "g", "s"])
        names = {
            getattr(n, n.WhichOneof("kind")).name for n in drawn.expanded.graph.nodes
        } | {s.name for s in drawn.expanded.graph.segments}
        self.assertTrue(drawn.lowered.shapes)
        self.assertTrue(
            {owner for owner, _ in drawn.lowered.shapes} <= names,
            {owner for owner, _ in drawn.lowered.shapes} - names,
        )
        self.assertIsNotNone(drawn.lowered.native)

    def test_facing_gate_straps_share_one_via_on_the_axis(self) -> None:
        """The two rows' facing gate straps escape to one via, the upper
        one's, which the lower one's access lands on, which their lane holds
        on the rows' axis; a column lands on the wire that runs to it from a
        via held left of the rows, between the two; and the correspondence,
        which pairs each via with itself, holds the column's on the axis,
        x = 0, where the same script without it leaves the column left of
        it."""
        pdk = _gf180()
        drawn = _layout("facing", facing).drawn_by_python(Stated(), pdk)
        graph = drawn.expanded.graph
        gates = [a for a in graph.accesses if a.name in ("shared", "lower_reach")]
        self.assertEqual([a.landing for a in gates], ["shared.via", "shared.via"])
        points = {name: (x, y) for name, x, y in drawn.lowered.points}
        self.assertEqual(points["shared.via"][0], 0)
        self.assertEqual(points["lift"][0], 0)
        self.assertLess(points["end"][0], points["lift"][0])
        self.assertEqual(sorted(p.net for p in drawn.layout.cell.pins), ["bias", "vss"])
        text = _Files.scripts["facing"].read_text()
        free = text[: text.index("    correspondence(")]
        with tempfile.TemporaryDirectory() as work:
            path = Path(work) / "facing.stk.star"
            path.write_text(free)
            unpaired = script_layout.ScriptLayout(
                facing,
                diagram.Diagram(
                    path, _Files.descriptors, ("gf180mcuD",), _BLOCK, script=True
                ),
                _Files.host,
            ).drawn_by_python(Stated(), pdk)
        moved = {name: (x, y) for name, x, y in unpaired.lowered.points}
        self.assertLess(moved["end"][0], moved["lift"][0])
        # Where the solve places it on gf180mcuD, the one PDK drawn here.
        self.assertEqual(moved["lift"][0], -1090)

    def test_frames_stand_side_by_side_aligned_at_their_bottoms(self) -> None:
        """The left frame's rows stand left of the right frame's, their
        boxes at least the stated gap apart, and the two frames' bottom
        rows' boxes at one height, as `align = "bottom"` says."""
        layout = _layout("frames", framed).drawn_by_python(Stated(), _gf180()).layout
        native = layout.native_rows
        assert native is not None
        left, right = native.frames
        self.assertEqual((left.name, right.name), ("left", "right"))
        self.assertGreaterEqual(right.envelope.x0 - left.envelope.x1, 400)
        self.assertEqual(left.envelope.y0, right.envelope.y0)
        self.assertEqual(
            sorted(p.net for p in layout.cell.pins), ["n_g", "p_g", "vdd", "vss"]
        )

    def test_a_conflict_places_a_frames_offset_with_its_callers(self) -> None:
        """The PMOS's row ordered left of the NMOS's, which stands in the
        frame left of it: the conflict's record of the right frame right of
        the left one names its offset, which the report places among the
        script's places, at the call of `frame` that declared it, in the
        script's function, and the call of that function, `called here`."""
        with self.assertRaises(ConstraintError) as raised:
            _layout("frames_conflict", framed).drawn_by_python(Stated(), _gf180())
        said = str(raised.exception)
        self.assertIn("  frame right right of frame left: $frame.right >= ", said)
        call = 'right = _frame("right", [rail("supply", "vdd"), row("p", "M2", sd = "down")])'
        self.assertIn(
            "frames_conflict.stk.star:16:12: $frame.right: the offset of the frame `right`, "
            "as the rows place it\n"
            "    return frame(name, rows)\n"
            f"           {'^' * len('frame(name, rows)')}\n"
            "frames_conflict.stk.star:41:13: called here\n"
            f"    {call}\n",
            said,
        )

    def test_the_cell_is_drawn_once(self) -> None:
        # The drawing program a stand-in that writes the cell that the
        # Python draws (`_stand_in`): the cache is the drawer's, whatever the
        # program draws.
        layout = _layout("transistor")
        pdk = _gf180()
        library = layout.drawn_by_python(Stated(), pdk).layout.cell.library(pdk.name)
        layout = dataclasses.replace(
            layout,
            draw_program=_stand_in(
                library, Path(self.enterContext(tempfile.TemporaryDirectory()))
            ),
        )
        self.assertIs(layout(Stated(), pdk), layout(Stated(), pdk))


def _stand_in(library: cell_pb2.Library, directory: Path) -> Path:
    """A stand-in for the drawing program, in `directory`, that writes
    `library` as the cells of every drawing that it is given (`--cells`),
    and what a drawer reads back beside them, an empty Drawing
    (`--drawing`), a lowering that drew nothing (`--drawn`) and the rows
    that it was given as those that it drew on (`--lowered-rows`), for a
    test of what a drawer does around the program, as its cache."""
    cells = directory / "stand_in_cells.binpb"
    cells.write_bytes(library.SerializeToString(deterministic=True))
    lowered = directory / "stand_in_drawn.binpb"
    lowered.write_bytes(messages.message_of(Drawn((), (), 0)).SerializeToString())
    program = directory / "draw"
    program.write_text(
        "#!/bin/sh\n"
        'for word in "$@"; do\n'
        '  case "$word" in --rows=*) rows="${word#--rows=}";; esac\n'
        "done\n"
        'for word in "$@"; do\n'
        '  case "$word" in\n'
        f'    --cells=*) cp {shlex.quote(str(cells))} "${{word#--cells=}}";;\n'
        '    --drawing=*) : > "${word#--drawing=}";;\n'
        f'    --drawn=*) cp {shlex.quote(str(lowered))} "${{word#--drawn=}}";;\n'
        '    --lowered-rows=*) cp "$rows" "${word#--lowered-rows=}";;\n'
        "  esac\n"
        "done\n"
    )
    program.chmod(0o755)
    return program


class ReferenceTest(unittest.TestCase):
    def test_a_reference_reads_as_the_build_writes_it(self) -> None:
        reference = (
            "script:generator=ledare.tests.script_layout_test.drawn:drawn;"
            "block=//blocks/x:x;script=x.stk.star;descriptors=p.binpb;"
            "pdks=gf180mcuD,sky130A;host=script_layout;draw=drw;subcell_depth=2"
        )
        found = script_layout.ScriptLayout.of(reference, lambda p: Path("/r") / p)
        self.assertIs(found.schematic, drawn)
        self.assertEqual(
            found.script,
            diagram.Diagram(
                Path("/r/x.stk.star"),
                Path("/r/p.binpb"),
                ("gf180mcuD", "sky130A"),
                "//blocks/x:x",
                script=True,
            ),
        )
        self.assertEqual(found.host, Path("/r/script_layout"))
        self.assertEqual(found.draw_program, Path("/r/drw"))
        self.assertEqual(found.name, "//blocks/x:x's x.stk.star")
        # The block's depth, which its subcells' drawing in a process is
        # drawn at, as the build's.
        self.assertEqual(found.subcell_depth, 2)

    def test_a_reference_that_lacks_a_field_fails(self) -> None:
        with self.assertRaisesRegex(ValueError, "lacks descriptors, pdks"):
            script_layout.ScriptLayout.of(
                "script:generator=ledare.tests.script_layout_test.drawn:drawn;"
                "block=b;script=s;host=h;subcell_depth=1"
            )
        with self.assertRaisesRegex(ValueError, "lacks draw, subcell_depth"):
            script_layout.ScriptLayout.of(
                "script:generator=ledare.tests.script_layout_test.drawn:drawn;"
                "block=b;script=s;descriptors=d;pdks=p;host=h"
            )
        with self.assertRaisesRegex(ValueError, "subcell_depth=two is no number"):
            script_layout.ScriptLayout.of(
                "script:generator=ledare.tests.script_layout_test.drawn:drawn;"
                "block=b;script=s;descriptors=d;pdks=p;host=h;draw=w;subcell_depth=two"
            )
        with self.assertRaisesRegex(ValueError, "'colour=red' is no field of it"):
            script_layout.ScriptLayout.of("script:colour=red")
        with self.assertRaisesRegex(ValueError, "is no procedural layout's"):
            script_layout.ScriptLayout.of("stick:block=b")

    def test_the_hosts_errors_name_the_script_by_its_path(self) -> None:
        """The host names the script as the build's action names it, its
        block's package and its file's name, wherever a tool finds it."""
        for block, name in (
            ("//blocks/x:x", "blocks/x/x.stk.star"),
            ("@other//a/b:x", "a/b/x.stk.star"),
        ):
            script = diagram.Diagram(
                Path("/runfiles/_main/x.stk.star"), Path("d"), (), block, script=True
            )
            self.assertEqual(script_layout.name_of(script), name)


def main() -> None:
    parser = argparse.ArgumentParser()
    for flag in ("--host", "--descriptors"):
        parser.add_argument(flag, required=True)
    parser.add_argument("--script", action="append", default=[])
    args, rest = parser.parse_known_args()
    _Files.host = _runfile(args.host)
    _Files.descriptors = _runfile(args.descriptors)
    _Files.scripts = {
        Path(f).name.removesuffix(".stk.star"): _runfile(f) for f in args.script
    }
    unittest.main(argv=[sys.argv[0], *rest])


if __name__ == "__main__":
    main()
