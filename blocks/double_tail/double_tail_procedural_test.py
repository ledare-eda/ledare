"""The procedural double tail's script (double_tail_procedural_layout.star,
which holds the excerpts of docs/proposals/procedural_layouts.md, "The
format", as they stand there) run through the host, `script_layout`, as a
tool runs it (ledare/layout/procedural/script_layout.py, `written`),
against the authored construction's Python that it was ported from
(double_tail_authored_layout.py, `routing`), byte for byte: the graph that
each writes, the rows' declarations but for their sources, which are the
script's lines and the Python's, the statements in their order, and the
rows placed. At the block's own parameters, the host's outputs in the
test's process are those that the block's `LedareScriptLayout` actions
wrote, byte for byte, so that the parity is the build's. As step 6a
wrote the Python's orders from the top down and its outputs' gates one
bundle of each net's gate, as the script states them.

The cases (`cases`): the block's parameters on each PDK, with its dummy
switches and without them; each of the size variants that
//framework_tests:double_tail_procedural_size_variants_golden draws; and
those of its variants check, which take the other side of each choice by
the sizes. Where the Python's rows can't be placed, or its construction
refuses the rows, the host refuses them too, at the script's places.

The Python's graph is its `Design`'s, on the rows that `place_double_tail`
places, without its lowering, and its statements those that the layout
generator states before a layout draws, the parameters' single cuts and
matched devices' least enclosures, which it states before it places the
rows, as the host does: the enclosures move the matched devices'
contacts, and with them where two rows' ground straps meet the rail at
one x (sky130A's tail1 fingers*2). The host is given the variant's files
as a tool writes them.

    double_tail_procedural_test --script=<rlocation> --descriptors=<rlocation>
        --host=<rlocation> --layout-script <pdk> <rlocation> ... ...

each `--layout-script` the files that the host's action wrote on the PDK
(`<block>_<pdk>_layout_script`).
"""

from __future__ import annotations

import argparse
import functools
import re
import sys
import unittest
from collections.abc import Callable, Iterator
from pathlib import Path

from google.protobuf import text_format
from google.protobuf.message import Message
from python.runfiles import runfiles

from blocks.double_tail import double_tail_procedural_parameters
from blocks.double_tail.double_tail import double_tail
from blocks.double_tail.double_tail_authored_layout import routing
from blocks.double_tail.double_tail_layout import place_double_tail
from blocks.double_tail.double_tail_pb2 import DoubleTailParameters
from ledare.layout.block_golden import CHANGES, variants
from ledare.layout.errors import LayoutError
from ledare.layout.layout import (
    Layout,
    parameters_no_matched_enclosures,
    parameters_single_cuts,
)
from ledare.layout.procedural import script_layout
from ledare.layout.routing.graph_messages import message_of
from ledare.layout.routing.graph_pb2 import Graph
from ledare.layout.rows.declarations_pb2 import Declarations
from ledare.layout.rows.declared import captured, normal, same
from ledare.layout.rows.placed_pb2 import Rows
from ledare.layout.statements_messages import message_of as statement_message
from ledare.layout.statements_pb2 import Statements
from ledare.layout.stick import diagram
from ledare.layout.stick.expansion.expansion_pb2 import Expanded
from ledare.pdk import pdk as pdks
from ledare.pdk.pdk import Pdk

_BLOCK = "//blocks/double_tail:double_tail_procedural"

# The changes of the size variants' golden (framework_tests/BUILD.bazel,
# `_SIZE_CHANGES`), which vary each of the block's sizes.
_SIZE_CHANGES = ("fingers+1", "fingers*2", "length*2")

# By PDK, the size variants of
# //framework_tests:double_tail_procedural_variants_check_test_<pdk> (a size
# field and a change of block_golden's, with the dummy switches or without
# them), which take the other side of each choice by the sizes that the
# block's sizes take one side of.
CHECKED: dict[str, list[tuple[str, str, bool]]] = {
    "gf180mcuD": [
        ("latch_p", "fingers*2", False),
        ("latch_p", "fingers*2", True),
        ("tail2", "fingers*2", False),
        ("tail1", "multiplier*2", False),
    ],
    "sky130A": [("tail2", "width*3/2", False)],
}


class _Files:
    """What draws the script, and the files that the host's actions wrote
    on each PDK, from the test's arguments."""

    layout: script_layout.ScriptLayout
    actions: dict[str, list[Path]] = {}


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def _made(make: Callable[[], Message]) -> DoubleTailParameters:
    """The parameters that `make`, a size variant's, makes."""
    made = make()
    assert isinstance(made, DoubleTailParameters)
    return made


def cases(pdk: Pdk) -> Iterator[tuple[str, Callable[[], DoubleTailParameters]]]:
    """The cases on `pdk`, by name, each a function that makes its
    parameters: the block's, with the dummy switches and without; its size
    variants, as the golden names them; and the variants check's."""
    p = double_tail_procedural_parameters.parameters(pdk.name)

    def plain() -> DoubleTailParameters:
        cleared = DoubleTailParameters()
        cleared.CopyFrom(p)
        cleared.ClearField("dummy_switches")
        return cleared

    yield "the block's", lambda: p
    yield "without the dummy switches", plain
    for name, make in variants(p, pdk.grid_nm, _SIZE_CHANGES):
        yield name, functools.partial(_made, make)
    for field, change, dummy_switches in CHECKED[pdk.name]:

        def checked(
            field: str = field,
            change: str = change,
            dummy_switches: bool = dummy_switches,
        ) -> DoubleTailParameters:
            varied = DoubleTailParameters()
            varied.CopyFrom(p if dummy_switches else plain())
            CHANGES[change](getattr(varied, field), pdk.grid_nm)
            return varied

        yield f"{field} {change}, checked, dummy switches {dummy_switches}", checked


class _Python:
    """What the Python writes of a case: the rows' declarations, the
    statements, the rows placed and the graph; or why it refuses the
    case."""

    def __init__(self, p: DoubleTailParameters, pdk: Pdk) -> None:
        self.refused: str | None = None
        self.declarations: Declarations | None = None
        self.rows: Rows | None = None
        self.graph: Graph | None = None
        layout = Layout(double_tail(p, pdk), pdk)
        stated = (*parameters_single_cuts(p), *parameters_no_matched_enclosures(p))
        self.statements = [statement_message(s) for s in stated]
        dummy_switches = p.HasField("dummy_switches")
        try:
            # As the layout generator states them, before the layout draws:
            # the matched devices' least enclosures move their contacts.
            layout.state(*stated)
            with captured(stop=False) as made:
                native = place_double_tail(layout, dummy_switches)
            (self.declarations,) = made
            self.rows = Rows.FromString(diagram.rows_of(native))
            self.graph = message_of(routing(layout, native, dummy_switches).graph())
        except LayoutError as error:
            self.refused = str(error)


def _bytes(message: Message) -> bytes:
    return message.SerializeToString(deterministic=True)


def _actions(pdk: str) -> script_layout.Written:
    """What the block's `LedareScriptLayout` action wrote on `pdk`, read."""

    def found(suffix: str) -> bytes:
        (file,) = (f for f in _Files.actions[pdk] if f.name.endswith(suffix))
        return file.read_bytes()

    return script_layout.Written(
        Declarations.FromString(found("_layout_script_declarations.binpb")),
        Statements.FromString(found("_layout_script_rows_statements.binpb")),
        Rows.FromString(found("_layout_script_rows.binpb")),
        Expanded.FromString(found("_layout_script_expanded.binpb")),
    )


class DoubleTailProceduralTest(unittest.TestCase):
    def test_the_script_writes_the_pythons_graph_rows_and_statements(self) -> None:
        counts = {"compared": 0, "refused": 0, "the build's": 0}
        for name in double_tail_procedural_parameters.PROCESSES:
            pdk = pdks.load(name)
            for case, make in cases(pdk):
                with self.subTest(pdk=name, case=case):
                    p = make()
                    python = _Python(p, pdk)
                    if python.refused is not None:
                        # The rows that the Python can't place, or its
                        # construction refuses, the host refuses too.
                        with self.assertRaises(script_layout.ScriptError):
                            _Files.layout.written(p, pdk)
                        counts["refused"] += 1
                        continue
                    written = _Files.layout.written(p, pdk)
                    if case == "the block's":
                        # The build's actions wrote the same.
                        actions = _actions(name)
                        for field in ("declarations", "statements", "rows", "expanded"):
                            self.assertEqual(
                                _bytes(getattr(written, field)),
                                _bytes(getattr(actions, field)),
                                field,
                            )
                        counts["the build's"] += 1
                    declarations = written.declarations
                    graph = written.expanded.graph
                    statements = [
                        *written.statements.statements,
                        *written.expanded.statements,
                    ]
                    assert python.declarations is not None
                    assert python.rows is not None
                    assert python.graph is not None
                    self.assertTrue(graph.nodes and graph.correspondences)
                    self.assertEqual(
                        text_format.MessageToString(graph),
                        text_format.MessageToString(python.graph),
                    )
                    self.assertEqual(
                        graph.SerializeToString(deterministic=True),
                        python.graph.SerializeToString(deterministic=True),
                    )
                    # The rows' declarations but for their sources, the
                    # script's lines and the Python's.
                    script_rows, script_others = normal(
                        declarations,
                        re.compile(r".*double_tail_procedural_layout\.star:\d+(:\d+)?"),
                    )
                    python_rows, python_others = normal(
                        python.declarations, re.compile(r"\w+\.py:\d+")
                    )
                    self.assertEqual(script_others, [])
                    self.assertEqual(python_others, [])
                    self.assertTrue(
                        same(script_rows, python_rows),
                        text_format.MessageToString(script_rows)
                        + "\n"
                        + text_format.MessageToString(python_rows),
                    )
                    self.assertEqual(
                        [text_format.MessageToString(s) for s in statements],
                        [text_format.MessageToString(s) for s in python.statements],
                    )
                    # The rows placed, as the drawing places them again.
                    self.assertEqual(_bytes(written.rows), _bytes(python.rows))
                    counts["compared"] += 1
        # Of 2 * 2 of the block's, 2 * 21 size variants and 5 checked: the
        # size variants' golden draws 22 of its 42 and refuses 20, 8 of them
        # here, the rows' and the construction's refusals, and 12 the
        # lowering's, after the host's run, of rows that place, which are
        # compared here with the others; and the block's on each PDK, the
        # build's.
        self.assertEqual(counts, {"compared": 43, "refused": 8, "the build's": 2})


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--script", required=True)
    parser.add_argument("--descriptors", required=True)
    parser.add_argument("--host", required=True)
    parser.add_argument("--layout-script", action="append", nargs="+", default=[])
    arguments, rest = parser.parse_known_args()
    _Files.actions = {
        pdk: [_runfile(r) for r in rlocations]
        for pdk, *rlocations in arguments.layout_script
    }
    _Files.layout = script_layout.ScriptLayout(
        double_tail,
        diagram.Diagram(
            _runfile(arguments.script),
            _runfile(arguments.descriptors),
            tuple(double_tail_procedural_parameters.PROCESSES),
            _BLOCK,
            script=True,
        ),
        _runfile(arguments.host),
    )
    unittest.main(argv=[sys.argv[0], *rest])
