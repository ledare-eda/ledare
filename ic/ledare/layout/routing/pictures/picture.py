"""Read a routing picture into rows, runs, vias and labels; write its kept form.

A picture states topology and order, never distance. Lines are read top to
bottom and columns left to right; only the order of things that face each
other means anything. ``parse`` accepts the written ASCII form, the kept
Unicode form or a mixture, and ``Picture.formatted`` returns the kept form,
column for column. See ic/ledare/docs/proposals/routing_pictures.md.
"""

from __future__ import annotations

import re
import textwrap
from collections.abc import Iterator, Mapping
from dataclasses import dataclass, field, replace
from itertools import pairwise
from typing import Literal

from ic.ledare.layout.layout import LayoutError
from ic.ledare.layout.routing.pictures import glyphs
from ic.ledare.layout.routing.pictures.glyphs import Arm

Cell = tuple[int, int]
Arrow = Literal["up", "down", "both"]
Kind = Literal["sd", "gate"]


class PictureError(LayoutError):
    """A picture that can't be read, located by line and column."""


def _error(cell: Cell, message: str) -> PictureError:
    return PictureError(f"line {cell[0] + 1}, column {cell[1] + 1}: {message}")


@dataclass(frozen=True)
class Band:
    """A native row: its lines, and its horizontal extent between brackets."""

    name: str
    lines: tuple[int, ...]
    left: int
    right: int


@dataclass(frozen=True)
class Node:
    """A joint of runs: a via between layers, or a bend within one layer."""

    cell: Cell
    via: bool
    arms: Mapping[Arm, str]
    stacked: frozenset[str] = frozenset()  # layers an overlay adds here
    overlaid: bool = False  # drawn in an overlay, on nothing of the base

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
    """A word: a bundle of native contacts, a port, a rail's net or a stub end."""

    kind: Literal["bundle", "port", "rail"]
    text: str
    line: int
    start: int
    end: int  # last column of the word, before any arrow
    arrow: Arrow | None = None
    diode: bool = False
    span: tuple[int, int] = (0, 0)  # columns of the word and its arrow
    overlaid: bool = False  # a port drawn in an overlay, over the base picture

    @property
    def net(self) -> str:
        if self.kind == "port":
            return self.text[1:]
        return self.text.split(".")[0]

    @property
    def terminal_kind(self) -> Kind:
        suffix = self.text.split(".")[1] if "." in self.text else ""
        return "gate" if suffix == "g" else "sd"


@dataclass
class _Grid:
    rows: list[str]
    margin: int
    names: dict[int, str] = field(default_factory=dict)
    comments: dict[int, tuple[int, str]] = field(default_factory=dict)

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

    def band_of(self, line: int) -> Band | None:
        for band in self.bands:
            if line in band.lines:
                return band
        return None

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
        last) of a wide picture if given."""
        kept = self.formatted().rstrip("\n").split("\n")
        header = kept.pop(0) if self.header else None
        width = max(len(line) for line in [*kept, header or ""])
        number = len(str(len(kept)))
        pad = " " * (number + 2)
        tens = "".join(
            str(c // 10 % 10) if c % 10 == 0 else " " for c in range(1, width + 1)
        )
        units = "".join(str(c % 10) for c in range(1, width + 1))
        first, last = columns or (1, width)
        cut = slice(first - 1, last)
        out = [pad + tens[cut], pad + units[cut]]
        if header is not None:
            out.append(pad + header[cut])
        out += [f"{i:>{number}}  {line[cut]}" for i, line in enumerate(kept, 1)]
        return "\n".join(line.rstrip() for line in out) + "\n"

    def formatted(self) -> str:
        """The kept form: Unicode, column for column with the source."""
        out = [list(row) for row in self.lines]
        for (line, col), glyph in self._glyphs.items():
            out[line][col] = glyph
        text = ["".join(row).rstrip() for row in out]
        for line, (col, comment) in self._comments.items():
            text[line] = text[line].ljust(col) + comment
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


_WORD = re.compile(r"@[A-Za-z_]\w*|@|[A-Za-z_]\w*(?:\.[A-Za-z_]\w*)?")
_BUNDLE = re.compile(r"[A-Za-z_]\w*\.(sd|g)")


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
    for i, row in enumerate(grid.rows):
        if row and not row[0].isspace():
            names[i] = row.split()[0]
    margin = max((len(n) + 1 for n in names.values()), default=0)
    grid.margin = margin
    if grid.rows and _is_header(grid.rows[0], margin):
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
    grid.names = names
    reader = _Reader(grid, horizontal, vertical)
    reader.read()
    rows = {band.name for band in reader.bands}
    for line, name in names.items():
        if reader.band_line.get(line) is None and name in rows:
            raise _error((line, 0), f"a line and a row are both named {name}")
    return Picture(
        text,
        tuple(grid.rows),
        margin,
        header,
        {k: v for k, v in names.items() if reader.band_line.get(k) is None},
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
    )


def _is_header(row: str, margin: int) -> bool:
    body = row[margin:].split()
    return bool(body) and all(len(t) == 1 and t.isupper() for t in body)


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
        self._rail_labels()
        self._attach_checks()
        self._render()

    # Rows ---------------------------------------------------------------

    def _bands(self) -> None:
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
                    raise _error(
                        (line, left), f"{band.name}: brackets move between lines"
                    )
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

    # Words --------------------------------------------------------------

    def _words(self) -> None:
        for line, row in enumerate(self.grid.rows):
            body = row[: len(row)]
            for match in _WORD.finditer(body):
                start, end = match.start(), match.end() - 1
                if start < self.grid.margin or (line, start) in self.text:
                    continue
                word = match.group()
                if word == "v" and self._after_label(line, start):
                    continue  # an ASCII arrow, read with its label
                for col in range(start, end + 1):
                    self.text[(line, col)] = word
                self._word(line, start, end, word)

    def _after_label(self, line: int, col: int) -> bool:
        row = self.grid.rows[line]
        before = row[:col].rstrip()
        return bool(before) and bool(
            _BUNDLE.search(before.split()[-1] if before.split() else "")
        )

    def _word(self, line: int, start: int, end: int, word: str) -> None:
        row = self.grid.rows[line]
        if word.startswith("@"):
            self.labels.append(Label("port", word, line, start, end, span=(start, end)))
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
        self.labels.append(
            Label("bundle", word, line, start, end, arrow, diode, (start, span_end))
        )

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
        for cell in self.cells():
            if cell in self.text or cell in self.brackets:
                continue
            ch = self.grid.char(cell)
            band = self.band_line.get(cell[0])
            if ch in glyphs.HORIZONTAL:
                if ch == glyphs.RAIL and cell[0] in rail_lines:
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
                if band is None:
                    raise _error(cell, "= draws a tap's rail, inside a row's brackets")
                self.rail_cells.add(cell)
            elif ch in (glyphs.VIA, glyphs.ASCII_JOINT):
                self.joints[cell] = ("via", None, None)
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
            elif ch in (glyphs.UP, glyphs.DOWN, glyphs.BOTH, "^", ":"):
                raise _error(cell, f"{ch!r} must follow a bundle label")
            else:
                raise _error(cell, f"unknown character {ch!r}")

    def _beside_rail(self, cell: Cell, rail_lines: set[int]) -> bool:
        """Whether a crossing would cross a rail: rail on either side of it."""
        line, col = cell
        for side in (self.grid.char((line, col - 1)), self.grid.char((line, col + 1))):
            if side == glyphs.ASCII_RAIL or (
                side == glyphs.RAIL and line in rail_lines
            ):
                return True
        return False

    def _rail_neighbor(self, cell: Cell) -> bool:
        """Unicode m1 on a tap band beside a bare net word is the native rail."""
        line, col = cell
        row = self.grid.rows[line]
        for step in (-1, 1):
            c = col
            while 0 <= c < len(row) and row[c] == glyphs.RAIL:
                c += step
            if 0 <= c < len(row) and row[c] == " ":
                c += step
            word = self.text.get((line, c))
            if word is not None and not word.startswith("@") and "." not in word:
                return True
        return False

    def _digit(self, cell: Cell, layer: str) -> None:
        line, col = cell
        left, right = self.grid.char((line, col - 1)), self.grid.char((line, col + 1))
        runs = (
            "-+*" + "".join(glyphs.HORIZONTAL) + "".join(glyphs.CROSSINGS) + glyphs.VIA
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
        return kind == "via" or (arms is not None and arm in arms)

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

    def _rail_labels(self) -> None:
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
                    f"{label.text!r} is neither net.sd, net.g, @port nor a rail's net",
                )
            for cell in self.rail_cells:
                if cell[0] == label.line:
                    self.rails[cell] = label.text
            self.labels[i] = label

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
        line, col = cell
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
                self.glyphs[cell] = glyph
        hiding: dict[Cell, Run] = {}
        # A crossing glyph that shows both lines says neither's layer, so a
        # run must show its layer in a cell of its own.
        drawn = self.crossings | self.text.keys() | self.brackets
        shown = {r.index for r in self.runs if any(c not in drawn for c in r.cells)}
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
            if node.via:
                self.glyphs[cell] = glyphs.VIA
            else:
                layer = next(iter(node.arms.values()))
                self.glyphs[cell] = glyphs.JOIN_GLYPH[
                    (glyphs.FAMILY[layer], frozenset(node.arms))
                ]
        for cell in self.rail_cells:
            self.glyphs[cell] = glyphs.RAIL
        for label in self.labels:
            if label.kind != "bundle" or label.arrow is None:
                continue
            start, end = label.end + 1, label.span[1]
            mark = {"up": glyphs.UP, "down": glyphs.DOWN, "both": glyphs.BOTH}[
                label.arrow
            ]
            for col in range(start, end + 1):
                if self.grid.char((label.line, col)) != " ":
                    self.glyphs[(label.line, col)] = mark


def _step(cell: Cell, arm: Arm) -> Cell:
    dl, dc = glyphs.STEP[arm]
    return (cell[0] + dl, cell[1] + dc)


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
    ``top`` that retraces one of ``base``'s is the same conductor; a via of
    ``top`` on one of ``base``'s vias stacks on it, and on one of its runs it
    joins that run there, unless it would touch a via of that run. A bend of
    ``top`` can't sit on ``base``'s metal: only vias join layers.

    A line of ``top`` may name a line of ``base``'s or a row, which is its
    first line. A column of ``top`` must stand on lines of ``base`` that
    follow on, as its own do: naming can't spread its lines apart or fold
    them together. Of labels, ``top`` may draw ports only: each touches a
    run of ``top`` directly, or stands beside a column of either picture.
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

    base_cells = {
        (run.horizontal, cell): run for run in base.runs for cell in run.cells
    }
    runs = list(base.runs)
    nodes = dict(base.nodes)
    for node in top.nodes.values():
        cell = move(node.cell)
        on_metal = cell in nodes or any((h, cell) in base_cells for h in (True, False))
        if not node.via and on_metal:
            raise _error(
                node.cell,
                "the overlay bends on metal below; draw a via if they connect",
            )
        if cell in nodes:
            # A via stacked on one below: its runs leave on their own layers.
            below = nodes[cell]
            nodes[cell] = Node(
                cell,
                True,
                below.arms,
                below.stacked | frozenset(node.arms.values()) | node.stacked,
            )
            continue
        stacked: set[str] = set(node.arms.values())
        arms: dict[Arm, str] = {}
        split = False
        for horizontal in (True, False):
            run = base_cells.get((horizontal, cell))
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
            runs[run.index] = before
            runs.append(after)
            for c in before.cells:
                base_cells[(horizontal, c)] = before
            for c in after.cells:
                base_cells[(horizontal, c)] = after
            if before.cells:
                arms["l" if horizontal else "u"] = run.layer
            if after.cells:
                arms["r" if horizontal else "d"] = run.layer
            split = True
        if split:
            nodes[cell] = Node(cell, True, arms, frozenset(stacked))
        else:
            nodes[cell] = replace(node, cell=cell, overlaid=True)
    for run in top.runs:
        cells = tuple(move(c) for c in run.cells)
        retraced = all(
            c in nodes
            or (
                (r := base_cells.get((run.horizontal, c))) is not None
                and r.layer == run.layer
            )
            for c in cells
        )
        if retraced:
            continue  # it retraces a run below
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
    return replace(
        base,
        nodes=nodes,
        runs=tuple(runs),
        labels=base.labels + ports,
        crossings=base.crossings | {move(c) for c in top.crossings},
    )
