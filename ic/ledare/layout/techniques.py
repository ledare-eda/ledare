"""Checks of the techniques that a cell's rows state in their plan, made
from the drawn cell: so far, where each pair of nets that cross the axis
crosses (`misplaced`), the dummy fingers at the rows' ends (`undummied`),
the columns kept off a clear group's rows (`uncleared`), and the metal and
tap-rail connections of column shields (`unshielded`). Authored routing on
native rows (`Layout.place_rows`), such as a routing picture's, states its
techniques with `Layout.state` instead (`Shielded`, `Cleared`, `Spaced`,
`Widened`), which `unshielded_columns`, `uncleared_rows`, `unspaced_nets`
and `narrow_wires` check.

A technique is chosen in the rows' plan, by the rows' generator, a block's
author, an agent or a solver, and the library draws it by its rules. These
checks don't trust either: they read the cell's shapes, as LVS reads them
for the connections and `pinning` for the pins, and compare them with what
the plan states. `Layout.finish` runs them on every cell that has rows, in
milliseconds, as it checks the pins.

The rows' axis is at x = 0, where `Layout.rows` draws them, and their rows
are the bands of diffusion and taps that stack from the top of the rows
down, one per row of the plan: channel k is the gap between the bands of
rows k - 1 and k, channel 0 above the top band and the last below the
bottom one. A pair crosses the axis on "m2" tracks of its own, above the
other tracks of its channel. A transistor's finger is a "diff" shape
without a net, its channel (cell.proto), whose gate is the net of the
"poly" over it, and whose source and drain are the nets of the "diff"
shapes beside it: a device's fingers are the channels with its gate, and
its source and drain beside them, as fingers.py recognises them.
"""

from __future__ import annotations

from collections.abc import Collection, Mapping, Sequence
from dataclasses import dataclass

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import primitives
from ic.ledare.layout.cell import Pin, Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.rows import mirroring
from ic.ledare.layout.rows.dimensions import dimensions
from ic.ledare.layout.rows.mirroring import shield_map, spacing_pairs
from ic.ledare.layout.rows.native import Capacitors, Native, Resistors, own_nets
from ic.ledare.layout.rows.plan import (
    CellRow,
    Seg,
    Stack,
    Taps,
    Transistors,
    grouped,
)
from ic.ledare.layout.tech import Tech

# The rows' active layers, whose bands are the rows.
_ACTIVE = ("diff", "tap")


@dataclass(frozen=True)
class Shielded:
    """`net`'s columns flanked by `by`'s, a supply's or ground's, as a
    routing picture's `shield(net, by=...)` states it: each vertical strip
    of `net`'s metal on "m3" or above has `by`'s metal of its layer
    nearest on each side, at every height along it, which joins `by`'s tap
    rail or pin through metal (`unshielded_columns`)."""

    net: str
    by: str

    def __str__(self) -> str:
        return f'shield("{self.net}", by="{self.by}")'


@dataclass(frozen=True)
class Cleared:
    """Native rows, next to each other, over which no metal of a net but
    theirs crosses, as a routing picture's `clear(*rows)` states it: the
    rows engine's `group(columns="clear")`, on every metal
    (`uncleared_rows`)."""

    rows: tuple[str, ...]

    def __str__(self) -> str:
        return "clear(" + ", ".join(f'"{name}"' for name in self.rows) + ")"


@dataclass(frozen=True)
class Spaced:
    """Two disjoint sets of nets whose metal, on each metal from "m2" up,
    stays `times` that layer's least spacing apart, edge to edge, as a
    routing picture's `spacing(a, b, times=k)` states it (`unspaced_nets`).
    `spaced` writes each set sorted, and the two sets in order, so that a
    statement reads one way whichever set it names first."""

    a: tuple[str, ...]
    b: tuple[str, ...]
    times: int

    def __str__(self) -> str:
        return (
            f"spacing({_side_text(self.a)}, {_side_text(self.b)}, times={self.times})"
        )


@dataclass(frozen=True)
class Widened:
    """Nets whose routed wires, on each metal from "m2" up, are `nm` wide,
    as a routing picture's `width(nets, nm)` states it (`narrow_wires`).
    `widened` writes the nets sorted, so that a statement reads one way
    whatever order it names them in."""

    nets: tuple[str, ...]
    nm: int

    def __str__(self) -> str:
        return f"width({_side_text(self.nets)}, {self.nm!r})"


def widened(nets: str | Sequence[str], nm: int) -> Widened:
    """`Widened` with the nets written as a net or a sequence of nets,
    sorted; `stated_problem` says what is wrong with it."""
    return Widened(_side(nets), nm)


def width_problem(nets: Sequence[str], nm: object) -> str:
    """What is wrong with drawing nets `nets`' routed wires `nm` wide, as a
    routing statement (`Widened`, the routing IR's `Width`) writes it; ""
    if nothing is."""
    if not nets or any(not isinstance(n, str) or not n or n.isspace() for n in nets):
        return "name a net, or nets"
    if type(nm) is not int or nm <= 0:
        return f"{nm!r}: a width is a whole number of nm, more than 0"
    return ""


def spaced(a: str | Sequence[str], b: str | Sequence[str], times: int) -> Spaced:
    """`Spaced` with each set written as a net or a sequence of nets, sorted,
    and the two sets in order; `stated_problem` says what is wrong with it."""
    sides = (_side(a), _side(b))
    try:
        first, second = sorted(sides)
    except TypeError:  # a net that isn't a string, which stated_problem names
        first, second = sides
    return Spaced(first, second, times)


def _side(nets: str | Sequence[str]) -> tuple[str, ...]:
    if isinstance(nets, str):
        return (nets,)
    if isinstance(nets, (tuple, list)):
        if all(isinstance(n, str) for n in nets):
            return tuple(sorted(set(nets)))
        return tuple(nets)
    return ()


def _side_text(nets: tuple[str, ...]) -> str:
    quoted = [f'"{n}"' if isinstance(n, str) else repr(n) for n in nets]
    return quoted[0] if len(quoted) == 1 else f"({', '.join(quoted)})"


def least_spacing(tech: Tech, layer: str, times: int) -> int:
    """The distance that `times` `layer`'s least spacing is, on the grid."""
    return tech.snap_up(times * tech.space(layer))


# What authored routing on native rows states with `Layout.state`.
Stated = Shielded | Cleared | Spaced | Widened


def spacing_problem(a: Sequence[str], b: Sequence[str], times: object) -> str:
    """What is wrong with keeping nets `a` from nets `b` `times` the least
    spacing apart, as a routing statement (`Spaced`, the routing IR's
    `Spacing`) writes it; "" if nothing is."""
    for nets in (a, b):
        if not nets or any(
            not isinstance(n, str) or not n or n.isspace() for n in nets
        ):
            return "name a net, or nets, on each side"
    both = sorted(set(a) & set(b))
    if both:
        return f"{' and '.join(both)} {'is' if len(both) == 1 else 'are'} on both sides"
    if type(times) is not int or times < 2:
        return (
            f"times={times!r}: a whole number of times each layer's least "
            "spacing, at least 2 (once is the rule's own)"
        )
    return ""


def stated_problem(statement: Stated) -> str:
    """What is wrong with `statement` as written, whatever it is stated
    on; "" if nothing is."""
    if isinstance(statement, Spaced):
        wrong = spacing_problem(statement.a, statement.b, statement.times)
        return f"{statement}: {wrong}" if wrong else ""
    if isinstance(statement, Widened):
        wrong = width_problem(statement.nets, statement.nm)
        return f"{statement}: {wrong}" if wrong else ""
    if isinstance(statement, Shielded):
        for what, net in (
            ("the net to shield", statement.net),
            ("the net that shields it", statement.by),
        ):
            if not isinstance(net, str) or not net or net.isspace():
                return f"{statement}: name {what}"
        if statement.net == statement.by:
            return f"{statement}: a net can't shield itself; choose a supply or ground"
        return ""
    if not statement.rows:
        return "clear(): name the rows to keep clear"
    for name in statement.rows:
        if not isinstance(name, str) or not name or name.isspace():
            return f"{statement}: {name!r} names no row"
    repeated = sorted({n for n in statement.rows if statement.rows.count(n) > 1})
    if repeated:
        return f"{statement}: names {' and '.join(repeated)} twice"
    return ""


def cleared_rows(statement: Cleared, rows: Sequence[Native]) -> tuple[int, int] | str:
    """The first and last of `rows` (from the top down) that `statement`
    names, or why it can't name them: each is one of `rows`, a row of
    transistors or taps, they stand next to each other, as a group's rows
    do, and one is a row of transistors, whose diffusion the span is of."""
    names = [r.name for r in rows]
    unknown = [n for n in statement.rows if n not in names]
    if unknown:
        return (
            f"{statement}: no row named {' or '.join(unknown)}; the rows are "
            + ", ".join(names)
        )
    for kind, one, several in (
        (Resistors, "a row of resistors", "rows of resistors"),
        (Capacitors, "a row of a capacitor", "rows of a capacitor each"),
    ):
        passive = [n for n in statement.rows if isinstance(rows[names.index(n)], kind)]
        if passive:
            return (
                f"{statement}: {' and '.join(passive)} "
                f"{'is ' + one if len(passive) == 1 else 'are ' + several}; it "
                "keeps rows of transistors and taps clear"
            )
    held = sorted(names.index(n) for n in statement.rows)
    first, last = held[0], held[-1]
    between = [
        names[k] for k in range(first, last + 1) if names[k] not in statement.rows
    ]
    if between:
        return (
            f"{statement}: its rows aren't next to each other, as "
            f"{' and '.join(between)} {'is' if len(between) == 1 else 'are'} "
            "between them; name every row from the first to the last"
        )
    if not any(isinstance(rows[k], Transistors) for k in range(first, last + 1)):
        return (
            f"{statement}: its rows hold no transistors, whose diffusion it keeps clear"
        )
    return first, last


def bands(shapes: Collection[Shape], rows: Rect) -> list[tuple[int, int]]:
    """The y extents of the rows within `rows`, from the top down: the
    `shapes` of diffusion and taps inside it, joined where their extents
    in y overlap or touch."""
    spans = sorted(
        (s.rect.y0, s.rect.y1)
        for s in shapes
        if s.layer in _ACTIVE and _inside(s.rect, rows)
    )
    joined: list[tuple[int, int]] = []
    for y0, y1 in spans:
        if joined and y0 <= joined[-1][1]:
            joined[-1] = (joined[-1][0], max(joined[-1][1], y1))
        else:
            joined.append((y0, y1))
    return joined[::-1]


def misplaced(shapes: Collection[Shape], rows: Rect, plan: Stack) -> list[str]:
    """How the crossings that rows drew from `plan`, within `rows`, their
    extent, differ from where the plan states them, from the cell's
    `shapes`: each net of a pair that crosses has "m2" across the axis,
    x = 0, in its crossing's channel, between the rows above and below it,
    which the cell's diffusion and taps give (`bands`). If those aren't as
    many as the plan's rows, the channels can't be found, and that is the
    problem. (A net may cross the axis elsewhere too: a track of a split
    net's side whose terminal is on the axis, in a row that isn't
    mirrored, reaches across it.) The highest crossing of each net gives
    the pair's two axis tracks. Four-track pairs also have both nets'
    horizontal metal at those heights and one pitch outside them; a
    two-track pair has each net only on its own axis track. These checks
    read rectangles, not the router's track counts or column placements."""
    if not plan.crossings:
        return []
    found = bands(shapes, rows)
    count = len(plan.cell_rows())
    if len(found) != count:
        return [
            f"the rows' diffusion and taps are in {len(found)} bands from y = "
            f"{_um(rows.y0)} to {_um(rows.y1)} um, but their plan has "
            f"{count} rows, so the channels where its pairs cross the "
            "axis can't be found"
        ]
    problems: list[str] = []
    for c in plan.crossings:
        k = c.channel
        low = found[k][1] if k < len(found) else rows.y0
        high = found[k - 1][0] if k > 0 else rows.y1
        axis: dict[str, Rect] = {}
        for net in (c.rising, c.falling):
            across = [
                s.rect
                for s in shapes
                if s.layer == "m2"
                and s.net == net
                and s.rect.x0 < 0 < s.rect.x1
                and low < s.rect.y0
                and s.rect.y1 < high
            ]
            if not across:
                problems.append(
                    f"{net} has no m2 across the axis, at x = 0, in channels[{k}], "
                    f"from y = {_um(low)} to {_um(high)} um, where {c!r} crosses it"
                )
            else:
                # Ordinary tracks may also cross the axis below the
                # crossing. Its own track is above them.
                axis[net] = max(across, key=lambda r: r.y0)
        if len(axis) != 2:
            continue
        rising, falling = axis[c.rising], axis[c.falling]
        if rising.y0 >= falling.y0:
            problems.append(
                f"{c!r}: the rising net's m2 crosses above the falling net's"
            )
            continue
        pitch = falling.y0 - rising.y0
        levels = (rising.y0 - pitch, rising.y0, falling.y0, falling.y0 + pitch)
        for net in (c.rising, c.falling):
            drawn = {
                s.rect.y0
                for s in shapes
                if s.layer == "m2"
                and s.net == net
                and s.rect.height == rising.height
                and s.rect.width > s.rect.height
                and low < s.rect.y0
                and s.rect.y1 < high
            }
            if c.style == "four_tracks":
                valid = set(levels) <= drawn
            else:
                valid = drawn & {rising.y0, falling.y0} == {axis[net].y0}
            if not valid:
                problems.append(
                    f"{c!r}: {net}'s m2 tracks do not have the stated {c.style} pattern"
                )
    return problems


def undummied(
    shapes: Collection[Shape],
    rows: Rect,
    plan: Stack,
    devices: Mapping[str, circuit_pb2.Mosfet],
) -> list[str]:
    """How the dummy fingers that rows drew from `plan`, within `rows`,
    their extent, differ from what the plan states (`Transistors.dummies`),
    from the cell's `shapes`: each row of transistors has as many at each
    of its outer ends as the plan states, and no more, none where it states
    none. They are the outermost fingers of its band (`bands`), each with
    its gate on the row's bulk (the bulk of its `devices`) and diffusion of
    one net on both sides. The next finger in is the row's end finger, of
    the device that the plan puts at that end (at a mirrored row's right
    end, its right half's last): it has that device's gate, and its source
    and drain beside it, and shares its diffusion with the innermost dummy.
    (Whether a channel of the right nets is a dummy or a schematic device,
    which LVS tells, the fingers' recognition (`fingers.py`) decides: a
    schematic device on a dummy's nets at a row's end, as the mirror bank's
    MD is, is the row's end device here.)"""
    cells = plan.cell_rows()
    stated = [(k, row) for k, row in enumerate(cells) if isinstance(row, Transistors)]
    if not stated:
        return []
    found = bands(shapes, rows)
    if len(found) != len(cells):
        return [
            f"the rows' diffusion and taps are in {len(found)} bands from y = "
            f"{_um(rows.y0)} to {_um(rows.y1)} um, but their plan has "
            f"{len(cells)} rows, so the rows' dummies can't be found"
        ]
    problems: list[str] = []
    polys = [s for s in shapes if s.layer == "poly" and s.net]
    for k, row in stated:
        y0, y1 = found[k]
        band = Rect(rows.x0, y0, rows.x1, y1)
        channels = sorted(
            (
                s.rect
                for s in shapes
                if s.layer == "diff" and not s.net and _inside(s.rect, band)
            ),
            key=lambda r: r.x0,
        )
        regions = [
            s for s in shapes if s.layer == "diff" and s.net and _inside(s.rect, band)
        ]
        bulk = devices[row.left[0]].b if row.left[0] in devices else ""
        right = row.left[-1] if row.right is None else row.right[-1]
        for side, order, name in (
            ("left", channels, row.left[0]),
            ("right", channels[::-1], right),
        ):
            wrong = _end(order, row.dummies, bulk, regions, polys)
            if not wrong and name in devices:
                wrong = _end_finger(
                    order[row.dummies], row.dummies, name, devices[name], regions, polys
                )
            if wrong:
                problems.append(
                    f"{plan.row_name(k)}, {row!r}: at its {side} end, {wrong}"
                )
    return problems


def uncleared(
    shapes: Collection[Shape],
    rows: Rect,
    plan: Stack,
    devices: Mapping[str, circuit_pb2.Mosfet],
) -> list[str]:
    """How the shapes within `rows`, their extent, break the groups of
    `plan` whose columns are "clear": for each, the nets that aren't its own
    whose "m3" crosses its span, the span that the library's rule 5 keeps
    clear (`routing.keep_outs`): in y its rows, the bands of the first to
    the last (`bands`), and in x the extent of their diffusion, every
    "diff" shape in those bands, its devices' channels, sources and drains
    and the dummies'. Its own nets are its devices' terminals and bulks (of
    `devices`), and its tap rows' nets. Metal of other layers, and of its
    own nets, is the matching test's (no unrelated metal), not this check's.
    If the bands aren't as many as the plan's rows, the groups' rows can't
    be found, and that is the problem."""
    clear = [g for g in grouped(plan.rows) if g.group.columns == "clear"]
    if not clear:
        return []
    cells = plan.cell_rows()
    found = bands(shapes, rows)
    if len(found) != len(cells):
        return [
            f"the rows' diffusion and taps are in {len(found)} bands from y = "
            f"{_um(rows.y0)} to {_um(rows.y1)} um, but their plan has "
            f"{len(cells)} rows, so the rows of its clear groups can't be found"
        ]
    problems: list[str] = []
    for g in clear:
        nets = own_nets(cells[g.first : g.last + 1], devices)
        statement = f'{g.path}, group(name="{g.group.name}", columns="clear", ...)'
        problems += _crossed(
            shapes,
            rows,
            found,
            g.first,
            g.last,
            nets,
            ("m3",),
            statement,
            "columns",
            shapes,
        )
    return problems


def uncleared_rows(
    shapes: Collection[Shape],
    rows: Rect,
    cells: Sequence[CellRow],
    statements: Sequence[Cleared],
    devices: Mapping[str, circuit_pb2.Mosfet],
    layers: Sequence[str],
    metal: Collection[Shape] | None = None,
) -> list[str]:
    """How the shapes within `rows`, the extent of native rows `cells`
    (from the top down), break `statements`: for each, the nets that
    aren't its rows' own (`own_nets`) whose shapes on any of `layers` cross
    its span, as `uncleared` finds a clear group's "m3": in y its rows, the
    bands of the first to the last (`bands`), and in x the extent of their
    diffusion. A picture may draw metal of any layer over its rows, where
    the rows engine draws only its "m3" columns, so `Layout.finish` keeps
    the span clear of every conductor that cuts join ("li" on SKY130, and
    the metals). The rows are found in `shapes`, the cell's own, and the
    metal that crosses them in `metal`, if given: the blocks placed in the
    cell too, whose diffusion isn't the rows'. If the bands aren't as many
    as the rows, the rows can't be found, and that is the problem."""
    if not statements:
        return []
    found = bands(shapes, rows)
    if len(found) != len(cells):
        return [
            f"the rows' diffusion and taps are in {len(found)} bands from y = "
            f"{_um(rows.y0)} to {_um(rows.y1)} um, but {len(cells)} rows are "
            "placed, so the rows kept clear can't be found"
        ]
    problems: list[str] = []
    for statement in statements:
        held = cleared_rows(statement, cells)
        if isinstance(held, str):
            problems.append(held)
            continue
        first, last = held
        nets = own_nets(cells[first : last + 1], devices)
        problems += _crossed(
            shapes,
            rows,
            found,
            first,
            last,
            nets,
            layers,
            str(statement),
            "metal",
            shapes if metal is None else metal,
        )
    return problems


def _crossed(
    shapes: Collection[Shape],
    rows: Rect,
    found: Sequence[tuple[int, int]],
    first: int,
    last: int,
    nets: Collection[str],
    layers: Sequence[str],
    statement: str,
    what: str,
    metal: Collection[Shape],
) -> list[str]:
    """What breaks `statement`, which keeps the rows `first` to `last` of
    the bands `found` (within `rows`, with their diffusion in `shapes`)
    clear of the shapes of `metal` on `layers` of nets other than `nets`:
    the nets whose metal crosses their span, in y from the first's top to
    the last's bottom, and in x the extent of their diffusion; or that they
    have no diffusion. `what` is what the rows' own nets may have there."""
    # Its rows' bands, from the top: the first's top to the last's bottom.
    band = Rect(rows.x0, found[last][0], rows.x1, found[first][1])
    diffusion = [s.rect for s in shapes if s.layer == "diff" and _inside(s.rect, band)]
    if not diffusion:
        return [
            f"{statement}: its rows, from y = {_um(band.y0)} to "
            f"{_um(band.y1)} um, have no diffusion"
        ]
    extent = Rect.bounding(diffusion)
    span = Rect(extent.x0, band.y0, extent.x1, band.y1)
    crossing: dict[str, set[str]] = {}
    for s in metal:
        if s.layer in layers and s.net not in nets and s.rect.overlaps(span):
            crossing.setdefault(s.layer, set()).add(s.net or "no net")
    if not crossing:
        return []
    listed = " and ".join(
        f"{layer} of {' and '.join(sorted(crossing[layer]))}"
        for layer in layers
        if layer in crossing
    )
    return [
        f"{statement}: {listed} crosses its span, its rows' diffusion from "
        f"x = {_um(span.x0)} to {_um(span.x1)} um and its rows from y = "
        f"{_um(span.y0)} to {_um(span.y1)} um, where only its own nets' {what} may"
    ]


def unshielded(
    tech: Tech,
    shapes: Collection[Shape],
    rows: Rect,
    plan: Stack,
    devices: Mapping[str, circuit_pb2.Mosfet],
) -> list[str]:
    """Missing shield metal or local rail connections, read from the cell.

    Find vertical m3 strips on victim nets, independently of router positions.
    Each needs continuous full-width metal one pitch on either side and a
    via1/m2/via2 path to every matching tap rail inside its extent. The ordinary
    connectivity check additionally ties those rails to the substrate/well.
    """
    if not plan.shields:
        return []
    _, image = mirroring.mirror_map(plan.cell_rows(), devices)
    for twin in plan.twins:
        image[twin.first], image[twin.second] = twin.second, twin.first
    by = shield_map(plan.shields, {Seg(n): Seg(m) for n, m in image.items()})
    found = bands(shapes, rows)
    cells = plan.cell_rows()
    if len(found) != len(cells):
        return [
            "the rows' diffusion and taps do not match the plan's rows, so shield tap rails cannot be found"
        ]
    routing = dimensions(tech)
    metal = [s for s in shapes if s.layer == "m3"]
    strips: dict[tuple[str, int], list[Rect]] = {}
    for shape in metal:
        rect = shape.rect
        if (
            shape.net in by
            and (rect.height > rect.width or rect.width == routing.column)
            and rows.x0 <= rect.cx <= rows.x1
        ):
            key = (shape.net, rect.cx)
            strips.setdefault(key, []).append(rect)
    victims: list[tuple[str, int, Rect]] = []
    for (net, x), rectangles in sorted(strips.items()):
        merged: list[Rect] = []
        for rect in sorted(rectangles, key=lambda r: r.y0):
            if merged and rect.y0 <= merged[-1].y1:
                merged[-1] = merged[-1].union(rect)
            else:
                merged.append(rect)
        # Attribute connected columns after merging: an exported column may
        # be tiled at the frame boundary, with an outer tile wholly outside it.
        victims += [
            (net, x, rect)
            for rect in merged
            if rect.height > rect.width and rect.y0 < rows.y1 and rows.y0 < rect.y1
        ]
    problems: list[str] = []
    for net in sorted(by):
        if not any(n == net for n, _, _ in victims):
            problems.append(
                f"shield {net} by {by[net]}: no vertical m3 column was drawn"
            )
    for net, x, victim in victims:
        for side in (-1, 1):
            sx = x + side * routing.column_pitch
            target = Rect(
                sx - routing.column // 2,
                victim.y0,
                sx + routing.column // 2,
                victim.y1,
            )
            statement = f"shield {net} by {by[net]} at x = {_um(sx)} um"
            shield = [s.rect for s in metal if s.net == by[net]]
            if not _covered(target, shield):
                problems.append(
                    f"{statement}: missing continuous m3 from y = {_um(target.y0)} to {_um(target.y1)} um"
                )
                continue
            rails = [
                (k, band)
                for k, (row, band) in enumerate(zip(cells, found))
                if isinstance(row, Taps)
                and row.net == by[net]
                and target.y0 <= (band[0] + band[1]) // 2 <= target.y1
            ]
            if not rails:
                problems.append(f"{statement}: no tap rail in its extent")
            for k, (low, high) in rails:
                candidates = [
                    s.rect
                    for s in shapes
                    if s.layer == "m1"
                    and s.net == by[net]
                    and low <= s.rect.cy <= high
                    and s.rect.x0 <= sx <= s.rect.x1
                ]
                if not any(
                    _rail_joined(rail, target, by[net], shapes) for rail in candidates
                ):
                    problems.append(
                        f"{statement}: no via stack to {by[net]}'s tap rail in {plan.row_name(k)}"
                    )
    return problems


def unshielded_columns(
    tech: Tech,
    shapes: Collection[Shape],
    pins: Collection[Pin],
    statements: Sequence[Shielded],
) -> list[str]:
    """How the cell's `shapes` and `pins` break `statements`, read from the
    cell as `unshielded` reads a plan's shields, but without the rows
    engine's pitch, which authored routing doesn't keep. A column is a
    vertical strip of a net's metal (its rectangles at one x, joined where
    they overlap or touch) taller than a via's pads on its layer are alone,
    or joining two vias one above the other (`_columns`). Each column of a
    shielded net on "m3" or above has, at
    every height along it:

    * as the nearest metal of its layer on each side that isn't its own
      net's, the shield net's, too near for another wire of the layer's
      least width to fit between them at its least spacing from both;
    * no other net's column on a neighbouring metal over it, or between it
      and that shield, but the shield net's (a track that crosses it isn't
      a column);

    and that shield metal is joined, through metal and the cuts between
    metals, to the shield net's tap rail (its "m1" over its "tap") or
    carries its pin. A shielded net without a column is a problem too."""
    if not statements:
        return []
    metals = tech.metals
    upper = metals[2:]
    problems: list[str] = []
    landed: dict[str, set[int]] = {}
    columns = {layer: _columns(tech, shapes, layer) for layer in metals}
    for statement in statements:
        net, by = statement.net, statement.by
        strips = [(layer, c) for layer in upper for n, c in columns[layer] if n == net]
        if not strips:
            problems.append(
                f"{statement}: {net} has no column, a vertical strip of its "
                f"metal on {' or '.join(upper)}, to shield"
            )
            continue
        if by not in landed:
            landed[by] = _landed(tech, shapes, pins, by)
        for layer, strip in strips:
            k = metals.index(layer)
            near = [
                (metals[j], n, rect)
                for j in (k - 1, k + 1)
                if 0 <= j < len(metals)
                for n, column in columns[metals[j]]
                if n not in (net, by)
                for rect in column
            ]
            problems += _unshielded(
                tech, statement, layer, strip, near, shapes, landed[by]
            )
    return problems


def unspaced_nets(
    tech: Tech, shapes: Collection[Shape], statements: Sequence[Spaced]
) -> list[str]:
    """How the cell's `shapes` break `statements`: on each metal from "m2"
    up, every shape of a net of one set is at least `times` the layer's
    least spacing (`least_spacing`) from every shape of a net of the other,
    edge to edge, along x or along y, as the lowering's separation proof
    measures it, so that what the proof keeps apart holds here. The rows'
    own metal is "m1" and below, which the statement doesn't reach; a
    placed block's metal is the cell's, by the nets that the cell names. A
    set without metal from "m2" up is a problem too, and so are two sets
    with metal on no layer alike, as the statement would keep nothing apart.
    Each layer's nearest pair is named, with how many other pairs are too
    near there."""
    problems: list[str] = []
    upper = tech.metals[1:]
    for statement in statements:
        on = {
            layer: tuple(
                [s for s in shapes if s.layer == layer and s.net in nets]
                for nets in (statement.a, statement.b)
            )
            for layer in upper
        }
        bare = [
            nets
            for k, nets in enumerate((statement.a, statement.b))
            if not any(on[layer][k] for layer in upper)
        ]
        for nets in bare:
            problems.append(
                f"{statement}: {' and '.join(nets)} {'has' if len(nets) == 1 else 'have'} "
                f"no metal on {', '.join(upper)} to keep apart"
            )
        if bare:
            continue
        if not any(on[layer][0] and on[layer][1] for layer in upper):
            held = [", ".join(layer for layer in upper if on[layer][k]) for k in (0, 1)]
            problems.append(
                f"{statement}: {' and '.join(statement.a)} and "
                f"{' and '.join(statement.b)} have metal on no layer alike "
                f"({held[0]}, against {held[1]}), so it keeps nothing apart"
            )
            continue
        for layer in upper:
            first, second = on[layer]
            least = least_spacing(tech, layer, statement.times)
            near = [
                (_apart(f.rect, s.rect), f.rect, s.rect, f.net, s.net)
                for f in first
                for s in second
                if _apart(f.rect, s.rect) < least
            ]
            if not near:
                continue
            gap, f_rect, s_rect, f_net, s_net = min(near)
            more = len(near) - 1
            problems.append(
                f"{statement}: {f_net}'s {layer} at {_box(f_rect)} um and {s_net}'s at "
                f"{_box(s_rect)} um are {_um(gap)} um apart, less than {_um(least)} um, "
                f"{statement.times} times {layer}'s least spacing"
                + (
                    f" ({more} more {'pair' if more == 1 else 'pairs'} on {layer})"
                    if more
                    else ""
                )
            )
    return problems


def narrow_wires(
    tech: Tech, shapes: Collection[Shape], statements: Sequence[Widened]
) -> list[str]:
    """How the cell's `shapes` break `statements`: on each metal from "m2"
    up, each wire of a stated net is `nm` wide or wider. A wire is a
    rectangle of the net's metal longer than a via's pads on its layer are
    alone (`_pad_length`), unless metal of its net at least `nm` wide covers
    it, as a wide track covers the pads of its contacts' vias; a pad is
    none, a lone via's or an array's, no bigger than the cuts that it holds
    and their enclosure, nor are the rows' own metal, "m1" and below. A net
    without metal from "m2" up is a problem too, as the statement would size
    nothing. Each layer's narrowest wire is named, with how many others are
    narrow there."""
    problems: list[str] = []
    upper = tech.metals[1:]
    for statement in statements:
        for net in statement.nets:
            on = {
                layer: [s.rect for s in shapes if s.layer == layer and s.net == net]
                for layer in upper
            }
            cuts = {
                layer: [
                    s
                    for s in shapes
                    if s.net == net
                    and tech.is_cut(s.layer)
                    and layer in tech.connects(s.layer)
                ]
                for layer in upper
            }
            if not any(on.values()):
                problems.append(
                    f"{statement}: {net} has no metal on {', '.join(upper)} to size"
                )
                continue
            for layer, rects in on.items():
                wide = [r for r in rects if min(r.width, r.height) >= statement.nm]
                longest = _pad_length(tech, layer)
                narrow = sorted(
                    (
                        r
                        for r in rects
                        if min(r.width, r.height) < statement.nm
                        and max(r.width, r.height) > longest
                        and not _covered(r, wide)
                        and not _array_pad(tech, layer, r, cuts[layer])
                    ),
                    key=lambda r: (min(r.width, r.height), r.x0, r.y0),
                )
                if not narrow:
                    continue
                first, more = narrow[0], len(narrow) - 1
                problems.append(
                    f"{statement}: {net}'s {layer} at {_box(first)} um is "
                    f"{_um(min(first.width, first.height))} um wide, less than "
                    f"{_um(statement.nm)} um"
                    + (
                        f" ({more} more {'wire' if more == 1 else 'wires'} on {layer})"
                        if more
                        else ""
                    )
                )
    return problems


def _array_pad(tech: Tech, layer: str, rect: Rect, cuts: Collection[Shape]) -> bool:
    """Whether `rect`, on `layer`, is the pad of one array of cuts: no
    bigger than one group of the cuts that it holds, each at most its
    layer's spacing in an array from another of the group
    (`max(space_nm, array_space_nm)`), with their enclosure by `layer`. A
    wire with a via at each end holds two groups, which no pad spans."""
    held = [c for c in cuts if rect.contains(c.rect)]
    if not held:
        return False
    groups: list[list[Shape]] = []
    for cut in held:
        rule = tech.cut(cut.layer)
        reach = max(rule.space_nm, rule.array_space_nm)
        near = [g for g in groups if any(_apart(cut.rect, c.rect) <= reach for c in g)]
        merged = [cut, *(c for g in near for c in g)]
        groups = [g for g in groups if all(g is not n for n in near)] + [merged]
    ends = max(tech.enclosure(layer, c.layer).ends for c in held)
    return any(
        Rect.bounding(c.rect for c in group).grown(ends).contains(rect)
        for group in groups
    )


def _pad_length(tech: Tech, layer: str) -> int:
    """The longest that a via's pads on `layer` are alone, either way,
    sized to the layer's minimum area: metal no longer than that is a pad,
    not a wire."""
    longest = tech.width(layer)
    k = tech.metals.index(layer)
    for low, high in ((k - 1, k), (k, k + 1), (k - 1, k + 1)):
        if 0 <= low and high < len(tech.metals):
            pads = primitives.via(tech, tech.metals[low], tech.metals[high], 0, 0, "")
            longest = max(
                [
                    longest,
                    *(
                        max(p.rect.width, p.rect.height)
                        for p in pads
                        if p.layer == layer
                    ),
                ]
            )
    return longest


def _apart(r: Rect, s: Rect) -> int:
    """How far apart two rectangles are, along x or along y, whichever is
    more: negative if they overlap."""
    return max(s.x0 - r.x1, r.x0 - s.x1, s.y0 - r.y1, r.y0 - s.y1)


def _box(r: Rect) -> str:
    return f"({_um(r.x0)}, {_um(r.y0)})-({_um(r.x1)}, {_um(r.y1)})"


def _unshielded(
    tech: Tech,
    statement: Shielded,
    layer: str,
    strip: Sequence[Rect],
    near: Sequence[tuple[str, str, Rect]],
    shapes: Collection[Shape],
    landed: Collection[int],
) -> list[str]:
    """How `strip`, a column of `statement`'s net on `layer`, breaks it:
    `near` are the rectangles of other nets' columns on the neighbouring
    metals, each with its layer and net, and `landed` the ids of the shield
    net's shapes that join its tap rail or pin."""
    net, by = statement.net, statement.by
    x = _um((strip[0].x0 + strip[0].x1) // 2)
    column = f"{statement}: {net}'s {layer} column at x = {x} um"
    box = Rect.bounding(strip)
    problems: list[str] = []
    over: dict[tuple[str, str], tuple[int, int]] = {}
    for other, n, rect in near:
        if rect.overlaps(box):
            low, high = max(rect.y0, box.y0), min(rect.y1, box.y1)
            was = over.get((other, n), (low, high))
            over[(other, n)] = (min(low, was[0]), max(high, was[1]))
    for (other, n), (low, high) in sorted(over.items()):
        where = (
            "over" if tech.metals.index(other) > tech.metals.index(layer) else "under"
        )
        problems.append(
            f"{column} has {n or 'no net'}'s {other} column {where} it from y = "
            f"{_um(low)} to {_um(high)} um"
        )
    room = tech.width(layer) + 2 * tech.space(layer)
    for side in ("left", "right"):
        # Each stretch of heights where what is beside the column is wrong
        # alike, with the first shape of its layer there and the gap to it.
        wrong: list[tuple[int, int, str, Shape | None, int]] = []
        for y0, y1, x0, x1, nearest in _nearest(shapes, layer, net, strip, side):
            gap, kind = 0, ""
            if nearest is None:
                kind = "none"
            elif nearest.net != by:
                kind = f"net {nearest.net}"
            elif id(nearest) not in landed:
                kind = "unlanded"
            else:
                inner, outer = (
                    (nearest.rect.x1, x0) if side == "left" else (x1, nearest.rect.x0)
                )
                gap = outer - inner
                # Reaching into the gap, but not over the column, which is
                # reported as over it.
                between = sorted(
                    (n, other, max(y0, r.y0), min(y1, r.y1))
                    for other, n, r in near
                    if r.y0 < y1
                    and y0 < r.y1
                    and (
                        inner < r.x1 <= outer
                        if side == "left"
                        else inner <= r.x0 < outer
                    )
                )
                if between:
                    n, other, y0, y1 = between[0]
                    kind = f"between {n} {other}"
                elif gap >= room:
                    kind = "far"
            if not kind:
                continue
            if wrong and wrong[-1][2] == kind and wrong[-1][1] >= y0:
                wrong[-1] = (wrong[-1][0], y1, kind, wrong[-1][3], wrong[-1][4])
            else:
                wrong.append((y0, y1, kind, nearest, gap))
        for low, high, kind, nearest, gap in wrong:
            span = f"from y = {_um(low)} to {_um(high)} um"
            if nearest is None:
                problems.append(
                    f"{column} has no {layer} on its {side} {span}, where {by}'s "
                    "should be"
                )
                continue
            at = f"at x = {_um(nearest.rect.cx)} um"
            if kind.startswith("net "):
                problems.append(
                    f"{column} has {nearest.net or 'no net'}'s {layer} nearest on "
                    f"its {side}, {at}, {span}, not {by}'s"
                )
            elif kind == "unlanded":
                problems.append(
                    f"{column} has {by}'s {layer} on its {side}, {at}, {span}, "
                    f"which joins neither {by}'s tap rail nor its pin through metal"
                )
            elif kind == "far":
                problems.append(
                    f"{column} has {by}'s {layer} on its {side}, {at}, {span}, "
                    f"{_um(gap)} um from it, where another {layer} wire fits "
                    f"between (from {_um(room)} um)"
                )
            else:
                _, n, other = kind.split(" ")
                problems.append(
                    f"{column} has {n or 'no net'}'s {other} column between it and "
                    f"{by}'s {layer} on its {side}, {span}"
                )
    return problems


def _columns(
    tech: Tech, shapes: Collection[Shape], layer: str
) -> list[tuple[str, list[Rect]]]:
    """The columns on `layer`, each with its net: a net's rectangles of one
    centre in x, joined where they overlap or touch in y, taller than they
    are wide, and either than a via's pads on `layer` that are long in y are
    alone (`_pad_height`) or holding the cuts of two vias one above the
    other, each as its rectangles from the bottom up. A wire between two
    vias is a column however short: as short as its layer's minimum area
    lets it be with the vias' pads, it can be shorter than one pad sized to
    that area alone."""
    tallest = _pad_height(tech, layer)
    by_x: dict[tuple[str, int], list[Rect]] = {}
    cuts: dict[str, list[Rect]] = {}
    for s in shapes:
        if s.layer == layer:
            by_x.setdefault((s.net, s.rect.x0 + s.rect.x1), []).append(s.rect)
        elif tech.is_cut(s.layer) and layer in tech.connects(s.layer):
            cuts.setdefault(s.net, []).append(s.rect)
    found: list[tuple[str, list[Rect]]] = []
    for (net, _), rects in sorted(by_x.items()):
        joined: list[list[Rect]] = []
        for rect in sorted(rects, key=lambda r: (r.y0, r.y1)):
            if joined and rect.y0 <= max(r.y1 for r in joined[-1]):
                joined[-1].append(rect)
            else:
                joined.append([rect])
        for strip in joined:
            box = Rect.bounding(strip)
            if box.height <= box.width:
                continue
            held = sorted(
                (c.y0, c.y1)
                for c in cuts.get(net, ())
                if any(r.contains(c) for r in strip)
            )
            # Two cuts one above the other: the lowest's top below the
            # highest's bottom.
            two = bool(held) and held[0][1] <= max(y0 for y0, _ in held)
            if box.height > tallest or two:
                found.append((net, strip))
    return found


def _pad_height(tech: Tech, layer: str) -> int:
    """The tallest that a via's pads on `layer` that are long in y (as on
    "m3") are alone, sized to the layer's minimum area: a strip of a net's
    metal no taller than that is pads, not a column. A pad that isn't
    taller than it is wide, such as SKY130's square "m4" pad under a via to
    "m5", isn't a column whatever its size."""
    tallest = tech.width(layer)
    k = tech.metals.index(layer)
    for low, high in ((k - 1, k), (k, k + 1), (k - 1, k + 1)):
        if 0 <= low and high < len(tech.metals):
            pads = primitives.via(tech, tech.metals[low], tech.metals[high], 0, 0, "")
            tallest = max(
                [
                    tallest,
                    *(
                        p.rect.height
                        for p in pads
                        if p.layer == layer and p.rect.height > p.rect.width
                    ),
                ]
            )
    return tallest


def _nearest(
    shapes: Collection[Shape],
    layer: str,
    net: str,
    strip: Sequence[Rect],
    side: str,
) -> list[tuple[int, int, int, int, Shape | None]]:
    """Along `strip`, `net`'s column on `layer`, from the bottom up: each
    stretch of heights where the column's own extent in x and the nearest
    shape of `layer` on `side` of it, "left" or "right", that isn't `net`'s
    (or None) stay the same, with that extent and that shape. Ties go to
    the shape listed first."""
    low, high = min(r.y0 for r in strip), max(r.y1 for r in strip)
    others = [
        s
        for s in shapes
        if s.layer == layer and s.net != net and s.rect.y0 < high and low < s.rect.y1
    ]
    heights = sorted(
        {low, high}
        | {y for r in strip for y in (r.y0, r.y1) if low < y < high}
        | {y for s in others for y in (s.rect.y0, s.rect.y1) if low < y < high}
    )
    found: list[tuple[int, int, int, int, Shape | None]] = []
    for y0, y1 in zip(heights, heights[1:]):
        own = [r for r in strip if r.y0 <= y0 and y1 <= r.y1]
        if not own:
            continue
        x0, x1 = min(r.x0 for r in own), max(r.x1 for r in own)
        facing = [
            s
            for s in others
            if s.rect.y0 <= y0
            and y1 <= s.rect.y1
            and (s.rect.x1 <= x0 if side == "left" else x1 <= s.rect.x0)
        ]
        nearest = (
            (
                max(facing, key=lambda s: s.rect.x1)
                if side == "left"
                else min(facing, key=lambda s: s.rect.x0)
            )
            if facing
            else None
        )
        last = found[-1] if found else None
        if last is not None and last[4] is nearest and last[1:4] == (y0, x0, x1):
            found[-1] = (last[0], y1, x0, x1, nearest)
        else:
            found.append((y0, y1, x0, x1, nearest))
    return found


def _landed(
    tech: Tech, shapes: Collection[Shape], pins: Collection[Pin], net: str
) -> set[int]:
    """The ids of `net`'s shapes of metal and of the cuts between metals
    that join, through them, its tap rail, its "m1" over its "tap", or its
    pin."""
    layers = {s.layer for s in shapes if s.net == net}
    joining = set(tech.metals) | {
        layer
        for layer in layers
        if tech.is_cut(layer) and all(m in tech.metals for m in tech.connects(layer))
    }
    wiring = [s for s in shapes if s.net == net and s.layer in joining]
    taps = [s.rect for s in shapes if s.layer == "tap" and s.net == net]
    parent = list(range(len(wiring)))

    def find(k: int) -> int:
        while parent[k] != k:
            parent[k] = parent[parent[k]]
            k = parent[k]
        return k

    for i, first in enumerate(wiring):
        for j in range(i + 1, len(wiring)):
            if _conducts(tech, first, wiring[j]):
                parent[find(i)] = find(j)
    held = {
        find(k)
        for k, s in enumerate(wiring)
        if (s.layer == "m1" and any(s.rect.overlaps(t) for t in taps))
        or any(
            p.net == net and p.layer == s.layer and p.rect.overlaps(s.rect)
            for p in pins
        )
    }
    return {id(s) for k, s in enumerate(wiring) if find(k) in held}


def unspaced(
    tech: Tech,
    shapes: Collection[Shape],
    rows: Rect,
    plan: Stack,
    devices: Mapping[str, circuit_pb2.Mosfet],
) -> list[str]:
    """Column spacing read from actual m3, without router positions or pins.

    For the normal column width, k pitches between centres is a metal gap
    of k*pitch-width. Checking that gap also catches a widened column. Follow
    conductor/via connections to attribute export metal to a local frame;
    compare individual m3 rectangles so different heights stay independent.
    """
    if not plan.spacings:
        return []
    _, image = mirroring.mirror_map(plan.cell_rows(), devices)
    for twin in plan.twins:
        image[twin.first], image[twin.second] = twin.second, twin.first
    pairs = spacing_pairs(plan.spacings, {Seg(n): Seg(m) for n, m in image.items()})
    routing = dimensions(tech)
    nets = {net for pair in pairs for net in pair}
    wiring: dict[str, set[Shape]] = {}
    for shape in shapes:
        if shape.net in nets and (
            tech.is_conductor(shape.layer) or tech.is_cut(shape.layer)
        ):
            wiring.setdefault(shape.net, set()).add(shape)
    columns: dict[str, list[Rect]] = {net: [] for net in nets}
    for net, shapes_of_net in wiring.items():
        # A connection path can leave the frame's x projection and return to
        # a landing inside it. Keep that path intact; apply scope only to the
        # seeds and the m3 rectangles measured below.
        connected = {
            s for s in shapes_of_net if s.layer == "m3" and s.rect.overlaps(rows)
        }
        remaining = shapes_of_net - connected
        frontier = connected
        while frontier:
            frontier = {
                shape
                for shape in remaining
                if any(_conducts(tech, shape, other) for other in frontier)
            }
            connected.update(frontier)
            remaining.difference_update(frontier)
        columns[net] = sorted(
            s.rect
            for s in connected
            if s.layer == "m3" and s.rect.x0 < rows.x1 and rows.x0 < s.rect.x1
        )
    problems = [
        f"spacing {net}: no vertical m3 column was drawn"
        for net in sorted(nets)
        if not columns[net]
    ]
    for (a, b), pitches in sorted(pairs.items()):
        required = pitches * routing.column_pitch - routing.column
        violations = [
            (max(first.x0 - second.x1, second.x0 - first.x1), first, second)
            for first in columns[a]
            for second in columns[b]
            if first.y0 < second.y1
            and second.y0 < first.y1
            and max(first.x0 - second.x1, second.x0 - first.x1) < required
        ]
        if violations:
            gap, first, second = min(
                violations, key=lambda v: (v[0], v[1].x0, v[2].x0, v[1].y0, v[2].y0)
            )
            problems.append(
                f"spacing {a}/{b} needs {pitches} column pitches: m3 at x = "
                f"{_um(first.cx)} and {_um(second.cx)} um has a gap of {_um(gap)} um, "
                f"less than {_um(required)} um where y overlaps"
            )
    return problems


def _conducts(tech: Tech, first: Shape, second: Shape) -> bool:
    """Actual conductor contact; cross-layer overlap needs a connecting cut."""
    if tech.is_cut(first.layer):
        return second.layer in tech.connects(first.layer) and first.rect.overlaps(
            second.rect
        )
    if tech.is_cut(second.layer):
        return first.layer in tech.connects(second.layer) and first.rect.overlaps(
            second.rect
        )
    return first.layer == second.layer and first.rect.touches(second.rect)


def _rail_joined(rail: Rect, column: Rect, net: str, shapes: Collection[Shape]) -> bool:
    first = [
        s.rect
        for s in shapes
        if s.layer == "via1" and s.net == net and rail.contains(s.rect)
    ]
    second = [
        s.rect
        for s in shapes
        if s.layer == "via2" and s.net == net and column.contains(s.rect)
    ]
    middle = [s.rect for s in shapes if s.layer == "m2" and s.net == net]
    return any(
        pad.contains(a) and pad.contains(b)
        for a in first
        for b in second
        for pad in middle
    )


def _covered(target: Rect, rectangles: Collection[Rect]) -> bool:
    """Whether a union covers `target`, including tiled or split rectangles."""
    held = [r for r in rectangles if r.overlaps(target)]
    edges = sorted(
        {target.x0, target.x1}
        | {max(target.x0, min(target.x1, x)) for r in held for x in (r.x0, r.x1)}
    )
    for x0, x1 in zip(edges, edges[1:]):
        cursor = target.y0
        for low, high in sorted(
            (r.y0, r.y1) for r in held if r.x0 <= x0 and x1 <= r.x1
        ):
            if low > cursor:
                break
            cursor = max(cursor, high)
        if cursor < target.y1:
            return False
    return True


def _gates(channel: Rect, polys: Collection[Shape]) -> list[str]:
    """The nets of the poly over `channel`."""
    return sorted({p.net for p in polys if p.rect.overlaps(channel)})


def _beside(channel: Rect, regions: Collection[Shape]) -> list[str]:
    """The nets of the diffusion beside `channel`."""
    return sorted({r.net for r in regions if r.rect.touches(channel)})


def _end(
    order: list[Rect],
    count: int,
    bulk: str,
    regions: Collection[Shape],
    polys: Collection[Shape],
) -> str:
    """What is wrong with the `count` dummies at one end of a row whose
    channels are `order`, from that end inwards; "" if nothing is."""
    if len(order) <= count:
        return (
            f"it has {len(order)} {'finger' if len(order) == 1 else 'fingers'}, "
            f"too few for {count} {'dummy' if count == 1 else 'dummies'} and an end "
            "finger"
        )
    for j in range(count):
        channel = order[j]
        gates = _gates(channel, polys)
        beside = _beside(channel, regions)
        where = f"the finger at x = {_um(channel.x0)} um"
        if gates != [bulk]:
            on = " and ".join(gates) or "nothing"
            return f"{where} has its gate on {on}, not the bulk, {bulk}"
        if len(beside) != 1:
            nets = " and ".join(beside) or "none"
            return f"{where} has diffusion of {nets} beside it, not of one net"
    if not count:
        return ""
    inner, end = order[count - 1], order[count]
    if not any(r.rect.touches(inner) and r.rect.touches(end) for r in regions):
        return (
            f"the dummy at x = {_um(inner.x0)} um shares no diffusion with the end "
            f"finger at x = {_um(end.x0)} um"
        )
    return ""


def _end_finger(
    channel: Rect,
    count: int,
    name: str,
    device: circuit_pb2.Mosfet,
    regions: Collection[Shape],
    polys: Collection[Shape],
) -> str:
    """What is wrong with `channel`, the finger next in from a row's
    `count` dummies at one end, which is the row's end finger, of `device`,
    named `name`; "" if nothing is."""
    gates = _gates(channel, polys)
    beside = _beside(channel, regions)
    terminals = sorted({device.d, device.s})
    if gates == [device.g] and beside == terminals:
        return ""
    dummies = f"{count} {'dummy' if count == 1 else 'dummies'}"
    where = f"the finger next in from its {dummies}" if count else "its outer finger"
    on = " and ".join(gates) or "nothing"
    nets = " and ".join(beside) or "none"
    return (
        f"{where}, at x = {_um(channel.x0)} um, has its gate on {on} and diffusion "
        f"of {nets} beside it, so it isn't the end finger, {name}'s, with its gate "
        f"on {device.g} and diffusion of {' and '.join(terminals)} beside it: the "
        f"row has other than {dummies} at that end"
    )


def _inside(rect: Rect, extent: Rect) -> bool:
    return (
        extent.x0 <= rect.x0
        and rect.x1 <= extent.x1
        and extent.y0 <= rect.y0
        and rect.y1 <= extent.y1
    )


def _um(nm: int) -> str:
    return f"{nm / 1000:g}"
