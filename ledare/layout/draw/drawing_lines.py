# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The command lines of a layout's own drawing steps, the block's and each
subcell's, as the build's actions ran them, which a test of a drawer in a
tool's process holds its lines to (ledare/layout/drawer_lines.py).

They come from the layout's manifest, which the layout rule writes
(ledare/layout/layout.bzl, `_drawing_lines`; the output group
`drawing_lines` of `<name>_<pdk>_layout`, with every file that the lines read
in `drawing_lines_files`), an entry a line: the file of the block's own
drawing's command line, a word a line, as the action ran it (`line`); each
word of it that names a file that the action declares (`output`); the
subcells' plan, the front end's or the host's directory of them by level
(`plan`); and each level's `lines`, in which its action wrote each subcell's
drawing's line and the words of it that name its outputs (`level`,
`<def>/draw_line.txt`, `<def>/draw_outputs.txt`). A record that the build's
actions don't hold, a line that lacks an output of its action's, or a level
without a subcell's line that its plan holds, is refused (`lines_of`). Each
word that names a file of the action's inputs is read where the test's
runfiles hold it, a path of the execution root mapped to its place there
(`mapped`). Until step 8 of proposals/done/layout_in_rust.md, the drawing program
was held to stick_layout.py's drawing on these lines, byte for byte, by each
layout's `<name>_<pdk>_draw_comparison`; the program draws the build alone
since step 7b."""

from __future__ import annotations

import os
from pathlib import Path

from python.runfiles import runfiles

# The flags whose values hold barred segments containing file paths: a callee's
# part and its cells, a child's target and its cells, and a child's field-keyed
# binding (`legacy|<field>|<target>` or `checked|<field>|<iface>|<ident>|<target>`).
_BARRED = ("--callee", "--child-cells", "--child-binding")


def located(word: str, found: runfiles.Runfiles) -> str:
    """`word`, a file of the execution root that the runfiles hold, as
    the runfiles hold it: a generated file's at its path under `bin`, a
    source's at its own, of the main repository's or of the external one
    that it names; else `word` itself, as no other word is a file, an
    empty one among them, which would name the runfiles' own root."""
    if not word:
        return word
    if word.startswith("bazel-out/"):
        within = word.split("/", 3)[3] if word.count("/") >= 3 else word
    else:
        within = word
    if within.startswith("external/"):
        place = within.removeprefix("external/")
    else:
        # A plain execution path belongs to the build's main repository.
        place = "_main/" + within
    # A word that no runfile's place could be, as a target's label is or
    # an absolute path, is no file of the runfiles'.
    if word.startswith("/") or os.path.normpath(place) != place:
        return word
    path = found.Rlocation(place)
    return path if path is not None and os.path.exists(path) else word


def mapped(line: list[str], found: runfiles.Runfiles) -> list[str]:
    """`line`, a drawing step's command line as its action ran it, its
    words that are files where the runfiles hold them (`located`): a
    flag's value, or each of a barred value's two."""
    words = []
    for word in line:
        flag, equals, value = word.partition("=")
        if not equals:
            words.append(located(word, found))
        elif flag in _BARRED and "|" in value:
            if flag == "--child-binding":
                if value.startswith("checked|"):
                    parts = value.split("|", 4)
                    if len(parts) == 5:
                        words.append(
                            f"{flag}=checked|{parts[1]}|"
                            f"{located(parts[2], found)}|{located(parts[3], found)}|"
                            f"{parts[4]}"
                        )
                    else:
                        words.append(f"{flag}={value}")
                else:
                    words.append(f"{flag}={value}")
            elif flag == "--child-cells":
                # A child's at its last `|`, as the programs split it, its
                # target a label that may hold one.
                first, _, second = value.rpartition("|")
                words.append(f"{flag}={located(first, found)}|{located(second, found)}")
            else:
                # A callee's at its first `|`, its two paths.
                first, _, second = value.partition("|")
                words.append(f"{flag}={located(first, found)}|{located(second, found)}")
        elif flag == "--callee-bindings" and "=" in value:
            callee_name, _, path_val = value.partition("=")
            words.append(f"{flag}={callee_name}={located(path_val, found)}")
        else:
            words.append(f"{flag}={located(value, found)}")
    return words


class Stale(ValueError):
    """A manifest's record that the build's actions don't hold."""


def _place(entry: str, found: runfiles.Runfiles) -> Path:
    """The runfile at the path `entry`, which must be there."""
    path = found.Rlocation(entry)
    if path is None or not os.path.exists(path):
        raise Stale(f"{entry}: the runfiles don't hold it")
    return Path(path)


def _held(line: list[str], outputs: list[str], what: str) -> None:
    """A stale record where `line` lacks a word of `outputs`, the words
    that name its action's outputs."""
    missing = [word for word in outputs if word not in line]
    if missing:
        raise Stale(
            f"{what}: its recorded line lacks {', '.join(missing)}, which its "
            "action writes: the record isn't the action's"
        )


def lines_of(manifest: Path, found: runfiles.Runfiles) -> list[list[str]]:
    """The command lines that a layout's manifest names: the block's own
    drawing's, then each level's subcells', each by its def's name, each
    as `mapped` maps it. A stale record is refused (`Stale`): a line that
    lacks a word that names an output of its action's, the block's or a
    subcell's, or a subcell of the plan's whose level has no line of it,
    or no level at all."""
    line: Path | None = None
    outputs: list[str] = []
    plan: Path | None = None
    # Each level's lines, None where the runfiles hold no directory of them,
    # as of a level that draws no subcell, whose tree is empty.
    levels: dict[int, Path | None] = {}
    for entry in manifest.read_text().splitlines():
        kind, _, rest = entry.partition(" ")
        if kind == "line":
            line = _place(rest, found)
        elif kind == "output":
            outputs.append(rest)
        elif kind == "plan":
            plan = _place(rest, found)
        elif kind == "level":
            number, _, place = rest.partition(" ")
            path = found.Rlocation(place)
            levels[int(number)] = Path(path) if path and os.path.isdir(path) else None
        else:
            raise Stale(f"{manifest}: an entry of no kind: {entry!r}")
    if line is None or plan is None:
        raise Stale(f"{manifest}: names no drawing's line or no plan of its subcells")
    block = line.read_text().splitlines()
    _held(block, outputs, "the block's drawing")
    lines = [block]
    for level in sorted(
        plan.glob("level_*"), key=lambda p: int(p.name[len("level_") :])
    ):
        number = int(level.name.removeprefix("level_"))
        defs = sorted(d.name for d in level.iterdir() if d.is_dir())
        if defs and number not in levels:
            raise Stale(
                f"level {number}: its plan holds {', '.join(defs)}, but the manifest "
                "names no lines of the level"
            )
        written = levels.get(number)
        for name in defs:
            if written is None:
                raise Stale(
                    f"level {number}: its plan holds {name}, but the level wrote no line "
                    "of its drawing"
                )
            drawn = written / name
            for file, what in (
                ("draw_line.txt", "line"),
                ("draw_outputs.txt", "words of its outputs"),
            ):
                if not (drawn / file).is_file():
                    raise Stale(
                        f"level {number}: its plan holds {name}, but the level wrote no "
                        f"{what} of its drawing"
                    )
            words = (drawn / "draw_line.txt").read_text().splitlines()
            wrote = (drawn / "draw_outputs.txt").read_text().splitlines()
            _held(words, wrote, f"the subcell {name}'s drawing")
            lines.append(words)
    return [mapped(words, found) for words in lines]
