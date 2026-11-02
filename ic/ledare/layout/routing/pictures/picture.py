"""Read a routing picture into rows, runs, vias and labels; write its kept form.

A picture states topology and order, never distance. Lines are read top to
bottom and columns left to right; only the order of things that face each
other means anything. ``parse`` accepts the written ASCII form, the kept
Unicode form or a mixture, and ``Picture.formatted`` returns the kept form,
column for column but for labels' arrows, which it writes against their
words. See ic/ledare/docs/pictures.md.
"""

from __future__ import annotations

import itertools
import re
import textwrap
from collections.abc import (
    Callable,
    Collection,
    Iterable,
    Iterator,
    Mapping,
    Sequence,
)
from dataclasses import dataclass, field, replace
from itertools import pairwise
from typing import Literal, NamedTuple

from ic.ledare.layout.layout import LayoutError
from ic.ledare.layout.routing.pictures import glyphs
from ic.ledare.layout.routing.pictures.glyphs import Arm, Side

Cell = tuple[int, int]
Arrow = Literal["up", "down", "both"]
Kind = Literal["sd", "gate"]


class PictureError(LayoutError):
    """A picture that can't be read, located by line and column."""


def _error(cell: Cell, message: str) -> PictureError:
    return PictureError(f"line {cell[0] + 1}, column {cell[1] + 1}: {message}")


@dataclass(frozen=True)
class Band:
    """A native row: its lines, and its horizontal extent between brackets;
    and where frames stand side by side, the frame that it is in, by its
    place among them, left to right, from 0."""

    name: str
    lines: tuple[int, ...]
    left: int
    right: int
    frame: int = 0


def _moved(line: int, pair: tuple[int, int], band: Band) -> PictureError:
    """Row ``band``'s brackets drawn on ``line`` in other columns, ``pair``,
    than on its lines so far: at the first that moved, saying which moved,
    and where the row's first line has them."""
    moved = [
        (bracket, col, was)
        for bracket, col, was in (("[", pair[0], band.left), ("]", pair[1], band.right))
        if col != was
    ]
    first = f"the row's first line, line {band.lines[0] + 1},"
    if len(moved) == 1:
        [(bracket, col, was)] = moved
        where = (
            f"its {bracket} stands in column {col + 1}, where {first} has it in "
            f"column {was + 1}"
        )
    else:
        where = (
            f"its [ and ] stand in columns {pair[0] + 1} and {pair[1] + 1}, "
            f"where {first} has them in columns {band.left + 1} and {band.right + 1}"
        )
    return _error(
        (line, moved[0][1]), f"{band.name}: brackets move between lines: {where}"
    )


@dataclass(frozen=True)
class Node:
    """A joint of runs: a via between layers, or a bend within one layer."""

    cell: Cell
    via: bool
    arms: Mapping[Arm, str]
    stacked: frozenset[str] = frozenset()  # layers an overlay adds here
    overlaid: bool = False  # drawn in an overlay, on nothing of the base
    # A via that lands a column on a collector's track (◆), anywhere along
    # it, rather than at a contact as a • on a collector is.
    landing: bool = False

    @property
    def layers(self) -> tuple[str, ...]:
        layers = set(self.arms.values()) | self.stacked
        return tuple(sorted(layers, key=glyphs.layer_index))


@dataclass(frozen=True)
class Run:
    """A straight conductor between two ends, each a node or a free end."""

    index: int
    horizontal: bool
    layer: str
    cells: tuple[Cell, ...]
    start: Cell | None  # the node before the first cell, if any
    end: Cell | None  # the node after the last cell, if any
    overlaid: bool = False  # drawn in an overlay, over the base picture

    @property
    def first(self) -> Cell:
        return self.cells[0]

    @property
    def last(self) -> Cell:
        return self.cells[-1]


@dataclass(frozen=True)
class Label:
    """A word: a bundle of native contacts, a port, a rail's net, a stub end,
    or a passive device's terminal (``R1.a``, "terminal"), within a passive
    row's brackets."""

    kind: Literal["bundle", "port", "rail", "terminal"]
    text: str
    line: int
    start: int
    end: int  # last column of the word, before any arrow
    arrow: Arrow | None = None
    diode: bool = False
    span: tuple[int, int] = (0, 0)  # columns of the word and its arrow
    overlaid: bool = False  # a port drawn in an overlay, over the base picture

    @property
    def device(self) -> tuple[str, str]:
        """A terminal's device and terminal: ``("R1", "a")`` for ``R1.a``."""
        device, _, terminal = self.text.rpartition(".")
        return device, terminal

    @property
    def net(self) -> str:
        """A bundle's, a port's or a rail's net; "" for a terminal, whose
        net is its device's terminal's in the schematic, which the label
        doesn't say: the placed row gives it (`device` names the terminal)."""
        if self.kind == "terminal":
            return ""
        if self.kind == "port":
            return self.text[1:]
        if self.kind == "rail":
            return self.text.removeprefix("@")
        # The kind is the last part: a net named after a terminal, as an
        # unnamed internal node is (`M1.d`), keeps its dot.
        return self.text.rsplit(".", 1)[0]

    @property
    def exported(self) -> bool:
        """Whether a rail's name, written as a port (`@vss`), exports the
        rail: its wires to the cell's edges, or else the rail itself."""
        return self.kind == "rail" and self.text.startswith("@")

    @property
    def terminal_kind(self) -> Kind:
        suffix = self.text.rsplit(".", 1)[1] if "." in self.text else ""
        return "gate" if suffix == "g" else "sd"


@dataclass(frozen=True)
class Covered:
    """Cells, one after another along a line or down a column, where an
    overlay stands over the picture below without connecting to it: what
    the overlay draws there, and what is below, each in order."""

    first: Cell
    last: Cell
    over: tuple[str, ...]
    under: tuple[str, ...]

    def __str__(self) -> str:
        """``L10C35–41  an m4 run and an m4 bend pass over outn.g↑, without
        connecting``."""
        (line, col), (last_line, last_col) = self.first, self.last
        at = f"L{line + 1}C{col + 1}"
        if last_line > line:
            at = f"L{line + 1}–{last_line + 1}C{col + 1}"
        elif last_col > col:
            at += f"–{last_col + 1}"
        verb = "passes" if len(self.over) == 1 else "pass"
        over, under = _listed(self.over), _listed(self.under)
        return f"{at}  {over} {verb} over {under}, without connecting"


@dataclass(frozen=True)
class Overlay:
    """A picture that ``overlay`` drew over another's lines: the picture as
    parsed, the line below that each of its lines draws on, the highest
    layer it draws, which marks its lines in ``Picture.ruled``, and where it
    covers the picture below without connecting."""

    picture: Picture
    lines: Mapping[int, int]
    layer: str
    covered: tuple[Covered, ...] = ()


@dataclass
class _Grid:
    rows: list[str]
    margin: int
    names: dict[int, str] = field(default_factory=dict)
    comments: dict[int, tuple[int, str]] = field(default_factory=dict)
    # Where frames stand side by side, each line's margin's fields, one per
    # frame, left to right, trailing empty ones left out.
    fields: dict[int, tuple[str, ...]] = field(default_factory=dict)

    def char(self, cell: Cell) -> str:
        line, col = cell
        if line < 0 or line >= len(self.rows) or col < self.margin:
            return " "
        row = self.rows[line]
        return row[col] if 0 <= col < len(row) else " "


@dataclass(frozen=True)
class Picture:
    """A parsed picture, with the layer defaults that resolve its ASCII runs."""

    text: str
    lines: tuple[str, ...]
    margin: int
    header: Mapping[int, str]
    line_names: Mapping[int, str]
    bands: tuple[Band, ...]
    nodes: Mapping[Cell, Node]
    runs: tuple[Run, ...]
    labels: tuple[Label, ...]
    crossings: frozenset[Cell]
    rails: Mapping[Cell, str]
    horizontal: str
    vertical: str
    _glyphs: Mapping[Cell, str]
    _comments: Mapping[int, tuple[int, str]]
    _header_comment: tuple[int, str] | None = None
    # The arrows that end runs at the cell's edge, by cell: which edge each
    # run reaches. An arrow is its run's last cell.
    edges: Mapping[Cell, Side] = field(default_factory=dict)
    # The runs' ends at nothing (◦), by cell: the way each run goes out at
    # that end. An end is its run's last cell, which the expansion holds
    # where its image under a symmetry declaration is.
    ends: Mapping[Cell, Arm] = field(default_factory=dict)
    # The arrows that take a tap row's rail on to the cell's left or right
    # edge (←, →), by cell: a rail's last cell, on its line, which is also
    # in `rails`.
    rail_edges: Mapping[Cell, Side] = field(default_factory=dict)
    # The pictures that ``overlay`` drew over this one's lines, in order;
    # the text and the lines above are this one's own.
    overlays: tuple[Overlay, ...] = ()
    # Where frames stand side by side: each frame's span, its first and
    # last columns, from its rows' leftmost bracket to their rightmost,
    # left to right; empty where the picture draws one frame.
    frames: tuple[tuple[int, int], ...] = ()
    # The row whose rail each rail cell is, by name.
    rail_rows: Mapping[Cell, str] = field(default_factory=dict)

    @property
    def width(self) -> int:
        """The columns that the picture's lines and its header take."""
        width = max((len(line) for line in self.lines), default=0)
        return max(width, max(self.header) + 1) if self.header else width

    def band_of(self, line: int, col: int | None = None) -> Band | None:
        """The row on ``line``; where frames stand side by side, the one of
        the frame whose columns ``col`` stands in (`frame_at`), if any."""
        if self.frames and col is not None:
            frame = self.frame_at(col)
            if frame is None:
                return None
            return next(
                (b for b in self.bands if b.frame == frame and line in b.lines), None
            )
        for band in self.bands:
            if line in band.lines:
                return band
        return None

    def frame_at(self, col: int) -> int | None:
        """The frame whose span ``col`` stands in, by its place among them;
        0 where the picture draws one frame, None in a gap between frames or
        beyond them."""
        if not self.frames:
            return 0
        return next(
            (k for k, (left, right) in enumerate(self.frames) if left <= col <= right),
            None,
        )

    def column(self, name: str) -> int:
        for col, value in self.header.items():
            if value == name:
                return col
        raise PictureError(f"no column {name!r} in the header")

    def runs_at(self, cell: Cell) -> Iterator[Run]:
        for run in self.runs:
            if cell in run.cells:
                yield run

    def ruled(self, columns: tuple[int, int] | None = None) -> str:
        """The kept form with line numbers and a column ruler, counted as the
        parser's messages count them: lines from the first below the header,
        columns from the left edge, both from 1; only ``columns`` (first and
        last) of a wide picture if given.

        Each overlay's lines that draw something stand under the lines they
        draw on, column for column, in the order the overlays were composed,
        each marked by its overlay's layer where a line's number stands; so
        do the header names that an overlay adds."""
        kept = self.formatted().rstrip("\n").split("\n")
        heads = [("", kept.pop(0))] if self.header else []
        over: dict[int, list[tuple[str, str]]] = {}
        for drawn in self.overlays:
            own = drawn.picture.formatted().rstrip("\n").split("\n")
            if drawn.picture.header:
                own.pop(0)
                added = {
                    col: name
                    for col, name in drawn.picture.header.items()
                    if col not in self.header
                }
                if added:
                    names = [" "] * (max(added) + 1)
                    for col, name in added.items():
                        names[col] = name
                    heads.append((drawn.layer, "".join(names)))
            for line, text in enumerate(own):
                # Its lines without comments: a line that draws nothing
                # but a comment would put the comment out of its column.
                if drawn.picture.lines[line][drawn.picture.margin :].strip():
                    over.setdefault(drawn.lines[line], []).append((drawn.layer, text))
        body: list[tuple[str, str]] = []
        for i, text in enumerate(kept):
            body += [(str(i + 1), text), *over.pop(i, [])]
        for i in sorted(over):  # an overlay's lines below the last line
            body += over[i]
        rows = [*heads, *body]
        width = max((len(text) for _, text in rows), default=0)
        number = max(len(mark) for mark, _ in rows)
        pad = " " * (number + 2)
        tens = "".join(
            str(c // 10 % 10) if c % 10 == 0 else " " for c in range(1, width + 1)
        )
        units = "".join(str(c % 10) for c in range(1, width + 1))
        first, last = columns or (1, width)
        cut = slice(first - 1, last)
        out = [pad + tens[cut], pad + units[cut]]
        out += [f"{mark:>{number}}  {text[cut]}" for mark, text in rows]
        return "\n".join(line.rstrip() for line in out) + "\n"

    def covering(self) -> list[str]:
        """Where the overlays cover the picture below without connecting, as
        explain and the ruler print it: a heading, then each place by line
        and column; nothing for a picture without overlays."""
        if not self.overlays:
            return []
        places = [place for drawn in self.overlays for place in drawn.covered]
        heading = "Where an overlay covers the picture below:"
        return [heading if places else f"{heading} nowhere"] + [
            f"  {place}" for place in places
        ]

    def formatted(self) -> str:
        """The kept form: Unicode, column for column with the source, but
        each label's arrow against its word (see _kept_arrows)."""
        out = [list(row) for row in self.lines]
        for (line, col), glyph in self._glyphs.items():
            out[line][col] = glyph
        text = ["".join(row).rstrip() for row in out]
        for line, (_, comment) in self._comments.items():
            # Two spaces after the code, as parse read it, which an arrow
            # moved against its word may have shortened.
            text[line] = text[line] + "  " + comment
        if self.header:
            width = max(self.header) + 1
            row = [" "] * width
            for col, name in self.header.items():
                row[col] = name
            header = "".join(row).rstrip()
            if self._header_comment is not None:
                col, comment = self._header_comment
                header = header.ljust(col) + comment
            text.insert(0, header)
        return "\n".join(text) + "\n"


_WORD = re.compile(r"@[A-Za-z_]\w*|@|[A-Za-z_]\w*(?:\.[A-Za-z_]\w*)*")
_BUNDLE = re.compile(r"[A-Za-z_]\w*(?:\.[A-Za-z_]\w*)*\.(sd|g)")
# A passive device's terminal, by the schematic's names: R1.a, CC.b.
_TERMINAL = re.compile(r"[A-Za-z_]\w*\.(a|b)")
_NAME = re.compile(r"[A-Za-z_]\w*")
# A line's margin: a name, or where frames stand side by side, one field
# per frame, separated by commas, some of them empty.
_MARGIN = re.compile(r"\w*(?: *, *\w*)*")


def parse(text: str, *, horizontal: str = "m2", vertical: str = "m3") -> Picture:
    """Read a picture. ``horizontal`` and ``vertical`` are the layers of
    written runs (``-``, ``|``) that carry no layer digit."""
    for layer in (horizontal, vertical):
        if layer not in glyphs.LAYERS:
            raise PictureError(f"unknown default layer {layer!r}")
    raw = textwrap.dedent(text).strip("\n").splitlines()
    grid = _Grid([], 0)
    header: dict[int, str] = {}
    header_comment: tuple[int, str] | None = None
    for line in raw:
        code, _, comment = line.partition("#")
        if comment:
            grid.comments[len(grid.rows)] = (len(code.rstrip()) + 2, "#" + comment)
        grid.rows.append(code.rstrip())
    names: dict[int, str] = {}
    # A margin's text, whose fields name each frame's row, where frames
    # stand side by side: `top, well2, cc`, `, source_0`.
    texts: dict[int, str] = {}
    for i, row in enumerate(grid.rows):
        if row and not row[0].isspace():
            names[i] = row.split()[0]
            match = _MARGIN.match(row)
            texts[i] = match.group() if match else names[i]
    if any("," in text for text in texts.values()):
        names = {}
        for i, text in texts.items():
            fields = tuple(f.strip() for f in text.split(","))
            if not fields[-1]:
                raise _error(
                    (i, len(text) - 1),
                    f"{text!r}: a margin leaves its trailing empty fields out",
                )
            grid.fields[i] = fields
            names[i] = next(f for f in fields if f)
    else:
        texts = dict(names)
    margin = max((len(n) + 1 for n in texts.values()), default=0)
    grid.margin = margin
    # The reader reads nothing left of the margin but the lines' names.
    longest = max(texts.values(), key=len, default="")
    # Where frames stand side by side, the margin's fields together set it.
    setting = f"margin, {longest!r}," if grid.fields else f"line name, {longest},"
    in_margin = (
        f"in the margin, left of column {margin + 1}, which the longest "
        f"{setting} sets: move what is drawn right, or shorten the name"
    )
    if grid.rows and _is_header(grid.rows[0], margin):
        if drawn := grid.rows[0][:margin].split():
            raise PictureError(f"the header draws {drawn[0]!r} {in_margin}")
        header = {
            col: ch
            for col, ch in enumerate(grid.rows[0])
            if col >= margin and not ch.isspace()
        }
        for col, name in header.items():
            if list(header.values()).count(name) > 1:
                raise PictureError(f"the header names column {name} twice")
        grid.rows = grid.rows[1:]
        header_comment = grid.comments.get(0)
        grid.comments = {k - 1: v for k, v in grid.comments.items() if k}
        names = {k - 1: v for k, v in names.items() if k}
        texts = {k - 1: v for k, v in texts.items() if k}
        grid.fields = {k - 1: v for k, v in grid.fields.items() if k}
    grid.names = names
    for line, name in names.items():
        for each in grid.fields.get(line, (name,)):
            if each:
                _check_name((line, 0), each)
    for line, row in enumerate(grid.rows):
        start = len(texts.get(line, ""))
        drawn = row[start:margin]
        if drawn.strip():
            raise _error(
                (line, start + len(drawn) - len(drawn.lstrip())),
                f"{drawn.strip()!r} is drawn {in_margin}",
            )
    for col, name in header.items():
        if not any(col < len(row) and not row[col].isspace() for row in grid.rows):
            raise PictureError(
                f"header column {name}, column {col + 1}: no line draws in this "
                "column; move the header letter over its drawing, or remove it"
            )
    reader = _Reader(grid, horizontal, vertical)
    reader.read()
    rows = {band.name for band in reader.bands}
    lines: dict[str, int] = {}
    # The lines that a name in the margin names, not a row: where frames
    # stand side by side, the first field of a line where the first frame
    # starts no row.
    named = (
        reader.line_names
        if grid.fields
        else {k: v for k, v in names.items() if reader.band_line.get(k) is None}
    )
    for line, name in sorted(named.items()):
        if name in rows:
            raise _error((line, 0), f"a line and a row are both named {name}")
        if lines.setdefault(name, line) != line:
            raise _error(
                (line, 0),
                f"lines {lines[name] + 1} and {line + 1} are both named {name}",
            )
    picture = Picture(
        text,
        tuple(grid.rows),
        margin,
        header,
        named,
        tuple(reader.bands),
        reader.nodes,
        tuple(reader.runs),
        tuple(reader.labels),
        frozenset(reader.crossings),
        reader.rails,
        horizontal,
        vertical,
        reader.glyphs,
        grid.comments,
        header_comment,
        reader.edges,
        reader.ends,
        rail_edges=reader.rail_edges,
        frames=tuple(reader.spans) if grid.fields else (),
        rail_rows={cell: band.name for cell, band in reader.rail_of.items()},
    )
    return replace(picture, _glyphs={**reader.glyphs, **_kept_arrows(picture)})


def _check_name(cell: Cell, name: str) -> None:
    """A row's or a line's name in the margin, which names what is drawn on
    its line (naming.py): a word, and one that can't be read as the number
    of a line or a column without a name, or as a column's letter."""
    if not _NAME.fullmatch(name):
        raise _error(
            cell,
            f"{name!r} can't name a line: a name is a letter or _, then letters, "
            "digits or _",
        )
    if re.fullmatch(r"[LC]\d+", name):
        raise _error(
            cell,
            f"{name} can't name a line: it reads as the number of a line or a "
            "column without a name",
        )
    if re.fullmatch(r"[A-Z]", name):
        raise _error(
            cell,
            f"{name} can't name a line: a capital letter reads as a column's name "
            "in the header",
        )


def _is_header(row: str, margin: int) -> bool:
    body = row[margin:].split()
    return bool(body) and all(len(t) == 1 and t.isupper() for t in body)


_MARKS = {"up": glyphs.UP, "down": glyphs.DOWN, "both": glyphs.BOTH}
# The glyphs of a joint that conducts every way: a via, or a landing.
_JOINTS = (glyphs.VIA, glyphs.ASCII_JOINT, glyphs.LANDING, glyphs.ASCII_LANDING)
# How a label written with its arrow apart is attached: whether the arrow
# keeps its column (else the word does), and the runs that grow a cell.
_Attaching = tuple[bool, tuple[Run, ...]]


class _Reader:
    """Classify every cell, then follow runs between joints."""

    def __init__(self, grid: _Grid, horizontal: str, vertical: str) -> None:
        self.grid = grid
        self.default = {True: horizontal, False: vertical}
        self.bands: list[Band] = []
        self.band_line: dict[int, Band | None] = {}
        self.brackets: set[Cell] = set()
        self.text: dict[Cell, str] = {}
        self.labels: list[Label] = []
        # Per cell: the directions it conducts in, and its explicit layer.
        self.h: dict[Cell, str | None] = {}
        self.v: dict[Cell, str | None] = {}
        self.joints: dict[Cell, tuple[str, frozenset[Arm] | None, str | None]] = {}
        self.crossings: set[Cell] = set()
        self.rail_cells: set[Cell] = set()
        self.rails: dict[Cell, str] = {}
        self.nodes: dict[Cell, Node] = {}
        self.runs: list[Run] = []
        self.glyphs: dict[Cell, str] = {}
        self.edges: dict[Cell, Side] = {}
        self.ends: dict[Cell, Arm] = {}
        self.rail_edges: dict[Cell, Side] = {}
        # Where frames stand side by side (the margin has fields): each
        # frame's span, left to right; the rows on each line; the lines that
        # the first field names, where the first frame starts no row; and
        # each rail cell's row, which every picture gives.
        self.spans: list[tuple[int, int]] = []
        self.bands_on: dict[int, list[Band]] = {}
        self.line_names: dict[int, str] = {}
        self.rail_of: dict[Cell, Band] = {}

    def cells(self) -> Iterator[Cell]:
        for line, row in enumerate(self.grid.rows):
            for col in range(self.grid.margin, len(row)):
                if not row[col].isspace():
                    yield (line, col)

    def read(self) -> None:
        self._bands()
        self._words()
        self._glyph_cells()
        self._inline_ports()
        self._resolve_crossings()
        self._follow_runs()
        self._resolve_nodes()
        self._edge_checks()
        self._end_checks()
        self._rail_labels()
        self._attach_checks()
        self._render()

    # Rows ---------------------------------------------------------------

    def _bands(self) -> None:
        if self.grid.fields:
            self._frame_bands()
            return
        previous: Band | None = None
        for line, row in enumerate(self.grid.rows):
            body = row[self.grid.margin :]
            left, right = body.find("["), body.rfind("]")
            if left < 0:
                if "]" in body:
                    raise _error((line, self.grid.margin + right), "] without [")
                self.band_line[line] = None
                previous = None
                continue
            if right < left:
                raise _error((line, self.grid.margin + left), "[ without ]")
            left += self.grid.margin
            right += self.grid.margin
            name = self.grid.names.get(line)
            if name is None:
                if previous is None:
                    raise _error((line, left), "a row's first line needs its name")
                band = Band(
                    previous.name,
                    (*previous.lines, line),
                    previous.left,
                    previous.right,
                )
                if (left, right) != (previous.left, previous.right):
                    raise _moved(line, (left, right), previous)
                self.bands[-1] = band
            else:
                if any(b.name == name for b in self.bands):
                    raise _error((line, 0), f"row {name} appears twice")
                band = Band(name, (line,), left, right)
                self.bands.append(band)
            for other in range(line - len(band.lines) + 1, line + 1):
                self.band_line[other] = band
            self.brackets.update(((line, left), (line, right)))
            previous = band

    def _frame_bands(self) -> None:
        """The rows of frames side by side, where the margin has a field
        per frame, left to right: a field names the row that its frame
        starts on its line, whose brackets are the line's pair in the
        columns of the frame's rows so far, else the next pair that no row
        above goes on in, in the frames' order; an empty field, a frame
        that starts none, whose row on the line above goes on in a pair at
        its columns. The first field names the line instead, as a channel
        line is named, where the first frame starts no row there; a line
        where the count of pairs alone would say so is refused: where the
        first of the pairs that no row's columns so far hold, left of every
        other frame's rows, could be the first frame's or the next named
        frame's, no frame between them having rows. The frames' spans stand
        apart, left to right."""
        count = max(len(f) for f in self.grid.fields.values())
        previous: dict[int, Band] = {}
        # The columns of each frame's rows so far, which a pair in them is
        # the frame's.
        spans: dict[int, tuple[int, int]] = {}
        for line, row in enumerate(self.grid.rows):
            pairs = self._pairs(line, row)
            fields = self.grid.fields.get(line, ())
            padded = fields + ("",) * (count - len(fields))
            here: dict[int, tuple[int, int]] = {}
            unclaimed = list(pairs)
            for k, band in sorted(previous.items()):
                if not padded[k] and (band.left, band.right) in unclaimed:
                    here[k] = (band.left, band.right)
                    unclaimed.remove((band.left, band.right))
            starting = [k for k, f in enumerate(padded) if f]
            owned: dict[tuple[int, int], int] = {}
            for left, right in unclaimed:
                ks = [k for k, (lo, hi) in spans.items() if left <= hi and lo <= right]
                if len(ks) == 1:
                    owned[(left, right)] = ks[0]
            for (left, right), k in owned.items():
                if list(owned.values()).count(k) > 1:
                    raise _error(
                        (line, left),
                        "two rows of one frame stand on this line, in its columns: "
                        "a frame's rows stand one above the other",
                    )
                if k in starting:
                    continue
                if k in previous and k not in here:
                    raise _moved(line, (left, right), previous[k])
                raise _error(
                    (line, left),
                    "a row's first line needs its name, in its frame's field of the "
                    "margin",
                )
            rest = [pair for pair in unclaimed if pair not in owned]
            fresh = [k for k in starting if k not in owned.values()]
            # A pair fewer than the rows that the fields start: the first
            # field names the line, unless the first pair, left of every
            # other frame's rows, is the first frame's, as it is where a frame
            # between it and the next named frame has rows; where none has,
            # it could be either's, and only the count would decide.
            first = False
            if fresh[:1] == [0] and len(rest) == len(fresh) - 1 and rest:
                others = min((lo for k, (lo, _) in spans.items() if k), default=None)
                first = others is None or rest[0][1] < others
                if first and not any(k in spans for k in range(1, fresh[1])):
                    named = ", ".join(padded[k] for k in fresh)
                    raise _error(
                        (line, 0),
                        f"its margin starts rows {named}, but the line draws "
                        f"{len(rest)} {'pair' if len(rest) == 1 else 'pairs'} of "
                        f"brackets for them, the first of which could be "
                        f"{padded[0]}'s or {padded[fresh[1]]}'s: draw each row's "
                        f"brackets, or, where {padded[0]} names the line, leave "
                        f"its field empty, and the line is named after "
                        f"{padded[fresh[1]]}",
                    )
            if fresh[:1] == [0] and len(rest) == len(fresh) - 1 and not first:
                self.line_names[line] = padded[0]
                fresh = fresh[1:]
            if len(rest) > len(fresh):
                raise _error(
                    (line, rest[len(fresh)][0]),
                    "a row's first line needs its name, in its frame's field of the "
                    "margin",
                )
            if len(rest) < len(fresh):
                named = ", ".join(padded[k] for k in fresh)
                raise _error(
                    (line, 0),
                    f"its margin starts {'row' if len(fresh) == 1 else 'rows'} "
                    f"{named}, but the line draws no brackets for "
                    f"{'it' if len(fresh) == 1 else 'some of them'}: a field names "
                    "a row whose brackets stand on its line in its frame's "
                    "columns, the first field a line where its frame starts no row",
                )
            here |= {k: pair for pair, k in owned.items()}
            here |= dict(zip(fresh, rest, strict=True))
            ordered = [here[k] for k in sorted(here)]
            if ordered != sorted(ordered):
                raise _error(
                    (line, min(ordered)[0]),
                    "the rows on this line stand in another order than their "
                    "frames' fields: the frames stand left to right as the "
                    "margin's fields name them",
                )
            now: dict[int, Band] = {}
            for k in sorted(here):
                left, right = here[k]
                if k in previous and not padded[k]:
                    old = previous[k]
                    band = Band(old.name, (*old.lines, line), left, right, k)
                    self.bands[self.bands.index(old)] = band
                else:
                    name = padded[k]
                    if any(b.name == name for b in self.bands):
                        raise _error((line, 0), f"row {name} appears twice")
                    band = Band(name, (line,), left, right, k)
                    self.bands.append(band)
                now[k] = band
                self.brackets.update(((line, left), (line, right)))
                lo, hi = spans.get(k, (left, right))
                spans[k] = (min(lo, left), max(hi, right))
            previous = now
        for band in self.bands:
            for line in band.lines:
                self.bands_on.setdefault(line, []).append(band)
        for line in range(len(self.grid.rows)):
            on = sorted(self.bands_on.get(line, []), key=lambda b: b.frame)
            self.bands_on[line] = on
            self.band_line[line] = on[0] if on else None
        spans: dict[int, tuple[int, int]] = {}
        for band in self.bands:
            left, right = spans.get(band.frame, (band.left, band.right))
            spans[band.frame] = (min(left, band.left), max(right, band.right))
        missing = [k for k in range(count) if k not in spans]
        if missing:
            raise PictureError(
                f"the margin's field {missing[0] + 1} names no row: each frame "
                "starts a row"
            )
        self.spans = [spans[k] for k in range(count)]
        for k in range(count - 1):
            if self.spans[k][1] >= self.spans[k + 1][0]:
                first = next(b for b in self.bands if b.frame == k + 1)
                raise _error(
                    (first.lines[0], self.spans[k + 1][0]),
                    f"the frame of {first.name} stands in columns "
                    f"{self.spans[k + 1][0] + 1} to {self.spans[k + 1][1] + 1}, "
                    f"which the frame before it, to column {self.spans[k][1] + 1}, "
                    "reaches: each frame's rows stand in columns of their own, "
                    "left to right",
                )

    def _pairs(self, line: int, row: str) -> list[tuple[int, int]]:
        """The columns of each pair of brackets on ``line``, left to right."""
        pairs: list[tuple[int, int]] = []
        opened: int | None = None
        for col in range(self.grid.margin, len(row)):
            if row[col] == "[":
                if opened is not None:
                    raise _error((line, opened), "[ without ]")
                opened = col
            elif row[col] == "]":
                if opened is None:
                    raise _error((line, col), "] without [")
                pairs.append((opened, col))
                opened = None
        if opened is not None:
            raise _error((line, opened), "[ without ]")
        return pairs

    def _owned(self, frame: int) -> tuple[int, int]:
        """The columns in which ``frame``'s rails stand where frames stand
        side by side: its span, and beyond it on the outer side of the
        first frame and of the last."""
        left, right = self.spans[frame]
        if frame == 0:
            left = self.grid.margin
        if frame == len(self.spans) - 1:
            right = max((len(r) for r in self.grid.rows), default=0)
        return left, right

    def _frame_rails(self) -> dict[Cell, Band]:
        """Where frames stand side by side, each rail cell's row: on a
        row's line, every m1 (─) in its frame's columns (`_owned`), if one
        of them meets a bare net's word, the rail's name, and every ASCII
        rail (=) there; and in a gap between frames, those that go on from
        a rail's row's bracket, unbroken but by landings and the columns
        across them, to the next frame's span. Rails of two rows that meet
        are refused."""
        found: dict[Cell, Band] = {}
        rail = (glyphs.RAIL, glyphs.ASCII_RAIL)
        for line, bands in self.bands_on.items():
            row = self.grid.rows[line]
            for band in bands:
                lo, hi = self._owned(band.frame)
                cells = [
                    (line, c)
                    for c in range(max(lo, 0), min(hi, len(row) - 1) + 1)
                    if row[c] in rail and (line, c) not in self.text
                ]
                if not any(
                    self.grid.char(c) == glyphs.ASCII_RAIL or self._rail_neighbor(c)
                    for c in cells
                ):
                    continue
                for cell in cells:
                    found[cell] = band
        through = (
            set(glyphs.VERTICAL) | {glyphs.ASCII_VERTICAL} | set(_JOINTS) | set(rail)
        )
        for line, bands in self.bands_on.items():
            row = self.grid.rows[line]
            for band in bands:
                if not any(c[0] == line and b is band for c, b in found.items()):
                    continue
                for step, start in ((-1, band.left), (1, band.right)):
                    col = start + step
                    k = band.frame + step
                    stop = (
                        self.spans[k][0 if step > 0 else 1]
                        if 0 <= k < len(self.spans)
                        else None
                    )
                    while 0 <= col < len(row) and row[col] in through:
                        if stop is not None and (col - stop) * step >= 0:
                            break
                        cell = (line, col)
                        if row[col] in rail and cell not in self.text:
                            other = found.setdefault(cell, band)
                            if other is not band:
                                raise _error(
                                    cell,
                                    f"the rails of {other.name} and {band.name} meet: "
                                    "each row's rail stands at its own height; join "
                                    "them on another layer, between landings",
                                )
                        col += step
        return found

    # Words --------------------------------------------------------------

    def _words(self) -> None:
        for line, row in enumerate(self.grid.rows):
            body = row[: len(row)]
            for match in _WORD.finditer(body):
                start, end = match.start(), match.end() - 1
                if start < self.grid.margin or (line, start) in self.text:
                    continue
                word = match.group()
                # After a label, a v that a column meets is refused with it.
                if (
                    word == "v"
                    and not self._after_label(line, start)
                    and self._column_end((line, start), "u")
                ):
                    continue  # an ASCII ↓ ending the column above it
                if word == "v" and self._after_label(line, start):
                    continue  # an ASCII arrow, read with its label
                for col in range(start, end + 1):
                    self.text[(line, col)] = word
                self._word(line, start, end, word)

    def _column_end(self, cell: Cell, toward: Arm, *, lines_only: bool = False) -> bool:
        """Whether an arrow at ``cell`` ends a column on its ``toward``
        side: a column's line is drawn there, or, unless ``lines_only``, a
        joint that conducts to it."""
        ch = self.grid.char(_step(cell, toward))
        if (
            ch in glyphs.VERTICAL
            or ch in glyphs.CROSSINGS
            or ch in (glyphs.ASCII_VERTICAL, glyphs.ASCII_CROSSING)
        ):
            return True
        if lines_only:
            return False
        if ch in glyphs.JOIN_ARMS:
            return glyphs.OPPOSITE[toward] in glyphs.JOIN_ARMS[ch][1]
        return ch in glyphs.DIGITS or ch in _JOINTS

    def _ends_column(self, cell: Cell, mark: str) -> bool:
        """Whether ``mark``, an up or down arrow apart from a label's word,
        could also end a column at the cell's edge: it is on the picture's
        first or last line, the way it points, and the column's line is
        drawn on the side it points from."""
        rows = self.grid.rows
        beyond: range
        if mark in (glyphs.UP, glyphs.ASCII_UP):
            toward: Arm = "d"
            beyond = range(cell[0])
        elif mark in (glyphs.DOWN, glyphs.ASCII_DOWN):
            toward = "u"
            beyond = range(cell[0] + 1, len(rows))
        else:
            return False
        if any(rows[line][self.grid.margin :].strip() for line in beyond):
            return False
        return self._column_end(cell, toward, lines_only=True)

    def _after_label(self, line: int, col: int) -> bool:
        row = self.grid.rows[line]
        before = row[:col].rstrip()
        last = before.split()[-1] if before.split() else ""
        return bool(before) and bool(_BUNDLE.search(last) or _TERMINAL.fullmatch(last))

    def _word(self, line: int, start: int, end: int, word: str) -> None:
        row = self.grid.rows[line]
        if word.startswith("@"):
            # A port marked ↕ (ASCII :) against its word exports the whole
            # column it stands beside, from end to end.
            if row[end + 1 : end + 2] in (glyphs.BOTH, glyphs.ASCII_BOTH):
                self.text[(line, end + 1)] = word
                self.labels.append(
                    Label("port", word, line, start, end, "both", span=(start, end + 1))
                )
                return
            self.labels.append(Label("port", word, line, start, end, span=(start, end)))
            return
        if word.endswith(glyphs.ASCII_DOWN) and _BUNDLE.fullmatch(word[:-1]):
            raise _error(
                (line, start),
                f"{word} reads as one word: write {word[:-1]}{glyphs.DOWN}, or "
                f"in ASCII {word[:-1]} {glyphs.ASCII_DOWN}",
            )
        if _TERMINAL.fullmatch(word):
            self._terminal(line, start, end, word)
            return
        if not _BUNDLE.fullmatch(word):
            # A rail's net, decided once runs are known; anything else is an error.
            self.labels.append(Label("rail", word, line, start, end, span=(start, end)))
            return
        arrow: Arrow | None = None
        diode = False
        span_end = end
        after = row[end + 1 : end + 3]
        if after == glyphs.DIODE + "g":
            diode, span_end = True, end + 2
        elif after in (glyphs.BOTH + "g", glyphs.ASCII_BOTH + "g"):
            raise _error((line, start), "a diode connection is written net.sd+g")
        else:
            offset = 1 if after[:1] == " " else 0
            mark = row[end + 1 + offset : end + 2 + offset]
            following = row[end + 2 + offset : end + 3 + offset]
            if offset and self._ends_column((line, end + 2), mark):
                glyph = (
                    glyphs.UP if mark in (glyphs.UP, glyphs.ASCII_UP) else glyphs.DOWN
                )
                raise _error(
                    (line, start),
                    f"{word} {mark}: an arrow a space after a label, at a column's "
                    "end, could be the label's or the column's: write the label's "
                    f"against its word, {word}{glyph}, or move the label away from "
                    "the column's arrow",
                )
            if mark in (glyphs.UP, glyphs.ASCII_UP):
                arrow, span_end = "up", end + 1 + offset
            elif mark == glyphs.DOWN or (
                mark == glyphs.ASCII_DOWN and following in ("", " ")
            ):
                arrow, span_end = "down", end + 1 + offset
            elif mark in (glyphs.BOTH, glyphs.ASCII_BOTH):
                arrow, span_end = "both", end + 1 + offset
        for col in range(end + 1, span_end + 1):
            self.text[(line, col)] = word
        if self.spans and not any(lo <= start <= hi for lo, hi in self.spans):
            raise _error(
                (line, start),
                f"{word} stands outside every frame's columns, from its rows' "
                "leftmost bracket to their rightmost: a label names its own "
                "frame's rows' contacts",
            )
        self.labels.append(
            Label("bundle", word, line, start, end, arrow, diode, (start, span_end))
        )

    def _terminal(self, line: int, start: int, end: int, word: str) -> None:
        """A passive device's terminal, ``R1.a``: within a row's brackets,
        whose row is a passive row, which the expansion checks. It has no
        arrow, as nothing escapes from a terminal: a via that touches it
        lands on it, and a run that touches it starts at it."""
        row = self.grid.rows[line]
        after = row[end + 1 : end + 4]
        marks = (
            glyphs.UP,
            glyphs.DOWN,
            glyphs.BOTH,
            glyphs.ASCII_UP,
            glyphs.ASCII_BOTH,
        )
        apart = after[:1] == " " and (
            after[1:2] in marks
            or (after[1:2] == glyphs.ASCII_DOWN and after[2:3] in ("", " "))
        )
        if after[:1] in marks or apart:
            raise _error(
                (line, start),
                f"{word} names a passive device's terminal, which has no arrow, as "
                "nothing escapes from it: a via that touches it lands on it, and "
                "a run that touches it starts at it",
            )
        bands = self.bands_on.get(line) or [self.band_line.get(line)]
        if not any(b is not None and b.left < start <= end < b.right for b in bands):
            raise _error(
                (line, start),
                f"{word} names a passive device's terminal, which stands within "
                "its row's brackets, on the row's lines",
            )
        self.labels.append(Label("terminal", word, line, start, end, span=(start, end)))

    # Glyphs -------------------------------------------------------------

    def _glyph_cells(self) -> None:
        # On a row's line where m1 meets a bare net word, all of the m1 is
        # that rail, wherever vias and columns interrupt it.
        rail_lines = {
            cell[0]
            for cell in self.cells()
            if self.grid.char(cell) == glyphs.RAIL
            and cell not in self.text
            and self.band_line.get(cell[0]) is not None
            and self._rail_neighbor(cell)
        }
        # Where frames stand side by side, each row's rail is its own, on
        # a line that other frames' rows may share (_frame_rails).
        if self.grid.fields:
            self.rail_of = self._frame_rails()
        written_ends: list[Cell] = []
        for cell in self.cells():
            if cell in self.text or cell in self.brackets:
                continue
            ch = self.grid.char(cell)
            band = self.band_line.get(cell[0])
            if ch in glyphs.HORIZONTAL:
                if ch == glyphs.RAIL and self._on_rail(cell, rail_lines):
                    self.rail_cells.add(cell)
                else:
                    self.h[cell] = glyphs.HORIZONTAL[ch]
            elif ch in glyphs.VERTICAL:
                self.v[cell] = glyphs.VERTICAL[ch]
            elif ch == glyphs.ASCII_HORIZONTAL:
                self.h[cell] = None
            elif ch == glyphs.ASCII_VERTICAL:
                self.v[cell] = None
            elif ch == glyphs.ASCII_RAIL:
                if band is None or (self.grid.fields and cell not in self.rail_of):
                    raise _error(cell, "= draws a tap's rail, inside a row's brackets")
                self.rail_cells.add(cell)
            elif ch in (glyphs.VIA, glyphs.ASCII_JOINT):
                self.joints[cell] = ("via", None, None)
            elif ch in (glyphs.LANDING, glyphs.ASCII_LANDING):
                self.joints[cell] = ("landing", None, None)
            elif ch in glyphs.JOIN_ARMS:
                family, arms = glyphs.JOIN_ARMS[ch]
                self.joints[cell] = ("bend", arms, family)
            elif ch == glyphs.ASCII_CROSSING or ch in glyphs.CROSSINGS:
                if self._beside_rail(cell, rail_lines):
                    raise _error(
                        cell,
                        "a column across a rail is drawn in its own line; the rail "
                        "shows on both sides",
                    )
                self.h[cell] = None
                self.v[cell] = None
                self.crossings.add(cell)
            elif ch in glyphs.DIGITS:
                self._digit(cell, glyphs.layer_of_digit(ch))
            elif ch.isdigit():
                raise _error(cell, f"layer digits are {', '.join(glyphs.DIGITS)}")
            elif ch in glyphs.EDGE_ARROWS and self._rail_edge(cell, rail_lines):
                # A rail's last cell: the rail goes on to the cell's edge.
                self.rail_cells.add(cell)
                self.rail_edges[cell] = glyphs.EDGE_ARROWS[ch]
                if self.grid.fields:
                    self.rail_of[cell] = self._rail_inside(cell)
            elif ch in glyphs.EDGE_ARROWS:
                # A run's last cell, which _edge_checks places.
                side = glyphs.EDGE_ARROWS[ch]
                self.edges[cell] = side
                if side in ("top", "bottom"):
                    self.v[cell] = None
                else:
                    self.h[cell] = None
            elif ch in (glyphs.END, glyphs.ASCII_END):
                # A run's last cell, which the run beside it turns once
                # every cell is read, and _end_checks places.
                written_ends.append(cell)
            elif ch in (glyphs.BOTH, glyphs.ASCII_BOTH):
                raise _error(cell, f"{ch!r} must follow a bundle label")
            else:
                raise _error(cell, f"unknown character {ch!r}")
        # Each end is turned by what conducts around it, other ends aside,
        # so that two ends side by side read alike in either order.
        turned = {cell: self._written_end(cell) for cell in written_ends}
        for cell, way in turned.items():
            self.ends[cell] = way
            (self.h if way in "lr" else self.v)[cell] = None

    def _end_mark(self, cell: Cell) -> str:
        """An end at nothing as an error names it: as written."""
        ch = self.grid.char(cell)
        return ch if ch == glyphs.END else f"an end, {ch},"

    def _written_end(self, cell: Cell) -> Arm:
        """The way the run goes out at an end at nothing, ◦ (ASCII `.`):
        the end touches that run alone, which says it."""
        order: tuple[Arm, ...] = ("r", "l", "d", "u")
        ways = [
            way
            for way in order
            if self._conducts(_step(cell, glyphs.OPPOSITE[way]), way)
        ]
        mark = self._end_mark(cell)
        if not ways:
            raise _error(
                cell,
                f"{mark} ends no run: an end at nothing is the last cell of the "
                "one run it touches",
            )
        if len(ways) > 1:
            if any(_step(cell, glyphs.OPPOSITE[way]) in self.joints for way in ways):
                raise _error(
                    cell,
                    f"{mark} touches a via or a bend: an end at nothing stands "
                    "apart from them; leave a space, or draw the run on to it "
                    "without an end",
                )
            if glyphs.OPPOSITE[ways[0]] in ways:
                raise _error(
                    cell,
                    f"{mark} is in the middle of a run: an end at nothing is a "
                    "run's last cell",
                )
            raise _error(
                cell,
                f"{mark} touches the ends of two runs: it ends one, apart from "
                "the other",
            )
        return ways[0]

    def _on_rail(self, cell: Cell, rail_lines: set[int]) -> bool:
        """Whether m1 (─) at ``cell`` is a rail: on a rail's line, or where
        frames stand side by side, a row's rail (_frame_rails)."""
        if self.grid.fields:
            return cell in self.rail_of
        return cell[0] in rail_lines

    def _beside_rail(self, cell: Cell, rail_lines: set[int]) -> bool:
        """Whether a crossing would cross a rail: rail on either side of it."""
        line, col = cell
        for beside in ((line, col - 1), (line, col + 1)):
            side = self.grid.char(beside)
            if side == glyphs.ASCII_RAIL or (
                side == glyphs.RAIL and self._on_rail(beside, rail_lines)
            ):
                return True
        return False

    def _rail_neighbor(self, cell: Cell) -> bool:
        """Unicode m1 on a tap band beside a bare net word, or a port's
        (`@vss`), is the native rail."""
        line, col = cell
        row = self.grid.rows[line]
        for step in (-1, 1):
            c = col
            while 0 <= c < len(row) and row[c] == glyphs.RAIL:
                c += step
            if 0 <= c < len(row) and row[c] == " ":
                c += step
            word = self.text.get((line, c))
            if word is not None and "." not in word and word != "@":
                return True
        return False

    def _rail_edge(self, cell: Cell, rail_lines: set[int]) -> bool:
        """Whether ← or → at ``cell`` ends a rail: on a rail's line, with
        the rail drawn on its inner side, through a row's bracket and a
        landing at the rail's end."""
        side = glyphs.EDGE_ARROWS[self.grid.char(cell)]
        if side not in ("left", "right") or self.band_line.get(cell[0]) is None:
            return False
        nxt = self._inner(cell)
        inner = self.grid.char(nxt)
        if self.grid.fields:
            # Where frames stand side by side, a row's rail, ASCII or not.
            return inner in (glyphs.RAIL, glyphs.ASCII_RAIL) and nxt in self.rail_of
        return inner == glyphs.ASCII_RAIL or (
            inner == glyphs.RAIL and self._on_rail(nxt, rail_lines)
        )

    def _inner(self, cell: Cell) -> Cell:
        """The cell that ← or → at ``cell`` takes on to the cell's edge, if
        it ends a rail: the next one inward, past a row's bracket and a
        landing at the rail's end."""
        line, col = cell
        step = 1 if glyphs.EDGE_ARROWS[self.grid.char(cell)] == "left" else -1
        nxt = (line, col + step)
        if nxt in self.brackets:
            nxt = (line, nxt[1] + step)
        if self.grid.char(nxt) in (glyphs.VIA, glyphs.ASCII_JOINT):
            nxt = (line, nxt[1] + step)
        return nxt

    def _rail_inside(self, cell: Cell) -> Band:
        """Where frames stand side by side, the row whose rail an arrow at
        ``cell`` takes to the cell's edge: the rail inside it, past a
        bracket and a landing (`_rail_edge`, which found it)."""
        inner = self._inner(cell)
        if inner not in self.rail_of:
            raise _error(cell, "an arrow at a rail's end takes no row's rail")
        return self.rail_of[inner]

    def _digit(self, cell: Cell, layer: str) -> None:
        line, col = cell
        left, right = self.grid.char((line, col - 1)), self.grid.char((line, col + 1))
        runs = (
            "-+*"
            + "".join(glyphs.HORIZONTAL)
            + "".join(glyphs.CROSSINGS)
            + "".join(_JOINTS)
        )
        if left in runs or right in runs or left.isdigit() or right.isdigit():
            self.h[cell] = layer
        else:
            self.v[cell] = layer

    def _inline_ports(self) -> None:
        """A port written inside a run: the run continues through its word."""
        for label in self.labels:
            if label.kind != "port":
                continue
            left = (label.line, label.start - 1)
            right = (label.line, label.end + 1)
            if self._conducts(left, "r") and self._conducts(right, "l"):
                for col in range(label.start, label.end + 1):
                    self.h[(label.line, col)] = None

    def _conducts(self, cell: Cell, arm: Arm) -> bool:
        if arm in "lr":
            if cell in self.h:
                return True
        elif cell in self.v:
            return True
        joint = self.joints.get(cell)
        if joint is None:
            return False
        kind, arms, _ = joint
        return kind in ("via", "landing") or (arms is not None and arm in arms)

    def _resolve_crossings(self) -> None:
        """A run passing under others may be hidden by their glyphs: a
        vertical run continues through a stack of horizontal glyphs if it
        resumes beyond them, or ends there at a label or a via, or leaves the
        picture at its top or bottom edge; likewise across. It may end hidden
        only where the crossing shows both lines (see _render). Two vias a line
        apart don't connect through a run between them."""
        lines = len(self.grid.rows)
        for vertical in (True, False):
            mine, theirs = (self.v, self.h) if vertical else (self.h, self.v)
            ways: tuple[Arm, Arm] = ("u", "d") if vertical else ("l", "r")
            for cell in list(mine):
                for way in ways:
                    nxt = _step(cell, way)
                    stack: list[Cell] = []
                    while nxt in theirs and nxt not in mine:
                        stack.append(nxt)
                        nxt = _step(nxt, way)
                    if not stack:
                        continue
                    leaves = vertical and not 0 <= nxt[0] < lines
                    if leaves or nxt in mine or nxt in self.text or nxt in self.joints:
                        hidden = next((c for c in stack if c in self.text), None)
                        if hidden is not None:
                            raise _error(hidden, "a run crosses a label; move one")
                        hidden = next((c for c in stack if c in self.edges), None)
                        if hidden is not None and leaves and hidden == stack[-1]:
                            # The column ends at the picture's edge, at an
                            # arrow of the other direction.
                            raise _error(
                                hidden,
                                f"{glyphs.EDGE_GLYPH[self.edges[hidden]]} ends a "
                                "vertical run, whose ends take ↑ or ↓",
                            )
                        if hidden is not None:
                            raise _error(hidden, "a run crosses an arrow; move one")
                        hidden = next((c for c in stack if c in self.ends), None)
                        if hidden is not None:
                            raise _error(hidden, "a run crosses an end; move one")
                        for c in stack:
                            mine[c] = None
                            self.crossings.add(c)
        # Brackets let a horizontal run leave its row.
        for cell in self.brackets:
            line, col = cell
            if self._conducts((line, col - 1), "r") and self._conducts(
                (line, col + 1), "l"
            ):
                self.h[cell] = None

    # Runs ---------------------------------------------------------------

    def _follow_runs(self) -> None:
        seen: set[tuple[Cell, bool]] = set()
        for horizontal, cells in ((True, self.h), (False, self.v)):
            for cell in sorted(cells):
                if (cell, horizontal) in seen:
                    continue
                back: Arm = "l" if horizontal else "u"
                ahead: Arm = "r" if horizontal else "d"
                prev = _step(cell, back)
                if prev in cells:
                    continue  # not the first cell of its run
                run_cells = [cell]
                current = cell
                while _step(current, ahead) in cells:
                    current = _step(current, ahead)
                    run_cells.append(current)
                for c in run_cells:
                    seen.add((c, horizontal))
                start = prev if prev in self.joints else None
                after = _step(current, ahead)
                end = after if after in self.joints else None
                layer = self._run_layer(run_cells, horizontal)
                self.runs.append(
                    Run(len(self.runs), horizontal, layer, tuple(run_cells), start, end)
                )

    def _run_layer(self, cells: list[Cell], horizontal: bool) -> str:
        explicit = self.h if horizontal else self.v
        layers = {
            explicit[c]
            for c in cells
            if explicit[c] is not None and c not in self.crossings
        }
        if not layers:
            # A crossing's glyph shows the upper of its two layers only.
            layers = {explicit[c] for c in cells if explicit[c] is not None}
        layers = {layer for layer in layers if layer is not None}
        if len(layers) > 1:
            raise _error(cells[0], f"a run has several layers {sorted(layers)}")
        return layers.pop() if layers else self.default[horizontal]

    def _resolve_nodes(self) -> None:
        for cell, (kind, arms, family) in self.joints.items():
            attached: dict[Arm, str] = {}
            for run in self.runs:
                # A run that starts at the joint lies to its right, or below it.
                if run.start == cell:
                    attached["r" if run.horizontal else "d"] = run.layer
                if run.end == cell:
                    attached["l" if run.horizontal else "u"] = run.layer
            for arm in ("l", "r", "u", "d"):
                other = _step(cell, arm)
                if other in self.joints:
                    raise _error(
                        cell,
                        "two vias touch; separate them with a run if they connect, "
                        "or a space if they don't",
                    )
            if kind == "landing":
                # Always a via, whatever meets it: it lands a column on a
                # track, which the expansion checks it stands on.
                self.nodes[cell] = Node(cell, True, attached, landing=True)
                continue
            if kind == "bend":
                assert arms is not None and family is not None
                if set(attached) != set(arms):
                    raise _error(cell, "a bend's arms don't meet runs on every side")
                layers = set(attached.values())
                if len(layers) != 1 or glyphs.FAMILY[next(iter(layers))] != family:
                    raise _error(
                        cell, "a bend joins runs of one layer, drawn in its style"
                    )
                self.nodes[cell] = Node(cell, False, attached)
                continue
            layers = set(attached.values())
            if (
                len(layers) == 1
                and len(attached) >= 2
                and frozenset(attached)
                not in (
                    frozenset("lr"),
                    frozenset("ud"),
                )
            ):
                # A written joint between runs of one layer is a bend.
                self.nodes[cell] = Node(cell, False, attached)
            else:
                self.nodes[cell] = Node(cell, True, attached)
        for run in self.runs:
            for cell in (run.start, run.end):
                if cell is not None and cell not in self.nodes:
                    raise _error(cell, "a run ends at an unknown joint")

    def _edge_checks(self) -> None:
        """Each arrow alone at a run's end is its run's last cell, pointing
        away from the run, out of the picture, where it stands at the
        picture's edge."""
        for cell, side in sorted(self.edges.items()):
            vertical = side in ("top", "bottom")
            glyph = glyphs.EDGE_GLYPH[side]
            run = next(
                r for r in self.runs if r.horizontal != vertical and cell in r.cells
            )
            first = side in ("top", "left")
            outer, inner = (run.first, run.last) if first else (run.last, run.first)
            beyond, within = (run.start, run.end) if first else (run.end, run.start)
            if len(run.cells) == 1 and beyond is None and within is None:
                across: tuple[Arm, Arm] = ("l", "r") if vertical else ("u", "d")
                if any(
                    self._conducts(_step(cell, arm), glyphs.OPPOSITE[arm])
                    for arm in across
                ):
                    other = "horizontal" if vertical else "vertical"
                    ends = "← or →" if vertical else "↑ or ↓"
                    raise _error(
                        cell, f"{glyph} ends a {other} run, whose ends take {ends}"
                    )
                raise _error(
                    cell, f"{glyph} ends no run: an arrow is a run's last cell"
                )
            if cell == inner and (len(run.cells) > 1 or beyond is not None):
                raise _error(
                    cell,
                    f"{glyph} points into its run: an arrow at a run's end points "
                    "away from it, out of the picture",
                )
            if cell != outer:
                raise _error(
                    cell,
                    f"{glyph} is in the middle of its run: an arrow is a run's last "
                    "cell",
                )
        if not self.edges and not self.rail_edges:
            return
        bounds = _bounds(
            self.runs, self.nodes.keys(), self.labels, self.bands, self.rail_cells
        )
        for cell, side in sorted({**self.edges, **self.rail_edges}.items()):
            problem = _off_edge(cell, side, bounds)
            if problem:
                raise _error(cell, problem)

    def _end_checks(self) -> None:
        """Each end at nothing is its run's last cell, the way the run goes
        out, which leaves a via or a bend and touches no label. (What
        touches it beside its run, _written_end refuses.)"""
        for cell, outward in sorted(self.ends.items()):
            glyph = self._end_mark(cell)
            horizontal = outward in "lr"
            run = next(
                r for r in self.runs if r.horizontal == horizontal and cell in r.cells
            )
            last = outward in "rd"
            outer = run.last if last else run.first
            within = run.start if last else run.end
            if cell != outer:
                # A run hidden under a column beyond it, or let through a
                # row's bracket, goes on past the end.
                raise _error(
                    cell,
                    f"{glyph} is in the middle of a run: an end at nothing is a "
                    "run's last cell",
                )
            if within is None:
                raise _error(
                    cell,
                    f"{glyph} ends a run that leaves no via or bend: a run that ends "
                    "at nothing leaves one at its other end",
                )
            nxt = _step(cell, outward)
            near = [nxt]
            if horizontal and self.grid.char(nxt) == " ":
                near.append(_step(nxt, outward))
            if any(c in self.text for c in near):
                raise _error(
                    cell,
                    f"{glyph} touches a label: a run that ends at a label is drawn "
                    "to it without an end; move one",
                )

    def _rail_labels(self) -> None:
        # A port's word beside a rail, on its line, names the rail and
        # exports it.
        for i, label in enumerate(self.labels):
            if label.kind == "port" and label.text != "@" and "." not in label.text:
                if self.band_line.get(label.line) is not None and any(
                    (label.line, col) in self.rail_cells
                    for col in (
                        label.start - 1,
                        label.start - 2,
                        label.end + 1,
                        label.end + 2,
                    )
                ):
                    self.labels[i] = replace(label, kind="rail")
        if self.grid.fields:
            self._frame_rail_labels()
            return
        # The kept form draws a rail and m1 alike, as ─: a rail's line holds
        # nothing else of m1, and names the rail's net.
        rail_lines = {cell[0] for cell in self.rail_cells}
        for run in self.runs:
            if run.horizontal and run.layer == "m1" and run.first[0] in rail_lines:
                raise _error(run.first, "m1 shares a line with a rail; move one")
        named = {lb.line for lb in self.labels if lb.kind == "rail"}
        for line in sorted(rail_lines - named):
            first = min(cell for cell in self.rail_cells if cell[0] == line)
            raise _error(first, "a rail needs its net's name on its line")
        for cell in self.rail_cells:
            self.rails[cell] = ""
            band = self.band_line.get(cell[0])
            if band is not None:
                self.rail_of[cell] = band
        for i, label in enumerate(self.labels):
            if label.kind != "rail":
                continue
            band = self.band_line.get(label.line)
            # The rail meets its name, or a space before it, as the kept form
            # reads it: nothing else may stand between them.
            near = {
                (label.line, col + step * (gap + 1))
                for col, step in ((label.start, -1), (label.end, 1))
                for gap in (0, 1)
                if gap == 0 or self.grid.char((label.line, col + step)) == " "
            }
            if band is None or not near & self.rail_cells:
                raise _error(
                    (label.line, label.start),
                    f"{label.text!r} is neither net.sd, net.g, @port, a rail's net "
                    "nor a passive terminal (R1.a)",
                )
            for cell in self.rail_cells:
                if cell[0] == label.line:
                    self.rails[cell] = label.net
            self.labels[i] = label

    def _frame_rail_labels(self) -> None:
        """`_rail_labels` where frames stand side by side: each row's rail
        is named by a word beside it on its line, and in its frame's
        columns, which hold no other m1 on that line; another frame's may,
        and a gap beside the rail's frame only where the m1 goes on from
        the bracket of a row on the line with no rail there."""
        rails: dict[tuple[str, int], list[Cell]] = {}
        for cell, band in self.rail_of.items():
            rails.setdefault((band.name, cell[0]), []).append(cell)
        owned = {
            (line, band.frame): self._owned(band.frame)
            for (name, line), _ in rails.items()
            for band in self.bands
            if band.name == name
        }
        # On a rail's line, the columns of the gaps beside its frame, with
        # the frame's edge there, and the brackets of the line's rows with
        # no rail there.
        gaps: dict[int, list[tuple[str, range, int]]] = {}
        brackets: dict[int, set[int]] = {}
        for band in self.bands:
            for line in band.lines:
                if (band.name, line) not in rails:
                    brackets.setdefault(line, set()).update((band.left, band.right))
                    continue
                left, right = self.spans[band.frame]
                if band.frame > 0:
                    columns = range(self.spans[band.frame - 1][1] + 1, left)
                    gaps.setdefault(line, []).append((band.name, columns, left))
                if band.frame + 1 < len(self.spans):
                    columns = range(right + 1, self.spans[band.frame + 1][0])
                    gaps.setdefault(line, []).append((band.name, columns, right))
        for run in self.runs:
            if not run.horizontal or run.layer != "m1":
                continue
            line = run.first[0]
            for (at, frame), (lo, hi) in owned.items():
                if at == line and any(lo <= c <= hi for _, c in run.cells):
                    raise _error(run.first, "m1 shares a line with a rail; move one")
            if any(c in brackets.get(line, ()) for _, c in run.cells):
                continue
            beside = [
                (abs(cell[1] - edge), cell, name)
                for name, columns, edge in gaps.get(line, ())
                for cell in run.cells
                if cell[1] in columns
            ]
            if beside:
                _, cell, name = min(beside)
                raise _error(
                    cell,
                    f"m1 in the gap beside {name}'s rail, on its line, would "
                    "stand beside the rail: in a gap between frames, a rail goes "
                    "on from its row's bracket, unbroken but by its landings and "
                    "the columns across it, and other m1 on its line only from "
                    "the bracket of a row with no rail there; take the rail on "
                    "to the wire, or draw the wire on another line or layer",
                )
        for cell in self.rail_cells:
            self.rails[cell] = ""
        for i, label in enumerate(self.labels):
            if label.kind != "rail":
                continue
            near = {
                (label.line, col + step * (gap + 1))
                for col, step in ((label.start, -1), (label.end, 1))
                for gap in (0, 1)
                if gap == 0 or self.grid.char((label.line, col + step)) == " "
            }
            touched = sorted(c for c in near if c in self.rail_of)
            if not touched:
                raise _error(
                    (label.line, label.start),
                    f"{label.text!r} is neither net.sd, net.g, @port, a rail's net "
                    "nor a passive terminal (R1.a)",
                )
            band = self.rail_of[touched[0]]
            for cell in rails[(band.name, label.line)]:
                self.rails[cell] = label.net
        for (_, line), cells in sorted(rails.items(), key=lambda kv: min(kv[1])):
            if not any(self.rails[c] for c in cells):
                raise _error(min(cells), "a rail needs its net's name on its line")

    def _attach_checks(self) -> None:
        for run in self.runs:
            ends: tuple[tuple[Cell | None, Cell, Arm], ...] = (
                (run.start, run.first, "l" if run.horizontal else "u"),
                (run.end, run.last, "r" if run.horizontal else "d"),
            )
            for node, end, outward in ends:
                if node is not None:
                    continue
                if self._free_end_ok(end, outward):
                    continue
                raise _error(
                    end, "a run ends at nothing: draw a via, a label or a port"
                )

    def _free_end_ok(self, cell: Cell, outward: Arm) -> bool:
        if cell in self.edges:
            return True  # an arrow: the run goes on to the cell's edge
        if cell in self.ends:
            return True  # an end at nothing, where its image is
        nxt = _step(cell, outward)
        if nxt in self.text:
            return True
        if outward in "lr":
            beyond = _step(nxt, outward)
            return self.grid.char(nxt) == " " and beyond in self.text
        # A vertical run may leave the picture at its top or bottom edge, to
        # continue in a stacked picture.
        return nxt[0] < 0 or nxt[0] >= len(self.grid.rows) or nxt in self.text

    # Kept form ----------------------------------------------------------

    def _render(self) -> None:
        for run in self.runs:
            glyph = (
                glyphs.HORIZONTAL_GLYPH[run.layer]
                if run.horizontal
                else glyphs.VERTICAL_GLYPH[run.layer]
            )
            for cell in run.cells:
                if cell in self.text or cell in self.brackets:
                    continue
                if cell in self.crossings:
                    continue
                if cell in self.edges:
                    self.glyphs[cell] = glyphs.EDGE_GLYPH[self.edges[cell]]
                    continue
                if cell in self.ends:
                    self.glyphs[cell] = glyphs.END
                    continue
                self.glyphs[cell] = glyph
        hiding: dict[Cell, Run] = {}
        # A crossing glyph that shows both lines says neither's layer, so a
        # run must show its layer in a cell of its own. So must a run that
        # ends in an arrow or at nothing.
        drawn = (
            self.crossings
            | self.text.keys()
            | self.brackets
            | self.edges.keys()
            | self.ends.keys()
        )
        shown = {r.index for r in self.runs if any(c not in drawn for c in r.cells)}
        marks = {cell: glyphs.EDGE_GLYPH[side] for cell, side in self.edges.items()}
        marks.update(dict.fromkeys(self.ends, glyphs.END))
        for cell, mark in sorted(marks.items()):
            run = next(r for r in self.runs if cell in r.cells)
            if run.index not in shown:
                raise _error(
                    cell,
                    f"{mark} says no layer, and no other cell of its run shows one: "
                    "draw the run a cell longer, in its layer's line",
                )
        for cell in self.crossings:
            layers = [run for run in self.runs if cell in run.cells]
            upper = max(layers, key=lambda r: glyphs.layer_index(r.layer))
            if len({r.layer for r in layers}) < len(layers):
                raise _error(
                    cell, f"{upper.layer} crosses itself; join it with a via or a bend"
                )
            written = self.grid.char(cell)
            if written in glyphs.CROSSINGS and any(
                r.index not in shown for r in layers
            ):
                raise _error(
                    cell,
                    f"a run through {written} has no other cell to show its layer: "
                    "draw it longer, or, if it is the upper run, draw its own line "
                    "here",
                )
            vertical = [glyphs.FAMILY[r.layer] for r in layers if not r.horizontal]
            horizontal = [glyphs.FAMILY[r.layer] for r in layers if r.horizontal]
            glyph = None
            if vertical and horizontal and all(r.index in shown for r in layers):
                glyph = glyphs.CROSSING_GLYPH.get((vertical[0], horizontal[0]))
            if glyph is None:
                hiding[cell] = upper
                glyph = (
                    glyphs.HORIZONTAL_GLYPH[upper.layer]
                    if upper.horizontal
                    else glyphs.VERTICAL_GLYPH[upper.layer]
                )
            if written in glyphs.CROSSINGS and written != glyph:
                lower = min(layers, key=lambda r: glyphs.layer_index(r.layer))
                raise _error(
                    cell,
                    f"{lower.layer} under {upper.layer} is drawn {glyph}, not {written}",
                )
            self.glyphs[cell] = glyph
        # A run that ends out of sight looks joined to the run hiding it.
        for run in self.runs:
            for end in (run.first, run.last):
                upper = hiding.get(end)
                if upper is not None and upper is not run:
                    raise _error(
                        end,
                        f"{run.layer} ends hidden under {upper.layer}, so it looks "
                        "joined to it; let it show on both sides of the crossing, end "
                        "it before the crossing, or draw a via if they connect",
                    )
        for cell, node in self.nodes.items():
            if node.landing:
                self.glyphs[cell] = glyphs.LANDING
            elif node.via:
                self.glyphs[cell] = glyphs.VIA
            else:
                layer = next(iter(node.arms.values()))
                self.glyphs[cell] = glyphs.JOIN_GLYPH[
                    (glyphs.FAMILY[layer], frozenset(node.arms))
                ]
        for cell in self.rail_cells:
            self.glyphs[cell] = glyphs.RAIL
        for cell, side in self.rail_edges.items():
            self.glyphs[cell] = glyphs.EDGE_GLYPH[side]


Bounds = tuple[int, int, int, int]  # first and last line, first and last column


def _bounds(
    runs: Iterable[Run],
    nodes: Iterable[Cell],
    labels: Iterable[Label],
    bands: Iterable[Band],
    rails: Iterable[Cell],
) -> Bounds:
    """The lines and columns of everything drawn: runs, vias, bends,
    labels, rows' brackets and rails, but not names in the margin, the
    header or comments."""
    cells = [c for run in runs for c in run.cells]
    cells += nodes
    cells += rails
    for label in labels:
        cells += [(label.line, label.span[0]), (label.line, label.span[1])]
    for band in bands:
        cells += [(line, col) for line in band.lines for col in (band.left, band.right)]
    lines = [line for line, _ in cells]
    cols = [col for _, col in cells]
    return min(lines), max(lines), min(cols), max(cols)


def _off_edge(cell: Cell, side: Side, bounds: Bounds) -> str:
    """Why an arrow at ``cell``, ending its run at the cell's ``side`` edge,
    isn't at the picture's edge on that side, or ""."""
    top, bottom, left, right = bounds
    edge, at = {
        "top": ("first line", top),
        "bottom": ("last line", bottom),
        "left": ("leftmost column", left),
        "right": ("rightmost column", right),
    }[side]
    if (cell[0] if side in ("top", "bottom") else cell[1]) == at:
        return ""
    where = f"line {at + 1}" if side in ("top", "bottom") else f"column {at + 1}"
    return (
        f"{glyphs.EDGE_GLYPH[side]} isn't on the picture's {edge}, {where}: an arrow "
        f"says that its run goes on to the cell's {side} edge, so it stands where "
        "nothing is drawn beyond it"
    )


def _step(cell: Cell, arm: Arm) -> Cell:
    dl, dc = glyphs.STEP[arm]
    return (cell[0] + dl, cell[1] + dc)


# What labels touch ------------------------------------------------------


@dataclass
class Attached:
    """What a label touches, on ``side`` of it: a run (by one of its ends,
    or for a port, the run it stands in or beside) or a via."""

    label: Label
    side: Arm  # from the label towards what it touches
    run: Run | None = None
    node: Cell | None = None


def attachments(picture: Picture) -> list[Attached]:
    """What each label touches: a run's free end, or a via. A port drawn in
    an overlay touches the overlay's runs only, but may stand beside a column
    of either picture. The kept form keeps these when it attaches a label's
    arrow (_kept_arrows)."""
    found: list[Attached] = []
    p = picture
    free_first = {(r.overlaid, r.first): r for r in p.runs if r.start is None}
    free_last = {(r.overlaid, r.last): r for r in p.runs if r.end is None}
    for label in p.labels:
        if label.kind == "rail":
            continue
        line = label.line
        start, end = label.span
        own = label.overlaid
        if label.kind == "port":
            start, end = label.start, label.span[1]
            inline = [
                r
                for r in p.runs
                if r.horizontal and r.overlaid == own and (line, label.start) in r.cells
            ]
            if inline:
                found.append(Attached(label, "r", run=inline[0]))
                continue
            # A port right beside a column names that column.
            sides: tuple[tuple[Arm, Cell], ...] = (
                ("l", (line, start - 1)),
                ("r", (line, end + 1)),
            )
            beside = [
                (side, r)
                for side, cell in sides
                for r in p.runs
                if not r.horizontal and cell in r.cells
            ]
            if beside:
                found.append(Attached(label, beside[0][0], run=beside[0][1]))
                continue
        for side, cells in (
            ("r", ((line, end + 1), (line, end + 2))),
            ("l", ((line, start - 1), (line, start - 2))),
        ):
            # The base picture's text says nothing about an overlay's gaps.
            for k, cell in enumerate(cells[:1] if own else cells):
                if k == 1 and _char(picture, cells[0]) != " ":
                    break
                run = (free_first if side == "r" else free_last).get((own, cell))
                if run is not None and run.horizontal:
                    found.append(Attached(label, side, run=run))
                    break
                node = p.nodes.get(cell)
                if node is not None and label.kind != "port" and not node.overlaid:
                    found.append(Attached(label, side, node=cell))
                    break
        for col in range(label.start, label.end + 1):
            below, above = (line + 1, col), (line - 1, col)
            run = free_first.get((own, below))
            if run is not None and not run.horizontal:
                found.append(Attached(label, "d", run=run))
            run = free_last.get((own, above))
            if run is not None and not run.horizontal:
                found.append(Attached(label, "u", run=run))
    return found


def _char(picture: Picture, cell: Cell) -> str:
    line, col = cell
    if 0 <= line < len(picture.lines):
        row = picture.lines[line]
        if 0 <= col < len(row):
            return row[col]
    return " "


def annotation_owner(picture: Picture, port: Label) -> Label | None:
    """The bundle label a port follows on its line, one or two cells after
    its arrow: the annotation whose first strap the port exports. An
    overlay's port follows none."""
    if port.overlaid:
        return None
    for other in picture.labels:
        if (
            other.kind == "bundle"
            and other.line == port.line
            and 0 < port.start - other.span[1] <= 2
        ):
            return other
    return None


@dataclass(frozen=True)
class Collected:
    """A collector as the expansion makes it: the runs and vias along its
    line from the run that its first label touches, and its labels, the
    first and those of its text at the far end, on the last run or, where
    none is, on the far via."""

    labels: tuple[Attached, ...]
    runs: tuple[Run, ...]
    nodes: tuple[Cell, ...]
    # Those of its nodes that are landings (◆), which the track runs
    # through.
    landings: frozenset[Cell] = frozenset()

    @property
    def both(self) -> bool:
        """Whether labels stand at both ends of its runs, which all collect."""
        return len(self.labels) > 1 and self.labels[1].run is not None

    @property
    def vias(self) -> tuple[Cell, ...]:
        """Its nodes but the landings: the vias that its labels' rules (first,
        last, middle) make contacts' vias or a spine."""
        return tuple(cell for cell in self.nodes if cell not in self.landings)

    @property
    def reach(self) -> tuple[Run, ...]:
        """The runs it draws: all of them between labels at both ends, else
        those up to its first via, through the landings on the way; a run
        past that via is a feed."""
        if self.both:
            return self.runs
        for k, cell in enumerate(self.nodes):
            if cell not in self.landings:
                return self.runs[: k + 1]
        return self.runs

    @property
    def columns(self) -> tuple[int, int]:
        """Its first and last column: it reaches as far as its runs and its
        labels, which sit on its contacts."""
        cols = [c for run in self.reach for _, c in run.cells]
        cols += [c for x in self.labels for c in x.label.span]
        return min(cols), max(cols)


def collectors(
    picture: Picture, attached: Sequence[Attached] | None = None
) -> list[Collected]:
    """The collectors a picture draws, as the expansion makes them: one from
    each bundle label that touches a horizontal run which no collector
    before it reaches. The expansion draws them, and the kept form keeps
    what each faces on other lines when it attaches a label's arrow."""
    if attached is None:
        attached = attachments(picture)
    by_run: dict[int, list[Attached]] = {}
    for a in attached:
        if a.label.kind == "bundle" and a.run is not None and a.run.horizontal:
            by_run.setdefault(a.run.index, []).append(a)
    found: list[Collected] = []
    done: set[int] = set()
    for a in attached:
        if a.label.kind != "bundle" or a.run is None or not a.run.horizontal:
            continue
        if a.run.index in done:
            continue
        runs, nodes, far = _chain(picture, a.run, a.side)
        labels = [a] + [
            other
            for other in by_run.get(runs[-1].index, [])
            if other is not a and other.label.text == a.label.text
        ]
        if len(labels) == 1 and far is not None:
            labels += [
                other
                for other in attached
                if other.node == far and other.label.text == a.label.text
            ]
        landings = frozenset(c for c in nodes if picture.nodes[c].landing)
        collected = Collected(tuple(labels), tuple(runs), tuple(nodes), landings)
        done.update(run.index for run in collected.reach)
        found.append(collected)
    return found


def _chain(
    picture: Picture, run: Run, direction: Arm
) -> tuple[list[Run], list[Cell], Cell | None]:
    """Runs and vias along a line from a label, up to another label or the
    first via that doesn't continue straight on."""
    runs = [run]
    nodes: list[Cell] = []
    far: Cell | None = None
    current = run
    while True:
        node = current.end if direction == "r" else current.start
        if node is None:
            break
        nodes.append(node)
        far = node
        nxt = [
            r
            for r in picture.runs
            if r.horizontal and (r.start if direction == "r" else r.end) == node
        ]
        if not nxt:
            break
        current = nxt[0]
        runs.append(current)
    return runs, nodes, far


# Kept form: arrows against their words ---------------------------------


def _kept_arrows(picture: Picture) -> dict[Cell, str]:
    """The kept form's cells for each label's arrow, written against its
    word: x.sd↑.

    A label written with its arrow apart, x.sd ↑, is then a column
    narrower. If it touches something on its right, the arrow keeps its
    column and the word moves right, else the word keeps its columns and the
    arrow moves left: what touches the end that moves directly then touches
    it past a blank. Either way the label must keep

    - what it touches (attachments): on each side, a run's free end or a via,
      directly or past one blank, and the free ends of columns above and
      below its word, which a word moving right leaves at its first column
      and meets at the blank after it;
    - the port that follows its arrow, whose annotation it is
      (annotation_owner);
    - what each collector faces on other lines (collectors: its extent
      runs over its labels), and where it comes among its bundle's labels
      left to right (columns_kept), as the edit tools keep them.

    Where the end that moves would lose one of those, the other end moves
    instead, and where neither can, a run past a blank on the side that
    moves grows a cell. The labels are chosen together (_choose); where
    nothing keeps all of that, the label is refused."""
    cells: dict[Cell, str] = {}
    apart: list[Label] = []
    for label in picture.labels:
        if label.kind == "port" and label.arrow is not None:
            cells[(label.line, label.span[1])] = _MARKS[label.arrow]
            continue
        if label.kind != "bundle" or label.arrow is None:
            continue
        if label.span[1] == label.end + 1:
            cells[(label.line, label.span[1])] = _MARKS[label.arrow]
        else:
            apart.append(label)
    if not apart:
        return cells
    attached = attachments(picture)
    column_ends = {
        _step(r.first, "u")
        for r in picture.runs
        if not r.horizontal and r.start is None
    } | {_step(r.last, "d") for r in picture.runs if not r.horizontal and r.end is None}
    choices = [_arrow_choices(picture, label, attached, column_ends) for label in apart]
    for label, options in zip(apart, choices, strict=True):
        if not options:
            raise _unattachable(picture, label, ())
    picks = _choose(picture, apart, choices, attached)
    for label, options, pick in zip(apart, choices, picks, strict=True):
        _attach(cells, label, *options[pick])
    return cells


def _arrow_choices(
    picture: Picture,
    label: Label,
    attached: Sequence[Attached],
    column_ends: set[Cell],
) -> list[_Attaching]:
    """How a label written with its arrow apart may be attached and keep
    what it touches on its line and with its word's columns, in the order to
    try them: which end keeps its column, and the runs that grow a cell."""
    line, start, end, arrow = label.line, label.start, label.end, label.span[1]
    # What touches each side, and past how many blanks: a run (which may
    # grow) or a via, or the port that follows the arrow.
    right: list[tuple[int, Run | None]] = []
    left: list[tuple[int, Run | None]] = []
    for a in attached:
        if a.label is not label or a.side not in ("l", "r"):
            continue
        if a.run is not None:
            col = a.run.first[1] if a.side == "r" else a.run.last[1]
        else:
            assert a.node is not None
            col = a.node[1]
        if a.side == "r":
            right.append((col - arrow - 1, a.run))
        else:
            left.append((start - col - 1, a.run))
    right += [
        (port.start - arrow - 1, None)
        for port in picture.labels
        if port.kind == "port" and annotation_owner(picture, port) is label
    ]
    # Which end keeps its column: the arrow's, the word moving right, or the
    # word's, the arrow moving left.
    sides = (True, False) if right else (False, True)
    choices: list[_Attaching] = []
    for grow in (False, True):
        for keep_arrow in sides:
            moved = left if keep_arrow else right
            # The word leaves its first column and covers the blank after it;
            # the arrow leaves its column.
            columns = (start, end + 1) if keep_arrow else (arrow,)
            if any((line, col) in column_ends for col in columns):
                continue
            if not all(gap == 0 or (grow and run is not None) for gap, run in moved):
                continue
            grown = tuple(run for gap, run in moved if gap and run is not None)
            if (keep_arrow, grown) not in choices:
                choices.append((keep_arrow, grown))
    return choices


def _choose(
    picture: Picture,
    apart: Sequence[Label],
    choices: Sequence[Sequence[_Attaching]],
    attached: Sequence[Attached],
) -> list[int]:
    """A choice for each label written with its arrow apart, the first that
    each can take, such that together they keep what each collector faces
    on other lines and each bundle's labels in order.

    Where choices break a relation between two items, a label that moves
    either of them takes its next choice, each in turn, searched depth
    first: a choice only ever moves on, so the search ends. The label that
    moves an item back into place may belong to the other item."""
    index = {id(label): i for i, label in enumerate(apart)}
    groups = collectors(picture, attached)
    in_reach = {run.index for group in groups for run in group.reach}

    def at(cell: Cell) -> str:
        return f"line {cell[0] + 1}, column {cell[1] + 1}"

    def written(label: Label) -> str:
        return f"{_written(picture, label)} at {at((label.line, label.start))}"

    # Each item that faces across lines, or orders a bundle's labels, as a
    # span; which labels' choices move it; and its name in a message.
    items: list[tuple[Span, frozenset[int]]] = []
    names: list[str] = []
    for group in groups:
        line, (first, last) = group.labels[0].label.line, group.columns
        movers = {index[id(x.label)] for x in group.labels if id(x.label) in index}
        # A label that grows one of the collector's runs moves it too.
        for i, options in enumerate(choices):
            if any(run in group.reach for _, grown in options for run in grown):
                movers.add(i)
        items.append((Span("", line, first, last), frozenset(movers)))
        names.append(f"the collector of {written(group.labels[0].label)}")
    for (line, col), node in picture.nodes.items():
        items.append((Span("", line, col, col), frozenset()))
        names.append(f"the {node_kind(node)} at {at((line, col))}")
    for run in picture.runs:
        if not run.horizontal:
            for line, col in run.cells:
                items.append((Span("", line, col, col), frozenset()))
                names.append(f"the {run.layer} column at {at((line, col))}")
        elif run.index not in in_reach:
            line, first, last = run.first[0], run.first[1] - 1, run.last[1] + 1
            items.append((Span("", line, first, last), frozenset()))
            names.append(f"the {run.layer} run from {at(run.first)}")
    for band in picture.bands:
        for line in band.lines:
            items.append((Span("", line, band.left, band.right), frozenset()))
            names.append(f"row {band.name} on line {line + 1}")
    labels = [label for label in picture.labels if label.kind == "bundle"]
    for label in labels:
        kind = _bundle(label, picture.bands)
        span = Span(kind, label.line, label.start, label.span[1], faces=False)
        movers = frozenset({index[id(label)]}) if id(label) in index else frozenset()
        items.append((span, movers))
        names.append(written(label))

    def columns(picks: Sequence[int]) -> list[tuple[int, int]]:
        """Each item's columns in the kept form, with these choices."""
        moved: dict[int, tuple[int, int]] = {}
        grown: dict[int, tuple[int, int]] = {}
        for i, label in enumerate(apart):
            keep_arrow, runs = choices[i][picks[i]]
            start, arrow = label.start, label.span[1]
            moved[id(label)] = (start + 1, arrow) if keep_arrow else (start, arrow - 1)
            for run in runs:
                low, high = grown.get(run.index, (0, 0))
                # The run on the label's left grows right, on its right left.
                grown[run.index] = (low, high + 1) if keep_arrow else (low - 1, high)
        out: list[tuple[int, int]] = []
        for group in groups:
            cols: list[int] = []
            for run in group.reach:
                low, high = grown.get(run.index, (0, 0))
                cols += [run.first[1] + low, run.last[1] + high]
            for x in group.labels:
                cols += moved.get(id(x.label), x.label.span)
            out.append((min(cols), max(cols)))
        for span, _ in items[len(groups) : len(items) - len(labels)]:
            out.append((span.first, span.last))
        for label in labels:
            out.append(moved.get(id(label), (label.start, label.span[1])))
        return out

    def broken(picks: Sequence[int]) -> list[tuple[int, int, str]]:
        """Each relation these choices break, from an item that moved to
        another item, with what changes."""
        now = columns(picks)
        moved_items = {
            k for k, (span, _) in enumerate(items) if now[k] != (span.first, span.last)
        }
        found: list[tuple[int, int, str]] = []
        for k, (span, _) in enumerate(items):
            if k not in moved_items:
                continue
            moved = [(span, now[k])]
            others = [(other, now[j]) for j, (other, _) in enumerate(items) if j != k]
            if columns_kept(moved, others, same_line=False):
                continue
            for j, (other, _) in enumerate(items):
                # A relation between two moved items is told once.
                if j == k or (j in moved_items and j < k):
                    continue
                if columns_kept(moved, [(other, now[j])], same_line=False):
                    continue
                if span.kind and span.kind == other.kind:
                    tie = now[k][0] == now[j][0]
                    change = "tie with" if tie else "pass"
                else:
                    faced = span.first <= other.last and other.first <= span.last
                    change = "stop facing" if faced else "start facing"
                found.append((k, j, f"{names[k]} would {change} {names[j]}"))
        return found

    first = [0] * len(apart)
    seen = {tuple(first)}
    # The labels the search tried, and what their choices change.
    tried: dict[int, None] = {}
    changes: dict[str, None] = {}

    def search(picks: list[int]) -> list[int] | None:
        relations = broken(picks)
        if not relations:
            return picks
        disagree: set[int] = set()
        for k, j, change in relations:
            disagree |= items[k][1] | items[j][1]
            changes.setdefault(change)
        tried.update(dict.fromkeys(sorted(disagree)))
        for i in sorted(disagree):
            if picks[i] + 1 == len(choices[i]) or len(seen) > _SEARCHED:
                continue
            ahead = [*picks[:i], picks[i] + 1, *picks[i + 1 :]]
            if tuple(ahead) in seen:
                continue
            seen.add(tuple(ahead))
            found = search(ahead)
            if found is not None:
                return found
        return None

    found = search(first)
    if found is None:
        blamed = [apart[i] for i in tried]
        raise _unattachable(picture, blamed[0], blamed[1:], list(changes))
    return found


# How many combinations of choices _choose tries before it refuses. Each one
# is a pass over the picture's items, a few milliseconds on a block's
# picture, so this bounds a refusal to a few seconds.
_SEARCHED = 1_000


def _attach(
    cells: dict[Cell, str], label: Label, keep_arrow: bool, grown: Sequence[Run]
) -> None:
    """Draw a label's arrow against its word, keeping the arrow's column or
    the word's, and grow ``grown`` a cell towards it."""
    line, start, end, arrow = label.line, label.start, label.end, label.span[1]
    assert label.arrow is not None
    mark = _MARKS[label.arrow]
    if keep_arrow:
        cells[(line, start)] = " "
        for k, ch in enumerate(label.text):
            cells[(line, start + 1 + k)] = ch
        cells[(line, arrow)] = mark
        edge = start - 1
    else:
        cells[(line, end + 1)] = mark
        cells[(line, arrow)] = " "
        edge = arrow + 1
    for run in grown:
        cells[(line, edge)] = glyphs.HORIZONTAL_GLYPH[run.layer]


def _unattachable(
    picture: Picture,
    label: Label,
    others: Sequence[Label] = (),
    changes: Sequence[str] = (),
) -> PictureError:
    """The error for a label written with its arrow apart that can't be
    kept: with the other labels whose choices were tried, and what the
    choices would change."""
    assert label.arrow is not None
    kept = label.text + _MARKS[label.arrow]
    message = (
        f"{_written(picture, label)} can't be kept as {kept}: either end moving "
        "would change what the label touches, what a collector faces on other "
        "lines or the order of its bundle's labels"
    )
    if changes:
        shown = list(changes[:_SHOWN])
        if len(changes) > _SHOWN:
            shown.append(f"{len(changes) - _SHOWN} more")
        message += " (" + "; ".join(shown) + ")"
    if others:
        tried = ", ".join(
            f"{_written(picture, other)} at line {other.line + 1}, column "
            f"{other.start + 1}"
            for other in others
        )
        message += f", and so would those of {tried}"
    return _error(
        (label.line, label.start),
        f"{message}; write {kept} where it keeps them"
        if not others
        else f"{message}; write each attached where it keeps them",
    )


# How many of the changes a refusal lists.
_SHOWN = 6


def _written(picture: Picture, label: Label) -> str:
    """A label as the picture writes it."""
    return picture.lines[label.line][label.start : label.span[1] + 1]


class Span(NamedTuple):
    """An element's columns on its line, as the expansion reads them from one
    line to another: ``kind`` is the bundle a label names (its row and text,
    ``pair.x.sd``), else empty, and ``faces`` says whether the columns face
    others across lines, as an item of the expansion's does."""

    kind: str
    line: int
    first: int
    last: int
    faces: bool = True


def spans(picture: Picture) -> list[Span]:
    """Each element's columns on its line, as the edit tools compare them:
    a via or a bend; a horizontal run as far as the cells beyond its ends,
    which its wire reaches; each cell of a vertical run; and a label, from
    its word to its arrow. What faces what across lines follows from which
    of these overlap (see columns_kept)."""
    return [span for _, span in element_spans(picture)]


def element_spans(picture: Picture) -> list[tuple[object, Span]]:
    """``spans``, each with the element it is of: a node, a run or a
    label."""
    return _spans(picture.nodes, picture.runs, picture.labels, picture.bands)


def _spans(
    nodes: Mapping[Cell, Node],
    runs: Sequence[Run],
    labels: Sequence[Label],
    bands: Sequence[Band],
) -> list[tuple[object, Span]]:
    """``spans``, each with the element it is of."""
    found: list[tuple[object, Span]] = [
        (node, Span("", line, col, col)) for (line, col), node in nodes.items()
    ]
    for run in runs:
        if run.horizontal:
            line, first, last = run.first[0], run.first[1], run.last[1]
            found.append((run, Span("", line, first - 1, last + 1)))
        else:
            found.extend((run, Span("", line, col, col)) for line, col in run.cells)
    found.extend(
        (label, Span(_bundle(label, bands), label.line, label.start, label.span[1]))
        for label in labels
    )
    return found


def _bundle(label: Label, bands: Sequence[Band]) -> str:
    """The bundle a label names, as its row and text (``pair.x.sd``), the row
    found as expansion._Expander._band_for finds it: the label's band, or on
    a channel line the row below for ↑ and the row above for ↓. Empty for a
    port, a rail's net or a join, which no position hands a contact."""
    if label.kind != "bundle":
        return ""
    for band in bands:
        if label.line in band.lines:
            return f"{band.name}.{label.text}"
    if label.arrow == "up":
        below = [band for band in bands if band.lines[0] > label.line]
        return f"{below[0].name}.{label.text}" if below else ""
    if label.arrow == "down":
        above = [band for band in bands if band.lines[-1] < label.line]
        return f"{above[-1].name}.{label.text}" if above else ""
    return ""


def columns_kept(
    moved: Sequence[tuple[Span, tuple[int, int]]],
    against: Sequence[tuple[Span, tuple[int, int]]] = (),
    *,
    same_line: bool = True,
) -> bool:
    """Whether spans moved to new columns (first, last) keep what the
    expansion reads from one line to another: which overlap, which decides
    what faces what, and, of two labels of one bundle, which comes first
    left to right, the earlier line first where they start in one column,
    which hands out the bundle's contacts. Overlaps count between spans
    that face. Each of ``moved`` is compared with the rest of ``moved`` and
    with each of ``against``; without ``same_line``, only with those on
    other lines."""
    return columns_changed(moved, against, same_line=same_line) is None


def columns_changed(
    moved: Sequence[tuple[Span, tuple[int, int]]],
    against: Sequence[tuple[Span, tuple[int, int]]] = (),
    *,
    same_line: bool = True,
    exempt: Callable[[int, int], bool] | None = None,
) -> str | None:
    """What of ``columns_kept`` the spans don't keep, in words, or None.
    ``exempt`` (a move of columns) says, by their indices in ``moved``, the
    pairs whose overlap may change; a bundle's order may not."""
    for i, ((kind, line, first, last, faces), (low, high)) in enumerate(moved):
        others = itertools.chain(
            enumerate(moved[i + 1 :], i + 1), ((-1, a) for a in against)
        )
        for j, ((other, line2, first2, last2, faces2), (low2, high2)) in others:
            if not same_line and line == line2:
                continue
            if (
                kind
                and kind == other
                and ((first, line) < (first2, line2)) != ((low, line) < (low2, line2))
            ):
                return "the order of a bundle's labels, which hands out its contacts"
            if (
                faces
                and faces2
                and (first <= last2 and first2 <= last)
                != (low <= high2 and low2 <= high)
                and not (exempt is not None and j >= 0 and exempt(i, j))
            ):
                return "which elements face each other from one line to another"
    return None


def stack(*texts: str) -> str:
    """Pictures drawn one above the other, with their columns aligned, as one.

    Each keeps its own header line; the stacked header holds every column
    name, which must agree where two pictures name the same column.
    """
    header: dict[int, str] = {}
    body: list[str] = []
    for text in texts:
        lines = text.strip("\n").splitlines()
        if lines and _is_header(lines[0], 0):
            for col, ch in enumerate(lines[0]):
                if ch.isspace():
                    continue
                if header.get(col, ch) != ch:
                    raise PictureError(
                        f"stacked pictures name column {col + 1} {header[col]} and {ch}"
                    )
                elsewhere = [c for c, name in header.items() if name == ch and c != col]
                if elsewhere:
                    raise PictureError(
                        f"stacked pictures put column {ch} at {elsewhere[0] + 1} "
                        f"and {col + 1}"
                    )
                header[col] = ch
            lines = lines[1:]
        body.extend(lines)
    if header:
        row = [" "] * (max(header) + 1)
        for col, ch in header.items():
            row[col] = ch
        body.insert(0, "".join(row).rstrip())
    return "\n".join(body) + "\n"


def overlay(base: Picture, top: Picture) -> Picture:
    """``top`` drawn over ``base``'s lines: another layer in the same place.

    Lines are matched by name: each of ``top``'s named lines is the line of
    ``base`` with that name, and its other lines follow on. Columns keep their
    positions, so a header name must stand where ``base`` has it. A run of
    ``top`` that retraces one of ``base``'s, in its layer, is the same
    conductor; a via of ``top`` on one of ``base``'s vias stacks on it, and on
    one of its runs it joins that run there, unless it would touch a via of
    that run. A via on a rail of ``base``, or beside one, lands on it, as the
    expansion lands it. A bend of ``top`` can't sit on ``base``'s metal, a
    rail included, nor beside a rail: only vias join layers.

    A line of ``top`` may name a line of ``base``'s or a row, which is its
    first line. A column of ``top`` must stand on lines of ``base`` that
    follow on, as its own do: naming can't spread its lines apart or fold
    them together. Of labels, ``top`` may draw ports only: each touches a
    run of ``top`` directly, or stands beside a column of either picture.

    ``top`` may stand over ``base``'s labels and metal without connecting to
    them; the result's ``overlays`` say where (see ``Overlay``), and its
    ``ruled`` shows ``top``'s lines under ``base``'s.
    """
    if any(label.kind != "port" for label in top.labels):
        raise PictureError("an overlay draws runs, vias and ports, not labels")
    named = {name: line for line, name in base.line_names.items()}
    named.update({band.name: band.lines[0] for band in base.bands})
    mapping: dict[int, int] = {}
    anchor: tuple[int, int] | None = None
    for line in range(len(top.lines)):
        name = top.line_names.get(line)
        if name is not None:
            if name not in named:
                raise PictureError(f"overlay line {name!r} names no line below it")
            anchor = (line, named[name])
        if anchor is None:
            raise PictureError("an overlay's first line names a line below it")
        mapping[line] = anchor[1] + line - anchor[0]
    for run in top.runs:
        if run.horizontal:
            continue
        ends = [c for c in (run.start, *run.cells, run.end) if c is not None]
        for a, b in pairwise(ends):
            if mapping[b[0]] != mapping[a[0]] + 1:
                raise _error(
                    b,
                    f"the overlay's column stands on lines {mapping[a[0]] + 1} and "
                    f"{mapping[b[0]] + 1} below, which don't follow on; name the "
                    "overlay's lines so that they do",
                )
    for col, name in top.header.items():
        if base.header.get(col, name) != name or (
            name in base.header.values() and base.column(name) != col
        ):
            raise PictureError(f"overlay column {name} isn't where it is below")

    def move(cell: Cell) -> Cell:
        return (mapping[cell[0]], cell[1])

    # The runs below at each cell, by direction, the last drawn last; and
    # the run of ``base`` that each piece of a split run is part of.
    base_cells: dict[tuple[bool, Cell], list[Run]] = {}
    for run in base.runs:
        for cell in run.cells:
            base_cells.setdefault((run.horizontal, cell), []).append(run)
    origin = {run.index: run.index for run in base.runs}
    runs = list(base.runs)
    nodes = dict(base.nodes)
    # What is below each cell, what the overlay draws there, and which of
    # what is below it joins there; where something below is left, the
    # overlay covers it without connecting (see _covered).
    below = _below(base)
    over: dict[Cell, list[_Thing]] = {}
    joined: set[tuple[Cell, _Key]] = set()
    for node in top.nodes.values():
        cell = move(node.cell)
        if cell in base.edges or cell in base.ends:
            what = "an arrow" if cell in base.edges else "an end"
            raise _error(
                node.cell,
                f"the overlay's via stands on {what} below, which ends its run",
            )
        on_metal = (
            cell in nodes
            or cell in base.rails
            or any((h, cell) in base_cells for h in (True, False))
        )
        lands = _landing(base.rails, cell)
        if not node.via and on_metal:
            raise _error(
                node.cell,
                "the overlay bends on metal below; draw a via if they connect",
            )
        if not node.via and lands:
            raise _error(
                node.cell,
                "the overlay bends beside a rail below, which it would land on; "
                "draw a via if they connect",
            )
        if node.via:
            for near in (
                (cell[0] - 1, cell[1]),
                (cell[0] + 1, cell[1]),
                (cell[0], cell[1] - 1),
                (cell[0], cell[1] + 1),
            ):
                if near in base.nodes and base.nodes[near].via:
                    raise _error(
                        node.cell,
                        "the overlay's via touches a via below, a line or a "
                        "column away: two vias never touch, even across an "
                        "overlay; separate them with a run if they connect, or "
                        "a space if they don't. An edit of the picture below "
                        "that moves it against the overlay is made in the "
                        "overlay too",
                    )
        over.setdefault(cell, []).append((("node", cell), _node_words(node)))
        if lands:
            # It lands on the rail beside it, as the expansion's landings do.
            joined.update(
                (cell, key) for key, _ in below.get(cell, []) if key[0] in _RAIL
            )
        if cell in nodes:
            if node.landing:
                raise _error(
                    node.cell,
                    "the overlay's ◆ stands on a via below: a landing stands on a "
                    "collector's track, between its contacts",
                )
            # A via stacked on one below: its runs leave on their own layers.
            under = nodes[cell]
            nodes[cell] = replace(
                under,
                via=True,
                stacked=under.stacked | frozenset(node.arms.values()) | node.stacked,
                overlaid=False,
            )
            joined.add((cell, ("node", cell)))
            continue
        stacked: set[str] = set(node.arms.values())
        arms: dict[Arm, str] = {}
        split = False
        for horizontal in (True, False):
            # It joins the run drawn last there: another run of the same
            # direction there, drawn before it, stays without connecting.
            run = base_cells.get((horizontal, cell), [None])[-1]
            if run is None:
                continue
            # The overlay's via sits on a run below: the run meets it there.
            k = run.cells.index(cell)
            ends = (k == 0 and run.start is not None) or (
                k == len(run.cells) - 1 and run.end is not None
            )
            if ends:
                raise _error(
                    node.cell,
                    "the overlay's via touches a via below; separate them with a run",
                )
            before = replace(run, cells=run.cells[:k], end=cell)
            after = replace(run, index=len(runs), cells=run.cells[k + 1 :], start=cell)
            origin[after.index] = origin[run.index]
            runs[run.index] = before
            runs.append(after)
            for piece in (before, after):
                for c in piece.cells:
                    at = base_cells[(horizontal, c)]
                    at[at.index(run)] = piece
            if before.cells:
                arms["l" if horizontal else "u"] = run.layer
            if after.cells:
                arms["r" if horizontal else "d"] = run.layer
            joined.add((cell, ("run", origin[run.index])))
            split = True
        if split:
            nodes[cell] = Node(
                cell, True, arms, frozenset(stacked), landing=node.landing
            )
        else:
            nodes[cell] = replace(node, cell=cell, overlaid=True)
    for run in top.runs:
        cells = tuple(move(c) for c in run.cells)
        # What the run would join at each cell, if it retraces a run below:
        # a run of its direction and layer, or a node with an arm of both.
        along: tuple[Arm, Arm] = ("l", "r") if run.horizontal else ("u", "d")
        same: list[_Key | None] = []
        for c in cells:
            node = nodes.get(c)
            if node is not None:
                carries = any(node.arms.get(arm) == run.layer for arm in along)
                same.append(("node", c) if carries else None)
                continue
            alike = [
                r
                for r in base_cells.get((run.horizontal, c), [])
                if r.layer == run.layer
            ]
            same.append(("run", origin[alike[-1].index]) if alike else None)
        for c in cells:
            over.setdefault(c, []).append((("run", run.index), f"an {run.layer} run"))
        if all(key is not None for key in same):
            # It retraces a run below: the same conductor, to its end.
            joined.update((c, key) for c, key in zip(cells, same) if key is not None)
            joined.update((c, ("end", c)) for c in cells if c in base.ends)
            continue
        crossed = next((c for c in run.cells if move(c) in base.edges), None)
        if crossed is not None:
            raise _error(crossed, "the overlay's run crosses an arrow below; move one")
        crossed = next((c for c in run.cells if move(c) in base.ends), None)
        if crossed is not None:
            raise _error(crossed, "the overlay's run crosses an end below; move one")
        runs.append(
            Run(
                len(runs),
                run.horizontal,
                run.layer,
                cells,
                move(run.start) if run.start is not None else None,
                move(run.end) if run.end is not None else None,
                overlaid=True,
            )
        )
    runs = [r for r in runs if r.cells]
    runs = [replace(r, index=i) for i, r in enumerate(runs)]
    ports = tuple(
        replace(label, line=mapping[label.line], overlaid=True) for label in top.labels
    )
    for i, port in enumerate(ports):
        for col in range(port.span[0], port.span[1] + 1):
            over.setdefault((port.line, col), []).append((("port", i), port.text))
    layers = {run.layer for run in top.runs}
    layers |= {layer for node in top.nodes.values() for layer in node.layers}
    drawn = Overlay(
        top,
        mapping,
        max(layers, key=glyphs.layer_index) if layers else top.horizontal,
        _covered(below, over, joined),
    )
    edges = dict(base.edges)
    for cell, side in top.edges.items():
        moved = move(cell)
        on_metal = moved in base.nodes or any(
            (h, moved) in base_cells for h in (True, False)
        )
        if on_metal and base.edges.get(moved) != side:
            raise _error(
                cell, "the overlay's arrow stands on metal below; it ends its own run"
            )
        edges[moved] = side
    ends = dict(base.ends)
    for cell, way in top.ends.items():
        moved = move(cell)
        if (
            moved in base.nodes
            or moved in base.rails
            or any((h, moved) in base_cells for h in (True, False))
        ):
            raise _error(
                cell, "the overlay's end stands on metal below; it ends its own run"
            )
        ends[moved] = way
    combined = replace(
        base,
        nodes=nodes,
        runs=tuple(runs),
        labels=base.labels + ports,
        crossings=base.crossings | {move(c) for c in top.crossings},
        edges=edges,
        ends=ends,
        overlays=(*base.overlays, drawn),
    )
    if edges or base.rail_edges:
        # The overlay may draw beyond the picture below it: an arrow stands
        # at the edge of the two together.
        bounds = _bounds(
            combined.runs,
            combined.nodes.keys(),
            combined.labels,
            combined.bands,
            combined.rails.keys(),
        )
        # Each arrow located in the picture that draws it, as the other
        # refusals are: the overlay's in its own lines.
        own = {move(cell): cell for cell in top.edges}
        for cell, side in sorted({**edges, **base.rail_edges}.items()):
            problem = _off_edge(cell, side, bounds)
            if problem:
                raise _error(own.get(cell, cell), f"with the overlay, {problem}")
    return combined


def _landing(rails: Mapping[Cell, str], cell: Cell) -> bool:
    """Whether a via or a bend at ``cell`` lands on a rail: a rail's cell is
    beside it, left or right (see the expansion's _landings)."""
    line, col = cell
    return (line, col - 1) in rails or (line, col + 1) in rails


# An element, keyed so that it counts once; and with its words.
_Key = tuple[str, object]
_Thing = tuple[_Key, str]
# What a via that lands on a rail joins: the rail, and a row's bracket that
# it stands on beside the rail.
_RAIL = ("rail", "bracket")


def _below(base: Picture) -> dict[Cell, list[_Thing]]:
    """What ``base`` draws at each cell that an overlay may cover: runs,
    vias, bends, labels, rails and rows' brackets."""
    below: dict[Cell, list[_Thing]] = {}

    def put(cell: Cell, key: _Key, words: str) -> None:
        below.setdefault(cell, []).append((key, words))

    for cell, node in base.nodes.items():
        put(cell, ("node", cell), _node_words(node))
    for run in base.runs:
        for cell in run.cells:
            if cell in base.ends:
                # Its last cell, which stands for the run's end there.
                put(cell, ("end", cell), f"an {run.layer} run's end at nothing")
            else:
                put(cell, ("run", run.index), f"an {run.layer} run")
    for i, label in enumerate(base.labels):
        for col in range(label.span[0], label.span[1] + 1):
            put((label.line, col), ("label", i), kept_label(label))
    for cell, net in base.rails.items():
        put(cell, ("rail", cell[0]), f"the {net} rail")
    for band in base.bands:
        for line in band.lines:
            for side, col in (("left", band.left), ("right", band.right)):
                key = ("bracket", (band.name, side))
                put((line, col), key, f"{band.name}'s bracket")
    return below


def _covered(
    below: Mapping[Cell, Sequence[_Thing]],
    over: Mapping[Cell, Sequence[_Thing]],
    joined: Collection[tuple[Cell, _Key]],
) -> tuple[Covered, ...]:
    """Where what an overlay draws (``over``, by cell) stands on something
    below that it doesn't join there. Cells one after another along a line
    are one place, and so are single cells one after another down a
    column."""
    left = {
        cell: rest
        for cell in over
        if (rest := [t for t in below.get(cell, []) if (cell, t[0]) not in joined])
    }
    along: list[list[Cell]] = []
    for cell in sorted(left):
        if along and along[-1][-1] == (cell[0], cell[1] - 1):
            along[-1].append(cell)
        else:
            along.append([cell])
    places: list[list[Cell]] = []
    down: dict[int, list[Cell]] = {}  # the last single cell's place, by column
    for place in along:
        line, col = place[0]
        if len(place) == 1:
            above = down.get(col)
            if above is not None and above[-1][0] == line - 1:
                above.append(place[0])
                continue
            down[col] = place
        places.append(place)
    return tuple(
        Covered(
            place[0],
            place[-1],
            _once([thing for cell in place for thing in over[cell]]),
            _once([thing for cell in place for thing in left[cell]]),
        )
        for place in places
    )


def _once(things: Sequence[_Thing]) -> tuple[str, ...]:
    """Each element's words once, in order."""
    seen: set[tuple[str, object]] = set()
    words: list[str] = []
    for key, text in things:
        if key not in seen:
            seen.add(key)
            words.append(text)
    return tuple(words)


def node_kind(node: Node) -> str:
    """``via``, ``landing`` (◆) or ``bend``, as messages name a node."""
    if node.landing:
        return "landing"
    return "via" if node.via else "bend"


def _node_words(node: Node) -> str:
    if node.landing:
        return "a landing"
    if node.via:
        return "a via"
    return f"an {next(iter(node.arms.values()))} bend"


def kept_label(label: Label) -> str:
    """A label as the kept form draws it: its word, then its arrow or +g."""
    if label.diode:
        return label.text + glyphs.DIODE + "g"
    return label.text + _MARKS[label.arrow] if label.arrow else label.text


def _listed(things: Sequence[str]) -> str:
    """``a via, 2 m2 runs and outn.g↑``: things in order, alike ones (``a
    via``, ``an m2 run``) one after another counted."""
    counted: list[tuple[str, int]] = []
    for thing in things:
        if counted and counted[-1][0] == thing and thing.startswith(("a ", "an ")):
            counted[-1] = (thing, counted[-1][1] + 1)
        else:
            counted.append((thing, 1))
    shown = [
        thing if n == 1 else f"{n} {thing.split(' ', 1)[1]}s" for thing, n in counted
    ]
    return shown[0] if len(shown) == 1 else ", ".join(shown[:-1]) + " and " + shown[-1]
