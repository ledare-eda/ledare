"""The dimensions of the routing between rows (`Dimensions`, which the
other modules call `routing`), from a PDK's rules (`dimensions`): the
"m1" straps that rise and fall from the rows' terminals, the horizontal
"m2" tracks in the channels between rows, the vertical "m3" columns that
join a net's tracks and rails, and how far mirror images and crossings
keep from the axis.

Lengths are in nm, on the PDK's grid. The widths and pitches of tracks
and columns, and a track's least length, are even numbers of grid steps
(`_even`), so that half of one is on the grid too: a track centred on the
grid, from y - track // 2 to y - track // 2 + track, has its edges on it.
"""

from __future__ import annotations

from dataclasses import dataclass

from ic.ledare.layout import mos, primitives
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.tech import Tech


@dataclass
class Dimensions:
    """Dimensions of the routing between rows."""

    strap: int  # width of "m1" straps
    track: int  # width of "m2" tracks
    pitch: int  # between tracks' centres
    margin: int  # from a channel's edge to the centre of the track nearest it
    column: int  # width of "m3" columns
    column_pitch: int
    via1_m1: Rect  # pads around the origin
    via1_m2: Rect
    via2_m2: Rect
    # Straps closer than this (centre to centre) would touch.
    clearance: int
    # The space between tracks on one index.
    track_space: int
    # Straps of a net closer than this land on one via: their own would be
    # too close together.
    landing: int
    # The least length of a track, for the minimum area of "m2".
    min_track: int
    # How far from the axis a strap or column of a mirror pair must be, for
    # its track to keep clear of its image's on the same index.
    axis: int
    # How far from the axis two nets that cross it change tracks (the
    # middle of the step from one track to the next): far enough for the
    # other net's track there to end as far the other side of the axis,
    # clear of the step.
    jog: int
    # How far from the axis the columns of nets that cross it must be, for
    # a track that ends short of the other net's step to reach them.
    twist: int


def dimensions(tech: Tech) -> Dimensions:
    via1_m1 = primitives.via_pad(tech, "m1", "via1", horizontal=False)
    via1_m2 = primitives.via_pad(tech, "m2", "via1", horizontal=True)
    via2_m2 = primitives.via_pad(tech, "m2", "via2", horizontal=True)
    via2_m3 = primitives.via_pad(tech, "m3", "via2", horizontal=False)
    via3_m3 = primitives.via_pad(tech, "m3", "via3", horizontal=False)
    strap = mos.dimensions(tech, tech.width("poly")).strap_widths["m1"]
    track = _even(tech, max(tech.width("m2"), via1_m2.height, via2_m2.height))
    pad = max(via1_m1.height, via1_m2.height, via2_m2.height)
    pitch = _even(tech, max(track + tech.space("m2"), pad + tech.space("m1")))
    column = _even(tech, max(tech.width("m3"), via2_m3.width, via3_m3.width))
    clearance = max(strap, via1_m1.width) + tech.space("m1")
    via1 = tech.cut("via1")
    jog = track // 2 + tech.snap_up(-(-tech.space("m2") // 2))
    return Dimensions(
        strap=strap,
        track=track,
        pitch=pitch,
        margin=tech.space("m1") + pad // 2,
        column=column,
        column_pitch=_even(tech, column + tech.space("m3")),
        via1_m1=via1_m1,
        via1_m2=via1_m2,
        via2_m2=via2_m2,
        clearance=clearance,
        track_space=tech.space("m2"),
        landing=max(clearance, via1.size_nm + via1.space_nm),
        min_track=_even(tech, -(-tech.area("m2") // track)) if tech.area("m2") else 0,
        axis=tech.snap_up(
            max(via1_m2.width, via2_m2.width) // 2 + -(-tech.space("m2") // 2)
        ),
        jog=jog,
        twist=tech.snap_up(
            jog + track // 2 + tech.space("m2") + max(via1_m2.width, via2_m2.width) // 2
        ),
    )


def _even(tech: Tech, value: int) -> int:
    """`value` rounded up to an even number of grid steps."""
    step = 2 * tech.grid
    return -(-value // step) * step
