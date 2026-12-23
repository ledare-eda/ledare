# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The rows step (place_rows.rs) and the Python decoder (`from_message.declared`,
which `stick/cases/messages_test.py` still calls) on declarations messages.

`FromMessageTest` runs `place_rows.rs` on an inverter's rows, as Stick's front
end writes them, and on messages of values that the front end never writes, each
of a type that the message reader refuses, or unset, which takes a default, of a
source given as "", or of fields that the schema doesn't know: each refusal is
held to the exact wording captured from `Layout.place_declarations` at commit
ac2eeca8e3108627325f2beb7ed7a72685483421, and each placed message is held byte
for byte to the `PlaceRequest` and `Rows` of native placement (`native.request`
and `native.placed`). `PythonDecoderTest` holds `from_message.declared` directly
on `capacitor_units`, `diodes`, `instances`, `meets`, `fill_groups`, and the
frames' row images, which `native.declared` writes back."""

from __future__ import annotations

import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.circuit import circuit_pb2
from ledare.layout.rows import declarations_pb2 as d
from ledare.layout.rows import declared_messages, from_message, native, testing
from ledare.layout.rows.declarations import RowsError
from ledare.layout.statements_pb2 import Statements

BLOCK = "//ledare/tests/rows:inverter"

# The opening of the rows step's refusal, before its words.
_PLACED = "declares can't be placed:\n"

# Exact refusal wording for each rejected case in `declared_messages.MESSAGES`,
# captured from `Layout.place_declarations` at ac2eeca8e3108627325f2beb7ed7a72685483421.
_REFUSED: dict[str, str] = {
    "an sd of none": "inverter: rows[1]'s sd is None, not 'up' or 'down'",
    "an sd of another word": "inverter: rows[1]'s sd is 'sideways', not 'up' or 'down'",
    "an sd of an int": "inverter: rows[1]'s sd is 3, not 'up' or 'down'",
    "an sd of no type that a row takes": "inverter: X: a value of no type that a row takes",
    "an sd of a tuple holding one": "inverter: A: a value of no type that a row takes",
    "a rail's width of a str": "inverter: rows[0]'s rail_width is 'x', not an int",
    "a rail's width and contact rows of strs": "inverter: rows[0]'s rail_width is 'x', not an int",
    "contact rows of a bool": "inverter: rows[0]'s contact_rows is True, not an int",
    "dummies of a str": "inverter: rows[1]'s dummies is 'x', not an int",
    "butted of an int": "inverter: rows[1]'s butted is 2, not a bool",
    "a gap of no gap": "inverter: the rows' gaps: 'x' is no gap",
    "a gap of nothing": "inverter: the rows' gaps: None is no gap",
    "a gap at least below 0": "inverter: at_least(-1): a gap is nonnegative integer nanometres",
    "a stated gap at least below 0": (
        "inverter: inverter.stk:7: at_least(-1): a gap is nonnegative integer nanometres"
    ),
    "a gap between frames of one frame": (
        "inverter: the rows of one frame of no name, place_rows's, "
        "have no gaps between frames and no alignment"
    ),
    "an alignment of one frame": (
        "inverter: the rows of one frame of no name, place_rows's, "
        "have no gaps between frames and no alignment"
    ),
    "a row of no declaration": "inverter: rows[4] is no row's declaration",
    "a row of nothing": "inverter: rows[4] is no row's declaration",
    "no frames": "inverter: the frames' align is None: 'top', 'bottom' or rows' names",
    "a frame that is no frame": "inverter: frames[1] is no frame",
    "frames of no alignment": (
        "inverter: the frames' align is None: 'top', 'bottom' or rows' names"
    ),
    "frames of an alignment of an int": (
        "inverter: the frames' align is 5: 'top', 'bottom' or rows' names"
    ),
    "a frame's gap of nothing": "inverter: frame 'f''s gaps: None is no gap",
    "a frame's row of a bool's sd": (
        "inverter: frame 'f''s rows[1]'s sd is True, not 'up' or 'down'"
    ),
    "a gap between frames read before a row": "inverter: the frames' gaps: None is no gap",
    "a row that its constructor refuses before one read wrong": (
        'inverter: line 2: tap("vdd", name="line2", contact_rows=0): '
        "contact_rows is 0; a tap's contact rows are a whole number from 1"
    ),
    "a row of a source given as empty that its constructor refuses": (
        'inverter: tap("vdd", name="line2", contact_rows=0): '
        "contact_rows is 0; a tap's contact rows are a whole number from 1"
    ),
    "a meet and a fill group with fields of no name": (
        'inverter: meet(contact_set(line2, net("vdd")), contact_set(, net(""))): '
        "'line2' is no row of cells of the frame: a meet joins cells' pins"
    ),
}


def _runfile(variable: str) -> str:
    found = runfiles.Create()
    assert found is not None
    path = found.Rlocation(os.environ[variable])
    assert path is not None
    return path


class FromMessageTest(unittest.TestCase):
    """Each message refused in the exact words, or placed into the exact rows."""

    def setUp(self) -> None:
        self.work = Path(tempfile.mkdtemp(dir=os.environ.get("TEST_TMPDIR")))
        self.tech = testing.tech("gf180mcuD")
        self.devices = testing.inverter(self.tech.pdk)
        module = testing.module(self.devices, grounds=["vss"])
        module.name = "inverter"
        module.ports.add(name="vdd", role=circuit_pb2.Port.SUPPLY)
        for port in ["a", "y"]:
            module.ports.add(name=port)
        module.netlist.nets.extend(["a", "y", "vdd", "vss"])
        self.module = module
        self.package = circuit_pb2.Package(top="inverter", modules=[module])
        self.write("circuit.binpb", self.package.SerializeToString())
        self.write("pdk.binpb", self.tech.pdk.descriptor.SerializeToString())
        self.write("statements.binpb", Statements().SerializeToString())
        self.write("parameters.binpb", b"")
        (self.work / "parameters.txtpb").write_text(
            "# proto-message: ledare.layout_test.Stated\n"
        )
        self.rows = testing.rows_of(testing.INVERTER, "up")
        self.inverter = native.declarations(self.rows)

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

    def _expected_placed(self) -> dict[str, tuple[bytes, bytes]]:
        """Expected `(rows_bytes, request_bytes)` for each of the 6 placed
        messages, built directly through `native.request` and `native.placed`."""
        base_req = native.request(self.tech, self.module, rows=self.rows)
        base_placed = native.placed(base_req, rows=self.rows, mosfets=self.devices)
        assert base_placed.placed is not None
        base_rows = base_placed.placed.rows.SerializeToString(deterministic=True)
        base_req_bytes = base_req.SerializeToString()

        no_source_req = native.request(self.tech, self.module, rows=self.rows)
        no_source_req.declarations.frames[0].rows[1].transistors.ClearField("source")

        frames = (
            native.Frame("f", self.rows[:2]),
            native.Frame("g", self.rows[2:]),
        )
        framed_req = native.request(
            self.tech, self.module, frames=frames, align=("line2", "line5")
        )
        framed_placed = native.placed(framed_req, frames=frames, mosfets=self.devices)
        assert framed_placed.placed is not None
        framed_rows = framed_placed.placed.rows.SerializeToString(deterministic=True)
        framed_req_bytes = framed_req.SerializeToString()

        unknown_frames = (
            native.Frame("f", self.rows[:2], (native.AtLeast(0),)),
            native.Frame("g", self.rows[2:]),
        )
        unknown_req = native.request(
            self.tech,
            self.module,
            frames=unknown_frames,
            gaps=(native.AtLeast(0),),
            align=("line2", "line5"),
        )
        unknown_req.declarations.frames[0].gaps[0].source = "inverter.stk:3"
        unknown_req.declarations.gaps[0].source = "inverter.stk:4"

        return {
            "the inverter's rows": (base_rows, base_req_bytes),
            "contact rows unset": (base_rows, base_req_bytes),
            "dummies and butted unset": (base_rows, base_req_bytes),
            "a row of a source given as empty": (
                base_rows,
                no_source_req.SerializeToString(),
            ),
            "frames aligned at a list of rows": (framed_rows, framed_req_bytes),
            "fields of no name at each level": (
                framed_rows,
                unknown_req.SerializeToString(),
            ),
        }

    def test_each_message_is_read_as_the_drawing_step_read_it(self) -> None:
        expected_placed = self._expected_placed()
        self.assertEqual(
            set(_REFUSED) | set(expected_placed),
            set(declared_messages.MESSAGES),
        )
        self.assertFalse(set(_REFUSED) & set(expected_placed))
        placed = 0
        for name, change in declared_messages.MESSAGES.items():
            with self.subTest(name):
                declarations = d.Declarations()
                declarations.CopyFrom(self.inverter)
                change(declarations)
                status, stderr, rows, request = self.rows_step(declarations)
                if name in expected_placed:
                    expected_rows, expected_request = expected_placed[name]
                    self.assertEqual((status, stderr), (0, ""))
                    self.assertEqual(rows, expected_rows)
                    self.assertEqual(request, expected_request)
                    placed += 1
                    continue
                self.assertEqual(status, 1, stderr)
                self.assertIn(_PLACED, stderr)
                self.assertEqual(
                    stderr.split(_PLACED, 1)[1], _REFUSED[name].rstrip() + "\n"
                )
        self.assertEqual(placed, declared_messages.PLACED, placed)


class PythonDecoderTest(unittest.TestCase):
    """Direct coverage of `from_message.declared` on row kinds and top-level
    fields while `from_message.py` remains live test-support."""

    def test_capacitor_units_row_is_read_from_its_message(self) -> None:
        message = d.Declarations()
        frame = message.frames.add()
        row = frame.rows.add().capacitor_units
        row.places.extend(["C1", "-", "C1"])
        row.name.str = "units"
        row.legs.str = "up"
        row.turned.add(instance="C1", degrees=180)
        row.source = "units.stk.star:4"
        found = from_message.declared(message)
        assert found.rows is not None
        (units_row,) = found.rows
        self.assertEqual(
            units_row,
            native.CapacitorUnits(
                ("C1", "-", "C1"),
                "units",
                "up",
                (("C1", 180),),
                source="units.stk.star:4",
            ),
        )
        assert isinstance(units_row, native.CapacitorUnits)
        self.assertEqual(units_row.images(), {})
        # Mirrored row of units round-trips with `right`.
        row.ClearField("places")
        row.places.extend(["C1", "-"])
        row.right.names.extend(["-", "C2"])
        row.ClearField("turned")
        found = from_message.declared(message)
        assert found.rows is not None
        (mirrored_row,) = found.rows
        self.assertEqual(
            mirrored_row,
            native.CapacitorUnits(
                ("C1", "-"),
                "units",
                "up",
                (),
                ("-", "C2"),
                source="units.stk.star:4",
            ),
        )
        assert isinstance(mirrored_row, native.CapacitorUnits)
        self.assertEqual(mirrored_row.images(), {"C1": "C2", "C2": "C1"})
        self.assertEqual(
            repr(mirrored_row),
            "capacitor_units('C1 - | - C2', name='units', legs='up')",
        )
        row.ClearField("right")
        row.places.append("C1")
        row.legs.str = "left"
        with self.assertRaisesRegex(RowsError, "legs is 'left', not 'down' or 'up'"):
            from_message.declared(message)

    def test_diodes_row_is_read_from_its_message(self) -> None:
        message = d.Declarations()
        frame = message.frames.add()
        row = frame.rows.add().diodes
        row.names.append("D1")
        row.name.str = "guard"
        row.source = "diodes.stk:4"
        found = from_message.declared(message)
        assert found.rows is not None
        (diodes_row,) = found.rows
        self.assertEqual(
            diodes_row, native.Diodes(("D1",), "guard", source="diodes.stk:4")
        )
        self.assertEqual(repr(diodes_row), "diodes('D1', name='guard')")
        assert isinstance(diodes_row, native.Diodes)
        self.assertEqual(diodes_row.images(), {})
        row.names.append("D2")
        with self.assertRaisesRegex(
            RowsError,
            r"^diodes\.stk:4: diodes\('D1 D2', name='guard'\): it names 2 diodes",
        ):
            from_message.declared(message)
        row.ClearField("names")
        row.names.append("D1")
        row.name.int = 3
        with self.assertRaisesRegex(RowsError, "name is 3, not a str"):
            from_message.declared(message)

    def test_instances_row_is_read_from_its_message(self) -> None:
        message = d.Declarations()
        frame = message.frames.add()
        cells = frame.rows.add().instances
        cells.left.extend(["X1", "X2"])
        cells.name.str = "stages"
        cells.mirrored.append("X2")
        cells.turned.add(instance="X2", degrees=180)
        cells.source = "buffer.stk:5"
        found = from_message.declared(message)
        assert found.rows is not None
        (stages,) = found.rows
        self.assertEqual(
            stages,
            testing.instances(
                "X1 X2", name="stages", mirrored=("X2",), turned={"X2": 180}
            ),
        )
        assert isinstance(stages, native.Instances)
        self.assertEqual(stages.source, "buffer.stk:5")

    def test_meets_and_fill_groups_are_copied_from_their_message(self) -> None:
        message = d.Declarations()
        comparator = message.frames.add().rows.add().instances
        comparator.left.append("XC")
        comparator.name.str = "comparator"
        meets = (
            d.Meet(
                a=d.PinSet(row="comparator", net="topp"),
                b=d.PinSet(row="arrays", half=d.PinSet.LEFT, net="topp"),
                source="dac.stk:9",
            ),
            d.Meet(
                a=d.PinSet(row="comparator", net="topn"),
                b=d.PinSet(row="arrays", half=d.PinSet.RIGHT, net="topn"),
                source="dac.stk:9",
            ),
        )
        message.meets.extend(meets)
        group = d.FillGroup(instances=["XP", "XN"], rows=["upper"])
        message.fill_groups.append(group)
        found = from_message.declared(message)
        self.assertEqual(found.meets, meets)
        self.assertEqual(found.fill_groups, (group,))
        # Copies: what changes the message after changes neither.
        message.meets[0].a.net = "other"
        message.fill_groups[0].instances.append("XC")
        message.fill_groups[0].rows.append("lower")
        self.assertEqual(found.meets, meets)
        self.assertEqual(found.fill_groups, (group,))

    def test_row_images_are_copied_from_their_frames_and_written_back(self) -> None:
        def capacitors(frame: d.DeclaredFrame, name: str) -> None:
            row = frame.rows.add().capacitors
            row.names.append(name)
            row.name.str = name.lower()
            row.contacts.str = "right"

        image = d.RowImage(a=0, b=1)
        across = d.RowImage(a=0, b=1, across=True)
        # One frame of no name, place_rows's: its images are the rows'.
        message = d.Declarations()
        frame = message.frames.add()
        capacitors(frame, "C1")
        capacitors(frame, "C2")
        frame.images.append(image)
        found = from_message.declared(message)
        self.assertEqual(found.images, (image,))
        assert found.rows is not None
        written = native.declared(rows=found.rows, images=found.images)
        self.assertEqual(written.declarations.frames[0].images, [image])
        # Frames side by side: each frame's are its own.
        message = d.Declarations()
        message.align.str = "top"
        for name, images in (("caps", (across,)), ("other", ())):
            frame = message.frames.add(name=name)
            capacitors(frame, f"C{name}")
            capacitors(frame, f"D{name}")
            frame.images.extend(images)
        found = from_message.declared(message)
        assert found.frames is not None
        self.assertEqual([f.images for f in found.frames], [(across,), ()])
        written = native.declared(frames=found.frames, align="top")
        self.assertEqual(
            [list(f.images) for f in written.declarations.frames], [[across], []]
        )
        # Copies: what changes the message after changes none.
        message.frames[0].images[0].b = 0
        self.assertEqual(found.frames[0].images, (across,))


if __name__ == "__main__":
    unittest.main(argv=sys.argv[:1])
