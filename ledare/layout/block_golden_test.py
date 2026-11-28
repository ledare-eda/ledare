"""Tests block_golden.py: which sizes of a block's parameters are varied,
by what path, how each change varies a size, that a variant changes that
size and nothing else, that a test draws the parameters or, given changes,
their variants, or reads what layout actions drew, that a parent's
children are drawn first, also at sizes that no target draws, and that
layouts whose fingers aren't the schematic's are reported and fail the
test. That what it reads is what it would draw is generate_test's."""

from __future__ import annotations

import contextlib
import copy
import dataclasses
import functools
import io
import re
import sys
import tempfile
import unittest
from pathlib import Path
from typing import cast
from unittest import mock

from google.protobuf.message import Message

from ledare.circuit import circuit_pb2
from ledare.layout import block_golden, golden_pb2
from ledare.layout.block_golden_test_pb2 import Parameters, Stage
from ledare.layout.cell import Cell
from ledare.layout.child_cells import ChildLayout, Drawer
from ledare.layout.geometry import Rect
from ledare.layout.golden import golden
from ledare.layout.layout import LayoutError
from ledare.layout.stick.cases import case_drawing, fixture_goldens
from ledare.layout.stick.diagram import DiagramLayout
from ledare.parameters_pb2 import MosfetSize
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.procedural.testing import schematic_script
from ledare.units_pb2 import Length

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
        """Its golden's Drawing, as the drawing program writes a drawer's
        (`child_cells.Drawing`)."""
        return golden.cell_drawing(self.cell, self.drawn, self.describe())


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


class EntriesTest(unittest.TestCase):
    def test_shards_partition_pdks_and_variants_in_order(self) -> None:
        generator = cast(Drawer, _Generator())
        params: dict[str, Message] = {
            "sky130A": Parameters(input=_size(1000, fingers=2)),
            "gf180mcuD": Parameters(input=_size(2000)),
        }
        complete = list(block_golden.entries(generator, params, changes=ALL))
        for count in (1, 3, len(complete) + 1):
            shards = [
                list(
                    block_golden.entries(
                        generator,
                        params,
                        changes=ALL,
                        shard=golden.Shard(count, index),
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
                    changes=ALL,
                    shard=golden.Shard(7, 0),
                )
            )
        self.assertEqual([entry.name for entry in entries], ["sky130A input fingers+1"])
        varied.assert_called_once()
        draw.assert_called_once()

    def test_unrecognised_fingers_belong_only_to_their_shard(self) -> None:
        generator = cast(Drawer, _Generator())
        params: dict[str, Message] = {"sky130A": Parameters(input=_size(1000))}
        for index in range(7):
            unrecognised: list[str] = []
            list(
                block_golden.entries(
                    generator,
                    params,
                    unrecognised,
                    changes=ALL,
                    shard=golden.Shard(7, index),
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
        entries = list(block_golden.entries(generator, params))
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
        entries = {
            e.name: e for e in block_golden.entries(generator, params, changes=ALL)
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
            generator, params, changes=["length*2", "fingers+1"]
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
            for e in block_golden.entries(generator, params, unrecognised, changes=ALL)
        }
        self.assertIsNotNone(entries["sky130A input multiplier*2"].drawing)
        self.assertEqual(
            unrecognised,
            [
                "sky130A input multiplier*2: x: its fingers aren't the schematic's "
                "MOSFETs':\n  x: channel at (0, 0)-(0.1, 0.1) um has no gate over it"
            ],
        )

    def test_unrecognised_fingers_fail_the_test(self) -> None:
        """The test fails if a layout's fingers aren't the schematic's, and
        names it; with `--update`, after the golden file is written, it
        names it but keeps the status, so that golden_update goes on. The
        status of a test that fails for its entries stays as it is."""
        problem = "sky130A input multiplier*2: x: its fingers aren't ..."
        for status, update, want in ((0, False, 1), (1, False, 1), (0, True, 0)):
            with self.subTest(status=status, update=update):
                with contextlib.redirect_stdout(io.StringIO()) as printed:
                    self.assertEqual(
                        block_golden.report(status, [problem], update), want
                    )
                self.assertIn(problem, printed.getvalue())
        for status in (0, 1, 2):
            with contextlib.redirect_stdout(io.StringIO()) as printed:
                self.assertEqual(block_golden.report(status, [], False), status)
            self.assertEqual(printed.getvalue(), "")

    def test_changes_without_sizes_to_vary_fail(self) -> None:
        # A test of size variants that has none would pin nothing.
        generator = cast(Drawer, _Generator())
        params: dict[str, Message] = {"sky130A": Parameters(fingers=2)}
        with self.assertRaisesRegex(
            ValueError, "sky130A's parameters have no ledare.MosfetSize field"
        ):
            list(block_golden.entries(generator, params, changes=["fingers+1"]))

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
        (entry,) = block_golden.entries(generator, params)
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
            for e in block_golden.entries(generator, params, changes=ALL)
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
        pmos("MP", "core", d = "y", g = "a", s = "vdd", b = "vdd", w = {2 * w}, l = {length})
        nmos("MN", "core", d = "y", g = "a", s = "vss", b = "vss", w = {w}, l = {length})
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
    instance("X1", child("stage"), a = "a", y = "y", vdd = "vdd", vss = "vss")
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
        that no target draws. Without them, as the review of !697 found
        a standalone golden test of the buffer, it draws nothing."""
        params: dict[str, Message] = {
            "gf180mcuD": Parameters(stage=Stage(load=_size(1000)))
        }
        declared = (ChildLayout("stage", stage_layout()),)
        parent = staged_layout()
        unrecognised: list[str] = []
        entries = list(
            block_golden.entries(
                parent,
                params,
                unrecognised,
                changes=["width*3/2"],
                children=declared,
            )
        )
        self.assertEqual([e.name for e in entries], ["gf180mcuD stage.load width*3/2"])
        (base,) = block_golden.entries(parent, params, unrecognised, children=declared)
        for entry in (*entries, base):
            with self.subTest(entry.name):
                self.assertEqual(entry.error, "")
                assert entry.drawing is not None
        self.assertEqual(unrecognised, [])
        # The variant's stage is wider than the parameters'.
        self.assertNotEqual(entries[0].drawing, base.drawing)
        (without,) = block_golden.entries(parent, params)
        self.assertIn(
            "whose cells a stick diagram drawn in a tool's process is given",
            without.error,
        )


def _write(directory: Path, pdk: str, drawn: _Drawn) -> block_golden.Drawn:
    """What a layout action would write of the stand-in's `drawn` on `pdk`,
    written into `directory`."""
    directory.mkdir(parents=True, exist_ok=True)
    drawing = golden.cell_drawing(drawn.cell, drawn.drawn, drawn.describe())
    files = block_golden.Drawn(
        pdk,
        directory / f"{pdk}_drawing.binpb",
        directory / f"{pdk}_cells.binpb",
        directory / f"{pdk}_circuit.binpb",
    )
    files.drawing.write_bytes(drawing.SerializeToString(deterministic=True))
    files.cells.write_bytes(drawn.cell.library(pdk).SerializeToString())
    files.circuit.write_bytes(drawn.schematic.package.SerializeToString())
    return files


class ReadTest(unittest.TestCase):
    """A block's own golden test reads what its layout actions drew."""

    def setUp(self) -> None:
        self.directory = Path(tempfile.mkdtemp())
        self.drawn = [
            _write(self.directory, "sky130A", _Drawn(Parameters(input=_size(1000)))),
            _write(
                self.directory,
                "gf180mcuD",
                _Drawn(Parameters(input=_size(2000, multiplier=2))),
            ),
        ]

    def test_entries_by_pdk(self) -> None:
        unrecognised: list[str] = []
        entries = list(block_golden.read(self.drawn, unrecognised))
        self.assertEqual([e.name for e in entries], ["sky130A", "gf180mcuD"])
        drawing = entries[1].drawing
        assert drawing is not None
        self.assertEqual(drawing.bbox.x1, 2000)
        self.assertEqual(drawing.description, "M1 1")
        # The second draws a channel under no gate, which the stand-in's
        # schematic hasn't: it is pinned all the same, and reported.
        self.assertEqual(
            unrecognised,
            [
                "gf180mcuD: x: its fingers aren't the schematic's MOSFETs':\n  x: "
                "channel at (0, 0)-(0.1, 0.1) um has no gate over it"
            ],
        )

    def test_shards(self) -> None:
        complete = list(block_golden.read(self.drawn))
        for index in range(2):
            unrecognised: list[str] = []
            entries = list(
                block_golden.read(
                    self.drawn, unrecognised, shard=golden.Shard(2, index)
                )
            )
            self.assertEqual(entries, complete[index::2])
            self.assertEqual(len(unrecognised), index)

    def test_the_files_must_be_of_one_layout_action(self) -> None:
        """The cells must be of the entry's PDK and of the circuit's top
        module, and the Drawing's cells theirs."""
        sky130, gf180 = self.drawn
        other = _Drawn(Parameters(input=_size(3000)))
        cases = {
            "the cells are of gf180mcuD": (sky130, {"cells": gf180.cells}),
            "the cells' top is x, the circuit's y": (
                sky130,
                {"circuit": self.directory / "y.binpb"},
            ),
            "the Drawing's cells aren't the cells'": (
                sky130,
                {"drawing": _write(self.directory / "other", "sky130A", other).drawing},
            ),
        }
        (self.directory / "y.binpb").write_bytes(
            circuit_pb2.Package(top="y").SerializeToString()
        )
        for problem, (drawn, changes) in cases.items():
            with (
                self.subTest(problem),
                self.assertRaisesRegex(
                    ValueError,
                    f"^sky130A: the layout action's files disagree: {re.escape(problem)}",
                ),
            ):
                list(block_golden.read([dataclasses.replace(drawn, **changes)]))

    def _main(self, *arguments: str) -> tuple[int, str]:
        """The test's exit status with `arguments`, and what it printed to
        stderr."""
        with (
            mock.patch.dict("os.environ", {"TEST_UNDECLARED_OUTPUTS_DIR": ""}),
            contextlib.redirect_stdout(io.StringIO()),
            contextlib.redirect_stderr(io.StringIO()) as errors,
            self.assertRaises(SystemExit) as exit,
        ):
            block_golden.main(
                [
                    "--source=blocks/x_layout_golden.txtpb",
                    "--target=//blocks:x_layout_golden",
                    *arguments,
                ]
            )
        return int(exit.exception.code or 0), errors.getvalue()

    def _files(self, drawn: block_golden.Drawn, *flags: str) -> list[str]:
        """The arguments of `flags` that name `drawn`'s files."""
        paths = {
            "--drawing": drawn.drawing,
            "--cells": drawn.cells,
            "--circuit": drawn.circuit,
        }
        return [f"{flag}={drawn.pdk}={paths[flag]}" for flag in flags]

    def test_main_reads_the_files(self) -> None:
        """A test of files without a golden file fails, saying how to
        write it, and `--dump` writes what it read."""
        flags = ("--drawing", "--cells", "--circuit")
        dump = self.directory / "dump"
        arguments = [*self._files(self.drawn[0], *flags), f"--dump={dump}"]
        self.assertEqual(self._main(*arguments)[0], 1)
        self.assertEqual([path.name for path in dump.iterdir()], ["sky130A.txtpb"])

    def test_main_refuses_files_of_different_pdks(self) -> None:
        sky130, gf180 = self.drawn
        arguments = [
            *self._files(sky130, "--drawing", "--cells"),
            *self._files(gf180, "--circuit"),
        ]
        code, errors = self._main(*arguments)
        self.assertEqual(code, 2)
        self.assertIn(
            "--drawing, --cells and --circuit name a layout action's files on the "
            "same PDKs, not on sky130A, sky130A and gf180mcuD",
            errors,
        )

    def test_main_reads_or_draws_not_both(self) -> None:
        flags = ("--drawing", "--cells", "--circuit")
        arguments = [*self._files(self.drawn[0], *flags), "--layout=m:f"]
        code, errors = self._main(*arguments)
        self.assertEqual(code, 2)
        self.assertIn("draw a layout, which --drawing, --cells and", errors)
        code, errors = self._main()
        self.assertEqual(code, 2)
        self.assertIn("give --layout, or --drawing, --cells and --circuit", errors)


if __name__ == "__main__":
    rest = fixture_goldens.configured(sys.argv[1:])
    unittest.main(argv=[sys.argv[0], *rest])
