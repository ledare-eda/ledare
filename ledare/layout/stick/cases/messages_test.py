"""What every case on Stick hands the lowering goes to its message and back
(fixture_goldens.py's families, on each case's PDKs), as the leg "on every
fixture" of five tests held the pictures' fixtures (stick_blocks.md, 7f):
each case's graph as the drawing step lowers it (routing/graph_messages.py),
its rows as the placement gives them to the lowering and as the lowering's
caller reads them (rows_messages.py), its first request as the drawing
program asks it and the statements that it holds (lowering/messages.py,
statements_messages.py), each stopped where it would solve via
`lower_stand_in`; and what the requests of a few cases drew (`Drawn`),
captured from the drawing program via `lower_stand_in.proxy`.

None of the fixtures draw through Python `Layout`, `case_drawing`, or
`diagram.place`/`draw`.

Usage: messages_test.py --diagram=<rlocation> ... --descriptors=<rlocation>
    --stick-declarations=<rlocation> --stick-expand=<rlocation>
    --stick-check=<rlocation> --pdk-descriptors=<rlocation>
    --draw=<rlocation>
"""

from __future__ import annotations

import dataclasses
import sys
import tempfile
import unittest
from dataclasses import dataclass
from pathlib import Path

from ledare.layout import statements_messages
from ledare.layout.drawers import diagram_drawer
from ledare.layout.errors import ProgramError
from ledare.layout.routing import graph_messages
from ledare.layout.routing.graph import Graph
from ledare.layout.routing.lowered import rows_of
from ledare.layout.routing.lowering import (
    lower_stand_in,
    lowering_pb2,
    messages,
    rows_messages,
)
from ledare.layout.routing.lowering.request import Request
from ledare.layout.rows import from_message, placed_pb2
from ledare.layout.rows import inputs as rows_inputs
from ledare.layout.rows.declarations_pb2 import Declarations
from ledare.layout.rows.native import NativeRows
from ledare.layout.statements_pb2 import Statements
from ledare.layout.stick import diagram
from ledare.layout.stick.cases import fixture_goldens
from ledare.layout.stick.expansion import expansion_pb2
from ledare.layout.tech import Tech
from tools.python import sharded_unittest

# A few cases whose drawings, every request's, go both ways: two of the
# widths', whose wires and pads are of many widths, the landings' track,
# and the frames' top, three frames side by side.
_DRAWN = (
    ("widths", "stacked_pads"),
    ("widths", "square"),
    ("landings", "track"),
    ("frames", "top gaps=auto"),
)

# Stand-in script for `lower` that records the first `LoweringRequest` written
# to stdin into `<record_dir>/<n>.request.binpb` and stops with exit 3 before
# solving (`draw` translates exit 3 to `ProgramError` without sending another
# request).
_STOP_AT_FIRST_SCRIPT = """import pathlib, sys
record_dir = pathlib.Path(sys.argv[1])
record_dir.mkdir(parents=True, exist_ok=True)
n = len(list(record_dir.glob("*.request.binpb")))
(record_dir / f"{n}.request.binpb").write_bytes(sys.stdin.buffer.read())
sys.stderr.write("stopped before solve\\n")
sys.exit(3)
"""


@dataclass(frozen=True)
class Asked:
    """What a case hands the lowering: the graph, the rows as placed, and
    the first request built by the drawing program, not solved."""

    graph: Graph
    native: NativeRows
    placed_rows: placed_pb2.Rows
    raw_request: lowering_pb2.Request
    request: Request


def _asked(family: str, name: str, pdk_name: str) -> Asked:
    """The case ``name`` of ``family`` on ``pdk_name`` through the build's
    steps (`stick_declarations`, `diagram_drawer.placed_rows`, `stick_expand`, and
    `draw`), stopped at its first lowering request via `lower_stand_in`."""
    fixture = fixture_goldens.case(family, name)
    pdk = fixture.pdk(pdk_name)
    parameters = fixture.on(pdk_name)
    block = fixture.block(pdk_name)
    programs = fixture_goldens.programs()
    assert programs.draw is not None
    stick = fixture.stick()
    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        variant = diagram.variant_files(
            block, pdk, parameters, work, fixture.schematic.name
        )
        declared_path = work / "declarations.binpb"
        statements_path = work / "statements.binpb"
        diagram.declarations(programs, stick, variant, declared_path, statements_path)
        rows_path = work / "rows.binpb"
        placed = diagram_drawer.placed_rows(
            stick, variant, declared_path, statements_path, rows_path, None
        )
        declared = from_message.declared(
            Declarations.FromString(declared_path.read_bytes())
        )
        statements = Statements.FromString(statements_path.read_bytes())
        stated = [
            statements_messages.statement_of_message(m) for m in statements.statements
        ]
        tech = rows_inputs.with_least_rows(Tech(pdk), stated)
        native = rows_inputs.place(
            tech,
            block.module,
            stated,
            rows=declared.rows,
            frames=declared.frames,
            gaps=declared.gaps,
            align=declared.align,
            meets=declared.meets,
            fill_groups=declared.fill_groups,
        )
        expanded_path = work / "expanded.binpb"
        diagram.expand(programs, stick, variant, rows_path, expanded_path)
        expanded = expansion_pb2.Expanded.FromString(expanded_path.read_bytes())
        graph = graph_messages.graph_of_message(expanded.graph)

        record_dir = work / "recorded"
        script = work / "stop_first.py"
        script.write_text(_STOP_AT_FIRST_SCRIPT)
        files = work / "runfiles"
        lower_stand_in.write_launcher(files, [sys.executable, script, record_dir])
        wrapped = lower_stand_in.wrap_draw(
            work / "draw.sh", draw_bin=programs.draw, files=files
        )
        drawn_dir = work / "drawn"
        drawn_dir.mkdir()
        variant_words = diagram_drawer.drawing_variant(
            stick,
            variant,
            diagram_drawer.parameters_text(
                variant, parameters, work / "parameters.txtpb"
            ),
            programs,
        )
        try:
            diagram_drawer.run_drawing(
                wrapped,
                [
                    "draw",
                    *variant_words,
                    f"--diagram={stick.path}",
                    f"--declarations={declared_path}",
                    f"--statements={statements_path}",
                    f"--rows={rows_path}",
                    f"--expanded={expanded_path}",
                    *diagram_drawer.block_outputs(drawn_dir),
                ],
            )
        except ProgramError as error:
            if "stopped before solve" not in str(error):
                raise
        else:
            raise AssertionError(f"{family}/{name} ({pdk_name}) did not call lower")
        (recorded,) = lower_stand_in.recorded_requests(record_dir)
        assert recorded.WhichOneof("request") == "first", recorded.WhichOneof("request")
        raw_request = lowering_pb2.Request()
        raw_request.CopyFrom(recorded.first)
    return Asked(
        graph,
        native,
        placed.rows,
        raw_request,
        messages.request_of_message(raw_request),
    )


def _drawings(family: str, name: str, pdk_name: str) -> list[lowering_pb2.Drawn]:
    """What each request of the case's lowering drew, captured from the
    drawing program through `lower_stand_in.proxy`."""
    fixture = fixture_goldens.case(family, name)
    programs = fixture_goldens.programs()
    assert programs.draw is not None
    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        files = work / "runfiles"
        record_dir = work / "recorded"
        lower_stand_in.proxy(files, record_dir)
        wrapped = lower_stand_in.wrap_draw(
            work / "draw.sh", draw_bin=programs.draw, files=files
        )
        drawer = dataclasses.replace(
            fixture.layout(), programs=dataclasses.replace(programs, draw=wrapped)
        )
        drawer.drawn(fixture.on(pdk_name), fixture.pdk(pdk_name))
        return [result.drawn for _, result in lower_stand_in.recorded_drawn(record_dir)]


class MessagesTest(unittest.TestCase):
    """A family's cases, each lowered and stopped where it would solve."""

    family: str
    asked: dict[tuple[str, str], Asked]

    @classmethod
    def setUpClass(cls) -> None:
        cls.asked = {
            (f.name, pdk): _asked(cls.family, f.name, pdk)
            for f in fixture_goldens.fixtures(cls.family)
            for pdk in f.pdks
        }

    def test_every_cases_graph_goes_both_ways(self) -> None:
        # Each case's graph as the drawing step hands it to the lowering
        # goes to its message and back to an equal graph, its labels too,
        # which no equality reads, and back to the same message.
        self.assertTrue(self.asked)
        for (name, pdk), asked in self.asked.items():
            with self.subTest(case=name, pdk=pdk):
                message = graph_messages.message_of(asked.graph)
                back = graph_messages.graph_of_message(message)
                self.assertEqual(back, asked.graph)
                self.assertEqual(repr(back), repr(asked.graph))
                self.assertEqual(graph_messages.message_of(back), message)

    def test_every_cases_rows(self) -> None:
        # The rows that the placement gives the lowering (its result's
        # `ledare.rows.Rows`) are the lowering's rows of its placement as
        # the caller reads them (`lowered.rows_of`), match the build's rows
        # step (`diagram_drawer.placed_rows`), and come back from their message as
        # they were, every mapping in its order.
        for (name, pdk), asked in self.asked.items():
            with self.subTest(case=name, pdk=pdk):
                rows = rows_of(asked.native)
                assert asked.native.placed is not None
                message = rows_messages.message_of(rows)
                self.assertEqual(
                    asked.native.placed.rows.SerializeToString(deterministic=True),
                    asked.placed_rows.SerializeToString(deterministic=True),
                )
                self.assertEqual(
                    asked.native.placed.rows.SerializeToString(),
                    message.SerializeToString(),
                )
                back = rows_messages.rows_of_message(
                    placed_pb2.Rows.FromString(message.SerializeToString())
                )
                self.assertEqual(back, rows)
                for field in ("pins", "objects", "anchors", "owners", "edges"):
                    ours, theirs = getattr(back, field), getattr(rows, field)
                    self.assertEqual(list(ours.items()), list(theirs.items()), field)

    def test_every_cases_first_request_goes_both_ways(self) -> None:
        # Each case's first request as the drawing program asks it goes from
        # its message to a Request and back to the same message and an equal
        # Request, holding each shape's source; some of them hold rows and
        # objects.
        rows = objects = False
        for (name, pdk), asked in self.asked.items():
            with self.subTest(case=name, pdk=pdk):
                message = messages.message_of(asked.request)
                self.assertEqual(message, asked.raw_request)
                back = messages.request_of_message(message)
                self.assertEqual(back, asked.request)
                self.assertEqual(messages.message_of(back), message)
            rows |= asked.request.placed.native_rows is not None
            objects |= bool(asked.request.objects)
        self.assertTrue(rows)
        self.assertTrue(objects)

    def test_every_cases_statements_go_both_ways(self) -> None:
        # Each case's statements as its lowering's request holds them go to
        # their messages and back to equal statements of their classes.
        for (name, pdk), asked in self.asked.items():
            for statement in asked.request.stated:
                with self.subTest(case=name, pdk=pdk, statement=str(statement)):
                    message = statements_messages.message_of(statement)
                    back = statements_messages.statement_of_message(message)
                    self.assertEqual(back, statement)
                    self.assertIs(type(back), type(statement))
                    self.assertEqual(statements_messages.message_of(back), message)


class DrawnTest(unittest.TestCase):
    def test_a_few_cases_drawings_go_both_ways(self) -> None:
        # What each request of each case's lowering drew goes from its
        # message to a Drawn record and back to the same message and an equal
        # record.
        for family, name in _DRAWN:
            for pdk in fixture_goldens.case(family, name).pdks:
                found = _drawings(family, name, pdk)
                self.assertEqual(len(found), 1, (family, name, pdk))
                (raw,) = found
                with self.subTest(case=name, pdk=pdk):
                    d = messages.drawn_of_message(raw)
                    message = messages.message_of(d)
                    self.assertEqual(message, raw)
                    again = messages.drawn_of_message(message)
                    self.assertEqual(again, d)
                    self.assertEqual(messages.message_of(again), message)


for _family in fixture_goldens.FAMILIES:
    _name = "Messages_" + _family
    globals()[_name] = type(_name, (MessagesTest,), {"family": _family})
del MessagesTest

if __name__ == "__main__":
    rest = fixture_goldens.configured(sys.argv[1:])
    sharded_unittest.main(argv=[sys.argv[0], *rest])
