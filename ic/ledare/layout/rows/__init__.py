"""Transistors in rows, from a picture, routed by net.

A picture lists rows from the top of the layout down:

    tap vdd
    M7 M5 | M6 M8
    M9    | M10
    M3    | M4
    M1    | M2
    M0    | M0
    tap vss

* A row of transistors names schematic devices, left to right. A device's
  fingers (fingers x multiplier) are split evenly between all its names in
  the picture. Neighbouring groups share diffusion where they can: each is
  turned to put the same net at the ends that meet.
* `|` is the axis of a symmetric layout: the right half is the mirror image
  of the left, and names at mirrored places are pairs of one size, or the
  same device. Mirroring maps each net to its image (M1's drain to M2's, ...).
  `Layout.rows` checks them against the schematic's symmetric and matched
  pairs (see `Layout._check_pairs`).
* `tap <net>` is a row of taps: substrate taps for the NMOS rows' bulk net,
  or well taps for the PMOS rows' bulk net. Every transistor row needs a
  tap row of its bulk net within the PDK's latch-up distance, with no rows
  between them that are in a well if it isn't, or not in its well if it
  is; and a well tap row needs a PMOS row in its well. The rows in a well
  share a bulk net, as do those outside wells, on the substrate.

Each transistor row has its sources and drains on one side and its gates
on the other; the rows are turned so that nets meet in as few places as
possible while the straps in each channel can be ordered. Between rows are
channels of horizontal "m2" tracks; each net's straps run on "m1" from its
terminals to its track, or straight to the rail of a tap row next to the
channel. A net in more than one place, and every port, gets a vertical
"m3" column joining its tracks and rails; a port's column runs over the
whole height of the cell and is its pin, so that a block placing this one
can reach it from "m4" anywhere along it.

In a symmetric layout, each net is routed as its mirror image is. A net
with terminals on both sides of the axis whose image is another net (the
outputs of a cross-coupled latch) is routed on each side apart, to a
column on that side, and the two nets cross in the channel above the
rows, on four "m2" tracks: one steps up from the lowest to the next just
short of the axis and crosses it there, the other does the same turned
half a turn, down from the highest. Each side's column meets the tracks
its image's does, and the lowest and highest tracks are mirror images. If
the net is a port, only one of its columns is its pin, over the whole
height of the cell: the left one of the net whose name comes first, and
the right one of its image, so that the pins are mirror images too; the
other spans the places it joins.

A net whose terminals mirror to more than one net (the gates of a
current-mirror load whose diode is on one side) has no image, nor have
the nets it would mirror to. Those lost nets are routed as they come, but
so that the nets with images keep the same around them on both sides
where they can: two that the rows map only to each other (the load's
diode node and output) are twins, whose columns are mirror images of each
other, both spanning what either joins, and whose tracks are too, each
reaching as far as the other's image, and in a channel where only one has
terminals, the other has a track from its column. Where twins' tracks
would overlap, and for other lost nets, whose columns go where their
terminals are, each track is its own mirror image instead, and where its
straps (both twins') all come from one row, kept to one side of the
tracks of nets with images, as far as the straps allow (see `channels`).

`draw` lays a picture out in stages, each in a module of this package,
which pass plain data on to the next:

1. `picture`: `parse` reads the picture's lines (`Line`), from the top
   down.
2. `mirroring`: from the lines and the schematic's devices, `mirror_map`
   maps each mirrored device and each net to its image, if it has
   exactly one.
3. `planning`: from the lines and the images, `plan` makes the rows
   (`MosRow`, `TapRow`), bottom up, with their finger groups turned to
   share diffusion and their taps' kinds; `lost_nets` finds the nets of
   mirrored rows without an image, and `twin_nets` the twins among them;
   `orientations` lists the ways to turn the transistor rows, those that
   join nets in the fewest places first.
4. `building`: `build_mos` draws each transistor row (`mos.Row`, its
   shapes and terminals) in its own coordinates, centred on x = 0 with its
   sources and drains up; `mos.tap_row` draws the tap rows.
5. `routing`: `routed` turns the drawn rows one way (`building.turned`)
   and, from the nets' images and the lost nets' twins, decides where each
   terminal's strap goes, the nets it splits at the axis, the columns' x,
   and each channel's tracks on indices (`channels`), with the crossings
   above the rows (`crossing`): the `Routes`. If a channel's tracks can't
   be ordered, it fails, and the next way is tried.
6. `stacking`: `stack` gives each turned row its y, as near the row below
   as the channel between them and the rules between their shapes allow;
   once the rows are placed, `implants_and_wells` draws their implants
   and wells.
7. `wiring`: once the rows and the channels' tracks have their y, `wires`
   draws the routes: straps, tracks, crossings and columns.

`drawing` runs the stages, checks the taps (`taps`) before routing and
once the rows are placed, puts the ports' pins on their columns, describes
the rows as drawn, and gives it all as `Rows`. `dimensions` has the routing's
dimensions (`Dimensions`), from the PDK's rules, which most stages use.
No module imports one of a later stage (`channels` and `crossing` are
`routing`'s; `dimensions` and `taps` belong to no stage).

The module `plan` is the format of a plan (`RowsPlan`: plan.proto, and
its Python types): the decisions that the stages make beyond their rules
(how each row is turned, the twins, the crossings, the order in which
columns are placed, each channel's track order) as data, which the stages
don't take yet. It has the package's errors, `RowsError` among them (once
`picture`'s), so that the format imports no other module of the package,
not even `picture`, the input of the generator that is to make plans;
every module may import it. The description that `drawing` makes for
people (`Rows.description`, which `Layout.describe()` shows, and which
the docs outside this package call the rows' plan) isn't a plan: it lists
the rows as drawn, each channel's tracks index by index from the top.

Throughout, lengths are integer nm, on the PDK's grid, and the axis of a
symmetric layout is x = 0. Rows are numbered from the bottom up, the
reverse of the picture's order; channel i is below row i, so that channel
0 is below the bottom row, and channel len(rows) is above the top row,
where nets cross the axis. (A plan lists rows and channels from the top,
as a picture does.) Each module's docstring says what it relies on and
what it guarantees.
"""

from __future__ import annotations

from ic.ledare.layout.rows.drawing import Rows, draw
from ic.ledare.layout.rows.picture import Line, images, parse
from ic.ledare.layout.rows.plan import RowsError

__all__ = ["Line", "Rows", "RowsError", "draw", "images", "parse"]
