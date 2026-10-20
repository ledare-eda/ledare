"""The routing of the rows turned as a plan turns them (`resolve`): where
each terminal's strap goes (`End`), the segments each net is routed as
(see `mirroring`), the x of each segment's "m3" columns, placed in the
plan's order, and each channel's tracks, packed in the plan's order
(`channels`), with the plan's crossings, each above its channel's other
tracks (`crossing`): the `Routes`. The generator runs the same steps
(`segments`, `crossed`, `place_columns`, `channel_extents`) to make its
choices from the geometry that is drawn.
`resolve` is `place`, as far as the columns and the tracks' extents
(`Placed`), then `routed`, which packs the tracks and places the
crossings. `draw` doesn't call `resolve`: validation runs `place`'s steps
itself, checking the plan between them (`validating.checked`), the last
of them `place_segments`, which `place` ends with too, and `draw`
continues with `routed`. The tests' routing (`testing.Picture`) calls
`resolve`, and plans_test checks that validation's steps give what
`place` gives.

Nothing here has a y yet: tracks are indices in their channels, which
`drawing` places between the rows once `stacking` has placed those. A
terminal's strap goes to the channel its side of the row faces (channel i
is below row i), or straight to the rail of the tap row across that
channel if the tap is on its net. A segment's places are the channels it
has tracks in and the rails it reaches, and a whole net's include the
rails of its own tap rows; a column joins them, and spans them in row
units: channel i at 2i, row i at 2i + 1. Segments in more than one place
get columns (`wanted_columns`), as do each side of a split net, which its
column joins to where the net crosses its image, in the channel that the
plan's crossing names (`crossed`), or to the track that joins its sides
in the channel above the rows (even if that is its only place), and
ports, whose columns are their pins; and so does the twin of
a lost net that gets one (see `mirroring`). A pin reaches as its port's
`Port` says (`pins`): over every row ("full"), or from its places up to
the top ("top") or down to the bottom ("bottom"). Of a port that crosses
its image, only the sides that its crossing pins are pins (under
pins="one", the rising net's left side and the falling net's right,
mirror images; under "both", both sides of each): another side is joined
to them across the axis, and spans only its places.

Columns are placed one at a time, in the plan's order (`place_columns`),
each at the nearest free x to where it should be, and keep
`Dimensions.column_pitch` apart where their extents overlap. A group
whose columns are "clear" takes its span (`KeepOut`: its rows, and in x
the extent of their diffusion) for the columns of nets that aren't its
own, wherever their extents meet its rows: such a column, a pin among
them, stands beside it, the nearest x free of it, so that its m3 is
clear of the span's diffusion. A segment
placed with a mirror image or a twin that needs a column places that one
too: mirror images' columns are at x and -x, on the side of their
terminals off the axis (the segment's own and its image's mirrored, as
those in rows that aren't mirrored have no image), and so are twins',
which both span what either joins, and as far as either's pin reaches. In a
symmetric layout, a segment that is its own image has a column on the
axis or a pair either side of it. Others, lost nets without a twin and
segments whose image has no column, and all in a layout without an axis,
are as near the middle of their terminals as they can be; but each side
of a split net has its column on its side, whether or not its image has
one, and a segment whose image has no column keeps to the side of its and
its image's terminals off the axis if those are all on one side, and at
least `routing.axis` from it, as mirror images' columns are.

A segment's track in a channel spans its straps and columns there
(`channel_extents`), and mirror images' tracks share an index. So do
twins', which are made mirror images of each other: each reaches as far
as the other's image, short of the other by the space of "m2" where both
reach the axis, and a twin without a track in a channel where the other
has one gets one there, from its column. So the twins' columns and
tracks, taken together, are their own mirror image, but for that space at
the axis, and what they put beside a net with an image they put beside
its image too. Twins whose tracks overlap, as when each has a terminal on
the other's side, can't share an index: each then reaches across both's
reach and its mirror image, and so does the track of a lost net without a
twin, so that each is its own mirror image. Where such tracks go among a
channel's others is the plan's order (see `generating` for the
generator's).

The stages take plain data: a segment's mirror image is a mapping
(`mates`, which pairs twins too), the segments that are their own images
in a symmetric layout a set (`centred`), and the nets split at the axis a
set (`Segments.split`), with which `mirroring.seg` finds a terminal's
segment.
"""

from __future__ import annotations

from collections import defaultdict
from collections.abc import Callable, Collection, Mapping, Sequence
from dataclasses import dataclass, replace

from ic.ledare.layout import mos
from ic.ledare.layout.rows import mirroring
from ic.ledare.layout.rows.channels import PackedChannel, pack_tracks
from ic.ledare.layout.rows.crossing import twists
from ic.ledare.layout.rows.dimensions import Dimensions
from ic.ledare.layout.rows.mirroring import crossing_nets, seg, split_nets
from ic.ledare.layout.rows.plan import (
    Crossing,
    Grouped,
    Port,
    Reach,
    RowsError,
    Seg,
    Shield,
    Spacing,
    Stack,
    Twins,
    grouped,
)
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


# Where a segment must be joined: ("channel", i) or ("rail", i).
Place = tuple[str, int]


@dataclass(frozen=True)
class Segments:
    """The rows turned one way, as the routing finds them before a plan's
    other choices: where each terminal's strap goes, the nets routed on
    each side of the axis apart and those of them that cross their images,
    each segment's places and terminals' x, and each channel's straps."""

    ends: list[End]
    # Whether a row is mirrored, so that the layout has an axis.
    symmetric: bool
    split: frozenset[str]
    # The split nets whose images are split too, which cross them.
    twisted: frozenset[str]
    places: dict[Seg, set[Place]]
    terminal_x: dict[Seg, list[int]]
    # By channel (channel i is below row i), the x of each segment's
    # straps there from the row below (`lower`) and from the row above.
    lower: dict[int, dict[Seg, list[int]]]
    upper: dict[int, dict[Seg, list[int]]]
    # The number of rows.
    count: int

    def every(self) -> set[Seg]:
        """Every segment: those with places, and the tracks ("X") that join
        the sides of a split net whose image isn't split."""
        across = {Seg(net, "X") for net in self.split - self.twisted}
        return set(self.places) | across


@dataclass
class Routes:
    """The rows turned as a plan turns them, and their routing: where each
    terminal's strap goes, the nets routed on each side of the axis apart,
    the columns, and the channels' tracks."""

    built: list[mos.Row]
    ends: list[End]
    split: frozenset[str]
    columns: dict[Seg, list[int]]
    channels: dict[int, PackedChannel]
    # The segments whose columns are pins, and how far each reaches (see
    # `pins`).
    pinned: dict[Seg, Reach]


@dataclass(frozen=True)
class Extents:
    """A channel's tracks' extents, by segment: each one's own, from its
    straps and columns there (`own`, which the generator's tiers need),
    and the tracks drawn, twins' made mirror images of each other and lost
    nets' without a twin their own (`tracks`)."""

    own: dict[Seg, tuple[int, int]]
    tracks: dict[Seg, tuple[int, int]]


@dataclass(frozen=True)
class KeepOut:
    """A clear group's span, which the columns of nets that aren't its own
    keep off: from x0 to x1, the extent of its rows' diffusion, and from
    row unit `low` to `high` (row i at 2i + 1, bottom up), its rows. `nets`
    are its own: its devices' terminals and bulks, and its tap rows'."""

    group: str
    x0: int
    x1: int
    low: int
    high: int
    nets: frozenset[str]


class NoRoom(RowsError):
    """No x within the search's reach for `segment`'s column, where the
    clear groups' spans `kept` (those that keep it off) take x that it
    would have; none, if no group keeps it off."""

    def __init__(
        self, segment: Seg, kept: Sequence[KeepOut], spacings: Sequence[Spacing] = ()
    ) -> None:
        self.segment = segment
        self.kept = tuple(kept)
        self.spacings = tuple(spacings)
        if not kept and spacings:
            super().__init__(
                f"no room for {segment}'s column within {reach()} column pitches; "
                f"required spacings: {', '.join(map(repr, spacings))}"
            )
            return
        if not kept:
            super().__init__("no room for a column")
            return
        spans = ", ".join(
            f"group {k.group}'s, from x = {k.x0 / 1000:g} to {k.x1 / 1000:g} um"
            for k in kept
        )
        super().__init__(
            f"no room for {segment}'s column within {reach()} column pitches of "
            f"where it should be, beside the rows that keep it off: {spans}"
        )


@dataclass(frozen=True)
class Placed:
    """The routing of rows turned as a plan turns them, as far as placing
    their columns: their segments, each twin's twin (both ways), each
    segment's mirror image or twin (`mates`), the segments whose columns
    are pins and how far each reaches (`pinned`), the columns' x, and each
    channel's tracks' extents (by channel, numbered from the bottom), which
    `routed` packs."""

    segmented: Segments
    twins: dict[str, str]
    mates: dict[Seg, Seg]
    pinned: dict[Seg, Reach]
    columns: dict[Seg, list[int]]
    extents: dict[int, Extents]


def resolve(
    tech: Tech,
    rows: Sequence[Row],
    built: Sequence[mos.Row],
    plan: Stack,
    image: Mapping[str, str],
    ports: Sequence[str],
    lost: Collection[str],
    routing: Dimensions,
) -> Routes:
    """The routing of `rows` (bottom up, turned as `plan` turns them and
    drawn so, `built`) as `plan` orders it: its twins, crossings, columns
    and channels' tracks. Raises a RowsError if there is no room for a
    column. The plan must be valid (see `validating`)."""
    found = place(tech, rows, built, plan, image, ports, lost, routing)
    return routed(plan, built, found, routing)


def place(
    tech: Tech,
    rows: Sequence[Row],
    built: Sequence[mos.Row],
    plan: Stack,
    image: Mapping[str, str],
    ports: Sequence[str],
    lost: Collection[str],
    routing: Dimensions,
) -> Placed:
    """The routing of `rows` as far as placing their columns in `plan`'s
    order and taking their channels' tracks' extents (see `Placed`): their
    segments, joined to their crossings' channels, each segment's mirror
    image or twin, then `place_segments`. The plan must be valid as far as
    its columns; validation runs these steps itself, checking the plan
    between them (`validating`)."""
    rails = {i: row.net for i, row in enumerate(rows) if isinstance(row, TapRow)}
    segmented = crossed(segments(rows, built, image, rails), plan.crossings)
    twins = twin_map(plan.twins)
    mates = mirroring.mates(segmented.every(), {**image, **twins})
    keep = keep_outs(grouped(plan.rows), rows, built)
    return place_segments(
        tech, segmented, plan, ports, lost, twins, mates, routing, keep
    )


def place_segments(
    tech: Tech,
    segmented: Segments,
    plan: Stack,
    ports: Sequence[str],
    lost: Collection[str],
    twins: dict[str, str],
    mates: dict[Seg, Seg],
    routing: Dimensions,
    keep: Sequence[KeepOut] = (),
) -> Placed:
    """The routing of the rows' segments (`segmented`), with each twin's
    twin (`twins`) and each segment's mirror image or twin (`mates`), as
    far as `Placed`: the segments whose columns are pins, the columns
    placed in `plan`'s order, off the clear groups' spans (`keep`) that
    aren't their nets', and each channel's tracks' extents. The last of
    `place`'s steps, which validation runs once it has checked the plan's
    columns, so that `draw` places them as `place` does. A NoRoom if a
    column has none."""
    pinned = pins(
        segmented.places, ports, segmented.twisted, plan.crossings, plan.ports
    )
    centred = centred_segments(segmented, mates, lost)
    columns = place_columns(
        tech,
        segmented,
        plan.columns,
        ports,
        pinned,
        mates,
        twins,
        centred,
        routing,
        keep,
        plan.crossings,
        plan.shields,
        plan.spacings,
    )
    extents = {
        c: channel_extents(tech, c, segmented, columns, mates, lost, twins, routing)
        for c in range(segmented.count + 1)
    }
    return Placed(segmented, twins, mates, pinned, columns, extents)


def routed(
    plan: Stack, built: Sequence[mos.Row], placed: Placed, routing: Dimensions
) -> Routes:
    """The routing of rows as far as `placed`, finished: each channel's
    tracks packed in the plan's order, and the plan's crossings, each above
    its channel's other tracks."""
    segmented = placed.segmented
    channels: dict[int, PackedChannel] = {}
    count = segmented.count
    for c in range(count + 1):
        # The plan lists channels from the top.
        channels[c] = pack_tracks(
            plan.channels[count - c].bands,
            placed.extents[c].tracks,
            segmented.lower[c],
            segmented.upper[c],
            placed.mates,
            routing,
        )
    # The crossings of mirror images, each above its channel's other tracks,
    # so that no strap from the row below rises past them; those of a
    # channel in the plan's order, from the lowest up. Straps from the row
    # above, and those from below to the rail of a tap row above, pass them
    # on "m1", under their "m2".
    for c, channel in channels.items():
        found = twists(
            channel.count, [x for x in plan.crossings if count - x.channel == c]
        )
        channel.twists.extend(found)
        channel.count += sum(twist.count for twist in found)
    return Routes(
        list(built),
        segmented.ends,
        segmented.split,
        placed.columns,
        channels,
        placed.pinned,
    )


def twin_map(twins: Sequence[Twins]) -> dict[str, str]:
    """Each twin's twin, both ways."""
    found: dict[str, str] = {}
    for pair in twins:
        found[pair.first] = pair.second
        found[pair.second] = pair.first
    return found


def segments(
    rows: Sequence[Row],
    built: Sequence[mos.Row],
    image: Mapping[str, str],
    rails: Mapping[int, str],
) -> Segments:
    """The segments of `rows`, bottom up, drawn turned as `built`, with the
    tap rows' nets by row (`rails`): where each terminal's strap goes, the
    nets split at the axis, and each segment's places, terminals and
    straps by channel; but the sides of nets that cross their images
    aren't yet joined to where they cross, which a plan's crossings say
    (`crossed`)."""
    ends = _ends(rows, built, rails)
    # In a symmetric layout, a net with terminals on both sides of the axis
    # whose mirror image is another net (the outputs of a cross-coupled
    # latch) is routed on each side separately, to a column on that side,
    # and the two columns are joined in the channel of its crossing, where
    # it crosses its image on four tracks (see `crossing`). Its shapes are
    # then mirror images of its image's, except where the two cross the
    # axis. One whose image is on one side only (the net's other terminals
    # are in a row that isn't mirrored) has nothing to cross: a track of
    # its own in the channel above the rows joins its two columns (see
    # `mirroring`).
    symmetric = any(isinstance(r, MosRow) and r.symmetric for r in rows)
    split = split_nets(
        ((end.terminal.net, end.terminal.strap.cx) for end in ends if end.rail < 0),
        image,
        symmetric,
    )
    twisted = crossing_nets(split, image)
    # The channel above the rows.
    top = len(rows)
    # Terminals by channel (channel i is below row i), and where each
    # segment must be joined.
    lower: dict[int, dict[Seg, list[int]]] = {
        c: defaultdict(list) for c in range(len(rows) + 1)
    }
    upper: dict[int, dict[Seg, list[int]]] = {
        c: defaultdict(list) for c in range(len(rows) + 1)
    }
    places: dict[Seg, set[Place]] = defaultdict(set)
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
        places[Seg(net)].add(("rail", i))
    for net in split - twisted:
        for part in ("L", "R"):
            places[Seg(net, part)].add(("channel", top))
    return Segments(
        ends=ends,
        symmetric=symmetric,
        split=frozenset(split),
        twisted=frozenset(twisted),
        places=dict(places),
        terminal_x=dict(terminal_x),
        lower={c: dict(straps) for c, straps in lower.items()},
        upper={c: dict(straps) for c, straps in upper.items()},
        count=len(rows),
    )


def crossed(segmented: Segments, crossings: Sequence[Crossing]) -> Segments:
    """`segmented` with each side of the nets of `crossings` joined to its
    crossing's channel (a plan's channel k, from the top, is channel
    `count` - k here), where its column meets the crossing's tracks. The
    crossings must name nets that cross, in channels of the rows (see
    `validating`)."""
    places = {s: set(p) for s, p in segmented.places.items()}
    for c in crossings:
        place: Place = ("channel", segmented.count - c.channel)
        for net in (c.rising, c.falling):
            for part in ("L", "R"):
                places.setdefault(Seg(net, part), set()).add(place)
    return replace(segmented, places=places)


def centred_segments(
    segmented: Segments, mates: Mapping[Seg, Seg], lost: Collection[str]
) -> frozenset[Seg]:
    """The segments that are their own images in a symmetric layout, but
    for lost nets', whose columns go where their terminals are."""
    if not segmented.symmetric:
        return frozenset()
    return frozenset(
        s for s in segmented.every() if s.net not in lost and mates.get(s, s) == s
    )


def pins(
    places: Collection[Seg],
    ports: Collection[str],
    twisted: Collection[str],
    crossings: Sequence[Crossing],
    reaches: Sequence[Port],
) -> dict[Seg, Reach]:
    """The segments of `places` whose columns are pins, and how far each
    reaches, as its port's statement in `reaches` says ("full" for a port
    that none names, which validation refuses): those of ports, but of a
    net in `twisted`, which crosses its image, only the sides that its
    crossing pins: under pins="one", the rising net's left and the falling
    net's right, which are mirror images; under "both", both sides of each.
    A side that isn't pinned is joined to the pinned one across the axis,
    so a pin there would only add capacitance; with both pinned, a parent
    that joins a side reaches its terminals without passing through the
    crossing."""
    pinned: set[Seg] = set()
    for c in crossings:
        if c.pins == "one":
            pinned |= {Seg(c.rising, "L"), Seg(c.falling, "R")}
        elif c.pins == "both":
            pinned |= {Seg(net, part) for net in (c.rising, c.falling) for part in "LR"}
    reach = {p.net: p.reach for p in reaches}
    return {
        s: reach.get(s.net, "full")
        for s in places
        if s.net in ports and (s.net not in twisted or s in pinned)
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


def channel_extents(
    tech: Tech,
    channel: int,
    segmented: Segments,
    columns: Mapping[Seg, list[int]],
    mates: Mapping[Seg, Seg],
    lost: Collection[str],
    twins: Mapping[str, str],
    routing: Dimensions,
) -> Extents:
    """The extents of the tracks in `channel`: each segment's span there,
    including its columns, and in the channel above the rows the tracks
    that join the sides of split nets that have nothing to cross; then
    twins' made mirror images of each other, and those of lost nets that
    can't be, their own."""
    spans: dict[Seg, list[int]] = defaultdict(list)
    straps = list(segmented.lower[channel].items())
    straps += list(segmented.upper[channel].items())
    for s, xs in straps:
        spans[s] += xs + columns.get(s, [])
    if channel == segmented.count:
        for net in segmented.split - segmented.twisted:
            spans[Seg(net, "X")] = columns[Seg(net, "L")] + columns[Seg(net, "R")]
    own = _intervals(tech, spans, mates, routing)
    tracks = _twin_tracks(tech, own, twins, columns, routing)
    return Extents(own, _lost_tracks(tracks, lost, twins))


def _intervals(
    tech: Tech,
    spans: Mapping[Seg, list[int]],
    mates: Mapping[Seg, Seg],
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
            mirrored = s in mates
            if mirrored and low > 0 and x0 < min(low, keep):
                edge = min(low, keep)
                x0, x1 = edge, x1 + edge - x0
            elif mirrored and high < 0 and x1 > max(high, -keep):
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
        a, b = Seg(net), Seg(other)
        if net > other or (a not in intervals and b not in intervals):
            continue
        if a in intervals and b in intervals:
            # Each as far as the other's image, clear of the other.
            if overlapping(intervals, net, other, space):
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


def overlapping(
    intervals: Mapping[Seg, tuple[int, int]], net: str, other: str, space: int
) -> bool:
    """Whether twins `net` and `other` both have tracks in a channel's
    `intervals` that would be nearer each other than `space` on one
    index."""
    a, b = Seg(net), Seg(other)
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
        if s.net in lost and s.net not in twins:
            reach = max(-x0, x1)
            result[s] = (-reach, reach)
    return result


def wanted_columns(
    places: Mapping[Seg, Collection[Place]],
    ports: Collection[str],
    mates: Mapping[Seg, Seg],
    twins: Mapping[str, str],
) -> set[Seg]:
    """The segments that get columns: those in more than one place, each
    side of a net routed on both, which its column joins to the crossing
    (even if that is its only place), ports, and the twins of lost nets
    that have columns."""
    wanted = {
        s
        for s, p in places.items()
        if len(p) > 1 or s.part in ("L", "R") or s.net in ports
    }
    wanted |= {mates.get(s, s) for s in wanted if s.net in twins}
    return wanted


def column_extent(
    s: Seg,
    places: Mapping[Seg, Collection[Place]],
    pinned: Mapping[Seg, Reach],
    mates: Mapping[Seg, Seg],
    twins: Mapping[str, str],
    count: int,
) -> tuple[int, int]:
    """The rows that `s`'s column spans, in row units (channel i is at 2i,
    row i at 2i + 1), between `count` rows: the places it joins, a twin's
    the places that either twin joins; and if it is in `pinned` (a twin's,
    if either is), as far as the pin reaches: every row ("full"), or on
    from those places up to the top ("top") or down to the bottom
    ("bottom")."""
    both = [s, mates.get(s, s)] if s.net in twins else [s]
    reaches = {pinned[t] for t in both if t in pinned}
    if "full" in reaches or {"top", "bottom"} <= reaches:
        return 0, 2 * count
    spots = [
        2 * i if kind == "channel" else 2 * i + 1
        for t in both
        for kind, i in places.get(t, ())
    ]
    low, high = min(spots), max(spots)
    if "top" in reaches:
        high = 2 * count
    if "bottom" in reaches:
        low = 0
    return low, high


def keep_outs(
    groups: Sequence[Grouped], rows: Sequence[Row], built: Sequence[mos.Row]
) -> tuple[KeepOut, ...]:
    """The spans of the clear groups among `groups` (a plan's, numbering
    the cell's rows from the top), of `rows` (bottom up) as `built`: each
    group's rows, the extent of their diffusion in x, and its nets, its
    devices' terminals and bulks and its tap rows'."""
    count = len(rows)
    found: list[KeepOut] = []
    for g in groups:
        if g.group.columns != "clear":
            continue
        # The cell's rows are numbered from the top, `rows` bottom up.
        held = [count - 1 - k for k in range(g.first, g.last + 1)]
        nets: set[str] = set()
        active: list[mos.Row] = []
        for i in held:
            row = rows[i]
            if isinstance(row, TapRow):
                nets.add(row.net)
                continue
            for group in row.groups + row.images:
                m = group.mosfet
                nets |= {m.d, m.g, m.s, m.b}
            active.append(built[i])
        if not active:
            continue
        found.append(
            KeepOut(
                g.group.name,
                min(r.active.x0 for r in active),
                max(r.active.x1 for r in active),
                2 * min(held) + 1,
                2 * max(held) + 1,
                frozenset(nets),
            )
        )
    return tuple(found)


# How far `place_columns` looks for a column's x: this many column pitches
# each way from where it should be.
_REACH = 10000


def reach() -> int:
    """How far `place_columns` looks for a column's x, in column pitches
    each way from where it should be."""
    return _REACH


def shield_map(shields: Sequence[Shield], mates: Mapping[Seg, Seg]) -> dict[str, str]:
    """Shielded nets, including routing images/twins, and their shield nets."""
    image = {s.net: other.net for s, other in mates.items()}
    result: dict[str, str] = {}
    for shield in shields:
        for net, by in (
            (shield.net, shield.by),
            (image.get(shield.net, shield.net), image.get(shield.by, shield.by)),
        ):
            if net in result and result[net] != by:
                raise RowsError(
                    f"{net} has conflicting shields: {result[net]} and {by}"
                )
            result[net] = by
    return result


def spacing_pairs(
    spacings: Sequence[Spacing], mates: Mapping[Seg, Seg]
) -> dict[tuple[str, str], int]:
    """Unordered net pairs and their strongest bound, including joint images.

    Expand each pair simultaneously, rather than independently closing each
    set: spacing outn from inp also spaces outp from inn, not outn from inn.
    """
    image = {s.net: other.net for s, other in mates.items()}
    result: dict[tuple[str, str], int] = {}
    for spacing in spacings:
        for a in spacing.a:
            for b in spacing.b:
                for first, second in ((a, b), (image.get(a, a), image.get(b, b))):
                    key = (min(first, second), max(first, second))
                    result[key] = max(result.get(key, 0), spacing.pitches)
    return result


@dataclass(frozen=True)
class ShieldColumn:
    """A shield's x and the ordinary column whose physical extent it follows."""

    net: str
    x: int
    victim: Seg
    victim_x: int


def shield_columns(
    shields: Sequence[Shield],
    mates: Mapping[Seg, Seg],
    columns: Mapping[Seg, Sequence[int]],
    pitch: int,
) -> tuple[ShieldColumn, ...]:
    by = shield_map(shields, mates)
    return tuple(
        ShieldColumn(by[s.net], x + side * pitch, s, x)
        for s in sorted(columns)
        if s.net in by
        for x in columns[s]
        for side in (-1, 1)
    )


def place_columns(
    tech: Tech,
    segmented: Segments,
    order: Sequence[Seg],
    ports: Collection[str],
    pinned: Mapping[Seg, Reach],
    mates: Mapping[Seg, Seg],
    twins: Mapping[str, str],
    centred: Collection[Seg],
    routing: Dimensions,
    keep: Sequence[KeepOut] = (),
    crossings: Sequence[Crossing] = (),
    shields: Sequence[Shield] = (),
    spacings: Sequence[Spacing] = (),
) -> dict[Seg, list[int]]:
    """The x of each column, placed in `order`, each at the nearest free x
    to where it should be: a segment whose mirror image or twin needs a
    column (`wanted_columns`) with that one, at x and -x. Each column
    spans the places it joins, twins' the places that either joins, and
    those of segments in `pinned` (twins', if either is) as far as their
    pins reach (`column_extent`). A column of a net that isn't a clear
    group's own (`keep`), whose extent meets the group's rows, is free only
    beside the group's span, its m3 clear of it. A NoRoom if a column has
    no free x within the search's reach."""
    places, terminal_x = segmented.places, segmented.terminal_x
    count = segmented.count
    wanted = wanted_columns(places, ports, mates, twins)
    straight = {
        net
        for crossing in crossings
        if crossing.style == "two_tracks"
        for net in (crossing.rising, crossing.falling)
    }

    def extent(s: Seg) -> tuple[int, int]:
        return column_extent(s, places, pinned, mates, twins, count)

    # Reserve ordinary columns and their shields together. Equal-net columns
    # may share exactly one x, allowing neighbouring victims to share a shield.
    taken: list[tuple[str, int, int, int]] = []  # (net, x, low, high)
    by = shield_map(shields, mates)
    apart = spacing_pairs(spacings, mates)
    pitch = routing.column_pitch
    half = routing.column // 2

    def keeping(net: str, low: int, high: int) -> list[KeepOut]:
        """The clear groups' spans that keep a column of `net` from `low`
        to `high` off."""
        return [
            k for k in keep if net not in k.nets and low <= k.high and k.low <= high
        ]

    def clear(net: str, x: int, low: int, high: int) -> bool:
        """Whether a column of `net` at `x`, from `low` to `high`, is clear
        of the spans that keep it off."""
        return all(
            x + half <= k.x0 or k.x1 <= x - half for k in keeping(net, low, high)
        )

    def bundle(s: Seg, x: int) -> list[tuple[str, int, int, int]]:
        low, high = extent(s)
        result = [(s.net, x, low, high)]
        if s.net in by:
            result += [(by[s.net], x + side * pitch, low, high) for side in (-1, 1)]
        return result

    def fits(columns: Sequence[tuple[Seg, int]]) -> bool:
        proposed = [c for s, x in columns for c in bundle(s, x)]
        for k, (net, x, low, high) in enumerate(proposed):
            if not clear(net, x, low, high):
                return False
            for other_net, tx, tl, th in [*taken, *proposed[:k]]:
                if high < tl or low > th:
                    continue
                key = (min(net, other_net), max(net, other_net))
                required = apart.get(key, 1) * pitch
                if abs(x - tx) >= required:
                    continue
                if x != tx or net != other_net:
                    return False
        return True

    def reserve(s: Seg, x: int) -> None:
        taken.extend(bundle(s, x))

    def search(s: Seg, ok: Callable[[int], bool], start: int) -> int:
        try:
            return _search(ok, start, pitch)
        except NoRoom:
            other = mates.get(s, s)
            kept = keeping(s.net, *extent(s)) + keeping(other.net, *extent(other))
            raise NoRoom(s, list(dict.fromkeys(kept)), spacings) from None

    def median(values: list[int]) -> int:
        ordered = sorted(values)
        return ordered[len(ordered) // 2] if ordered else 0

    result: dict[Seg, list[int]] = {}
    for s in order:
        if s in result:
            continue
        other = mates.get(s, s)
        xs = terminal_x.get(s, [])
        # Its terminals and its image's (or twin's), mirrored.
        both = xs + [-x for x in terminal_x.get(other, [])]
        if s.net in twins:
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
            # where a four-track crossing changes tracks. Two-track nets
            # cross straight, so need only the ordinary axis clearance.
            off = median([x for x in both if x != 0])
            side = -1 if (s.part == "L" or (s.part != "R" and off <= 0)) else 1
            least = routing.twist if s.part and s.net not in straight else routing.axis
            x = search(
                s,
                lambda x: (
                    x >= least
                    and 2 * x >= pitch
                    and fits(((s, side * x), (other, -side * x)))
                ),
                max(abs(preferred), least, -(-pitch // 2)),
            )
            result[s] = [side * x]
            result[other] = [-side * x]
            reserve(s, side * x)
            reserve(other, -side * x)
        elif s in centred:
            # Its own image: on the axis, or a pair of columns either side.
            if fits(((s, 0),)):
                result[s] = [0]
                reserve(s, 0)
            else:
                x = search(
                    s,
                    lambda x: 2 * x >= pitch and fits(((s, x), (s, -x))),
                    max(pitch, abs(preferred)),
                )
                result[s] = [-x, x]
                reserve(s, -x)
                reserve(s, x)
        else:
            # A side of a net routed on each side apart stays on its side,
            # even where its image, on one side only, has no column. So
            # does a segment whose image has no column, if both's terminals
            # off the axis are on one side, and at least `routing.axis` from
            # it, as mirror images' columns are, so that its track there can
            # still share an index with its image's.
            side = {"L": -1, "R": 1}.get(s.part, 0)
            least = 1
            sides = {x > 0 for x in both if x != 0}
            if not side and other != s and len(sides) == 1:
                side, least = (1 if sides.pop() else -1), routing.axis
            x = search(
                s,
                lambda x: (not side or side * x >= least) and fits(((s, x),)),
                preferred,
            )
            result[s] = [x]
            reserve(s, x)
    return result


def _search(ok: Callable[[int], bool], start: int, step: int) -> int:
    """The nearest x to `start`, in steps of `step`, for which `ok(x)`,
    within `_REACH` steps each way; a NoRoom, of no segment, if there is
    none."""
    for k in range(_REACH):
        for x in (start + k * step, start - k * step) if k else (start,):
            if ok(x):
                return x
    raise NoRoom(Seg(""), ())
