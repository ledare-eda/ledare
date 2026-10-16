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
whose columns span every row, as their pins; and so does the twin of a
lost net that gets one (see `mirroring`). Of a port that crosses its
image, only one side's column is its pin and spans every row
(`mirroring.pin_side`, so that the pins are mirror images): the other
side is joined to it across the axis, and spans only its places.

Columns keep `Dimensions.column_pitch` apart where their extents overlap.
Mirror images' columns are at x and -x, on the side of their terminals
off the axis (the segment's own and its image's mirrored, as those in rows
that aren't mirrored have no image), and so are twins', which both span
what either joins (every row, if either is a port). In a symmetric layout,
a segment that is its own image has a column on the axis or a pair either
side of it. Others, lost nets without a twin and segments whose image has
no column, and all in a layout without an axis, are as near the middle of
their terminals as they can be; but each side of a split net has its
column on its side, whether or not its image has one, and a segment whose
image has no column keeps to the side of its and its image's terminals
off the axis if those are all on one side, and at least `routing.axis`
from it, as mirror images' columns are.

A segment's track in a channel spans its straps and columns there, and
mirror images' tracks share an index. So do twins', which are made mirror
images of each other: each reaches as far as the other's image, short of
the other by the space of "m2" where both reach the axis, and a twin
without a track in a channel where the other has one gets one there,
from its column. So the twins' columns and tracks, taken together, are
their own mirror image, but for that space at the axis, and what they put
beside a net with an image they put beside its image too. Twins whose
tracks overlap, as when each has a terminal on the other's side, can't
share an index: each then reaches across both's reach and its mirror
image, and so does the track of a lost net without a twin, so that each
is its own mirror image. Their straps, though, may end at different
heights where their mirror images' don't, so where their straps in a
channel (both twins' together) all come from one row, such tracks get a
tier (see `channels`) that keeps them to one side of those of nets with
images: twins' next to that row, so that the step between their straps'
ends is clear of the others; and a lost net's without a twin beyond them,
away from that row, so that its straps pass the others' tracks, and run
beside the others' straps from that row, alike on both sides of the axis.
The straps still come first: a track is below one of a lower tier only
where they put it below a track of that tier or lower, so a strap from the
other row can hold such a track among the others.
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
    pin_side,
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
    # The segments whose columns span the whole cell, as pins: ports', but
    # of a net that crosses its image only its pin's side.
    full: set[Seg]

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
    twins: Mapping[str, str],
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
    # Lost nets that are twins are placed as mirror images are: their
    # columns at x and -x, and their tracks, made mirror images of each
    # other, on one index (see `planning.twin_nets`).
    mate = mates({**image, **twins})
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
        return symmetric and s[0] not in lost and mate(s) == s

    # Ports' columns span the cell, as their pins, but of a net that
    # crosses its image only one side's: the other is joined to it across
    # the axis, so a pin there would only add capacitance.
    full = _full(places, ports, twisted, image)
    columns = _columns(
        tech, places, terminal_x, ports, full, mate, twins, centred, routing, len(rows)
    )
    # Tracks: each segment's span in each channel, including its column,
    # twins' made mirror images of each other, and those of lost nets that
    # can't be, their own; and the crossings of nets that have nothing to
    # cross.
    channels: dict[int, Channel] = {}
    for c in range(len(rows) + 1):
        spans: dict[Seg, list[int]] = defaultdict(list)
        for s, xs in list(lower[c].items()) + list(upper[c].items()):
            spans[s] += xs + columns.get(s, [])
        if c == crossing:
            for net in split - twisted:
                spans[(net, "X")] = columns[(net, "L")] + columns[(net, "R")]
        intervals = _intervals(tech, spans, mate, routing)
        tiers = _tiers(intervals, lower[c], upper[c], lost, twins, routing)
        intervals = _twin_tracks(tech, intervals, twins, columns, routing)
        intervals = _lost_tracks(intervals, lost, twins)
        channels[c] = assign_tracks(
            c, intervals, lower[c], upper[c], mate, routing, tiers
        )
    # The crossings of mirror images, above the channel's other tracks, so
    # that no strap rises past them.
    above = channels[crossing]
    crossings = twists(above.count, twisted, image)
    above.twists.extend(crossings)
    above.count += 4 * len(crossings)
    return Routes(built, ends, split, columns, channels, full)


def _full(
    segments: Collection[Seg],
    ports: Collection[str],
    twisted: Collection[str],
    image: Mapping[str, str],
) -> set[Seg]:
    """The `segments` whose columns span the whole cell, as pins: those of
    ports, but of a net in `twisted`, which crosses its image, only the
    side of its pin (`mirroring.pin_side`)."""
    return {
        s
        for s in segments
        if s[0] in ports and (s[0] not in twisted or s == pin_side(s[0], image))
    }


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


def _twin_tracks(
    tech: Tech,
    intervals: Mapping[Seg, tuple[int, int]],
    twins: Mapping[str, str],
    columns: Mapping[Seg, list[int]],
    routing: Dimensions,
) -> dict[Seg, tuple[int, int]]:
    """A channel's track `intervals`, with twins' tracks made mirror images
    of each other: each reaches as far as the other's image, short of the
    other by the space of "m2" where both reach the axis. A twin without a
    track in the channel gets one from its column, the image of its twin's,
    if that doesn't cover it already. Twins whose tracks overlap, and so
    can't share an index, each reach across both's reach and its mirror
    image."""
    result = dict(intervals)
    space = routing.track_space
    half = max(routing.via1_m2.width, routing.via2_m2.width) // 2
    for net, other in sorted(twins.items()):
        a, b = (net, ""), (other, "")
        if net > other or (a not in intervals and b not in intervals):
            continue
        if a in intervals and b in intervals:
            # Each as far as the other's image, clear of the other.
            if _overlapping(intervals, net, other, space):
                reach = max(abs(x) for s in (a, b) for x in intervals[s])
                result[a] = result[b] = (-reach, reach)
                continue
            left, right = sorted((a, b), key=lambda s: intervals[s])
            (l0, l1), (r0, r1) = intervals[left], intervals[right]
            result[left] = (min(l0, -r1), max(l1, min(-r0, r0 - space)))
            result[right] = (min(r0, max(-l1, l1 + space)), max(r1, -l0))
            continue
        have, lack = (a, b) if a in intervals else (b, a)
        x0, x1 = intervals[have]
        for x in columns.get(lack, []):
            # The image of the twin's track, clear of it, if it reaches the
            # column; at least a track's least length, away from the axis.
            if x > 0:
                low = max(-x1, x1 + space)
                stub = (low, max(-x0, low + routing.min_track))
            else:
                high = min(-x0, x0 - space)
                stub = (min(-x1, high - routing.min_track), high)
            if stub[0] <= x - half and x + half <= stub[1]:
                result[lack] = (tech.snap_down(stub[0]), tech.snap_up(stub[1]))
    return result


def _overlapping(
    intervals: Mapping[Seg, tuple[int, int]], net: str, other: str, space: int
) -> bool:
    """Whether twins `net` and `other` both have tracks in a channel's
    `intervals` that would be nearer each other than `space` on one
    index."""
    a, b = (net, ""), (other, "")
    if a not in intervals or b not in intervals:
        return False
    (a0, a1), (b0, b1) = intervals[a], intervals[b]
    return a0 < b1 + space and b0 < a1 + space


def _lost_tracks(
    intervals: Mapping[Seg, tuple[int, int]],
    lost: Collection[str],
    twins: Mapping[str, str],
) -> dict[Seg, tuple[int, int]]:
    """A channel's track `intervals`, with each of those of lost nets
    without a twin across its reach and its mirror image."""
    result = dict(intervals)
    for s, (x0, x1) in intervals.items():
        if s[0] in lost and s[0] not in twins:
            reach = max(-x0, x1)
            result[s] = (-reach, reach)
    return result


def _tiers(
    intervals: Mapping[Seg, tuple[int, int]],
    lower: Collection[Seg],
    upper: Collection[Seg],
    lost: Collection[str],
    twins: Mapping[str, str],
    routing: Dimensions,
) -> dict[Seg, int]:
    """The tiers (see `channels`) of a channel's tracks that aren't mirror
    images of others', from where their straps come from: the row below
    (`lower`) or the row above (`upper`). A lost net's without a twin is of
    tier 2, above the others, if its straps all come from below, so that
    they pass the others' tracks, and of tier 0, below them, if they all
    come from above; twins' whose tracks overlap (in `intervals`, before
    they are made alike) are of tier 0 if both's straps all come from
    below, and of tier 2 if they all come from above, so that their straps
    end short of the others' tracks."""
    tiers: dict[Seg, int] = {}
    for s in intervals:
        net = s[0]
        if net not in lost:
            continue
        if net not in twins:
            group, far = [s], True
        elif _overlapping(intervals, net, twins[net], routing.track_space):
            group, far = [s, (twins[net], "")], False
        else:
            continue
        below = any(t in lower for t in group)
        above = any(t in upper for t in group)
        if below != above:
            tiers[s] = 2 if below == far else 0
    return tiers


def _columns(
    tech: Tech,
    places: Mapping[Seg, set[tuple[str, int]]],
    terminal_x: Mapping[Seg, list[int]],
    ports: Sequence[str],
    full: Collection[Seg],
    mate: Callable[[Seg], Seg],
    twins: Mapping[str, str],
    centred: Callable[[Seg], bool],
    routing: Dimensions,
    count: int,
) -> dict[Seg, list[int]]:
    """The x of each segment's columns: segments in more than one place,
    each side of a net routed on both, which its column joins to the
    crossing (even if that is its only place), ports, and the twins of
    lost nets that have columns. The columns of segments in `full` span
    every row; other columns the places they join (in row units: channel
    i is at 2i, row i at 2i + 1), and twins' the places that either joins,
    or every row if either is in `full`."""
    wanted = {
        s
        for s, p in places.items()
        if len(p) > 1 or s[1] in ("L", "R") or s[0] in ports
    }
    wanted |= {mate(s) for s in wanted if s[0] in twins}

    def extent(s: Seg) -> tuple[int, int]:
        both = [s, mate(s)] if s[0] in twins else [s]
        if any(t in full for t in both):
            return 0, 2 * count
        spots = [
            2 * i if kind == "channel" else 2 * i + 1
            for t in both
            for kind, i in places.get(t, ())
        ]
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

    def reach(s: Seg) -> int:
        """How far a column spans, for the order in which they are placed:
        a port's every row, so that a side of a net that crosses its image
        is placed among the ports' columns, near its terminals, whether
        its column is its pin or not."""
        low, high = (0, 2 * count) if s[0] in ports else extent(s)
        return high - low

    result: dict[Seg, list[int]] = {}

    # Segments with mirror images or twins first, then by how far they span.
    order = sorted(wanted, key=lambda s: (mate(s) == s, -reach(s), s))
    for s in order:
        if s in result:
            continue
        low, high = extent(s)
        other = mate(s)
        xs = terminal_x.get(s, [])
        # Its terminals and its image's (or twin's), mirrored.
        both = xs + [-x for x in terminal_x.get(other, [])]
        if s[0] in twins:
            # Twins' terminals aren't mirror images: the middle of both's.
            xs = both
        preferred = tech.snap_down(median(xs))
        if other != s and other in wanted:
            # Mirror images, and twins: x and -x, on the side of both's
            # terminals off the axis. Terminals in rows that aren't mirrored
            # have no image, and a centred row's gates on the axis are on
            # neither side (as in `split_nets`), so one's own terminals
            # could put it on the side away from those its image mirrors. A
            # side of a net that crosses the axis is on its side, clear of
            # where the crossing's tracks change places.
            off = median([x for x in both if x != 0])
            side = -1 if (s[1] == "L" or (s[1] != "R" and off <= 0)) else 1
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
            # A side of a net routed on each side apart stays on its side,
            # even where its image, on one side only, has no column. So
            # does a segment whose image has no column, if both's terminals
            # off the axis are on one side, and at least `routing.axis` from
            # it, as mirror images' columns are, so that its track there can
            # still share an index with its image's.
            side = {"L": -1, "R": 1}.get(s[1], 0)
            least = 1
            sides = {x > 0 for x in both if x != 0}
            if not side and other != s and len(sides) == 1:
                side, least = (1 if sides.pop() else -1), routing.axis
            x = _search(
                lambda x: (not side or side * x >= least) and free(x, low, high),
                preferred,
                pitch,
            )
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
