"""The routing of the rows turned one way (`routed`): where each
terminal's strap goes (`End`), the segments each net is routed as (see
`mirroring`), the x of each segment's "m3" columns, and each channel's
tracks (`channels`), with the crossings above the rows (`crossing`). If a
channel's tracks can't be ordered, it raises a RowsError, and `drawing`
tries the next way of turning the rows. It sets each transistor row's `up`
to the way it tries, and turns over the shapes of the rows whose sources
and drains face down.

Nothing here has a y yet: tracks are indices in their channels, which
`drawing` places between the rows once `stacking` has placed those. A
terminal's strap goes to the channel its side of the row faces (channel i
is below row i), or straight to the rail of the tap row across that
channel if the tap is on its net. A segment's places are the channels it
has tracks in and the rails it reaches, and a whole net's include the
rails of its own tap rows; a column joins them, and spans them in row
units: channel i at 2i, row i at 2i + 1. Segments in more than one place
get columns, as do each side of a split net, which its column joins to
the channel above the rows (even if that is its only place), and ports,
whose columns span every row.

Columns keep `Dimensions.column_pitch` apart where their extents overlap.
Mirror images' columns are at x and -x, on the side of their terminals; in
a symmetric layout, a segment that is its own image has one on the axis
or a pair either side of it; others are as near the middle of their
terminals as they can be.
"""

from __future__ import annotations

from collections import defaultdict
from collections.abc import Callable, Collection, Mapping, Sequence
from dataclasses import dataclass

from ic.ledare.layout import mos
from ic.ledare.layout.rows.building import turned
from ic.ledare.layout.rows.channels import Channel, assign_tracks
from ic.ledare.layout.rows.crossing import twists
from ic.ledare.layout.rows.dimensions import Dimensions
from ic.ledare.layout.rows.mirroring import (
    Seg,
    crossing_nets,
    mates,
    seg,
    split_nets,
)
from ic.ledare.layout.rows.picture import RowsError
from ic.ledare.layout.rows.planning import MosRow, Row, TapRow
from ic.ledare.layout.tech import Tech


@dataclass(frozen=True)
class End:
    """Terminal `index` of row `row`, and where its strap goes: to a track
    in `channel`, or straight to the rail of tap row `rail` (-1 if
    none)."""

    row: int
    index: int
    terminal: mos.Terminal
    channel: int
    facing_up: bool
    rail: int


@dataclass
class Routes:
    """The rows turned one way, and their routing: where each terminal's
    strap goes, the nets routed on each side of the axis apart, the
    columns, and the channels' tracks."""

    built: list[mos.Row]
    ends: list[End]
    split: set[str]
    columns: dict[Seg, list[int]]
    channels: dict[int, Channel]

    def seg(self, net: str, x: int) -> Seg:
        return seg(self.split, net, x)


def routed(
    tech: Tech,
    rows: Sequence[Row],
    upright: Sequence[mos.Row],
    ups: Sequence[bool],
    image: Mapping[str, str],
    ports: Sequence[str],
    lost: Collection[str],
    routing: Dimensions,
) -> Routes:
    """The rows, drawn `upright`, turned as `ups` says and routed. Raises a
    RowsError if a channel's tracks can't be ordered."""
    for row, up in zip([r for r in rows if isinstance(r, MosRow)], ups):
        row.up = up
    built = [
        turned(r) if isinstance(row, MosRow) and not row.up else r
        for row, r in zip(rows, upright)
    ]
    rails = {i: row.net for i, row in enumerate(rows) if isinstance(row, TapRow)}
    ends = _ends(rows, built, rails)
    # In a symmetric layout, a net with terminals on both sides of the axis
    # whose mirror image is another net (the outputs of a cross-coupled
    # latch) is routed on each side separately, to a column on that side,
    # and the two columns are joined in the channel above the rows, where
    # it crosses its image on four tracks (see `crossing`). Its shapes are
    # then mirror images of its image's, except where the two cross the
    # axis. One whose image is on one side only (the net's other terminals
    # are in a row that isn't mirrored) has nothing to cross: a track of
    # its own there joins its two columns (see `mirroring`).
    symmetric = any(isinstance(r, MosRow) and r.symmetric for r in rows)
    split = split_nets(
        ((end.terminal.net, end.terminal.strap.cx) for end in ends if end.rail < 0),
        image,
        symmetric,
    )
    twisted = crossing_nets(split, image)
    crossing = len(rows)
    mate = mates(image)
    # Terminals by channel (channel i is below row i), and where each
    # segment must be joined.
    lower: dict[int, dict[Seg, list[int]]] = defaultdict(lambda: defaultdict(list))
    upper: dict[int, dict[Seg, list[int]]] = defaultdict(lambda: defaultdict(list))
    places: dict[Seg, set[tuple[str, int]]] = defaultdict(set)
    terminal_x: dict[Seg, list[int]] = defaultdict(list)
    for end in ends:
        t = end.terminal
        s = seg(split, t.net, t.strap.cx)
        terminal_x[s].append(t.strap.cx)
        if end.rail >= 0:
            places[s].add(("rail", end.rail))
            continue
        places[s].add(("channel", end.channel))
        (lower if end.facing_up else upper)[end.channel][s].append(t.strap.cx)
    for i, net in rails.items():
        places[(net, "")].add(("rail", i))
    for net in split:
        for part in ("L", "R"):
            places[(net, part)].add(("channel", crossing))

    def centred(s: Seg) -> bool:
        return symmetric and s[0] not in lost and image.get(s[0], s[0]) == s[0]

    columns = _columns(
        tech, places, terminal_x, ports, mate, centred, routing, len(rows)
    )
    # Tracks: each segment's span in each channel, including its column;
    # and the crossings of nets that have nothing to cross.
    channels: dict[int, Channel] = {}
    for c in range(len(rows) + 1):
        spans: dict[Seg, list[int]] = defaultdict(list)
        for s, xs in list(lower[c].items()) + list(upper[c].items()):
            spans[s] += xs + columns.get(s, [])
        if c == crossing:
            for net in split - twisted:
                spans[(net, "X")] = columns[(net, "L")] + columns[(net, "R")]
        intervals = _intervals(tech, spans, mate, routing)
        channels[c] = assign_tracks(c, intervals, lower[c], upper[c], mate, routing)
    # The crossings of mirror images, above the channel's other tracks, so
    # that no strap rises past them.
    above = channels[crossing]
    crossings = twists(above.count, twisted, image)
    above.twists.extend(crossings)
    above.count += 4 * len(crossings)
    return Routes(built, ends, split, columns, channels)


def _ends(
    rows: Sequence[Row], built: Sequence[mos.Row], rails: Mapping[int, str]
) -> list[End]:
    """Where the strap of each terminal of the transistor rows, `built`
    turned, goes: to the channel its side of the row faces, or straight to
    the rail of the tap row across it if that is on its net."""
    ends: list[End] = []
    for i, row in enumerate(rows):
        if not isinstance(row, MosRow):
            continue
        for k, t in enumerate(built[i].terminals):
            facing_up = (t.side == "sd") == row.up
            channel = i + 1 if facing_up else i
            neighbour = channel if facing_up else channel - 1
            rail = neighbour if rails.get(neighbour) == t.net else -1
            ends.append(End(i, k, t, channel, facing_up, rail))
    return ends


def _intervals(
    tech: Tech,
    spans: Mapping[Seg, list[int]],
    mate: Callable[[Seg], Seg],
    routing: Dimensions,
) -> dict[Seg, tuple[int, int]]:
    """The extent of each segment's track in a channel, from the x of its
    straps and columns there: past them by half a via's pad, and longer if
    "m2" needs it for its least area."""
    half = max(routing.via1_m2.width, routing.via2_m2.width) // 2
    keep = routing.axis - half
    intervals: dict[Seg, tuple[int, int]] = {}
    for s, xs in spans.items():
        x0, x1 = min(xs) - half, max(xs) + half
        short = routing.min_track - (x1 - x0)
        if short > 0:
            low, high = x0, x1
            x0 -= tech.snap_up(short // 2)
            x1 += tech.snap_up(short - short // 2)
            # A mirror image's track on one side of the axis keeps as
            # far from it as its columns and straps do, clear of its
            # image's on the same index.
            if mate(s) != s and low > 0 and x0 < min(low, keep):
                edge = min(low, keep)
                x0, x1 = edge, x1 + edge - x0
            elif mate(s) != s and high < 0 and x1 > max(high, -keep):
                edge = max(high, -keep)
                x0, x1 = x0 - (x1 - edge), edge
        intervals[s] = (tech.snap_down(x0), tech.snap_up(x1))
    return intervals


def _columns(
    tech: Tech,
    places: Mapping[Seg, set[tuple[str, int]]],
    terminal_x: Mapping[Seg, list[int]],
    ports: Sequence[str],
    mate: Callable[[Seg], Seg],
    centred: Callable[[Seg], bool],
    routing: Dimensions,
    count: int,
) -> dict[Seg, list[int]]:
    """The x of each segment's columns: segments in more than one place,
    each side of a net routed on both, which its column joins to the
    crossing (even if that is its only place), and ports. A port's column
    spans every row; other columns the places they join (in row units:
    channel i is at 2i, row i at 2i + 1)."""
    wanted = sorted(
        s
        for s, p in places.items()
        if len(p) > 1 or s[1] in ("L", "R") or s[0] in ports
    )

    def extent(s: Seg) -> tuple[int, int]:
        if s[0] in ports:
            return 0, 2 * count
        spots = [2 * i if kind == "channel" else 2 * i + 1 for kind, i in places[s]]
        return min(spots), max(spots)

    taken: list[tuple[int, int, int]] = []  # (x, low, high)
    pitch = routing.column_pitch

    def free(x: int, low: int, high: int) -> bool:
        return all(
            abs(x - tx) >= pitch or high < tl or low > th for tx, tl, th in taken
        )

    def median(values: list[int]) -> int:
        ordered = sorted(values)
        return ordered[len(ordered) // 2] if ordered else 0

    result: dict[Seg, list[int]] = {}
    # Segments with mirror images first, then by how far they span.
    order = sorted(
        wanted,
        key=lambda s: (mate(s) == s, -(extent(s)[1] - extent(s)[0]), s),
    )
    for s in order:
        if s in result:
            continue
        low, high = extent(s)
        other = mate(s)
        preferred = tech.snap_down(median(terminal_x.get(s, [])))
        if other != s and other in wanted:
            # Mirror images: x and -x, on the side of the segment's
            # terminals; a side of a net that crosses the axis clear of
            # where the crossing's tracks change places.
            side = -1 if (s[1] == "L" or (s[1] != "R" and preferred <= 0)) else 1
            least = routing.twist if s[1] else routing.axis
            x = _search(
                lambda x: (
                    x >= least
                    and 2 * x >= pitch
                    and free(side * x, low, high)
                    and free(-side * x, *extent(other))
                ),
                max(abs(preferred), least, -(-pitch // 2)),
                pitch,
            )
            result[s] = [side * x]
            result[other] = [-side * x]
            taken.append((side * x, low, high))
            taken.append((-side * x, *extent(other)))
        elif centred(s):
            # Its own image: on the axis, or a pair of columns either side.
            if free(0, low, high):
                result[s] = [0]
                taken.append((0, low, high))
            else:
                x = _search(
                    lambda x: (
                        2 * x >= pitch and free(x, low, high) and free(-x, low, high)
                    ),
                    max(pitch, abs(preferred)),
                    pitch,
                )
                result[s] = [-x, x]
                taken.append((-x, low, high))
                taken.append((x, low, high))
        else:
            x = _search(lambda x: free(x, low, high), preferred, pitch)
            result[s] = [x]
            taken.append((x, low, high))
    return result


def _search(ok: Callable[[int], bool], start: int, step: int) -> int:
    """The nearest x to `start`, in steps of `step`, for which `ok(x)`."""
    for k in range(10000):
        for x in (start + k * step, start - k * step) if k else (start,):
            if ok(x):
                return x
    raise RowsError("no room for a column")
