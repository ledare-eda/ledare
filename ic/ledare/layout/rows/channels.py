"""The channels between rows: each segment's horizontal "m2" track in a
channel, on an index (`assign_tracks`).

Channel i is below row i (rows bottom up): channel 0 is below the bottom
row, and channel len(rows), above the top row, is where nets that cross
the axis cross (see `crossing`). A channel's tracks are on indices from 0,
the lowest, up to `count` - 1, a pitch apart, so that once the rows are
placed, track k's centre is at `y0` + k * `Dimensions.pitch`. A segment
has one track in a channel, from x0 to x1, which can share its index with
other segments' tracks that it keeps the space of "m2" from.

Straps from the row below a channel rise to their tracks, and straps from
the row above fall to theirs, so where a strap from below and one of
another segment from above would meet, the track of the one from below
must be the lower. Mirror images' tracks share an index, so that they are
mirror images too, unless they would overlap each other: then each is
ordered as any other track is. Tracks have tiers too: `routing` puts the
track of a net without an image that isn't a mirror image of another's in
tier 0 or 2 if its straps in the channel (with its twin's, for twins whose
tracks overlap) all come from one row (see `routing._tiers`), to keep it
below or above the rest, which are of tier 1. The straps come first: a
track is below one of a lower tier only if the straps put it below a track
of that tier or lower, directly or through others, and tracks of different
tiers never share an index (see `assign_tracks`). If no order works, the
error names the tracks whose straps cross each other's (those that would
each have to be above itself), not those that only have to be above them.
"""

from __future__ import annotations

from collections import defaultdict
from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass, field

from ic.ledare.layout.rows.crossing import Twist
from ic.ledare.layout.rows.dimensions import Dimensions
from ic.ledare.layout.rows.mirroring import Seg, label
from ic.ledare.layout.rows.picture import RowsError


@dataclass
class Track:
    seg: Seg
    x0: int
    x1: int
    index: int = -1


@dataclass
class Channel:
    """The tracks between two rows (or below the first, above the last)."""

    tracks: list[Track] = field(default_factory=list)
    count: int = 0
    # Set when placed: the y of track 0's centre.
    y0: int = 0
    # In the channel above the rows: the crossings, above its other tracks.
    twists: list[Twist] = field(default_factory=list)


def assign_tracks(
    channel: int,
    intervals: dict[Seg, tuple[int, int]],
    lower: Mapping[Seg, list[int]],
    upper: Mapping[Seg, list[int]],
    mate: Callable[[Seg], Seg],
    routing: Dimensions,
    tiers: Mapping[Seg, int] | None = None,
) -> Channel:
    """Puts each track of a channel on a track index, bottom up, so that
    the straps from the row below end below those of other nets from the
    row above where they would meet, mirror images share a track, and
    tracks on one index don't overlap. Each index takes, from the left as
    they fit, those of the tracks whose straps let them go on it that are
    of the lowest rank: the lowest of the tiers (`tiers`; segments not in
    it are of the middle one, 1) of the track and of those that the straps
    put above it, directly or through others, and then the track's own
    tier. So the tracks on one index are of one tier, and a track is below
    one of a lower tier only if the straps put it below a track of that
    tier or lower: a track of tier 2 that they don't put below one of a
    lower tier is above every track of tiers 0 and 1, and a track of tier
    0 is below every track of a higher tier that they don't put below one
    of tier 0."""
    spacing = routing.track_space

    def overlap(a: tuple[int, int], b: tuple[int, int]) -> bool:
        return a[0] < b[1] + spacing and b[0] < a[1] + spacing

    def tier(unit: tuple[Seg, ...]) -> int:
        return max((tiers or {}).get(seg, 1) for seg in unit)

    # Units: a track with its mirror image, which share a track index,
    # unless the two overlap each other: then each is a unit of its own,
    # ordered like any other track.
    units: list[tuple[Seg, ...]] = []
    done: set[Seg] = set()
    for seg in sorted(intervals):
        if seg in done:
            continue
        other = mate(seg)
        unit = (
            (seg,)
            if other == seg
            or other not in intervals
            or overlap(intervals[seg], intervals[other])
            else tuple(sorted((seg, other)))
        )
        units.append(unit)
        done.update(unit)
    unit_of = {seg: unit for unit in units for seg in unit}
    # The units each unit's track must be above: those whose straps from
    # below would meet its straps from above.
    must_be_below: dict[tuple[Seg, ...], set[tuple[Seg, ...]]] = defaultdict(set)
    for a, xs in lower.items():
        for b, ys in upper.items():
            if unit_of[a] != unit_of[b] and any(
                abs(x - y) < routing.clearance for x in xs for y in ys
            ):
                must_be_below[unit_of[b]].add(unit_of[a])
    # Each unit's rank: the lowest tier of it and of the units that must be
    # above it, through any others, and then its own tier. So a unit that a
    # track of a lower tier must be above goes as early as that tier's
    # tracks do, but after those of them that are ready.
    above: dict[tuple[Seg, ...], set[tuple[Seg, ...]]] = defaultdict(set)
    for unit, below in must_be_below.items():
        for other in below:
            above[other].add(unit)

    def rank(unit: tuple[Seg, ...]) -> tuple[int, int]:
        seen, stack = {unit}, [unit]
        while stack:
            for other in above[stack.pop()] - seen:
                seen.add(other)
                stack.append(other)
        return min(tier(u) for u in seen), tier(unit)

    ranks = {unit: rank(unit) for unit in units}
    assigned: dict[tuple[Seg, ...], int] = {}
    index = 0
    remaining = list(units)
    while remaining:
        ready = [u for u in remaining if all(p in assigned for p in must_be_below[u])]
        if ready:
            lowest = min(ranks[u] for u in ready)
            ready = [u for u in ready if ranks[u] == lowest]
        if not ready:
            names = ", ".join(
                "/".join(label(seg) for seg in u)
                for u in _on_cycles(remaining, must_be_below)
            )
            raise RowsError(
                f"channel {channel}: the straps of {names} cross each other's "
                "tracks whichever way they are ordered"
            )
        # Each index takes the ready units that fit, from the left; the
        # first always does, as a unit's tracks don't overlap each other.
        ready.sort(key=lambda u: min(intervals[seg][0] for seg in u))
        taken: list[tuple[int, int]] = []
        for unit in ready:
            spans = [intervals[seg] for seg in unit]
            if any(overlap(s, t) for s in spans for t in taken):
                continue
            taken.extend(spans)
            assigned[unit] = index
            remaining.remove(unit)
        index += 1
    result = Channel()
    for unit, i in assigned.items():
        for seg in unit:
            x0, x1 = intervals[seg]
            result.tracks.append(Track(seg, x0, x1, i))
    result.count = max(assigned.values(), default=-1) + 1
    return result


def _on_cycles(
    units: Sequence[tuple[Seg, ...]],
    below: Mapping[tuple[Seg, ...], set[tuple[Seg, ...]]],
) -> list[tuple[Seg, ...]]:
    """The `units` that must be above themselves, through those that `below`
    says each must be above: those whose straps cross each other's tracks
    however they are ordered, not those only above them."""
    found: list[tuple[Seg, ...]] = []
    for unit in units:
        seen: set[tuple[Seg, ...]] = set()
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
