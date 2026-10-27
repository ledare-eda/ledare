"""Edit a picture's text without changing what it says: columns or lines
inserted or deleted across the whole picture, and columns moved or swapped.

An insertion or a deletion grows the runs and rails it cuts through and
continues the band it is in, and it refuses to change the picture's meaning:
every run, via, label, rail and band must be the same and touch the same
things, only moved. A move or a swap of columns may also change where the
moved columns stand, left to right, against what they pass, and nothing else
(see ``move_column``). Positions count as the parser's messages do: lines
from the first line below the header, columns from the left edge, both
from 1.
"""

from __future__ import annotations

import functools
import textwrap
from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass, field, replace
from typing import Literal

from ic.ledare.layout.routing.pictures import glyphs
from ic.ledare.layout.routing.pictures.expansion import annotation_owner, attachments
from ic.ledare.layout.routing.pictures.picture import (
    Band,
    Cell,
    Label,
    Picture,
    PictureError,
    Run,
    Span,
    columns_changed,
    element_spans,
    node_kind,
    parse,
)

Move = Callable[[Cell], Cell | None]
Operation = Literal[
    "insert_columns",
    "delete_columns",
    "insert_lines",
    "delete_lines",
    "move_column",
    "swap_columns",
]


@dataclass(frozen=True)
class Edited:
    """An edit's result: the picture's text in its kept form, the ``picture``
    that it parses to, and ``move``, where the edit put each cell (line,
    column) of the picture in its kept form, which edits work on, counted
    from 0 as ``Picture`` counts them, or None for a cell it deleted. An
    expansion names what a label doesn't draw after the columns and lines it
    is drawn in, whose header and margin names stay with them, but a column
    or a line without a name by its distance from one that has
    (``via.N+3.high``) or by its number (``via.C29.L14``), so ``move``
    relates the expansions of the picture before and after the edit.

    A move or a swap of columns also gives ``shift``, where it put each cell
    had nothing gone along with a column (a moved column's own cells stay),
    and, counted before the edit, the ``columns`` it moved and those it
    ``passed``: whose order against something that went along with a column
    changed. For the other edits, ``shift`` is ``move`` and no column is
    moved or passed."""

    text: str
    picture: Picture = field(repr=False, compare=False)
    move: Move
    shift: Move | None = None
    columns: frozenset[int] = frozenset()
    passed: frozenset[int] = frozenset()

    def shifted(self, cell: Cell) -> Cell | None:
        return (self.shift or self.move)(cell)


@dataclass(frozen=True)
class _Text:
    """A picture's lines as parse counts them, each line's comment, and its
    header and the header's comment: edits move the code, and comments stay
    with their lines."""

    lines: list[str]
    comments: list[str]
    header: str | None
    header_comment: str = ""

    @staticmethod
    def of(text: str, picture: Picture) -> _Text:
        codes: list[str] = []
        comments: list[str] = []
        for line in textwrap.dedent(text).strip("\n").splitlines():
            code, mark, comment = line.partition("#")
            codes.append(code.rstrip())
            comments.append(mark + comment)
        if picture.header:
            return _Text(codes[1:], comments[1:], codes[0], comments[0])
        return _Text(codes, comments, None)

    def joined(self) -> str:
        body = [
            f"{line}  {comment}" if comment else line
            for line, comment in zip(
                (line.rstrip() for line in self.lines), self.comments, strict=True
            )
        ]
        if self.header is not None:
            header = self.header.rstrip()
            comment = self.header_comment
            body.insert(0, f"{header}  {comment}" if comment else header)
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
    on = _on_rails(picture)
    lines = [
        row.ljust(cut)[:cut] + _across(picture, on, line, cut) * count + row[cut:]
        for line, (row, cut) in enumerate(zip(source.lines, cuts, strict=True))
    ]
    header = source.header
    if header is not None:
        header = header.ljust(col)[:col] + " " * count + header[col:]

    def move(cell: Cell) -> Cell:
        cut = cuts[cell[0]] if 0 <= cell[0] < len(cuts) else col
        return (cell[0], cell[1] + count if cell[1] >= cut else cell[1])

    edited = replace(source, lines=lines, header=header)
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

    edited = replace(source, lines=lines, header=header)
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
    # An arrow at the top edge ends its run there: a line above it would
    # leave it inside its run.
    for cell, side in sorted(picture.edges.items()):
        if side == "top" and cell[0] == line:
            raise PictureError(
                f"{_where(cell)}: {glyphs.EDGE_GLYPH[side]} ends its run at the "
                "picture's top edge; insert lines below it"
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

    edited = replace(source, lines=lines, comments=comments)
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

    edited = replace(source, lines=lines, comments=comments)
    return _checked(picture, edited, move, horizontal, vertical)


def move_column(
    text: str,
    column: int | str,
    before: int | str,
    *,
    horizontal: str = "m2",
    vertical: str = "m3",
) -> str:
    """Column ``column`` moved to stand just before column ``before``, each a
    number or a name in the header; the columns between shift one place
    towards where it was. A column past the picture's end holds nothing:
    moving it in inserts a column, as ``insert_columns`` does.

    What stands in the column moves with it: its vertical runs, its vias and
    bends, the crossings of its runs, its edge arrows (↑ ↓), its runs' ends
    at nothing (◦), and its header name. A label that touches only the
    column goes along at the same distance: a port beside it, a label at one
    of its vias, a label at the end of one of its runs. Runs that end at one
    of its vias or bends lengthen or shorten to reach it, keeping an arrow
    (← →) or an end at nothing at their other end, crossing or no longer
    crossing the columns they pass; runs that it crosses keep crossing it.
    Everything else stays among the columns that don't move.

    A column across a rail, and a via landing on one, move along it.

    So the picture says what it said, but for the order of the moved column,
    and what went along with it, against what it passed. Anything else is
    refused, saying why: the column crossing a run or a rail it doesn't
    cross now, or no longer crossing one (it would pass a via or a bend on
    that run, or its end); a via or a bend landing on a run, which would
    split it; a run that would reach a via, a label, a rail or another run;
    a via passing the other end of a run it ends; a label that touches the
    column and something else, or that would land on something or next to
    another word; a via coming within a blank of a label, or the column
    right beside a port, which would then touch it or stand between two
    columns; the column or a label entering or leaving a row through its
    bracket, or the column crossing a run right beside a bracket, where the
    run would read as ending; a label coming before or after another of its
    bundle that it came after or before, ties going to the earlier line,
    which would hand out the bundle's contacts in another order; on a line
    where the column holds nothing, a label or a bracket standing in it, or
    two words joined or one split where it comes out or goes in; and header
    names standing together.
    """
    return _move_column(text, column, before, horizontal, vertical).text


def swap_columns(
    text: str,
    a: int | str,
    b: int | str,
    *,
    horizontal: str = "m2",
    vertical: str = "m3",
) -> str:
    """Columns ``a`` and ``b`` swapped, each a number or a name in the
    header: what stands in each, and what goes along with it, moves to the
    other's place, as ``move_column`` moves one, and the columns between
    stay. Each column passes the other: the runs that end at one may come to
    cross the other, or stop crossing it."""
    return _swap_columns(text, a, b, horizontal, vertical).text


def _move_column(
    text: str, column: int | str, before: int | str, horizontal: str, vertical: str
) -> Edited:
    _, picture = _kept(text, horizontal, vertical)
    col, to = _column(picture, column), _column(picture, before)
    _check_column(picture, col)
    if to <= picture.margin:
        raise PictureError(f"column {to + 1} is in the margin of row names")
    if to in (col, col + 1):
        raise PictureError(f"column {col + 1} already stands before column {to + 1}")
    if col >= picture.width:
        return _insert_columns(text, to + 1, 1, horizontal, vertical)
    new = to - 1 if to > col else to

    def shift(x: int) -> int:
        if col < x < to:
            return x - 1
        if to <= x < col:
            return x + 1
        return x

    return _Rearranging(
        picture, {col: new}, shift, (col, new, to), horizontal, vertical
    ).edited()


def _swap_columns(
    text: str, a: int | str, b: int | str, horizontal: str, vertical: str
) -> Edited:
    _, picture = _kept(text, horizontal, vertical)
    x, y = _column(picture, a), _column(picture, b)
    for col in (x, y):
        _check_column(picture, col)
    if x == y:
        raise PictureError(f"column {x + 1} can't be swapped with itself")
    return _Rearranging(
        picture, {x: y, y: x}, lambda col: col, None, horizontal, vertical
    ).edited()


def edited(
    operation: Operation,
    text: str,
    at: int | str,
    count: int = 1,
    *,
    to: int | str | None = None,
    horizontal: str = "m2",
    vertical: str = "m3",
) -> Edited:
    """The edit that the function named ``operation`` makes at ``at``, with
    where it moved each cell of the picture. A move or a swap of columns
    takes the other column as ``to``, and no ``count``."""
    if operation in ("move_column", "swap_columns"):
        if to is None:
            raise PictureError(f"{operation} needs a second column")
        if operation == "move_column":
            return _move_column(text, at, to, horizontal, vertical)
        return _swap_columns(text, at, to, horizontal, vertical)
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


@functools.lru_cache(maxsize=8)
def _kept(text: str, horizontal: str, vertical: str) -> tuple[str, Picture]:
    """The picture in its kept form, and its text, which an edit works on:
    so that the edited text is in its kept form too, and what the edit
    checks is what it returns. Cached for the many edits that a test may
    try on one picture, each of which would parse it twice."""
    kept = parse(text, horizontal=horizontal, vertical=vertical).formatted()
    return kept, parse(kept, horizontal=horizontal, vertical=vertical)


def _column(picture: Picture, at: int | str) -> int:
    if isinstance(at, str):
        return picture.column(at)
    return at - 1


def _check_column(picture: Picture, col: int) -> None:
    """That ``col`` is a column of the picture that may move: anywhere right
    of the margin, past the picture's end too, where it holds nothing."""
    if col < picture.margin:
        raise PictureError(f"column {col + 1} is in the margin of row names")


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


def _on_rails(picture: Picture) -> frozenset[Cell]:
    """The cells that may stand on a rail: the vias, which land on it, the
    columns' cells, which cross it, and the rows' brackets, which a rail
    drawn beyond them goes on through."""
    return (
        frozenset(picture.nodes)
        | {cell for run in picture.runs if not run.horizontal for cell in run.cells}
        | {
            (line, col)
            for band in picture.bands
            for line in band.lines
            for col in (band.left, band.right)
        }
    )


def _reaches_rail(picture: Picture, on: frozenset[Cell], cell: Cell, step: int) -> bool:
    """Whether a rail goes on from ``cell`` along its line, a column at a
    time in direction ``step``: the cell is rail, or the vias, columns and
    brackets on the rail there lead to rail."""
    while cell in on:
        cell = (cell[0], cell[1] + step)
    return cell in picture.rails


def _across(picture: Picture, on: frozenset[Cell], line: int, col: int) -> str:
    """What fills an inserted column on ``line``: the run or rail crossing
    from column ``col - 1`` to ``col``, else a blank. A rail goes on where it
    lies to both sides, past the vias, columns and brackets on it (``on``),
    and up to a via landing on its end; not to a column beside its end."""
    left, right = (line, col - 1), (line, col)
    for run in picture.runs:
        if run.horizontal and _spans(run.cells, run.start, run.end, left, right):
            return glyphs.HORIZONTAL_GLYPH[run.layer]
    rail, nodes = picture.rails, picture.nodes
    through = _reaches_rail(picture, on, left, -1) and _reaches_rail(
        picture, on, right, 1
    )
    if (
        through
        or (left in rail and right in nodes)
        or (right in rail and left in nodes)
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
        # An end at nothing stays its run's last cell.
        free = (
            run.start is None and run.first == below and below not in picture.ends
        ) or (run.end is None and run.last == above and above not in picture.ends)
        if free or _spans(run.cells, run.start, run.end, above, below):
            return glyphs.VERTICAL_GLYPH[run.layer]
    return " "


def _spans(
    cells: tuple[Cell, ...], start: Cell | None, end: Cell | None, a: Cell, b: Cell
) -> bool:
    return (a in cells or a == start) and (b in cells or b == end)


_Element = tuple[str, object]
# The moved columns an element went along with, and those that passed it.
_Role = Callable[[_Element, int, int], tuple[frozenset[int], frozenset[int]]]


def _where(cell: Cell) -> str:
    return f"line {cell[0] + 1}, column {cell[1] + 1}"


def _crossing(vertical: str, horizontal: str) -> str:
    """How the kept form draws a vertical run on one layer across a
    horizontal one on another: both lines where box drawing has a glyph for
    the pair, else the upper one's line."""
    families = (glyphs.FAMILY[vertical], glyphs.FAMILY[horizontal])
    glyph = glyphs.CROSSING_GLYPH.get(families)
    if glyph is not None:
        return glyph
    if glyphs.layer_index(vertical) > glyphs.layer_index(horizontal):
        return glyphs.VERTICAL_GLYPH[vertical]
    return glyphs.HORIZONTAL_GLYPH[horizontal]


class _Rearranging:
    """Columns moved to new places on every line: ``targets`` maps each moved
    column to its new one. What stands in a moved column goes there, with the
    labels that touch only it; the runs that end at its vias and bends
    stretch to reach them; everything else keeps its place among the columns
    that don't move, at ``shift`` of its column. A move also takes out the
    column (``moving``: its column, its new column, and the column it goes
    before) and puts it in where it goes; a swap moves nothing else."""

    def __init__(
        self,
        picture: Picture,
        targets: Mapping[int, int],
        shift: Callable[[int], int],
        moving: tuple[int, int, int] | None,
        horizontal: str,
        vertical: str,
    ) -> None:
        p = picture
        self.picture = picture
        self.targets = dict(targets)
        self.shift = shift
        self.moving = moving
        self.horizontal = horizontal
        self.vertical = vertical
        self.source = _Text.of(p.formatted(), p)
        self.on_rails = _on_rails(p)
        self.h_run = {c: r for r in p.runs if r.horizontal for c in r.cells}
        self.v_run = {c: r for r in p.runs if not r.horizontal for c in r.cells}
        self.words = {
            (lb.line, col): lb
            for lb in p.labels
            for col in range(lb.start, lb.span[1] + 1)
        }
        self.brackets: dict[Cell, Band] = {
            (line, col): band
            for band in p.bands
            for line in band.lines
            for col in (band.left, band.right)
        }
        # What stands in each moved column, by cell, and its new column.
        self.content = {
            (line, col): target
            for line in range(len(p.lines))
            for col, target in self.targets.items()
            if (line, col) in p.nodes or (line, col) in self.v_run
        }
        # The runs that end at a moved via or bend, which stretch to reach it.
        self.stretched = {
            r.index: r
            for r in p.runs
            if r.horizontal and (r.start in self.content or r.end in self.content)
        }
        self.attached = attachments(p)
        self.going = self._going()
        self.along = {
            (label.line, col): offset
            for label, offset, _ in self.going
            for col in range(label.start, label.span[1] + 1)
        }
        texts = [*self.source.lines, self.source.header or ""]
        width = max(len(line) for line in texts)
        # Room for what moves, and the labels that go along with it, past
        # the picture's end.
        reach = [label.span[1] + offset for label, offset, _ in self.going]
        self.width = 2 + max(
            width, *targets, *targets.values(), *reach, moving[2] if moving else 0
        )
        # Which column of the picture stands at each column after the edit:
        # None where a move puts its column in.
        self.order: list[int | None] = list(range(self.width))
        if moving is not None:
            self.order = [None] * self.width
            for col in range(self.width):
                if col != moving[0]:
                    self.order[shift(col)] = col
        # The cells, after the edit, that a moved column or label took.
        self.placed: dict[Cell, tuple[str, str]] = {}
        # The layer of each moved column's cell, which a stretched run may
        # cross.
        self.crossing: dict[Cell, str] = {}

    def _going(self) -> list[tuple[Label, int, int]]:
        """The labels that go along with a moved column: each with how far it
        goes and the column it goes with."""
        p = self.picture
        ties: dict[int, tuple[Label, set[int | None]]] = {}
        for a in self.attached:
            column: int | None = None
            if a.node is not None and a.node in self.content:
                column = a.node[1]
            elif (
                a.run is not None
                and not a.run.horizontal
                and a.run.first in self.content
            ):
                column = a.run.first[1]
            ties.setdefault(id(a.label), (a.label, set()))[1].add(column)
        going: dict[int, tuple[Label, int, int]] = {}
        for label, columns in ties.values():
            moved = sorted(c for c in columns if c is not None)
            if not moved:
                continue
            where = _where((label.line, label.start))
            if None in columns:
                raise PictureError(
                    f"{where}: {label.text} touches column {moved[0] + 1} and "
                    "something that stays, so it can't go along with the column"
                )
            if len(moved) > 1:
                raise PictureError(
                    f"{where}: {label.text} touches columns {moved[0] + 1} and "
                    f"{moved[1] + 1}, which move apart"
                )
            going[id(label)] = (label, self.targets[moved[0]] - moved[0], moved[0])
        # A port after an annotation that goes along goes with it.
        for label in p.labels:
            owner = annotation_owner(p, label) if label.kind == "port" else None
            if owner is not None and id(owner) in going and id(label) not in going:
                _, offset, column = going[id(owner)]
                going[id(label)] = (label, offset, column)
        return list(going.values())

    # What each cell holds -------------------------------------------------

    def _source(self, cell: Cell) -> str:
        line = self.source.lines[cell[0]]
        return line[cell[1]] if 0 <= cell[1] < len(line) else " "

    def _word(self, cell: Cell) -> Label | None:
        """The label a cell is in, unless it goes along with a column."""
        word = self.words.get(cell)
        return None if word is None or cell in self.along else word

    def _on_rail(self, cell: Cell) -> bool:
        """Whether a via or a column's cell stands on a rail: the rail goes
        on to both sides, past the vias, columns and brackets beside it."""
        line, col = cell
        p, on = self.picture, self.on_rails
        return _reaches_rail(p, on, (line, col - 1), -1) and _reaches_rail(
            p, on, (line, col + 1), 1
        )

    def _lifted(self, cell: Cell) -> bool:
        run = self.h_run.get(cell)
        stretched = run is not None and run.index in self.stretched
        return cell in self.content or cell in self.along or stretched

    def kind(self, cell: Cell) -> tuple[str, int]:
        """What a cell of the picture holds once what moves is taken out: a
        blank, a run or a column by its index, a crossing by its horizontal
        run's, a node, a bracket, a word or a rail."""
        p = self.picture
        h = self.h_run.get(cell)
        if h is not None and h.index in self.stretched:
            h = None
        if cell in self.content:
            # Under a moved column: the run it crosses, or the rail its via
            # lands on.
            if h is not None:
                return ("run", h.index)
            return ("rail", -1) if self._on_rail(cell) else ("blank", -1)
        if cell in self.along:
            return ("blank", -1)
        if cell in self.brackets:
            return ("bracket", -1)
        if cell in self.words:
            return ("word", -1)
        if cell in p.nodes:
            return ("node", -1)
        if cell in p.rails:
            return ("rail", -1)
        v = self.v_run.get(cell)
        if v is not None and h is not None:
            return ("crossing", h.index)
        if h is not None:
            return ("run", h.index)
        if v is not None:
            return ("column", v.index)
        return ("blank", -1)

    def char(self, cell: Cell) -> str:
        if not self._lifted(cell):
            return self._source(cell)
        kind, index = self.kind(cell)
        layer = self.picture.runs[index].layer if index >= 0 else ""
        if kind == "run":
            return glyphs.HORIZONTAL_GLYPH[layer]
        if kind == "column":
            return glyphs.VERTICAL_GLYPH[layer]
        if kind == "rail":
            return glyphs.RAIL
        return self._source(cell) if kind in ("word", "bracket") else " "

    def fill(self, line: int) -> tuple[str, tuple[str, int]]:
        """What fills a moved column's new place on a line where it holds
        nothing: the run or rail across that place, else a blank."""
        assert self.moving is not None
        left, right = (line, self.moving[2] - 1), (line, self.moving[2])
        for run in self.picture.runs:
            if (
                run.horizontal
                and run.index not in self.stretched
                and _spans(run.cells, run.start, run.end, left, right)
            ):
                return glyphs.HORIZONTAL_GLYPH[run.layer], ("run", run.index)

        # A rail goes on as an insertion's does (_across): where it lies to
        # both sides, past the vias, columns and brackets on it, and up to a
        # via landing on its end.
        def reaches(cell: Cell, step: int) -> bool:
            while self.kind(cell)[0] in ("node", "column", "bracket"):
                cell = (cell[0], cell[1] + step)
            return self.kind(cell)[0] == "rail"

        a, b = self.kind(left)[0], self.kind(right)[0]
        through = reaches(left, -1) and reaches(right, 1)
        if through or {a, b} == {"rail", "node"}:
            return glyphs.RAIL, ("rail", -1)
        return " ", ("blank", -1)

    def under(self, line: int, col: int) -> tuple[tuple[str, int], Cell | None]:
        """What stands at column ``col`` after the edit, but for what moves,
        and the cell of the picture it was."""
        if not 0 <= col < self.width:
            return ("edge", -1), None
        old = self.order[col]
        if old is None:
            return self.fill(line)[1], None
        return self.kind((line, old)), (line, old)

    def what(self, kind: tuple[str, int], cell: Cell | None) -> str:
        """Words for what ``kind`` is, at ``cell`` of the picture."""
        p = self.picture
        name, index = kind
        if index >= 0:
            run = p.runs[index]
            if run.horizontal:
                return (
                    f"the {run.layer} run on line {run.first[0] + 1}, columns "
                    f"{run.first[1] + 1} to {run.last[1] + 1}"
                )
            return f"the {run.layer} column at column {run.first[1] + 1}"
        if name == "rail":
            return "a rail"
        if name == "edge":
            return "the picture's edge"
        if name == "blank" or cell is None:
            return "a blank"
        if name == "bracket":
            return f"row {self.brackets[cell].name}'s bracket"
        if name == "word":
            return f"{self.words[cell].text} at column {self.words[cell].start + 1}"
        if name == "node":
            node = p.nodes[cell]
            return f"the {node_kind(node)} at column {cell[1] + 1}"
        return f"column {cell[1] + 1}"

    # The edit -------------------------------------------------------------

    def edited(self) -> Edited:
        p = self.picture
        if self.moving is not None:
            column, _, to = self.moving
            for line in range(len(p.lines)):
                old = (line, column)
                kind = self.kind(old)
                if kind[0] in ("word", "bracket"):
                    raise PictureError(
                        f"{_where(old)}: {self.what(kind, old)} stands in the "
                        "column, which holds nothing of its own on that line; "
                        "move one of them first"
                    )
                # Taking the column out, or putting it in, mustn't join two
                # words or split one.
                left, right = (line, column - 1), (line, column + 1)
                joined = (self._word(left), self._word(right))
                if joined[0] is not None and joined[1] is not None:
                    raise PictureError(
                        f"{_where(old)}: taking the column out would join "
                        f"{joined[0].text} and {joined[1].text}"
                    )
                word = self._word((line, to - 1))
                if word is not None and word is self._word((line, to)):
                    raise PictureError(
                        f"{_where((line, to))}: the column would go in between "
                        f"the letters of {word.text}"
                    )
        # What moves, by its cell after the edit; checked before the rest is
        # drawn, as most moves tried are refused.
        writes: dict[Cell, str] = {}
        self._place_columns(writes)
        self._place_labels(writes)
        self._stretch(writes)
        lines: list[str] = []
        for line in range(len(p.lines)):
            glyph = self.fill(line)[0] if self.moving is not None else " "
            row = [
                writes[(line, new)]
                if (line, new) in writes
                else glyph
                if old is None
                else self.char((line, old))
                for new, old in enumerate(self.order)
            ]
            lines.append("".join(row).rstrip())
        edited = replace(self.source, lines=lines, header=self._header())
        passed = self._passed()
        return _checked(
            p,
            edited,
            self.move,
            self.horizontal,
            self.vertical,
            columns=(frozenset(self.targets), frozenset(self.targets.values())),
            role=self._role(passed),
            shift=self.background,
            passed=frozenset(z for cols in passed.values() for z in cols),
        )

    def _rows(self, cell: Cell, target: int, what: str) -> None:
        """That ``what`` at ``cell``, moved to ``target``, stays inside or
        outside the row it is on, or each of them where frames stand side by
        side; and in the columns of its frame, or between the same two
        frames, as the lines relate what stands in two frames' columns only
        left to right."""
        p = self.picture
        bands = [b for b in p.bands if cell[0] in b.lines] if p.frames else []
        if not p.frames:
            band = p.band_of(cell[0])
            bands = [band] if band is not None else []
        for band in bands:
            inside = band.left < cell[1] < band.right
            if inside != (self.shift(band.left) < target < self.shift(band.right)):
                way = "leave" if inside else "enter"
                raise PictureError(
                    f"{_where(cell)}: {what} would {way} row {band.name} through "
                    "its bracket"
                )
        if not p.frames:
            return
        spans = [(self.shift(left), self.shift(right)) for left, right in p.frames]

        def frame(col: int, among: Sequence[tuple[int, int]]) -> float:
            # Its frame's place, or between two, a half.
            for k, (left, right) in enumerate(among):
                if col < left:
                    return k - 0.5
                if col <= right:
                    return k
            return len(among) - 0.5

        if frame(cell[1], p.frames) != frame(target, spans):
            raise PictureError(
                f"{_where(cell)}: {what} would move from one frame's columns, or "
                "a gap between two, to another's, which relates it to the frames' "
                "rows otherwise"
            )

    def _place_columns(self, writes: dict[Cell, str]) -> None:
        p = self.picture
        for cell, target in sorted(self.content.items()):
            line, col = cell
            kind, old = self.under(line, target)
            crossed = self.h_run.get(cell)
            if crossed is not None and crossed.index in self.stretched:
                crossed = None
            node = p.nodes.get(cell)
            if node is not None:
                name = node_kind(node)
                landing = kind[0] == "rail" and self._on_rail(cell)
                if kind[0] != "blank" and not landing:
                    split = ", splitting it" if kind[0] == "run" else ""
                    raise PictureError(
                        f"{_where(cell)}: moved, the {name} would land on "
                        f"{self.what(kind, old)}{split}"
                    )
                char = self._source(cell)
            else:
                run = self.v_run[cell]
                # A column across a rail stays across it.
                railed = self._on_rail(cell)
                if crossed is None and kind[0] == ("rail" if railed else "blank"):
                    char = glyphs.VERTICAL_GLYPH[run.layer]
                    # Its arrow, ↑ or ↓, ending it at the picture's edge, or
                    # its end at nothing, ◦.
                    if cell in p.edges:
                        char = glyphs.EDGE_GLYPH[p.edges[cell]]
                    if cell in p.ends:
                        char = glyphs.END
                elif crossed is not None and kind == ("run", crossed.index):
                    char = _crossing(run.layer, crossed.layer)
                    if char == glyphs.VERTICAL_GLYPH[run.layer]:
                        self._hidden_beside_bracket(cell, target, crossed)
                elif crossed is not None:
                    end = crossed.end if target > col else crossed.start
                    passing = "its end"
                    if end is not None:
                        joint = node_kind(p.nodes[end])
                        passing = f"the {joint} at column {end[1] + 1} on it"
                    raise PictureError(
                        f"{_where(cell)}: the column crosses "
                        f"{self.what(('run', crossed.index), None)}, and moved it "
                        f"would pass {passing}"
                    )
                elif railed:
                    away = "leave it"
                    if kind[0] != "blank":
                        away = f"meet {self.what(kind, old)} instead"
                    raise PictureError(
                        f"{_where(cell)}: the column crosses a rail here, and "
                        f"moved it would {away}"
                    )
                else:
                    crosses = kind[0] in ("run", "crossing", "rail")
                    raise PictureError(
                        f"{_where(cell)}: moved, the column would "
                        f"{'cross' if crosses else 'meet'} {self.what(kind, old)}, "
                        "which it doesn't now"
                    )
            self._rows(cell, target, "the column")
            self._apart(cell, target, node is not None)
            writes[(line, target)] = char
            self.placed[(line, target)] = (
                ("node", f"the {node_kind(node)} of column {col + 1}")
                if node is not None
                else ("column", f"column {col + 1}")
            )
            if node is None:
                self.crossing[(line, target)] = self.v_run[cell].layer

    def _hidden_beside_bracket(self, cell: Cell, target: int, crossed: Run) -> None:
        """That a crossing drawn as the column alone, which hides the run it
        crosses, isn't beside a bracket: the run reads as going on under the
        column only to more of it, a via or a label."""
        for step in (-1, 1):
            kind, old = self.under(cell[0], target + step)
            if kind[0] == "bracket":
                raise PictureError(
                    f"{_where(cell)}: moved, the column would cross "
                    f"{self.what(('run', crossed.index), None)}, right beside "
                    f"{self.what(kind, old)}, where the run, hidden under the "
                    "column, would read as ending"
                )

    def _apart(self, cell: Cell, target: int, node: bool) -> None:
        """That a moved via or bend lands no nearer a label that stays than
        two cells, which would then touch it; and a column not beside a port,
        which would then touch it, or stand between two columns, where a
        reader can't tell which of them it exports."""
        reach = 2 if node else 1
        for step in (-1, 1):
            for gap in range(1, reach + 1):
                kind, old = self.under(cell[0], target + step * gap)
                word = self._word(old) if old is not None else None
                if word is not None and (word.kind in ("bundle", "terminal")) == node:
                    what = "via" if node else "column"
                    then = "which would then touch it"
                    if not node and any(
                        a.label is word and a.run is not None and not a.run.horizontal
                        for a in self.attached
                    ):
                        then = "which would then stand between two columns"
                    raise PictureError(
                        f"{_where(cell)}: moved, the {what} would stand next to "
                        f"{self.what(kind, old)}, {then}"
                    )
                if kind[0] != "blank":
                    break

    def _place_labels(self, writes: dict[Cell, str]) -> None:
        for label, offset, column in self.going:
            line = label.line
            low, high = label.start, label.span[1]
            if (line, column) in self.content:
                # It touches a via or a run of the column on its own line:
                # the gap between them goes along too.
                low, high = min(low, column), max(high, column)
            for col in range(low, high + 1):
                if (line, col) in self.content:
                    continue
                kind, old = self.under(line, col + offset)
                if kind[0] != "blank" or (line, col + offset) in self.placed:
                    raise PictureError(
                        f"{_where((line, label.start))}: {label.text} goes along "
                        f"with column {column + 1}, and would land on "
                        f"{self.what(kind, old)}"
                    )
            # Nor may it meet another word, which would read as one with it.
            for col in (low - 1, high + 1):
                kind, old = self.under(line, col + offset)
                placed = self.placed.get((line, col + offset))
                if kind[0] == "word" or (placed is not None and placed[0] == "word"):
                    other = placed[1] if placed is not None else self.what(kind, old)
                    raise PictureError(
                        f"{_where((line, label.start))}: {label.text} goes along "
                        f"with column {column + 1}, and would meet {other}"
                    )
            self._rows((line, label.start), label.start + offset, label.text)
            self._rows((line, label.span[1]), label.span[1] + offset, label.text)
            for col in range(label.start, label.span[1] + 1):
                writes[(line, col + offset)] = self._source((line, col))
                self.placed[(line, col + offset)] = ("word", label.text)

    def _stretch(self, writes: dict[Cell, str]) -> None:
        p = self.picture
        for run in self.stretched.values():
            line = run.first[0]
            ends: list[int] = []
            for node, free, step in (
                (run.start, run.first, 1),
                (run.end, run.last, -1),
            ):
                if node in self.content:
                    ends.append(self.content[node] + step)
                elif node is not None:
                    ends.append(self.shift(node[1]) + step)
                else:
                    ends.append(self.shift(free[1]))
            low, high = ends
            moved = run.start if run.start in self.content else run.end
            assert moved is not None
            joint = node_kind(p.nodes[moved])
            name = f"the {run.layer} run to the {joint}"
            if low > high:
                other = run.end if moved == run.start else run.start
                far = "the other end of its run"
                if other is not None and other not in self.content:
                    far = f"{self.what(('node', -1), other)}, the other end of its run"
                raise PictureError(
                    f"{_where(moved)}: moved, the {joint} would pass {far}"
                )
            for cell in run.cells:
                if cell in self.brackets or cell in self.words:
                    if not low <= self.shift(cell[1]) <= high:
                        raise PictureError(
                            f"{_where(moved)}: moved, {name} would no longer pass "
                            f"{self.what(self.kind(cell), cell)}"
                        )
            glyph = glyphs.HORIZONTAL_GLYPH[run.layer]
            for col in range(low, high + 1):
                placed = self.placed.get((line, col))
                if placed is not None and placed[0] == "column":
                    writes[(line, col)] = _crossing(
                        self.crossing[(line, col)], run.layer
                    )
                    continue
                kind, old = self.under(line, col)
                own = old is not None and old in run.cells
                if own and kind[0] in ("word", "bracket"):
                    continue  # its own port or bracket: it runs through
                if own and old in p.edges:
                    # Its arrow, ← or →, at its other end.
                    writes[(line, col)] = glyphs.EDGE_GLYPH[p.edges[old]]
                    continue
                if own and old in p.ends:
                    # Its end at nothing, ◦, at its other end.
                    writes[(line, col)] = glyphs.END
                    continue
                if placed is None and kind[0] == "blank":
                    writes[(line, col)] = glyph
                elif placed is None and kind[0] == "column" and old is not None:
                    layer = self.v_run[old].layer
                    writes[(line, col)] = _crossing(layer, run.layer)
                else:
                    reached = self.what(kind, old) if placed is None else placed[1]
                    raise PictureError(
                        f"{_where(moved)}: moved, {name} would reach {reached}"
                    )

    def _header(self) -> str | None:
        header = self.source.header
        if header is None:
            return None
        row = header.ljust(self.width)
        new = [" "] * self.width
        for col, old in enumerate(self.order):
            if old is not None and old not in self.targets:
                new[col] = row[old]
        for old, target in self.targets.items():
            new[target] = row[old]
        # Names standing together read as a word, not as a header.
        for a, b in zip(new, new[1:]):
            if not a.isspace() and not b.isspace():
                raise PictureError(
                    f"the header's names {a} and {b} would stand together, as "
                    f"{a}{b}; leave a column between them"
                )
        return "".join(new).rstrip()

    # Where cells went -----------------------------------------------------

    def move(self, cell: Cell) -> Cell | None:
        line, col = cell
        if line < 0 and col in self.targets:
            return (line, self.targets[col])
        target = self.content.get(cell)
        if target is not None:
            return (line, target)
        offset = self.along.get(cell)
        if offset is not None:
            return (line, col + offset)
        if self.moving is not None and col == self.moving[0]:
            return None
        return (line, self.shift(col))

    def background(self, cell: Cell) -> Cell | None:
        """Where a cell went had it not gone along with a column: a moved
        column's own cells stay."""
        return (cell[0], self.shift(cell[1]))

    def _passed(self) -> dict[int, frozenset[int]]:
        """For each moved column, the columns of the picture whose order
        against the column, or against what went along with it, changed."""
        moves: dict[int, set[tuple[int, int]]] = {
            col: {(col, target)} for col, target in self.targets.items()
        }
        for label, offset, column in self.going:
            for col in range(label.start, label.span[1] + 1):
                moves[column].add((col, col + offset))

        def side(a: int, b: int) -> int:
            return (a > b) - (a < b)

        deleted = self.moving[0] if self.moving is not None else None
        return {
            column: frozenset(
                z
                for z in range(self.width)
                # What stays where a swapped column was is passed too.
                if z != deleted
                and any(side(z, x) != side(self.shift(z), y) for x, y in pairs)
            )
            for column, pairs in moves.items()
        }

    def _role(self, passed: Mapping[int, frozenset[int]]) -> _Role:
        going = {id(label): column for label, _, column in self.going}

        def role(
            element: _Element, low: int, high: int
        ) -> tuple[frozenset[int], frozenset[int]]:
            kind, key = element
            moved: frozenset[int] = frozenset()
            if kind in ("node", "cell") and isinstance(key, tuple):
                cell = (int(key[0]), int(key[1]))
                if cell in self.content:
                    moved = frozenset({cell[1]})
            elif kind == "run" and isinstance(key, int) and key in self.stretched:
                run = self.stretched[key]
                moved = frozenset(
                    n[1] for n in (run.start, run.end) if n in self.content
                )
            elif kind == "label" and isinstance(key, int) and key in going:
                moved = frozenset({going[key]})
            by = frozenset(
                column
                for column, cols in passed.items()
                if column not in moved and any(low <= z <= high for z in cols)
            )
            return moved, by

        return role


def _checked(
    before: Picture,
    edited: _Text,
    move: Move,
    horizontal: str,
    vertical: str,
    *,
    columns: tuple[frozenset[int], frozenset[int]] = (frozenset(), frozenset()),
    role: _Role | None = None,
    shift: Move | None = None,
    passed: frozenset[int] = frozenset(),
) -> Edited:
    """The edited picture, if it says what ``before`` says, its positions
    moved by ``move``, in the kept form that it was checked in. For a move or
    a swap of columns, ``columns`` are the moved columns before and after
    it, and ``role`` says which elements may change their order (see
    ``_order_kept``)."""
    text = edited.joined()
    try:
        after = parse(text, horizontal=horizontal, vertical=vertical)
    except PictureError as error:
        raise PictureError(f"after that edit: {error}") from error
    old = _meaning(before, move, columns[0])
    new = _meaning(after, lambda cell: cell, columns[1])
    changed = [what for what, a, b in zip(_MEANING, old, new, strict=True) if a != b]
    reason = changed[0] if changed else _order_kept(before, move, role)
    # The edit returns the text it checks: the formatter, which could move
    # a label, leaves the edited kept form as it is.
    if reason is None and after.formatted() != text:
        reason = "the formatter would draw it otherwise"
    if reason is not None:
        raise PictureError(
            f"that edit would change what the picture says ({reason}); make it by hand"
        )
    return Edited(text, after, move, shift, columns[0], passed)


def _order_kept(picture: Picture, move: Move, role: _Role | None = None) -> str | None:
    """What ``move`` would change of what the expansion reads across lines,
    or None: which elements' columns overlap, which decides what faces what
    from one line to another, and the order of one bundle's labels, which
    hands out its contacts (picture.columns_changed).

    For a move or a swap of columns, ``role`` gives each element, by its
    columns before the edit, the moved columns it went along with and those
    that passed it: which elements overlap may change only where one went
    along with a column that passed the other."""
    found: list[tuple[Span, tuple[int, int]]] = []
    roles: list[tuple[frozenset[int], frozenset[int]]] = []
    for element, span in element_spans(picture):
        a, b = move((span.line, span.first)), move((span.line, span.last))
        if a is None or b is None:
            continue
        found.append((span, (a[1], b[1])))
        if role is not None:
            roles.append(role(_element(element, span), span.first, span.last))

    def exempt(i: int, j: int) -> bool:
        return bool(roles[i][0] & roles[j][1] or roles[j][0] & roles[i][1])

    return columns_changed(found, exempt=exempt if role is not None else None)


def _element(element: object, span: Span) -> _Element:
    """How a role knows an element: a node or a vertical run's cell by its
    cell, a horizontal run by its index, a label by its identity."""
    if isinstance(element, Run):
        if element.horizontal:
            return ("run", element.index)
        return ("cell", (span.line, span.first))
    if isinstance(element, Label):
        return ("label", id(element))
    return ("node", (span.line, span.first))


_MEANING = (
    "the runs and what they join",
    "the vias and bends",
    "what each label touches",
    "the annotation each port follows",
    "the labels",
    "the rails",
    "where vias land on rails",
    "the rows",
    "the header's names",
    "the lines' names",
    "the arrows that end runs at the picture's edge",
    "the runs' ends at nothing",
    "the runs that a moved column crosses",
)


def _meaning(
    picture: Picture, move: Move, columns: frozenset[int] = frozenset()
) -> tuple[object, ...]:
    """What the picture says, its positions moved: runs and what they end at,
    vias and bends, labels and what each touches, rails, bands and names,
    arrows and ends at nothing;
    and what the vertical runs in ``columns`` cross, but for the runs that
    end in those columns, which a move of them stretches."""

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

    def both(run: Run) -> tuple[object, object]:
        return (joined(run, "first"), joined(run, "last"))

    runs = frozenset((r.horizontal, r.layer, *both(r)) for r in picture.runs)
    nodes = frozenset(
        (
            at(cell),
            node.via,
            node.landing,
            tuple(sorted(node.arms.items())),
            node.stacked,
        )
        for cell, node in picture.nodes.items()
    )
    touching = frozenset(
        (
            a.label.text,
            at((a.label.line, a.label.start)),
            a.side,
            a.run and both(a.run),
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
    # A rail's ends: where it doesn't go on, past the vias landing on it, the
    # columns across it (which may move along it) and its row's brackets, to
    # more rail. An end is the via landing there, else the rail's last cell:
    # a column beside it isn't on the rail, and a gap beside a column is an
    # end.
    on = _on_rails(picture)
    rail_ends: set[tuple[Cell | None, str]] = set()
    for cell, net in picture.rails.items():
        for step in (-1, 1):
            beyond = (cell[0], cell[1] + step)
            if not _reaches_rail(picture, on, beyond, step):
                end = beyond if beyond in picture.nodes else cell
                rail_ends.add((at(end), net))
    rails = frozenset(rail_ends)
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

    def stretches(run: Run) -> bool:
        return any(n is not None and n[1] in columns for n in (run.start, run.end))

    crossed = frozenset(
        (both(v), both(h))
        for cell in picture.crossings
        if cell[1] in columns
        for v in picture.runs_at(cell)
        if not v.horizontal
        for h in picture.runs_at(cell)
        if h.horizontal and not stretches(h)
    )
    # Each arrow, ↑ ↓ ← →, which ends its run at the cell's edge: where it
    # is and which edge, so that an edit neither loses one nor moves it off
    # its run's end.
    arrows = frozenset(
        (at(cell), side)
        for cell, side in {**picture.edges, **picture.rail_edges}.items()
    )
    # Each end at nothing, ◦, and the way its run goes out there, so that an
    # edit neither loses one nor moves it off its run's end.
    stops = frozenset((at(cell), way) for cell, way in picture.ends.items())
    return (
        runs,
        nodes,
        touching,
        owners,
        words,
        rails,
        landings,
        bands,
        names,
        lines,
        arrows,
        stops,
        crossed,
    )
