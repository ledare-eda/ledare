# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Subcell flattening (`subcells.flatten`), dummy merging, and pure-`Cell`
subcell file refusals (`gds.write`).

The end-to-end subcell placement, lowering, pass-through, fill, drawn-device,
and dummy-switch checks live in `//ledare/layout/draw:draw_subcells_test`."""

from __future__ import annotations

import copy
import dataclasses
import itertools
import random
import tempfile
import unittest
from collections.abc import Callable, Iterable, Sequence
from pathlib import Path
from typing import cast
from unittest import mock

from ledare.circuit import circuit_pb2
from ledare.layout import _core, cell_pb2, gds
from ledare.layout import fingers as fingers_lib
from ledare.layout import subcells as subcells_lib
from ledare.layout.cell import (
    AllowUnrelatedStatement,
    Cell,
    DeviceRectRecord,
    EndPadOutcome,
    G13Line,
    G13Outcome,
    GapsAlikeStatement,
    GuardRingStatement,
    Instance,
    NamedCut,
    NoMatchedEnclosuresStatement,
    PartialSameMetalStatement,
    Pin,
    RelaxationStatement,
    RowGroupRecord,
    Shape,
    SingleCutsStatement,
    SizedCut,
    SubcellScope,
    TapRowRecord,
    TransistorRowRecord,
    TurnedDeviceRecord,
    from_library,
)
from ledare.layout.geometry import Rect, Transform
from ledare.layout.tech import Tech
from ledare.pdk import pdk_pb2
from ledare.pdk import testing as pdk_testing


class SubcellFilesRefusedTest(unittest.TestCase):
    """`gds.write` doesn't write an unflattened subcell's `Cell`, while
    flattening leaves the placer's cell writable. The golden's Drawing of a
    cell that places a subcell's is the drawing program's to refuse, which
    draw_test's `child_owned` cases hold."""

    def test_no_file_holds_a_subcells_cell(self) -> None:
        pdk = pdk_testing.load("sky130A")
        sub = Cell("chain/first")
        sub.add("m2", Rect(200, 1400, 1800, 1800), "a")
        sub.pin("a", "m2", Rect(200, 1400, 1800, 1800))
        sub.subcell = True
        sub.freeze()

        top = Cell("chain")
        top.place("first", sub)
        top.add("m2", Rect(200, 200, 1800, 600), "b")
        top.pin("b", "m2", Rect(200, 200, 1800, 600))

        self.assertTrue(sub.subcell)
        lib = sub.library(pdk.name)
        self.assertEqual(lib.top, sub.name)
        reloaded = from_library(lib)
        self.assertTrue(reloaded.subcell)

        with tempfile.TemporaryDirectory() as directory:
            at = Path(directory)
            for written in (sub, reloaded, top):
                with self.assertRaises(ValueError) as raised:
                    gds.write(written, Tech(pdk), at / "g.gds")
                self.assertEqual(
                    str(raised.exception),
                    f"{written.name}: the subcell's cell chain/first, a cut of its "
                    "block, which no GDS holds: its placer flattens it",
                )
            self.assertFalse((at / "g.gds").exists())

        self.assertEqual(subcells_lib.flatten(top, circuit_pb2.Module()), ["first"])
        top.freeze()
        self.assertFalse(
            any(i.cell.subcell for _, c in top.walk() for i in c.instances)
        )
        self.assertEqual(list(top.cells()), ["chain"])


# The orientations of a subcell under which its records are flattened: turned
# 180, and mirrored, each moved.
# A subcell's placements: turned 180, mirrored, and turned a quarter, as a
# child block's cell turns, mirrored or not.
_TURNS = (
    Transform(5000, 3000, 180, False),
    Transform(5000, 3000, 0, True),
    Transform(5000, 3000, 90, False),
    Transform(5000, 3000, 270, True),
)


def _records(cell: Cell, cut: Shape, via: Shape) -> None:
    """`cell`'s records of each kind, around `cut`, its cut on n, and `via`,
    a routing via's cut on n that a statement names."""
    line = Shape("m1", Rect(0, 0, 230, 2000), "n")
    cell.single_cuts = [
        SingleCutsStatement(("n",), "every one of its own"),
        SingleCutsStatement(("n",), "the via alone", ("via.A",)),
    ]
    cell.named_cuts = [NamedCut("via.A", via)]
    cell.sized_cuts = [SizedCut("MD3", "drain", cut)]
    cell.no_end_pads = [RelaxationStatement(("n",), (), "no room")]
    cell.no_widening = [RelaxationStatement(("n",), ("m1",), "narrow")]
    cell.least_rows = [RelaxationStatement((), ("poly",), "least poly")]
    cell.g13_lines = [
        G13Line(line, 280, 230, cell_pb2.RELAXED_EXPLANATION_STATED, "narrow")
    ]
    cell.g13_outcomes = [G13Outcome(line, "no room")]
    cell.end_pad_outcomes = [
        EndPadOutcome(cut, "m1", cell_pb2.END_PAD_BLOCKED, "no room", along="x")
    ]
    cell.no_matched_enclosures = [NoMatchedEnclosuresStatement(("M1",), "tight")]
    cell.allow_unrelated_conductors = [AllowUnrelatedStatement(("M1", "M2"), "fine")]
    cell.gaps_alike = [GapsAlikeStatement((("p", "n", 400),), "alike")]
    cell.transistor_rows = [
        TransistorRowRecord(
            Rect(0, 0, 1000, 500),
            (RowGroupRecord("M1", 2, False, True),),
            False,
            (),
            True,
            1,
            False,
            (),
        )
    ]
    cell.tap_rows = [TapRowRecord(Rect(0, 800, 1000, 1100), 1, 400)]
    cell.guard_rings = [
        GuardRingStatement(
            "ring",
            "vss",
            False,
            ("M1",),
            Rect(0, 800, 1000, 1100),
            Rect(0, -600, 1000, -300),
            Rect(-300, -600, 0, 1100),
            Rect(1000, -600, 1300, 1100),
        )
    ]


def _dummy(length_nm: int = 0) -> circuit_pb2.Device:
    """A dummy, as a cell's rows draw one, named `dummy1`, its gate
    `length_nm` long."""
    return circuit_pb2.Device(
        name="dummy1",
        mosfet=circuit_pb2.Mosfet(d="n", g="vss", s="n", b="vss", length_nm=length_nm),
    )


class FlattenTest(unittest.TestCase):
    """`subcells.flatten` of a subcell `first`, of every record, into a cell
    of its own records too, under each of `_TURNS`, each moved record
    carrying the drawing that made it."""

    def _flattened(
        self, turn: Transform, outcomes: Sequence[EndPadOutcome] = ()
    ) -> tuple[Cell, Cell, Cell]:
        """The placer's cell, flattened, the subcell's and the block that it
        placed; the placer's `outcomes`, at the subcell's cut where it
        stands, as its finishing judges one where its metal lands on it."""
        block = Cell("unit")
        block.add("m2", Rect(0, 0, 500, 500), "q")
        block.freeze()
        sub = Cell("top/first")
        cut = Shape("via1", Rect(100, 100, 360, 360), "n")
        via = Shape("via1", Rect(1100, 100, 1360, 360), "n")
        # Its own shapes, and one that a subcell that it flattened in turn,
        # `inner`, drew.
        sub.shapes = [
            cut,
            via,
            Shape("m1", Rect(0, 0, 2000, 460), "n"),
            Shape("m1", Rect(4000, 0, 4230, 2000), "n", scope="inner"),
        ]
        sub.place("X1", block).move(200, 0)
        sub.pin("n", "m1", Rect(0, 0, 2000, 460))
        # Of another size than the cell's own, so a dummy of its own.
        sub.dummy(_dummy(length_nm=500))
        sub.top_to_bottom = True
        sub.abutting = frozenset({"top"})
        _records(sub, cut, via)
        sub.subcells = [
            SubcellScope(
                "inner",
                Transform(10, 20),
                Rect(0, 0, 50, 50),
                single_cuts=(SingleCutsStatement(("n",), "the inner's"),),
                sized_cuts=(
                    SizedCut(
                        "MD4", "source", Shape("contact", Rect(0, 0, 220, 220), "n")
                    ),
                ),
            )
        ]
        sub.subcell = True
        sub.freeze()
        top = Cell("top")
        top.shapes = [Shape("via1", Rect(-900, 100, -640, 360), "n")]
        top.single_cuts = [SingleCutsStatement(("n",), "the block's own")]
        top.named_cuts = [NamedCut("via.A", top.shapes[0])]
        top.no_matched_enclosures = list(sub.no_matched_enclosures)
        top.dummy(_dummy())
        top.pin("n", "m1", Rect(-1000, 0, -500, 460))
        top.place("first", sub).transform = turn
        top.end_pad_outcomes = list(outcomes)
        module = circuit_pb2.Module()
        module.netlist.devices.add(name="M1")
        module.netlist.instances.add(name="X1")
        self.assertEqual(subcells_lib.flatten(top, module), ["first"])
        return top, sub, block

    def test_a_subcells_strips_and_plates_stand_where_it_stood(self) -> None:
        # Its record of each strip and plate, with its device, moved where
        # its placement stands it, a quarter turn and a mirror among them,
        # after the cell's own.
        own = DeviceRectRecord("R2", Rect(-900, 0, -550, 5000))
        units = (
            DeviceRectRecord("R1", Rect(0, 0, 350, 5000)),
            DeviceRectRecord("C1", Rect(1000, 0, 6000, 4000)),
        )
        for turn in _TURNS:
            with self.subTest(turn=turn):
                sub = Cell("top/first")
                sub.add("m1", Rect(0, 0, 2000, 460), "n")
                sub.passives = list(units)
                sub.subcell = True
                sub.freeze()
                top = Cell("top")
                top.add("m1", Rect(-1000, 0, -500, 460), "n")
                top.passives = [own]
                top.place("first", sub).transform = turn
                subcells_lib.flatten(top, circuit_pb2.Module())
                self.assertEqual(
                    top.passives,
                    [own]
                    + [DeviceRectRecord(u.device, turn.rect(u.rect)) for u in units],
                )

    def test_a_subcells_channels_stand_where_it_stood(self) -> None:
        # Its record of each channel, with its device, a dummy's of none,
        # moved where its placement stands it, a quarter turn and a mirror
        # among them, after the cell's own.
        own = DeviceRectRecord("M2", Rect(-900, 0, -750, 1000))
        channels = (
            DeviceRectRecord("M1", Rect(0, 0, 150, 1000)),
            DeviceRectRecord("", Rect(430, 0, 580, 1000)),
        )
        for turn in _TURNS:
            with self.subTest(turn=turn):
                sub = Cell("top/first")
                sub.add("m1", Rect(0, 0, 2000, 460), "n")
                sub.fingers = list(channels)
                sub.subcell = True
                sub.freeze()
                top = Cell("top")
                top.add("m1", Rect(-1000, 0, -500, 460), "n")
                top.fingers = [own]
                top.place("first", sub).transform = turn
                subcells_lib.flatten(top, circuit_pb2.Module())
                self.assertEqual(
                    top.fingers,
                    [own]
                    + [DeviceRectRecord(u.device, turn.rect(u.rect)) for u in channels],
                )
                self.assertEqual(top.passives, [])

    def test_a_findings_line_keeps_its_drawing(self) -> None:
        # The subcell's G13 findings, at a line of its own and at its copy
        # of X1's pin on it, keep their drawings as its shapes do: its
        # own the subcell's path, the copy's X1's, a block that it places,
        # which stands at its own path in the cell, so that the sign-off
        # reports both (signoff/records/records.rs'
        # `record_g13_lines`).
        block = Cell("unit")
        block.add("m2", Rect(0, 0, 500, 500), "q")
        block.freeze()
        line = Shape("m3", Rect(0, 0, 280, 2000), "a")
        sub = Cell("top/first")
        sub.add(line.layer, line.rect, line.net)
        sub.g13_lines = [
            G13Line(
                line,
                310,
                280,
                cell_pb2.RELAXED_EXPLANATION_STATED,
                "measured load",
            ),
            G13Line(line.replace(scope="X1"), 310, 280),
        ]
        sub.place("X1", block)
        sub.subcell = True
        sub.freeze()
        top = Cell("top")
        top.place("first", sub)
        module = circuit_pb2.Module()
        module.netlist.instances.add(name="X1")
        subcells_lib.flatten(top, module)
        self.assertEqual([f.line.scope for f in top.g13_lines], ["first", "X1"])

    def test_a_pin_that_the_subcell_passed_keeps_its_blocks_path(self) -> None:
        # The subcell's copy of its block X1's pin (`Layout.pass_pin`) is
        # X1's metal, scope X1; X1 stands at its own path in the cell, as
        # the flatten places it again, and so does the copy, where the
        # subcell's own shapes take its path; turned as the subcell stands,
        # a quarter among them, the copy still on X1's metal.
        for turn in _TURNS:
            with self.subTest(turn=turn):
                block = Cell("unit")
                block.add("m2", Rect(0, 0, 500, 500), "q")
                block.freeze()
                sub = Cell("top/first")
                sub.add(
                    "m2",
                    Rect(0, 0, 500, 500),
                    "q",
                    cell_pb2.Shape.GENERATED,
                    scope="X1",
                )
                sub.add("m1", Rect(0, 0, 2000, 460), "n")
                sub.place("X1", block)
                sub.subcell = True
                sub.freeze()
                top = Cell("top")
                top.place("first", sub).transform = turn
                module = circuit_pb2.Module()
                module.netlist.instances.add(name="X1")
                subcells_lib.flatten(top, module)
                self.assertEqual(
                    sorted((s.layer, s.scope) for s in top.shapes),
                    [("m1", "first"), ("m2", "X1")],
                )
                (x1,) = top.instances
                (copy,) = [s for s in top.shapes if s.layer == "m2"]
                self.assertEqual(
                    (x1.name, copy.rect),
                    ("X1", x1.transform.rect(Rect(0, 0, 500, 500))),
                )
                self.assertEqual([i.name for i in top.instances], ["X1"])

    def test_the_subcells_contents_are_the_cells_where_it_stood(self) -> None:
        for turn in _TURNS:
            with self.subTest(turn=turn):
                top, sub, block = self._flattened(turn)
                # Its shapes and its block where it stood it, each shape of
                # its scope, its own or its inner's; not its pins, its open
                # layers, its turn top to bottom or its abutting edges; its
                # dummy, of another size than the cell's, renamed after the
                # cell's own.
                ((name, placed),) = [(i.name, i) for i in top.instances]
                self.assertEqual(name, "X1")
                self.assertIs(placed.cell, block)
                self.assertEqual(placed.transform, Transform(200, 0).then(turn))
                self.assertEqual(
                    [(s, s.scope) for s in top.shapes[1:]],
                    [(s.transformed(turn), "first") for s in sub.shapes[:3]]
                    + [(sub.shapes[3].transformed(turn), "first/inner")],
                )
                self.assertEqual(top.shapes[0].scope, "")
                self.assertEqual([p.net for p in top.pins], ["n"])
                self.assertEqual(top.pins[0].rect, Rect(-1000, 0, -500, 460))
                self.assertFalse(top.top_to_bottom)
                self.assertEqual(top.abutting, frozenset())
                self.assertEqual([d.name for d in top.dummies], ["dummy1", "dummy2"])
                # Its geometric records where it stood them, its outcome of
                # its scope.
                self.assertEqual(
                    [f.line for f in top.g13_lines],
                    [sub.g13_lines[0].line.transformed(turn)],
                )
                self.assertEqual(
                    [o.line for o in top.g13_outcomes],
                    [sub.g13_outcomes[0].line.transformed(turn)],
                )
                self.assertEqual(
                    [
                        (o.cut, o.along, o.scope, o.cut.scope)
                        for o in top.end_pad_outcomes
                    ],
                    [
                        (
                            sub.end_pad_outcomes[0].cut.transformed(turn),
                            "y" if turn.rotation % 180 else "x",
                            "first",
                            "first",
                        )
                    ],
                )
                # Its statement of the parameters' matched enclosures, which
                # the cell states too, once.
                self.assertEqual(top.no_matched_enclosures, sub.no_matched_enclosures)

    def test_an_end_has_one_outcome_the_cells(self) -> None:
        # The cell's outcome at the subcell's cut on m1 along y, which its
        # finishing judged again where its metal lands on it: the cell's
        # alone. The subcell's own, along x on m1, is another end, kept,
        # where the subcell stands upright or turned 180; turned a quarter,
        # it runs along y, the cell's end, which the cell's alone holds.
        for turn in _TURNS:
            with self.subTest(turn=turn):
                moved = Shape("via1", Rect(100, 100, 360, 360), "n").transformed(turn)
                top, sub, _ = self._flattened(
                    turn,
                    [
                        EndPadOutcome(moved, "m1", cell_pb2.END_PAD_DRAWN, along="y"),
                        EndPadOutcome(
                            moved,
                            "m2",
                            cell_pb2.END_PAD_BLOCKED,
                            "no room",
                            along="y",
                        ),
                    ],
                )
                self.assertEqual(
                    sorted(
                        (o.metal, o.along, o.status, o.scope)
                        for o in top.end_pad_outcomes
                        if o.cut == moved
                    ),
                    [
                        *(
                            [("m1", "x", cell_pb2.END_PAD_BLOCKED, "first")]
                            if turn.rotation % 180 == 0
                            else []
                        ),
                        ("m1", "y", cell_pb2.END_PAD_DRAWN, ""),
                        ("m2", "y", cell_pb2.END_PAD_BLOCKED, ""),
                    ],
                )

    def test_each_waiver_covers_its_own_drawing_alone(self) -> None:
        # The block's statements stay its own, of its own shapes; the
        # subcell's are its scope's, under their own names, its via named
        # as the block's is, each covering its own drawing's shapes.
        for turn in _TURNS:
            with self.subTest(turn=turn):
                top, sub, _ = self._flattened(turn)
                self.assertEqual(
                    top.single_cuts, [SingleCutsStatement(("n",), "the block's own")]
                )
                self.assertEqual(top.named_cuts, [NamedCut("via.A", top.shapes[0])])
                self.assertEqual(top.no_end_pads, [])
                first, inner = top.subcells
                self.assertEqual(first.single_cuts, tuple(sub.single_cuts))
                self.assertEqual(first.named_cuts, tuple(sub.named_cuts))
                # The cuts that the subcell's rows drew by their size: its
                # scope's, in its frame, the inner's its own, none the
                # block's.
                self.assertEqual(top.sized_cuts, [])
                self.assertEqual(
                    first.sized_cuts, (SizedCut("MD3", "drain", sub.shapes[0]),)
                )
                self.assertEqual(inner.sized_cuts, sub.subcells[0].sized_cuts)
                self.assertEqual(len(inner.sized_cuts), 1)
                self.assertEqual(first.no_end_pads, tuple(sub.no_end_pads))
                self.assertEqual(first.no_widening, tuple(sub.no_widening))
                self.assertEqual(
                    first.allow_unrelated_conductors,
                    tuple(sub.allow_unrelated_conductors),
                )
                self.assertEqual(top.allow_unrelated_conductors, [])
                self.assertEqual(
                    inner.single_cuts, (SingleCutsStatement(("n",), "the inner's"),)
                )

    def test_the_rows_records_are_kept_in_its_frame(self) -> None:
        for turn in _TURNS:
            with self.subTest(turn=turn):
                top, sub, _ = self._flattened(turn)
                first, inner = top.subcells
                self.assertEqual(
                    first,
                    SubcellScope(
                        "first",
                        turn,
                        sub.bbox,
                        tuple(sub.transistor_rows),
                        tuple(sub.tap_rows),
                        tuple(sub.guard_rings),
                        tuple(sub.least_rows),
                        tuple(sub.gaps_alike),
                        tuple(sub.single_cuts),
                        tuple(sub.no_end_pads),
                        tuple(sub.no_widening),
                        tuple(sub.named_cuts),
                        tuple(sub.allow_unrelated_conductors),
                        # The block that the subcell placed, which its
                        # placer now places.
                        ("X1",),
                        tuple(sub.sized_cuts),
                    ),
                )
                self.assertEqual(inner.path, "first/inner")
                self.assertEqual(inner.transform, Transform(10, 20).then(turn))
                # The scopes, and the shapes' scopes, are written and read
                # back as they are.
                top.freeze()
                read = from_library(top.library("gf180mcuD"))
                self.assertEqual(read.subcells, top.subcells)
                self.assertEqual(
                    [s.scope for s in read.shapes], [s.scope for s in top.shapes]
                )

    def test_a_subcells_passives_turns_compose_with_its_placement(self) -> None:
        # The subcell's drawing records each passive whatever its turn: C1
        # upright, its plate 50 by 80, and R1 turned 90. Placed by each of
        # `_TURNS`, mirrored or not, each record's turn is its own followed
        # by the placement's, its plate where the placement puts it: a
        # root cell keeps those that stand turned a quarter, which LVS's
        # reference and the extraction read, so R1, turned 90 in a subcell
        # turned 90, stands turned 180 and is dropped; and a placer that is
        # a subcell itself keeps every one, for its own placer to compose.
        module = circuit_pb2.Module()
        plate = Rect(0, 0, 50, 80)
        for turn in (Transform(500, 0), *_TURNS):
            for nested in (False, True):
                with self.subTest(turn=turn, nested=nested):
                    sub = Cell("top/first")
                    sub.add("m1", Rect(0, 0, 100, 100), "n")
                    sub.turned = [
                        TurnedDeviceRecord("C1", 0, False, (plate,)),
                        TurnedDeviceRecord("R1", 90, False),
                    ]
                    sub.subcell = True
                    sub.freeze()
                    top = Cell("top")
                    top.subcell = nested
                    top.place("first", sub).transform = turn

                    def composed(rotation: int) -> tuple[int, bool]:
                        # Mirrored about x then turned by the placement:
                        # a mirror turns the other way.
                        own = -rotation if turn.mirror else rotation
                        return (turn.rotation + own) % 360, turn.mirror

                    expected = [
                        TurnedDeviceRecord("C1", *composed(0), (turn.rect(plate),)),
                        TurnedDeviceRecord("R1", *composed(90)),
                    ]
                    subcells_lib.flatten(top, module)
                    self.assertEqual(
                        top.turned,
                        [r for r in expected if nested or r.rotation % 180],
                    )
        # Two levels: `inner`, which draws C1 upright, mirrored in `mid`, a
        # subcell itself, which keeps the record mirrored, and `mid` turned
        # 90 by the block: C1 stands mirrored and turned 90, its plate where
        # both placements put it, its mirror kept as the outer placement
        # composes a record that is mirrored already.
        inner = Cell("top/inner")
        inner.add("m1", Rect(0, 0, 100, 100), "n")
        inner.turned = [TurnedDeviceRecord("C1", 0, False, (plate,))]
        inner.subcell = True
        inner.freeze()
        mid = Cell("top/mid")
        mid.subcell = True
        mirrored = Transform(10, 0, 0, True)
        mid.place("inner", inner).transform = mirrored
        subcells_lib.flatten(mid, module)
        self.assertEqual(
            mid.turned,
            [TurnedDeviceRecord("C1", 0, True, (mirrored.rect(plate),))],
        )
        mid.freeze()
        top = Cell("top")
        turned = Transform(0, 500, 90)
        top.place("mid", mid).transform = turned
        subcells_lib.flatten(top, module)
        self.assertEqual(
            top.turned,
            [TurnedDeviceRecord("C1", 90, True, (turned.rect(mirrored.rect(plate)),))],
        )
        # A device turned 90 in a subcell turned 90 stands turned 180.
        sub = Cell("top/first")
        sub.add("m1", Rect(0, 0, 100, 100), "n")
        sub.turned = [TurnedDeviceRecord("R1", 90, False)]
        sub.subcell = True
        sub.freeze()
        top = Cell("top")
        top.subcell = True
        top.place("first", sub).transform = Transform(0, 0, 90)
        subcells_lib.flatten(top, module)
        self.assertEqual(top.turned, [TurnedDeviceRecord("R1", 180, False)])

    def test_a_cell_that_places_no_subcell_is_left_as_it_was(self) -> None:
        top = Cell("top")
        top.single_cuts = [SingleCutsStatement(("n",), "every one")]
        top.add("via1", Rect(0, 0, 260, 260), "n")
        self.assertEqual(subcells_lib.flatten(top, circuit_pb2.Module()), [])
        self.assertEqual(top.single_cuts, [SingleCutsStatement(("n",), "every one")])
        self.assertEqual([s.scope for s in top.shapes], [""])


# A dummy finger's width and its gate's length, in nm.
_W = 1000
_L = 500


def _vss_dummy(fingers: int, length: int = _L) -> circuit_pb2.Device:
    """A dummy on vss, as a row's ends draw one, `fingers` of a gate
    `length` long, named `dummy1`, as a drawing names its first."""
    return circuit_pb2.Device(
        name="dummy1",
        mosfet=circuit_pb2.Mosfet(
            d="vss",
            g="vss",
            s="vss",
            b="vss",
            finger_width_nm=_W,
            length_nm=length,
            fingers=fingers,
            multiplier=1,
        ),
    )


def _dummy_fingers(cell: Cell, xs: Sequence[int], length: int = _L) -> None:
    """A dummy's finger on vss at each of `xs` in `cell`, its gate `length`
    long, and the one dummy that its rows report of them."""
    for x in xs:
        cell.shapes.extend(
            [
                Shape("diff", Rect(x, 0, x + length, _W), ""),
                Shape("diff", Rect(x - 300, 0, x, _W), "vss"),
                Shape("diff", Rect(x + length, 0, x + length + 300, _W), "vss"),
                Shape("poly", Rect(x, -200, x + length, _W + 200), "vss"),
            ]
        )
    cell.dummy(_vss_dummy(len(xs), length))


def _slice(path: str, xs: Sequence[int], length: int = _L) -> Cell:
    """A subcell's own drawing's finished cell, at `path` in `top`, of a
    dummy's finger at each of `xs`."""
    sub = Cell(f"top/{path}")
    _dummy_fingers(sub, xs, length)
    sub.subcell = True
    sub.freeze()
    return sub


class FlattenedDummiesTest(unittest.TestCase):
    """A subcell's dummies, once its placer flattens it, joined to the
    placer's of the same nets and size, at any depth, so that the cell
    reports one a set of nets and a size, by which the fingers' recognition,
    which the matching test, the tap distance and the tap contacts read,
    tells their fingers apart."""

    def _recognised(self, top: Cell) -> list[str]:
        """The device of each finger of `top`, finished, from the left."""
        top.freeze()
        package = circuit_pb2.Package(modules=[circuit_pb2.Module(name="top")])
        found = fingers_lib.fingers(top, package, pdk_pb2.LayoutRules())
        self.assertTrue(all(f.dummy for f in found))
        return [f.device for f in sorted(found, key=lambda f: f.channel.x0)]

    def test_two_subcells_dummies_of_one_kind_are_one(self) -> None:
        # Each slice's row reports its dummy, of one size on vss: in the
        # block, one dummy of their fingers, which the recognition finds.
        top = Cell("top")
        top.place("a", _slice("a", [0]))
        top.place("b", _slice("b", [0, 2000])).move(4000, 0)
        subcells_lib.flatten(top, circuit_pb2.Module())
        self.assertEqual(
            [(d.name, d.mosfet.fingers) for d in top.dummies], [("dummy1", 3)]
        )
        self.assertEqual(self._recognised(top), ["dummy1"] * 3)

    def test_the_placers_own_dummy_takes_its_subcells(self) -> None:
        # The block's own rows' dummy, dummy1, takes the slice's fingers, of
        # its kind, under its own name.
        top = Cell("top")
        _dummy_fingers(top, [-4000])
        top.place("a", _slice("a", [0]))
        subcells_lib.flatten(top, circuit_pb2.Module())
        self.assertEqual(
            [(d.name, d.mosfet.fingers) for d in top.dummies], [("dummy1", 2)]
        )
        self.assertEqual(self._recognised(top), ["dummy1"] * 2)

    def test_dummies_of_two_sizes_stay_two(self) -> None:
        # The second slice's gates are twice as long: its dummy is another,
        # renamed after the first, and the recognition tells their fingers
        # apart by their size.
        top = Cell("top")
        top.place("a", _slice("a", [0]))
        top.place("b", _slice("b", [0], length=2 * _L)).move(4000, 0)
        subcells_lib.flatten(top, circuit_pb2.Module())
        self.assertEqual(
            [(d.name, d.mosfet.length_nm, d.mosfet.fingers) for d in top.dummies],
            [("dummy1", _L, 1), ("dummy2", 2 * _L, 1)],
        )
        self.assertEqual(self._recognised(top), ["dummy1", "dummy2"])

    def test_a_dummy_two_levels_down_joins_the_blocks(self) -> None:
        # `inner`'s dummy joins `outer`'s at outer's flatten, and theirs the
        # block's at the block's: one dummy of all their fingers.
        outer = Cell("top/outer")
        _dummy_fingers(outer, [0])
        outer.place("inner", _slice("outer/inner", [0])).move(2000, 0)
        subcells_lib.flatten(outer, circuit_pb2.Module())
        outer.subcell = True
        outer.freeze()
        self.assertEqual(
            [(d.name, d.mosfet.fingers) for d in outer.dummies], [("dummy1", 2)]
        )
        top = Cell("top")
        _dummy_fingers(top, [-4000])
        top.place("outer", outer)
        subcells_lib.flatten(top, circuit_pb2.Module())
        self.assertEqual(
            [(d.name, d.mosfet.fingers) for d in top.dummies], [("dummy1", 3)]
        )
        self.assertEqual(self._recognised(top), ["dummy1"] * 3)


# subcells.py's flatten as main's Python had it, verbatim but for its
# helpers' names, its own here, for its records of turned passives, which
# it unites by device, turn and mirror, as a capacitor drawn in part stands
# in several drawings (parallel passives, step 3a), and for the cuts that a
# subcell's rows drew alone by their size, which its scope keeps as it keeps
# the routing's named cuts: the reference that the flatten, the extension's
# plan and the records that subcells.py still moves, is held to.
def _reference_flatten(cell: Cell, module: circuit_pb2.Module) -> list[str]:
    """Flattens each subcell that `cell`, a placer's unfinished cell, whose
    module is `module`, places (`Cell.subcell`), in the order of their
    paths, as this module says; the subcells' paths, none where it places
    none, which leaves the cell as it was. A subcell mirrored or turned,
    a quarter among it, stands so: its shapes, its records' places, its
    passives' turns and its scope's frame composed with its placement, as a
    child block's cell does."""
    placed = sorted((i for i in cell.instances if i.cell.subcell), key=_old_name)
    if not placed:
        return []
    taken = {d.name for d in module.netlist.devices}
    taken |= {i.name for i in module.netlist.instances}
    taken |= {d.name for d in cell.dummies}
    numbers = (k for k in itertools.count(1) if f"dummy{k}" not in taken)
    for instance in placed:
        _old_moved(cell, instance, numbers)
    return [i.name for i in placed]


def _old_name(instance: Instance) -> str:
    return instance.name


def _old_dummy_key(mosfet: circuit_pb2.Mosfet) -> bytes:
    """What makes two dummies one: their MOSFETs but their fingers, their
    nets, cell, class, polarity and size, as the rows gather them
    (rows/native/transistor_rows.rs, `gathered`)."""
    key = circuit_pb2.Mosfet()
    key.CopyFrom(mosfet)
    key.ClearField("fingers")
    return key.SerializeToString(deterministic=True)


def _old_moved(cell: Cell, instance: Instance, numbers: Iterable[int]) -> None:
    """The subcell placed as `instance` in `cell` moved into it, as
    `_old_flatten` says: each of its dummies joined to `cell`'s of the same key
    (`_old_dummy_key`), its fingers added, or, of a key that `cell` has none
    of, numbered by `numbers`."""
    sub = instance.cell
    t = instance.transform
    path = instance.name
    cell.instances.remove(instance)
    # A shape's scope is the path of the drawing that drew it, in the cell:
    # the subcell's own and those of the subcells that it flattened compose
    # with its path, but a block that it places stands at its own path in
    # the cell, as it is placed again there, and so does a shape of its
    # that the subcell's `pass_through` copied (`Layout.pass_pin`).
    blocks = {child.name for child in sub.instances}

    def moved(shape: Shape) -> Shape:
        return shape.transformed(t).replace(
            scope=shape.scope
            if shape.scope.split("/")[0] in blocks
            else subcells_lib.within(path, shape.scope),
        )

    cell.shapes.extend(moved(s) for s in sub.shapes)
    for child in sub.instances:
        cell.place(child.name, child.cell).transform = child.transform.then(t)
    counter = iter(numbers)
    for device in sub.dummies:
        same = next(
            (
                d
                for d in cell.dummies
                if _old_dummy_key(d.mosfet) == _old_dummy_key(device.mosfet)
            ),
            None,
        )
        if same is not None:
            same.mosfet.fingers += device.mosfet.fingers
            continue
        renamed = circuit_pb2.Device()
        renamed.CopyFrom(device)
        renamed.name = f"dummy{next(counter)}"
        cell.dummy(renamed)
    for turned in (_old_turned(r, t) for r in sub.turned):
        if not (cell.subcell or turned.rotation % 180):
            continue
        same = [
            k
            for k, held in enumerate(cell.turned)
            if (held.device, held.rotation, held.mirror)
            == (turned.device, turned.rotation, turned.mirror)
        ]
        if not same:
            cell.turned = [*cell.turned, turned]
            continue
        held = cell.turned[same[0]]
        plates = tuple(
            sorted(
                {*held.plates, *turned.plates},
                key=lambda p: (p.x0, p.y0, p.x1, p.y1),
            )
        )
        cell.turned = [
            *cell.turned[: same[0]],
            dataclasses.replace(held, plates=plates),
            *cell.turned[same[0] + 1 :],
        ]
    # A G13 finding's line keeps the drawing that drew it, as a shape
    # does, so that two drawings' findings at one line stay two.
    cell.g13_lines = [
        *cell.g13_lines,
        *(dataclasses.replace(f, line=moved(f.line)) for f in sub.g13_lines),
    ]
    cell.g13_outcomes = [
        *cell.g13_outcomes,
        *(G13Outcome(o.line.transformed(t), o.reason) for o in sub.g13_outcomes),
    ]
    # One outcome an end, a cut's on a metal along a direction: the cell's,
    # where its metal lands on the subcell's cut, as its finishing judged
    # the end among the assembled geometry, after the subcell's own drawing
    # judged it.
    ends = {(o.cut.layer, o.cut.rect, o.metal, o.along) for o in cell.end_pad_outcomes}
    cell.end_pad_outcomes = [
        *cell.end_pad_outcomes,
        *(
            moved
            for moved in (
                _old_end_pad_outcome(o, t, path) for o in sub.end_pad_outcomes
            )
            if (moved.cut.layer, moved.cut.rect, moved.metal, moved.along) not in ends
        ),
    ]
    # A statement of matched enclosures names the block's devices, the
    # parameters' that each drawing states: once in the cell.
    cell.no_matched_enclosures = [
        *cell.no_matched_enclosures,
        *(s for s in sub.no_matched_enclosures if s not in cell.no_matched_enclosures),
    ]
    # A statement of the same metal over part of a group, by the drawing
    # that stated it.
    cell.partial_same_metal = [
        *cell.partial_same_metal,
        *(
            dataclasses.replace(s, scope=subcells_lib.within(path, s.scope))
            for s in sub.partial_same_metal
        ),
    ]
    cell.subcells = [
        *cell.subcells,
        SubcellScope(
            path,
            t,
            sub.bbox,
            tuple(sub.transistor_rows),
            tuple(sub.tap_rows),
            tuple(sub.guard_rings),
            tuple(sub.least_rows),
            tuple(sub.gaps_alike),
            tuple(sub.single_cuts),
            tuple(sub.no_end_pads),
            tuple(sub.no_widening),
            tuple(sub.named_cuts),
            tuple(sub.allow_unrelated_conductors),
            # The blocks that the subcell placed, its own subcells' among
            # them, which the cell now places under their names.
            tuple(sorted(child.name for child in sub.instances)),
            tuple(sub.sized_cuts),
        ),
        *(
            dataclasses.replace(
                scope,
                path=subcells_lib.within(path, scope.path),
                transform=scope.transform.then(t),
            )
            for scope in sub.subcells
        ),
    ]


def _old_turned(record: TurnedDeviceRecord, t: Transform) -> TurnedDeviceRecord:
    """`record`, a subcell's of a passive's turn, where the subcell placed
    by `t` stands it: its drawing's turn followed by `t`'s, a device turned
    90 in a subcell turned 90 standing turned 180, and its plates where `t`
    puts them, sorted."""
    turn = Transform(0, 0, record.rotation, record.mirror).then(
        Transform(0, 0, t.rotation, t.mirror)
    )
    return TurnedDeviceRecord(
        record.device,
        turn.rotation,
        turn.mirror,
        tuple(
            sorted(
                (t.rect(p) for p in record.plates),
                key=lambda p: (p.x0, p.y0, p.x1, p.y1),
            )
        ),
    )


def _old_end_pad_outcome(
    outcome: EndPadOutcome, t: Transform, path: str
) -> EndPadOutcome:
    """`outcome` of the subcell at `path`, placed by `t`, where it stands in
    its placer, its scope and its cut's its placer's names of them, as the
    placer's finishing marks a cut of the subcell's that it judged too, and
    its line's direction as its placer reads it."""
    along = outcome.along
    if along and t.rotation % 180:
        along = "x" if along == "y" else "y"
    cut = outcome.cut.transformed(t)
    return dataclasses.replace(
        outcome,
        cut=cut.replace(scope=subcells_lib.within(path, cut.scope)),
        along=along,
        scope=subcells_lib.within(path, outcome.scope),
    )


# The records that the flatten moves, which the comparisons read.
_MOVED_RECORDS = (
    "turned",
    "g13_lines",
    "g13_outcomes",
    "end_pad_outcomes",
    "no_matched_enclosures",
    "partial_same_metal",
    "subcells",
)


def _kind(rng: random.Random) -> circuit_pb2.Device:
    """A dummy of `rng`'s, of a few kinds (its gate's length), its
    fingers 1 to 3."""
    dummy = _dummy(length_nm=rng.choice([0, 150, 500]))
    dummy.mosfet.fingers = rng.randrange(1, 4)
    return dummy


def _placer(
    rng: random.Random, names: Sequence[str], tag: str = ""
) -> tuple[Cell, circuit_pb2.Module]:
    """A placer's unfinished cell of `rng`'s, placing a subcell under each
    of `names`, by a transform of every turn and mirror: its own shapes, a
    block, dummies and records; each subcell's shapes of every scope (its
    own, a block's that it places and the subcell's below that, a subcell's
    that it flattened), the blocks that it places, its dummies, every record
    and a subcell of its own, flattened; the instances' names tagged by
    `tag`."""
    unit = Cell("unit")
    unit.add("m2", Rect(0, 0, 500, 500), "q")
    unit.freeze()
    other = Cell("other")
    other.add("m1", Rect(0, 0, 100, 100), "a")
    other.freeze()
    top = Cell("top")
    top.add("via1", Rect(-900, 100, -640, 360), "n")
    top.place(f"B{tag}0", unit).move(-5000, 0)
    for k in range(rng.randrange(3)):
        dummy = _kind(rng)
        dummy.name = f"dummy{k + 1}"
        top.dummy(dummy)
    _records(
        top,
        Shape("via1", Rect(-900, 100, -640, 360), "n"),
        Shape("via1", Rect(-1900, 100, -1640, 360), "n"),
    )
    module = circuit_pb2.Module()
    module.netlist.devices.add(name="M1")
    module.netlist.devices.add(name="dummy4")
    module.netlist.instances.add(name="X1")
    for k, name in enumerate(names):
        sub = Cell(f"top/{name}")
        cut = Shape("via1", Rect(100, 100, 360, 360), "n")
        via = Shape("via1", Rect(1100, 100, 1360, 360), "n")
        sub.shapes = [
            cut,
            via,
            Shape("m1", Rect(0, 0, 2000, 460), "n"),
            Shape("m1", Rect(4000, 0, 4230, 2000), "n", scope="inner"),
            Shape("m2", Rect(0, 0, 500, 500), "q", scope=f"X{tag}{k}"),
            Shape("m2", Rect(0, 0, 50, 50), "q", scope=f"X{tag}{k}/below"),
            Shape("m3", Rect(0, 0, 50, 50), "q", scope="elsewhere/X"),
        ]
        sub.place(f"X{tag}{k}", unit).orient(
            rng.choice([0, 90, 180, 270]), rng.random() < 0.5
        ).move(rng.randrange(-3000, 3000), rng.randrange(-3000, 3000))
        sub.place(f"Y{tag}{k}", other)
        for _ in range(rng.randrange(4)):
            sub.dummy(_kind(rng))
        _records(sub, cut, via)
        sub.turned = [
            TurnedDeviceRecord(
                "C1",
                rng.choice([0, 90, 180, 270]),
                rng.random() < 0.5,
                (Rect(0, 0, 10, 20), Rect(-5, 0, 0, 7)),
            )
        ]
        sub.partial_same_metal = [
            PartialSameMetalStatement(("M1", "M2"), rng.choice(["", "inner"]))
        ]
        sub.end_pad_outcomes = [
            *sub.end_pad_outcomes,
            EndPadOutcome(
                cut, "m1", cell_pb2.END_PAD_DRAWN, "", along=rng.choice(["", "x", "y"])
            ),
        ]
        sub.subcells = [
            SubcellScope(
                "inner",
                Transform(10, 20, 90),
                Rect(0, 0, 50, 50),
                single_cuts=(SingleCutsStatement(("n",), "the inner's"),),
            )
        ]
        sub.subcell = True
        sub.freeze()
        top.place(name, sub).transform = Transform(
            rng.randrange(-5000, 5000),
            rng.randrange(-5000, 5000),
            rng.choice([0, 90, 180, 270]),
            rng.random() < 0.5,
        )
    return top, module


def _full(value: object) -> object:
    """`value` with every field of each shape and pin in it, at any depth of
    a record, a tuple or a list, spelled out, as `Shape`'s equality reads
    neither its scope nor its source."""
    if isinstance(value, Shape):
        return (
            "Shape",
            value.layer,
            value.rect,
            value.net,
            value.source,
            value.relaxed_strip,
            value.scope,
        )
    if isinstance(value, Pin):
        return ("Pin", value.net, value.layer, value.rect, value.scope)
    if dataclasses.is_dataclass(value) and not isinstance(value, type):
        return (
            type(value).__name__,
            tuple(_full(getattr(value, f.name)) for f in dataclasses.fields(value)),
        )
    if isinstance(value, list | tuple):
        return (type(value).__name__, tuple(_full(item) for item in value))
    return value


def _state(cell: Cell) -> tuple[object, ...]:
    """What the flatten leaves of `cell`: its instances, by name, transform
    and cell's name, and each instance's identity's place among them; its
    shapes and its moved records, every field of each shape in them; its
    dummies."""
    places: dict[int, int] = {}
    return (
        [
            (i.name, i.transform, i.cell.name, places.setdefault(id(i), len(places)))
            for i in cell.instances
        ],
        _full(list(cell.shapes)),
        list(cell.dummies),
        {name: _full(getattr(cell, name)) for name in _MOVED_RECORDS},
        cell.subcell,
    )


def _counting_reads(cell: Cell, counted: list[int]) -> Callable[[object, str], object]:
    """`Cell.__getattribute__` that counts in `counted` each read of `cell`'s
    records that the flatten moves, which the Python's flatten read again
    for each subcell, as it rebuilt each list."""
    read = object.__getattribute__

    def getattribute(self: object, name: str) -> object:
        if self is cell and name in _MOVED_RECORDS:
            counted[0] += 1
        return read(self, name)

    return getattribute


class ComparedFlattenTest(unittest.TestCase):
    """The flatten, the extension's plan and the records that subcells.py
    moves, against main's Python, kept verbatim (`_reference_flatten`), and
    the count tests of a wide subcell, many subcells and subcells nested
    several levels."""

    maxDiff = None

    def _compared(
        self, top: Cell, module: circuit_pb2.Module
    ) -> tuple[list[str], Cell]:
        """`top` flattened, and the same of a deep copy by the reference,
        alike; the paths and the cell."""
        reference = copy.deepcopy(top)
        found = _outcome(lambda: subcells_lib.flatten(top, module))
        expected = _outcome(lambda: _reference_flatten(reference, module))
        self.assertEqual(found, expected)
        self.assertEqual(_state(top), _state(reference))
        return cast(list[str], found), top

    def test_random_placers_are_flattened_as_the_python_flattened_them(self) -> None:
        rng = random.Random(1214)
        names = ["s0", "a1", "Z", "é", "s0x", "b"]
        for case in range(40):
            with self.subTest(case=case):
                placed = rng.sample(names, rng.randrange(1, 4))
                paths, top = self._compared(*_placer(rng, placed))
                self.assertEqual(paths, sorted(placed))
                self.assertEqual([i.name for i in top.instances][:1], ["B0"])

    def test_a_placer_of_no_subcell_is_left_as_it_was(self) -> None:
        top, module = _placer(random.Random(1), [])
        before = _state(top)
        self.assertEqual(self._compared(top, module)[0], [])
        self.assertEqual(_state(top), before)

    def test_a_subcells_block_named_as_the_placers_is_refused_as_it_was(self) -> None:
        # The second subcell's block X1 under a name that the placer's own
        # block has: `Cell.place`'s CellError, in its words, and the cell
        # left as the Python left it, the first subcell flattened, the
        # second's instance removed, its shapes moved and its records not;
        # and a second subcell placing a block named as the first subcell,
        # which the first's removal left free.
        top, module = _placer(random.Random(2), ["s0", "s1"])
        top.instances[0].name = "X1"
        self.assertEqual(
            self._compared(top, module)[0],
            ("CellError", "top already has an instance X1"),
        )
        unit = Cell("unit")
        unit.add("m2", Rect(0, 0, 500, 500), "q")
        unit.freeze()
        first = Cell("top/a")
        first.add("m1", Rect(0, 0, 1, 1), "n")
        first.subcell = True
        first.freeze()
        second = Cell("top/b")
        second.place("a", unit)
        second.subcell = True
        second.freeze()
        top = Cell("top")
        top.place("a", first)
        top.place("b", second)
        paths, top = self._compared(top, circuit_pb2.Module())
        self.assertEqual(([i.name for i in top.instances], paths), (["a"], ["a", "b"]))

    def test_a_subcell_past_64_bits_is_refused_as_it_was(self) -> None:
        # The error, and the cell left as the Python left it: the subcell's
        # instance removed, its shapes, which raised, not added.
        top, module = _placer(random.Random(3), ["s0"])
        top.instances[1].transform = Transform(2**63 - 100, 0)
        self.assertEqual(self._compared(top, module)[0][0], "OverflowError")

    def test_a_shapes_scope_and_source_are_compared(self) -> None:
        # The comparison reads every field of a shape, a record's too: a
        # scope or a source changed, which `Shape`'s equality doesn't read,
        # tells.
        top, _ = _placer(random.Random(4), ["s0"])
        changed = copy.deepcopy(top)
        shape = changed.shapes[0]
        changed.shapes[0] = shape.replace(scope="elsewhere")
        self.assertEqual(changed.shapes[0], shape)
        self.assertNotEqual(_state(changed), _state(top))
        changed = copy.deepcopy(top)
        line = changed.g13_lines[0]
        changed.g13_lines = [
            dataclasses.replace(line, line=line.line.replace(source=2))
        ]
        self.assertEqual(changed.g13_lines, top.g13_lines)
        self.assertNotEqual(_state(changed), _state(top))

    def test_an_instance_placed_twice_is_flattened_twice_as_it_was(self) -> None:
        # One Instance in the cell's list twice: each occurrence a subcell to
        # flatten, as the Python's sorted list held both, each removed in
        # turn; the subcell places no block, so that its second move places
        # none again.
        sub = Cell("top/s")
        sub.add("m1", Rect(0, 0, 10, 10), "n")
        sub.subcell = True
        sub.freeze()
        top = Cell("top")
        top.place("s", sub).move(100, 0)
        top.instances.append(top.instances[0])
        paths, top = self._compared(top, circuit_pb2.Module())
        self.assertEqual(
            (paths, len(top.instances), len(top.shapes)), (["s", "s"], 0, 2)
        )

    def test_a_subcell_that_holds_the_cells_own_instances_is_as_it_was(self) -> None:
        # The subcell's instances the cell's own list: the Python removed the
        # subcell's instance before it read the list, and so placed again
        # only what the cell placed beside it, which the cell has: its
        # CellError, and the cell as it left it.
        unit = Cell("unit")
        unit.add("m2", Rect(0, 0, 5, 5), "q")
        unit.freeze()
        sub = Cell("top/s")
        sub.add("m1", Rect(0, 0, 10, 10), "n")
        sub.subcell = True
        sub.freeze()
        top = Cell("top")
        top.place("s", sub)
        top.place("B", unit)
        sub.instances = top.instances
        found = self._compared(top, circuit_pb2.Module())[0]
        self.assertEqual(found, ("CellError", "top already has an instance B"))

    def test_a_later_subcell_that_holds_the_cells_list_reads_it_as_it_was(
        self,
    ) -> None:
        # An ordinary subcell `a`, then `b`, which holds the cell's own list
        # of instances: the Python removed `a`'s instance as it took it, and
        # `b`'s before it read the list, so that `b` placed nothing again;
        # the flatten removes every instance that it took before `b` reads,
        # and the cell's list is empty, as the Python left it.
        subcells = []
        for name in ("a", "b"):
            sub = Cell(f"top/{name}")
            sub.add("m1", Rect(0, 0, 10, 10), "n")
            sub.subcell = True
            sub.freeze()
            subcells.append(sub)
        top = Cell("top")
        top.place("a", subcells[0])
        top.place("b", subcells[1])
        subcells[1].instances = top.instances
        paths, top = self._compared(top, circuit_pb2.Module())
        self.assertEqual((paths, list(top.instances)), (["a", "b"], []))

    def test_moving_many_siblings_reads_each_instance_once(self) -> None:
        # Through the extension's own `move`: 3,000 sibling subcells, each
        # instance read once by `placed` and once by its `move`, which finds
        # it by its place, where a reading of the instances before it read
        # 4,501,500 more.
        unit = Cell("unit")
        unit.add("m2", Rect(0, 0, 5, 5), "q")
        unit.freeze()
        top = Cell("top")
        for k in range(3_000):
            sub = Cell(f"top/s{k:04d}")
            sub.add("m1", Rect(0, 0, 10, 10), "n")
            sub.subcell = True
            sub.freeze()
            top.place(f"s{k:04d}", sub).move(k * 20, 0)
        flattening = _core.SubcellsFlattening(top)
        for instance in flattening.placed:
            flattening.move(instance)
        flattening.done()
        self.assertEqual(flattening.instances_read, 2 * 3_000)
        self.assertEqual((len(top.instances), len(top.shapes)), (0, 3_000))

    def test_many_sibling_subcells_are_flattened_as_they_were(self) -> None:
        # 3,000 sibling subcells, each moved in turn, found by its place, the
        # crate's count test's (`Slots`), against the reference.
        names = [f"s{k:04d}" for k in range(3_000)]
        unit = Cell("unit")
        unit.add("m2", Rect(0, 0, 5, 5), "q")
        unit.freeze()
        top = Cell("top")
        for k, name in enumerate(names):
            sub = Cell(f"top/{name}")
            sub.add("m1", Rect(0, 0, 10, 10), "n")
            sub.subcell = True
            sub.freeze()
            top.place(name, sub).move(k * 20, 0)
        top.place("B", unit)
        paths, top = self._compared(top, circuit_pb2.Module())
        self.assertEqual((paths, [i.name for i in top.instances]), (names, ["B"]))

    def test_a_wide_subcell_reads_each_dummy_once(self) -> None:
        # A subcell of 3,000 blocks and 3,000 dummies of 30 kinds, into a
        # cell of 3,000 dummies of 3,000 others: each dummy's MOSFET
        # serialized once, where the Python serialized the cell's again for
        # each of the subcell's, nine million times; the names found by
        # their hash (the crate's count test).
        unit = Cell("unit")
        unit.add("m2", Rect(0, 0, 500, 500), "q")
        unit.freeze()
        sub = Cell("top/wide")
        for k in range(3_000):
            sub.place(f"X{k}", unit).move(k * 600, 0)
            dummy = _dummy(length_nm=100 + k % 30)
            dummy.mosfet.fingers = 1
            sub.dummy(dummy)
        sub.subcell = True
        sub.freeze()
        top = Cell("top")
        for k in range(3_000):
            dummy = _dummy(length_nm=1_000 + k)
            dummy.name = f"own{k}"
            top.dummy(dummy)
        top.place("wide", sub)
        serialized = 0
        key = subcells_lib._key

        def counted(device: circuit_pb2.Device) -> bytes:
            nonlocal serialized
            serialized += 1
            return key(device)

        with mock.patch.object(subcells_lib, "_key", counted):
            self.assertEqual(subcells_lib.flatten(top, circuit_pb2.Module()), ["wide"])
        self.assertEqual(serialized, 6_000)
        self.assertEqual(
            [i.name for i in top.instances], [f"X{k}" for k in range(3_000)]
        )
        self.assertEqual(
            [(d.name, d.mosfet.fingers) for d in top.dummies[3_000:]],
            [(f"dummy{k + 1}", 100) for k in range(30)],
        )

    def test_many_subcells_read_the_cells_records_once(self) -> None:
        # 200 subcells, each of every record: the cell's seven records that
        # the flatten moves read once each, where the Python read each again
        # for each subcell, as it made each list anew of the one before, 1,400
        # reads. And 20 of them against the reference.
        for count, compared in ((20, True), (200, False)):
            with self.subTest(count=count):
                names = [f"s{k:03d}" for k in range(count)]
                top, module = _placer(random.Random(count), names)
                if compared:
                    self._compared(top, module)
                    continue
                counted = [0]
                with mock.patch.object(
                    Cell, "__getattribute__", _counting_reads(top, counted)
                ):
                    subcells_lib.flatten(top, module)
                self.assertEqual(counted[0], len(_MOVED_RECORDS))
                self.assertEqual(len(top.subcells), 2 * count)

    def test_subcells_nested_several_levels_flatten_level_by_level(self) -> None:
        # Six levels, each a subcell of its own drawing placing the level
        # below it, flattened by its placer as each level's `finish` does:
        # each level against the reference, each dummy serialized once a
        # level, and the scopes composed once each.
        rng = random.Random(6)
        below: Cell | None = None
        for level in range(6):
            name = f"s{level}"
            top, module = _placer(rng, [name], tag=f"L{level}_")
            # Dummies enough that a scan, a key a comparison, would read more
            # than one each: three of the cell's own, and three a subcell's.
            for k in range(3):
                dummy = _kind(rng)
                dummy.name = f"own{level}_{k}"
                top.dummy(dummy)
            if below is not None:
                below_copy = copy.deepcopy(below)
                below_copy.subcell = True
                below_copy.freeze()
                top.place(f"n{level}", below_copy).move(level * 10, 0)
            serialized = 0
            key = subcells_lib._key

            def counted(device: circuit_pb2.Device) -> bytes:
                nonlocal serialized
                serialized += 1
                return key(device)

            dummies = len(top.dummies) + sum(
                len(i.cell.dummies) for i in top.instances if i.cell.subcell
            )
            with mock.patch.object(subcells_lib, "_key", counted):
                paths, top = self._compared(top, module)
            self.assertGreater(dummies, 0)
            self.assertEqual(serialized, dummies)
            self.assertEqual(paths, sorted([name, *([f"n{level}"] if below else [])]))
            below = Cell(f"level{level}")
            below.shapes = list(top.shapes)
            below.dummies = list(top.dummies)
            for record in _MOVED_RECORDS:
                setattr(below, record, list(getattr(top, record)))
            for instance in top.instances:
                below.place(instance.name, instance.cell).transform = instance.transform

    def test_drawings_groups_by_scope_and_placed_subcells_without_blocks(self) -> None:
        self.assertEqual(subcells_lib.drawings(Cell("empty")), [[]])

        top = Cell("top")
        own = Shape("m1", Rect(0, 0, 100, 100), "a")
        flattened = Shape("m1", Rect(200, 0, 300, 100), "b", scope="flat")
        top.shapes = [own, flattened]

        sub_b = Cell("sub_b")
        sub_b.subcell = True
        sub_b_own = Shape("m1", Rect(0, 0, 50, 50), "c")
        sub_b_nested = Shape("m1", Rect(10, 10, 60, 60), "d", scope="inner")
        sub_b.shapes = [sub_b_own, sub_b_nested]
        sub_b.freeze()

        sub_a = Cell("sub_a")
        sub_a.subcell = True
        sub_a_own = Shape("m1", Rect(0, 0, 40, 40), "e")
        sub_a.shapes = [sub_a_own]
        sub_a.freeze()

        block = Cell("child_block")
        block.add("m1", Rect(0, 0, 80, 80), "f")
        block.freeze()

        # Place sub_b before sub_a to verify path-sorted order, plus a non-subcell block.
        top.place("z_sub", sub_b).move(1000, 0)
        top.place("a_sub", sub_a).move(500, 0)
        top.place("X1", block).move(2000, 0)

        self.assertEqual(
            subcells_lib.drawings(top),
            [
                [own],
                [flattened],
                [sub_a_own.transformed(Transform(500, 0))],
                [sub_b_own.transformed(Transform(1000, 0))],
                [sub_b_nested.transformed(Transform(1000, 0))],
            ],
        )


def _outcome(call: Callable[[], object]) -> object:
    """What `call` gives, or the type and words of what it raises."""
    try:
        return call()
    except Exception as error:  # noqa: BLE001
        return (type(error).__name__, str(error))


if __name__ == "__main__":
    unittest.main()
