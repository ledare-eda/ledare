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
unchecked the report lists without a finding."""

from __future__ import annotations

from collections.abc import Sequence
from dataclasses import dataclass

from ic.ledare.layout import fingers as fingers_lib
from ic.ledare.layout.cell import Cell, Shape
from ic.ledare.layout.geometry import Rect, regions
from ic.ledare.layout.signoff import report_pb2
from ic.ledare.pdk import signoff_pb2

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


def us(shapes: Sequence[Shape]) -> list[U]:
    """Each U of the outline of the pieces of `shapes`' COMP (see the
    module's docstring), by its floor; none of a hole's outline."""
    rects = [s.rect for s in shapes if s.layer in _COMP]
    out: list[U] = []
    for group in regions(rects):
        for loop in _outline([rects[i] for i in group]):
            # A hole's loop, clockwise, is no U's, as a ring is SH.7's; the
            # piece's outline around it is held all the same.
            if _area(loop) > 0:
                out.extend(_floors(loop))
    return sorted(out, key=lambda u: (u.start, u.end))


def _outline(rects: Sequence[Rect]) -> list[list[_Point]]:
    """The loops of the outline of the union of `rects`, each by its
    corners, the union on its left: anticlockwise around a piece,
    clockwise around a hole. Where two parts meet at a corner's point
    alone, the loops turn left there, so that each part has its own."""
    xs = sorted({e for r in rects for e in (r.x0, r.x1)})
    ys = sorted({e for r in rects for e in (r.y0, r.y1)})
    covered = {
        (i, j)
        for i in range(len(xs) - 1)
        for j in range(len(ys) - 1)
        if any(
            r.x0 <= xs[i] and xs[i + 1] <= r.x1 and r.y0 <= ys[j] and ys[j + 1] <= r.y1
            for r in rects
        )
    }
    # Each side of a covered cell that no covered cell is beside, directed
    # so that the cell is on its left.
    leaving: dict[_Point, list[_Point]] = {}
    for i, j in covered:
        x0, x1, y0, y1 = xs[i], xs[i + 1], ys[j], ys[j + 1]
        sides = (
            ((i, j - 1), (x0, y0), (x1, y0)),
            ((i + 1, j), (x1, y0), (x1, y1)),
            ((i, j + 1), (x1, y1), (x0, y1)),
            ((i - 1, j), (x0, y1), (x0, y0)),
        )
        for beside, a, b in sides:
            if beside not in covered:
                leaving.setdefault(a, []).append(b)
    loops: list[list[_Point]] = []
    while leaving:
        start = min(leaving)
        points = [start]
        at = start
        previous: _Point | None = None
        while True:
            choices = leaving[at]
            following = (
                choices[0]
                if len(choices) == 1 or previous is None
                else max(choices, key=lambda b: _turn(previous, at, b))
            )
            choices.remove(following)
            if not choices:
                del leaving[at]
            previous, at = at, following
            if at == start:
                break
            points.append(at)
        loops.append(_corners(points))
    return loops


def _turn(a: _Point, b: _Point, c: _Point) -> int:
    """Which way the outline turns at `b`, from `a` to `c`: 1 left, -1
    right, 0 on, and -2 back."""
    cross = (b[0] - a[0]) * (c[1] - b[1]) - (b[1] - a[1]) * (c[0] - b[0])
    if cross:
        return 1 if cross > 0 else -1
    dot = (b[0] - a[0]) * (c[0] - b[0]) + (b[1] - a[1]) * (c[1] - b[1])
    return 0 if dot > 0 else -2


def _corners(points: Sequence[_Point]) -> list[_Point]:
    """`points`, a loop's, without those where it runs straight on."""
    n = len(points)
    return [
        points[k]
        for k in range(n)
        if _turn(points[k - 1], points[k], points[(k + 1) % n]) != 0
    ]


def _area(loop: Sequence[_Point]) -> int:
    """Twice the loop's signed area: positive anticlockwise."""
    n = len(loop)
    return sum(
        loop[k][0] * loop[(k + 1) % n][1] - loop[(k + 1) % n][0] * loop[k][1]
        for k in range(n)
    )


def _floors(loop: Sequence[_Point]) -> list[U]:
    """Each edge of an anticlockwise `loop` between two concave corners,
    where it turns right, with the edges before and after it."""
    n = len(loop)
    if n < 6:
        return []
    concave = [_turn(loop[k - 1], loop[k], loop[(k + 1) % n]) < 0 for k in range(n)]
    out: list[U] = []
    for k in range(n):
        if concave[k] and concave[(k + 1) % n]:
            before = _length(loop[k - 1], loop[k])
            after = _length(loop[(k + 1) % n], loop[(k + 2) % n])
            out.append(U(loop[k], loop[(k + 1) % n], (before, after)))
    return out


def _length(a: _Point, b: _Point) -> int:
    return abs(b[0] - a[0]) + abs(b[1] - a[1])


def on_floor(u: U, shapes: Sequence[Shape], found: Sequence[fingers_lib.Finger]) -> str:
    """The item of `u`: the devices whose gates' channels have an edge on
    its floor, of `found`, joined by "/" in order of their names; or, where
    none has, the nets of the COMP of `shapes` with an edge there."""
    (x0, y0), (x1, y1) = u.start, u.end

    def lies(rect: Rect) -> bool:
        if y0 == y1:
            low, high = sorted((x0, x1))
            return y0 in (rect.y0, rect.y1) and rect.x0 < high and low < rect.x1
        low, high = sorted((y0, y1))
        return x0 in (rect.x0, rect.x1) and rect.y0 < high and low < rect.y1

    devices = sorted({f.device for f in found if lies(f.channel)})
    if devices:
        return "/".join(devices)
    nets = sorted(
        {s.net for s in shapes if s.layer in _COMP and s.net and lies(s.rect)}
    )
    return "/".join(nets) or "COMP"


def findings(
    cell: Cell,
    hazard: signoff_pb2.UShapedDiffusion,
    *,
    fingers: Sequence[fingers_lib.Finger] = (),
) -> list[report_pb2.SignoffFinding]:
    """The U-shaped diffusion's findings of finished `cell`, whose own
    `fingers` are found: each U of its own COMP (`us`), by its item, once;
    none where the PDK doesn't answer the hazard by its rule."""
    if hazard.WhichOneof("answer") != "limits":
        return []
    own = [f for f in fingers if not f.path]
    found: dict[str, list[U]] = {}
    for u in us(cell.shapes):
        found.setdefault(on_floor(u, cell.shapes, own), []).append(u)
    return [
        report_pb2.SignoffFinding(
            hazard=HAZARD,
            item=item,
            # How many Us, which a decline pins (`guideline_declines`'
            # at_most), so that one more under a declined item fails it.
            value=len(found_us),
            unit="U",
            source=hazard.source,
            guideline=hazard.guideline,
            context=(
                f"{_described(found_us)}, {item}'s diffusion narrower than "
                f"its neighbours' on both sides; {hazard.limits.rule} advises "
                "against U-shaped COMP"
            ),
        )
        for item, found_us in sorted(found.items())
    ]


def _described(found: Sequence[U]) -> str:
    """The Us that `found` are, in words: their mouths and their walls."""
    words = "; ".join(
        f"a mouth {u.mouth / 1000:g} um wide between walls "
        f"{u.walls[0] / 1000:g} and {u.walls[1] / 1000:g} um deep"
        for u in found
    )
    if len(found) == 1:
        return f"a U of COMP with {words}"
    return f"{len(found)} Us of COMP, with {words}"


def held(cell: Cell) -> int:
    """How many pieces of the block's own COMP the check holds."""
    return len(regions([s.rect for s in cell.shapes if s.layer in _COMP]))
