# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Pins the lowering's choices of a block's stick diagram: the main of a
block's `<block>_stick_pin`, which `ledare_block` makes for a block drawn
from its diagram (stick_format.md, "Pinning the lowering's choices").

    bazel run //blocks/<block>:<block>_stick_pin -- --pdk=<pdk>
        [--when=<switch>] [--limits=WORK,CONFLICTS,BUDGET] [--deadline=SECONDS]

It takes the pins under the switch (`pinned` where `--when` gives none)
out of the diagram in the source tree (`stick_pin strip`, which refuses a
switch that is false in the variant drawn), draws the rest free in the
block's own variant on the PDK at raised limits (`--limits`, by default
`RAISED`), writes the rooms of vias' cuts and the gaps that the lowering
chose back as pins under the switch (`stick_pin pin`), and draws the
pinned text at the build's limits, which must draw the same cell. Each
run of Stick's front end, its expansion, the drawing program and the
steps on the text, of either drawing, of each subcell's and of each
declared child's, is stopped at `--deadline`, in seconds of wall-clock
time, by default `DEADLINE`, as no Bazel timeout bounds a tool that `bazel
run` runs. It
prints what it pinned and what it left to the lowering, and why, and the
CP-SAT work of the free lowering and of the pinned one.

It reads the diagram's bytes once, which both steps on the text read, and
writes the pinned text, canonically formatted, only where that cell is the
same and the file still holds those bytes, through a new file beside it,
written whole and then renamed onto it (`replaced`), the file's bytes read
again just before the rename, so that a save meanwhile is never
overwritten unread, but one in the instant between that read and the
rename, nor a file left half written: exit 0 where it wrote
it, or the file holds the pins already, 1 where it didn't, 2 where its
arguments don't read or it isn't run by `bazel run`, before it reads or
writes anything, and of a block of another module's repository, whose
sources aren't in the workspace that `bazel run` runs in, or a source that
isn't a file of the workspace's.

Its own arguments, which the macro gives it in a file of arguments, `@`
and its path in the runfiles, which `bazel run` puts first, each file by
its path in the runfiles, and which the user's arguments after it can't
give again or change, the diagram's path above all, which is the macro's
alone (`declared`, `user`):

    --layout=<stick:...>        the diagram's reference, which draws it
                                in this process (references.py)
    --parameters-file=<pdk>=<rlocation> ...
    --pdk-manifest=<pdk>=<rlocation> ...
    --child-layout=<path>|<reference> ...
                                of a parent, the layouts of its children,
                                which draw the cells that it places
    --source=<path>             the diagram, from the workspace's root
    --repository=<name>         of a block of another module, its
                                repository's canonical name
    --stick-pin=<rlocation>     the steps on the text (stick_pin.rs)
"""

from __future__ import annotations

import argparse
import math
import os
import stat
import subprocess
import sys
import tempfile
from collections import Counter
from collections.abc import Sequence
from dataclasses import dataclass, replace
from pathlib import Path
from typing import Any

from python.runfiles import runfiles

from ledare import arguments, parameters
from ledare.layout import cell_pb2, child_cells, references
from ledare.layout.child_cells import ChildCells
from ledare.layout.drawers import diagram_drawer, script_drawer
from ledare.layout.routing.lowering.results import Limits, Work
from ledare.layout.stick import diagram as stick_diagram
from ledare.layout.stick.edit import Repository
from ledare.layout.stick.pin import pin_report_pb2
from ledare.pdk import pdk as pdk_lib

# The limits at which the free lowering draws where `--limits` gives none:
# the track search's for its freed draws' example (docs/internal/layout.md,
# "Searching for a better track order"), far above a build's, so that a
# diagram near a build's limits draws free, and a run's result is never a
# build's.
RAISED = Limits(1000.0, 10_000_000, 11_000.0)

# The deadline of each run of Stick's programs, the drawing program and the
# steps on the text, in seconds of wall-clock time, where `--deadline` gives none: an hour, as the draw report's
# (framework_tests' stick_draw_report.py, `DEADLINE`; decisions/routing.md,
# "Budget the metric solve's work ..."), far past any drawing that its
# limits let finish, so that only a hang meets it.
DEADLINE = 3600.0


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def _limits(given: str) -> Limits:
    """`--limits`, as a tool's (`diagram_drawer.given_limits`)."""
    try:
        return diagram_drawer.given_limits(given)
    except ValueError as error:
        raise argparse.ArgumentTypeError(str(error)) from error


def _deadline(given: str) -> float:
    """`--deadline`, a positive, finite number of seconds."""
    try:
        found = float(given)
    except ValueError:
        found = math.nan
    if not (found > 0 and math.isfinite(found)):
        raise argparse.ArgumentTypeError(
            f"{given!r} is not a positive, finite number of seconds"
        )
    return found


class _Once(argparse.Action):
    """A flag of the macro's that is given once, as the macro gives it."""

    def __call__(
        self,
        parser: argparse.ArgumentParser,
        namespace: argparse.Namespace,
        values: str | Sequence[Any] | None,
        option_string: str | None = None,
    ) -> None:
        if getattr(namespace, self.dest) is not None:
            parser.error(f"{option_string} is given twice")
        setattr(namespace, self.dest, values)


def declared() -> argparse.ArgumentParser:
    """The macro's arguments, its file's: what the block's target declares,
    the diagram's path among them, which a user's argument never gives."""
    found = argparse.ArgumentParser(prog="stick_pin", allow_abbrev=False)
    for flag in ("--layout", "--source", "--stick-pin"):
        found.add_argument(flag, action=_Once, required=True)
    found.add_argument("--parameters-file", action="append", default=[])
    found.add_argument("--pdk-manifest", action="append", default=[])
    found.add_argument("--child-layout", action="append", default=[])
    found.add_argument("--repository", action=Repository, default="")
    return found


def user() -> argparse.ArgumentParser:
    """The user's arguments, after the macro's file: what the run does, and
    nothing of what the block's target declares, which is refused as an
    argument that this doesn't take."""
    found = argparse.ArgumentParser(
        prog="stick_pin",
        description="Pins the rooms of vias' cuts and the gaps that a free "
        "lowering of the block's stick diagram chose, under a switch.",
        allow_abbrev=False,
    )
    found.add_argument(
        "--pdk", help="the PDK whose variant draws; the block's one where it has one"
    )
    found.add_argument(
        "--when",
        default="pinned",
        help="the switch that the pins are written under (default: pinned)",
    )
    found.add_argument(
        "--limits",
        type=_limits,
        default=RAISED,
        help="the free lowering's limits, WORK,CONFLICTS,BUDGET (default: "
        f"{RAISED.work:g},{RAISED.conflicts},{RAISED.budget:g})",
    )
    found.add_argument(
        "--deadline",
        type=_deadline,
        default=DEADLINE,
        help="the wall-clock seconds at which each run of Stick's programs and the "
        f"drawing program is stopped, a child's too (default: {DEADLINE:g})",
    )
    return found


def _by_pdk(given: Sequence[str]) -> dict[str, str]:
    """`<pdk>=<rlocation>` arguments, by their PDK."""
    found: dict[str, str] = {}
    for arg in given:
        pdk, _, rlocation = arg.partition("=")
        found[pdk] = rlocation
    return found


def work_words(work: Work) -> str:
    """The CP-SAT work of a lowering, in all and of its decide pass, in
    CP-SAT's units."""
    decide = sum(p.units for p in work.passes if p.pass_ == "decide")
    return f"{work.units:.2f} units in all, {decide:.2f} of them its decide pass's"


def unlike(a: cell_pb2.Library, b: cell_pb2.Library) -> str:
    """How two libraries differ, in a few words: the cells that only one
    has, and in each cell that both have, how many of its shapes, pins and
    placements only one has."""

    def shapes(cell: cell_pb2.Cell) -> Counter[bytes]:
        return Counter(
            s.SerializeToString(deterministic=True) for s in cell.geometry.shapes
        )

    said: list[str] = []
    by_name = {c.name: c for c in a.cells}, {c.name: c for c in b.cells}
    for name in sorted(by_name[0].keys() ^ by_name[1].keys()):
        said.append(
            f"the cell {name} only {'free' if name in by_name[0] else 'pinned'}"
        )
    for name in sorted(by_name[0].keys() & by_name[1].keys()):
        x, y = by_name[0][name], by_name[1][name]
        moved = sum(((shapes(x) - shapes(y)) + (shapes(y) - shapes(x))).values())
        if moved or x != y:
            said.append(f"the cell {name}, {moved} shapes only one of them draws")
    return "; ".join(said) or "nothing that this reads"


def source_of(workspace: str, given: str) -> Path | None:
    """The diagram that `given`, its path from the workspace's root, names
    in `workspace`, with every link resolved; None where it isn't a path
    within the workspace, as an absolute one or one that `..` or a link
    leads out of."""
    if Path(given).is_absolute():
        return None
    root = Path(workspace).resolve()
    found = (root / given).resolve()
    return found if found.is_relative_to(root) else None


@dataclass
class Source:
    """The diagram in the workspace that `bazel run` runs in, `given` its
    path from there, by its directory, opened once (`directory`, a
    descriptor), and its name in it (`name`): every read of it, the new
    file that replaces it, that file's removal and the rename go through
    that descriptor, so that none of them reaches another directory than
    the one opened, wherever it is moved; and before the new file is
    created and before the rename, `given` must still name that directory,
    beneath the workspace (`here`)."""

    workspace: str
    given: str
    directory: int
    name: str

    @staticmethod
    def opened(workspace: str, given: str) -> Source | None:
        """The diagram that `given` names in `workspace`, its directory
        opened; None where it names no file of the workspace's
        (`source_of`)."""
        path = source_of(workspace, given)
        if path is None:
            return None
        try:
            directory = os.open(path.parent, os.O_RDONLY | os.O_DIRECTORY)
        except OSError:
            return None
        found = Source(workspace, given, directory, path.name)
        try:
            regular = stat.S_ISREG(os.stat(found.name, dir_fd=directory).st_mode)
        except OSError:
            regular = False
        if not (regular and found.here()):
            found.close()
            return None
        return found

    def here(self) -> bool:
        """Whether `given` still names this file of the opened directory,
        that directory beneath the workspace."""
        path = source_of(self.workspace, self.given)
        if path is None or path.name != self.name:
            return False
        try:
            now = os.stat(path.parent)
        except OSError:
            return False
        opened = os.fstat(self.directory)
        return (now.st_dev, now.st_ino) == (opened.st_dev, opened.st_ino)

    def read(self) -> bytes:
        """The diagram's bytes, read in the opened directory."""
        descriptor = os.open(self.name, os.O_RDONLY, dir_fd=self.directory)
        with os.fdopen(descriptor, "rb") as file:
            return file.read()

    def holds(self, original: bytes) -> bool:
        """Whether `given` still names this file of the opened directory
        (`here`) and it still holds `original`: False where it is gone,
        which is a change too."""
        if not self.here():
            return False
        try:
            return self.read() == original
        except FileNotFoundError:
            return False

    def mode(self) -> int | None:
        """The diagram's permission bits, None where it is gone."""
        try:
            found = os.stat(self.name, dir_fd=self.directory)
        except FileNotFoundError:
            return None
        return stat.S_IMODE(found.st_mode)

    def replaced(self, data: bytes, original: bytes) -> bool:
        """`data` written as the diagram where it still holds `original`:
        through a new file beside it in the opened directory,
        `.<name>.stick_pin.<pid>`, created exclusively, readable and
        writable by its owner alone, written whole, given the diagram's
        mode, which may only narrow it, flushed to the disk and closed, so
        that it is never readable wider than the diagram is; then `given`
        found again, which must still name the opened directory beneath the
        workspace (`here`), and the diagram's bytes read again, which must
        still be `original`; then that file renamed onto the diagram in the
        opened directory, so that it holds its old bytes or the new ones
        whole, never a part. False, the new file removed, and the diagram
        left as it is, where `given` names another place, or the diagram's
        bytes changed or it is gone (`holds`); and False before the new
        file is made where `given` names another place already. The new file is
        removed, in the opened directory, where anything fails between its
        creation and the rename, its close included. A save, or a move of
        the directory, in the instant between those last checks and the
        rename, or between the first check and the new file's creation,
        is still not seen, nor the diagram's deletion in the first of
        those, which the rename then undoes: nothing serializes an
        editor's writes, or a move, with a run's."""
        if not self.here():
            return False
        staged = f".{self.name}.stick_pin.{os.getpid()}"
        descriptor = os.open(
            staged,
            os.O_WRONLY | os.O_CREAT | os.O_EXCL,
            0o600,
            dir_fd=self.directory,
        )
        try:
            with os.fdopen(descriptor, "wb") as file:
                file.write(data)
                file.flush()
                mode = self.mode()
                if mode is not None:
                    os.fchmod(file.fileno(), mode)
                    os.fsync(file.fileno())
            if mode is None or not self.holds(original):
                os.unlink(staged, dir_fd=self.directory)
                return False
            os.replace(
                staged,
                self.name,
                src_dir_fd=self.directory,
                dst_dir_fd=self.directory,
            )
        except BaseException:
            try:
                os.unlink(staged, dir_fd=self.directory)
            except FileNotFoundError:
                pass
            raise
        return True

    def close(self) -> None:
        """The opened directory closed."""
        os.close(self.directory)


def _ran(argv: Sequence[str], deadline: float) -> subprocess.CompletedProcess[str]:
    """A step of the text's, `stick_pin strip` or `stick_pin pin`, its output
    captured, stopped at the run's `deadline`, in seconds of wall-clock time,
    as Stick's other programs are (`stick_diagram.bounded`), a
    `stick_diagram.Stopped`."""
    return stick_diagram.bounded(list(argv), deadline, f"`stick_pin {argv[1]}`")


def bounded_children(
    children: Sequence[child_cells.ChildLayout],
    deadline: float,
    bounded: dict[int, child_cells.Drawer] | None = None,
) -> tuple[child_cells.ChildLayout, ...]:
    """The layouts of a parent's `children`, at any depth, each held to the
    run's `deadline`, which their drawings, at the build's limits, hold to
    as the parent's do, each with a cache of cells of its own, so that none
    is taken from a drawing that held to none: one held layout of each
    layout, by its identity (`bounded`), so that the fields that name one
    child's target name one layout still, as the parent's choice of its
    children's layouts tells them apart by their identities
    (child_cells.py, `drawn`)."""
    held = {} if bounded is None else bounded
    found = []
    for child in children:
        layout = child.layout
        if isinstance(
            layout, diagram_drawer.DiagramLayout | script_drawer.ScriptLayout
        ):
            if id(layout) not in held:
                held[id(layout)] = replace(layout, deadline=deadline, _cache={})
            layout = held[id(layout)]
        found.append(
            replace(
                child,
                layout=layout,
                children=bounded_children(child.children, deadline, held),
            )
        )
    return tuple(found)


def main(argv: Sequence[str]) -> int:
    if not argv or not argv[0].startswith("@"):
        print(
            "stick_pin reads the macro's arguments first, from a file of them "
            "(@<its path in the runfiles>), as the block's target gives them",
            file=sys.stderr,
        )
        return 2
    try:
        macro = declared().parse_args(arguments.expanded(argv[:1]))
        given = user().parse_args(argv[1:])
    except SystemExit as exit:
        return 2 if exit.code else 0
    args = argparse.Namespace(**vars(macro), **vars(given))
    if args.repository:
        print(
            f"stick_pin writes {args.source} in the workspace that `bazel run` runs "
            f"in, but this block is of another module, @@{args.repository}, whose "
            "sources aren't there: pin its diagram in that module's own workspace",
            file=sys.stderr,
        )
        return 2
    workspace = os.environ.get("BUILD_WORKSPACE_DIRECTORY")
    if workspace is None:
        print(
            "stick_pin writes the diagram in the source tree: run it with `bazel run`",
            file=sys.stderr,
        )
        return 2
    files = _by_pdk(args.parameters_file)
    pdk_name = args.pdk
    if pdk_name is None and len(files) == 1:
        pdk_name = next(iter(files))
    if pdk_name not in files:
        print(
            f"give --pdk=, one of the block's PDKs: {', '.join(sorted(files))}",
            file=sys.stderr,
        )
        return 2
    layout = references.resolve(args.layout, _runfile)
    if not isinstance(layout, diagram_drawer.DiagramLayout):
        print(f"{args.source} is no stick diagram", file=sys.stderr)
        return 2
    refused = references.refused(args.layout, layout.diagram.block, pdk_name)
    if refused is not None:
        print(refused, file=sys.stderr)
        return 2
    source = Source.opened(workspace, args.source)
    if source is None:
        print(
            f"{args.source} is no file of the workspace that `bazel run` runs in, "
            f"{workspace}",
            file=sys.stderr,
        )
        return 2
    try:
        return _pinned(args, layout, files[pdk_name], pdk_name, source)
    finally:
        source.close()


def _pinned(
    args: argparse.Namespace,
    layout: diagram_drawer.DiagramLayout,
    parameters_file: str,
    pdk_name: str,
    source: Source,
) -> int:
    """A run's pins, of the diagram `source`, drawn by `layout` at the
    parameters of `parameters_file` on `pdk_name`, as `main` says."""
    # The diagram's bytes, read once: both steps on the text read them, and
    # the file must still hold them where the run writes it.
    original = source.read()
    params = parameters.read_file(
        _runfile(parameters_file),
        layout.schematic.parameters_type,
        parameters_file,
    )
    pdk = pdk_lib.from_manifest(_runfile(_by_pdk(args.pdk_manifest)[pdk_name]))
    block = layout.schematic(params, pdk)
    children: ChildCells | None = None
    if args.child_layout:
        declared_children = child_cells.child_layouts(
            args.child_layout, references.resolver(_runfile)
        )
        try:
            children = child_cells.drawn(
                block, pdk, bounded_children(declared_children, args.deadline)
            )
        except stick_diagram.Stopped as stopped:
            print(
                f"A child's drawing was stopped, so nothing is pinned: {stopped}",
                file=sys.stderr,
            )
            return 1
        except ValueError as error:
            print(
                f"A child's drawing fails, so nothing is pinned:\n{error}",
                file=sys.stderr,
            )
            return 1
    program = str(_runfile(args.stick_pin))
    switch = f"--switch={args.when}"
    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        read = work / "read" / source.name
        read.parent.mkdir()
        read.write_bytes(original)
        (work / "variant").mkdir()
        variant = stick_diagram.variant_files(
            block, pdk, params, work / "variant", layout.schematic.name
        )
        schema = [
            f"--descriptors={layout.diagram.descriptors}",
            f"--message={variant.message}",
            f"--pdks={','.join(layout.diagram.pdks)}",
            f"--pdk-descriptors={layout.programs.pdk_descriptors}",
            "--variant="
            + ":".join(
                str(f)
                for f in (
                    variant.name,
                    variant.pdk,
                    variant.parameters,
                    variant.circuit,
                    variant.images,
                    variant.descriptor,
                )
            ),
        ]
        stripped = work / "stripped" / source.name
        stripped.parent.mkdir()
        try:
            ran = _ran(
                [program, "strip", *schema, switch, f"--output={stripped}", str(read)],
                args.deadline,
            )
        except stick_diagram.Stopped as stopped:
            print(f"Nothing is pinned: {stopped}", file=sys.stderr)
            return 1
        sys.stdout.write(ran.stdout)
        if ran.returncode != 0:
            sys.stderr.write(ran.stderr)
            return 1 if ran.returncode == 1 else 2
        print(
            f"Drawing {layout.diagram.block} on {pdk_name} free, without the pins under "
            f"`{args.when}`, at the limits {args.limits.work:g},{args.limits.conflicts},"
            f"{args.limits.budget:g} ...",
            flush=True,
        )
        try:
            free = replace(
                layout, diagram=replace(layout.diagram, path=stripped)
            ).drawn(params, pdk, children, limits=args.limits, deadline=args.deadline)
        except stick_diagram.Stopped as stopped:
            print(
                f"The free lowering was stopped, so nothing is pinned: {stopped}",
                file=sys.stderr,
            )
            return 1
        except ValueError as error:
            print(
                f"The free lowering fails, so nothing is pinned:\n{error}",
                file=sys.stderr,
            )
            return 1
        scopes = []
        for k, (chose, made) in enumerate(
            zip(free.choices, (*free.expansions, free.expanded), strict=True)
        ):
            chosen, expanded = work / f"choices_{k}.binpb", work / f"expanded_{k}.binpb"
            chosen.write_bytes(chose.SerializeToString())
            expanded.write_bytes(made.SerializeToString())
            scopes.append(f"--scope={chosen}:{expanded}")
        pinned = work / "pinned" / source.name
        pinned.parent.mkdir()
        report = work / "report.binpb"
        try:
            ran = _ran(
                [
                    program,
                    "pin",
                    *schema,
                    switch,
                    f"--stripped={stripped}",
                    *scopes,
                    f"--output={pinned}",
                    f"--report={report}",
                    str(read),
                ],
                args.deadline,
            )
        except stick_diagram.Stopped as stopped:
            print(
                f"Nothing is pinned, and {args.source} is left as it was: {stopped}",
                file=sys.stderr,
            )
            return 1
        sys.stdout.write(ran.stdout)
        if ran.returncode != 0:
            sys.stderr.write(ran.stderr)
            return 1 if ran.returncode == 1 else 2
        written = pin_report_pb2.PinReport.FromString(report.read_bytes())
        print(
            "Drawing the pinned diagram at the build's limits, to confirm that it draws "
            "the same cell ...",
            flush=True,
        )
        try:
            confirmed = replace(
                layout, diagram=replace(layout.diagram, path=pinned)
            ).drawn(params, pdk, children, deadline=args.deadline)
        except stick_diagram.Stopped as stopped:
            print(
                f"The pinned diagram's drawing was stopped, so {args.source} is left as "
                f"it was: {stopped}",
                file=sys.stderr,
            )
            return 1
        except ValueError as error:
            print(
                f"The pinned diagram fails at the build's limits, so {args.source} is "
                f"left as it was:\n{error}",
                file=sys.stderr,
            )
            return 1
        print(f"Free, at the raised limits: {work_words(free.lowered.work)}.")
        print(f"Pinned, at the build's limits: {work_words(confirmed.lowered.work)}.")
        if free.choices[:-1]:
            print(
                "(The block's own lowering's work: each subcell's own lowering draws "
                "apart, and reports none.)"
            )
        same = free.library.SerializeToString(
            deterministic=True
        ) == confirmed.library.SerializeToString(deterministic=True)
        if not same:
            print(
                "The pinned diagram draws another cell than the free lowering, "
                f"{unlike(free.library, confirmed.library)}, so {args.source} is left "
                "as it was.",
                file=sys.stderr,
            )
            return 1
        print("The pinned diagram draws the same cell.")
        # The declared path must still name the diagram that the run read,
        # in its directory beneath the workspace, before any success, the
        # run's that has nothing to write among them.
        if not source.holds(original):
            print(
                f"{args.source} changed or moved since the run read it, so the pins, of "
                "the text that it read, aren't written: run again.",
                file=sys.stderr,
            )
            return 1
        new = pinned.read_bytes()
        if new == original:
            print(f"{args.source} holds these pins already.")
            return 0
        if not source.replaced(new, original):
            print(
                f"{args.source} changed while the run wrote its pins, so they aren't "
                "written: run again.",
                file=sys.stderr,
            )
            return 1
        print(f"Wrote {args.source}: {len(written.pinned)} pins under `{args.when}`.")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
