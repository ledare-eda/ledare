# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests of layouts of blocks of blocks: what a parent's checks find
between the cells that it places, which neither child's own check sees.
Its fixtures build `Placed` cells with child placements and shapes (a via's
among them), finishing each child and parent through `finish_placed` with
each child's finished library passed on `--child-cells`; `OwnShapesByDrawingTest`
places a real child via `testdata/placed_child.stk`'s `pass_through(x1)` so the
copied pins' `scope="X1"` comes from production drawing and flattening.
Direct landing ownership tests (`DrawnLandingsTest`) live in
`//ledare/layout/finish:relaxed_fill_landings_test`."""

from __future__ import annotations

import subprocess
import tempfile
import unittest
from collections.abc import Callable, Sequence
from dataclasses import dataclass
from pathlib import Path

from ledare import units, units_pb2
from ledare.layout import (
    cell_pb2,
    placed_rows_testing,
    statements_pb2,
)
from ledare.layout.cell import Cell, EndPadOutcome, from_library
from ledare.layout.devices import primitives
from ledare.layout.draw import placed_pb2 as draw_placed_pb2
from ledare.layout.errors import LayoutError
from ledare.layout.geometry import Rect
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.runfiles import own_path
from ledare.schematic.procedural.testing import schematic_script
from ledare.schematic.schematic import Block

_FINISH_PLACED = own_path("ledare/layout/draw/finish_placed")
_DRAW = own_path("ledare/layout/draw/draw")
_STICK_EXPAND = own_path("ledare/layout/stick/expansion/stick_expand")
_CASES_DESCRIPTORS = own_path("ledare/layout/stick/cases/cases_descriptors.binpb")
_PLACED_CHILD = own_path("ledare/layout/testdata/placed_child_pq.stk")


@dataclass(frozen=True)
class _Finished:
    """A block's finished cell and its serialized `Library` bytes (for passing
    to a parent on `--child-cells`)."""

    cell: Cell
    library_bytes: bytes


def _rect_msg(rect: Rect) -> cell_pb2.Rect:
    return cell_pb2.Rect(x0=rect.x0, y0=rect.y0, x1=rect.x1, y1=rect.y1)


def _add(
    placed: draw_placed_pb2.Placed,
    layer: str,
    rect: Rect,
    net: str = "",
    *,
    scope: str = "",
) -> None:
    """`rect` on `layer` of `net` written into `placed`'s cell, as a block
    draws a shape of its own."""
    shape = placed.cell.shapes.add(
        layer=layer,
        net=net,
        source=cell_pb2.Shape.BLOCK,
        scope=scope,
    )
    shape.rect.CopyFrom(_rect_msg(rect))


def _pin(placed: draw_placed_pb2.Placed, net: str, layer: str, rect: Rect) -> None:
    pin = placed.cell.pins.add(net=net, layer=layer)
    pin.rect.CopyFrom(_rect_msg(rect))


def _via(
    placed: draw_placed_pb2.Placed,
    tech: Tech,
    net: str,
    x: int,
    y: int,
    *,
    cuts: int = 1,
    along: str = "x",
    horizontal: dict[str, bool] | None = None,
) -> None:
    """A via of `net` from m1 to m2 at (x, y), `cuts` cuts in a row along
    `along`, its pads long along x on the conductors that `horizontal`
    says, written into `placed`'s cell as its routing's, as direct
    drawing drew one (`primitives.via`, `row_regions`)."""
    regions = primitives.row_regions(tech, "m1", "m2", cuts, along)
    for shape in primitives.via(
        tech, "m1", "m2", x, y, net, horizontal, regions=regions
    ):
        added = placed.cell.shapes.add(
            layer=shape.layer,
            net=shape.net,
            source=cell_pb2.Shape.GENERATED,
        )
        added.rect.CopyFrom(_rect_msg(shape.rect))


def _no_end_pads(
    placed: draw_placed_pb2.Placed, net: str, layer: str, why: str
) -> None:
    placed.stated.append(
        statements_pb2.Statement(
            no_end_pads=cell_pb2.RelaxationStatement(
                nets=[net], layers=[layer], why=why
            )
        )
    )


def _no_notch_fill(
    placed: draw_placed_pb2.Placed, net: str, layer: str, why: str
) -> None:
    placed.stated.append(
        statements_pb2.Statement(
            no_notch_fill=cell_pb2.RelaxationStatement(
                nets=[net], layers=[layer], why=why
            )
        )
    )


def _place(
    placed: draw_placed_pb2.Placed,
    name: str,
    child: Cell,
    *,
    x: int = 0,
    y: int = 0,
) -> None:
    placed.cell.placements.add(name=name, cell=child.name, x=x, y=y)


def _finish(
    block: Block,
    pdk: pdk_lib.Pdk,
    placed: draw_placed_pb2.Placed,
    children: Sequence[_Finished] = (),
    *,
    declarations: Path | None = None,
) -> _Finished:
    """Finishes `placed` for `block` on `pdk` through `finish_placed`,
    supplying `children`'s finished libraries via `--child-cells`."""
    finish_bin = placed_rows_testing.runfile(_FINISH_PLACED)
    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        placed_path = work / "placed.binpb"
        circuit_path = work / "circuit.binpb"
        descriptor_path = work / "descriptor.binpb"
        cells_path = work / "cells.binpb"
        placed_path.write_bytes(placed.SerializeToString())
        circuit_path.write_bytes(block.package.SerializeToString(deterministic=True))
        descriptor_path.write_bytes(
            pdk.descriptor.SerializeToString(deterministic=True)
        )
        command = [
            str(finish_bin),
            f"--placed={placed_path}",
            f"--circuit-in={circuit_path}",
            f"--pdk-descriptor={descriptor_path}",
            f"--cells={cells_path}",
        ]
        if declarations is not None:
            command.append(f"--declarations={declarations}")
        for k, child in enumerate(children):
            child_path = work / f"child_{k}.binpb"
            child_path.write_bytes(child.library_bytes)
            command.append(f"--child-cells=the test's child|{child_path}")
        ran = subprocess.run(command, capture_output=True, text=True, check=False)
        if ran.returncode != 0:
            output = (ran.stderr or ran.stdout).strip()
            raise LayoutError(f"finish_placed exited {ran.returncode}: {output}")
        library_bytes = cells_path.read_bytes()
        cell = from_library(cell_pb2.Library.FromString(library_bytes))
        return _Finished(cell, library_bytes)


# A port and nothing else, whose layout is one m3 wire.
strip = schematic_script(
    "strip",
    """
    ports([inout("p", no_connect = True)])
    """,
    parameters=units_pb2.Length,
    module=__name__,
)


def strip_layout(pdk: pdk_lib.Pdk) -> _Finished:
    """An m3 wire 400 nm wide, wider than G13 widens a wire of the least
    width to, 3 um long, its pin, and a marker, which no rule of these
    holds, to give the cell its box, as wide as the wire, so that two
    strips' wires may stand closer than any space without their boxes
    overlapping; finished."""
    block = strip(units.um(1), pdk)
    placed = draw_placed_pb2.Placed()
    _add(placed, "res_mk", Rect(0, -1000, 400, 4000))
    _add(placed, "m3", Rect(0, 0, 400, 3000), "p")
    _pin(placed, "p", "m3", Rect(0, 0, 400, 500))
    return _finish(block, pdk, placed)


# Two strips on nets of their own.
strips = schematic_script(
    "strips",
    """
    ports([inout("a"), inout("b")])
    instance("X1", child("strip"), p = net("a"))
    instance("X2", child("strip"), p = net("b"))
    """,
    parameters=units_pb2.Length,
    children={"strip": lambda _p, pdk: strip(units.um(1), pdk)},
    module=__name__,
)


def strips_layout(gap: int, pdk: pdk_lib.Pdk) -> Cell:
    """The strips' wires `gap` nm apart, their boxes as far, the second's
    2 um higher, so that the wires run side by side for 1 um, and
    the parent's pins on wires of its own over the strips' far ends;
    finished."""
    child = strip_layout(pdk)
    block = strips(units.nm(gap), pdk)
    placed = draw_placed_pb2.Placed()
    _place(placed, "X1", child.cell, x=0, y=0)
    dx, dy = 400 + gap, 2000
    _place(placed, "X2", child.cell, x=dx, y=dy)
    first_box = child.cell.bbox
    second_box = Rect(
        first_box.x0 + dx, first_box.y0 + dy, first_box.x1 + dx, first_box.y1 + dy
    )
    for net, box, y in (("a", first_box, 0), ("b", second_box, 2500)):
        # The wire stands over the strip's, 1 um above its marker's foot.
        x0, y0 = box.x0, box.y0 + 1000 + y
        rect = Rect(x0, y0, x0 + 400, y0 + 500)
        _add(placed, "m3", rect, net)
        _pin(placed, net, "m3", rect)
    return _finish(block, pdk, placed, children=(child,)).cell


# A port and nothing else, whose layout is a rail on a via.
landed = schematic_script(
    "landed",
    """
    ports([inout("p", no_connect = True)])
    """,
    parameters=units_pb2.Length,
    module=__name__,
)


def landed_layout(pdk: pdk_lib.Pdk) -> _Finished:
    """An m1 rail of p 500 nm wide, whose end lands on a via of two cuts up
    to m2, its pin at its far end, which keeps no end pad on m1 by the
    block's own statement (layout_test.py's
    test_g13_direct_via_end_pad_uses_existing_rail), and a marker, which no
    rule of these holds, to give the cell its box; finished."""
    block = landed(units.um(1), pdk)
    tech = Tech(pdk)
    placed = draw_placed_pb2.Placed()
    _add(placed, "res_mk", Rect(-2000, -2000, 2000, 2000))
    _add(placed, "m1", Rect(-1500, -250, 1500, 250), "p")
    _pin(placed, "p", "m1", Rect(-1500, -250, -1000, 250))
    _no_end_pads(placed, "p", "m1", "the block's")
    _via(placed, tech, "p", 1200, 0, cuts=2, along="x")
    return _finish(block, pdk, placed)


# The landed block, whose via its parent lands on.
lands = schematic_script(
    "lands",
    """
    ports([inout("p")])
    instance("X1", child("landed"), p = net("p"))
    """,
    parameters=units_pb2.Length,
    children={"landed": lambda _p, pdk: landed(units.um(1), pdk)},
    module=__name__,
)


def lands_layout(pdk: pdk_lib.Pdk) -> Cell:
    """The block placed, and an m2 line of p 280 nm wide of the parent's
    own that ends on the block's via from the right, its pin at its far
    end; the parent states that p's m1, the block's metal alone, keeps no
    end pads; finished."""
    child = landed_layout(pdk)
    block = lands(units.um(1), pdk)
    placed = draw_placed_pb2.Placed()
    _place(placed, "X1", child.cell)
    cuts = [s.rect for s in child.cell.shapes if s.layer == "via1"]
    box = Rect.bounding(cuts)
    line = Rect(box.x0, box.cy - 140, box.x1 + 3000, box.cy + 140)
    _add(placed, "m2", line, "p")
    _pin(placed, "p", "m2", Rect(line.x1 - 500, line.y0, line.x1, line.y1))
    _no_end_pads(placed, "p", "m1", "the parent's")
    return _finish(block, pdk, placed, children=(child,)).cell


# A port and nothing else, whose layout is a narrow rail.
railed = schematic_script(
    "railed",
    """
    ports([inout("p", no_connect = True)])
    """,
    parameters=units_pb2.Length,
    module=__name__,
)


def railed_layout(pdk: pdk_lib.Pdk) -> _Finished:
    """An m1 rail of p 440 nm wide, wider than a via's own landing, which
    so leaves its end an end, its pin at its far left end, whose right end
    its parent's via lands on, and a marker, which no rule of
    these holds, to give the cell its box; finished."""
    block = railed(units.um(1), pdk)
    placed = draw_placed_pb2.Placed()
    _add(placed, "res_mk", Rect(-2000, -2000, 2000, 2000))
    _add(placed, "m1", Rect(-1500, -220, 1340, 220), "p")
    _pin(placed, "p", "m1", Rect(-1500, -220, -1000, 220))
    return _finish(block, pdk, placed)


# The railed block, on whose rail its parent's via lands.
rails = schematic_script(
    "rails",
    """
    ports([inout("p")])
    instance("X1", child("railed"), p = net("p"))
    """,
    parameters=units_pb2.Length,
    children={"railed": lambda _p, pdk: railed(units.um(1), pdk)},
    module=__name__,
)


def _railed_via(
    pdk: pdk_lib.Pdk,
) -> tuple[draw_placed_pb2.Placed, _Finished]:
    """The railed block placed, and a via of the parent's own from m1 to m2
    on the end of the block's rail, its m1 pad along the rail, which so
    leaves the rail's end an end, its m2 line leading away to its pin."""
    child = railed_layout(pdk)
    tech = Tech(pdk)
    placed = draw_placed_pb2.Placed()
    _place(placed, "X1", child.cell)
    _via(placed, tech, "p", 1200, 0, horizontal={"m1": True})
    line = Rect(1070, -140, 4000, 140)
    _add(placed, "m2", line, "p")
    _pin(placed, "p", "m2", Rect(line.x1 - 500, line.y0, line.x1, line.y1))
    return placed, child


def rails_layout(pdk: pdk_lib.Pdk) -> Cell:
    """The parent's via on the block's rail (`_railed_via`); the parent
    states that p's m1 keeps no end pads; finished."""
    placed, child = _railed_via(pdk)
    _no_end_pads(placed, "p", "m1", "the parent's")
    return _finish(rails(units.um(1), pdk), pdk, placed, children=(child,)).cell


def mixed_rails_layout(pdk: pdk_lib.Pdk) -> Cell:
    """The parent's via on the block's rail (`_railed_via`), and a strip of
    p's m1 of the parent's own over the rail where the end-pad reading
    takes its line, 520 nm across, wider than the rail, so that both
    drawings draw the end; the parent states that p's m1 keeps no end
    pads; finished."""
    placed, child = _railed_via(pdk)
    _add(placed, "m1", Rect(400, -260, 800, 260), "p")
    _no_end_pads(placed, "p", "m1", "the parent's")
    return _finish(rails(units.um(1), pdk), pdk, placed, children=(child,)).cell


def filled_rails_layout(pdk: pdk_lib.Pdk) -> Cell:
    """The parent's via on the block's rail (`_railed_via`), and p's m1 of
    the parent's own above the rail's end, 230 nm from the rail and nearer
    the pad that its end takes, joined to the rail far from it, so that the
    pad leaves a notch that a fill closes; the parent states, alone, that
    p's m1 pads take no fill; finished."""
    placed, child = _railed_via(pdk)
    _add(placed, "m1", Rect(-800, 0, -500, 730), "p")
    _add(placed, "m1", Rect(-800, 450, 1400, 730), "p")
    _no_notch_fill(placed, "p", "m1", "the parent's fill")
    return _finish(rails(units.um(1), pdk), pdk, placed, children=(child,)).cell


# The railed block, on whose rail its parent's via lands, and a net q of the
# parent's own.
crowded_rails = schematic_script(
    "crowded_rails",
    """
    ports([inout("p"), inout("q", no_connect = True)])
    instance("X1", child("railed"), p = net("p"))
    """,
    parameters=units_pb2.Length,
    children={"railed": lambda _p, pdk: railed(units.um(1), pdk)},
    module=__name__,
)


def crowded_rails_layout(pdk: pdk_lib.Pdk) -> Cell:
    """The parent's via on the block's rail (`_railed_via`), and q's m1 wire
    above it, at m1's least space from the rail, too near for the pad that
    the rail's end takes; finished."""
    placed, child = _railed_via(pdk)
    wire = Rect(500, 450, 2000, 730)
    _add(placed, "m1", wire, "q")
    _pin(placed, "q", "m1", wire)
    return _finish(crowded_rails(units.um(1), pdk), pdk, placed, children=(child,)).cell


class PlacedLandingTest(unittest.TestCase):
    def test_a_parent_leaves_a_blocks_unreached_conductor_alone(self) -> None:
        """A parent's m2 lands on a placed block's via, whose m1 is the
        block's alone, and which the block keeps unpadded by its own
        statement: the parent draws no m1 there, so its finishing leaves
        the block's m1 end and statement as the block judged them, drawing
        no m1 pad and recording no m1 outcome at the block's cut."""
        pdk = pdk_testing.load("gf180mcuD")
        cell = lands_layout(pdk)
        (placed,) = cell.instances
        block = {
            o.metal: (o.status, o.why)
            for o in placed.cell.end_pad_outcomes
            if o.cut.layer == "via1"
        }
        self.assertEqual(
            block.get("m1"), (cell_pb2.END_PAD_STATED_NO_END_PADS, "the block's")
        )
        cuts = {
            placed.transform.rect(s.rect)
            for s in placed.cell.shapes
            if s.layer == "via1"
        }
        theirs = [o for o in cell.end_pad_outcomes if o.cut.rect in cuts]
        self.assertNotIn("m1", {o.metal for o in theirs})
        self.assertEqual([s for s in cell.shapes if s.layer == "m1"], [])
        self.assertEqual(
            [
                o
                for o in theirs
                if o.status
                in (
                    cell_pb2.END_PAD_STATED_NO_END_PADS,
                    cell_pb2.END_PAD_STATED_NO_NOTCH_FILL,
                )
            ],
            [],
            theirs,
        )


class OwnViaOnABlocksRailTest(unittest.TestCase):
    """A parent's own via lands on a placed block's narrow m1 rail, at its
    end: the end is the rail's, which the block draws, so no statement of
    the parent's gives it a reason, though the cut is the parent's."""

    def _theirs(self, drawn: Callable[[pdk_lib.Pdk], Cell]) -> list[EndPadOutcome]:
        """The parent's outcomes at its via on m1, as `drawn` draws it on
        gf180mcuD."""
        pdk = pdk_testing.load("gf180mcuD")
        cell = drawn(pdk)
        own = [s.rect for s in cell.shapes if s.layer == "via1" and not s.relaxed_strip]
        self.assertTrue(own)
        theirs = [
            o for o in cell.end_pad_outcomes if o.cut.rect in own and o.metal == "m1"
        ]
        self.assertTrue(theirs)
        return theirs

    def test_a_parents_statement_explains_not_the_blocks_rail(self) -> None:
        # Its `no_end_pads` gives no reason, and the end, the block's,
        # says its direction, along x, as the sign-off finds it by the
        # block's metal (`finishing_relaxed`).
        theirs = self._theirs(rails_layout)
        self.assertEqual(
            [
                o
                for o in theirs
                if o.status
                in (
                    cell_pb2.END_PAD_STATED_NO_END_PADS,
                    cell_pb2.END_PAD_STATED_NO_NOTCH_FILL,
                )
            ],
            [],
        )
        self.assertEqual({o.along for o in theirs}, {"x"})

    def test_an_end_that_both_draw_is_not_the_parents_alone(self) -> None:
        # The parent's strip stands with the rail where the reading takes
        # the line: the end is both drawings', so the parent's statement
        # gives it no reason either.
        theirs = self._theirs(mixed_rails_layout)
        self.assertEqual(
            [
                o
                for o in theirs
                if o.status
                in (
                    cell_pb2.END_PAD_STATED_NO_END_PADS,
                    cell_pb2.END_PAD_STATED_NO_NOTCH_FILL,
                )
            ],
            [],
        )

    def test_a_parents_fill_statement_explains_not_the_blocks_rail(self) -> None:
        # The pad leaves a notch beside the parent's metal, which a fill
        # closes; the parent's `no_notch_fill`, stated alone, keeps it out
        # not, as the end is the block's: the pad is drawn, with its fill.
        theirs = self._theirs(filled_rails_layout)
        self.assertEqual(
            [(o.status, o.why) for o in theirs], [(cell_pb2.END_PAD_DRAWN, "")]
        )

    def test_a_blocked_end_of_the_blocks_says_its_direction(self) -> None:
        # q's wire leaves the rail's end no room for its pad: the parent
        # records the blocker it measured, along x, the end's direction.
        theirs = self._theirs(crowded_rails_layout)
        self.assertEqual(
            [(o.status, bool(o.why), o.along) for o in theirs],
            [(cell_pb2.END_PAD_BLOCKED, True, "x")],
        )


# Two ports on parallel m3 wires 290 nm apart (above gf180mcuD's 280 nm
# least space, below its 310 nm G13 relaxed space), pinned over their whole
# metal so a parent's `pass_through` copies both.
close_pins = schematic_script(
    "close_pins",
    """
    ports([inout("p", no_connect = True), inout("q", no_connect = True)])
    """,
    parameters=units_pb2.Length,
    module=__name__,
)


def close_pins_layout(pdk: pdk_lib.Pdk) -> _Finished:
    """Two 400 nm m3 wires of p and q, 290 nm apart, each pinned over its
    whole wire, finished."""
    block = close_pins(units.um(1), pdk)
    placed = draw_placed_pb2.Placed()
    _add(placed, "res_mk", Rect(-1000, -1000, 2500, 4000))
    for net, x0 in (("p", 0), ("q", 690)):
        wire = Rect(x0, 0, x0 + 400, 3000)
        _add(placed, "m3", wire, net)
        _pin(placed, net, "m3", wire)
    return _finish(block, pdk, placed)


# A parent placing `close_pins` as X1 and passing its pins through.
passed_child = schematic_script(
    "passed_child",
    """
    ports([inout("p"), inout("q")])
    instance("X1", child("close_pins"), p = net("p"), q = net("q"))
    """,
    parameters=units_pb2.Length,
    children={"close_pins": lambda _p, pdk: close_pins(units.um(1), pdk)},
    module=__name__,
)


class OwnShapesByDrawingTest(unittest.TestCase):
    def test_a_copy_of_a_placed_cells_pin_is_that_cells(self) -> None:
        """A `pass_through(x1)` copy of placed child X1's pins (drawn by the
        production stick pipeline on `testdata/placed_child.stk`) carries
        `scope="X1"` from production pin copying (`applied.rs`'s `pass_pin`),
        so `finish_placed --child-cells` flattens both the copies and X1's own
        wires under `"X1"` (producing no parent G13 space finding for X1's
        290 nm internal pair), whereas an unscoped parent-drawn wire at the
        same 290 nm spacing from X1's other wire produces a space finding."""
        pdk = pdk_testing.load("gf180mcuD")
        child = close_pins_layout(pdk)
        block = passed_child(units.um(1), pdk)
        expand_bin = placed_rows_testing.runfile(_STICK_EXPAND)
        draw_bin = placed_rows_testing.runfile(_DRAW)
        descriptors = placed_rows_testing.runfile(_CASES_DESCRIPTORS)
        diagram = placed_rows_testing.runfile(_PLACED_CHILD)

        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory)
            prep = placed_rows_testing.prepare_stick(
                work,
                block,
                pdk,
                label="//ledare/layout:placed_child",
                descriptors=descriptors,
                path=diagram,
                name="placed_child_pq.stk",
                parameters=units.um(1),
                children=(child.cell,),
            )
            expanded_path = work / "expanded.binpb"
            lowered_path = work / "lowered.binpb"
            placed_rows_testing.run(
                [
                    str(expand_bin),
                    f"--diagram={prep.diagram}",
                    f"--descriptors={prep.descriptors}",
                    f"--message={prep.message}",
                    f"--pdks={prep.pdks_arg}",
                    f"--pdk-descriptors={prep.pdk_descriptors}",
                    prep.variant_flag,
                    f"--rows={prep.rows}",
                    f"--output={expanded_path}",
                ],
                "stick_expand on placed_child.stk",
            )
            placed_rows_testing.run(
                [
                    str(draw_bin),
                    "draw",
                    f"--block={prep.label}",
                    f"--variant={prep.variant}",
                    f"--pdk={pdk.name}",
                    f"--diagram={prep.diagram}",
                    f"--descriptors={prep.descriptors}",
                    f"--pdks={prep.pdks_arg}",
                    f"--pdk-descriptors={prep.pdk_descriptors}",
                    f"--parameters-text={prep.parameters_text}",
                    f"--parameters={prep.parameters}",
                    f"--circuit-in={prep.circuit}",
                    f"--images={prep.images}",
                    f"--pdk-descriptor={prep.descriptor}",
                    f"--declarations={prep.declared}",
                    f"--statements={prep.statements}",
                    f"--rows={prep.rows}",
                    f"--expanded={expanded_path}",
                    *prep.draw_child_flags,
                    f"--gds={work / 'unused.gds'}",
                    f"--cells={work / 'unused_cells.binpb'}",
                    f"--drawing={work / 'unused_drawing.binpb'}",
                    f"--drawn-circuit={work / 'unused_drawn.binpb'}",
                    f"--circuit={work / 'unused_circuit.binpb'}",
                    f"--lowered={lowered_path}",
                ],
                "draw --lowered on placed_child.stk",
            )
            lowered = draw_placed_pb2.Placed.FromString(lowered_path.read_bytes())
            # Production pin copying (`pass_through(x1)`) must place X1 and tag
            # the copied pins with `scope="X1"`.
            self.assertEqual([p.name for p in lowered.cell.placements], ["X1"])
            self.assertEqual(
                sorted(
                    (s.net, s.scope) for s in lowered.cell.shapes if s.layer == "m3"
                ),
                [("p", "X1"), ("q", "X1")],
            )
            # Finishing through `finish_placed --child-cells` keeps both copies
            # under X1's path, so X1's internal 290 nm pair triggers no space
            # finding in the parent.
            finished = _finish(
                block, pdk, lowered, children=(child,), declarations=prep.declared
            ).cell
            self.assertEqual(
                sorted((s.net, s.scope) for s in finished.shapes if s.layer == "m3"),
                [("p", "X1"), ("q", "X1")],
            )
            self.assertEqual(
                [
                    line
                    for line in finished.g13_lines
                    if line.kind == cell_pb2.RELAXED_SPACE
                ],
                [],
            )
            # Positive control: an unscoped parent-drawn wire on p at the same
            # 290 nm distance from X1's q wire DOES belong to the parent ("")
            # and triggers a G13 space finding against X1.
            with_parent_wire = draw_placed_pb2.Placed()
            with_parent_wire.CopyFrom(lowered)
            (p_copy,) = [
                s for s in lowered.cell.shapes if s.layer == "m3" and s.net == "p"
            ]
            _add(with_parent_wire, "m3", Rect.of(p_copy.rect), "p")
            parent_drawn = _finish(
                block,
                pdk,
                with_parent_wire,
                children=(child,),
                declarations=prep.declared,
            ).cell
            spaces = [
                line
                for line in parent_drawn.g13_lines
                if line.kind == cell_pb2.RELAXED_SPACE
            ]
            # One finding against the `pass_through` copy of q (scope="X1") and
            # one against X1's own flattened q wire (path="X1").
            self.assertEqual(
                [
                    (line.target_width_nm, line.drawn_width_nm, line.explanation)
                    for line in spaces
                ],
                [
                    (310, 290, cell_pb2.RELAXED_EXPLANATION_UNEXPLAINED),
                    (310, 290, cell_pb2.RELAXED_EXPLANATION_UNEXPLAINED),
                ],
            )


class SpaceAcrossChildrenTest(unittest.TestCase):
    def test_two_childrens_metal_nearer_than_the_relaxed_space(self) -> None:
        """G13's space check of a parent finds two children's wires of
        different nets nearer than m3's relaxed space, 310 nm on gf180mcuD,
        that neither child's own check sees: at 290 nm a finding that
        nothing explains, at 310 none."""
        pdk = pdk_testing.load("gf180mcuD")
        for gap, found in ((290, 1), (310, 0)):
            with self.subTest(gap=gap):
                cell = strips_layout(gap, pdk)
                spaces = [
                    line
                    for line in cell.g13_lines
                    if line.kind == cell_pb2.RELAXED_SPACE
                ]
                self.assertEqual(len(spaces), found)
                for line in spaces:
                    self.assertEqual(
                        (line.target_width_nm, line.drawn_width_nm, line.explanation),
                        (310, gap, cell_pb2.RELAXED_EXPLANATION_UNEXPLAINED),
                    )
                for instance in cell.instances:
                    self.assertEqual(
                        [
                            l
                            for l in instance.cell.g13_lines
                            if l.kind == cell_pb2.RELAXED_SPACE
                        ],
                        [],
                    )


if __name__ == "__main__":
    unittest.main()
