"""Transistors in rows, routed by net, from the rows that a block writes.

A block lists its rows from the top of the layout down, as items
(`plan.rows_of`):

    layout.rows(
        tap("vdd"),
        "M7 M5 | M6 M8",
        "M9    | M10",
        "M3    | M4",
        row("M1 | M2", sd="up"),
        "M0    | M0",
        tap("vss"),
    )

* A row of transistors is a row string: schematic devices, left to right.
  A device's fingers (fingers x multiplier) are split evenly between all
  its places in the rows. Neighbouring groups share diffusion where they
  can: each is turned to put the same net at the ends that meet.
* `|` is the axis of a symmetric layout: the right half is the mirror image
  of the left, and names at mirrored places are pairs of one size, or the
  same device. Mirroring maps each net to its image (M1's drain to M2's, ...).
  `Layout.rows` checks them against the schematic's symmetric and mirrored
  pairs (see `Layout._check_pairs`).
* `tap("vss")` is a row of taps: substrate taps for the NMOS rows' bulk
  net, or well taps for the PMOS rows' bulk net. Every transistor row
  needs a tap row of its bulk net within the PDK's latch-up distance, with
  no rows between them that are in a well if it isn't, or not in its well
  if it is; and a well tap row needs a PMOS row in its well. The rows in a
  well share a bulk net, as do those outside wells, on the substrate.
* `row("M1 | M2", sd="up")` is a row of transistors with its turning
  stated, which a row string leaves open; `row("M4 M4 | M4 M4",
  dummies=1)` one with a dummy finger at each outer end of its diffusion
  (each half's, if it is mirrored), of the end finger's width and length,
  sharing its end region: its sources and drains on that region's net,
  and its gate on the row's bulk, tied where it is if the region is on
  the bulk, and otherwise routed to it (see `mos.mos_row`). The layout
  reports its dummies (`DrawnRows.dummies`), which the schematic doesn't
  have.
* `crossing("inp")`, between two rows, is no row: it says that the pair
  of nets that `inp` is in (below) crosses the axis in the channel where
  it stands, rather than above the rows.
* `group(name="pair", rows=("M1 M2 | M1 M2", "M2 M1 | M2 M1"))` puts rows
  in a group, which may hold groups of its own, and to which what the
  group states attaches: its extent, "shared", the rows drawn as if it
  weren't a group. The cell's rows are the rows with each group's in their
  places, and the channels are between them.

The tests write rows as pictures, a line per row, with `tap <net>` for a
row of taps and "#" before a comment (`picture`), which
`testing.rows_of` reads into the same rows.

Each transistor row has its sources and drains on one side and its gates
on the other; the rows whose turning is open are turned so that nets meet
in as few places as possible while the straps in each channel can be
ordered. Between rows are channels of horizontal "m2" tracks; each net's
straps run on "m1" from its terminals to its track, or straight to the
rail of a tap row next to the channel. A net in more than one place, and
every port, gets a vertical "m3" column joining its tracks and rails; a
port's column is its pin, which runs over the whole height of the cell,
so that a block placing this one can reach it from "m4" anywhere along
it, or, as a plan may say, from what it joins to the cell's top or
bottom edge, where the schematic says that a parent joins the port.

In a symmetric layout, each net is routed as its mirror image is. A net
with terminals on both sides of the axis whose image is another net (the
outputs of a cross-coupled latch) is routed on each side apart, to a
column on that side, and the two nets cross in the channel above the rows,
or in another that the plan names, above its other tracks, on four "m2"
tracks: one steps up from the lowest to the next just short of the axis
and crosses it there, the other does the same turned half a turn, down
from the highest. Each side's column meets the tracks its image's does,
and the lowest and highest tracks are mirror images. If the net is a port,
only one of its columns is its pin, reaching as its plan says (over the
whole height of the cell, unless the plan makes it reach one edge): the
left one of the net whose name comes first, and the right one of its
image, so that the pins are mirror images too, as the two reach alike; the
other spans the places it joins, unless a plan makes both columns pins.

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
tracks of nets with images, as far as the straps allow (see
`generating`).

The engine is in two parts, which meet at a `plan.Plan` containing a local `plan.Stack`: the
decisions that the layout depends on beyond the library's rules (which way
each row is turned, its dummies, the twins, the crossings and their
channels, how far each port's pins reach, the order in which columns are
placed, and each channel's track order), as data. The generator (`generating.complete`)
completes a partial plan, the rows that a block's items state, each
turning stated or open, and the places where pairs cross, by the
heuristics above; the library (`drawing.draw`) draws any plan that
validates (`validating.validate`), by its rules, the same whoever made it:
the generator, a block that edits a completed plan or writes its own, or
later a solver. `Layout.rows` completes row items or an explicit stack before
drawing, and draws a completed plan as `draw(plan)`. `Layout.stack` completes
items into an editable local `Stack`; `Layout.plan` returns the completed `Plan`.

The generator runs the library's steps on the rows, so that it raises
their errors itself and decides from the geometry that will be drawn:

1. The rows: `plan.rows_of` reads a block's items, each row string with
   its line in the call that holds it as its source; for the tests,
   `picture.parse` reads a picture's lines (`Line`), from the top down,
   and `generating.picture_rows` makes each a row, with its line as its
   source and its turning open (`generating.generate`).
2. The library's steps up to the routing, below, and the checks of the
   taps and ports (`validating`); `generating.orientations` lists the ways
   to turn the transistor rows whose turnings are open, those that join
   nets in the fewest places first, and `generating.twin_nets` pairs lost
   nets as twins.
3. For each way, until one routes: the library's routing steps
   (`routing.segments`, `place_columns`, `channel_extents`), with the
   generator's choices of crossings, the columns' order and each
   channel's track order (`generating.order_tracks`), which fails if a
   channel's straps can't be ordered (`validating.check_straps`).

`draw` validates a plan (`validating`: the rows, then the twins, crossings
and ports, then the columns, then the channels, each stage checked before
the next runs) and lays it out in stages, each in a module of this
package, which pass plain data on to the next; validation runs the first
four as far as placing the columns, and `draw` continues from there:

1. `mirroring`: from the plan's rows and the schematic's devices,
   `mirror_map` maps each mirrored device and each net to its image, if it
   has exactly one.
2. `planning`: from the plan's rows and the images, `plan` makes the
   rows (`MosRow`, `TapRow`), bottom up, with their finger groups turned
   to share diffusion, which way the plan turns them, and their taps'
   kinds; `lost_nets` finds the nets of mirrored rows without an image.
3. `building`: `build_mos` draws each transistor row (`mos.Row`, its
   shapes and terminals) in its own coordinates, centred on x = 0 with its
   sources and drains up, and `mos.tap_row` the tap rows (`upright`);
   `facing` turns those whose sources and drains face down.
4. `routing`: `resolve` decides, from the nets' images and the plan, where
   each terminal's strap goes, the nets it splits at the axis, the
   columns' x, placed in the plan's order, and each channel's tracks on
   indices, packed in the plan's order (`channels`), with the plan's
   crossings, each above its channel's other tracks (`crossing`): the
   `Routes`. It is `place`, whose steps validation runs, then `routed`,
   which `draw` runs.
5. `stacking`: `native_offsets` gives each turned row its y, as near the
   row below as the channel between them (`drawing.stack`) and the rules
   between their shapes allow; once the rows are placed,
   `implants_and_wells` draws their implants and wells.
6. `wiring`: once the rows and the channels' tracks have their y, `wires`
   draws the routes: straps, tracks, crossings and columns.

`drawing` runs the stages, validates the plan (`validating`) before
anything is drawn and checks the taps' distances (`taps`) once the rows
are placed, puts the ports' pins on their columns, describes the rows as
drawn, and gives it all as `DrawnRows`. `dimensions` has the routing's
dimensions (`Dimensions`), from the PDK's rules, which most stages use.
`checking` has the rows' own rules (`native_problems`), which validation
checks first. No module of the library imports one of a later stage
(`channels` and `crossing` are `routing`'s; `dimensions`, `taps` and
`checking` belong to no stage), and none imports the generator's
(`picture`, `generating`); `validating` uses the library's stages up to
routing, and `drawing` uses it.

The package is two Bazel libraries, so that the automatic routing can be
deleted without touching placement. `:placement` holds what native rows
(`native`, which `Layout.place_rows` draws with), routing pictures,
authored routing, `techniques`, `pinning` and `abutment` need: `plan`,
`checking`, `mirroring`, `planning`, `building`, `stacking`, `taps`,
`dimensions` and `native`. `:rows` holds the rest, the routing and the
generator, with this module, and depends on `:placement`, which imports
nothing of it.

The module `plan` is the format of a plan (plan.proto, and its Python
types), and the items that blocks write. It has the package's errors,
`RowsError` among them, so that the format imports no other module of the
package, not even `picture`, the tests' input; every module may import it.
The description that `drawing` makes for people (`DrawnRows.description`,
which `Layout.describe()` shows) isn't a plan: it lists the rows as drawn,
each channel's tracks index by index from the top.

Throughout, lengths are integer nm, on the PDK's grid, and the axis of a
symmetric layout is x = 0. The stages number rows from the bottom up, the
reverse of the items' order; channel i is below row i, so that channel 0
is below the bottom row, and channel len(rows) is above the top row, where
nets cross the axis unless their plan says otherwise. A plan lists rows
and channels from the top, as items do: its channel k is the stages'
channel len(rows) - k.
Each module's docstring says what it relies on and what it guarantees.
"""

from __future__ import annotations

from ic.ledare.layout.rows.drawing import DrawnRows, draw
from ic.ledare.layout.rows.generating import complete, generate, picture_rows
from ic.ledare.layout.rows.mirroring import images
from ic.ledare.layout.rows.picture import Line, parse
from ic.ledare.layout.rows.plan import (
    Group,
    Item,
    PartialRow,
    Plan,
    PlanError,
    Problem,
    Row,
    RowsError,
    Stack,
    cell_of,
    group,
    rows_of,
    stack,
)
from ic.ledare.layout.rows.validating import validate

__all__ = [
    "DrawnRows",
    "Group",
    "Item",
    "Line",
    "PartialRow",
    "Plan",
    "PlanError",
    "Problem",
    "Row",
    "RowsError",
    "Stack",
    "cell_of",
    "complete",
    "draw",
    "generate",
    "group",
    "images",
    "parse",
    "picture_rows",
    "rows_of",
    "stack",
    "validate",
]
