"""The rows step (place_rows.rs) against the drawing step's reading of the
same declarations message, `Layout.place_declarations`, through
from_message.py: on an inverter's rows, as Stick's front end writes them,
and on messages of values that the front end never writes, each of a type
that from_message.py refused, or unset, which it gave a default, of a
source given as "", or of fields that the schema doesn't know. Each is
refused in the same words, or placed into the same rows by the same
request, byte for byte."""

from __future__ import annotations

import os
import subprocess
import sys
import tempfile
import unittest
from collections.abc import Callable
from pathlib import Path
from typing import Any
from unittest import mock

from python.runfiles import runfiles

from ledare.circuit import circuit_pb2
from ledare.layout.errors import LayoutError
from ledare.layout.layout import Layout
from ledare.layout.rows import declarations_pb2 as d
from ledare.layout.rows import native, testing
from ledare.layout.statements_pb2 import Statements
from ledare.schematic.schematic import Block

BLOCK = "//ledare/tests/rows:inverter"

# The opening of the rows step's refusal, before its words.
_PLACED = "declares can't be placed:\n"

# A change of a message, whose result is dropped.
Change = Callable[[d.Declarations], object]


def _runfile(variable: str) -> str:
    found = runfiles.Create()
    assert found is not None
    path = found.Rlocation(os.environ[variable])
    assert path is not None
    return path


def _unknown(*messages: Any) -> None:
    """Each of `messages` given a field that its schema doesn't know."""
    for message in messages:
        message.MergeFromString(b"\xf8\x07\x01")


def _transistors(declarations: d.Declarations, k: int = 1) -> d.Transistors:
    return declarations.frames[0].rows[k].transistors


def _taps(declarations: d.Declarations, k: int = 0) -> d.Taps:
    return declarations.frames[0].rows[k].taps


def _framed(declarations: d.Declarations) -> None:
    """The inverter's rows in two frames side by side: f, its tap of vdd
    and MP, and g, MN and its tap of vss."""
    first = declarations.frames[0]
    first.name = "f"
    second = declarations.frames.add(name="g")
    second.rows.extend(first.rows[2:])
    del first.rows[2:]


def _other(repr_: str) -> d.Value:
    return d.Value(other=d.Other(repr=repr_, truthy=True))


def _set(field: str, value: d.Value, *, taps: bool = False) -> Change:
    def change(declarations: d.Declarations) -> None:
        row = _taps(declarations) if taps else _transistors(declarations)
        getattr(row, field).CopyFrom(value)

    return change


def _unset(field: str, *, taps: bool = False) -> Change:
    def change(declarations: d.Declarations) -> None:
        row = _taps(declarations) if taps else _transistors(declarations)
        row.ClearField(field)

    return change


def _all(*changes: Change) -> Change:
    def change(declarations: d.Declarations) -> None:
        for each in changes:
            each(declarations)

    return change


# Each message, by what it holds, of the inverter's changed.
CASES: dict[str, Change] = {
    "the inverter's rows": lambda _: None,
    "an sd of none": _unset("sd"),
    "an sd of another word": _set("sd", d.Value(str="sideways")),
    "an sd of an int": _set("sd", d.Value(int=3)),
    "an sd of no type that a row takes": _set("sd", _other("X")),
    "an sd of a tuple holding one": _set(
        "sd",
        d.Value(
            tuple=d.Values(
                items=[
                    d.Value(int=1),
                    d.Value(list=d.Values(items=[_other("A")])),
                    _other("B"),
                ]
            )
        ),
    ),
    "a rail's width of a str": _set("rail_width", d.Value(str="x"), taps=True),
    "a rail's width and contact rows of strs": _all(
        _set("rail_width", d.Value(str="x"), taps=True),
        _set("contact_rows", d.Value(str="y"), taps=True),
    ),
    "contact rows of a bool": _set("contact_rows", d.Value(bool=True), taps=True),
    "contact rows unset": _unset("contact_rows", taps=True),
    "dummies of a str": _set("dummies", d.Value(str="x")),
    "dummies and butted unset": _all(_unset("dummies"), _unset("butted")),
    "butted of an int": _set("butted", d.Value(int=2)),
    "a gap of no gap": lambda m: m.frames[0].gaps.add(other=d.Value(str="x")),
    "a gap of nothing": lambda m: m.frames[0].gaps.add(),
    "a gap at least below 0": lambda m: m.frames[0].gaps.add(at_least=-1),
    "a stated gap at least below 0": lambda m: m.frames[0].gaps.add(
        at_least=-1, source="inverter.stk:7"
    ),
    "a gap between frames of one frame": lambda m: m.gaps.add(nm=3),
    "an alignment of one frame": lambda m: m.align.CopyFrom(d.Value(str="top")),
    "a row of no declaration": lambda m: m.frames[0].rows.add(other=d.Value(int=1)),
    "a row of nothing": lambda m: m.frames[0].rows.add(),
    "no frames": lambda m: m.ClearField("frames"),
    "a frame that is no frame": lambda m: (
        setattr(m.frames[0], "name", "f"),
        m.frames.add(other=True),
    ),
    "frames of no alignment": _framed,
    "frames of an alignment of an int": lambda m: (
        _framed(m),
        m.align.CopyFrom(d.Value(int=5)),
    ),
    "frames aligned at a list of rows": lambda m: (
        _framed(m),
        m.align.CopyFrom(
            d.Value(list=d.Values(items=[d.Value(str="line2"), d.Value(str="line5")]))
        ),
    ),
    "a frame's gap of nothing": lambda m: (_framed(m), m.frames[0].gaps.add()),
    "a frame's row of a bool's sd": lambda m: (
        _framed(m),
        _transistors(m).sd.CopyFrom(d.Value(bool=True)),
    ),
    "a gap between frames read before a row": lambda m: (
        _framed(m),
        m.gaps.add(),
        _transistors(m).sd.CopyFrom(d.Value(int=3)),
    ),
    "a row that its constructor refuses before one read wrong": lambda m: (
        _taps(m).contact_rows.CopyFrom(d.Value(int=0)),
        _transistors(m).sd.CopyFrom(d.Value(int=3)),
    ),
    "a row of a source given as empty": lambda m: setattr(
        _transistors(m), "source", ""
    ),
    "a row of a source given as empty that its constructor refuses": lambda m: (
        setattr(_taps(m), "source", ""),
        _taps(m).contact_rows.CopyFrom(d.Value(int=0)),
    ),
    "fields of no name at each level": lambda m: (
        _framed(m),
        m.align.CopyFrom(
            d.Value(tuple=d.Values(items=[d.Value(str="line2"), d.Value(str="line5")]))
        ),
        m.frames[0].gaps.add(at_least=0, source="inverter.stk:3"),
        m.gaps.add(at_least=0, source="inverter.stk:4"),
        _unknown(
            m,
            m.frames[0],
            m.frames[1],
            m.frames[0].gaps[0],
            m.gaps[0],
            m.frames[0].rows[1],
            _transistors(m),
            _transistors(m).sd,
            _taps(m),
            m.align,
        ),
    ),
    "a meet and a fill group with fields of no name": lambda m: (
        m.meets.add().a.CopyFrom(d.PinSet(row="line2", net="vdd")),
        m.fill_groups.add(instances=["MP"]),
        _unknown(m.meets[0], m.fill_groups[0]),
    ),
}


# How many of the messages are placed.
PLACED = 6


class _Recorder:
    """The rows' extension that `native` calls, recording each request that
    the placement is sent (`native._placement.place`)."""

    def __init__(self, inner: Any) -> None:
        self._inner = inner
        self.requests: list[bytes] = []

    def place(self, request: bytes) -> bytes:
        self.requests.append(request)
        return self._inner.place(request)

    def __getattr__(self, name: str) -> Any:
        return getattr(self._inner, name)


class FromMessageTest(unittest.TestCase):
    """Each message refused alike, or placed alike."""

    def setUp(self) -> None:
        self.work = Path(tempfile.mkdtemp(dir=os.environ.get("TEST_TMPDIR")))
        self.tech = testing.tech("gf180mcuD")
        devices = testing.inverter(self.tech.pdk)
        module = testing.module(devices, grounds=["vss"])
        module.name = "inverter"
        module.ports.add(name="vdd", role=circuit_pb2.Port.SUPPLY)
        for port in ["a", "y"]:
            module.ports.add(name=port)
        module.netlist.nets.extend(["a", "y", "vdd", "vss"])
        self.package = circuit_pb2.Package(top="inverter", modules=[module])
        self.write("circuit.binpb", self.package.SerializeToString())
        self.write("pdk.binpb", self.tech.pdk.descriptor.SerializeToString())
        self.write("statements.binpb", Statements().SerializeToString())
        self.write("parameters.binpb", b"")
        (self.work / "parameters.txtpb").write_text(
            "# proto-message: ledare.layout_test.Pinned\n"
        )
        self.inverter = native.declarations(testing.rows_of(testing.INVERTER, "up"))

    def write(self, name: str, data: bytes) -> None:
        (self.work / name).write_bytes(data)

    def rows_step(self, declarations: d.Declarations) -> tuple[int, str, bytes, bytes]:
        """The rows step's exit status, its stderr, and the rows and the
        request that it wrote."""
        self.write("declarations.binpb", declarations.SerializeToString())
        output = self.work / "rows.binpb"
        request = self.work / "request.binpb"
        output.unlink(missing_ok=True)
        request.unlink(missing_ok=True)
        ran = subprocess.run(
            [
                _runfile("PLACE_ROWS"),
                f"--block={BLOCK}",
                "--pdk=gf180mcuD",
                "--diagram=inverter.stk",
                f"--descriptors={_runfile('STATED')}",
                f"--parameters-text={self.work / 'parameters.txtpb'}",
                f"--parameters={self.work / 'parameters.binpb'}",
                f"--circuit={self.work / 'circuit.binpb'}",
                f"--pdk-descriptor={self.work / 'pdk.binpb'}",
                f"--declarations={self.work / 'declarations.binpb'}",
                f"--statements={self.work / 'statements.binpb'}",
                f"--output={output}",
                f"--request={request}",
            ],
            capture_output=True,
            text=True,
            check=False,
        )
        rows = output.read_bytes() if output.exists() else b""
        sent = request.read_bytes() if request.exists() else b""
        return ran.returncode, ran.stderr, rows, sent

    def drawing_step(
        self, declarations: d.Declarations
    ) -> tuple[str | bytes, list[bytes]]:
        """The drawing step's rows of `declarations`, placed in a `Layout`
        of the circuit, or its refusal's words; and the requests that it
        sent the placement."""
        layout = Layout(Block.of_package(self.package), self.tech.pdk)
        recorder = _Recorder(native._placement)  # noqa: SLF001
        try:
            with mock.patch.object(native, "_placement", recorder):
                placed = layout.place_declarations(declarations)
        except LayoutError as error:
            return str(error), recorder.requests
        assert placed.placed is not None
        rows = placed.placed.rows.SerializeToString(deterministic=True)
        return rows, recorder.requests

    def test_each_message_is_read_as_the_drawing_step_read_it(self) -> None:
        placed = 0
        for name, change in CASES.items():
            with self.subTest(name):
                declarations = d.Declarations()
                declarations.CopyFrom(self.inverter)
                change(declarations)
                expected, requests = self.drawing_step(declarations)
                status, stderr, rows, request = self.rows_step(declarations)
                if isinstance(expected, bytes):
                    self.assertEqual((status, stderr), (0, ""))
                    self.assertEqual(rows, expected)
                    self.assertEqual([request], requests)
                    placed += 1
                    continue
                self.assertEqual(status, 1, stderr)
                self.assertIn(_PLACED, stderr)
                self.assertEqual(stderr.split(_PLACED, 1)[1], expected.rstrip() + "\n")
        # The inverter, its defaults unset, its frames aligned at a list of
        # their rows' names, a row of a source given as empty, and fields of
        # no name are placed.
        self.assertEqual(placed, PLACED, placed)


if __name__ == "__main__":
    unittest.main(argv=sys.argv[:1])
