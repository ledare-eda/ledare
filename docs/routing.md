# Explicit routing constructions

> **`Design`, the Python API that this page describes, is deleted**
> ([proposals/procedural_layouts.md](proposals/procedural_layouts.md), step 8):
> a construction in code is a procedural layout, a Starlark script that writes
> the same graph with the same words
> ([procedural_layouts.md](procedural_layouts.md)), and `ledare.layout.routing`
> exports the lowering and `MatchedNets` alone. The pictures' expansion keeps
> the builder, private to the pictures' package, until the pictures go. What
> this page says of the lowering holds for every client; its account of `Design`
> stays until that proposal's step 9, which moves the rest into a guide to the
> lowering.

`ledare.layout.routing` describes chosen routing on already placed native
terminals. A block or an agent chooses topology, metal layers, local spatial
orders and counterpart relationships in Python. Ledare then sizes and places
that construction using the PDK rules and checks the modeled clearances. Depend
on `//ledare/layout/routing` in Bazel.

A routing picture states such a construction as a drawing, which expands into
these calls: see [pictures.md](pictures.md).

`Layout.place_rows` supplies native placement of transistors, resistors and
capacitors for authored routing, and `Layout.place_frames` frames of such rows
side by side, alongside placed passive terminals and other explicit metal
windows. Device geometry, taps, wells and guard rings belong to the surrounding
layout construction.

## Authoring and lowering

Here is a dogleg between two placed M1 terminals. `pins` maps source identities
to net-labelled `Shape` windows; `objects` maps obstacle names to records
(`Object`) of their fixed `Rect` bounds, each standing for every layer unless it
gives layers of its own, and with the space of its own that some keep on a layer
(a capacitor row's bound). `objects_of(native)` gives the native rows' as
records, with the row, the role and the net of each. These windows and obstacles
come from the actual placed geometry, not estimated coordinates. `layout`
already contains the devices and their native metal.

```python
from ledare.layout.routing import Design, Leg, lower

d = Design("signal")
a = d.pin("a", source="R0.a")
b = d.pin("b", source="R1.a")
left = d.obstacle("R0")
right = d.obstacle("R1")
spine = Leg("spine", "up")
route = d.path(
    "link", a, b, layer="m1",
    legs=[Leg("leave", "right"), spine, Leg("enter", "right")],
)
d.order("channel", "left_to_right", [left, route.segment(spine), right])
d.export("link_port", "link", route.segments[0])
routing = d.finish()
drawn = lower(layout.snapshot(), routing.graph(), pins, objects)
layout.apply(drawn.routed)
```

`lower` is a pure function: it reads a snapshot of the layout
(`layout.snapshot()`) and draws nothing into it, returning what it drew, which
the caller applies (`layout.apply(drawn.routed)`). It is the lowering's caller's
side (`routing/lowered.py`): it builds the lowering's requests, plain values,
from the snapshot, and the lowering, the program `lower`, reads them alone. A
caller that tries lowerings discards those it doesn't apply; `apply` refuses a
result once anything is drawn or stated in the layout after its snapshot.

The terminals must be on the same schematic net (`link` here), which must be a
module port if exported. `export` also accepts a terminal: its placed window is
then the port's pin, and it needs no wire of its own. `layout.finish()` still
checks the completed cell; normal DRC, LVS, matching and the block's
specification still apply. The `segment_cases.py` fixtures and
`lowered_graphs_test.py` exercise such graphs, kept in textproto, on both
supported PDKs, including an exact comparison with the explicit graph's cell.

The authoring objects are typed Python references. Every constructor has an
explicit name for inspection and errors. Passing a reference from another
builder, reusing a name for a different object, or supplying an incomplete
transform attachment map raises `LayoutError`; so does lowering a node, a
segment or an object named `existing geometry`, the lowering's own name for the
shapes drawn before the routing that no object holds. Names do not replace
object references in layout Python. Source names bind to placed geometry at the
lowering boundary.

A `wire` is one directed straight segment on a selected layer. A `junction` is a
named point on one layer. A `via` explicitly chooses its bottom and top layers;
`at=` attaches it to a named terminal or junction. A `path` retains named legs
and expands to wires and junctions. Layer changes still require vias. Choosing a
leg by its Python object, as above, avoids an index edit when another leg is
inserted.

A `boundary` is a point at an edge of the cell,
`d.boundary("top", layer="m3", side="top")`, which one wire on its layer runs to
(`up` to a top boundary, `left` to a left one). Lowering ends that wire where
the cell's bounding box ends on that side: beyond every shape drawn so far,
wells included, and the rest of the routing, or as far as the wire's minimum
area needs. It proves the wire clear of the others over its whole length, and
`finish` refuses a cell that something drawn after the lowering extends past it.
Exported, it is a pin that reaches the edge where the schematic says a parent
joins the port (`out("y", edge="top")`). A routing picture draws one as an arrow
at a run's end ([pictures.md](pictures.md#pins-at-the-cells-edge)). Where the
cell abuts its neighbours on that side (`layout.abut(side, ...)`, see
[layout.md](layout.md#cells-that-abut-their-neighbours)), everything else keeps
its margin from the edge (half its layer's spacing, or more for a shape that
needs more space), so that a neighbour's shapes keep the spacing across it; a
wire that a boundary ends there must be exported, or take a rail on to the edge,
as nothing else meets a neighbour's.

A wire is its layer's least width unless `width=` makes it wider (the lowering
refuses a narrower one):
`d.wire("w", start, end, layer="m1", direction="left", width=380)`; a net's
wires from `m2` up are made wider together by a width of the net
(`Design.width`, see [Wire widths](#wire-widths)). A wire that starts at the
least width may receive GF180MCU's G13 finishing width after all the cell's
routes and direct shapes are drawn. The finishing pass adds metal only on free
edges; it does not move the wire or its pin.
`least_widths(nets=..., layers=..., why=...)` keeps a named scope at the least
when the circuit needs it. At a route-end cut, the same pass adds the PDK's end
pad when it fits, filling the notch that it would leave beside more of the
wire's net; a block can state `no_end_pads(nets=..., layers=..., why=...)`, or
`no_notch_fill(...)` for the pads that need a fill, for a justified exception.
The lowering keeps each such pad's room at the vias that it draws, on the metals
above the first, as it keeps a pad's, so that the pass finds it there;
`no_end_pads` releases the room too, and a lowering that can't keep one names
the `no_end_pads` that would release it, with the via; with `at`, the statement
names the vias whose cuts alone go without, by their routing names, and a via's
mirror images must go without on the same metals. The pass also grows a cut's
metal past its least enclosure, except over a pin of its net, and lengthens a
gate's end cap, where room allows; `least_enclosures(...)` and
`least_end_caps(...)` keep the least. On such a PDK the lowering draws two nets'
shapes at Ledare's relaxed space too, in its orders and its proof;
`least_spaces(...)` lets the pairs it covers stand at the least. A PDK without
G13's descriptor figure draws its old widths. A wire marked `continues=True`
continues a tap row's rail, whose pin its start is, beyond the rail's end and
along it, left or right, as a picture takes a rail on to the cell's edge:
`d.wire("rail", end, edge, layer="m1", direction="left", continues=True)`. The
lowering puts the pin at the rail's end on the wire's side, in its middle, and
draws the wire as tall as the rail; what else touches the rail joins the wire
through it, without a separation of its own. A wire marked so may also start
where one that continues the rail ends, at a via there, and go on the same way:
the rail taken on past a landing, to another or to the cell's edge. It refuses
the mark on another terminal, across the rail, back the other way or on another
layer. Nothing but the mark makes a wire continue a rail, whatever its width. A
via at a pin of a rail, whose pad on the rail's layer the pin's window holds
within the rail, or at the end of a wire that continues one, whose metal covers
that pad, needs no space on that layer from what else of its net touches the
rail: the pad is the rail's metal, so a landing may stand anywhere along the
rail, between the straps that join the row's contacts to it or over one.
`export(..., run=True)` makes the pin the whole straight run that the wire is
in, as the lowering draws it: a strap from the bottom edge to the top through
vias is one pin, not one per wire (the inverter's supplies are straps). An
exported wire that a boundary ends at the edge where the schematic joins its
port stands where the block's parameters state the port's pin
(`layout.pins_at`): the lowering puts the boundary there, in its own solve, and
a place that the other relations can't meet makes it infeasible. No other
coordinate is stated rather than solved.

A reaching junction, `d.junction("stub_end", layer="m2", reaching=True)`, is the
end of one wire at nothing, which only its counterparts under a correspondence
hold. Lowering leaves that wire out of the length objective and draws the
junction as near each counterpart as the other relations allow, along its wire:
for a mirror image across the axis, as near the axis as the order between it and
what faces it lets it. It refuses a reaching junction that ends more than one
wire or that no correspondence pairs. A correspondence's `free=("y",)` reflects
its pairs about a centre across the rows that is a variable of its own, the same
for all of them, rather than its `about` pins'. A routing picture draws a
reaching junction as a run's end at nothing
([pictures.md](pictures.md#ends-at-nothing)), whose image must hold it.

`bundle` names an ordered set of native contacts. `access` chooses a vertical
escape side and landing layer. `collect` gathers a bundle onto a horizontal
track, optionally choosing a contact or adjacent-contact gap for a raised spine.
Its `side` is one escape side for every contact, or one per contact in the
bundle's order (`side=("down", "up", "down")`): a track between two rows takes
contacts of both, from a bundle of both rows' contacts left to right, those of
the row above escaping down to it and those of the row below up.
`land(name, collector, top=...)` lands a column on a collector's track: a via
from the track's layer up to `top`, which the lowering keeps on the track's
line, at or between the x of its first and last contacts, wherever the column's
other relations put it. Its pad on the track's layer is the track's metal, so no
order ties it to the track's contacts, and unlike a spine it takes no contact. A
picture draws it `◆` ([pictures.md](pictures.md#labels), "Landings on a track").
Their native-clearance bounds remove some repetitive order statements; their
layers and access sides remain explicit. Bundle sources are supplied left to
right. Native access expects a fixed-x landing window covered by real same-net
metal; `native_ports.vertical_window` can derive that window from a native strap
and its supporting shapes. It does not obtain or place rows.

An access's landing, a collector's contacts' included, is a contact's via: the
lowering draws as many cuts between the native layer and the next as fit within
the shapes that its one cut lands on, where the solve put them, the rows' metal
and the via's pad and escape below, the segment that it joins and the via's pad
above, each cut the layer's space from every other cut drawn before the lowering
or by it (`cut_room::places`, by the rule by which the redundant cuts' check
reads room for a second cut, see [layout.md](layout.md#checks)). A gate's access
under a track that runs along a matched head on gf180mcuD, 0.46 um tall, holds
two or more; a track of the least width crossing a strap holds one, which stays
where it was, as does a cut that lands on no native metal. Two accesses of one
net on one head under one track share it, each filling its side of the line
halfway between them, whatever their order in the graph. The cuts add no metal,
so the orders and the proof are unchanged.

## Native transistor rows

Use the existing named row declarations, with explicit source/drain orientation:

```python
from ledare.layout.layout import row, tap

mirror = row("M2 M1 M2", name="mirror", sd="down")
ground = tap("vss", name="ground")
native = layout.place_rows(mirror, ground)  # gaps: auto
devices = native.row(mirror)
rail = native.row(ground).rail
assert rail is not None

d = Design("mirror")
drains = d.bundle(
    "drains", sources=devices.sources("iout", kind="sd"), layer="m1",
)
output = d.collect("output", drains, layer="m2", side="down")
ground_bound = d.obstacle(rail.obstacle)
device_bound = d.obstacle(devices.obstacle)
d.order("output_channel", "bottom_to_top", [ground_bound, output.spine, device_bound])
# Add the remaining connections and port exports before lowering:
# from ledare.layout.routing import lower, objects_of
# drawn = lower(layout.snapshot(), d.finish().graph(), native.pins,
#               objects_of(native))
# layout.apply(drawn.routed)
```

The [current-mirror block](../blocks/current_mirror/current_mirror.stk) uses
native rows and M1/M2 routing drawn from its stick diagram, without private
Layout access or automatic routing. Its
[qualification](../blocks/current_mirror/qualification/README.md) documents the
tested parameter points and their layout and electrical measurements. The
framework's [mirror specimens](../framework_tests/current_mirror_case.py), in
`framework_tests` with the other tests of Ledare that use real blocks, draw the
block's own layout and, over its schematic and placement, its diagram with an M3
collector, changed in memory, whose DRC/LVS and geometry golden they check on
both PDKs. The M3 variant does not extend the block's electrical qualification.

The OTA's picture added native bundles, collectors and partially reflected
groups, with its M3 trunk the output; its [stick diagram](../blocks/ota/ota.stk)
states them since its port, the layout of `ota` and `ota_fast`, each qualified
against its unchanged spec on both PDKs.

The [mirror bank](../blocks/mirror_bank/mirror_bank.stk) routed six native
transistor rows and four tap rails from its picture, whose symmetries related
the unit outputs' crossing by reflections and half turns; it is the first block
that draws from its [stick diagram](stick_format.md) instead, which states the
same. Its [qualification](../blocks/mirror_bank/qualification/README.md) gives
the parameter points swept through the full spec.

The [double-tail comparator](../blocks/double_tail/double_tail_layout.py) routes
two stages from its pictures: reflected supply and integrating-node trunks,
outer output trunks and an M4 feedback crossing. Its authored construction of
the same routing, the example of routes that depend on the parameters (a supply
via beyond a narrow rail on an M1 extension, feedback branches that approach the
gates from the axis side where their lane closes), is a procedural layout since
its port, the block `double_tail_procedural`'s script
([double_tail_procedural_layout.star](../blocks/double_tail/double_tail_procedural_layout.star),
[procedural_layouts.md](procedural_layouts.md)); its Python went with `Design`.
Its [qualification](../blocks/double_tail/qualification/README.md) gives both
layouts' results against the full spec on both PDKs.

The [preamplifier](../blocks/preamp/preamp.stk) routes its cross-coupled quad
from its stick diagram on gf180mcuD, written from the picture that drew it
before: each pair of nets that cross the axis on four tracks above the rows, the
outputs' next to the supply's rail, and the inputs' columns over the quad's
drains on their x. Its [README](../blocks/preamp/README.md#layout) gives its
results against the unchanged spec.

The [low-offset OTA](../blocks/ota/ota_low_offset_layout.py) routes its pair's
and its load's cross-coupled quads from a picture on both PDKs: `x`'s and
`out`'s drains on tracks across the axis, which a column each lands on, the
inputs crossing on four tracks above the pair, under an `m2` strip of `vss` that
keeps them from the well, and both quads kept clear (`clear`). Its
[README](../blocks/ota/README.md#layout-2) gives its results against the
unchanged spec.

The [folded cascode](../blocks/folded_cascode/folded_cascode_layout.py) routes
fifteen rows from one picture on gf180mcuD, its three pairs of nets that cross
the axis each crossing on four tracks in the channel where its contacts are, and
its supplies' straps as wide as their current asks (`width`). It is the largest
picture: its lowering takes a few seconds, and deriving its gaps, in 19
lowerings, about 10 s. Its [README](../blocks/folded_cascode/README.md#layout)
gives its results against the unchanged spec.

The voltage divider's authored construction on passive terminals is a procedural
layout since its port
([voltage_divider_procedural_layout.star](../blocks/voltage_divider/voltage_divider_procedural_layout.star),
[procedural_layouts.md](procedural_layouts.md)), which writes the graph that its
Python wrote, which went with `Design`. Both place the units and their tap in
the pictures' row of resistors (below;
[pictures.md](pictures.md#passive-terminals)), bind their pins to the row's
terminals (`chain.R0.a`, `chain.rail`) and lower on the row's pins and objects
(`native.pins`, `objects_of(native)`); on SKY130 straight M1 wires join them,
the last unit's ground end to the tap's rail among them, and its ports' pins are
on M1, the input's a terminal exported without a wire, of which a parent's
`connect` joins only those whose height holds its via's pad (the pictures' pins
are M3); on GF180MCU each head is left by two landings, a via each, and the
chain runs on M2, as the pictures run it there, whose limits at 125 C an M1 run
at its least width falls short of. It draws a chain of any length, where each
picture draws one, as the layout of a block of its own,
`voltage_divider_procedural`, and its variant
`voltage_divider_units2_2_procedural`. Its
[qualification](../blocks/voltage_divider/qualification/README.md) gives its
results when it was the divider's layout.

`place_rows` takes one flat list of rows, top to bottom. Each row and tap needs
a unique name (letters, digits and underscores); transistor rows must state
`sd`. The `|` axis of a mirrored row, diffusion sharing, finger splitting and
`dummies` work as layout.md's [Rows](layout.md#rows) says. The returned result
resolves a row through its original Python declaration, not an equal copy.
Contacts have stable names, real M1 landing windows, supporting rectangles and
escape directions; `.sources` selects bundle bindings in physical left-to-right
order. Tap rails are also named contacts. These bindings in `native.pins` are
**not exported module pins**. The author must connect and export every required
net.

A row of resistors, `resistors("R1 | R2", name="loads")` (from
`ledare.layout.layout`), stands among the rows that `place_rows` places, as a
row and a tap do. It draws the schematic's resistors that it names, left to
right, each once, as `Layout.resistors` draws matched resistors (one size, side
by side at the descriptor's strip space, merging each marker where its gap is
narrower than its layer's minimum space, each multiplier a strip, a substrate
tap below them whose `m1` rail is their body terminal), with those that
`flipped` names turned over, terminal b at the top:

```python
loads = resistors("R1 | R2", name="loads")
native = layout.place_rows(loads, row("M1 | M2", name="pair", sd="up"), tap("vss", name="vss"))
placed = native.row(loads)
r1a = placed.terminal("R1", "a")  # a NativeContact, kind "terminal"
rail = placed.rail                 # the tap's rail, the resistors' body
```

- It is centred on the axis, x = 0, the middle of its strips. With `|`, as in a
  row of transistors, the resistors at mirrored places are mirror images, of as
  many strips, and the row's halves are mirror images about the axis, which
  placement checks, so that the schematic's symmetric and mirrored pairs are
  drawn as a row of transistors draws them, which `place_rows` checks alike. As
  a resistor's ends are either way round in the circuit's symmetry, `flipped`
  turns each of a pair so that its terminals at mirrored places, the tops and
  the bottoms, are on nets that are each other's mirror images, where they have
  one, which `place_rows` checks too, saying which to turn over.
- Its contacts are its resistors' terminals, `"{row}.{device}.{a or b}"`, each a
  window of `m1` at the resistor's head, which placement draws at least as large
  as a via's pad either way, as a rail is, so that a via lands on it anywhere
  within it; and its `rail`, `"{row}.rail"`. Its bound, `row.<name>`, is the box
  of its conductors and cuts, its `object_layers` theirs.
- It stacks among the other rows, its gaps `auto` unless stated, by the rules
  between their shapes and its drawing's clearance (the largest space that its
  markers ask): every other row's shapes, its implant and its well among them,
  keep that from the drawing's box. It draws its own implants and markers, so
  the other rows' implants and wells end at it, reaching past their diffusion by
  their own enclosures there. Outside wells, as an NMOS row is, it ends a well
  for the rows' rules about wells and taps too: a PMOS row either side of it
  needs a well tap row on its own side, in its well, within the latch-up
  distance.
- It moves with the rows when a lowering places them again, wider
  (`native_rows`), as a passive placed with `Layout.resistors` can't.
  `NativeRows.strips` gives each resistor's strips, which `finish` counts.

A row of a capacitor, `capacitors("CC", name="cc", contacts="left")`, stands
among them likewise. It draws the schematic's MIM capacitor that it names, one,
as `Layout.capacitor` draws it, each multiplier a top plate on one bottom plate,
whose cuts stand on the `contacts` side of the top plates, which the row states,
"left" or "right", as a row of transistors states `sd`:

```python
cc = capacitors("CC", name="cc", contacts="left")
native = layout.place_rows(cc, resistors("RZ", name="rz"))
a = native.row(cc).terminal("CC", "a")  # over the top plates, kind "terminal"
```

- It is centred on the axis by its top plates, the middle of their span at x =
  0\. Its contacts are its terminals, `"cc.CC.a"` over the top plates and
  `"cc.CC.b"` over the bottom plate's cuts, windows of the metal above the
  bottom plate (`m4` on SKY130, `m5` on GF180MCU), as drawn; it has no rail.
  `NativeRows.plates` gives its top plates, which `finish` counts.
- It stacks among the rows as a row of resistors does, its drawing's clearance
  the capacitor rules' space between the bottom plate and other metal (1.2 µm):
  every other row's shapes keep that from its box. It draws no well, so it ends
  a well as a row of resistors does.
- Its bound, `row.<name>`, the box of its conductors and cuts, keeps other metal
  of the bottom plate's layer that space: `native.object_spaces` gives it, and
  an order against the bound keeps it on that layer (its record's `spaces`,
  which `objects_of` gives and pictures pass). The lowering's proof keeps
  unrelated metal from the plate itself; its own net's keeps the layer's space
  from it, unless the proof takes the two as one conductor (see
  [Lowering boundary and limits](#lowering-boundary-and-limits)). On the
  descriptor's no-straddle layers the bound instead carries zero space: shapes
  may abut the bound, and the proof requires disjointness from each top plate or
  enclosure of the whole plate.

A passive row needs no transistors. A frame of passive rows stands beside frames
of transistors (see [Frames side by side](#frames-side-by-side)).

A tap row's `m1` rail is the least that holds a via's pad either way, unless
`tap("vdd", name="mid", rail_width=nm)` states its requested height, from the
block's parameters for this PDK, for a rail that carries current, such as a
supply's that the rows' sources strap to: at least that least, and an even
number of grid steps, as a wire that continues the rail is centred on its
middle. Placement keeps the rows the space that the rail's `m1` needs from
theirs, wide metal's beyond the layer's wide width, and the lowering takes the
rail as it is drawn: a landing's pads within it, an array of cuts across its
height, and a wire that continues it as tall (`continues=True`). Where the
lowering widens the gaps, the rows placed again keep their rails' widths. A
matched net's enclosure rules may increase the requested height to keep its rows
of via cuts. Omit the width to use the PDK's derived minimum. The older
`place_rows(..., rail_widths={"mid": nm})` remains accepted for taps without
their own `rail_width`; giving both is an error.

`gaps` says how far apart neighbouring native row envelopes stand, top to
bottom. Normally every gap is `auto` (from `ledare.layout.layout`), which
omitting `gaps` means too: as near as the rules let the rows be, and as far
apart as the routing needs, which the lowering derives. `at_least(n)` is
likewise, from n nm; a number of nm is pinned, for a gap that something other
than the routing sets, such as a parent's pins:

```python
native = layout.place_rows(
    tap("vdd", name="vdd"),
    row("M3 | M4", name="load", sd="up"),
    row("M1 M2 | M1 M2", name="quad1", sd="up"),
    gaps=[auto, at_least(1000)],
)
```

The placer increases each gap for PDK device, implant and well clearances and
snaps upward to the grid; it also checks tap reach and maximum body-contact
distance. Tap rails span the native diffusion width. Native rows keep their
usual horizontal origin and the bottom row its primitive vertical origin. The
lowering decides the gaps that the layout lets widen in its one solve, in three
passes (decisions/authored_routing.md, "The lowering decides every open choice
inside one solve, ..."): its single-cut pass finds the vias whose connections a
cut makes alone, every gap free, and proves nothing of what it would draw; its
decide pass solves their rooms, the gaps and the orders that a picture leaves
open under the objective ("The lowering's objective is lexicographic: ..."),
each transistor row within the latch-up distance of the tap rows that hold it
with every gap at its least, the one that holds it alone, or the two either side
that hold it together, at a step of its limit that the solve chooses where the
space to an n-well raises it (decisions/rows.md, "As a lowering spreads the
rows, ..."), and each row as low as it can be among the optima, from the bottom
up; and its draw pass draws once, every choice as decided, on the rows placed
again there, every row's order and x kept, the routing's pins and objects of a
row moved with it, and proves what it draws, as the decide pass does where it
draws, nothing being open. Those two passes are two requests: where the decide
pass moves the rows, the first returns its decision, `lower` places the rows
again on its snapshot, not in the layout (`Snapshot.widened`), as the rows'
placement is the caller's, and the drawing request draws on them. Applying its
result places them so in the layout. So a layout with derived gaps draws what
the same gaps, stated, draw. A lowering or a `draw` that fails leaves the layout
as it was given, as neither draws into it before one lowering succeeds; its
error describes the rows as given, each gap's "placed" and the obstacles'
coordinates. The rows are placed again, with their implants and wells, so read
them from `layout.native_rows` or `DrawnGraph.native` after the routing, and
draw nothing before it, which the layout refuses to leave behind; the lowering
refuses pins and objects of the rows as they stood before. Where no gaps fit, or
only gaps that the layout pins, the error says what can't hold whatever the
gaps, or which pinned gap needs more room, the least gaps at which the
constraints would hold, a diagnostic that places nothing
(`lower(..., widen=False)` leads with the conflict where the rows stand
instead); on pinned gaps, edit the routing or the gap, which the error gives
where more room would do (see
[When constraints contradict](#when-constraints-contradict)).

### Frames side by side

`place_rows` places one frame of rows, about one axis. `Layout.place_frames`
places frames side by side, left to right, each a `frame` of rows as
`place_rows` takes them (`frame` from `ledare.layout.layout`), as a two-stage
amplifier's stages and its compensation
(`ledare/layout/routing/pictures/frame_cases.py`):

```python
first = frame(
    "first",
    tap("vdd", name="power"),
    row("MP1", name="load", sd="up"),
    row("MN1", name="input", sd="down"),
    tap("vss", name="ground"),
)
second = frame("second", tap("vdd", name="power2"), ...)
compensation = frame(
    "compensation",
    capacitors("CC", name="cc", contacts="left"),
    resistors("RZ", name="rz", flipped=("RZ",)),
)
native = layout.place_frames(first, second, compensation, align="top")
```

- Each frame's rows are placed as `place_rows` places them, about an axis of the
  frame's own, with the frame's `gaps` between them (omitted, every gap `auto`).
  Rows' names are unique across the frames, as a picture names them.
- The frames are aligned at their top rows' tops (`align="top"`), their bottom
  rows' bottoms (`"bottom"`), or the middles of named rows' rails, one row of
  each frame, left to right, a tap row or a resistor row with its tap
  (`align=("ground", "rz")`), so that a run along one line joins them, which the
  layout states: none is the natural one. A resistor row's envelope holds its
  tap's implant, which reaches below its rail, so aligned at their bottoms its
  rail stands higher than a tap row's. The first frame stands where `place_rows`
  would put its rows, its axis at x = 0 and its bottom row's diffusion from y =
  0, from which `pins_at`'s places count.
- Each frame stands as near the frames before it as the rules between their
  shapes allow, as `side_by_side` places blocks (`spacing.clearance`, implants
  and wells among them; a passive row's drawing's clearance kept from its
  envelope, as rows above and below it keep it; n+ and p+ implants, which no
  rule spaces, never overlapping), but at least the gap stated from the one
  before, between their envelopes, the boxes of their rows'. `gaps` gives one
  between each two neighbouring frames, as `place_rows` takes a gap between
  rows: `auto`, as near as the rules allow, which the lowering widens to the
  room that the routing needs; `at_least(n)`, which it widens likewise, for a
  least that something other than the routing sets, such as a well's edge; or a
  number of nm, pinned. Omitted, as above, every gap is `auto`.
- `native.frames` gives each frame as placed: its offset across, its envelope
  and its extent (`NativeFrame`); `native.frame_gaps` the gaps between them as
  stated, `native.frames_free` which of them a lowering may widen,
  `native.align` how they are aligned and `native.aligned` the row of each frame
  that the alignment holds; and each row's `frame` its frame's name.
  `native.stated` holds each frame's gaps in turn, and `native.adjacent` each
  gap's two rows.
- The lowering decides the gaps that the layout lets widen, between a frame's
  rows and between frames, in its one solve
  ([decisions/authored_routing.md](decisions/authored_routing.md), "Frames side
  by side are placed in the one solve, ..."): each frame's aligned row level
  with the first frame's, as placed, the first frame's bottom row where it
  stands, and each two shapes of two frames that the rules between them keep
  apart apart across or up and down, at the heights that it gives the frames; a
  gap between frames at least its stated least and at least the required gap
  that those rules give there, and a pinned one the larger of the stated gap and
  the required gap, as `place_frames` places it. The frames' span, their height
  and then their width, is the objective's rows' span. `lower` then places every
  frame again on its snapshot where the solve put it, every row's x within its
  frame kept, a frame moving across as a whole, and the drawing request draws on
  them, the routing's pins and objects of its rows moved with them.
- `finish` checks each frame's rows on their own: their dummies, and the rows
  that a `clear` keeps clear, which are one frame's. The schematic's pairs are
  checked as `place_rows` checks them, each frame's rows mirrored about its own
  axis.

`native.objects` contains `row.<name>` active-region bounds,
`native.<contact-name>` supporting rectangles (including rails), and
`metal.<row-name>.<net>` per-net M1 bounding boxes. `.obstacle` on a row or
contact returns the corresponding name. `native.object_layers` gives each row's
bound the row's own layers, those that its shapes conduct on or join (its
diffusion, poly, contacts and metal, not its wells and implants); the other
objects stand for every layer. `objects_of(native)` gives them as the records
that `lower` takes (`Object`), each with its layers and spaces of its own, its
row, its role there (its bound, rail, box of one net's metal or contact's
support) and its net, which the lowering's tie-breaks read in place of the
names. A bounding box can contain empty space; native shapes in the Layout
remain the physical clearance obstacles. The result also exposes the native
shapes, actual row envelopes and finger/dummy accounting.

Placement checks devices, body topology and mirrored pairs (the rows' own rules,
`rows/checking.rs`, and the schematic's pairs, `rows/inputs.rs`) before any
shapes are added. Layout registers real and dummy fingers, keeps the rows'
description for errors, and checks promised dummy placement, port exports,
device counts and connectivity in `finish`. One cell gets one set of rows.
`Layout.state` takes statements of techniques on the native rows,
`shield(net, by=...)`, `clear(*rows)`, `spacing(a, b, times=k)`,
`width(nets, nm)` and `same_metal(*members, coverage=...)` from
`ledare.layout.layout`, which `finish` checks from the drawn cell; a routing
picture's `draw` states its own so (see [pictures.md](pictures.md#techniques)).
It refuses them, and states none, on rows that aren't placed, after `finish`,
for a shield that isn't a supply or ground port, a net shielded by two, a
spacing of a net that isn't the schematic's, or of a net from its own shield,
and the same metal over devices that aren't one of the schematic's matched
groups that asks for it.

## Orders and counterpart construction

An order list means adjacent entries have the selected coordinate relationship:
`[a, b, c]` means `a` before `b`, and `b` before `c`. It does not demand
physical adjacency, set routing priority, or choose layers. Orders may refer to
wires, points or fixed objects. Overlapping lists combine. Unrelated routes need
no global order if their separation follows from the supplied constraints; where
it doesn't, the lowering's solve completes an order between them (below, "The
lowering's choices and their statements").

An order separates every shape of one item from every shape of the next, by the
rules' space between their layers, or a grid where the rules give none, so that
each stays on its side. A placed object stands for every layer, and an order
keeps every shape the graph's largest space from it, unless its record
(`Object.layers`) gives it layers of its own: then it keeps shapes from it as
from shapes on those layers, and at least the space of its own on a layer that
its `spaces` give it, as a capacitor row's bound keeps other metal of its bottom
plate's layer the plate's space. A native row's bound stands for the row's own
layers, so an order keeps an item's `m1` `m1`'s space from the row, and its `m2`
and `m3` a grid: a column beside a row needn't keep `m3`'s space from diffusion
that `m3` never meets. With `layers=["m2"]` an order separates only their shapes
on the same one of those layers, and any of their shapes from a layerless object
such as a rail: where they face. The layer names may include cuts, for example
`layers=["via1"]`, to order the cuts while allowing their metal pads to overlap.
An item with no shape on the order's layers is refused, since the order would
separate nothing. Shapes the order no longer separates are still checked, and an
unproven separation is still an error.

A within holds an item within an object across x, which no order can, as an
order keeps two things apart: graph.py's
`Within(name, item, object, end, layers, label, points)`, which a client puts in
the graph's `withins` (no authoring call states one yet). Its item is a via or a
segment of the graph, whose own shapes it holds: a via's own pads and cuts, not
the squares of the wires' ends that meet it, and a segment's wire without its
ends' pads, those on `layers` where it names them. They stand between the
object's left and right edges, the object's as the rows place it, which moves
with its row and frame, and with `end="left"` or `"right"`, their outer edge on
that side flush with the object's, or less than a grid step inside it where the
grid doesn't reach the edge. A via's pads depend on its room for its cuts, which
the lowering chooses: the within holds the pads of the room that it takes, as it
draws them, off the grid too. With `points=True`, it holds the item's points
instead: a via's point, and a segment's two ends' points, each between the
edges, or inside an edge off the grid, so that its wire and its pads may stand
past them by up to half their width, whatever the widths; its item may then be a
junction too, whose point it holds, as a junction's shapes are those of the vias
and the wires' ends that stand at it. The lowering holds it in its solve, as it
holds an order, and the orders that it completes take it into account. It
refuses a within whose name is empty or another shares, that holds its item's
points at an end or on layers, whose item is a junction and that holds its
shapes, whose item is no via or segment of the graph, or by its points no via,
junction or segment, whose object is none of the request's, or, of its item's
shapes, whose item has no shape on its layers; a Python client meets a within by
its points at an end or on layers as it encodes the request, in the same words.
One that contradicts another relation, such as an order of its item beyond its
object, or an object narrower than its item, raises `ConstraintError`, whose
rows name the item and the object, and the within as their source
(`Row.source`); one that leaves two shapes no relation that keeps them apart,
such as a column held within a row whose metal of another net it must cross,
raises `Unproven`, naming the pair (decisions/authored_routing.md, "A column
written within a band's ends is held there by the IR's own relation, ...").

A spacing keeps two sets of nets further apart than the rules do:

```python
d.spacing("clock_apart", "clk", ("outp", "outn"), times=2)
```

On each metal from `m2` up, the shapes of a net of one set stay at least `times`
that layer's least spacing from those of a net of the other, edge to edge, along
x or along y; `times` is a whole number of at least 2. Every order between an
item of one set and an item of the other keeps that distance where their shapes
face on one layer, and the separation proof asks it of every pair of their
shapes on one layer of which the lowering draws one or both, against shapes
drawn before it too, so that two that no order relates get one in the solve
where an order can name them, and raise `Unproven` where none can, whose message
names the spacing. Pairs that were both drawn before the lowering are
`finish`'s. Shapes on different layers, and the rows' own metal, `m1` and below,
keep the rules' space. Lowering refuses a spacing whose name is empty, starts
with `$` or names another spacing too; one whose sets share a net or are empty;
one naming a net that neither the graph nor its pins nor what is drawn before it
has, such as a misspelling; one whose two sets have no shapes on one metal from
`m2` up, which it would keep nothing apart on; and one of a net from the shield
that the layout states for it (see below). The lowering keeps each spacing for
`finish`, which checks it in the drawn cell, placed blocks' metal included,
whether or not the rows are native, as it checks those that
`Layout.state(spacing(...))` takes (see [pictures.md](pictures.md#techniques)).

The same metal over a matched group's gates keeps everything that the lowering
draws off them:

```python
d.same_metal("pair_off", ("M1", "M2"), coverage="none")
```

The members are one of the schematic's matched groups that asks for the same
metal, and `coverage="none"` is how it holds: no shape that the lowering draws,
on a conductor that the matching test's same metal reads (`li`, the metals and a
MIM capacitor's top plate), of any net, stands over a member's gate, each of its
fingers' channels among the shapes drawn before the lowering
(`techniques.gates`). A shape that the differences keep off a gate already needs
nothing. For another, the lowering adds a choice, which the metric solve makes
as it chooses coordinates: a column that the differences hold across a row of
the members' gates stands beside them or between two where it fits; a track that
they hold along it, below or above them; any other shape on one side of each
gate. A choice is a disjunction of options, each differences
(`Constraints::one_of`): a binary for each option relaxes its rows where it is
0, and their sum is at least one. The binaries break no tie; the coordinates,
each minimised in the graph's order, decide them. Once solved, each choice is
the option that the point stands in (`Constraints::settle`), so the separation
proof asks about the point's sides, as for any order. Before the solve, an
option that the differences rule out is left out, and a choice left one option
takes it, in rounds, which rules out others'; a choice left none raises
`ConstraintError` with its options' rows, numbered, and the differences that
rule out each, through the options taken before it. Each choice is stated with
the options left as the rows stand, and `Constraints::freed` states it whole
again, for the room between the rows, where they move. A fill drawn after the
solve that stands over a gate raises a `LayoutError`. Lowering refuses a
statement whose name is empty, starts with `$` or names another one too, members
that the schematic doesn't group so, or a member with other than its fingers
drawn before it. It keeps the statement for `finish`, which checks the drawn
cell, the rows' own metal, what is drawn after the routing and placed blocks'
metal included (`techniques.covered_gates`).

With `coverage="equal"` the lowering places what crosses the members' gates for
each member's share of its gate area under each such conductor within 1 % of the
others':

```python
d.same_metal("tail_alike", ("MB3", "M0"), coverage="equal")
```

A shape of a fixed width whose overlap with a row of the gates in y the
differences fix, a column across the row or one that ends at a point in it, is
placed along x, from the gates' frame; one of a fixed height whose overlap with
each gate in x they fix, a track along the row, along y, from the row. Its area
over each member's gates is linear in where it stands between the points where
an edge of it meets an edge of a gate: which of those places it stands in is a
binary each, one of which holds, and how far into it a variable from 0 to the
place's width there (`$binary.<statement>.<shape>.<place>`, of `metric.BINARY`,
and `$past.<statement>.<shape>.<place>`), in which where it stands and the area
are linear; a row for each pair of members and conductor holds their shares.
`Constraints::transient` adds these rows and variables, which break no tie, the
tie-breaks fix once the shape's coordinate is fixed (`determined`), `settle`
drops and `freed` leaves out. What stands over the gates before the routing
counts as it stands; any other shape is kept off the gates, as with `"none"`.
Where the shares can't match, the solve's conflict names their rows, each whole,
its binaries as terms. The solve counts each shape's area alone, so after it the
lowering measures the union over each gate and raises a `LayoutError` where
shapes that overlap, or a fill drawn after the solve, leave the shares apart;
`finish` checks the drawn cell's shares (`techniques.unequal_metal`).

Directions are `left_to_right`, `bottom_to_top` and `top_to_bottom`. Missing
separations raise `Unproven`, an `UnspecifiedGeometry`, whose message names the
first pair's owners and layers and whose `lacks` lists every pair, each a
`Lack`. Where the first pair's objects are a pair whose every relation the
differences ruled out before the solve, the message gives each relation with the
rows that rule it out on all the layers that it names together, as a conflict's,
which add up to 0 >= their excess, in place of asking for an order: after "no
order can keep them apart: every relation contradicts the differences:" where
each relation names the two shapes' layer alone (or, of shapes on two layers,
every layer), as any order that would keep them apart holds as much; else after
"no relation keeps them apart on all the layers that it names together: each
contradicts the differences there:", ending with "An order of them on m2 alone
isn't ruled out: state one, ...", as an order of fewer layers holds less.
`Unproven.ruled_out` holds that pair (`RuledOut`) and each such lack is marked
(`Lack.ruled_out`). The rows name what to change: a wire that crosses another,
on the same layer, between ends that its pins fix, or a strap that crosses its
own net's via without joining it. Every lowering's discovery reports such pairs
too, of each pass that completes (`Found.candidates.ruled_out`), whether or not
the proof then holds them apart, as it may: it reads each pair of the two
objects' shapes and every row of the solve, where an order keeps the one from
all of the other's shapes on its layers and the differences are only some of the
rows. Contradictory coordinate constraints raise `ConstraintError` with the few
of them that contradict (see
[When constraints contradict](#when-constraints-contradict)). The caller can add
an order or edit the chosen path; lowering does not choose a detour. A fault of
the metric solver's or of the lowering's own raises a `Fault`, a `LayoutError`,
instead, which asks for no edit: a solve after the first, or a clearance query,
called infeasible, whose rows a point already found meets. A separation is
sought only on the sides on which the chosen coordinates keep the two shapes
apart, so that a wrong bound can't prove a clearance that the drawn shapes lack.
Failed modeled structure/separation checks emit no routing shapes.

`group` retains a local construction. `transform` derives a counterpart using
`mirror_x`, `mirror_y` or `half_turn`, an explicit native attachment map and an
explicit physical frame. For example, with existing terminals `a` and `b`:

```python
arm = d.path("arm", a, layer="m2", legs=[Leg("leave", "right")])
mate = d.half_turn("mate", arm, start=b)
mate_wire = mate.counterpart(arm.segments[0])
```

Here the terminal layers must be M2. The helper uses the midpoint of the two
native pin-window centers as its half-turn frame. The general `transform` takes
`about=(terminal_a, terminal_b)` explicitly. Reflection about x reverses the x
coordinate and preserves y; reflection about y does the converse. `transform`
and `half_turn` take `free`: the axes, of those that the transform reflects, on
which the pairs reflect about a centre where they stand, the same for all of
them, rather than about `about`'s pins, such as `free=("x",)` for a construction
that no two pins are centred on across x. An axis that the transform keeps is
refused. These are construction constraints, not declarations of electrical
matching. Only the selected group is transformed; the rest of the circuit can
remain asymmetric.

Ordinary Python helpers can return typed records of useful handles, without
becoming framework primitives. Paths, collectors and transformed groups retain
their structure in `Routing.definitions` until `graph()` expansion. `python()`
exports a constructor program for inspection/replay; it does not recover
original functions, loops or comments, and is not a promised persistent source
format.

### When constraints contradict

A `ConstraintError` from lowering lists constraints that can't all hold, each of
them needed: without any one of them, the rest can. Lowering adds no shapes. The
StrongARM's picture with one more reset finger on gf180mcuD gives:

```text
contradictory geometry constraints: these 4 can't all hold, as they add up to 0 >= 0.19 um:
  pair.M1.d.sd.2 (L22C11): native m1 pin window lower x: pair.M1.d.sd.2.x >= -5.1 um
  pair.M1.d.sd.collect.escape0 (L22C11): up alignment: pair.M1.d.sd.collect.via0.x = pair.M1.d.sd.2.x
  wire.A.latch+1-pair (L20C11): up alignment: via.A.latch+1.x = pair.M1.d.sd.collect.via0.x
  order.wire.A.pmos+1-latch+1.row.pmos: wire.A.pmos+1-latch+1 (L14C11) left of row.pmos (L12C23): via.A.latch+1.x <= -5.29 um
```

Each line is one constraint: why lowering added it, then what it states of the
coordinates, in um, where `p.x` and `p.y` are point `p`'s and the origin is 0.
The reasons are a terminal's window (`pin window lower x`), a wire's alignment
or positive length, a run's minimum area, a via at its point, an order between
two adjacent items (`order <name>: a left of b`, `below`, `above`, on its
layers; a picture's orders are labelled `order.<a>.<b>`, its spacings and widths
as their statements are written, `SpatialOrder.label`; where a spacing makes its
distance, `…, 0.56 um apart on m2 by spacing clock_apart`), a correspondence's
reflection or alignment, an access bound by native metal, a reaching end, or the
cell's edge. An equality, such as an alignment, is one constraint. They name
routing objects as the design does; from `draw`, each element of a picture also
gets its line and column, as in the picture's other messages, a contact the
place of the first element that takes it, and a collector's escape the place of
its collector. The lines read along the chain of coordinates that they relate,
from a bound.

The heading gives the sum that shows the contradiction: adding up the lines,
those with `<=` turned round and equalities taken either way, cancels every
coordinate and leaves 0 >= the amount by which they fail, here 0.19 um: the
contact's window starts 0.19 um right of where the order lets column A stand.
With a correspondence, a line may count more than once (`2 x`). A conflict that
the grid alone causes, such as a free centre between two points an odd number of
grid steps apart, says that it could hold off the grid and has no sum; one that
holds only beyond the box that the solver's coordinates stand in, ±2^31 grid
units, lists the box's bound among its lines, in its sum. It is found only where
other constraints pin the points down: where two points an odd number of grid
steps apart about a free centre aren't fixed, the metric solve's first solve
runs out of time instead ("metric solve did not finish"). To resolve a conflict,
change one of its constraints: an order (in a picture, where an element is
drawn), a path, a row gap or a size.

Lowering finds a conflict at no cost where only differences contradict, as a
cycle of them; where a correspondence takes part, the metric solve narrows its
rows within its own budget (see
[Lowering boundary and limits](#lowering-boundary-and-limits)). Where the budget
runs out first, the heading says so and lists the rows it has narrowed them to,
of which some may not be needed.

On native rows (`Layout.place_rows`), a conflict that relates coordinates across
the rows (y) ends with the room between the rows that the constraints need
(`ConstraintError.room`): the least gaps at which they all hold, every row's
order and x kept. The preamplifier's picture, before its port to a stick
diagram, on the gaps that were found for it by trial, pinned (0, 1060, 1210, 790
and 1060 nm), but for its quad's rows 1100 nm apart:

```text
More room between the rows would let them all hold, at the least quad1 to quad2 1205 nm (placed 1100): Layout.place_rows's gaps=[160, 1060, 1205, 790, 1060] nm, top to bottom.
```

The conflict above it is short by 0.055 um, but other constraints need more. The
gaps are each from a row's envelope to the next one's, as placed, the rules'
where they ask for more than the gap stated (160 nm between the supply's tap and
the loads, for a 0), so that `place_rows` given them places the rows there; each
that widens is given with what it is placed at. They are the constraints solved
again with the rows' offsets free: each gap at least as wide as placed, which
keeps the rows as far apart as the rules between them want, and each transistor
row within the latch-up distance of the tap rows that hold it, as every step of
its limit holds it, the one rule that keeps rows together; an access's bound by
native metal in its lane holds unless the relations prove its landing clear
wherever the rows move. Of the gaps that hold, the rows' span is the least, then
each row as low as it can be, from the bottom up. That is the least for the
relations that this lowering states before its choices, every via at one cut's
room, with, where frames stand side by side, the orders that the picture leaves
one relation, which the lowering finds whatever the gaps; it holds none of the
solve's choices, a via's second cut or an order's side, so the layout may need
more (decisions/authored_routing.md, "A lowering that can't hold on native rows
says what room between them it needs"). Where no gaps would let the constraints
hold, such as a via ordered beyond its own row's bound, the error says that more
room wouldn't, and which of them can't hold whatever the gaps, every row's order
and x kept, each that moves with a row from its row's offset
(`$row.tail >= pin.y + 0.315 um`); a conflict along the rows alone (x) says
nothing of them. Where the room can't be determined, as where the least gaps
that the solve finds hold only with some coordinate beyond half its box, which
nothing anchors, or where its solve is unanchored, the error says why and gives
no gaps. Where the layout pins some gaps and lets others widen (see
[Native transistor rows](#native-transistor-rows)), the room keeps the pinned
ones, and only where they must widen too, it says so of each: "tail to vss 445
nm (placed 160, pinned)".

Where frames stand side by side (`place_frames`), what moves with a row moves
across with its frame too, from its frame's offset (`$frame.<name>`), so the
room frees each frame's rows but its aligned row, its top row for frames aligned
at their tops, its bottom row for those aligned at their bottoms and the named
row for those aligned at named rows' rails, which so stay aligned, and each
frame but the first across, each gap between frames at least as placed, those
that the layout pins held where it lets others widen. Of the gaps that hold, the
frames' span is the least, then their width, then each row as near its aligned
row as it can be, then each frame as far left; a conflict along the rows (x)
gives a room too, as it may relate frames. Where a gap between frames that the
layout pins needs more room, the error says so, beside each frame's rows' gaps;
the fixtures' TOP with its gaps pinned at 2000 and 1000 nm, the second too
narrow for out's column beside the capacitor's plate:

```text
More room between the rows and the frames would let them all hold, at the least power to load 625 nm (placed 160), load to input 615 nm (placed 240), input to ground 625 nm (placed 160), power2 to source 655 nm (placed 160), source to driver 1865 nm (placed 240), driver to ground2 625 nm (placed 160) and frames second to compensation 1725 nm (placed 1630, pinned): Layout.place_frames's gaps=[2260, 1725] nm, left to right, and the frames' own, top to bottom: first's gaps=[625, 615, 625]; second's gaps=[655, 1865, 625]; compensation's gaps=[1200] nm.
```

Stated so (the rows' gaps may stay `auto`, which `draw` widens), or `auto`, from
which the lowering derives 2260 and 1725 nm, the frames hold the routing.
Finding the room is a request of its own, which builds the failed lowering's
constraints again and solves them, only once the error's message or its `room`
is asked for; where finding it fails, the message says so after the conflict:
`The room between the rows that they need couldn't be found:`, then the
failure's class and words, `LayoutError: ...` for a refusal of the request that
the room's builds or its solve meet, which more room wouldn't cure.

## Optional schematic assistance

`MatchedNets` is an opt-in query of the schematic, which the inspection reads
(below). It selects a net's counterpart from declared full circuit symmetry and
parasitic-symmetry scope. It does not choose a row, layer, escape side,
topology, order or physical transformation. A script's query is the procedural
layouts' host's `matched_nets`, which finds and checks the pair as it does
([procedural_layouts.md](procedural_layouts.md)).

```python
from ledare.layout.routing import MatchedNets

pair = MatchedNets.from_schematic(layout.schematic, "inp")
assert (pair.a, pair.b) == ("inp", "inn")
```

The query requires a flat schematic with a distinct counterpart. Partial
`Mirrored` relationships and hierarchy raise named errors; matching groups alone
do not identify a net pair. A `ParasiticSymmetry` declaration must cover the
whole module or directly select either net. Resistance-only intent is
sufficient. Capacitance-only intent must leave at least one nontrivial
comparison involving the pair after that declaration's exclusions; another
declaration may add a comparison back. The query's `capacitance` and
`resistance` flags explain selection, not achieved matching. It does not apply
electrical exceptions as geometry rules. Both `MatchedNets(block, net)` and
`from_schematic` validate. The public `layout.native_rows` accessor returns the
result of `place_rows`, or `None` for layouts that have not used that entry
point.

## Geometric inspection

Analysis tools can depend on `//ledare/layout/routing:inspection` and compare an
intent-selected pair in an explicitly chosen physical frame:

```python
from ledare.layout.routing.inspection import Frame, describe, inspect

report = inspect(
    layout.schematic, drawn, native,
    net="inp", frame=Frame("mirror_x", x_sum_nm=0, y_sum_nm=0),
    layers=("m1", "m2", "via1"), radius_nm=1000,
)
print(describe(report))
```

Here `drawn` is the `DrawnGraph` returned by `lower` and `native` is the
pre-routing `NativeRows` result. Other placed primitives can supply a sequence
of `(owner_name, Shape)` pairs instead. Inputs must describe the same flat
schematic and coordinate frame. Include all relevant native/environment
geometry; the inspector does not discover omitted metal or traverse a hierarchy.
It never changes the schematic, graph or cell. File writing belongs in the
analysis tool, not a block's layout generator.

`Frame` uses integer nm sums: reflection in x is `x' = x_sum_nm - x`, reflection
in y is analogous, and a half turn reflects both. The frame is the author's
choice. Route comparisons use exact rectangle unions, so overlapping via pads,
duplicated shapes and equivalent segment splits do not invent differences.
Nearby metal is clipped to the union of both routes' projected neighborhoods in
the first net's frame. Unmapped or unlabeled neighboring nets are reported
rather than assumed symmetric. Both selected nets must have geometry in the
requested layers; an empty selection is an error, not evidence of agreement.

The report is `ledare.routing.Inspection` in the package's `inspection.proto`.
It retains per-layer route/environment union areas, residual rectangles and
candidate owner names. Native rows get stable names from layer, net and
rectangle coordinates. Normalized runs retain all their constituent segment
aliases; these are possible contributors, not exact attribution of each residual
rectangle to one original segment. Output order is independent of input shape
enumeration.

The radius is viewing scope, not an electrical coupling cutoff. Equal routes can
have unequal surroundings, and equal geometry is not electrical qualification.
The report does not check matching groups, capacitance, resistance, device
stress or the block's spec; electrical exceptions remain the verifier's
responsibility.

A complete two-transistor example exercises explicit reflection, lowering and
inspection together, its graph kept in textproto
(`ledare/layout/routing/testdata/assisted_pair*.txtpb`), as `Design` wrote it
with its terminals selected explicitly or by `MatchedNets`' selection, which
went with `Design`; built from either net of each pair, it passes DRC/LVS on
both PDKs. Generate its GDS and textproto reports with the pinned Bazel version:

```sh
timeout 180s bazelisk run //ledare/layout/routing:inspection_example -- \
  --pdk=gf180mcuD --out="$PWD/scratch/inspection_example"
timeout 180s bazelisk run //ledare/layout:render -- \
  --pdk=gf180mcuD --gds="$PWD/scratch/inspection_example/layout.gds" \
  --out="$PWD/scratch/inspection_example/layout.png"
```

Use `--pdk=sky130A` for the other PDK. This is a framework specimen, not a newly
qualified block.

## Wire widths

A width draws the segments of nets on each metal from `m2` up wider than their
layers' least, for a path that carries current:

```python
d.width("supplies", ("vdd", "vvdd"), 1500)
d.width("output", "out", 900, layers=("m2", "m3"))
```

It is a stated choice, which the lowering draws and never makes: every segment
of a named net on `m2` or above, or on the metals that `layers=` names, is `nm`
wide, exactly, and `finish` checks the drawn cell (`techniques.narrow_wires`) as
it checks a spacing. Segments on `m1`, a contact's escapes and straps in its
lane, keep their least, and so do a net's segments on a metal that `layers=`
leaves out. Where segments of a stated width meet at a via, each cut of the via
between two layers whose segments there all have stated widths, or whose only
metal is the via's own pad on a layer that the width sizes, is the largest array
of cuts whose pads fit in the square of the narrowest of them (`primitives.via`
with `regions`), less the enclosures; a tap row's rail that the via lands on, or
the track that a landing stands on, bounds it across. An array as long both ways
as a cut's `array_cuts` keeps its cuts the cut's `array_space_nm` apart
(GF180MCU's V\*.2b, 0.36 um in a 4 x 4 array or more). Where the cuts of several
vias, together, would be such an array under its space, as the PDK's decks read
cuts within a reach of each other (`array_reach_nm`, 0.40 um on gf180mcuD) as
one, from an extent (`array_extent_nm`), as two landings' arrays on neighbouring
rails or four small landings in a square, the lowering keeps them apart, the
vias that can make one selected in the lowering's discovery problem, and so it
keeps a via apart from the cuts drawn before the routing, a child's or an
earlier lowering's, that it could make one with; a field or a stagger of single
cuts is outside the rule, and the lowering refuses any drawn array under its
space that the rule didn't hold, naming its vias (decisions/authored_routing.md,
"Where the lowering's cuts make a cluster that the PDK's decks would read as an
array ..."). A via that a segment of its layer's least width meets there, such
as a contact's escape, has no array at that layer: the rows' metal sets it, as
many cuts as fit within it and the segment that the via joins (see
[Authoring and lowering](#authoring-and-lowering)). Nor has a cut to a metal
that `layers=` leaves out, the via's own pad there one cut's, as the net stays
narrow there. A via that no segment of a stated width meets has no array, as
before widths, so a width changes no other via.

The metric solve is unchanged: a width is a fixed size of its segments'
footprints, which the orders and the separation proof keep apart as any other.
An order keeps the layer's wide-metal space from a segment at least the layer's
wide width (`LayoutRules`' `wide_width_nm`, 3.005 um on sky130A, 10.005 um on
gf180mcuD), as its length is free, and the proof measures the shapes as drawn.
Where the wider wires need more room between native rows, the lowering's solve
widens the gaps that are `auto` or `at_least` as far as they need, and `lower`
places the rows again there, as for any construction; where a gap is pinned, or
no gaps would do, the constraints contradict, and the conflict's lines say what
the widths make of their items: a segment's width
(`wire.mid.A-B 1.5 um wide by width supplies`), a via at the end of one
(`at the end of a wire 1.5 um wide by ...`) or its arrays' pads
(`its cuts arrays, its pads up to 1.5 um across by ...`), and, where widths are
stated, how tall a rail is (`native.mid.rail 0.33 um tall`, and a landing's pin
window `in a rail 0.33 um tall`), as a rail's height is native placement's.

The lowering refuses a width without a unique name, of no net, of a net that
nothing in the graph, its pins or what is drawn before it has, of a net that
another width sizes too, an odd number of grid steps (a segment is centred on
its points), under a layer's least width where it sizes a segment there, against
a segment's own `width=`, one that sizes no segment, one of a net that the
layout states another width or on other layers (`Layout.state(width(...))`),
and, naming the statement, its nets and the layer, a layer in `layers=` that is
`m1` (its wires are the contacts', and a rail's height is its tap's
`rail_width`), a cut or no metal of the PDK. `Design.width` refuses `layers=`
that names no layer, an empty collection, which would read as the default,
included. A layer that it names on which a net has no segment in one lowering
may be drawn by another lowering of the cell, or hold only its vias' pads, so
`finish` checks that the whole cell has metal of each net on each, a wire or a
pad, and a wire of it on one of them, as a net whose pads there no sized wire
meets is one that the width sizes nothing of. A routing picture states one as
`width(nets, nm)` or `width(nets, nm, layers=...)` (see
[pictures.md](pictures.md#techniques)).

## Single cuts

Every connection is two cuts at least by default, as the redundant cuts' check
holds it (decisions/verification.md, "The redundant cuts hold every connection
to two cuts ..."): the lowering makes room for a second cut at every via that
would otherwise make a connection alone, solving the graph once with single cuts
to find them, then choosing each one's room in its one solve, two cuts side by
side along x or along y or one cut, its group alike, under the objective's terms
(decisions/authored_routing.md, "The lowering's objective is lexicographic:
...", and "The lowering makes room for a second cut at every via ..."); and the
rows' gate heads hold two contacts or mcons (decisions/rows.md, "A gate's head
holds two cuts at least, ...").

Where a crossing lifts at opposite ends of mirrored tracks, its two vias take
their rooms together, as do the lifts on the tracks' metal at all four ends: a
room taken at one end alone could otherwise change their overlap with the
crossing's pads differently on the two nets. This couples cut choices, leaving
the crossing's points where the construction places them.

A block states a via's room where its specs need another than the solve's:
`two_cuts(at, along="x")` (or `"y"`) gives the vias `at` two cuts' room along
that axis, naming a group's vias together, mirror images and a crossing's
coupled vias, along one axis, as `single_cuts` names them for one cut. The
layout reports each room as the solve took it, its vias and its way
(`Layout.lowered_choices`, "The lowering's choices and their statements"), which
a block that pins its cuts states back (`routing.pins.pinning`).
`cut_choices("heuristic")` makes the solve smaller, each group choosing between
one cut and two along one axis, by the heuristic's rule
(decisions/authored_routing.md, "The lowering's objective is lexicographic:
...", the line ends), which may keep more single cuts; `"auto"`, the default,
chooses along either axis. Both are the layout's statements (`Layout.state`),
made before its routing is lowered, a picture's as an authored construction's.

A block states the nets whose connections keep one cut, with a reason, where
space or a spec forbids the second, in its parameters, each variant its own on
each PDK (decisions/blocks.md, "A block's parameters state the nets whose
connections keep single cuts, ..."). Its parameters message has one repeated
field of `ledare.SingleCuts`, `single_cuts`, marked `(ledare.variant) = true`,
and its parameter file states them:

```textproto
single_cuts {
  nets: ["inn", "inp"]
  why: "..."
}
```

The block also pins each resulting net and cut layer, with its exact finding
count and a reason, in its BUILD's `guideline_declines` under `redundant_cuts`.
The parameter chooses the routing technique; the BUILD accepts the guideline
shortfall for sign-off review.

The layout generator states them before the layout draws, as code that draws a
layout itself states them:

```python
layout.state(single_cuts(("inn", "inp"), why="..."))
```

A picture writes the same in its techniques (see
[pictures.md](pictures.md#techniques)). The lowering doesn't make room on those
nets, the rows' heads on them hold one cut, and the redundant cuts' check takes
their single cuts as shortfalls that the block accepts, which the sign-off table
rates Not OK, naming each net and cut layer with how many single cuts it has and
the reason. A statement may come before `place_rows` or after it: after it, the
layout places the rows again where they stood, their heads on the stated nets
one cut, so state it before drawing anything but the rows. A net in two
statements is refused, and so are a net that isn't the schematic's, an empty
reason, and a net whose image under the schematic's symmetry isn't stated too,
so that the images stay alike; a refused statement states none of its nets.

Where a net keeps one cut at a few vias alone, a statement names them, `at`, so
that every other connection of the net holds two:

```textproto
single_cuts {
  nets: ["f1", "f2"]
  at: [
    "sink1.f1.sd.access.5.via",
    "sink1.f2.sd.access.2.via",
    "via.E.sink1+3",
    "via.Z.sink1+3"
  ]
  why: "they stand between native pins that the rows fix"
}
```

This names a via1 and a via2 of each net, f2's the mirror images of f1's, which
the lowering requires named together.

In code it is `single_cuts(("f1", "f2"), at=(...), why="...")`. It names the
vias by the names that the routing objects have, which errors, explain and the
lowering's report of the vias that it kept at one cut (`Layout._cuts_kept`)
give: a picture's as
[How elements are named](pictures.md#how-elements-are-named) gives them,
`via.E.sink1+3`, an access's `sink1.f1.sd.access.5.via`, and authored routing's
by its own. The lowering doesn't try a second cut at the named vias, and makes
room at every other via of the nets as it does by default; the rows' heads on
the nets hold two; and the check accepts exactly the single cuts that the named
vias drew, which the lowering records in the cell (`Cell.named_cuts`), and holds
any other on the nets. The sign-off table names each via with the reason,
"Accepts `f1: via1` (1, at `sink1.f1.sd.access.5.via`), `f1: via2` (1, at
`via.E.sink1+3`), ...: they stand between native pins that the rows fix".
Several statements of vias may name one net, each with its own reason. Refused,
each with its cause: a net stated whole and by its vias; a via named twice; by
the lowering, a name of its routing that isn't a via, a via that isn't on the
statement's nets, and a via whose mirror image, as the lowering takes them
alike, isn't named too; by `finish`, a name that no lowering's routing has, and
any name on a layout that lowers no routing, drawn directly; and a statement of
vias made after a lowering.

A name holds while the routing keeps it, and an edit of a picture can move it
onto another element: one that inserts a column between a via and the column
that it is named after renames the via from `N+3` to `N+4`, and `N+3` then names
what stood at `N+2`. Where that is no routing object, `finish`, and so the
block's layout, refuses the statement; where it is a wire, a via of another net,
or a via whose mirror image isn't named, the lowering refuses it. Where it is
another via of the statement's nets, nothing refuses it: that via isn't tried,
and keeps one cut, even where it could take two, accepted under a reason that
isn't its own; the via that was meant is tried, and the check holds its single
cut, if it keeps one, naming the cut, not the name. The picture edit tool
(`routing/pictures:edit`), which refuses an edit that changes what the picture
says, doesn't see a block's `at`: after an edit, read the names that the
parameters state against the picture. That is the cost of naming; a column or a
line named in the picture keeps its vias' names through more edits (pictures.md,
"How elements are named"). The rows' contacts are no routing objects: a net
whose contacts in the rows keep one cut, between diffusion and m1, is stated
whole.

Direct drawing draws one cut, as its author asks: `Layout.via`, `Layout.route`
and `Layout.connect` take `cuts=2` for two side by side (and `along=`, the axis
that they stand along), and the check holds what they draw like any cut
(decisions/layout_library.md, "Direct drawing draws one cut unless it asks for
more, ...").

## The lowering's choices and their statements

The lowering draws, of the layouts that the IR and the block's statements allow,
the best by one objective: the fewest connections by one cut, then the fewest
line ends at the vias' rooms, then the least span of the rows, then the least
wire length, then the least reach of the cell's bounded edges, then the fewest
choices other than their preferred options, then the graph's order, each term
defined in decisions/authored_routing.md ("The lowering's objective is
lexicographic: ..."). It models no spec. Where a block's specs need another
choice than the objective's, the block states it, and where a change to the
lowering moves a block's layout and hurts its specs, the block's source is
edited to state the choice, not the lowering (decisions/authored_routing.md,
"The lowering's input, the IR and the statements, and its definition of
optimality are a stable contract ...", "The lowering's objective is
lexicographic: ..."). An intent that the schematic states is input too: a
matched group that asks for no unrelated conductors has other nets' routing kept
off its gates.

Every kind of open choice, its default under the objective and the statements
that pin it. Every discrete choice can be stated exactly: a via's room for its
cuts and its axis, an order, a pad's side, a gap's mode; a via's group follows
from the IR by a fixed rule, which a statement of its room takes it out of.
Coordinates are the solve's to derive under the objective, bounded by statements
(`spacing`, `width`, `least_spaces`, `at_least`, `same_metal`, the keep-off),
and never stated as values; a pinned gap and a stated width are dimensions of
the placement and of a wire, not coordinates. A via's room for its cuts, one for
the via across its stack, is what is chosen and stated; the cuts drawn are a
realization after the solve, as many as its shapes then hold, which may be more
(at a room of two, today, those two: decisions/authored_routing.md says why),
and the objective counts the connections that the vias' rooms make by one cut,
never the realization's cuts. Every connection that the drawn layout makes by
one cut, among those that hold a cut that the lowering draws, is one that it
counted, but those at vias whose one cut's room a statement gives
(`single_cuts`); the connections that the snapshot already holds, as a directly
drawn cut's, are the sign-off's redundant cuts check's. Which choices are open
is the IR's: pinning a whole choice at the value that the solve chose (a group's
room, for all the group's vias that no other statement names, an order, a pad's
side or a gap) keeps every other choice as it was, while `single_cuts` naming
part of a group, `cut_choices("heuristic")` and the waiver of a keep-off change
the problem.

| Kind | Default | Statements |
| -- | -- | -- |
| A gap between native rows | as narrow as the routing and the statements let it, wider where that holds a second cut | `place_rows`'s gaps: `auto`, `at_least(n)`, or nm, pinned; `alike((upper, lower), ..., why=...)` holds gaps equal, each named by its two rows, as a picture's `draw` states those that its declarations keep each other's images, which the sign-off table lists |
| A gap between frames, or between a frame's rows | as for rows; between frames, at least the stated least and at least the required gap that the rules between the two frames' shapes give at the heights that the solve gives them, each two shapes that they keep apart apart across or up and down, a choice of the solve's; pinned, the larger of the stated gap and the required gap | `place_frames(gaps=...)`, `frame(..., gaps=...)`, the same |
| A via's room for its cuts, and its axis, one for the via across its stack | room for two cuts wherever it fits, along either axis; where the PDK asks for end pads at its cuts, along the line that it lands on (the line ends); else along its wires where both fit alike | `single_cuts(nets, at=..., why=...)` and `parameters_single_cuts` give one cut's room, the realization drawing as many cuts as its shapes then hold; `two_cuts(at, along=...)`; `cut_choices("heuristic")`, which narrows each group to one cut or two along the axis of decisions/authored_routing.md's rule ("The lowering's objective is lexicographic: ...", the line ends): the line that it lands on where the PDK asks for end pads, else its wires', else x |
| Which vias choose together | a fixed rule on the IR: the vias that a correspondence pairs, a crossing's two vias, the lifts at its ends by their layers, and an access's landing with the vias on its track, groups that share a via being one; a via whose room a statement gives leaves its groups | none configures a group: a statement names a via's mirror images with it, and two cuts name a whole group along one axis |
| Whether cuts of different vias form an array | a rule, not a choice, where the cuts form a cluster that the decks would read as an array with a space under the array's, with the cuts drawn before the routing too, which the cluster rule selects in the discovery problem, and the drawn cuts' check refuses one that it didn't hold (decisions/authored_routing.md, "Where the lowering's cuts make a cluster ..."): two of its vias that each keep the array's space among their own cuts stand that space apart, one array at its space; any other two a grid step past the reach; separate vias are never repacked into one array. Elsewhere, as two tight two-cut vias alone, under the cluster's least count of cuts, nothing applies | none |
| A larger pad's side of a shape that it comes near | the objective's, among the sides that the differences leave, in the draw pass | `side(via, other, relation, layer=..., shape=...)`: the via's pads on the layer and the item's shape, apart by the space that the choice keeps; of an object's, or the existing geometry's, several shapes drawn before the routing on the layer and the layers that the rules keep a space from it, `shape` names one by its place among them from 0, row by row (by the native rows that draw them, in the layout's order, frame by frame and each frame's from the top, and then those that no row draws) and within each by their rectangles' left edges, then their bottom and right edges, their layers and the request's order, an order that no offsets of the rows and the frames change (a row's own shapes move with it, a guard ring's pieces that the placement draws again for a row keep their left, bottom and right edges, and the ring's contacts, whose count changes, are on no layer that a via's pads keep a space from), and a routed item's shapes are held each (decisions/authored_routing.md, "A pad's side is stated by `side`, ...") |
| The order of two items that the graph leaves out, a picture's or authored routing's | any relation that keeps them apart, by the IR's rule, none preferred: by line first, by line the earlier of the two in the graph's order above the later first, left to right the earlier left of the later first, where all else ties | `order(first, second, relation)`; authored code `Design.order` |
| Where a shape stands by a matched group's gates under the same metal | a coordinate, the objective's within its bounds | bounded by `same_metal(*members, coverage=...)` and the keep-off, never stated as a value |
| Other nets' routing off a group's gates | kept off where the group asks for no unrelated conductors, within the rule's 1 % of a member's gate area | `allow_unrelated_conductors(*members, why=...)`, the group's keep-off waived, with its reason |
| Other keep-outs | none | `same_metal(..., coverage="none")`, `clear(*rows)`, `shield(net, by=...)`, `spacing(a, b, times=...)` |
| Spaces between nets | Ledare's relaxed space | `least_spaces(nets, layers=..., why=...)`, `spacing(a, b, times=...)` |
| Wire widths | the least | `width(nets, nm, layers=...)` |
| Coordinates | the objective's within their bounds | none as values: the IR states no coordinate, and statements bound them |

The orders that a graph leaves out, a picture's expansion or authored routing,
are completed in the solve by the IR's rule, of which neither states anything
(decisions/authored_routing.md, "A picture's layout completes its orders in the
lowering's solve, ..."): where two objects need an order, the solve takes any
relation that keeps them apart, either left of the other or either below the
other, wherever the picture draws them, preferring none: where all else ties, by
line first, by line the earlier of the two in the graph's order above the later
first, left to right the earlier left of the later first, each choice held alike
with its images under the graph's correspondences. An order names objects, so
none keeps a shape drawn before the routing that no placed object holds from
another: the proof lacks such a pair (`Unproven`). Such an order keeps apart the
two objects' own shapes, a wire's but not its ends' pads, which the proof checks
on their own; of a straight run of several wires, the run's, named along it by
its wire that faces the other object. A block that means a relation that the
picture leaves open, as where its specs need one, states it with
`order(first, second, relation)`, a picture statement and the layout's, its
relation `"left of"`, `"right of"`, `"below"` or `"above"`, on `layers=` where
it names them, as authored routing does with `Design.order`, which the solve
holds at that side among the orders that the graph leaves open, found as if it
weren't stated, or on its own, on its layers, where the differences leave the
pair none of the completion's relations, which keep the two apart on every layer
that they share; the first request fails on it, naming it among the constraints
that can't all hold, only where it can't hold. A larger pad's side of a shape
that it comes near is `side`'s, as an order holds more than the pad and the
shape (decisions/authored_routing.md, "A pad's side is stated by `side`, ...").
The layout reports the orders that the solve took, every stated one that it held
among them, as `order` would state them, each open or forced and stated or not
(`Layout.lowered_choices`, `OrderTaken`); one that pins an order that the solve
took holds what that order holds.

A drawing reports the value that it took of each room, order, pad's side and
gap, keyed by the graph's and the rows' names (`DrawnGraph.choices`,
`Routed.choices`, lowering.proto's `Choices`), and the layout keeps each
lowering's report, in the order lowered (`Layout.lowered_choices`), so that a
client pins one by the statement of its kind. Stated back so, the report draws
the same shapes (requests_test's `StatedBackTest`, and the derived-gaps tests of
the picture fixtures and of the blocks' layouts), each choice then reported as
stated, or, a side, not reported, as a stated side leaves its pads no side to
choose:

| Reported | Its key and its value | The statement that pins it | Exact |
| -- | -- | -- | -- |
| A room (`RoomTaken`) | its choice's name (`CutChoice.name`), the groups in the graph's order and then each via whose one cut a statement gives, of each choice that draws a via; the vias that it draws, each once, in the choice's order, a via that two of a drawing request's choices name in the later's room, which the drawing draws it by, each with its net and the cuts of its stack that a connection has alone at it; the way taken, `"x"`, `"y"` or `"one"`; what narrowed its ways before the solve, by how many of the three its options take: `"auto"` every way, `"heuristic"` two, `"stated"` one, as a statement narrows it and as a drawing request's decision may offer it with no statement; the group that its vias form without statements (`free`); and whether the first request's statements give it, naming each of its vias (`two_cuts`, `single_cuts`' `at`), its mode aside (`stated`) | `two_cuts(at=its vias, along=its way)`; at one cut, `single_cuts(its vias' nets, at=its vias, why=...)`, of each room that no statement gave | Two cuts, yes. One cut: the shapes are the same, but each via is then a choice of its own, of the group that it forms without the statement, and its connections are the block's, which the cell's records of single cuts, the objective's count of connections by one cut and the sign-off's rating of them change. A room of the heuristic mode: only with `cut_choices("heuristic")` kept, or every room pinned. A room whose group a statement of single cuts split, its `free` another name than its own: only while that statement stays |
| An order (`OrderTaken`) | as `order` states it, its two items, its relation and its layers the completion's own, in the drawing's order of its orders; `open` where its pair was among the completion's candidates of two or more relations (`Candidates.pairs`), of the last pass that completed the orders, though the differences may leave the solve one of them; `stated` where a statement of an order gives it, its pair, its side and its layers alike, however it is spelt | `order(first, second, relation, layers=...)`, of each open order that no statement gave | Yes |
| A pad's side (`SideTaken`) | its via, its pads' layer, the item that owns the shape that a pad comes near: a node or a segment of the graph's, a straight run of several segments by its first, a native object that holds the shapes drawn before the routing, or `"existing geometry"` for those that none holds; and the shape, by its place among the item's shapes drawn before the routing there, row by row and then by their rectangles' left, bottom and right edges, as `side` names it, the same in the first request and in the drawing request, however the rows' placement draws a guard ring's pieces again, where the item holds several, else None; each key once, of the pads whose side the draw pass's solve chose among two or more, in the graph's order of the pads and the shapes; and the side, `"left of"`, `"right of"`, `"below"` or `"above"`, the via that the item, the first of the four that every pad of the via on the layer stands on of the key's shape, or of a routed item's every shape there, which a statement of it holds apart; where an item's shapes on several layers leave no side in common, the side that the solve held of the key's first pad and shape | `side(via, other, relation, layer=layer, shape=shape)`, of each side reported | Yes: the statement holds each of the via's pads on the layer apart from the shape, or each of a routed item's shapes, by the space that the choice keeps, in the decide and the draw passes and the builds of a room, in place of the choice |
| A gap between rows (`GapTaken`) | its upper row's and its lower row's names and their frame's, `""` where one frame is placed, each frame's in turn, top to bottom; its nm, from the lower row's envelope's top to the upper's bottom where the drawing stands them, a drawing request's rows as its caller placed them again; and the gap as the first request's rows state it between the same two rows, open where it is `at_least`, pinned where they stand the rows where they state none; refused where the drawing stands two rows neighbours in a frame where its first request doesn't, whose gap no statement gives | `place_rows`' or a frame's `gaps`, the gap pinned at its nm | Yes |
| A gap between frames (`FrameGapTaken`) | its left frame's and its right frame's names, left to right; its nm, from the left frame's envelope's right edge to the right one's left edge; and the gap as the first request's rows state it | `place_frames(gaps=...)`, the gap pinned at its nm | Yes: the drawn gap is at least the required gap, which a pinned gap's larger of the two keeps |

Neither a gap's names nor an order key the report, which may hold two alike, as
a room's gaps' names may (`RowGap`); a room's key is its choice's name, and a
side's its via, its layer and its item. The way of each via's cuts, by via, is
its room's (`Choices.ways`).

`routing.pins.pinning(choices, why=...)` gives the statements of a report by
this table (`Pins`, its fields the report's): each room that no statement gave
(`RoomTaken.stated`), in the report's order, a statement of its own, at one cut
for the reason `why`; each open order that no statement gave; each side, `side`,
which the report gives only where the solve chose it; and each gap pinned at its
nm, each frame's by the frame's name, `""` where `place_rows` places one frame,
as `place_rows`, `frame` and `place_frames` take them. A room or an order that a
statement gave is the layout's own, which it states already; a room of one way
that none gave, as a drawing request's decision may offer, is pinned as any
other, as its mode counts options alone. Read from a layout drawn with its
choices open, they go into the layout's source: the statements of rooms, orders
and sides (`Pins.statements`) to `Layout.state` before the routing is lowered,
every lowering's before the first, and the gaps to the rows' placement. The
lowering states none of them itself.

A matched group that asks for no unrelated conductors (GF180MCU's MP.10) has
other nets' routing kept off its members' gates, all of a member's crossings
within 1 % of its gate area together. Where a block's construction can't keep it
so, it states `allow_unrelated_conductors(*members, why=...)`, naming the group
by all its members, with its reason: the lowering then keeps nothing off those
gates, the matching test still measures the group, and the sign-off table lists
the reason with it (decisions/authored_routing.md, "The lowering keeps other
nets' routing off the gates of a matched group that asks for no unrelated
conductors ...").

## Lowering boundary and limits

The input graph has explicit connectivity, layers, directions, orders, withins
and point correspondence. Lowering binds named terminals and objects to placed
geometry. Coordinates are integer grid values. Difference constraints handle
ordinary orders and withins, and a problem of them alone is solved exactly, past
the metric's box too, without a solver: the least wire length, by the least-cost
flow of its dual, and among its optima each coordinate as low as it can be,
which is what the metric's tie-breaks below give (decisions/authored_routing.md,
"The lowering's objective is lexicographic: ..."). Reflected correspondence,
boundaries and the same metal's choices use a bounded integer metric solve.
Among its optima, it pulls in each edge that a boundary reaches as far as it
goes, then breaks the remaining ties by minimising each variable in turn: the
cell's edges and the reaching junctions' pulls first, then the coordinates in
the graph's order, the order in which the design adds its objects, which for a
picture is kind by kind, each in reading order; a choice's binaries break no
tie, as the coordinates decide them. So renaming an object moves nothing;
reordering the code that adds them may. Metric compaction and its tie-breaks may
choose dimensions, but clearance proofs query the original constraints, with
each choice's option that the point stands in (`Constraints::settle`), rather
than treating a chosen optimum as an author order. The metric solver, CP-SAT on
one worker with presolve but without its dual reductions, behind a native
boundary (`routing/lowering/cpsat.h`), runs a solve's levels in one call, each
solve after the first from the point before it, within 10 of its deterministic
units and 100,000 conflicts a solve and 110 units a metric's solves in all, a
build's limits, which only a tool that a designer runs raises ("Lowering a
request"), and its point is checked with exact integer arithmetic before Ledare
accepts geometry. Every metric solve and query ranges over a box: coordinates
stand within ±2^31 grid units, so every drawing that it solves lies in it, and a
clearance's minimum is over it, which bounds every drawing whatever its sign.
Where nothing else bounds it, it is near the box's edge, which fails the
clearance; where the box binds a variable through another, it may be anywhere,
and still bounds every drawing. A solve whose ties or objective end beyond half
the box is `Unanchored`. A separation proof is sought only in a pass that draws,
and there only on the sides on which the chosen coordinates keep the two shapes
apart, where a sound proof holds too. The single-cut pass draws nothing and
proves nothing, so a work limit in a minimum, or the decks' 32 bits at a shape
where it would stand it, is no failure of a lowering's, and the pass that draws
meets one of the request's own values, as a layer's least width past the decks'
32 bits; a room's request proves nothing either. Narrowing an infeasible solve's
rows to a conflict shares the budget, and checks the sum that a conflict without
binaries reports in exact arithmetic. A solve that meets a limit raises
`metric.WorkLimit`, an `OutOfBudget` where the limit is the budget, which holds
what spent the work: the pass whose metric met it (`pass_`, `"single_cut"`,
`"decide"`, `"draw"` or `"room"`), the level or the query whose solve met a
solve's limit (`what`), the limit at its value (`limit`, `failures.Limit`) and
what each kind of the metric's calls of CP-SAT spent, the work that the metric
carried in from those before it among it (`spent`, `failures.Spent`: solves,
clearance queries, points within half the box and conflicts' narrowings, each
with its calls and units). Where the pass's solve or its proof met it, it holds
too what the pass left its solve to choose (`open_`, `failures.OpenChoices`,
None where something else met it, as a room's search of its gaps), by the
graph's names: the choices of vias' cuts that the solve keeps more than one
option of, and how many are heuristic; each pair whose order the solve chooses,
by its two items, with how many relations it had, in the graph's order, and the
pairs grouped by the IR's kinds of their items, either way round (a node's kind,
`"segment"`, or an object's role, `"bound"`, `"rail"`, `"metal"`, `"support"`,
`"object"` for one of no row), the most pairs first; the gaps between rows and
between frames that the solve widens; and the choices of its own: the pads'
sides, the frame clearances (two frames' shapes' sides and a pinned gap's larger
of the stated gap and the rules'), the places by a matched group's gates (a side
of a gate kept off, or a place over the gates under equal coverage) and the
latch-up step choices, which several rows may share. Its words say the same, the
three largest groups of pairs and the others' count, and what to state, as the
current DAC's diagram with every track freed (`stick_draw_report --free='*'`)
says on gf180mcuD: "the decide pass's metric solve of the wire length reached
its work limit, 10 of CP-SAT's deterministic units (its 1 solve spent 15.03 of
them): it proves nothing of the layouts that the routing states; the pass left
open 213 order choices (160 between a via and a segment, 20 between two
segments, 16 between a via and a row's metal and 17 between other items), 81
choices of vias' cuts, 15 gaps between rows, 848 pads' sides of shapes and 8
places by matched groups' gates: state an order between two items, a via's cuts
or a gap in nm".

Straight-run normalization permits collinear splits, branches and intermediate
vias without independently enforcing minimum area on every syntactic segment. A
run meets its layer's minimum area with the pads at its ends, which are one
conductor with its wire: its ends are at least as far apart as the union of the
wire and those pads needs, so two vias that one run joins stand closer than a
wire of that area alone would, their pads overlapping (a column's via beside the
access it lands on, `•━•` in a picture, 0.14 µm off the contact on gf180mcuD
rather than 0.24). Named segments and intermediate points remain inspectable.
Joint fills close the small same-net notches found so far, between an access's
pad and its native bar, between two shapes of one net that the separation proof
takes as one conductor (two via pads on one run, or either side of the axis over
what joins them between, less tall), and between a via pad on a run that leaves
a native pin and the native metal that holds the pin, and between an access's
pad and other native metal of its net that it faces across its lane, each only
where the gap is under the spacing, while preserving the chosen construction,
and none narrower across the gap than the layer's least width. The proof holds a
routed shape the layer's space from every shape of its net that it doesn't take
as one conductor, drawn before the routing too: a shape drawn before joins the
pins whose terminals lie on its native piece (the shapes of its net and layer
that touch it, in turn) and what of the routing, a fill aside, stands at them on
its layer (`native_joints`); an access's landing pad and escape are joined to
every piece of their net on the landing's layer, so a fill there may join on
that layer pieces that the graph joins only through another layer, one net's, as
the fill between an access's pad and other native metal of its net does. A
routed cut keeps the cut layer's space from every cut drawn before the routing.
Where the two are one, the lowering fills a notch between them as between two
routed shapes; where they aren't, the completion relates them as it relates two
nets' shapes, where an object holds the shape drawn before. The proof holds a
fill apart from what it doesn't take as one with it, another net's shapes and
those of its own net that it isn't joined to, and a lack of its proof names the
objects whose shapes it joins, so that `draw` can order them. Where two shapes
that it takes as one conductor face each other across a gap under the space that
nothing fills, as a fill would be narrower than the layer's least width or the
gap is beside a fill, which isn't filled in turn, the proof lacks the two where
the solve put them, so that an order can part them. `Layout.finish` names a gap
under a conductor's least space between two shapes of one net that face each
other, which nothing fills, of native metal and direct drawing too. `DrawnGraph`
reports points, named emitted shapes, normalized run membership and
native-access bounds for inspection, and the objective's levels at what it drew
and its passes' CP-SAT work ("Lowering a request").

This is conservative modeled clearance, not a complete DRC engine. The proof
also keeps edges on the descriptor's `no_straddle` layers out from under a
capacitor's top plate, including on its own nets: a route is disjoint from a
plate, or encloses the whole plate. Coincident edges and abutment are allowed,
without a capm.10 margin. A capacitor row's bound stands for those layers, so
orders against it can give a route room outside. As with the bottom plate's
space, a missing proof fails; the lowering chooses no detour. Arbitrary polygon
unions, one conductor's wide metal's space, general hierarchy, automatic layer
selection, topology search and placement of grouped or composed row stacks
remain outside this interface. Terminal windows and fixed-object bounds must
describe the actual placed geometry. Inspect the finished cell and run the
normal verification flow. A geometrically reflected route can still have unequal
surroundings and parasitics.

Golden tests pin the transferred physical specimens. Review intentional geometry
changes using the existing
[golden workflow](layout.md#changing-what-layout-code-draws), including
`//ledare/layout/routing:geometry_golden_test -- --dump=...` and `--update`.
`//framework_tests:current_mirror_golden_test` also pins the current mirror's M3
variant on both PDKs. They detect changes; they do not promise identical layouts
across all future PDK and framework changes.

## Lowering a request

The lowering is a program: `lower` reads a request and writes its result, each a
binary protobuf file of `routing/lowering/lowering.proto`:

```sh
bazel run //ledare/layout/routing/lowering:lower -- request.binpb result.binpb
```

Its paths are relative to where `bazel run` was invoked, and `-` reads stdin or
writes stdout; `--trace=<dir>` writes each request's trace there
(`trace.proto`). It is the lowering's interface for every caller, the layout's
own process among them, which runs it as a process of its own on each request,
the request on stdin and the result on stdout (`routing.lowered`), and raises a
failure of the class that the lowering raised.

Its solves are held to a build's limits (decisions/authored_routing.md, "Budget
the metric solve's work in CP-SAT's deterministic time and its conflicts, ..."),
10 of CP-SAT's deterministic units and 100,000 conflicts a solve and 110 units a
metric's solves in all, unless its flags give others: `--work-limit=<units>`,
`--conflict-limit=<n>` and `--budget=<units>`, each as `--name value` too, a
limit left out a build's. A work limit or a budget is a positive, finite double,
and a conflict limit a whole number from 1 to 2^63 - 1; anything else is a wrong
command line (exit 2). A value is told from an option as argparse tells them:
`--work-limit -1` reads `-1` as the limit, and refuses it, as `--work-limit=-1`
does, where `--work-limit -1e3` lacks its value. A limit below a build's is
taken too. Only a tool that a designer runs gives them, never a build, and the
build enforces it: `routing.lowered` gives the program no flag, its functions
taking no limits, and the one module that does, `routing.tool_limits`
(`apply_lowering(..., limits=...)`), is a Bazel target that only framework_tests
may depend on. The search for a better track order's draw takes them as
`stick_draw_report --limits=<work>,<conflicts>,<budget>`. A request
(`LoweringRequest`) is one of the four that the entries take:

- `first`, a first request (`Request`, `passes::first`): the PDK's descriptor,
  the schematic's module and its ports' edges, the statements, the placed
  geometry and the native rows, the graph, the pins and the objects;
- `drawing`, a drawing request (`Drawing`, `passes::drawing`): a first request
  that decided, its decision, and the rows placed again where the decision puts
  them;
- `room`, a failed lowering's room (`RoomRequest`, `passes::room_of`): the
  failed first request, its conflict, and the orders and the crossings that it
  found;
- `needed_room`, the room that a first request needs (`passes::needed_room`).

Its result (`Result`) is what the entry returned, or the failure that it raised,
and the limits that it was solved at (`limits`), which every result names, so
that a tool's is never taken for a build's, and which the caller's side gives on
what it draws (`DrawnGraph.limits`) and on a failure that it raises
(`routing.lowered.limits_of`); a failure that met a limit names it at its value:

- `drawn`, what a first request or a drawing request drew, with its objective's
  levels at what it drew (`Objective`), each as decisions/authored_routing.md
  defines it ("The lowering's objective is lexicographic: ..."): the connections
  by one cut, but at the vias that statements of single cuts name, the line
  ends, the rows' span in height and, of frames side by side, in width, each
  unset without them, the wire length, the bounded edges' reach and the choices
  other than their preferred options; the CP-SAT work of its passes (`Work`),
  each pass in the order that it ran, a drawing request's first request's before
  its own, each kind of call of the native solver with how many and their
  deterministic units, and its units in all, the passes' added in their order;
  and each open choice's value that it took, its rooms', its orders', its sides'
  and its gaps', by the graph's and the rows' names (`Choices`; "The lowering's
  choices and their statements"). The caller's side gives them on what it draws
  (`DrawnGraph.objective`, `DrawnGraph.work`, `DrawnGraph.choices`, and
  `Routed.choices` with what it applies, which the layout keeps, one a lowering,
  `Layout.lowered_choices`), the work outside its equality, as a lowering with
  its choices stated spends otherwise and draws the same; and what each pass's
  discovery found names that pass (`Found.pass`);
- `decision`, where a first request's solve moves the native rows, which its
  caller places there before it asks for the drawing: the gaps, and the offsets
  of the rows and the frames that the solve placed, each by its row's or its
  frame's name (`row_offsets`, `frame_offsets`), which the drawing request holds
  the rows placed again to, and the work of its two passes, which the drawing
  reports before its own;
- `room`, or `no_room` where the rows aren't native or no room answers the
  conflict, as where a conflict stops the room's builds;
- `failure` (`Failure`): a conflict, an unanchored coordinate, values that the
  solver's box decides, an unproven separation or a work limit, each by its
  fields; a refusal of the request, geometry that it leaves undetermined or a
  fault of the solver's or the lowering's own (`Fault`), each by its text and
  kind; or a cell's or the PDK descriptor's error of the request's values.

Its exit status is numbered as the solver's kernel numbers its own:

- 0: it wrote the result, a failure among them, a fault that the lowering
  recognises (`Fault`) too. A request refusal includes a width that names a
  layer when the descriptor has no metals, a drawing request's chosen order of
  other than two items, where the draw pass holds it, as its report states each
  order that it took by two items (`OrderTaken`), a row's coefficient whose
  final sum for a variable passes 64 bits, a drawing's objective's level or a
  gap that it reports past the 64 bits in which its message holds it, the gap
  where the first request stands its rows too where it states none, which it
  reports pinned there, a drawing request's gap between two rows that its first
  request doesn't stand neighbours in a frame, and native rows that the solve
  can't hold where it moves them, which placement never gives: two rows or two
  frames of one name, as
  `row same comes twice, where the solve moves each row by its name`, or a frame
  whose rows don't stand together, as
  `frame left's rows left and low stand apart, row right of frame right between them, ...`;
  a frame's list whose first or last row isn't its top or bottom one, where the
  cell's top or bottom edge moves with that row and the solve can move it apart
  from the frame's own, which the alignment's rows can't be, as
  `frame left's rows begin with right, where the first row in frame left is left: ...`;
  rows of two frames where no frames stand, where a pass optimizes the rows'
  span or a room's solve frees them as one stack, as
  `rows upper and lower are in frames 'left' and 'right', where no frames stand: ...`;
  and, where a pass optimizes the span, one frame alone, as
  `frame left is the only frame, where frames side by side are two or more; ...`
  (decisions/authored_routing.md, "What of the native rows' names and frames the
  solve can't hold ..."); a drawing that moves no row draws them all, and a room
  takes a frame alone. An objective's term of a variable that the metric doesn't
  hold, which no request should give, is a `Fault` that names it, not a panic. A
  room's request, `room` or `needed_room`, goes on only past a conflict of the
  constraints that it builds and solves, and past what the room's solve answers:
  gaps that it can't determine, a room with `undetermined`, and an access's lane
  that native metal blocks with the rows free, a room with no gaps. Any other
  failure, a refusal of the request among them, is its result, in its words and
  at its kind, never `no_room` (decisions/authored_routing.md, "A room's search
  and its builds go on only past a conflict of the constraints, ..."). It proves
  nothing, so it never meets a check that only a drawing's proof makes, as the
  decks' 32 bits ("A clearance proof is sought only where ...");
- 1: the request is malformed: its bytes don't decode, its kind is unset, or its
  conversion refuses it, which stderr names by its field. A request that breaks
  the messages' own rules is malformed before the lowering sees it: a graph that
  repeats a spacing's name is refused as
  `request.graph: graph.spacings: the name 'apart' repeats, ...`, which a
  layout's lowering raises as a `LayoutError` in those words
  (lowered_graphs_test's case), and so for each name that the lowering asks to
  be unique: the nodes' and segments' together, the correspondences', the native
  accesses', the widths', the same metals' and the withins' (lowered_test's
  cases). A layout's lowering refuses too, as a `LayoutError` in the message's
  words, a graph's record that its message can't hold, a word that its enum
  doesn't hold, as it encodes the request: a same metal's coverage "half" is
  refused as `coverage 'half': not one of none, equal`, and so a segment's
  direction, a boundary's or a native access's side, an order's direction, a
  pin's native area, a correspondence's transform or free axis and a within's
  end outside their words, an object's role outside its words, a pin shape's
  source that is none of cell.proto's and a pair or a landing of other than two
  names; and, in any value of a first request's, a drawing request's or a room's
  but the statements', a whole number past the 64 bits in which its message
  holds it, but a conflict's factors, or a str that doesn't encode to UTF-8, in
  words that name the field and its bound (proposals/done/lowering_in_rust.md,
  step 10b, lists each);
- 2: its command line is wrong;
- 3: a bug, a panic, whose message names the failed invariant on stderr, and it
  wrote no result; so too where its result holds what no message may, a
  conflict's factor of more than the 4,300 digits that the result's decoding
  takes, which stderr says. A layout's lowering raises it as
  `routing.lowered.ProgramError`, as it does a signal that ends the program,
  such as an abort of the solver's;
- 4: it couldn't read the request or write the result.

It writes a result whole or not at all: to a file beside the result's, which
replaces it once closed, so that a write that fails leaves the last result.

To read a request or a result as text, decode it with protoc, given the
repository's root and protobuf's own protos:

```sh
bazel run @protobuf//:protoc -- --proto_path="$PWD" \
  --proto_path="$(bazel info output_base)/external/protobuf+/src" \
  --decode=ledare.lowering.Result \
  "$PWD/ledare/layout/routing/lowering/lowering.proto" < result.binpb
```

`--encode` writes a request from its text the same way. A caller's side builds a
first request from a layout's snapshot (`routing.lowered.request_of`) and its
message by `messages.message_of`.

The requests that layouts and tests make are recorded on demand, each case's as
an entry of a recording (`lowering_corpus.proto`'s `CorpusEntry`): the requests
that its lowerings made, in their order, each whole, a drawing request holding
its first request again, so that each can be given to `lower` as it is.

```sh
bazel run //framework_tests:lowering_requests_record -- --output=<dir>
```

draws each block's and variant's layout that lowers on each of its PDKs, and
runs each test of the lowering's and the pictures' packages, writing an entry of
each, whole, into `<dir>`, a new directory outside the source tree. It records
each request where the caller's side hands it to the program
(routing/lowered.py's `result_of`).

## Implementation and migration

The supported package separates `graph.py`, `transforms.py`, `orders.py` and the
lowering's package, `lowering/`, whose Rust crates are the lowering and whose
Python holds its requests and results and their messages. Neither production
code nor its tests depend on the research package or blocks. Tests use placed
passive devices and synthetic native metal; the tests of routing on native rows
that use real blocks, the current mirror's among them, are in `framework_tests`.
The terminal-window utility lives in `layout/native_ports.py`, shared with rows;
`routing/native_ports.py` preserves its earlier import and LayoutError contract.

The complete research history is checkpointed separately at `b5873ab`
(`t3/routing-research-checkpoint`). Legacy sketch scheduling, pairing proposal
generation and whole-block experimental workflows remain outside the supported
package. Intent assistance and geometric inspection now use the public
native-placement and lowering results described above. The comparator still
needs separate default qualification; see
[proposals/done/routing.md](proposals/done/routing.md).

Native placement is the rows' package's (`//ledare/layout/rows`): each stage is
a module of the crate `rows` there (`rows/*.rs`), tested beside it, which Python
calls through the extension `_placement`, and `native.py` places through one
call on messages, `place` (`rows/placement.proto`), which checks the rows with
`checking::native_problems` (`rows/checking.rs`). The crate `rows_inputs`
(`rows/inputs.rs`), which `rows/inputs.py` calls, derives that request from the
layout's schematic and statements and checks the schematic's pairs; what the
lowering reads of the placed rows is `rows/placed.py` and `rows/facing.py`, in
the crate `placed`; the devices' drawing is `devices/` (`primitives.py`,
`mos.py`, `passives.py`, in the crate `devices`), and the spacing `spacing.py`,
in the crate `spacing`, both through the extension `_core`
([decisions/rows.md](decisions/rows.md), "The rows' placement is a package of
its own, ..."). Adoption as a block default follows its own parameter and
electrical qualification.
