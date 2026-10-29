"""Read and edit the routing pictures in a block's Python source.

Usage, from the workspace (paths are relative to it):
    bazel run //ic/ledare/layout/routing/pictures:edit -- check FILE...
    bazel run //ic/ledare/layout/routing/pictures:edit -- ruler FILE [NAME...] [--over TOP]... [FIRST-LAST]
    bazel run //ic/ledare/layout/routing/pictures:edit -- COMMAND FILE NAME AT [COUNT]
    bazel run //ic/ledare/layout/routing/pictures:edit -- move-column FILE NAME COLUMN BEFORE
    bazel run //ic/ledare/layout/routing/pictures:edit -- swap-columns FILE NAME A B

COMMAND is insert-columns, delete-columns, insert-lines or delete-lines. NAME
is the picture's constant; ruler may leave it out where FILE has one picture.
AT is a line or column number, counted as the ruler counts, or for columns a
name in the header. An edit refuses to change what the picture says, and
writes the picture back in its kept form.

move-column moves COLUMN to stand just before BEFORE, and swap-columns swaps
A and B; each is a column number or a name in the header. What stands in a
column moves with it: its vertical runs, vias, bends, edge arrows and header
name, and the labels that touch only it, such as a port beside it. Runs that
end at it lengthen or shorten; runs that cross it keep crossing it. Only its
order against what it passes may change: anything else is refused, saying
why. A column past the picture's end holds nothing: moving it in inserts a
column, as insert-columns does.
Edit one picture at a time: where it is stacked with others or under an
overlay, make the same edit in each, then run check and the block's tests.

ruler stacks several NAMEs, and with --over draws the picture TOP over them,
as overlay() does: TOP's lines stand under the lines they draw on, marked by
its layer, and what it covers without connecting follows the picture. Each
--over draws another TOP over those before it, in the order given, as
overlay(overlay(below, first), second) does.
"""

from __future__ import annotations

import os
import re
import sys
from collections.abc import Sequence
from pathlib import Path

from ic.ledare.layout.routing.pictures import editing
from ic.ledare.layout.routing.pictures.picture import (
    PictureError,
    overlay,
    parse,
    stack,
)
from ic.ledare.layout.routing.pictures.sources import Source, pictures, rewritten


def _path(name: str) -> Path:
    path = Path(name)
    workspace = os.environ.get("BUILD_WORKSPACE_DIRECTORY")
    return path if path.is_absolute() or not workspace else Path(workspace) / path


def _picture(found: Sequence[Source], name: str | None, file: str) -> Source:
    if name is None:
        if len(found) != 1:
            names = ", ".join(p.name for p in found) or "none"
            raise PictureError(f"{file} has these pictures: {names}; name one")
        return found[0]
    for picture in found:
        if picture.name == name:
            return picture
    raise PictureError(f"{file} has no picture {name}")


def _check(files: Sequence[str]) -> int:
    status = 0
    for file in files:
        for picture in pictures(_path(file).read_text()):
            try:
                kept = picture.kept
            except PictureError as error:
                print(f"{file}: {picture.name}: {error}")
                status = 1
                continue
            state = "kept" if kept else "not kept; run bazel run //:format"
            print(f"{file}: {picture.name}: reads, {state}")
    return status


def _column(at: str) -> int | str:
    return int(at) if at.isdigit() else at


def _ruler(found: Sequence[Source], file: str, rest: Sequence[str]) -> int:
    """Print the pictures that ``rest`` names, stacked, with each ``--over
    TOP`` drawn over them in order, with a ruler; then, with an overlay,
    what it covers."""
    names: list[str] = []
    window: list[str] = []
    tops: list[str] = []
    args = iter(rest)
    for arg in args:
        if arg == "--over":
            tops.append(next(args, "-"))
        elif re.fullmatch(r"\d+-\d+", arg):
            window.append(arg)
        else:
            names.append(arg)
    if len(window) > 1 or any(a.startswith("-") for a in tops + names):
        print(__doc__, file=sys.stderr)
        return 2
    over = [_picture(found, top, file) for top in tops]
    below = [_picture(found, name, file) for name in names] or [
        _picture(found, None, file)
    ]
    layers = {(p.horizontal, p.vertical) for p in below}
    if len(layers) > 1:
        raise PictureError(
            f"{', '.join(names)} are parsed with different layer defaults, so "
            "they aren't stacked"
        )
    picture = (
        below[0].parsed()
        if len(below) == 1
        else parse(
            stack(*(p.text for p in below)),
            horizontal=below[0].horizontal,
            vertical=below[0].vertical,
        )
    )
    for top in over:
        picture = overlay(picture, top.parsed())
    columns = None
    if window:
        first, _, last = window[0].partition("-")
        columns = (int(first), int(last))
    print(picture.ruled(columns), end="")
    for line in picture.covering():
        print(line)
    return 0


def _edit(command: str, picture: Source, at: str, count: int) -> str:
    layers = {"horizontal": picture.horizontal, "vertical": picture.vertical}
    if command in ("insert-lines", "delete-lines"):
        if not at.isdigit():
            raise PictureError("lines are counted by number")
        edit_lines = (
            editing.insert_lines if command == "insert-lines" else editing.delete_lines
        )
        return edit_lines(picture.text, int(at), count, **layers)
    if command in ("insert-columns", "delete-columns"):
        edit_columns = (
            editing.insert_columns
            if command == "insert-columns"
            else editing.delete_columns
        )
        return edit_columns(picture.text, _column(at), count, **layers)
    raise PictureError(f"unknown command {command}")


def main(argv: Sequence[str]) -> int:
    if len(argv) < 2:
        print(__doc__, file=sys.stderr)
        return 2
    command, file, rest = argv[0], argv[1], list(argv[2:])
    try:
        if command == "check":
            return _check([file, *rest])
        source = _path(file).read_text()
        found = pictures(source)
        if command == "ruler":
            return _ruler(found, file, rest)
        if command in ("move-column", "swap-columns"):
            if len(rest) != 3:
                print(__doc__, file=sys.stderr)
                return 2
            picture = _picture(found, rest[0], file)
            columns = (picture.text, _column(rest[1]), _column(rest[2]))
            layers = {"horizontal": picture.horizontal, "vertical": picture.vertical}
            if command == "move-column":
                text = editing.move_column(*columns, **layers)
                done = f"{command} {rest[1]} before {rest[2]}"
            else:
                text = editing.swap_columns(*columns, **layers)
                done = f"{command} {rest[1]} and {rest[2]}"
            _path(file).write_text(rewritten(source, {picture.name: text}))
            print(f"{file}: {picture.name}: {done}")
            return 0
        if len(rest) < 2:
            print(__doc__, file=sys.stderr)
            return 2
        picture = _picture(found, rest[0], file)
        count = int(rest[2]) if len(rest) > 2 else 1
        text = _edit(command, picture, rest[1], count)
        _path(file).write_text(rewritten(source, {picture.name: text}))
        print(f"{file}: {picture.name}: {command} at {rest[1]}, {count}")
        return 0
    except PictureError as error:
        print(f"{file}: {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
