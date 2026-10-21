"""The crossings of nets that are each other's mirror image and each on
both sides of the axis (`mirroring.crossing_nets`), each in the channel
that its plan's statement names (`plan.Crossing.channel`; by default the
channel above the rows): each pair's two or four tracks (`twists`), and
its shapes there, all on "m2" (`twist_shapes`). Four tracks remain the
default; two tracks deliberately give the nets different surroundings.

A pair's tracks are indices in its channel, bottom up, above the
channel's other tracks: `lower` and `lower + 1`, and `upper` and
`upper + 1`. `twists` makes them four consecutive tracks (`upper` is
`lower + 2`) and puts a channel's pairs one above the other, in the
plan's order. A two-track pair instead uses `lower` and `upper`, with
`upper` one above `lower`. The shapes rely on `routing` to put the columns of each
side of the two nets, (net, "L") and (net, "R"), at least
`Dimensions.twist` from the axis for four tracks, or `Dimensions.axis`
for two, and give `wiring` the y at which each column meets them.

In a channel between two rows, the straps from the row above, and those
from the row below to the rail of a tap row above, pass the crossing on
"m1", under its "m2", to their tracks or rails below it. Away from the
axis, where both middle tracks carry one net, a strap passes that net
twice and its mirror image the other net at the same heights, so the two
see mirror images. Near the axis, within the steps, a strap passes the
rising net on the second track and the falling one on the third, as its
image does, which match only to first order; the symmetry test measures
it (see decisions/rows.md, "A pair crosses the axis in the channel that its
plan names").
"""

from __future__ import annotations

from collections.abc import Mapping, Sequence
from dataclasses import dataclass

from ic.ledare.layout.cell import Shape
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.rows.dimensions import Dimensions
from ic.ledare.layout.rows.plan import Crossing, Seg, Style


@dataclass
class Twist:
    """Where two nets that are each other's mirror image cross the axis, on
    four tracks (see `twist_shapes`): `rising` steps up from track `lower`
    to `lower + 1` just left of the axis and crosses it on the upper one,
    and `falling` steps down from track `upper + 1` to `upper` just right
    of it and crosses it on the lower one. On two tracks, each net runs
    straight across, `rising` on `lower` and `falling` on `upper`."""

    rising: str
    falling: str
    lower: int
    upper: int
    style: Style = "four_tracks"

    @property
    def count(self) -> int:
        """How many tracks this pair occupies, from `lower` up."""
        return 2 if self.style == "two_tracks" else 4


def twists(first: int, crossings: Sequence[Crossing]) -> list[Twist]:
    """The `crossings`, from the lowest up, on two or four tracks per pair
    from track `first` up, the pairs one above the other. A pair's own four
    tracks are next to each other, so that the rising net's two tracks are
    as near the falling net's as can be: each joins its columns at the
    heights of its own, so the resistance between its sides differs from
    its image's by the columns between them."""
    found = []
    lower = first
    for crossing in crossings:
        two = crossing.style == "two_tracks"
        twist = Twist(
            crossing.rising,
            crossing.falling,
            lower,
            lower + (1 if two else 2),
            crossing.style,
        )
        found.append(twist)
        lower += twist.count
    return found


def twist_shapes(
    twist: Twist,
    lower_y: int,
    upper_y: int,
    columns: Mapping[Seg, list[int]],
    routing: Dimensions,
) -> tuple[list[Shape], dict[Seg, list[int]]]:
    """The shapes of `twist` and the y at which each column meets them.
    On two tracks each net joins both its columns once, on `lower_y` for
    `rising` and `upper_y` for `falling`. On four, the lower two tracks
    are at `lower_y` and a pitch above, and the upper two at `upper_y`
    and a pitch above.

    `rising` runs on the lowest track from its left column to just short
    of the axis, steps up to the next track there, and runs on that one
    across the axis to its right column. `falling` does the same turned
    half a turn about the middle of the four tracks: from its right column
    on the highest track, down to the one below it just right of the axis,
    and across to its left column. Each also runs on the other's tracks
    from its columns towards the axis, ending clear of the other's step,
    so that each side's column meets the tracks its mirror image's does.
    The two never meet, so it is all on "m2". Two nets that swap sides
    can't be mirror images where they cross the axis, but here they cross
    it only on the two middle tracks, and turned half a turn, those are
    each other's image; the lowest and the highest tracks, next to what is
    below and above the crossing, are mirror images."""
    a, b = twist.rising, twist.falling
    pitch, track = routing.pitch, routing.track
    half = max(routing.via1_m2.width, routing.via2_m2.width) // 2
    jog = routing.jog

    if twist.style == "two_tracks":
        shapes: list[Shape] = []
        meets: dict[Seg, list[int]] = {}
        for net, y in ((a, lower_y), (b, upper_y)):
            left, right = Seg(net, "L"), Seg(net, "R")
            x0 = min(columns[left] + columns[right]) - half
            x1 = max(columns[left] + columns[right]) + half
            shapes.append(
                Shape(
                    "m2",
                    Rect(
                        x0,
                        y - track // 2,
                        max(x1, x0 + routing.min_track),
                        y - track // 2 + track,
                    ),
                    net,
                )
            )
            meets[left] = meets[right] = [y]
        return shapes, meets

    def towards(net: str, x: int, end: int, y: int) -> Shape:
        """A track from a column at x to `end`, nearer the axis, and long
        enough for the least area of "m2"."""
        if x < 0:
            x0, x1 = min(x - half, end - routing.min_track), end
        else:
            x0, x1 = end, max(x + half, end + routing.min_track)
        return Shape("m2", Rect(x0, y - track // 2, x1, y - track // 2 + track), net)

    low, high = lower_y, lower_y + pitch
    shapes = [
        # `rising`: from its left column to its step, and up and across.
        towards(a, columns[Seg(a, "L")][0], -jog + track // 2, low),
        Shape(
            "m2",
            Rect(
                -jog - track // 2,
                low - track // 2,
                -jog + track // 2,
                high - track // 2 + track,
            ),
            a,
        ),
        towards(a, columns[Seg(a, "R")][0], -jog - track // 2, high),
        # `falling`, from its columns: as far from the axis as `rising` on
        # the lowest track, and clear of its step on the next.
        towards(b, columns[Seg(b, "R")][0], jog - track // 2, low),
        towards(
            b, columns[Seg(b, "L")][0], -jog - track // 2 - routing.track_space, high
        ),
    ]
    # The upper two tracks: these shapes turned half a turn about the
    # middle of the four, at half of `twice`, with the nets swapped.
    twice = lower_y + upper_y + pitch
    swap = {a: b, b: a}
    shapes += [
        Shape(
            s.layer,
            Rect(-s.rect.x1, twice - s.rect.y1, -s.rect.x0, twice - s.rect.y0),
            swap[s.net],
        )
        for s in shapes
    ]
    meets = {
        Seg(a, "L"): [low, upper_y + pitch],
        Seg(a, "R"): [high, upper_y],
        Seg(b, "L"): [high, upper_y],
        Seg(b, "R"): [low, upper_y + pitch],
    }
    return shapes, meets
