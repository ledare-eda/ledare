"""The U-shaped diffusion's check of a finished cell: each U of the block's
own diffusion and taps, in the sign-off report's findings.

GF180MCU's SH.6 asks for "No U-shaped COMP, especially when X <1.0um and/or
Y<0.5um", a guideline. The DRC package's guideline deck reports a U whose
walls are at least as deep as its mouth is wide, so that a U whose widths
differ by less than its mouth passes unreported, a shallow one, which the
guideline counts as especially bad. The check reports every U: wherever the
outline of a piece of the cell's COMP, its `diff` and `tap` merged, steps
in at two concave corners joined by an edge, the U's floor, its walls of any
depth. The rows draw one wherever a group of fingers narrower than its
neighbours has a "~" on both sides (decisions/rows.md, "A mark between two
neighbours in a row's string states their diffusion: ..."); a block's own
`Layout.add` may draw one too. A hole's outline, a ring's inside, is no U's,
as a ring is SH.7's, which the deck checks; the outline of a piece around
it is held as any other's.

It holds the block's own shapes, as a placed block's are its own layout's,
which its own sign-off holds. Its item is the devices whose gates stand on
the U's floor, joined by "/" in order of their names, "MD1", "M7/MD7", as
`fingers` finds them; or, where no gate stands there, the nets of the
diffusion on the floor, "vss". The rule states no figure, so a finding has
limit and ratio 0, and every one falls short; its value is how many Us its
item names, which a decline pins as their exact count, as the redundant
cuts' decline pins its single cuts', so that a U more under a declined
item fails the decline; its `context` gives each U's mouth and walls. The descriptor's answer says whether it runs: by
its rule (`limits`); a hazard that a deck answers is DRC's, and one that is
unchecked the report lists without a finding.

The check is the crate `u_shaped_diffusion`'s (u_shaped_diffusion.rs),
which this module calls through the sign-off report's extension,
`ledare.signoff._report`, the cell's own COMP and its own fingers'
channels as plain data (proposals/layout_in_rust.md, step 15c): their
rectangles, and their nets and devices as their text's "surrogatepass"
bytes, which the crate compares and orders as Python's code points, and
gives back in its findings' items and words, of which this module makes
their messages. The sign-off program reads the check of the cells read of
their message in Rust, through `signoff_cells` (signoff/cells/rings.rs, step 15g5), with
the fingers found once there; this module's Python inputs stay for its
tests until step 15j moves them."""

from __future__ import annotations

from collections.abc import Collection, Sequence
from dataclasses import dataclass

from ledare.layout import fingers as fingers_lib
from ledare.layout.cell import Cell, Shape
from ledare.pdk import signoff_pb2
from ledare.signoff import _report, report_pb2
from ledare.signoff.cell_tree import rect
from ledare.signoff.messages import serialized

HAZARD = "u_shaped_diffusion"

# The layers of COMP, which merge into one piece where they touch.
_COMP = ("diff", "tap")

_Point = tuple[int, int]


@dataclass(frozen=True)
class U:
    """A U of a piece of diffusion: its floor, from `start` to `end` along
    the outline, which keeps the piece on its left, and its walls' lengths,
    the edges before and after the floor, in nm."""

    start: _Point
    end: _Point
    walls: tuple[int, int]

    @property
    def mouth(self) -> int:
        """The floor's length, the U's mouth's width."""
        return abs(self.end[0] - self.start[0]) + abs(self.end[1] - self.start[1])


def _text(name: str) -> bytes:
    return name.encode("utf-8", "surrogatepass")


def _words(text: bytes) -> str:
    return text.decode("utf-8", "surrogatepass")


def _comp(shapes: Collection[Shape]) -> list[tuple[int, int, int, int]]:
    return [rect(s.rect) for s in shapes if s.layer in _COMP]


def us(shapes: Collection[Shape]) -> list[U]:
    """Each U of the outline of the pieces of `shapes`' COMP (see the
    module's docstring), by its floor; none of a hole's outline."""
    return [
        U(start, end, walls) for start, end, walls in _report.u_shapes(_comp(shapes))
    ]


def findings(
    cell: Cell,
    hazard: signoff_pb2.UShapedDiffusion,
    *,
    fingers: Sequence[fingers_lib.Finger] = (),
) -> list[report_pb2.SignoffFinding]:
    """The U-shaped diffusion's findings of finished `cell`, whose own
    `fingers` are found: each U of its own COMP (`us`), by its item, once;
    none where the PDK doesn't answer the hazard by its rule. An item is the
    devices whose gates' channels have an edge on its floor, joined by "/"
    in order of their names; or, where none has, the nets of the COMP with
    an edge there, or "COMP"."""
    if hazard.WhichOneof("answer") != "limits":
        return []
    own = [(_text(f.device), rect(f.channel)) for f in fingers if not f.path]
    comp = [(rect(s.rect), _text(s.net)) for s in cell.shapes if s.layer in _COMP]
    found = _report.u_shaped_findings(
        comp, own, serialized(hazard, signoff_pb2.UShapedDiffusion, "limits")
    )
    return [
        report_pb2.SignoffFinding(
            hazard=HAZARD,
            item=_words(item),
            # How many Us, which a decline pins (`guideline_declines`'
            # at_most), so that one more under a declined item fails it.
            value=value,
            unit="U",
            source=hazard.source,
            guideline=hazard.guideline,
            context=_words(context),
        )
        for item, value, context in found
    ]


def held(cell: Cell) -> int:
    """How many pieces of the block's own COMP the check holds."""
    return _report.u_shaped_held(_comp(cell.shapes))
