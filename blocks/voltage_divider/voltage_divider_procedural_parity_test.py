"""The divider's procedural layout (voltage_divider_procedural_layout.star)
held to the authored construction's Python that it replaced
(voltage_divider_authored_layout.py, test code since), at the block's two
declared targets on each PDK: the host's outputs as the block's own
actions wrote them (`LedareScriptLayout`) against what the Python gives
at the same parameters, drawn as its layout action drew it, its lowering's
inputs taken where it hands them over.

- The graph, `Expanded.graph`, is the Python's
  (`graph_messages.message_of(routing.graph())`), byte for byte, the pins'
  sources among it, the rows' names of the row of resistors' terminals.
- The rows' declarations are the Python's, but for their sources: the
  script's are its lines, the Python's its file's.
- The statements, the rows' that the host states before the script runs
  and the script's own, are those that the Python's layout had stated when
  it lowered, in their order.
- The rows placed are the Python's, byte for byte.

The test goes with the Python at step 8 of proposals/procedural_layouts.md,
when `Design` is deleted.
"""

from __future__ import annotations

import unittest
from collections.abc import Callable, Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import Any
from unittest import mock

from google.protobuf import text_format
from google.protobuf.message import Message
from python.runfiles import runfiles

from blocks.voltage_divider import (
    voltage_divider_authored_layout as authored,
)
from blocks.voltage_divider import (
    voltage_divider_procedural_parameters,
    voltage_divider_units2_2_procedural_parameters,
)
from blocks.voltage_divider.voltage_divider_pb2 import VoltageDividerParameters
from ledare.layout.layout import Layout, NativeRows, Snapshot
from ledare.layout.routing.graph import Graph
from ledare.layout.routing.graph_messages import message_of
from ledare.layout.rows.declarations_pb2 import Declarations
from ledare.layout.rows.native import declarations
from ledare.layout.statements_messages import message_of as statement_message
from ledare.layout.statements_pb2 import Statements
from ledare.layout.stick import diagram
from ledare.layout.stick.expansion.expansion_pb2 import Expanded
from ledare.pdk import pdk as pdk_lib

_PARAMETERS: dict[str, Callable[[str], VoltageDividerParameters]] = {
    "voltage_divider_procedural": voltage_divider_procedural_parameters.parameters,
    "voltage_divider_units2_2_procedural": (
        voltage_divider_units2_2_procedural_parameters.parameters
    ),
}

# The script's file, as its rows' sources name it, "<file>:<line>".
_SCRIPT = "voltage_divider_procedural_layout.star"

_PDKS = ("gf180mcuD", "sky130A")


def _output(target: str, pdk: str, output: str) -> bytes:
    """The host's `output` of the script at `target` on `pdk`, as the
    block's action wrote it (`:<target>_<pdk>_layout_script`)."""
    return _runfile(
        f"_main/blocks/voltage_divider/{target}_{pdk}_layout_script_{output}.binpb"
    ).read_bytes()


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


@dataclass
class _Python:
    """What the Python's layout handed the rows' placement and the
    lowering: the rows that it declared, the rows placed, and the layout's
    snapshot and graph that it lowered."""

    rows: Sequence[object] = ()
    native: NativeRows | None = None
    snapshot: Snapshot | None = None
    graph: Graph | None = None


def _python(p: VoltageDividerParameters, pdk: str) -> _Python:
    """The Python's layout drawn at `p` on `pdk`, as its layout action drew
    it, with what it gave the placement and the lowering kept."""
    kept = _Python()
    place_rows = Layout.place_rows
    lower = authored.lower

    def placing(layout: Layout, *rows: Any, **options: Any) -> NativeRows:
        kept.rows = rows
        kept.native = place_rows(layout, *rows, **options)
        return kept.native

    def lowering(snapshot: Snapshot, graph: Graph, *rest: Any) -> Any:
        kept.snapshot, kept.graph = snapshot, graph
        return lower(snapshot, graph, *rest)

    with (
        mock.patch.object(Layout, "place_rows", placing),
        mock.patch.object(authored, "lower", lowering),
    ):
        authored.voltage_divider_authored_layout.draw(p, pdk_lib.load(pdk))
    return kept


def _sourceless(message: Declarations) -> tuple[Declarations, list[str]]:
    """`message` without its rows' sources, and the sources, in order."""
    bare = Declarations()
    bare.CopyFrom(message)
    sources = []
    for frame in bare.frames:
        for row in frame.rows:
            kind = row.WhichOneof("row")
            if kind is None or kind == "other":
                continue
            declared: Message = getattr(row, kind)
            sources.append(getattr(declared, "source"))
            declared.ClearField("source")
    return bare, sources


def _text(message: Message) -> str:
    return text_format.MessageToString(message)


class VoltageDividerProceduralParityTest(unittest.TestCase):
    def test_the_script_gives_the_pythons_layout(self) -> None:
        for target in _PARAMETERS:
            for pdk in _PDKS:
                with self.subTest(target=target, pdk=pdk):
                    self._compare(target, pdk)

    def _compare(self, target: str, pdk: str) -> None:
        declared, expanded, rows, rows_statements = (
            _output(target, pdk, output)
            for output in ("declarations", "expanded", "rows", "rows_statements")
        )
        python = _python(_PARAMETERS[target](pdk), pdk)
        assert python.graph is not None and python.snapshot is not None
        assert python.native is not None
        script = Expanded.FromString(expanded)

        graph = message_of(python.graph)
        self.assertTrue(graph.nodes and graph.segments and graph.exports)
        self.assertEqual(_text(script.graph), _text(graph))
        self.assertEqual(
            script.graph.SerializeToString(deterministic=True),
            graph.SerializeToString(deterministic=True),
        )

        ours, sources = _sourceless(Declarations.FromString(declared))
        theirs, _ = _sourceless(declarations(python.rows))
        self.assertEqual(_text(ours), _text(theirs))
        self.assertTrue(sources)
        for source in sources:
            self.assertRegex(source, rf"(^|/){_SCRIPT}:\d+$")

        stated = Statements()
        stated.statements.extend(Statements.FromString(rows_statements).statements)
        stated.statements.extend(script.statements)
        pythons = Statements()
        pythons.statements.extend(statement_message(s) for s in python.snapshot.stated)
        self.assertEqual(_text(stated), _text(pythons))

        self.assertEqual(rows, diagram.rows_of(python.native))


if __name__ == "__main__":
    unittest.main()
