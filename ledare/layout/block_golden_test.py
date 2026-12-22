# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests block_golden.py: which sizes of a block's parameters are varied,
by what path, how each change varies a size, that a variant changes that
size and nothing else, that a test draws the parameters or, given changes,
their variants, that a parent's children are drawn first, also at sizes
that no target draws, that layouts whose fingers aren't the schematic's
are found, and what it hands golden/block_golden.rs, whose own test holds
how it compares them and reports those layouts."""

from __future__ import annotations

import contextlib
import copy
import functools
import io
import os
import subprocess
import sys
import unittest
from collections.abc import Iterator
from pathlib import Path
from typing import cast
from unittest import mock

from google.protobuf.message import Message
from python.runfiles import runfiles

from ledare.circuit import circuit_pb2
from ledare.layout import block_golden, golden_pb2, physical_interface_pb2
from ledare.layout.block_golden_test_pb2 import Parameters, Stage
from ledare.layout.cell import Cell
from ledare.layout.child_cells import ChildLayout, Drawer
from ledare.layout.drawers.diagram_drawer import DiagramLayout
from ledare.layout.errors import LayoutError
from ledare.layout.geometry import Rect
from ledare.layout.golden import drawn_entries_pb2
from ledare.layout.stick.cases import case_drawing, fixture_goldens
from ledare.parameters_pb2 import MosfetSize
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.schematic.procedural.testing import schematic_script
from ledare.units_pb2 import Length
from third_party.python.shard import Shard

# Both PDKs' grid.
GRID = 5


def _size(w: int, l: int = 150, fingers: int = 1, multiplier: int = 1) -> MosfetSize:
    return MosfetSize(
        w=Length(nm=w), l=Length(nm=l), fingers=fingers, multiplier=multiplier
    )


def _params() -> Parameters:
    """Parameters with sizes at the top, in a nested message, repeated, in
    repeated messages (one without a size), and in a map."""
    params = Parameters(
        input=_size(1000),
        stage=Stage(load=_size(2000, fingers=2), spacing=Length(nm=5)),
        pairs=[_size(3000, fingers=3), _size(4000, fingers=4)],
        stages=[
            Stage(load=_size(500)),
            Stage(spacing=Length(nm=10)),
            Stage(load=_size(600, multiplier=2)),
        ],
        spacing=Length(nm=7),
        fingers=3,
    )
    params.by_name["a"].CopyFrom(_size(700))
    return params


PATHS = [
    "input",
    "stage.load",
    "pairs[0]",
    "pairs[1]",
    "stages[0].load",
    "stages[2].load",
]


def _changed(size: MosfetSize, change: str) -> MosfetSize:
    changed = copy.deepcopy(size)
    block_golden.CHANGES[change](changed, GRID)
    return changed


class SizesTest(unittest.TestCase):
    def test_paths(self) -> None:
        params = _params()
        found = list(block_golden.sizes(params))
        self.assertEqual([path for path, _ in found], PATHS)
        self.assertIs(found[1][1], params.stage.load)
        self.assertIs(found[3][1], params.pairs[1])
        self.assertIs(found[5][1], params.stages[2].load)

    def test_parameters_without_sizes_have_none(self) -> None:
        self.assertEqual(list(block_golden.sizes(Parameters(fingers=2))), [])
        self.assertEqual(list(block_golden.sizes(Parameters(stage=Stage()))), [])


class ChangesTest(unittest.TestCase):
    def test_each_change(self) -> None:
        size = _size(3000, fingers=2)
        want = {
            "fingers+1": _size(4500, fingers=3),
            "fingers*2": _size(3000, fingers=4),
            "width*3/2": _size(4500, fingers=2),
            "width*2/3": _size(2000, fingers=2),
            "length*2": _size(3000, l=300, fingers=2),
            "multiplier*2": _size(3000, fingers=2, multiplier=2),
        }
        self.assertEqual(list(want), list(block_golden.CHANGES))
        for change, changed in want.items():
            with self.subTest(change):
                self.assertEqual(_changed(size, change), changed)

    def test_widths_are_rounded_down_to_the_grid(self) -> None:
        # Fingers of 1005 nm, 201 grid steps: half is 502.5 nm, 3/2 is
        # 1507.5 nm; and 2/3 of 1000 nm is 666.7 nm.
        size = _size(2010, fingers=2)
        self.assertEqual(_changed(size, "fingers*2"), _size(2000, fingers=4))
        self.assertEqual(_changed(size, "width*3/2"), _size(3010, fingers=2))
        self.assertEqual(_changed(_size(1000), "width*2/3"), _size(665))
        # A finger of an odd number of grid steps stays as wide.
        self.assertEqual(_changed(_size(1005), "fingers+1"), _size(2010, fingers=2))

    def test_sizes_in_um(self) -> None:
        size = MosfetSize(w=Length(um=2), l=Length(um=0.15), fingers=2)
        self.assertEqual(_changed(size, "fingers+1").w.nm, 3000)
        self.assertEqual(_changed(size, "length*2").l.nm, 300)


class VariantsTest(unittest.TestCase):
    def test_names(self) -> None:
        names = [name for name, _ in block_golden.variants(_params(), GRID)]
        self.assertEqual(
            names,
            [f"{path} {change}" for path in PATHS for change in block_golden.CHANGES],
        )

    def test_only_the_changes_named(self) -> None:
        names = [
            name
            for name, _ in block_golden.variants(
                _params(), GRID, ["width*2/3", "fingers+1"]
            )
        ]
        # In CHANGES's order, whatever the order named.
        self.assertEqual(
            names,
            [
                f"{path} {change}"
                for path in PATHS
                for change in ("fingers+1", "width*2/3")
            ],
        )
        with self.assertRaisesRegex(ValueError, "no such change: width"):
            list(block_golden.variants(_params(), GRID, ["width"]))

    def test_each_variant_changes_its_size_and_nothing_else(self) -> None:
        params = _params()
        before = params.SerializeToString(deterministic=True)
        sizes = dict(block_golden.sizes(params))
        for name, make in block_golden.variants(params, GRID):
            path, change = name.split(" ")
            with self.subTest(name):
                varied = make()
                assert isinstance(varied, Parameters)
                varied_sizes = dict(block_golden.sizes(varied))
                self.assertEqual(varied_sizes[path], _changed(sizes[path], change))
                self.assertNotEqual(varied_sizes[path], sizes[path])
                # Put the size back: the rest is as it was.
                varied_sizes[path].CopyFrom(sizes[path])
                self.assertEqual(varied, params)
        # The parameters themselves aren't changed.
        self.assertEqual(params.SerializeToString(deterministic=True), before)


class _Schematic:
    """Stands in for the schematic of what `_Generator` draws: a module "x"
    without devices."""

    package = circuit_pb2.Package(
        modules=[circuit_pb2.Module(name="x", netlist=circuit_pb2.Netlist())],
        top="x",
    )


class _Drawn:
    """What `_Generator` draws: a cell as wide as the input's width, with a
    channel under no gate if the input has more than one multiplier."""

    def __init__(self, params: Parameters) -> None:
        self.schematic = _Schematic()
        self.cell = Cell("x")
        self.cell.add("m1", Rect(0, 0, params.input.w.nm, 100), "a")
        if params.input.multiplier > 1:
            self.cell.add("diff", Rect(0, 0, 100, 100))
        self.cell.freeze()
        self.drawn = {"M1": params.input.fingers}

    def describe(self) -> str:
        return f"M1 {self.drawn['M1']}"

    @property
    def drawing(self) -> golden_pb2.Drawing:
        """Its golden's Drawing (`child_cells.Drawing`): its cell, what was
        drawn of its device and its description, which the tests here only
        compare and hand over."""
        return golden_pb2.Drawing(
            cells=[self.cell.proto()],
            devices=[
                golden_pb2.DeviceDrawn(device=device, count=count)
                for device, count in sorted(self.drawn.items())
            ],
            bbox=self.cell.bbox.proto(),
            description=self.describe(),
        )


class _Generator:
    """Stands in for a layout generator; can't draw more than 2 fingers,
    and lists its rows after a blank line when it can't, as a diagram's
    placement does."""

    def draw(self, parameters: Parameters, pdk: pdk_lib.Pdk) -> _Drawn:
        if parameters.input.fingers > 2:
            raise LayoutError('M1 has too many fingers\n\nRows:\n    row("M1")')
        return _Drawn(parameters)


# Every change, for the tests of variants.
ALL = list(block_golden.CHANGES)


def _pdks(params: dict[str, Message]) -> dict[str, pdk_lib.Pdk]:
    return {name: pdk_testing.load(name) for name in params}


class EntriesTest(unittest.TestCase):
    def test_shards_partition_pdks_and_variants_in_order(self) -> None:
        generator = cast(Drawer, _Generator())
        params: dict[str, Message] = {
            "sky130A": Parameters(input=_size(1000, fingers=2)),
            "gf180mcuD": Parameters(input=_size(2000)),
        }
        pdks = _pdks(params)
        complete = list(block_golden.entries(generator, params, pdks=pdks, changes=ALL))
        for count in (1, 3, len(complete) + 1):
            shards = [
                list(
                    block_golden.entries(
                        generator,
                        params,
                        pdks=pdks,
                        changes=ALL,
                        shard=Shard(count, index),
                    )
                )
                for index in range(count)
            ]
            with self.subTest(count=count):
                for index, entries in enumerate(shards):
                    self.assertEqual(entries, complete[index::count])
                self.assertEqual(sum(map(len, shards)), len(complete))

    def test_unassigned_variants_are_neither_made_nor_drawn(self) -> None:
        generator = _Generator()
        params: dict[str, Message] = {"sky130A": Parameters(input=_size(1000))}
        # Shard zero of seven has the first of the six variants only.
        with (
            mock.patch.object(
                block_golden, "_varied", wraps=block_golden._varied
            ) as varied,
            mock.patch.object(generator, "draw", wraps=generator.draw) as draw,
        ):
            entries = list(
                block_golden.entries(
                    cast(Drawer, generator),
                    params,
                    pdks=_pdks(params),
                    changes=ALL,
                    shard=Shard(7, 0),
                )
            )
        self.assertEqual([entry.name for entry in entries], ["sky130A input fingers+1"])
        varied.assert_called_once()
        draw.assert_called_once()

    def test_unrecognised_fingers_belong_only_to_their_shard(self) -> None:
        generator = cast(Drawer, _Generator())
        params: dict[str, Message] = {"sky130A": Parameters(input=_size(1000))}
        pdks = _pdks(params)
        for index in range(7):
            unrecognised: list[str] = []
            list(
                block_golden.entries(
                    generator,
                    params,
                    unrecognised,
                    pdks=pdks,
                    changes=ALL,
                    shard=Shard(7, index),
                )
            )
            # multiplier*2, the sixth variant, draws what the stand-in's
            # schematic hasn't.
            self.assertEqual(len(unrecognised), int(index == 5))

    def test_the_parameters_only(self) -> None:
        generator = cast(Drawer, _Generator())
        params: dict[str, Message] = {
            "sky130A": Parameters(input=_size(1000, fingers=2)),
            "gf180mcuD": Parameters(input=_size(2000)),
        }
        entries = list(block_golden.entries(generator, params, pdks=_pdks(params)))
        self.assertEqual([e.name for e in entries], ["sky130A", "gf180mcuD"])
        drawing = entries[0].drawing
        assert drawing is not None
        self.assertEqual(drawing.bbox.x1, 1000)
        self.assertEqual(drawing.description, "M1 2")

    def test_variants_in_place_of_the_parameters(self) -> None:
        generator = cast(Drawer, _Generator())
        params: dict[str, Message] = {
            "sky130A": Parameters(input=_size(1000, fingers=2))
        }
        pdks = _pdks(params)
        entries = {
            e.name: e
            for e in block_golden.entries(generator, params, pdks=pdks, changes=ALL)
        }
        self.assertEqual(
            list(entries), [f"sky130A input {c}" for c in block_golden.CHANGES]
        )
        # The error without the rows listed after it.
        self.assertEqual(
            entries["sky130A input fingers+1"].error,
            "LayoutError: M1 has too many fingers",
        )
        drawing = entries["sky130A input width*3/2"].drawing
        assert drawing is not None
        self.assertEqual(drawing.bbox.x1, 1500)
        self.assertEqual(drawing.description, "M1 2")
        # Some changes only, of every size.
        some = block_golden.entries(
            generator, params, pdks=pdks, changes=["length*2", "fingers+1"]
        )
        self.assertEqual(
            [e.name for e in some],
            ["sky130A input fingers+1", "sky130A input length*2"],
        )

    def test_fingers_that_arent_the_schematics(self) -> None:
        """A layout whose fingers aren't the schematic's is still pinned,
        and reported."""
        generator = cast(Drawer, _Generator())
        params: dict[str, Message] = {"sky130A": Parameters(input=_size(1000))}
        unrecognised: list[str] = []
        entries = {
            e.name: e
            for e in block_golden.entries(
                generator, params, unrecognised, pdks=_pdks(params), changes=ALL
            )
        }
        self.assertIsNotNone(entries["sky130A input multiplier*2"].drawing)
        self.assertEqual(
            unrecognised,
            [
                "sky130A input multiplier*2: x: its fingers aren't the schematic's "
                "MOSFETs':\n  x: channel at (0, 0)-(0.1, 0.1) um has no gate over it"
            ],
        )

    def test_changes_without_sizes_to_vary_fail(self) -> None:
        # A test of size variants that has none would pin nothing.
        generator = cast(Drawer, _Generator())
        params: dict[str, Message] = {"sky130A": Parameters(fingers=2)}
        with self.assertRaisesRegex(
            ValueError, "sky130A's parameters have no ledare.MosfetSize field"
        ):
            list(
                block_golden.entries(
                    generator, params, pdks=_pdks(params), changes=["fingers+1"]
                )
            )

    def test_a_variants_error_is_pinned_without_its_rows(self) -> None:
        """Without the listing of the rows that ends a placement's error,
        "Rows:" or a frame's; a blank line elsewhere, as between a script's
        `fail`'s paragraphs and its call, keeps what follows it."""
        rows = 'E: no\n  a\n\nRows:\n    tap("vss"),  # rows[0]'
        self.assertEqual(block_golden.without_listing(rows), "E: no\n  a")
        framed = "E: no\n\nRows of frame('core', ...):\n    row(\"M1\")\n\na plan"
        self.assertEqual(block_golden.without_listing(framed), "E: no")
        paragraphs = (
            "ValueError: x.schi.star: fail: no current.\n\nA bias needs one.\n"
            "x.schi.star: called here"
        )
        self.assertEqual(block_golden.without_listing(paragraphs), paragraphs)
        # A paragraph that begins as a frame's listing does, but isn't one.
        interest = (
            "ValueError: x.schi.star: fail: no current.\n\nRows of interest:\n"
            "    the pair\nx.schi.star: called here"
        )
        self.assertEqual(block_golden.without_listing(interest), interest)
        quoted = 'E: no\n\nRows of frame("it\'s", ...):\n    row("M1")'
        self.assertEqual(block_golden.without_listing(quoted), "E: no")

    def test_the_parameters_error_is_pinned_whole(self) -> None:
        """Drawn without changes, an entry keeps its error's listing."""
        generator = cast(Drawer, _Generator())
        params: dict[str, Message] = {
            "sky130A": Parameters(input=_size(1000, fingers=3))
        }
        (entry,) = block_golden.entries(generator, params, pdks=_pdks(params))
        self.assertEqual(
            entry.error, 'LayoutError: M1 has too many fingers\n\nRows:\n    row("M1")'
        )

    def test_a_variant_that_cant_be_made_is_pinned_by_its_error(self) -> None:
        # 0.1500005 um isn't a whole number of nm, so twice it can't be made
        # (the stand-in generator doesn't look at the length).
        size = MosfetSize(w=Length(nm=1000), l=Length(um=0.1500005))
        params: dict[str, Message] = {"sky130A": Parameters(input=size)}
        generator = cast(Drawer, _Generator())
        failed = {
            e.name: e.error
            for e in block_golden.entries(
                generator, params, pdks=_pdks(params), changes=ALL
            )
            if e.drawing is None
        }
        self.assertEqual(list(failed), ["sky130A input length*2"])
        self.assertRegex(
            failed["sky130A input length*2"],
            "^ValueError: .* is not a whole number of nanometers$",
        )


@schematic_script(parameters=Stage)
def stage(p: Stage, pdk: pdk_lib.Pdk) -> str:
    """An inverter whose NMOS is `p.load` wide and its PMOS twice as wide,
    at the least length."""
    w = p.load.w.nm
    length = pdk.device_class("core").min_length_nm
    return f"""
        ports([inp("a"), out("y"), supply("vdd"), ground("vss")])
        pmos("MP", "core", d = net("y"), g = net("a"), s = net("vdd"), b = net("vdd"), w = {2 * w}, l = {length})
        nmos("MN", "core", d = net("y"), g = net("a"), s = net("vss"), b = net("vss"), w = {w}, l = {length})
    """


@functools.cache
def stage_layout() -> DiagramLayout:
    """The stage drawn from the inverter's stick diagram
    (testdata/inverter.stk)."""
    return case_drawing.layout(stage, "inverter.stk")


# A parent of one child, the stage in `p.stage`.
staged = schematic_script(
    "staged",
    """
    ports([inp("a"), out("y"), supply("vdd"), ground("vss")])
    instance("X1", child("stage"), a = net("a"), y = net("y"), vdd = net("vdd"), vss = net("vss"))
    """,
    parameters=Parameters,
    children={"stage": stage},
    module=__name__,
)


@functools.cache
def staged_layout() -> DiagramLayout:
    """The stage placed alone in a row of cells, its pins passed through as
    the parent's own (testdata/placed_child.stk)."""
    return case_drawing.layout(staged, "placed_child.stk")


class ParentEntriesTest(unittest.TestCase):
    def test_a_parent_draws_its_children_first(self) -> None:
        """A parent's layout places its children's cells, which the test
        draws first, by the layouts of the children that its target
        declares, as a sweep does: its variants place a child at sizes
        that no target draws. Without them, as commit 887171fec found
        a standalone golden test of the buffer, it draws nothing."""
        params: dict[str, Message] = {
            "gf180mcuD": Parameters(stage=Stage(load=_size(1000)))
        }
        declared = (ChildLayout("stage", stage_layout()),)
        parent = staged_layout()
        unrecognised: list[str] = []
        pdks = _pdks(params)
        entries = list(
            block_golden.entries(
                parent,
                params,
                unrecognised,
                pdks=pdks,
                changes=["width*3/2"],
                children=declared,
            )
        )
        self.assertEqual([e.name for e in entries], ["gf180mcuD stage.load width*3/2"])
        (base,) = block_golden.entries(
            parent, params, unrecognised, pdks=pdks, children=declared
        )
        for entry in (*entries, base):
            with self.subTest(entry.name):
                self.assertEqual(entry.error, "")
                assert entry.drawing is not None
        self.assertEqual(unrecognised, [])
        # The variant's stage is wider than the parameters'.
        self.assertNotEqual(entries[0].drawing, base.drawing)
        (without,) = block_golden.entries(parent, params, pdks=pdks)
        self.assertIn(
            "whose cells a stick diagram drawn in a tool's process is given",
            without.error,
        )

    def test_size_variants_preserve_checked_contracts_only_for_unchanged_children(
        self,
    ) -> None:
        """Varying a parent-local MosfetSize keeps checked child contracts active,
        while varying a child's own MosfetSize strips only that child's stale
        base contract."""
        params: dict[str, Message] = {
            "gf180mcuD": Parameters(input=_size(1000), stage=Stage(load=_size(1000)))
        }
        pdks = _pdks(params)
        bad_iface = physical_interface_pb2.PhysicalInterface(
            format_version=1,
            semantics_version=1,
            identity=physical_interface_pb2.InterfaceIdentity(
                target_label="@@//pkg:stage",
                pdk="gf180mcuD",
                top_cell="stage",
                cell_fingerprint="0" * 64,
                pdk_rules_digest="0" * 64,
                circuit_digest="0" * 64,
                declarations_digest="0" * 64,
            ),
        )
        bad_ident = physical_interface_pb2.ExpectedInterfaceIdentity(
            target_label="@@//pkg:stage",
            pdk="gf180mcuD",
            interface_digest="f" * 64,
            top_cell="stage",
            cell_fingerprint="0" * 64,
        )
        declared = (
            ChildLayout(
                "stage",
                stage_layout(),
                target_label="@@//pkg:stage",
                physical_interface=bad_iface,
                expected_identity=bad_ident,
            ),
        )
        parent = staged_layout()
        entries_by_name = {
            e.name: e
            for e in block_golden.entries(
                parent,
                params,
                pdks=pdks,
                changes=["width*3/2"],
                children=declared,
            )
        }
        # Parent-local `input` changed -> `stage` is unchanged, so its invalid
        # checked contract stays attached and fails validation!
        parent_only = entries_by_name["gf180mcuD input width*3/2"]
        self.assertIsNone(parent_only.drawing)
        self.assertIn("@@//pkg:stage", parent_only.error)
        self.assertIn("malformed physical interface", parent_only.error)

        # Child `stage.load` changed -> `stage`'s stale base contract is stripped
        # so the varied child draws cleanly at its new size.
        child_varied = entries_by_name["gf180mcuD stage.load width*3/2"]
        self.assertEqual(child_varied.error, "")
        self.assertIsNotNone(child_varied.drawing)


class FailedTest(unittest.TestCase):
    """An entry that can't be drawn (`failed`): its error's type and text,
    without the places in source files that an edit above them moves."""

    def test_an_entry_that_cant_be_drawn_keeps_its_error(self) -> None:
        entry = block_golden.failed("x", ValueError("no room"))
        self.assertEqual(entry.error, "ValueError: no room")
        self.assertIsNone(entry.drawing)

    def test_an_errors_source_line_isnt_kept(self) -> None:
        entry = block_golden.failed("x", ValueError("strongarm_layout.py:128: no room"))
        self.assertEqual(entry.error, "ValueError: strongarm_layout.py: no room")
        for text, recorded in [
            ("ota_layout.py:24, item 3: no room", "ota_layout.py, item 3: no room"),
            ("a/b.py:12: x", "a/b.py: x"),
            ("no room", "no room"),
        ]:
            entry = block_golden.failed("x", ValueError(text))
            self.assertEqual(entry.error, f"ValueError: {recorded}")

    def test_moving_a_schematic_files_lines_leaves_its_error_alike(self) -> None:
        # A drawn schematic's `require` whose `why` is two paragraphs, as its
        # front end renders it, and the same `require` lines below it in
        # another file: the golden's error keeps every line of the message
        # and neither the place nor the file's line and carets.
        before = _error(_DECLARE, "require_why_paragraphs.schi")
        after = _error(_DECLARE, "require_why_paragraphs_moved.schi")
        self.assertEqual(
            before,
            "ValueError: require_why_paragraphs.schi: this `require` fails, "
            "where p().copies = 3: A copy beyond three.\n\nThe fourth carries "
            "the tail, which golden_test reads in two places.",
        )
        self.assertEqual(after.replace("_moved", ""), before)
        # Several diagnostics, each of one line.
        self.assertEqual(
            _error(_DECLARE, "require_fails.schi").split("\n"),
            [
                "ValueError: require_fails.schi: this `require` fails, where "
                "p().width = 4000 and p().fingers = 3: the width splits into "
                "whole fingers",
                "require_fails.schi: this `require` fails, where p().copies = 0: "
                "copies, and doubled",
                "require_fails.schi: this `require` fails, where p().copies = 0: "
                "a copy at least",
            ],
        )

    def test_a_scripts_error_keeps_its_calls_without_their_places(self) -> None:
        # A script's `fail` of two paragraphs and its call, as its host
        # renders them, and the same at other lines and columns.
        before = _error(_SCRIPT, "fail_paragraphs.schi.star")
        after = _error(_SCRIPT, "fail_paragraphs_moved.schi.star")
        self.assertEqual(
            before,
            "ValueError: fail_paragraphs.schi.star: fail: the reference current is "
            "-0.99999 A, and no current is.\n\nA bias needs one.\n"
            "fail_paragraphs.schi.star: called here",
        )
        self.assertEqual(after.replace("_moved", ""), before)
        # A place that no line and carets follow keeps its file alone.
        entry = block_golden.failed("x", ValueError("blocks/x/x.schi:3:7: no room"))
        self.assertEqual(entry.error, "ValueError: blocks/x/x.schi: no room")

    def test_a_scripts_row_source_keeps_its_file_alone(self) -> None:
        # A row's source in a procedural layout is its file and its word's
        # line, with no column, which a rows' error names after the host's
        # place: a comment added above the rows changes neither.
        def recorded(line: int, column: int) -> str:
            return block_golden.failed(
                "x",
                ValueError(
                    f"blocks/x/x.stk.star:{line}:{column}: x.stk.star:{line}:"
                    ' row("M1 | M2", sd="up", name="pair"): M1 has 3 fingers\n'
                    f'    row("pair", "M1 | M2", sd = "up"),\n'
                    f"    {'^' * 34}"
                ),
            ).error

        self.assertEqual(
            recorded(12, 5),
            "ValueError: blocks/x/x.stk.star: x.stk.star:"
            ' row("M1 | M2", sd="up", name="pair"): M1 has 3 fingers',
        )
        self.assertEqual(recorded(14, 5), recorded(12, 5))
        # Its number alone, after a file of neither kind, stays.
        entry = block_golden.failed("x", ValueError("a.stk:12: no"))
        self.assertEqual(entry.error, "ValueError: a.stk:12: no")


# The golden files of the schematic front ends' fixtures, by the environment
# variable that names each's rlocation: what the front ends render of each.
_DECLARE = "DECLARE_FIXTURES_GOLDEN"
_SCRIPT = "SCRIPT_FIXTURES_GOLDEN"


def _error(variable: str, fixture: str) -> str:
    """What a golden entry records of the errors that the golden file named
    by `variable` holds of `fixture`, rendered by its front end."""
    files = runfiles.Create()
    located = files.Rlocation(os.environ[variable]) if files is not None else None
    assert located is not None, f"{variable} is not in the runfiles"
    text = Path(located).read_text()
    header = f"\n== {fixture}\n"
    start = text.index(header) + len(header)
    end = text.find("\n== ", start)
    rendered = text[start : end if end >= 0 else len(text)].rstrip("\n")
    return block_golden.failed("x", ValueError(rendered)).error


class HandedOverTest(unittest.TestCase):
    """What the test drew, handed to golden/block_golden.rs, which compares
    it with the golden file (`--entries`): each entry, a Drawing or an
    error, in the order drawn, the layouts whose fingers aren't the
    schematic's, and the golden flags given, the runner's status the
    test's."""

    def test_the_entries_and_the_flags_are_handed_over(self) -> None:
        params: dict[str, Message] = {"sky130A": Parameters(input=_size(1000))}
        drawn = list(
            block_golden.entries(cast(Drawer, _Generator()), params, pdks=_pdks(params))
        )
        entries = [
            *drawn,
            block_golden.Entry("sky130A x fingers*2", error="ValueError: x"),
        ]
        args = block_golden.parser().parse_args(
            [
                "--golden=g",
                "--source=p/g.txtpb",
                "--target=//p:t",
                "--spdx-header=repo/p/license.header",
                "--update",
            ]
        )
        handed: list[tuple[list[str], drawn_entries_pb2.DrawnEntries]] = []

        def run(argv: list[str], check: bool) -> subprocess.CompletedProcess[bytes]:
            words = [str(word) for word in argv]
            (path,) = [
                w.removeprefix("--entries=")
                for w in words
                if w.startswith("--entries=")
            ]
            handed.append(
                (
                    words[1:-1],
                    drawn_entries_pb2.DrawnEntries.FromString(Path(path).read_bytes()),
                )
            )
            return subprocess.CompletedProcess(argv, 3)

        with mock.patch.object(subprocess, "run", run):
            status = block_golden.handed_over(args, entries, ["sky130A: x"])
        self.assertEqual(status, 3)
        ((words, message),) = handed
        self.assertEqual(
            words,
            [
                "--golden=g",
                "--source=p/g.txtpb",
                "--target=//p:t",
                "--spdx-header=repo/p/license.header",
                "--update",
                "--written=",
                "--dump=",
            ],
        )
        self.assertEqual(
            [(e.name, e.WhichOneof("result")) for e in message.entries],
            [("sky130A", "drawing"), ("sky130A x fingers*2", "error")],
        )
        self.assertEqual(message.entries[0].drawing, drawn[0].drawing)
        self.assertEqual(message.entries[1].error, "ValueError: x")
        self.assertEqual(list(message.unrecognised), ["sky130A: x"])

    def test_a_sharded_update_is_refused_before_anything_is_drawn(self) -> None:
        # As golden.rs's `run` refuses it, status 2, in its words, before it
        # draws an entry or the runner runs (commit e25604395, where the
        # shard was drawn first); unsharded, the same flags are handed over.
        def never() -> Iterator[block_golden.Entry]:
            raise AssertionError("an entry drawn")
            yield

        args = block_golden.parser().parse_args(
            ["--source=s", "--target=//p:t", "--update"]
        )
        ran: list[object] = []
        with (
            mock.patch.object(subprocess, "run", lambda *a, **k: ran.append(a)),
            contextlib.redirect_stdout(io.StringIO()) as printed,
        ):
            status = block_golden.handed_over(args, never(), [], shard=Shard(2, 1))
        self.assertEqual(status, 2)
        self.assertEqual(
            printed.getvalue(),
            "--update needs every entry: run it unsharded, with bazel run "
            "--test_sharding_strategy=disabled\n",
        )
        self.assertEqual(ran, [])

    def test_an_update_of_another_modules_golden_is_refused(self) -> None:
        # Its golden file isn't in the workspace that `bazel run` runs in, so
        # `--update` is refused, status 2, in golden.rs's words, before an
        # entry is drawn; without `--update` the repository is handed over.
        def never() -> Iterator[block_golden.Entry]:
            raise AssertionError("an entry drawn")
            yield

        args = block_golden.parser().parse_args(
            [
                "--source=cell/t.txtpb",
                "--target=@@other+//cell:t",
                "--repository=other+",
                "--update",
            ]
        )
        ran: list[object] = []
        with (
            mock.patch.object(subprocess, "run", lambda *a, **k: ran.append(a)),
            contextlib.redirect_stdout(io.StringIO()) as printed,
        ):
            status = block_golden.handed_over(args, never(), [])
        self.assertEqual(status, 2)
        self.assertEqual(
            printed.getvalue(),
            "--update writes cell/t.txtpb into the workspace that bazel run runs in, "
            "but @@other+//cell:t is of another module, @@other+, whose sources "
            "aren't there: update its golden file in that module's own workspace\n",
        )
        self.assertEqual(ran, [])

        args.update = False
        handed: list[list[str]] = []

        def run(argv: list[str], check: bool) -> subprocess.CompletedProcess[bytes]:
            handed.append([str(word) for word in argv][1:-1])
            return subprocess.CompletedProcess(argv, 0)

        with mock.patch.object(subprocess, "run", run):
            self.assertEqual(block_golden.handed_over(args, [], []), 0)
        self.assertEqual(
            handed,
            [
                [
                    "--golden=",
                    "--source=cell/t.txtpb",
                    "--target=@@other+//cell:t",
                    "--repository=other+",
                    "--written=",
                    "--dump=",
                ]
            ],
        )

    def test_a_later_repository_cant_undo_the_macros(self) -> None:
        # Given empty, it would name the main repository; given twice, a
        # later one would override the one that the macro gave, as
        # golden/block_golden.rs refuses either.
        for more, words in [
            (["--repository="], "--repository is empty"),
            (["--repository=other+", "--repository="], "--repository is given twice"),
            (
                ["--repository=other+", "--repository=elsewhere+"],
                "--repository is given twice",
            ),
        ]:
            with (
                contextlib.redirect_stderr(io.StringIO()) as printed,
                self.assertRaises(SystemExit) as stopped,
            ):
                block_golden.parser().parse_args(
                    ["--source=s", "--target=//p:t", "--update", *more]
                )
            self.assertEqual(stopped.exception.code, 2, more)
            self.assertIn(f"error: {words}", printed.getvalue(), more)

    def test_the_drawing_main_refuses_before_it_resolves_the_layout(self) -> None:
        # The standalone golden test, which draws in its process: refused
        # before its layout is resolved, its parameters read or anything is
        # drawn.
        with (
            mock.patch.object(
                block_golden.references,
                "resolve",
                side_effect=AssertionError("the layout resolved"),
            ),
            mock.patch.object(
                block_golden, "_runfile", side_effect=AssertionError("a file read")
            ),
            contextlib.redirect_stdout(io.StringIO()) as printed,
            self.assertRaises(SystemExit) as stopped,
        ):
            block_golden.main(
                [
                    "--source=cell/t.txtpb",
                    "--target=@@other+//cell:t",
                    "--repository=other+",
                    "--layout=stick:cell",
                    "--parameters-file=gf180mcuD=other+/cell/p.binpb",
                    "--update",
                ]
            )
        self.assertEqual(stopped.exception.code, 2)
        self.assertEqual(
            printed.getvalue(),
            "--update writes cell/t.txtpb into the workspace that bazel run runs in, "
            "but @@other+//cell:t is of another module, @@other+, whose sources "
            "aren't there: update its golden file in that module's own workspace\n",
        )


if __name__ == "__main__":
    rest = fixture_goldens.configured(sys.argv[1:])
    unittest.main(argv=[sys.argv[0], *rest])
