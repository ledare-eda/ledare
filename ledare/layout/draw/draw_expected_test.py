# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""draw_expected.py, draw_test's recorded expectations of the drawing
program: what a run's words are written as, how a test's runs that differ
from the golden file, or that it lacks, fail it, naming the commands that
rewrite it, and that `--update` writes the golden file only once every test
ran and passed (layout_library.md, "draw_test records each run of the
drawing program that its comparison holds as an expectation in a golden
file, ...")."""

from __future__ import annotations

import argparse
import contextlib
import hashlib
import io
import os
import tempfile
import unittest
from collections.abc import Iterator
from pathlib import Path
from unittest import mock

from ledare.layout import cell_pb2
from ledare.layout.draw import draw_expected, draw_runs, placed_pb2
from ledare.layout.draw.draw_runs import Left, Outcome

_TEST = "__main__.Some.test_a_case"


def _args(update: bool = False, written: str | None = None) -> argparse.Namespace:
    return draw_expected.parser().parse_args(
        [
            "--source=ledare/layout/draw/draw_test_expected.txtpb",
            "--target=//ledare/layout/draw:draw_test",
            *(["--update"] if update else []),
            *([f"--written={written}"] if written else []),
        ]
    )


@contextlib.contextmanager
def _golden(*outcomes: Outcome) -> Iterator[Path]:
    """A golden file of `outcomes`, the runs of `_TEST` in their order, as
    `--update` writes it."""
    recorder = draw_expected.Recorder(_args(), None)
    recorder.begin(_TEST)
    for outcome in outcomes:
        recorder.record(outcome)
    with tempfile.TemporaryDirectory() as directory:
        path = Path(directory, "expected.txtpb")
        path.write_text(recorder.text())
        yield path


def _ran(*outcomes: Outcome, golden: Path | None) -> list[str]:
    """What `end` says of `_TEST`'s runs `outcomes`, held to `golden`."""
    recorder = draw_expected.Recorder(_args(), golden)
    recorder.begin(_TEST)
    for outcome in outcomes:
        recorder.record(outcome)
    return recorder.end(_TEST)


def _library(scope: str = "outer/body", x: int = 0) -> bytes:
    """A cells file of one cell: a shape of `scope`, and X1 placed at `x`."""
    library = cell_pb2.Library(top="top", pdk="sky130A")
    cell = library.cells.add(name="top")
    cell.geometry.shapes.add(layer="m1", net="a", scope=scope)
    cell.geometry.placements.add(name="X1", cell="unit", x=x)
    return library.SerializeToString()


def _wrote(cells: bytes) -> dict[str, Left]:
    """A run written whole that left `cells` (`--cells`) and nothing else."""
    written: dict[str, Left] = dict.fromkeys(draw_runs.WRITTEN)
    written["--cells"] = cells
    return written


def _held(base: bytes, head: bytes) -> list[str]:
    """What `end` says of a run that wrote the cells `head`, held to a golden
    file of one that wrote `base`."""
    run = Outcome(0, b"", b"")
    recorder = draw_expected.Recorder(_args(), None)
    recorder.begin(_TEST)
    recorder.record(run, _wrote(base))
    with tempfile.TemporaryDirectory() as directory:
        golden = Path(directory, "expected.txtpb")
        golden.write_text(recorder.text())
        held = draw_expected.Recorder(_args(), golden)
        held.begin(_TEST)
        held.record(run, _wrote(head))
        return held.end(_TEST)


_COMMANDS = [
    "If the change is intended, update every golden file with",
    "  bazel run //ledare/layout:golden_update",
    "or this one with\n  bazel run //ledare/layout/draw:draw_test -- --update",
]


class ExpectedTest(unittest.TestCase):
    def test_what_differs_from_one_run_to_the_next_is_written_as_a_placeholder(
        self,
    ) -> None:
        with (
            tempfile.TemporaryDirectory() as tmp,
            mock.patch.dict(os.environ, {"TEST_TMPDIR": tmp, "TEST_SRCDIR": "/r/f"}),
        ):
            said = os.fsencode(
                f"{tmp}/tmpab12cd_9/tmpxy34ef_0/x: /r/f/_main/a, top: draw_test.py:1228: y"
            )
            self.assertEqual(
                draw_expected.normalized(said),
                b"<tmp>/tmp*/x: <runfiles>/_main/a, top: draw_test.py:<line>: y",
            )
            # A part of a path that only looks like a temporary directory's,
            # anywhere but right in the test's, is the run's own (Sol's
            # re-check of commit bfb6dec16).
            for words in (b"outer/tmpaaaaaaaa/body", f"{tmp}/w/tmpaaaaaaaa".encode()):
                self.assertNotEqual(
                    draw_expected.normalized(words),
                    draw_expected.normalized(
                        words.replace(b"tmpaaaaaaaa", b"tmpbbbbbbbb")
                    ),
                )

    def test_a_binary_output_is_held_exactly_a_paths_bytes_among_it(self) -> None:
        # Bytes that differ only where a temporary directory's name would
        # stand differ, in a cell's scope and in a request (Sol's review of
        # Commit bfb6dec16): only a run's words are normalized.
        self.assertTrue(
            _held(
                _library("outer/tmpaaaaaaaa/body"), _library("outer/tmpbbbbbbbb/body")
            )
        )
        asked = Outcome(0, b"", b"", requests=(b"x/tmpaaaaaaaa/y",))
        with _golden(asked) as golden:
            lines = _ran(
                Outcome(0, b"", b"", requests=(b"x/tmpbbbbbbbb/y",)), golden=golden
            )
        self.assertTrue(lines)

    def test_a_cell_placed_elsewhere_is_named_with_its_place(self) -> None:
        # X1 moved by 1 nm: the cell's summary names it and its x, not only
        # the file's hash (commit bfb6dec16).
        lines = _held(_library(x=0), _library(x=1))
        self.assertIn("  +      x: 1", lines)
        self.assertIn('      name: "X1"', [line[3:] for line in lines])

    def test_cells_that_dont_decode_keep_their_hash_and_say_why(self) -> None:
        # A truncated cells file: its run recorded, its hash kept and why it
        # doesn't decode, rather than the test failing as it records it.
        recorder = draw_expected.Recorder(_args(), None)
        recorder.begin(_TEST)
        recorder.record(Outcome(0, b"", b""), _wrote(b"\x0a"))
        (run,) = recorder.made[_TEST]
        (cells,) = [w for w in run.written if w.flag == "--cells"]
        self.assertEqual(cells.sha256, hashlib.sha256(b"\x0a").hexdigest())
        self.assertTrue(cells.undecoded.startswith("DecodeError: "), cells.undecoded)
        self.assertFalse(cells.cells)

    def test_the_states_bytes_are_held_as_written_a_field_twice_among_them(
        self,
    ) -> None:
        # The drawing's state hashed as the program wrote it: a `terminal`
        # written twice, the first another value, parses as the same message
        # and is held apart (Sol's re-check of commit bfb6dec16).
        state = placed_pb2.Placed(terminal="refuse")
        emitted = state.SerializeToString()
        twice = placed_pb2.Placed(terminal="crowded").SerializeToString() + emitted
        self.assertEqual(placed_pb2.Placed.FromString(twice), state)

        def run(data: bytes) -> Outcome:
            parsed = placed_pb2.Placed.FromString(data)
            return Outcome(0, b"", b"", placed=parsed, placed_bytes=data)

        with _golden(run(emitted)) as golden:
            self.assertEqual(_ran(run(emitted), golden=golden), [])
            self.assertTrue(_ran(run(twice), golden=golden))

    def test_runs_alike_pass(self) -> None:
        run = Outcome(1, b"", b"draw: refused\n")
        with _golden(run) as golden:
            self.assertEqual(_ran(run, golden=golden), [])

    def test_a_run_that_differs_is_named_with_its_difference_and_the_commands(
        self,
    ) -> None:
        with _golden(Outcome(1, b"", b"draw: refused\n")) as golden:
            lines = _ran(Outcome(1, b"", b"draw: refused again\n"), golden=golden)
        self.assertEqual(
            lines[0],
            f"{_TEST}#0 differs from ledare/layout/draw/draw_test_expected.txtpb:",
        )
        self.assertIn('  -  whole: "draw: refused\\n"', lines)
        self.assertIn('  +  whole: "draw: refused again\\n"', lines)
        self.assertEqual(lines[-3:], _COMMANDS)

    def test_a_run_more_or_fewer_than_the_files_fails(self) -> None:
        run = Outcome(0, b"", b"")
        with _golden(run) as golden:
            self.assertEqual(
                _ran(run, run, golden=golden),
                [
                    f"{_TEST}#1: not in ledare/layout/draw/draw_test_expected.txtpb",
                    *_COMMANDS,
                ],
            )
        with _golden(run, run) as golden:
            self.assertEqual(
                _ran(run, golden=golden),
                [
                    f"{_TEST}#1: in ledare/layout/draw/draw_test_expected.txtpb, but "
                    "the test made no such run",
                    *_COMMANDS,
                ],
            )

    def test_a_golden_file_that_doesnt_parse_fails_every_test(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            golden = Path(directory, "expected.txtpb")
            golden.write_text("cases { <<<<<<< HEAD\n")
            lines = _ran(Outcome(0, b"", b""), golden=golden)
        self.assertTrue(lines[0].startswith("ledare/layout/draw/draw_test_expected"))
        self.assertIn("can't be parsed", lines[0])
        self.assertEqual(lines[1:], _COMMANDS)

    def test_update_writes_only_what_every_test_held_alike(self) -> None:
        recorder = draw_expected.Recorder(_args(update=True), None)
        recorder.begin(_TEST)
        recorder.record(Outcome(0, b"", b""))
        self.assertEqual(recorder.end(_TEST), [])
        with (
            tempfile.TemporaryDirectory() as workspace,
            mock.patch.dict(os.environ, {"BUILD_WORKSPACE_DIRECTORY": workspace}),
            contextlib.redirect_stdout(io.StringIO()) as printed,
        ):
            # A test that failed, or that didn't run, writes nothing.
            self.assertEqual(recorder.finish([_TEST], [_TEST], passed=False), 2)
            self.assertEqual(recorder.finish([], [_TEST], passed=True), 2)
            written = Path(workspace, "ledare/layout/draw/draw_test_expected.txtpb")
            self.assertFalse(written.exists())
            # Every test ran and passed: written into the source tree, and
            # named in `--written`, as every golden test's are.
            written.parent.mkdir(parents=True)
            names = Path(workspace, "written.txt")
            recorder.args = _args(update=True, written=str(names))
            self.assertEqual(recorder.finish([_TEST], [_TEST], passed=True), 0)
            self.assertEqual(written.read_text(), recorder.text())
            self.assertEqual(
                names.read_text(), "ledare/layout/draw/draw_test_expected.txtpb\n"
            )
        self.assertIn(
            "Wrote ledare/layout/draw/draw_test_expected.txtpb: 1 runs",
            printed.getvalue(),
        )
        self.assertTrue(
            recorder.text().startswith(
                "# SPDX-FileCopyrightText: Lumiary AB\n"
                "# SPDX-License-Identifier: GPL-3.0-only\n\n"
                "# proto-file: ledare/layout/draw/expectation.proto\n"
                "# proto-message: ledare.draw.DrawExpectations\n"
            )
        )

    def test_the_test_never_writes_into_the_source_tree(self) -> None:
        # Without `--update`, a difference writes the file that `--update`
        # would write into the test's outputs, and nothing into the tree.
        with _golden(Outcome(1, b"", b"a\n")) as golden:
            recorder = draw_expected.Recorder(_args(), golden)
            recorder.begin(_TEST)
            recorder.record(Outcome(1, b"", b"b\n"))
            self.assertTrue(recorder.end(_TEST))
            with (
                tempfile.TemporaryDirectory() as workspace,
                tempfile.TemporaryDirectory() as outputs,
                mock.patch.dict(
                    os.environ,
                    {
                        "BUILD_WORKSPACE_DIRECTORY": workspace,
                        "TEST_UNDECLARED_OUTPUTS_DIR": outputs,
                    },
                ),
            ):
                self.assertEqual(recorder.finish([_TEST], [_TEST], passed=False), 0)
                self.assertEqual(list(Path(workspace).iterdir()), [])
                self.assertEqual(
                    Path(outputs, "draw_test_expected.txtpb").read_text(),
                    recorder.text(),
                )


if __name__ == "__main__":
    unittest.main()
