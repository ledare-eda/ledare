"""Edit a picture's text without changing what it says: columns or lines
inserted or deleted across the whole picture.

An edit grows the runs and rails it cuts through and continues the band it is
in, and it refuses to change the picture's meaning: every run, via, label,
rail and band must be the same and touch the same things, only moved.
Positions count as the parser's messages do: lines from the first line below
the header, columns from the left edge, both from 1.
"""

from __future__ import annotations

import textwrap
from collections.abc import Callable
from dataclasses import dataclass
from typing import Literal

from ic.ledare.layout.routing.pictures import glyphs
from ic.ledare.layout.routing.pictures.expansion import annotation_owner, attachments
from ic.ledare.layout.routing.pictures.picture import (
    Cell,
    Picture,
    PictureError,
    Run,
    columns_kept,
    parse,
)
from ic.ledare.layout.routing.pictures.picture import spans as element_spans

Move = Callable[[Cell], Cell | None]
Operation = Literal["insert_columns", "delete_columns", "insert_lines", "delete_lines"]


@dataclass(frozen=True)
class Edited:
    """An edit's result: the picture's text in its kept form, and ``move``,
    where the edit put each cell (line, column) of the picture in its kept
    form, which edits work on, counted from 0 as ``Picture`` counts them, or
    None for a cell it deleted. The names that an expansion generates carry
    positions (``via.L8C46``), so ``move`` relates the expansions of the
    picture before and after the edit."""

    text: str
    move: Move


@dataclass(frozen=True)
class _Text:
    """A picture's lines as parse counts them, each line's comment, and its
    header: edits move the code, and comments stay with their lines."""

    lines: list[str]
    comments: list[str]
    header: str | None

    @staticmethod
    def of(text: str, picture: Picture) -> _Text:
        codes: list[str] = []
        comments: list[str] = []
        for line in textwrap.dedent(text).strip("\n").splitlines():
            code, mark, comment = line.partition("#")
            codes.append(code.rstrip())
            comments.append(mark + comment)
        if picture.header:
            return _Text(codes[1:], comments[1:], codes[0])
        return _Text(codes, comments, None)

    def joined(self) -> str:
        body = [
            f"{line}  {comment}" if comment else line
            for line, comment in zip(
                (line.rstrip() for line in self.lines), self.comments, strict=True
            )
        ]
        if self.header is not None:
            body.insert(0, self.header.rstrip())
        return "\n".join(body) + "\n"


def insert_columns(
    text: str,
    before: int | str,
    count: int = 1,
    *,
    horizontal: str = "m2",
    vertical: str = "m3",
) -> str:
    """``count`` columns inserted before column ``before``, a number or a name
    in the header. Runs and rails across the boundary grow. On a line where
    the boundary falls in a label, or between a label and what it touches,
    the columns go in before the label instead, which moves with what it
    touches: only words and spaces shift against the other lines."""
    return _insert_columns(text, before, count, horizontal, vertical).text


def _insert_columns(
    text: str, before: int | str, count: int, horizontal: str, vertical: str
) -> Edited:
    text, picture = _kept(text, horizontal, vertical)
    col = _column(picture, before)
    if col <= picture.margin:
        raise PictureError(f"column {col + 1} is in the margin of row names")
    source = _Text.of(text, picture)
    cuts = [_clear_of_words(picture, line, col) for line in range(len(source.lines))]
    lines = [
        row.ljust(cut)[:cut] + _across(picture, line, cut) * count + row[cut:]
        for line, (row, cut) in enumerate(zip(source.lines, cuts, strict=True))
    ]
    header = source.header
    if header is not None:
        header = header.ljust(col)[:col] + " " * count + header[col:]

    def move(cell: Cell) -> Cell:
        cut = cuts[cell[0]] if 0 <= cell[0] < len(cuts) else col
        return (cell[0], cell[1] + count if cell[1] >= cut else cell[1])

    edited = _Text(lines, source.comments, header)
    return _checked(picture, edited, move, horizontal, vertical)


def delete_columns(
    text: str,
    first: int | str,
    count: int = 1,
    *,
    horizontal: str = "m2",
    vertical: str = "m3",
) -> str:
    """Columns ``first`` to ``first + count - 1`` deleted, which only blanks
    and the middles of runs and rails may stand in."""
    return _delete_columns(text, first, count, horizontal, vertical).text


def _delete_columns(
    text: str, first: int | str, count: int, horizontal: str, vertical: str
) -> Edited:
    text, picture = _kept(text, horizontal, vertical)
    col = _column(picture, first)
    if col < picture.margin:
        raise PictureError(f"column {col + 1} is in the margin of row names")
    source = _Text.of(text, picture)
    lines = [row[:col] + row[col + count :] for row in source.lines]
    header = source.header
    if header is not None:
        if header[col : col + count].strip():
            raise PictureError("the header names one of those columns")
        header = header[:col] + header[col + count :]

    def move(cell: Cell) -> Cell | None:
        if col <= cell[1] < col + count:
            return None
        return (cell[0], cell[1] - count if cell[1] >= col + count else cell[1])

    edited = _Text(lines, source.comments, header)
    return _checked(picture, edited, move, horizontal, vertical)


def insert_lines(
    text: str,
    before: int,
    count: int = 1,
    *,
    horizontal: str = "m2",
    vertical: str = "m3",
) -> str:
    """``count`` lines inserted before line ``before``. Within a row's band
    they continue it, with its brackets; columns across the boundary grow."""
    return _insert_lines(text, before, count, horizontal, vertical).text


def _insert_lines(
    text: str, before: int, count: int, horizontal: str, vertical: str
) -> Edited:
    text, picture = _kept(text, horizontal, vertical)
    line = before - 1
    source = _Text.of(text, picture)
    if not 0 <= line < len(source.lines):
        raise PictureError(
            f"the picture has no line {before}; lines go in before a drawn line"
        )
    above, below = picture.band_of(line - 1), picture.band_of(line)
    width = max(len(row) for row in source.lines)
    new = [" "] * (width + 1)
    if above is not None and above == below:
        new[above.left], new[above.right] = "[", "]"
    for col in range(width):
        fill = _down(picture, line, col)
        if fill != " ":
            new[col] = fill
    blank = "".join(new).rstrip()
    lines = source.lines[:line] + [blank] * count + source.lines[line:]
    comments = source.comments[:line] + [""] * count + source.comments[line:]

    def move(cell: Cell) -> Cell:
        return (cell[0] + count if cell[0] >= line else cell[0], cell[1])

    edited = _Text(lines, comments, source.header)
    return _checked(picture, edited, move, horizontal, vertical)


def delete_lines(
    text: str,
    first: int,
    count: int = 1,
    *,
    horizontal: str = "m2",
    vertical: str = "m3",
) -> str:
    """Lines ``first`` to ``first + count - 1`` deleted, which only blanks,
    brackets and the middles of columns may stand in."""
    return _delete_lines(text, first, count, horizontal, vertical).text


def _delete_lines(
    text: str, first: int, count: int, horizontal: str, vertical: str
) -> Edited:
    text, picture = _kept(text, horizontal, vertical)
    line = first - 1
    source = _Text.of(text, picture)
    if not (0 <= line and line + count <= len(source.lines)):
        raise PictureError(f"the picture has no lines {first} to {first + count - 1}")
    lines = source.lines[:line] + source.lines[line + count :]
    comments = source.comments[:line] + source.comments[line + count :]

    def move(cell: Cell) -> Cell | None:
        if line <= cell[0] < line + count:
            return None
        return (cell[0] - count if cell[0] >= line + count else cell[0], cell[1])

    edited = _Text(lines, comments, source.header)
    return _checked(picture, edited, move, horizontal, vertical)


def edited(
    operation: Operation,
    text: str,
    at: int | str,
    count: int = 1,
    *,
    horizontal: str = "m2",
    vertical: str = "m3",
) -> Edited:
    """The edit that the function named ``operation`` makes at ``at``, with
    where it moved each cell of the picture."""
    if operation == "insert_columns":
        return _insert_columns(text, at, count, horizontal, vertical)
    if operation == "delete_columns":
        return _delete_columns(text, at, count, horizontal, vertical)
    if isinstance(at, str):
        raise PictureError("lines are counted by number")
    if operation == "insert_lines":
        return _insert_lines(text, at, count, horizontal, vertical)
    return _delete_lines(text, at, count, horizontal, vertical)


# Internals ----------------------------------------------------------------


def _kept(text: str, horizontal: str, vertical: str) -> tuple[str, Picture]:
    """The picture in its kept form, and its text, which an edit works on:
    so that the edited text is in its kept form too, and what the edit
    checks is what it returns."""
    kept = parse(text, horizontal=horizontal, vertical=vertical).formatted()
    return kept, parse(kept, horizontal=horizontal, vertical=vertical)


def _column(picture: Picture, at: int | str) -> int:
    if isinstance(at, str):
        return picture.column(at)
    return at - 1


def _clear_of_words(picture: Picture, line: int, col: int) -> int:
    """Where columns inserted before ``col`` go on ``line``: clear of any
    label the boundary falls in, with the gap to what it touches, on the side
    away from that, so that only words and spaces shift against the other
    lines; and before a rail's name and the rail beside it. A label with a
    stub left of the boundary keeps its place, so that it stays over its
    stub."""
    found = attachments(picture)
    stubs = {
        id(a.label): a.run.first[1]
        for a in found
        if a.run is not None and not a.run.horizontal and a.side in "ud"
    }
    # Each span is a stretch the boundary mustn't fall in, and where to move
    # the boundary to: its start, or past its end.
    spans: list[tuple[int, int, bool]] = []
    for label in picture.labels:
        if label.line != line:
            continue
        low, high = label.start, label.span[1]
        if label.kind == "rail":
            # The rail meets its name or the space beside it: grow the rail
            # itself, before the name.
            low, high = low - 2, high + 2
        spans.append((low, high, stubs.get(id(label), col) < col))
        owner = annotation_owner(picture, label) if label.kind == "port" else None
        if owner is not None:
            spans.append((owner.start, label.end, False))
    for a in found:
        if a.label.line != line or a.side not in "lr":
            continue
        if a.node is not None:
            reach = a.node[1]
        elif a.run is not None:
            reach = (a.run.first if a.side == "r" else a.run.last)[1]
        else:
            continue
        if a.side == "r":
            spans.append((a.label.start, reach, False))
        else:
            # A via with a column through it, or a column beside a port,
            # can't shift against the lines above and below: the label moves
            # past it instead.
            node = picture.nodes.get(a.node) if a.node is not None else None
            column = a.run is not None and not a.run.horizontal
            anchored = column or (
                node is not None and bool(set(node.arms) & {"u", "d"})
            )
            spans.append((reach, a.label.span[1], anchored))
    for _ in range(len(spans) + 1):
        inside = [(low, high, past) for low, high, past in spans if low < col <= high]
        if not inside:
            break
        low, high, past = inside[0]
        col = high + 1 if past else low
    return col


def _across(picture: Picture, line: int, col: int) -> str:
    """What fills an inserted column on ``line``: the run or rail crossing
    from column ``col - 1`` to ``col``, else a blank."""
    left, right = (line, col - 1), (line, col)
    for run in picture.runs:
        if run.horizontal and _spans(run.cells, run.start, run.end, left, right):
            return glyphs.HORIZONTAL_GLYPH[run.layer]
    rail = picture.rails
    if (left in rail and (right in rail or right in picture.nodes)) or (
        right in rail and left in picture.nodes
    ):
        return glyphs.RAIL
    return " "


def _down(picture: Picture, line: int, col: int) -> str:
    """What fills an inserted line in column ``col``: the run crossing from
    line ``line - 1`` to ``line``, else a blank."""
    above, below = (line - 1, col), (line, col)
    for run in picture.runs:
        if run.horizontal:
            continue
        # A run grows across the boundary, and so does a free end that meets
        # it: a stub keeps reaching its label, a column the picture's edge.
        free = (run.start is None and run.first == below) or (
            run.end is None and run.last == above
        )
        if free or _spans(run.cells, run.start, run.end, above, below):
            return glyphs.VERTICAL_GLYPH[run.layer]
    return " "


def _spans(
    cells: tuple[Cell, ...], start: Cell | None, end: Cell | None, a: Cell, b: Cell
) -> bool:
    return (a in cells or a == start) and (b in cells or b == end)


def _checked(
    before: Picture, edited: _Text, move: Move, horizontal: str, vertical: str
) -> Edited:
    text = edited.joined()
    try:
        after = parse(text, horizontal=horizontal, vertical=vertical)
    except PictureError as error:
        raise PictureError(f"after that edit: {error}") from error
    # The edit returns the text it checks: the formatter, which could move
    # a label, leaves the edited kept form as it is.
    if (
        after.formatted() != text
        or _meaning(before, move) != _meaning(after, lambda cell: cell)
        or not _order_kept(before, move)
    ):
        raise PictureError(
            "that edit would change what the picture says; make it by hand"
        )
    return Edited(text, move)


def _order_kept(picture: Picture, move: Move) -> bool:
    """Whether ``move`` keeps what the expansion reads across lines: which
    elements' columns overlap, which decides what faces what from one line
    to another, and the left-to-right order of one bundle's labels, which
    hands out its contacts (picture.columns_kept)."""
    moved = []
    for span in element_spans(picture):
        a, b = move((span.line, span.first)), move((span.line, span.last))
        if a is not None and b is not None:
            moved.append((span, (a[1], b[1])))
    return columns_kept(moved)


def _meaning(picture: Picture, move: Move) -> object:
    """What the picture says, its positions moved: runs and what they end at,
    vias and bends, labels and what each touches, rails, bands and names."""

    def at(cell: Cell | None) -> Cell | None:
        return None if cell is None else move(cell)

    # A run is what it joins: the vias or bends at its ends, else the label
    # it ends at, else (at the picture's edge) its end cell.
    found = attachments(picture)
    ends: dict[tuple[int, str], object] = {}
    for a in found:
        if a.run is None:
            continue
        if a.run.horizontal and a.side in "rl":
            end = "first" if a.side == "r" else "last"
        elif not a.run.horizontal and a.side in "du":
            end = "first" if a.side == "d" else "last"
        else:
            continue
        ends[(a.run.index, end)] = ("label", at((a.label.line, a.label.start)))

    def joined(run: Run, end: str) -> object:
        node = run.start if end == "first" else run.end
        if node is not None:
            return at(node)
        cell = run.first if end == "first" else run.last
        return ends.get((run.index, end), at(cell))

    runs = frozenset(
        (r.horizontal, r.layer, joined(r, "first"), joined(r, "last"))
        for r in picture.runs
    )
    nodes = frozenset(
        (at(cell), node.via, tuple(sorted(node.arms.items())), node.stacked)
        for cell, node in picture.nodes.items()
    )
    touching = frozenset(
        (
            a.label.text,
            at((a.label.line, a.label.start)),
            a.side,
            a.run and (joined(a.run, "first"), joined(a.run, "last")),
            at(a.node),
        )
        for a in found
    )
    owners = frozenset(
        (at((lb.line, lb.start)), owner and at((owner.line, owner.start)))
        for lb in picture.labels
        if lb.kind == "port"
        for owner in [annotation_owner(picture, lb)]
    )
    words = frozenset(
        (lb.text, lb.kind, lb.arrow, lb.diode, at((lb.line, lb.start)))
        for lb in picture.labels
    )
    rails = frozenset(
        (at(cell), net)
        for cell, net in picture.rails.items()
        if (cell[0], cell[1] - 1) not in picture.rails
        or (cell[0], cell[1] + 1) not in picture.rails
    )
    landings = frozenset(
        (at(cell), side)
        for cell in picture.nodes
        for side, step in (("l", -1), ("r", 1))
        if (cell[0], cell[1] + step) in picture.rails
    )
    bands = frozenset(
        (b.name, at((b.lines[0], b.left)), at((b.lines[-1], b.right)))
        for b in picture.bands
    )
    # The header is above every line, and moves as the whole picture does.
    names = frozenset((at((-1, col)), name) for col, name in picture.header.items())
    lines = frozenset(
        (at((line, 0)), name) for line, name in picture.line_names.items()
    )
    return (runs, nodes, touching, owners, words, rails, landings, bands, names, lines)
