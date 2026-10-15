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
mirror images too, unless they would overlap each other.
"""

from __future__ import annotations

from collections import defaultdict
from collections.abc import Callable, Mapping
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
) -> Channel:
    """Puts each track of a channel on a track index, bottom up, so that
    the straps from the row below end below those of other nets from the
    row above where they would meet, mirror images share a track, and
    tracks on one index don't overlap."""
    # Units: a track with its mirror image, which share a track index.
    units: list[tuple[Seg, ...]] = []
    done: set[Seg] = set()
    for seg in sorted(intervals):
        if seg in done:
            continue
        other = mate(seg)
        unit = (
            (seg,)
            if other == seg or other not in intervals
            else tuple(sorted((seg, other)))
        )
        units.append(unit)
        done.update(unit)
    unit_of = {seg: unit for unit in units for seg in unit}

    def below() -> dict[tuple[Seg, ...], set[tuple[Seg, ...]]]:
        """The units each unit's track must be above: those whose straps
        from below would meet its straps from above."""
        out: dict[tuple[Seg, ...], set[tuple[Seg, ...]]] = defaultdict(set)
        for a, xs in lower.items():
            for b, ys in upper.items():
                if unit_of[a] == unit_of[b]:
                    continue
                if any(abs(x - y) < routing.clearance for x in xs for y in ys):
                    out[unit_of[b]].add(unit_of[a])
        return out

    must_be_below = below()
    spacing = routing.track_space
    assigned: dict[tuple[Seg, ...], int] = {}
    index = 0
    remaining = list(units)
    while remaining:
        ready = [u for u in remaining if all(p in assigned for p in must_be_below[u])]
        if not ready:
            names = ", ".join("/".join(label(seg) for seg in u) for u in remaining)
            raise RowsError(
                f"channel {channel}: the straps of {names} cross each other's "
                "tracks whichever way they are ordered"
            )
        ready.sort(key=lambda u: min(intervals[seg][0] for seg in u))
        taken: list[tuple[int, int]] = []
        for unit in ready:
            spans = [intervals[seg] for seg in unit]
            if any(
                s[0] < t[1] + spacing and t[0] < s[1] + spacing
                for s in spans
                for t in taken
            ):
                continue
            # The two halves of a unit must not overlap each other either.
            if (
                len(spans) == 2
                and spans[0][0] < spans[1][1] + spacing
                and (spans[1][0] < spans[0][1] + spacing)
            ):
                if taken:
                    continue
                # Alone on its index: mirror images that overlap each other
                # can't share one; split the unit, whose tracks may now
                # have to be in an order.
                remaining.remove(unit)
                for seg in unit:
                    remaining.append((seg,))
                    unit_of[seg] = (seg,)
                must_be_below = below()
                break
            taken.extend(spans)
            assigned[unit] = index
            remaining.remove(unit)
        else:
            index += 1
            continue
    result = Channel()
    for unit, i in assigned.items():
        for seg in unit:
            x0, x1 = intervals[seg]
            result.tracks.append(Track(seg, x0, x1, i))
    result.count = max(assigned.values(), default=-1) + 1
    return result
