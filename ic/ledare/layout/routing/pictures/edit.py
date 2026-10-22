"""Read and edit the routing pictures in a block's Python source.

Usage, from the workspace (paths are relative to it):
    bazel run //ic/ledare/layout/routing/pictures:edit -- check FILE...
    bazel run //ic/ledare/layout/routing/pictures:edit -- ruler FILE [NAME] [FIRST-LAST]
    bazel run //ic/ledare/layout/routing/pictures:edit -- COMMAND FILE NAME AT [COUNT]

COMMAND is insert-columns, delete-columns, insert-lines or delete-lines. NAME
is the picture's constant; ruler may leave it out where FILE has one picture.
AT is a line or column number, counted as the ruler counts, or for columns a
name in the header. An edit refuses to change what the picture says, and
writes the picture back in its kept form.
"""

from __future__ import annotations

import os
import sys
from collections.abc import Sequence
from pathlib import Path

from ic.ledare.layout.routing.pictures import editing
from ic.ledare.layout.routing.pictures.picture import PictureError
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
        column: int | str = int(at) if at.isdigit() else at
        return edit_columns(picture.text, column, count, **layers)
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
            window = [a for a in rest if "-" in a]
            names = [a for a in rest if "-" not in a]
            picture = _picture(found, names[0] if names else None, file)
            columns = None
            if window:
                first, _, last = window[0].partition("-")
                columns = (int(first), int(last))
            print(picture.parsed().ruled(columns), end="")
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
