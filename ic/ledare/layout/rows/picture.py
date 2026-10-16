"""The picture, the tests' notation for rows: its lines, as `parse` reads
them. Its errors are `RowsError`s (from `plan`), as every stage's are.

A picture is a line per row, from the top down, `tap <net>` for a row of
taps and "#" before a comment; blocks write items instead (`plan.rows_of`).
It is read from the top down, as it is written, and a `Line` keeps its
line number for errors. `generating.picture_rows` makes each line a row of
a partial plan, with the line as its source ("line 4"), and every stage
after it names a row by its source in its errors.
"""

from __future__ import annotations

from dataclasses import dataclass

from ic.ledare.layout.rows.plan import RowsError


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
