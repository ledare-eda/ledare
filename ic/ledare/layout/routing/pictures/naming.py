"""How an expansion names what a picture draws, by the picture's own names.

What a label draws is named after its bundle (``pmos.clk.gate.access``). The
rest (vias, landings on a track, bends, wires, runs' free ends and arrows to
the cell's edge) is named after the columns and lines that it is drawn in,
so that a name survives an edit that moves its element: a column by its
letter in the header, a line by its name in the margin, which a row's first
line takes from its row. A column or a line without a name is named after the nearest
named one before it, left or above, and how far it is from that one
(``N+3``, ``pmos+1``); with none before it, by its number, as the parser's
messages count (``C29``, ``L3``). See ic/ledare/docs/pictures.md, "How
elements are named".
"""

from __future__ import annotations

from bisect import bisect_right

from ic.ledare.layout.routing.pictures.glyphs import Side
from ic.ledare.layout.routing.pictures.picture import Cell, Picture, Run


class Names:
    """The names of a picture's columns, lines and cells, and of what it
    draws in them."""

    def __init__(self, picture: Picture) -> None:
        self._columns = sorted(picture.header.items())
        # A line's name is its first in the margin: where frames stand side
        # by side, its first field that names a row or the line.
        named = dict(picture.line_names)
        for band in sorted(picture.bands, key=lambda b: b.frame):
            named.setdefault(band.lines[0], band.name)
        self._lines = sorted(named.items())

    def column(self, col: int) -> str:
        """``N``, ``N+3`` three columns right of N, or ``C29``."""
        return _named(self._columns, col, "C")

    def line(self, line: int) -> str:
        """``high``, ``pmos+1`` the line below pmos's first, or ``L3``."""
        return _named(self._lines, line, "L")

    def cell(self, cell: Cell) -> str:
        """Its column, then its line: ``N.high``."""
        return f"{self.column(cell[1])}.{self.line(cell[0])}"

    def via(self, cell: Cell) -> str:
        return f"via.{self.cell(cell)}"

    def bend(self, cell: Cell) -> str:
        return f"bend.{self.cell(cell)}"

    def landing(self, cell: Cell) -> str:
        """A column's landing on a collector's track (◆), by its cell."""
        return f"landing.{self.cell(cell)}"

    def end(self, cell: Cell) -> str:
        """A run's end at nothing, by its cell."""
        return f"end.{self.cell(cell)}"

    def edge(self, cell: Cell, side: Side) -> str:
        """An arrow to the cell's edge: by its column for the top or the
        bottom, by its line for the left or the right, and its side."""
        across = (
            self.column(cell[1]) if side in ("top", "bottom") else self.line(cell[0])
        )
        return f"edge.{across}.{side}"

    def wire(self, run: Run) -> str:
        """A horizontal run by its line and its ends' columns, left to
        right; a vertical one by its column and its ends' lines, top to
        bottom. An end is the via or bend there, else the run's last cell."""
        first = run.start or run.first
        last = run.end or run.last
        if run.horizontal:
            along = self.line(first[0])
            ends = (self.column(first[1]), self.column(last[1]))
        else:
            along = self.column(first[1])
            ends = (self.line(first[0]), self.line(last[0]))
        return f"wire.{along}.{ends[0]}-{ends[1]}"


def _named(names: list[tuple[int, str]], at: int, letter: str) -> str:
    k = bisect_right(names, at, key=lambda named: named[0])
    if not k:
        return f"{letter}{at + 1}"
    where, name = names[k - 1]
    return name if where == at else f"{name}+{at - where}"
