# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The main of a block's `<block>_stick_pin` (ledare/layout/stick/pin/
pin.py), as `drawn_stick_pin` runs it, with the arguments that
`ledare_block` gives it, on a copy of the block's diagram where a
workspace would hold it: it pins the rooms of vias' cuts and the gap that
the free lowering chose, under `pinned`, which it binds, draws the same
cell with them, and a run again writes the same text; a switch that is
false in the variant drawn is refused, and leaves the file as it was; a
save meanwhile, even of line ends alone, or the file's deletion, keeps the
run from writing; a drawing past its deadline is stopped, and so is a
step on the text, which is given the run's deadline; a source that isn't the
workspace's, and a run outside `bazel run`, which has no workspace, exit
2. The pins' stripping and writing are //ledare/layout/stick/pin:pin_test's."""

from __future__ import annotations

import contextlib
import io
import os
import subprocess
import sys
import tempfile
import types
import unittest
from collections.abc import Iterator, Sequence
from pathlib import Path
from typing import Any, cast
from unittest import mock

from python.runfiles import runfiles

from ledare.layout import child_cells
from ledare.layout.drawers import diagram_drawer
from ledare.layout.stick.pin import pin

_SOURCE = "ledare/tests/stick_block_test/drawn.stk"

ARGUMENTS: list[str] = []
DIAGRAM = ""


def _diagram() -> str:
    files = runfiles.Create()
    located = files.Rlocation(DIAGRAM) if files is not None else None
    assert located is not None
    return Path(located).read_text()


def _pinned(
    text: str,
    *words: str,
    saved: str | None = None,
    moved: bool = False,
    deleted: bool = False,
    bounded: bool = True,
) -> tuple[int, str, str]:
    """The exit status, the run's output, and the diagram's copy's text
    after a run on `text` with the user's `words`. Where `saved` is given,
    the copy is saved as it while the run draws the pinned text, after its
    steps on the text; and where `moved`, its directory is moved aside
    first, out of its place, so that `saved` stands in a new directory at
    the declared path. Where `deleted`, the copy is deleted then instead,
    and must still be gone after the run, its text then empty. Where not
    `bounded`, the steps on the text run without the run's deadline."""
    with tempfile.TemporaryDirectory() as workspace:
        copy = Path(workspace, _SOURCE)
        copy.parent.mkdir(parents=True)
        copy.write_bytes(text.encode())
        ran = pin._ran

        def saving(
            argv: Sequence[str], deadline: float
        ) -> subprocess.CompletedProcess[str]:
            found = ran(argv, deadline if bounded else 3600.0)
            if argv[1] == "pin" and deleted:
                copy.unlink()
            elif saved is not None and argv[1] == "pin":
                if moved:
                    os.replace(copy.parent, Path(workspace, "moved"))
                    copy.parent.mkdir()
                copy.write_bytes(saved.encode())
            return found

        said = io.StringIO()
        with (
            mock.patch.dict(os.environ, {"BUILD_WORKSPACE_DIRECTORY": workspace}),
            mock.patch.object(pin, "_ran", saving),
            contextlib.redirect_stdout(said),
            contextlib.redirect_stderr(said),
        ):
            code = pin.main([*ARGUMENTS, *words])
        left = [p.name for p in copy.parent.iterdir() if p.name != copy.name]
        assert not left, f"the run left {left} beside the diagram"
        if deleted:
            assert not copy.exists(), "the run made the deleted diagram again"
            return code, said.getvalue(), ""
        return code, said.getvalue(), copy.read_bytes().decode()


@contextlib.contextmanager
def _source(mode: int) -> Iterator[tuple[pin.Source, Path, Path]]:
    """A diagram, `d.stk` holding "old", of `mode`, in a directory of a
    workspace, opened as a run opens it, the directory, and a directory
    beside the workspace."""
    with tempfile.TemporaryDirectory() as base:
        workspace, outside = Path(base, "workspace"), Path(base, "outside")
        directory = workspace / "sub"
        directory.mkdir(parents=True)
        outside.mkdir()
        path = directory / "d.stk"
        path.write_bytes(b"old\n")
        path.chmod(mode)
        source = pin.Source.opened(str(workspace), "sub/d.stk")
        assert source is not None
        try:
            yield source, directory, outside
        finally:
            source.close()


def _names(directory: Path) -> list[str]:
    """The names in `directory`, sorted."""
    return sorted(p.name for p in directory.iterdir())


class PinTest(unittest.TestCase):
    def test_a_run_pins_the_free_lowerings_choices_and_a_run_again_keeps_them(
        self,
    ) -> None:
        text = _diagram()
        code, said, pinned = _pinned(text, "--pdk=gf180mcuD")
        self.assertEqual(code, 0, said)
        self.assertIn("The pinned diagram draws the same cell.", said)
        # The switch bound at the top, after the file comment; `g`'s two
        # rooms; and the gap between the tap's rail and the row.
        self.assertIn("\n\npinned = True\nrailed = p().rail\n", pinned)
        way = r'cuts = "two_[xy]" if pinned else None'
        self.assertRegex(pinned, rf'gate\(m1, "g", {way}\)')
        self.assertRegex(pinned, rf"via\(g_col, {way}\)")
        self.assertRegex(pinned, r"exact_gap\(ground, m1, \d+, when = pinned\)")
        # `d`'s and `s`'s vias, of the diagram's single cuts, are no
        # choices of the lowering's, so nothing is left open.
        self.assertNotIn("Left to the lowering", said)
        code, said, again = _pinned(pinned, "--pdk=gf180mcuD")
        self.assertEqual(code, 0, said)
        self.assertIn("Took out 3 pins under `pinned` of an earlier run.", said)
        self.assertIn("holds these pins already", said)
        self.assertEqual(again, pinned)

    def test_a_switch_false_in_the_variant_drawn_is_refused(self) -> None:
        # `railed`, the diagram's own switch, is false in the block's own
        # variant, where its pins wouldn't hold.
        text = _diagram()
        code, said, after = _pinned(text, "--pdk=gf180mcuD", "--when=railed")
        self.assertEqual(code, 1, said)
        self.assertIn("`railed` is false in drawn on gf180mcuD", said)
        self.assertEqual(after, text)

    def test_a_save_while_it_runs_keeps_it_from_writing(self) -> None:
        # Line ends alone, which a text's comparison would take for none.
        text = _diagram()
        saved = text.replace("\n", "\r\n")
        code, said, after = _pinned(text, "--pdk=gf180mcuD", saved=saved)
        self.assertEqual(code, 1, said)
        self.assertIn("changed or moved since the run read it", said)
        self.assertEqual(after, saved)

    def test_a_deletion_while_it_runs_keeps_it_from_writing(self) -> None:
        # A file gone is a change, as a save is, and no error of the run's.
        code, said, _ = _pinned(_diagram(), "--pdk=gf180mcuD", deleted=True)
        self.assertEqual(code, 1, said)
        self.assertIn("changed or moved since the run read it", said)

    def test_a_drawing_past_its_deadline_is_stopped(self) -> None:
        # The steps on the text left their own deadline, so that the free
        # drawing's is the one that stops the run.
        text = _diagram()
        code, said, after = _pinned(
            text, "--pdk=gf180mcuD", "--deadline=0.001", bounded=False
        )
        self.assertEqual(code, 1, said)
        self.assertIn("The free lowering was stopped, so nothing is pinned", said)
        self.assertEqual(after, text)
        code, said, _ = _pinned(text, "--pdk=gf180mcuD", "--deadline=0")
        self.assertEqual(code, 2, said)

    def test_a_step_on_the_text_past_its_deadline_is_stopped(self) -> None:
        text = _diagram()
        code, said, after = _pinned(text, "--pdk=gf180mcuD", "--deadline=0.001")
        self.assertEqual(code, 1, said)
        self.assertIn(
            "Nothing is pinned: `stick_pin strip` was stopped at its deadline, "
            "0.001 s of wall-clock time",
            said,
        )
        self.assertEqual(after, text)

    def test_the_step_that_writes_the_pins_past_its_deadline_is_stopped(
        self,
    ) -> None:
        # The free drawing finishes, and `stick_pin pin`, started as the
        # run starts it, with the run's deadline, times out at it there.
        text = _diagram()
        given: list[float | None] = []
        communicate = subprocess.Popen.communicate

        def timing_out(
            process: subprocess.Popen[str],
            input: str | None = None,
            timeout: float | None = None,
        ) -> tuple[str, str]:
            argv = process.args
            if (
                isinstance(argv, list)
                and Path(os.fsdecode(argv[0])).name == "stick_pin"
                and argv[1] == "pin"
                and timeout is not None
            ):
                given.append(timeout)
                raise subprocess.TimeoutExpired(argv, timeout)
            return communicate(process, input, timeout)

        with mock.patch.object(subprocess.Popen, "communicate", timing_out):
            code, said, after = _pinned(text, "--pdk=gf180mcuD", "--deadline=900")
        self.assertEqual(given, [900.0])
        self.assertEqual(code, 1, said)
        self.assertIn(
            f"Nothing is pinned, and {_SOURCE} is left as it was: `stick_pin pin` "
            "was stopped at its deadline, 900 s of wall-clock time",
            said,
        )
        self.assertEqual(after, text)

    def test_a_diagram_moved_away_is_no_success_with_nothing_to_write(self) -> None:
        # An already pinned diagram has nothing to write, but its directory
        # moved and another text stands at its path: the run doesn't say
        # that the path holds its pins.
        _, said, pinned = _pinned(_diagram(), "--pdk=gf180mcuD")
        self.assertIn("Wrote", said)
        other = _diagram()
        code, said, after = _pinned(pinned, "--pdk=gf180mcuD", saved=other, moved=True)
        self.assertEqual(code, 1, said)
        self.assertIn("changed or moved since the run read it", said)
        self.assertNotIn("holds these pins already", said)
        self.assertEqual(after, other)

    def test_a_users_source_or_other_declared_flag_is_refused(self) -> None:
        # The diagram's path, and all that the block's target declares, are
        # the macro's alone: a user's `--source=` would redirect the write.
        text = _diagram()
        for given in (
            "--source=ledare/tests/stick_block_test/other.stk",
            "--layout=stick:x",
            "--stick-pin=x",
            "--parameters-file=gf180mcuD=x",
            "--child-layout=x",
            "--repository=",
        ):
            with self.subTest(given=given):
                code, said, after = _pinned(text, "--pdk=gf180mcuD", given)
                self.assertEqual(code, 2, said)
                self.assertIn("unrecognized arguments", said)
                self.assertEqual(after, text)

    def test_a_source_out_of_the_workspace_is_none_of_its(self) -> None:
        with tempfile.TemporaryDirectory() as workspace:
            for given in ("/drawn.stk", "../drawn.stk"):
                with self.subTest(given=given):
                    self.assertIsNone(pin.source_of(workspace, given))

    def test_a_diagram_of_the_root_package_is_the_workspaces(self) -> None:
        with tempfile.TemporaryDirectory() as workspace:
            Path(workspace, "cell.stk").write_text("old\n")
            found = pin.source_of(workspace, "cell.stk")
            self.assertEqual(found, Path(workspace, "cell.stk").resolve())
            source = pin.Source.opened(workspace, "cell.stk")
            assert source is not None
            try:
                self.assertEqual(source.read(), b"old\n")
            finally:
                source.close()

    def test_a_file_is_replaced_whole_with_its_mode(self) -> None:
        with _source(0o640) as (source, directory, _):
            self.assertTrue(source.replaced(b"new\n", b"old\n"))
            path = directory / "d.stk"
            self.assertEqual(path.read_bytes(), b"new\n")
            self.assertEqual(path.stat().st_mode & 0o777, 0o640)
            self.assertEqual(_names(directory), ["d.stk"])

    def test_its_new_file_is_never_readable_wider_than_the_diagram(self) -> None:
        # Created for its owner alone, whatever the umask, and given the
        # diagram's mode before it is flushed to the disk.
        for mode in (0o600, 0o640):
            with self.subTest(mode=oct(mode)), _source(mode) as (source, _, _):
                modes: list[int] = []
                opened = os.open

                def opening(
                    name: str,
                    flags: int,
                    made: int = 0o777,
                    *,
                    dir_fd: int | None = None,
                ) -> int:
                    found = opened(name, flags, made, dir_fd=dir_fd)
                    if flags & os.O_CREAT:
                        modes.append(os.fstat(found).st_mode & 0o777)
                    return found

                fsync = os.fsync

                def syncing(descriptor: int) -> None:
                    modes.append(os.fstat(descriptor).st_mode & 0o777)
                    fsync(descriptor)

                umask = os.umask(0o022)
                try:
                    with (
                        mock.patch.object(pin.os, "open", opening),
                        mock.patch.object(pin.os, "fsync", syncing),
                    ):
                        source.replaced(b"new\n", b"old\n")
                finally:
                    os.umask(umask)
                self.assertEqual(modes, [0o600, mode])

    def test_a_save_while_it_stages_its_write_keeps_the_save(self) -> None:
        # An editor's save, written whole and renamed onto the file, while
        # the run flushes its own new file: the run reads the file again
        # after, and leaves the save.
        with _source(0o644) as (source, directory, _):
            path = directory / "d.stk"
            fsync = os.fsync

            def saving(descriptor: int) -> None:
                fsync(descriptor)
                saved = directory / "saved"
                saved.write_bytes(b"saved\n")
                os.replace(saved, path)

            with mock.patch.object(pin.os, "fsync", saving):
                found = source.replaced(b"new\n", b"old\n")
            self.assertFalse(found)
            self.assertEqual(path.read_bytes(), b"saved\n")
            self.assertEqual(_names(directory), ["d.stk"])

    def test_a_diagram_deleted_takes_no_new_file(self) -> None:
        # Deleted before the run stages its write, or while it flushes its
        # new file: the run writes nothing, and makes no diagram again.
        for staging in (False, True):
            with (
                self.subTest(staging=staging),
                _source(0o644) as (source, directory, _),
            ):
                path = directory / "d.stk"
                fsync = os.fsync

                def deleting(descriptor: int) -> None:
                    fsync(descriptor)
                    path.unlink()

                if not staging:
                    path.unlink()
                with mock.patch.object(pin.os, "fsync", deleting):
                    self.assertFalse(source.replaced(b"new\n", b"old\n"))
                self.assertEqual(_names(directory), [])

    def test_a_failure_while_it_stages_its_write_leaves_no_file(self) -> None:
        with _source(0o644) as (source, directory, _):

            def failing(_: int) -> None:
                raise OSError("the disk is full")

            with (
                mock.patch.object(pin.os, "fsync", failing),
                self.assertRaises(OSError),
            ):
                source.replaced(b"new\n", b"old\n")
            self.assertEqual((directory / "d.stk").read_bytes(), b"old\n")
            self.assertEqual(_names(directory), ["d.stk"])

    def test_a_directory_moved_out_of_the_workspace_takes_no_new_file(self) -> None:
        # The diagram's directory moved out of the workspace after the run
        # opened it: no new file is made there, nor written.
        with _source(0o644) as (source, directory, outside):
            moved = outside / "moved"
            os.replace(directory, moved)
            self.assertFalse(source.replaced(b"new\n", b"old\n"))
            self.assertEqual((moved / "d.stk").read_bytes(), b"old\n")
            self.assertEqual(_names(moved), ["d.stk"])

    def test_a_directory_moved_while_it_stages_its_write_keeps_no_file(self) -> None:
        # Moved out of the workspace while the run flushes its new file: the
        # run removes that file from the directory where it now is, and
        # writes nothing.
        with _source(0o644) as (source, directory, outside):
            moved = outside / "moved"
            fsync = os.fsync

            def moving(descriptor: int) -> None:
                fsync(descriptor)
                os.replace(directory, moved)

            with mock.patch.object(pin.os, "fsync", moving):
                found = source.replaced(b"new\n", b"old\n")
            self.assertFalse(found)
            self.assertEqual((moved / "d.stk").read_bytes(), b"old\n")
            self.assertEqual(_names(moved), ["d.stk"])

    def test_a_child_that_two_fields_name_is_one_layout_held(self) -> None:
        # Two fields of the parent's parameters that name one child's target
        # give one layout, held to the deadline, so that the choice of the
        # layout that draws the child, which tells layouts apart by their
        # identities, doesn't refuse it where both fields hold its
        # parameters.
        generator = object()
        layout = diagram_drawer.DiagramLayout(
            schematic=cast(Any, generator),
            diagram=mock.sentinel.diagram,
            programs=mock.sentinel.programs,
        )
        nested = child_cells.ChildLayout("inner", layout)
        children = (
            child_cells.ChildLayout("first", layout, (nested,)),
            child_cells.ChildLayout("second", layout),
        )
        bounded = pin.bounded_children(children, 30.0)
        held = {id(bounded[0].layout), id(bounded[1].layout)}
        held.add(id(bounded[0].children[0].layout))
        self.assertEqual(len(held), 1)
        first = bounded[0].layout
        assert isinstance(first, diagram_drawer.DiagramLayout)
        self.assertIsNot(first, layout)
        self.assertEqual(first.deadline, 30.0)
        made = types.SimpleNamespace(generator=generator, parameters="child's")
        parent = types.SimpleNamespace(
            origin=types.SimpleNamespace(
                parameters=types.SimpleNamespace(first="child's", second="child's")
            ),
            name="parent",
        )
        child = types.SimpleNamespace(origin=made, name="child")
        choose = child_cells._declared(bounded)
        found = choose(cast(Any, parent), cast(Any, child))
        assert found is not None
        self.assertIs(found[0], bounded[0].layout)

    def test_the_macros_arguments_come_first_from_their_file(self) -> None:
        said = io.StringIO()
        with contextlib.redirect_stderr(said):
            code = pin.main(["--pdk=gf180mcuD"])
        self.assertEqual(code, 2)
        self.assertIn("reads the macro's arguments first", said.getvalue())

    def test_it_runs_only_under_bazel_run(self) -> None:
        environment = {
            k: v for k, v in os.environ.items() if k != "BUILD_WORKSPACE_DIRECTORY"
        }
        said = io.StringIO()
        with (
            mock.patch.dict(os.environ, environment, clear=True),
            contextlib.redirect_stderr(said),
        ):
            code = pin.main([*ARGUMENTS, "--pdk=gf180mcuD"])
        self.assertEqual(code, 2)
        self.assertIn("run it with `bazel run`", said.getvalue())


if __name__ == "__main__":
    DIAGRAM = sys.argv[1]
    ARGUMENTS = sys.argv[2:]
    unittest.main(argv=[sys.argv[0]])
