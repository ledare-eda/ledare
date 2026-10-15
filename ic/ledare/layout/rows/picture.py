"""The picture: its lines, as `parse` reads them, and the devices that its
symmetric lines mirror (`images`); and `RowsError`, which every stage
raises for a picture that can't be laid out.

A picture is read from the top down, as it is written, and a `Line` keeps
its line number for errors. Everything after `parse` (from `planning` on)
works with the rows bottom up, the reverse of the picture's order, but
still names a row by its line in its errors.
"""

from __future__ import annotations

from collections.abc import Sequence
from dataclasses import dataclass


class RowsError(ValueError):
    """The picture can't be laid out as drawn."""


@dataclass(frozen=True)
class Line:
    """A row of the picture: `left` and, for a symmetric row, `right`
    names; or a tap row's net."""

    number: int
    left: tuple[str, ...] = ()
    right: tuple[str, ...] | None = None
    tap: str = ""


def parse(picture: str) -> list[Line]:
    """The rows of `picture`, from the top down."""
    lines: list[Line] = []
    for number, text in enumerate(picture.splitlines(), start=1):
        text = text.split("#", 1)[0].strip()
        if not text:
            continue
        words = text.split()
        if words[0] == "tap":
            if len(words) != 2:
                raise RowsError(f"line {number}: a tap row is `tap <net>`")
            lines.append(Line(number, tap=words[1]))
            continue
        if words.count("|") > 1:
            raise RowsError(f"line {number}: a row has at most one `|`")
        if "|" in words:
            axis = words.index("|")
            left, right = tuple(words[:axis]), tuple(words[axis + 1 :])
            if len(left) != len(right):
                raise RowsError(
                    f"line {number}: the two sides of `|` must have as many "
                    f"names ({len(left)} and {len(right)})"
                )
            if not left:
                raise RowsError(f"line {number}: a row needs transistors")
            lines.append(Line(number, left, right))
        else:
            lines.append(Line(number, tuple(words)))
    if not lines:
        raise RowsError("the picture has no rows")
    return lines


def images(lines: Sequence[Line]) -> dict[str, tuple[str, int]]:
    """Each device in a symmetric row, its mirror image under the axis (the
    device itself if it is on the axis), and the number of the first line
    that mirrors it."""
    found: dict[str, tuple[str, int]] = {}
    for line in lines:
        if line.right is None:
            continue
        for a, b in zip(line.left, reversed(line.right)):
            for x, y in ((a, b), (b, a)):
                known, _ = found.setdefault(x, (y, line.number))
                if known != y:
                    raise RowsError(
                        f"line {line.number}: {x} is mirrored to both {known} and {y}"
                    )
    return found
