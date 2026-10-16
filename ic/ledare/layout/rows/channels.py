"""The channels between rows: each segment's horizontal "m2" track in a
channel, on an index, packed from a plan's order of the channel's tracks
(`pack_tracks`).

Channel i is below row i (rows bottom up): channel 0 is below the bottom
row, and channel len(rows), above the top row, is where nets that cross
the axis cross (see `crossing`). (A plan lists channels from the top: its
channel k is channel len(rows) - k here.) A channel's tracks are on
indices from 0, the lowest, up to `count` - 1, a pitch apart, so that once
the rows are placed, track k's centre is at `y0` + k * `Dimensions.pitch`.
A segment has one track in a channel, from x0 to x1, which can share its
index with other segments' tracks that it keeps the space of "m2" from.

Straps from the row below a channel rise to their tracks, and straps from
the row above fall to theirs, so where a strap from below and one of
another segment from above would meet, the track of the one from below
must be the lower (`must_be_below`). Mirror images' tracks (and twins',
which `mates` pairs as mirror images) share an index, so that they are
mirror images too, unless they would overlap each other: then each is
ordered as any other track is. So a channel's tracks are ordered as
`units`: a track with its mirror image, or a track alone. If the straps
would put a unit above itself, through others, no order works: `cycles`
finds the units whose straps cross each other's tracks (those that would
each have to be above itself), not those that only have to be above them.

A plan orders a channel's tracks from the bottom up, in bands (see
plan.proto), and `pack_tracks` puts each on the lowest index that is above
every track of the bands below, above every track listed before it that it
overlaps, and above every track listed before it whose straps from below
meet its straps from above. A mirror image listed in its mate's band, which
its track doesn't overlap, shares its index and counts as listed where the
first of the two is. The generator orders the tracks so that this packing
gives what its ranks and rounds give (`generating.order_tracks`).
"""

from __future__ import annotations

from collections import defaultdict
from collections.abc import Mapping, Sequence
from dataclasses import dataclass, field

from ic.ledare.layout.rows.crossing import Twist
from ic.ledare.layout.rows.dimensions import Dimensions
from ic.ledare.layout.rows.plan import Seg


@dataclass
class Track:
    seg: Seg
    x0: int
    x1: int
    index: int = -1


@dataclass
class PackedChannel:
    """The tracks between two rows (or below the first, above the last), on
    their indices. (A plan's channel, `plan.Channel`, is their order.)"""

    tracks: list[Track] = field(default_factory=list)
    count: int = 0
    # Set when placed: the y of track 0's centre.
    y0: int = 0
    # In the channel above the rows: the crossings, above its other tracks.
    twists: list[Twist] = field(default_factory=list)


# A track, or a track and its mirror image on one index, sorted.
Unit = tuple[Seg, ...]


def overlap(a: tuple[int, int], b: tuple[int, int], routing: Dimensions) -> bool:
    """Whether tracks from a[0] to a[1] and from b[0] to b[1] would be
    nearer each other than the space of "m2" on one index."""
    spacing = routing.track_space
    return a[0] < b[1] + spacing and b[0] < a[1] + spacing


def units(
    intervals: Mapping[Seg, tuple[int, int]],
    mates: Mapping[Seg, Seg],
    routing: Dimensions,
) -> list[Unit]:
    """The units of a channel's tracks, from their `intervals`: each track
    with its mirror image (`mates`; a segment not in it is its own), which
    share an index, unless the two overlap each other: then each is a unit
    of its own, ordered like any other track. In the order of their first
    segments."""
    found: list[Unit] = []
    done: set[Seg] = set()
    for seg in sorted(intervals):
        if seg in done:
            continue
        other = mates.get(seg, seg)
        unit = (
            (seg,)
            if other == seg
            or other not in intervals
            or overlap(intervals[seg], intervals[other], routing)
            else tuple(sorted((seg, other)))
        )
        found.append(unit)
        done.update(unit)
    return found


def must_be_below(
    listed: Sequence[Unit],
    lower: Mapping[Seg, list[int]],
    upper: Mapping[Seg, list[int]],
    routing: Dimensions,
) -> dict[Unit, set[Unit]]:
    """The units each unit's track must be above: those whose straps from
    below (`lower`, by segment, the x of each) would meet its straps from
    above (`upper`), closer than `Dimensions.clearance`."""
    unit_of = {seg: unit for unit in listed for seg in unit}
    below: dict[Unit, set[Unit]] = defaultdict(set)
    for a, xs in lower.items():
        for b, ys in upper.items():
            if (
                a in unit_of
                and b in unit_of
                and unit_of[a] != unit_of[b]
                and any(abs(x - y) < routing.clearance for x in xs for y in ys)
            ):
                below[unit_of[b]].add(unit_of[a])
    return below


def cycles(listed: Sequence[Unit], below: Mapping[Unit, set[Unit]]) -> list[Unit]:
    """The units of `listed` that must be above themselves, through those
    that `below` says each must be above: those whose straps cross each
    other's tracks however they are ordered, not those only above them."""
    found: list[Unit] = []
    for unit in listed:
        seen: set[Unit] = set()
        stack = list(below.get(unit, ()))
        while stack:
            other = stack.pop()
            if other == unit:
                found.append(unit)
                break
            if other not in seen:
                seen.add(other)
                stack.extend(below.get(other, ()))
    return found


def listed_units(
    bands: Sequence[Sequence[Seg]],
    intervals: Mapping[Seg, tuple[int, int]],
    mates: Mapping[Seg, Seg],
    routing: Dimensions,
) -> list[tuple[int, Unit]]:
    """The units of a channel's tracks as `bands` list them, from the
    bottom up, each with its band: a track alone, or with its mirror image
    (`mates`) if that is in the same band and their tracks (`intervals`)
    don't overlap, where the first of the two is listed. A listed segment
    without a track in the channel is left out, as `pack_tracks` skips
    it."""
    listed: list[tuple[int, Unit]] = []
    done: set[Seg] = set()
    for b, band in enumerate(bands):
        for seg in band:
            if seg in done or seg not in intervals:
                continue
            other = mates.get(seg, seg)
            unit: Unit = (seg,)
            if (
                other != seg
                and other in band
                and other in intervals
                and not overlap(intervals[seg], intervals[other], routing)
            ):
                unit = tuple(sorted((seg, other)))
            listed.append((b, unit))
            done.update(unit)
    return listed


def pack_tracks(
    bands: Sequence[Sequence[Seg]],
    intervals: Mapping[Seg, tuple[int, int]],
    lower: Mapping[Seg, list[int]],
    upper: Mapping[Seg, list[int]],
    mates: Mapping[Seg, Seg],
    routing: Dimensions,
) -> PackedChannel:
    """A channel's tracks, from their `intervals`, on indices, in `bands`
    from the bottom up (see the module's docstring): each on the lowest
    index above the bands below, and above the tracks listed before it
    that it overlaps or whose straps from below (`lower`) meet its straps
    from above (`upper`); a mirror image (`mates`) whose track doesn't
    overlap its mate's, in the same band, on its mate's index. A listed
    segment without a track in the channel (a twin whose track there only
    its twin's would have given it) is skipped. The order must keep the
    straps apart: a track whose straps from below meet another's straps
    from above must be listed before that other, in its band or a band
    below, since where a track goes depends only on the tracks listed
    before it. Validation checks that a plan's order does
    (`validating`)."""
    listed = listed_units(bands, intervals, mates, routing)
    below = must_be_below([unit for _, unit in listed], lower, upper, routing)
    index: dict[Unit, int] = {}
    band, base, top = -1, 0, -1
    earlier: list[Unit] = []  # the band's units so far
    for b, unit in listed:
        if b != band:
            band, base, earlier = b, top + 1, []
        spans = [intervals[seg] for seg in unit]
        k = base
        for other in earlier:
            if other in below[unit] or any(
                overlap(s, intervals[seg], routing) for s in spans for seg in other
            ):
                k = max(k, index[other] + 1)
        index[unit] = k
        top = max(top, k)
        earlier.append(unit)
    result = PackedChannel()
    for _, unit in listed:
        for seg in unit:
            x0, x1 = intervals[seg]
            result.tracks.append(Track(seg, x0, x1, index[unit]))
    result.count = top + 1
    return result
