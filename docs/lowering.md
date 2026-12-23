<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# The lowering

The lowering sizes and places a chosen routing construction, the routing IR, on
geometry already placed, by the PDK's rules, and proves its modelled clearances:
it never makes up a detour, a layer or a topology of its own. Where a client
offers several constructions for one place, as a stick diagram's expansion does
for two rows' joins that face each other
([Wires and joins](stick_format.md#wires-and-joins)), it chooses among those
alone. Its clients write the IR: a stick diagram's expansion
([stick_format.md](stick_format.md)) and a procedural layout's script
([procedural_layouts.md](procedural_layouts.md)). Each client's guide says how
it writes it; this guide says what the lowering does with it, for every client.

The rows are placed first, by the rows' placement
([layout.md, Rows](layout.md#rows)): native rows of transistors, of resistors
and of a capacitor, and frames of them side by side, whose contacts, rails and
terminals are the routing's pins and whose bounds are its objects. Device
geometry, taps, wells and guard rings are the rows'; the routing joins them.

A segment's terminals must be on the same schematic net, which must be a module
port if exported. An export may name a terminal: its placed window is then the
port's pin, and it needs no wire of its own. An export draws no metal: a
transistor row's source or drain contact that an export names and no segment,
via or access stands at is one that no routing takes, whose pad the row draws at
its least area where it is under it and no routing takes another of the row's
contacts of its net ([stick_format.md](stick_format.md#wires-and-joins)); one
that routing stands at too is taken, exported or not. Metal that reaches no
terminal takes the net of the exports on it, as a column that passes a net
through the cell from edge to edge, its pin; metal that reaches neither is
refused.

## The graph's things

Every thing of the graph has a name, which inspection, errors, statements and
the lowering's reports give; names bind to placed geometry at the lowering
boundary. The lowering refuses a node, a segment or an object named
`existing geometry`, its own name for the shapes drawn before the routing that
no object holds. Each client names its things as its guide says: a diagram's
expansion after the diagram's names ([stick_format.md](stick_format.md)) and a
script by the name that each word takes first
([procedural_layouts.md](procedural_layouts.md#the-routing)).

A segment is one directed straight wire on a selected layer. A junction is a
named point on one layer. A via explicitly chooses its bottom and top layers,
and may stand at a named terminal or junction. Layer changes require vias.

A boundary is a point at an edge of the cell, which one segment on its layer
runs to (`up` to a top boundary, `left` to a left one). Lowering ends that
segment where the cell's bounding box ends on that side: beyond every shape
drawn so far, wells included, and the rest of the routing, or as far as the
wire's minimum area needs. It proves the wire clear of the others over its whole
length, and `finish` refuses a cell that something drawn after the lowering
extends past it. Exported, it is a pin that reaches that edge of the cell. A
stick diagram writes one as a wire's or a column's `to`
([stick_format.md](stick_format.md#edges-and-pins)). Where the cell abuts its
neighbours on that side (`abut`, see
[layout.md](layout.md#cells-that-abut-their-neighbours)), everything else keeps
its margin from the edge (half its layer's spacing, or more for a shape that
needs more space), so that a neighbour's shapes keep the spacing across it; a
wire that a boundary ends there must be exported, or take a rail on to the edge,
as nothing else meets a neighbour's.

A segment is its layer's least width unless its `min_width` makes it wider (the
lowering refuses a narrower one); a net's segments from `m2` up are given a
minimum width together by a `min_width` statement of the net (see
[Wire widths](#wire-widths)). Any metal wire lowered narrower than the PDK's
relaxed width (for example GF180MCU's G13 finishing width) may be widened up to
that relaxed width after all the cell's routes and direct shapes are drawn. The
finishing pass adds metal only on free edges; it does not move the wire or its
pin.

For a justified exception a block can state
`no_widening(nets = [...], layers = [...], why = ...)` (statements.proto's
`Statement`, a `RelaxationStatement`), which keeps a named scope from G13
widening when the circuit needs it. At a route-end cut, the same pass adds the
PDK's end pad when it fits, filling the notch that it would leave beside more of
the wire's net; for a justified exception a block can state
`no_end_pads(nets = [...], layers = [...], why = ...)`, and a request's
statements may hold the IR's `no_notch_fill` for the pads that need a fill. The
lowering keeps each such pad's room at the vias that it draws, on the metals
above the first, as it keeps a pad's, so that the pass finds it there; and the
room holds two vias that stand at one point, the one on the other, as a column's
landing on the track of one access stands on the access's via, to one axis on
the metal between them, as two cuts along x under two along y cross there, where
the pass pads the ends of neither line. `no_end_pads` releases the room too, and
the stack with it, and a lowering that can't keep one names the `no_end_pads`
that would release it, with the via; with `at`, the statement names the vias
whose cuts alone go without, by their routing names, and a via's mirror images
must go without on the same metals. The pass also grows a cut's metal past its
least enclosure, except over a pin of its net, and lengthens a gate's end cap,
where room allows; the IR's `least_enclosures` and `least_end_caps` statements,
which a request's statements may hold, keep the least. On such a PDK the
lowering draws two nets' shapes at Ledare's relaxed space too, in its orders and
its proof; `allow_min_space(...)` lets the pairs it covers stand at the least. A
PDK without G13's descriptor figure draws its old widths. A segment marked
`continues` continues a rail, whose pin its start is, beyond the rail's end and
along it, as a diagram takes a rail on to the cell's edge: a tap row's rail,
left or right, or a row of cells' rail pin, a cell's pin that spans its cell
edge to edge, which lies across as a tap row's rail does, or, where its contact
says so (`upright`), as the placement sets it after a quarter turn, stands
upright and is continued up or down. The lowering puts the pin at the rail's end
on the wire's side, in its middle across, half the wire's width within that end,
or within the other end on a rail shorter than it is across, and draws the wire
as wide as the rail is across, a tap row's rail's height, an upright pin's
width; what else touches the rail joins the wire through it, without a
separation of its own. A pin of a rail must be the rail's metal, and a rail
under half as long as it is across is refused, as the wire would start past it.
A segment marked so may also start where one that continues the rail ends, at a
via there, and go on the same way: the rail taken on past a landing, to another
or to the cell's edge. It refuses the mark on another terminal, across the rail,
back the other way or on another layer. Nothing but the mark makes a wire
continue a rail, whatever its width. A via at a pin of a rail, whose pad on the
rail's layer the pin's window holds within the rail, or at the end of a wire
that continues one, whose metal covers that pad, needs no space on that layer
from what else of its net touches the rail: the pad is the rail's metal, so a
landing may stand anywhere along the rail, between the straps that join the
row's contacts to it or over one. An export with `run` makes the pin the whole
straight run that the wire is in, as the lowering draws it: a strap from the
bottom edge to the top through vias is one pin, not one per wire (the inverter's
supplies are straps). An export's `parts` make one pin with its segment, the
rectangle that their shapes cover: pins of one rail and segments that continue
it, each from a pin of the rail or from the end of another member; or segments
of the segment's straight run in turn, none between and none a rail's, a
contiguous stretch of it; which the reading holds before any solve and the
drawing checks again on the drawn shapes. A stick diagram's tap rail exported to
both edges is one pin from edge to edge so, its pieces beyond its ends and its
pin on the rail, which is all of the rail's metal; and a wire's or a strap's pin
between two columns landed among a set is the run from the set's first via to
its last so, held a pad long as a whole, from the first member's start to the
last's end, as a `run` export is, not each piece. Each member is the export's: a
pin among them needs no wire. A line constrained by `line_at(...)` is lowered as
a `BoundLine` equality in exact quarter-nm in the block's own solve, and a
coordinate that the other relations can't meet makes it infeasible. No other
coordinate is stated rather than solved.

An exported pin is long enough for a parent to land on, wherever it is wide
enough. The lowering holds each export's piece, its segment or with `run` its
straight run, at least as long along it as the pad on its layer of a via of one
cut from the conductor next above, as a parent lands on it, wherever the piece
is wide enough to hold that pad across: the pad's length, laid along the piece,
where the piece is at least as wide as the pad is across, as the lowering lays a
parent's pad on a child's pin where only so it fits; the pad's width where the
piece is as wide as the pad is long, which it then holds either way round. On
gf180mcuD m2's least width, 280 nm, holds a via2's pad across, and the pad is
380 nm along: a stub from the cell's edge to its join, which its metal alone
would draw 285 nm long, is drawn 380 nm long, its join or the cell's edge 95 nm
further. On sky130A m3's least width, 300 nm, holds no via3's pad, 320 nm
across, so a pin column that a parent lands on states its `width`
([stick_format.md, Columns](stick_format.md#columns)), and at 330 nm is held 380
nm long. It is one difference between the piece's two ends along it, whose
reason begins `pin of <net>, <segments>:`, in every pass, with no level and no
tie, which a drawing request's check holds as any other row; no statement
changes it. An export with `parts`, a rail's pin and the segments that continue
it, is held so as the one pin that it draws: from its outer end on one side of
the rail to its outer end on the other, each the far edge of the last segment
that goes that way, or the rail's own end where none does, which moves with the
rail's row and frame, wherever the rail is a pad wide across. A pin of the rows
alone, a terminal or a rail that no segment continues, takes none, as the
lowering draws none of it, nor does a piece narrower than the pad either way,
which no parent's via lands on whatever its length. Where the piece's ends can't
stand that far apart, the solve's conflict names the row.

A reaching junction is the end of one wire at nothing, which only its
counterparts under a correspondence hold. Lowering leaves that wire out of the
length objective and draws the junction as near each counterpart as the other
relations allow, along its wire: for a mirror image across the axis, as near the
axis as the order between it and what faces it lets it. It refuses a reaching
junction that ends more than one wire or that no correspondence pairs. A
correspondence's `free=("y",)` reflects its pairs about a centre across the rows
that is a variable of its own, the same for all of them, rather than its `about`
pins'. A stick diagram writes a reaching junction as a wire's free end, `end()`
([stick_format.md](stick_format.md#free-ends)), whose image must hold it.

A copper group (graph.py's `CopperGroup`) is metal of one net on one metal that
the lowering draws as one conductor: its members, segments of that metal and
vias that reach it, and its covers, rectangles on that metal, each owned by a
node of the net and each of whose four edges is a member's edge where the solve
places it. The lowering refuses a group whose members or covers' owners are of
another metal or net, and joins its shapes only where it proves, from the
relations that place the members, that their shapes and the covers overlap into
one piece in every placement and with every way of the vias' cuts; where the
relations hold no placement, the solve reports why. Of one conductor's shapes
the lowering still reads what they leave between them, as of any: it fills a gap
between two of them that faces nearer than the metal's space and that the net's
metal leaves open, never narrower than the metal's least width, the proof lacks
one that no fill closes, and `finish` names one that nothing fills. A member
segment that the group names in `area_waived` takes its metal's least area from
the group's other metal where some of it meets the area alone (a member segment
held as long as its own pads need, a member via's pads in every option, native
metal that a member stands on, or a cover proved as large), and is then held a
grid step long, and otherwise as long as its own pads need. The orders and their
completion keep a cover from other nets' metal as a shape of its owner's, and a
failure names it by the owner.

A reach joins two rows' joins on one via where they stand too far apart across
for one via over both and too near for a via each. One join's escape runs up or
down from its pin, a row's contact or gate strap, to a turn, a junction, and a
piece runs left or right from the turn along the track, on the escapes' metal,
to the via that the other join's escape reaches from the other side. A copper
group joins them: the two escapes, the piece and the via, the piece's least area
waived, with one cover owned by the turn, along the track from the reaching
escape's outer edge to the far edge of the via's pad on that metal, and across
it from the pad's edge on the reaching escape's side to the escape's end at the
turn, which closes the notch that the escape, the piece and the pad leave
between them. Another net's escape that must cross the track between the two
joins meets the piece and the cover, which the lowering refuses, naming both.
Where either contact is a matched device's, the via is that device's first via,
joined to its metal through the group, and takes the PDK's matched enclosure of
its first cut on each metal that the PDK gives one for, which on gf180mcuD
widens its pad on the track's metal too. A procedural layout writes a reach with
`reach` ([procedural_layouts.md](procedural_layouts.md#the-routing)), and
Stick's expansion writes one as one of the constructions among which the
lowering chooses for two rows' facing joins on one wire
([stick_format.md](stick_format.md#wires-and-joins)).

A bundle is an ordered set of native contacts. A native access chooses a
vertical escape side and landing layer. A collector gathers a bundle onto a
horizontal track, optionally choosing a contact or adjacent-contact gap for a
raised spine. Its `side` is one escape side for every contact, or one per
contact in the bundle's order (`side=("down", "up", "down")`): a track between
two rows takes contacts of both, from a bundle of both rows' contacts left to
right, those of the row above escaping down to it and those of the row below up.
A landing lands a column on a collector's track: a via from the track's layer up
to `top`, which the lowering keeps on the track's line, at or between the x of
its first and last contacts, wherever the column's other relations put it. Its
pad on the track's layer is the track's metal, so no order ties it to the
track's contacts, and unlike a spine it takes no contact. A stick diagram writes
it as a column in brackets with the wire's contacts
([stick_format.md](stick_format.md#where-the-joins-stand)). Their
native-clearance bounds remove some repetitive order statements; their layers
and access sides remain explicit. Bundle sources are supplied left to right. A
native access expects a fixed-x landing window covered by real same-net metal;
rows/window.rs's `vertical_window` can derive that window from a native strap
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
halfway between them, whatever their order in the graph. Vias that a
correspondence pairs keep as many cuts each as the most crowded of them, each
losing its furthest cuts from its one cut, so that one that keeps its one cut
leaves its images theirs. The cuts add no metal, so the orders and the proof are
unchanged.

## Orders, withins and correspondences

An order list means adjacent entries have the selected coordinate relationship:
`[a, b, c]` means `a` before `b`, and `b` before `c`. It does not demand
physical adjacency, set routing priority, or choose layers. Orders may refer to
wires, points or fixed objects. Overlapping lists combine. Unrelated routes need
no global order if their separation follows from the supplied constraints; where
it doesn't, the lowering's solve completes an order between them (below, "The
lowering's choices and their statements").

An order separates every shape of one item from every shape of the next, by the
rules' space between their layers, or a grid where the rules give none, so that
each stays on its side. A placed object without layers (`Object.layers` empty
and `Object.no_layers` unset) stands for every layer: in an unscoped order
against a layered item, every selected footprint of the layered item keeps the
largest drawn space across the layered item's selected footprints (each metal's
drawn space, or the rules' own-layer space on a non-metal layer), while an
unscoped order between two layerless objects falls back to the graph's largest
segment space. Where an object's record (`Object.layers`) gives it layers of its
own, an order keeps shapes from it as from shapes on those layers, and at least
the space of its own on a layer that its `spaces` give it, as a capacitor row's
bound keeps other metal of its bottom plate's layer the plate's space. A native
row's bound stands for the row's own layers, so an order keeps an item's `m1`
`m1`'s space from the row, and its `m2` and `m3` a grid: a column beside a row
needn't keep `m3`'s space from diffusion that `m3` never meets. An object whose
record says that it stands for no layer (`Object.no_layers`), which empty
`layers` can't, as they are every layer, faces nothing: an order keeps nothing
from it, and an order on a layer finds no shape of it there. A row of cells'
bound is such an object on a PDK whose descriptor has no conductor or cut below
the routing's metals, as the bound stands for those alone: the bound keeps
nothing out, while the cells' own shapes on the routing's metals, objects of
their layers, still keep routes their spaces
([layout.md, Rows of cells](layout.md#rows-of-cells)). An object's space of its
own is by the layer of the route's shape that faces it, a metal's or a cut's: a
row of cells' bound, which stands for via3 on sky130A where its cells draw a MIM
top plate's cuts, `capm_via`, on via3's GDS layer, keeps a route's via3 the 0.4
um that a top plate flush with its edge asks of it, while the plate's 0.5 um of
m3, a metal that the bound doesn't stand for, the separation proof measures
against the plate itself (`Object.crosses`); the order completion makes a
candidate of each route's shape that no difference proves that far from such an
object, but one that the proof takes it as one conductor with, as a landing is
with its pin's metal, and of each route's shape and a shape drawn before it on
the same GDS layer where the shape's object stands for the route's layer, as the
row's bound does for via3 over a cell's `capm_via`; and the separation proof
measures both, so that where every order of such a pair is ruled out the
lowering refuses the drawing, naming the pair, rather than draw it, and the
drawing checks them again on its final geometry, the cuts that it fills after
the solve among it. A cell's pin, inside the bound, refuses the cuts that a via
there would draw too near the cell's shapes, or that the PDK refuses on a MIM
capacitor's bottom plate, as gf180mcuD's MIMTM.10 refuses via3 on its m4
(`Contact.no_cuts`): the lowering refuses a via that draws one where it joins
the pin's metal on the pin's layer, at the pin or at the end of the routing's
wires of that layer joined to it, whatever else of the routing it joins, before
it solves anything, and a drawn cut on metal that the drawing joins to the
pin's, through metal drawn before the routing, a contact that the graph leaves
out, a fill or a touching wire, as drawn; a pin that a meet joins to another
refuses what the other refuses. A row of cells' bound stands for none of the
routing's metals, `m1` to `m5`, so that the routing may stand over a cell there,
the cell's fill giving way to it in the parent's layout; the cell's own shapes
there are objects of their own, each with its space, and, where less, the space
that its own net's shapes keep from it (`Object.net_spaces`), which the orders,
the order completion and the proof read of a shape of the object's net. With
`layers=["m2"]` an order separates only their shapes on the same one of those
layers, and against a layerless object such as a rail separates only shapes on
those named layers (by each layer's rules space, raised by stated or relaxed
spacing for different or unknown nets): where they face. The layer names may
include cuts, for example `layers=["via1"]`, to order the cuts while allowing
their metal pads to overlap. An item with no shape on the order's layers is
refused, since the order would separate nothing. Shapes the order no longer
separates are still checked, and an unproven separation is still an error. A
shape drawn before the routing is held by the smallest object whose rectangle
contains it of those that stand for its layer, none of no layer, and completion
orders a route against that holder.

A within holds an item within an object across x, which no order can, as an
order keeps two things apart: graph.py's
`Within(name, item, object, end, layers, label, points)`, which a client puts in
the graph's `withins` (no client's word states one yet). Its item is a via or a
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
raises `Unproven`, naming the pair.

A distance holds two items at most a distance apart, across x or, where
`across_y` is set, up and down across y, by their points: graph.py's
`Distance(name, first, second, most, label, across_y)`, which a client puts in
the graph's `distances`, as a stick diagram's and a procedural layout's
`max_centre_distance` do. Each item is a via, a junction or a pin, whose point
it holds, a pin's where the graph's segments meet it, within its terminal, or a
segment whose two ends' points share the coordinate that it holds, across x a
vertical one and across y a horizontal one; the solve holds each point's x, or
y, at most `most` nm past the other's, `most` rounded down to the grid, on which
the points stand, so `Distance("d", "a", "b", 1497)` holds them at most 1495 nm
apart on a 5 nm grid. As a within by its points, it depends on no width and no
room for a via's cuts, so every pass holds it alike, the discovery problem too,
and the orders that the lowering completes take it into account; it keeps
nothing apart, so the separation proof takes from it only what its differences
prove. A bound that the drawing without it meets draws the same cell. The
lowering refuses a distance whose name is empty or another shares, under 0, of
one item twice, or of an item that is a segment the other way, a horizontal one
across x or a vertical one across y, a boundary or none of the graph's. One that
contradicts another relation, as a window that keeps one item further from the
other, raises `ConstraintError`, whose rows name the two items, and the distance
as their source (`Row.source`), its label in their reasons, which say "left of"
across x and "below" across y; one that leaves two shapes no relation that keeps
them apart, as two columns held nearer than their metal's space, raises
`Unproven`, naming the pair, the distance's row among the rows that rule out
each relation.

Across y, the points of things in two rows, or in two frames, stand where their
rows' offsets put them, as every relation of theirs does: where the layout lets
a gap widen, the lowering widens it as far as a distance needs, and where it
pins the gap, the error's room says how wide the gap must be. A distance that
only a narrower gap than the rows stand at would meet raises `ConstraintError`
whatever the gaps, as no room narrows a gap below where it is placed; its rows
name the distance and the gap's floor.

A spacing keeps two sets of nets further apart than the rules do, a statement of
the layout's, `spacing([net("clk")], [net("outp"), net("outn")], times = 2)`, or
the graph's `Spacing`, named, `clock_apart`. This guide writes the layout's
statements in Stick's syntax
([stick_format.md, Other statements](stick_format.md#other-statements)), which a
procedural layout shares for its words
([procedural_layouts.md, Statements](procedural_layouts.md#statements)); the
underlying IR statements live in `ledare/layout/statements.proto`
(`ledare.layout.statements` in Python, `statements` in Rust):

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
whether or not the rows are native, as it checks every stated `spacing(...)`
(see [stick_format.md](stick_format.md#other-statements)).

The same metal over a matched group's gates keeps everything that the lowering
draws off them, `same_metal([part("M1"), part("M2")], coverage = "none")`, or
the graph's `SameMetal`, named, `pair_off`. A layout names its own devices by
their names, a subcell's among them, and a placed block's group by its members'
paths, its instances' names from the layout's cell joined by `/` and ending in
the device, `same_metal([part("X1/M1"), part("X1/M2")], coverage = "none")`,
which the statements' check (`statements::stating`) holds to one group of a
block that the schematic places that asks for it, and never both in one
statement: a group is one module's. A subcell's own drawing may name its part of
a group that other drawings draw too, at `"none"`, beside the block's statement
of it whole; the lowering takes it from a request that says it draws a cut
(`Circuit.cut`, which `draw_lowering::request::first` sets of a subcell's
snapshot) and refuses it from any other. `finish` finds a placed member's gates
where the rows' records put them (`draw/finishing_techniques.rs`'s
`placed_gates`), and measures the group's whole finished coverage, the block's
own metal among it:

The members are one of the schematic's matched groups that asks for the same
metal, and `coverage = "none"` is how it holds: no shape that the lowering
draws, on a conductor that the matching test's `equal_metal_coverage` reads
(`li`, the metals and a MIM capacitor's top plate), of any net, stands over a
member's gate, each of its fingers' channels among the shapes drawn before the
lowering (`statements::gates`). A shape that the differences keep off a gate
already needs nothing. For another, the lowering adds a choice, which the metric
solve makes as it chooses coordinates: a column that the differences hold across
a row of the members' gates stands beside them or between two where it fits; a
track that they hold along it, below or above them; any other shape on one side
of each gate. A choice is a disjunction of options, each differences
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
solve that stands over a gate raises a `LayoutError`, as does a shape drawn
before the lowering that stands over one where the drawing stands the rows; one
that moves with the gate's row and frame, so that no routing can move it off, is
a `ConstraintError` at once, naming the shape, the gate and the statement.
Lowering refuses a statement whose name is empty, starts with `$` or names
another one too, members that the schematic doesn't group so, or a member with
other than its fingers drawn before it. It keeps the statement for `finish`,
which checks the drawn cell, the rows' own metal, what is drawn after the
routing and placed blocks' metal included
(`techniques::matched_gates::covered_gates`).

With `coverage = "equal"`,
`same_metal([part("MB3"), part("M0")], coverage = "equal")`, the lowering places
what crosses the members' gates for each member's share of its gate area under
each such conductor within 1 % of the others':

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
counts as it stands, but over a placed block's gates only what moves with them,
the rest measured where the drawing stands the rows; any other shape is kept off
the gates, as with `"none"`. Where the shares can't match, the solve's conflict
names their rows, each whole, its binaries as terms. The solve counts each
shape's area alone, so after it the lowering measures the union over each gate
and raises a `LayoutError` where shapes that overlap, or a fill drawn after the
solve, leave the shares apart; `finish` checks the drawn cell's shares
(`techniques::matched_gates::unequal_metal`).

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
too, of each pass that completes (`Found.candidates.ruled_out`, `RuledOutPair`),
each with its relations but without the rows, which only an `Unproven` of the
pair carries, whether or not the proof then holds them apart, as it may: it
reads each pair of the two objects' shapes and every row of the solve, where an
order keeps the one from all of the other's shapes on its layers and the
differences are only some of the rows. Contradictory coordinate constraints
raise `ConstraintError` with the few of them that contradict (see
[When constraints contradict](#when-constraints-contradict)). The caller can add
an order or edit the chosen path; lowering makes up no detour. A fault of the
metric solver's or of the lowering's own raises a `Fault`, a `LayoutError`,
instead, which asks for no edit: a solve after the first, or a clearance query,
called infeasible, whose rows a point already found meets. A separation is
sought only on the sides on which the chosen coordinates keep the two shapes
apart, so that a wrong bound can't prove a clearance that the drawn shapes lack.
Failed modeled structure/separation checks emit no routing shapes.

A correspondence (graph.py's `Correspondence`) relates a construction to its
image under `mirror_x`, `mirror_y` or `half_turn`, with an explicit native
attachment map and an explicit physical frame, the centre of two pins (`about`):
a script's `image` and a diagram's images write one. Reflection about x reverses
the x coordinate and preserves y; reflection about y does the converse. Its
`free` axes, of those that the transform reflects, are those on which the pairs
reflect about a centre where they stand, the same for all of them, rather than
about `about`'s pins, for a construction that no two pins are centred on across
x. An axis that the transform keeps is refused. These are construction
constraints, not declarations of electrical matching. Only the related things
are reflected; the rest of the circuit can remain asymmetric.

### When constraints contradict

A `ConstraintError` from lowering lists constraints that can't all hold, each of
them needed: without any one of them, the rest can. Lowering adds no shapes. The
StrongARM's picture with one more reset finger on gf180mcuD gave:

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
layers; a client's label of its order, `SpatialOrder.label`, where it gives one;
where a spacing makes its distance,
`…, 0.56 um apart on m2 by spacing clock_apart`), a correspondence's reflection
or alignment, an access bound by native metal, a reaching end, or the cell's
edge. An equality, such as an alignment, is one constraint. They name the
graph's things as the client names them; from `draw`, each element of a diagram
also gets its line and column, as in the diagram's other messages, a contact the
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
change one of its constraints: an order (in a diagram, where an element is
drawn), a path, a row gap or a size. Where the lines say only that two pins of
one placed child stand too near across for a straight run at each, a drawing
says so after them, with what the runs and their landings need and what to
change
([Two pins too near for a column each](stick_format.md#two-pins-too-near-for-a-column-each),
[Stepping a run aside](procedural_layouts.md#stepping-a-run-aside)).

Lowering finds a conflict at no cost where only differences contradict, as a
cycle of them; where a correspondence takes part, the metric solve narrows its
rows within its own budget (see
[Lowering boundary and limits](#lowering-boundary-and-limits)), each of its
solves held to a fifth of the work limit, 10 units at a build's, which a tool's
raised limit raises with it. A drawing gives the lowering the parts of its
diagram, its frames, where it has several, and its items (its tracks, columns,
bands and statements), or the items of its script, and the narrowing first drops
each frame's rows, then each item's, whole, where the rest still can't hold, so
that a contradiction between two frames is found in a few solves. Where the
budget or a solve's limit stops it first, the heading says so and lists the rows
it has narrowed them to, of which some may not be needed; where it has more than
30, it says them by the parts instead, the most rows first: the frames that they
are of, the items that the narrowing found each needed with the others, or else
the 12 items that most of them are of, and where the diagram writes those items.
Three frames of a draft, whose bottom rails' metal 1 was taken on under the
straps between them, said this before the lowering could join such a column on
the strap ([Straps](stick_format.md#straps)), while the narrowing's trials of
whole frames each stopped at their limit:

```text
contradictory geometry constraints: the metric solve's budget ran out while narrowing them down: these 93454 of its 203830 can't all hold, but not all of them may be needed.
They are of the diagram's frames `bias` (3296 rows), `input` (75240 rows) and `output` (82148 rows).
By the 145 items of the diagram that they are of, the most rows first, 12 of them:
  the column `vss_ir` of the frame `input`: 50191 rows
  the column `vss_ol` of the frame `output`: 11403 rows
  the column `ibias_ol` of the frame `output`: 7082 rows
  ...
  and 133 more items
And 2419 rows of no item of the diagram's, as the rows' and the frames' offsets.
```

With those trials solved plainly, as they are now, the narrowing ends at the 8
rows that can't all hold, between `vss_ir`'s landing on the input frame's bottom
rail and the output frame's bottom rail taken on to `vss_or`, each named where
the diagram writes it.

On native rows (`rows_placing`), a conflict that relates coordinates across the
rows (y) ends with the room between the rows that the constraints need
(`ConstraintError.room`): the least gaps at which they all hold, every row's
order and x kept. The preamplifier's picture, before its port to a stick
diagram, on the gaps that were found for it by trial, pinned (0, 1060, 1210, 790
and 1060 nm), but for its quad's rows 1100 nm apart:

```text
More room between the rows would let them all hold, at the least quad1 to quad2 1205 nm (placed 1100): rows' gaps=[160, 1060, 1205, 790, 1060] nm, top to bottom.
```

The conflict above it is short by 0.055 um, but other constraints need more. The
gaps are each from a row's envelope to the next one's, as placed, the rules'
where they ask for more than the gap stated (160 nm between the supply's tap and
the loads, for a 0), so that the rows' placement given them places the rows
there; each that widens is given with what it is placed at. They are the
constraints solved again with the rows' offsets free: each gap at least as wide
as placed, which keeps the rows as far apart as the rules between them want (but
a gap between the two rows of a passive row's bound beyond its neighbour at
least its own least and its stated least, the bound itself held between the two
rows), and each transistor row within the latch-up distance of the tap rows that
hold it, as every step of its limit holds it, the one rule that keeps rows
together; an access's bound by native metal in its lane holds unless the
relations prove its landing clear wherever the rows move. Of the gaps that hold,
the rows' span is the least, then each row as low as it can be, from the bottom
up. That is the least for the relations that this lowering states before its
choices, every via at one cut's room, with, where frames stand side by side, the
orders that the client leaves one relation, which the lowering finds whatever
the gaps; it holds none of the solve's choices, a via's second cut or an order's
side, so the layout may need more. Where no gaps would let the constraints hold,
such as a via ordered beyond its own row's bound, the error says that more room
wouldn't, and which of them can't hold whatever the gaps, every row's order and
x kept, each that moves with a row from its row's offset
(`$row.tail >= pin.y + 0.315 um`); a conflict along the rows alone (x) says
nothing of them. Where the room can't be determined, as where the least gaps
that the solve finds hold only with some coordinate beyond half its box, which
nothing anchors, or where its solve is unanchored, the error says why and gives
no gaps. Where the layout pins some gaps and lets others widen (see
[layout.md, Gaps between rows](layout.md#gaps-between-rows)), the room keeps the
pinned ones, and only where they must widen too, it says so of each: "tail to
vss 445 nm (placed 160, pinned)".

Where frames stand side by side (`rows_placing`), what moves with a row moves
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
the stick cases' TOP on sky130A with its frame gaps pinned at 2000 and 1000 nm
(frames_test's `frames_top_narrow`), where 1000 nm is too near for out's column
beside the capacitor's plate, gives this room summary (`Room.describe` /
`room_describe`):

```text
More room between the rows and the frames would let them all hold, at the least power to load 405 nm (placed 65), input to ground 405 nm (placed 65), power2 to source 405 nm (placed 65), source to driver 1370 nm (placed 370), driver to ground2 405 nm (placed 65) and frames second to compensation 1515 nm (placed 1000, pinned): frames' gaps=[2000, 1515] nm, left to right, and the frames' own, top to bottom: first's gaps=[405, 370, 405]; second's gaps=[405, 1370, 405]; compensation's gaps=[840] nm.
```

Stated so (the rows' gaps may stay `auto`, which `draw` widens), or `auto`, from
which the lowering derives them, the frames hold the routing. That plain list is
the room summary's output; where a stick diagram pins a gap too near with a gap
statement, its error replaces the list with the statement at its line. Finding
the room is a request of its own, which builds the failed lowering's constraints
again and solves them, only once the error's message or its `room` is asked for;
where finding it fails, the message says so after the conflict:
`The room between the rows that they need couldn't be found:`, then the
failure's class and words, `LayoutError: ...` for a refusal of the request that
the room's builds or its solve meet, which more room wouldn't cure; but a work
limit that finding it meets takes the conflict's place, its words located as the
same limit's are where the room is found at once.

## Optional schematic assistance

`MatchedNets` is an opt-in query of the schematic, which the inspection reads
(below). It selects a net's counterpart from declared full circuit symmetry and
parasitic-symmetry scope. It does not choose a row, layer, escape side,
topology, order or physical transformation. A script's query is the procedural
layouts' host's `matched_nets`, which finds and checks the pair as it does
([procedural_layouts.md](procedural_layouts.md)).

```python
from ledare.layout.routing.assistance import MatchedNets

pair = MatchedNets(schematic, "inp")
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
electrical exceptions as geometry rules.

## Geometric inspection

Analysis tools can depend on `@ledare//ledare/layout/routing:inspection` and
compare an intent-selected pair in an explicitly chosen physical frame:

```python
from ledare.layout.routing.inspection import Frame, describe, inspect

drawn = drawer.drawn(parameters, pdk)
report = inspect(
    drawn.schematic, drawn.lowered, drawn.lowered_rows,
    net="inp", frame=Frame("mirror_x", x_sum_nm=0, y_sum_nm=0),
    layers=("m1", "m2", "via1"), radius_nm=1000,
)
print(describe(report))
```

Here `drawer` is a block's `DiagramLayout` or `ScriptLayout`, which draws by the
drawing program as the build's actions draw, and reads back what it wrote: what
the lowering drew (`lowered`, the lowering's `Drawn`, `--drawn`) and the rows
that it drew on (`lowered_rows`, rows/placed.proto's `Rows`, `--lowered-rows`).
`lowered_rows` is None where the steps placed no native rows, so the example
assumes some; other placed primitives can supply a sequence of
`(owner_name, Shape)` pairs in place of the rows. `inspect` refuses any other
drawing than the lowering's `Drawn`
(`ledare.layout.routing.lowering.results.Drawn`, decoded from `--drawn` as
`DrawnLayout.lowered`). Inputs must describe the same flat schematic and
coordinate frame. Include all relevant native/environment geometry; the
inspector does not discover omitted metal or traverse a hierarchy. It never
changes the schematic, graph or cell. File writing belongs in the analysis tool,
not a block's layout generator.

`Frame` uses integer nm sums: reflection in x is `x' = x_sum_nm - x`, reflection
in y is analogous, and a half turn reflects both. The frame is the author's
choice. Route comparisons use exact rectangle unions, so overlapping via pads,
duplicated shapes and equivalent segment splits do not invent differences.
Nearby metal is clipped to the union of both routes' projected neighborhoods in
the first net's frame. Unmapped or unlabeled neighboring nets are reported
rather than assumed symmetric. Both selected nets must have geometry in the
requested layers; an empty selection is an error, not evidence of agreement.

The report is `ledare.routing.Inspection` in the package's `inspection.proto`.
`describe`, the inspection's errors and `MatchedNets`' refusal of a pair that no
intent covers, as the procedural layouts' `matched_nets`, name a net and its
counterpart joined by `+`, `inp+inn`, as a reference joins a set's members, and
`describe` a net that is its own counterpart by its one name. It retains
per-layer route/environment union areas, residual rectangles and candidate owner
names. Native rows get stable names from layer, net and rectangle coordinates.
Normalized runs retain all their constituent segment aliases; these are possible
contributors, not exact attribution of each residual rectangle to one original
segment. Output order is independent of input shape enumeration.

The radius is viewing scope, not an electrical coupling cutoff. Equal routes can
have unequal surroundings, and equal geometry is not electrical qualification.
The report does not check matching groups, capacitance, resistance, device
stress or the block's spec; electrical exceptions remain the verifier's
responsibility.

A complete two-transistor example exercises explicit reflection, lowering and
inspection together: Ledare's fixture `//ledare/tests/assisted_pair`, a
symmetric pair drawn by the drawing program from its stick diagram, whose own
checks hold it to DRC and LVS on both PDKs. In a Ledare checkout, write its GDS,
as its build drew it, and the textproto reports of its nets with the pinned
Bazel version:

```sh
timeout 180s bazelisk run //ledare/tests/assisted_pair:inspection_example -- \
  --pdk=gf180mcuD --out="$PWD/scratch/inspection_example"
timeout 180s bazelisk run //pdks/gf180mcuD:render -- \
  --gds="$PWD/scratch/inspection_example/layout.gds" \
  --out="$PWD/scratch/inspection_example/layout.png"
```

Use `--pdk=sky130A` and `//pdks/sky130A:render` for the other PDK (in a project
that uses Ledare as a Bazel module, run `@ledare//pdks/<pdk>:render`). This is a
framework specimen, not a newly qualified block.

## Wire widths

A `min_width` statement sets the minimum width of a net's segments on each metal
from `m2` up, for a path that carries current: the layout's statement
`min_width([net("vdd"), net("vvdd")], 1500)`, or
`min_width([net("out")], 900, layers = ["m2", "m3"])`, or the graph's `Width`,
named:

It is a stated floor, which the lowering draws deterministically and never
invents on its own: every segment of a named net on `m2` or above, or on the
metals that `layers=` names, is lowered at `nm` wide, and `finish` checks the
drawn cell (`techniques::stated_metal::narrow_wires`) so every wire is at least
`nm` wide. On a PDK with relaxed line widths (GF180MCU 5.3 item 2), G13
finishing may still widen any line narrower than the layer's relaxed width up to
that figure wherever room allows, unless `no_widening(..., why = ...)` opts it
out; via pads along the run may also be wider than `nm` to fit their cuts.
Segments on `m1`, a contact's escapes and straps in its lane, keep their least,
and so do a net's segments on a metal that `layers=` leaves out. Where segments
of a stated width meet at a via, each cut of the via between two layers whose
segments there all have stated widths, or whose only metal is the via's own pad
on a layer that the width sizes, is the largest array of cuts whose pads fit in
the square of the narrowest of them (`primitives.via` with `regions`), less the
enclosures; a rail that the via lands on, a tap row's or a cell's rail pin,
holds it within its metal both ways, across it and along it, as a short pin
needs, as does an unmatched terminal pin of a row of cells or a passive row
(such as a child's wide column pin) where at least two cuts fit within its metal
and the stated wires' width, and the track that a landing stands on bounds it
across. An array as long both ways as a cut's `array_cuts` keeps its cuts the
cut's `array_space_nm` apart (GF180MCU's V\*.2b, 0.36 um in a 4 x 4 array or
more). Where the cuts of several vias, together, would be such an array under
its space, as the PDK's decks read cuts within a reach of each other
(`array_reach_nm`, 0.40 um on gf180mcuD) as one, from an extent
(`array_extent_nm`), as two landings' arrays on neighbouring rails or four small
landings in a square, the lowering keeps them apart, the vias that can make one
selected in the lowering's discovery problem, and so it keeps a via apart from
the cuts drawn before the routing, a child's or an earlier lowering's, that it
could make one with; a field or a stagger of single cuts is outside the rule,
and the lowering refuses any drawn array under its space that the rule didn't
hold, naming its vias. A via that a segment of its layer's least width meets
there, such as a contact's escape, has no array at that layer: the rows' metal
sets it, as many cuts as fit within it and the segment that the via joins (see
[The graph's things](#the-graphs-things)). Nor has a cut to a metal that
`layers=` leaves out, the via's own pad there one cut's, as the net stays narrow
there. A via that no segment of a stated width meets has no array, as before
widths, so a width changes no other via.

The metric solve is unchanged: a width is a fixed size of its segments'
footprints, which the orders and the separation proof keep apart as any other.
An order keeps the layer's wide-metal space from a segment at least the layer's
wide width (`LayoutRules`' `wide_width_nm`, 3.000 um on sky130A, inclusive, as
its sign-off deck holds HugeM, and 10.005 um on gf180mcuD), as its length is
free, from another shape of its layer and from an object that stands for that
layer, alone, as a child's shape on `m1` to `m5` does, or among others, as a
row's bound does; an object keeps its own space (`Object.spaces`), a child's
shape the wide metal's where it is wide, and a row of cells' bound, on each cut
of the routing that it stands for, the largest space any rule asks between a
layer below the routing's metals that its cells draw and that one, as at a seam
between two cells, less that layer's inset from the bound's edge; two cells
across a seam, side by side or one above the other, still keep the seam's
table's space whatever their metal's width. The proof measures the shapes as
drawn, each rectangle by its own width, and a stub of a wide plate whose metal
the decks hold to the wide metal's space as they hold it (`Layer.wide_stubs`):
on gf180mcuD's m5, whole (MT.2b), an order reads a shape at the widest width of
its piece of metal as the graph joins it (`placing::PieceWidths`) and the proof
proves the space; on sky130A's m1 to m4, within a halo of the space (m3.3c and
its siblings), which today's orders, of whole footprints, don't keep, the proof
measures the held metal as drawn and refuses it, as it does two shapes drawn
before the routing that the routing makes a stub and other metal. Where the
wider wires need more room between native rows, the lowering's solve widens the
gaps that are `auto` or `at_least` as far as they need, and the drawing program
places the rows again there (`draw_lowering`), as for any construction; where a
gap is pinned, or no gaps would do, the constraints contradict, and the
conflict's lines say what the widths make of their items: a segment's width
(`wire.mid.A-B 1.5 um wide by width supplies`), a via at the end of one
(`at the end of a wire 1.5 um wide by ...`) or its arrays' pads
(`its cuts arrays, its pads up to 1.5 um across by ...`), and, where widths are
stated, how tall a rail is (`native.mid.rail 0.33 um tall`, and a landing's pin
window `in a rail 0.33 um tall`), as a rail's height is native placement's, how
wide a cell's rail pin that stands upright is (`0.34 um wide`), as its width is
the child's, or the size of a non-rail pin that holds an array
(`in a pin 2.5 by 3 um`).

The lowering refuses a width without a unique name, of no net, of a net that
nothing in the graph, its pins or what is drawn before it has, of a net that
another width sizes too, an odd number of grid steps (a segment is centred on
its points), under a layer's least width where it sizes a segment there, against
a segment's own `min_width=`, one that sizes no segment, one of a net that the
layout states another width or on other layers (`Request.stated`, `Widened`),
and, naming the statement, its nets and the layer, a layer in `layers` that is
`m1` (its wires are the contacts', and a rail's height is its tap's
`rail_width`), a cut or no metal of the PDK. In the IR, a width's `layers` left
empty is the default, every metal from `m2` up (graph.proto's `Width`), which
the lowering takes; a diagram's and a script's `min_width(...)` both refuse
`layers = []`, which would read as that default. A layer that it names on which
a net has no segment in one lowering may be drawn by another lowering of the
cell, or hold only its vias' pads, so `finish` checks that the whole cell has
metal of each net on each, a wire or a pad, and a wire of it on one of them, as
a net whose pads there no sized wire meets is one that the width sizes nothing
of. A stick diagram states one as `min_width(nets, nm)` or
`min_width(nets, nm, layers = [...])` (see
[stick_format.md](stick_format.md#other-statements)).

## Single cuts

Every connection is two cuts at least by default, as the redundant cuts' check
holds it: the lowering makes room for a second cut at every via that would
otherwise make a connection alone, solving the graph once with single cuts to
find them, then choosing each one's room in its one solve, two cuts side by side
along x or along y or one cut, its group alike, under the objective's terms; and
the rows' gate heads hold two contacts or mcons.

Where a crossing lifts at opposite ends of mirrored tracks, its two vias take
their rooms together, as do the lifts on the tracks' metal at all four ends: a
room taken at one end alone could otherwise change their overlap with the
crossing's pads differently on the two nets. This couples cut choices, leaving
the crossing's points where the construction places them.

A block states a via's room where its specs need another than the solve's: in a
stick diagram, `cuts = "two_x"` or `"two_y"` on a join (or wire, rail or strap),
and in a procedural layout, `cuts = "two_x"` or `"two_y"` on a via word, which
expand to the IR `TwoCuts` (`statements.proto`, `statements.py` helper
`two_cuts(at, along="x")` or `"y"`), giving those vias two cuts' room along that
axis, naming a group's vias together, mirror images and a crossing's coupled
vias, along one axis. For one cut, a stick diagram writes `cuts = "one"` on a
join (or `single_cuts(nets)` for whole nets), and a procedural layout's block
states `ledare.SingleCuts` in its parameters (`statements.proto`'s `SingleCuts`,
`statements.py` helper `single_cuts(nets, at=..., why=...)`). The lowering
reports each room as the solve took it, its vias and its way (`Drawn.choices`,
`lowering.proto`'s `Choices`, written for the block's own drawing by `--drawn`,
"The lowering's choices and their statements"), which `routing.pins.pinning`
turns into `statements.py` records; for a stick diagram, `--choices` writes one
drawing's `DiagramChoices` in the diagram's names, with the `cuts` that states
each room on its vias' joins, and the `<block>_<pdk>_choices` target gathers the
block's and subcells' reports
([layout.md](layout.md#drawing-a-block-from-its-stick-diagram)). Each group that
no statement narrows chooses among one cut and two along either axis in the one
solve; the statements of its cuts are the layout's (`statements.proto`, checked
by `statements::stating` in `draw_lowering` before its routing is lowered), a
diagram's as a script's.

A block states the nets whose connections keep one cut, with a reason, where
space or a spec forbids the second, in its parameters, each variant its own on
each PDK. Its parameters message has one repeated field of `ledare.SingleCuts`,
`single_cuts`, marked `(ledare.variant) = true`, and its parameter file states
them:

```textproto
single_cuts {
  nets: ["inn", "inp"]
  why: "..."
}
```

The block also pins each resulting net and cut layer, with its exact finding
count and a reason, in its exceptions file's `guideline_decline` under
`redundant_cuts`. The parameter chooses the routing technique; the exceptions
file accepts the guideline shortfall for sign-off review. A listing alone
accepts no single cut: one that no statement covers fails the sign-off whether
or not the file lists it. The exception is a cut that the rows drew where the
size of what it contacts holds one, a narrow source's contact or the mcon over
it, which needs no statement and whose count the file pins as a statement's
([layout.md, Checks](layout.md#checks)).

A procedural layout's host states the parameters' `single_cuts` before the
script runs. A stick diagram states its own `single_cuts` instead and refuses
parameters that state any ([stick_format.md](stick_format.md#stating-a-choice)):
an optional `why` is a diagram note, and sign-off reads the reason from the
block's exceptions file:

```python
single_cuts([net("inn"), net("inp")])
```

The lowering doesn't make room on those nets, the rows' heads on them hold one
cut, and the redundant cuts' check takes their single cuts as shortfalls that
the block accepts, which the sign-off table rates Not followed, naming each net
and cut layer with how many single cuts it has and the reason. A statement may
reach the rows' placement directly or be stated after the rows are placed: when
`draw_lowering` applies a `single_cuts` statement that changes those nets after
row placement, it places the rows again where they stood, their heads on the
stated nets one cut, and refuses if anything other than the rows has been drawn
(`draw/lowering.rs`'s `replaced`). A net in two statements is refused, and so
are a net that isn't the schematic's, an empty reason, and a net whose image
under the schematic's symmetry isn't stated too, so that the images stay alike;
a refused statement states none of its nets.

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

In a stick diagram the same is written as `cuts = "one"` on each join (in the
IR, `statements.proto`'s `SingleCuts` with `at`, or `statements.py` helper
`single_cuts(("f1", "f2"), at=(...), why="...")`). `at` names the vias by the
names that the routing objects have, which errors, explain and the lowering's
reports of the vias that it kept at one cut (`Drawn.cuts_kept` and
`Drawn.choices.rooms`, written for the block's own drawing by `--drawn` and
decoded on `DrawnLayout.lowered`, and for a stick diagram `--choices` /
`<block>_<pdk>_choices`) give: a diagram's and a script's by their own names, an
access's `sink1.f1.sd.access.5.via`, and (in the earlier routing pictures)
`via.E.sink1+3`. The lowering doesn't try a second cut at the named vias, and
makes room at every other via of the nets as it does by default; the rows' heads
on the nets hold two, but those that `at` names (below); and the check accepts
exactly the single cuts that the named vias drew, which the lowering records in
the cell (`Cell.named_cuts`), and holds any other on the nets. The lowering
records there too each cut that any via drew alone on its layer
(`Drawn.single_vias`), so that the sign-off's failure of a single cut that no
statement covers names the via to state. The sign-off table names each via with
the reason, "Accepts `f1: via1` (1, at `sink1.f1.sd.access.5.via`), `f1: via2`
(1, at `via.E.sink1+3`), ...: they stand between native pins that the rows fix".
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
cut, if it keeps one, naming the cut, not the name. An edit of a picture doesn't
change a block's `at`: after one, read the names that the parameters state
against the picture. That is the cost of naming; a column or a line named in the
picture keeps its vias' names through more edits. The rows' contacts are no
routing objects: a net whose contacts in the rows keep one cut, between
diffusion and m1, is stated whole.

A row's gate head, which the rows draw with two cuts by default, one below the
other where its gates' span holds one, keeps one where `at` names it, apart from
the rest of its net: by its gate terminal's pin, as `place_rows` names a row's
pins, `pair.inp.gate.1`, its row, its net, `gate` and its place among the row's
terminals, a subcell's with its path and `/` before it. A stick diagram writes
it as `head_cuts = "one"` on the `gate` join that lands on the head
([stick_format.md](stick_format.md#stating-a-choice)), and a procedural layout's
block in its parameters' `at`, beside its vias:

```textproto
single_cuts {
  nets: ["clkb"]
  at: ["pmos.clkb.gate.3", "pmos.clkb.gate.4"]
  why: "..."
}
```

The rows draw each head that `at` names with one cut, as many as fit along its
gates' span where that holds more, as on a net stated whole; the lowering never
sees a head, as the drawing step leaves the heads out of the `at` that it gives
the lowering; and the cell records each cut of the head under the pin's name,
which the check accepts by the statement, `clkb: contact`.

A head and its mirror image keep their cuts alike. The routing records the heads
that each pairing pairs, by their pins, as what wrote it paired them: a
diagram's symmetry statement the gate straps of two sets that it pairs, each
with the image set's at its mirror place as the rows place them, its parts and
its crossings among them, whatever joins take them, and whether or not the
statement pairs any node of the routing, as one that pairs none makes no
correspondence; a script's `correspondence` and `image` the terminals that they
pair, or the vias that stand at those. Nothing else pairs two heads: not the
centre, `about`, which only places the axis, and not where two heads stand, nor
the escapes that meet a paired via from above and below. The routing records
heads only where a statement of single cuts names a head (`at`). The drawing
step refuses any pairing whose recorded heads the statements keep one at one cut
and the other at two, naming the pairing, the two heads and the statement, or
its absence, behind each. The rows hold a mirrored row's own axis: they refuse a
head of a mirrored row named without its image across it. A script's host
refuses the same pairs earlier, at the call of a `correspondence` or an `image`
that pairs two heads unalike, and a stick diagram's front end at the join, where
the text pairs them.

Paired pins of placed subcells and child blocks—paired by a stick diagram's
`mirror_x`, `mirror_y`, or `half_turn`, or by a procedural script's
`correspondence` or `image`—are also checked in the placing layout's drawing
step, before lowering runs. For each paired pin, the check traces the pin's
electrical connected component inside its placed cell (including nested subcells
and child blocks) and compares the **stated** single-cut choices reaching that
pin across all three statement kinds: whole-net `single_cuts`, named gate heads
(`head_cuts = "one"` or procedural `single_cuts` `at`), and named routing vias
(`cuts = "one"` or procedural `single_cuts` `at`), matching named items by
cut-layer count. Unstated single cuts chosen by the solver and geometry-forced
`sized_cuts` are not compared here; redundant-cuts sign-off handles them. A
mismatch is refused naming the pairing, both pins, each side's statements (or
their absence) in that layout's own syntax, and how to make them agree. Because
paired pins are checked where the placing layout pairs them, a procedural
subcell's head on an exported net may be named by its path (`<path>/<pin>`) when
unpaired, or paired with a matching named head on its mirror partner. If two
paired subcells' nets differ in via structure so that one has a via the other
lacks, matching named vias by count may be impossible: drop the single cut or do
not pair those pins.

Refused besides: by a script's host, after the run, once the rows are placed,
any via whose name is a head's pin, whatever its `cuts` and wherever the script
made it, before `place_rows` or as an image's copy, at the call that made it; by
the drawing step, a name of `at` that is both a head's pin and a via of the
routing; and by `finish`, a head of another net than the statement's. A name
that is neither a via of the routing nor a head of the rows is refused by
`finish`, as before.

## The lowering's choices and their statements

The lowering draws, of the layouts that the IR and the block's statements allow,
the best by one objective: the fewest connections by one cut, then the fewest
line ends at the vias' rooms, then, where a passive row keeps a bound beyond its
neighbour that the gaps' floors don't hold and two rows or more stand between
its two rows (two rows of a capacitor about two rows of transistors and their
rail, say; one row between them, a thin tie, has no gap of its own to keep), the
rows between its two rows as near each other as they stand, the outermost
bound's first, then the least lengths,
`K × (the cell's box's height + its width) + the wire length` with K = 100, then
the least reach of the cell's bounded edges, then the fewest choices other than
their preferred options, then the graph's order. The lengths are one level, so a
cell takes a nm of height or width only where it buys 100 nm of wire, and a nm
of wire only where it saves a hundredth of a nm of the box; the box holds every
node's pads and every shape drawn before the routing. It models no spec. Where a
block's specs need another choice than the objective's, the block states it, and
where a change to the lowering moves a block's layout and hurts its specs, the
block's source is edited to state the choice, not the lowering. An intent that
the schematic states is input too: a matched group that asks for no unrelated
conductors has other nets' routing kept off its gates.

Every kind of open choice, its default under the objective and the statements
that pin it. Every discrete choice can be stated exactly: a via's room for its
cuts and its axis, an order, a pad's side, a gap's mode; a via's group follows
from the IR by a fixed rule, which a statement of its room takes it out of.
Coordinates are the solve's to derive under the objective, bounded by statements
(`spacing`, `min_width`, `allow_min_space`, `no_widening`, `at_least`,
`same_metal`, `max_centre_distance`, the keep-off), and never stated as values;
a pinned gap and a stated width are dimensions of the placement and of a wire,
not coordinates. A via's room for its cuts, one for the via across its stack, is
what is chosen and stated; the cuts drawn are a realization after the solve, as
many as its shapes then hold, which may be more, and the objective counts the
connections that the vias' rooms make by one cut, never the realization's cuts.
Every connection that the drawn layout makes by one cut, among those that hold a
cut that the lowering draws, is one that it counted, but those at vias whose one
cut's room a statement gives (`single_cuts`); the connections that the snapshot
already holds, as a directly drawn cut's, are the sign-off's redundant cuts
check's. Which choices are open is the IR's: pinning a whole choice at the value
that the solve chose (a group's room, for all the group's vias that no other
statement names, an order, a pad's side or a gap) keeps every other choice as it
was, while `single_cuts` naming part of a group and the waiver of a keep-off
change the problem.

| Kind | Default | Statements |
| -- | -- | -- |
| A gap between native rows | as narrow as is worth it: as the routing and the statements let it, wider where that holds a second cut or a room along its line, or where each nm buys K = 100 nm of wire; a passive row's bound beyond its neighbour bounds the sum of the gaps between its two rows, whose slack stands in the passive rows' own gaps, split evenly where `alike` holds them equal, else divided as the lengths ask | `least_gap(a, b, n)` or `exact_gap(a, b, n)` (leaving a gap out is open/`auto`; in a script, `place_rows(..., gaps = [...])`); in a script, `alike([(upper, lower), ...], why = ...)` holds gaps equal (a stick diagram's symmetry statements derive the same `Alike`), which the sign-off table lists |
| A gap between frames, or between a frame's rows | as for rows; between frames, at least the stated least and at least the required gap that the rules between the two frames' shapes give at the heights that the solve gives them, each two shapes that they keep apart apart across or up and down, a choice of the solve's; pinned, the larger of the stated gap and the required gap | `least_gap(a, b, n)` or `exact_gap(a, b, n)` on neighbouring frames or bands; in a script, `place_rows([frame(..., gaps = [...]), ...], gaps = [...])` |
| A via's room for its cuts, and its axis, one for the via across its stack | room for two cuts wherever it fits, along either axis; where the PDK asks for end pads at its cuts, along the line that it lands on (the line ends); else along its wires where both fit alike; never two across the two of a via stacked on it at its point, where either keeps its end pads' room on the metal between | For one cut: in Stick, `single_cuts(nets)` or `cuts = "one"` on a join; in a procedural layout, the block's `ledare.SingleCuts` parameters (IR `SingleCuts`, `statements.py` helper `single_cuts(nets, at=..., why=...)`), the realization drawing as many cuts as its shapes then hold. For two cuts: in Stick, `cuts = "two_x"` or `"two_y"` on a join; in a procedural layout, `cuts = "two_x"` or `"two_y"` on a via word (IR `TwoCuts`, `statements.py` helper `two_cuts(at, along=...)`). |
| Which vias choose together | a fixed rule on the IR: the vias that a correspondence pairs, a crossing's two vias, the lifts at its ends by their layers, and an access's landing with the vias on its track, groups that share a via being one; a via whose room a statement gives leaves its groups | none configures a group: a statement names a via's mirror images with it, and two cuts name a whole group along one axis |
| Whether cuts of different vias form an array | a rule, not a choice, where the cuts form a cluster that the decks would read as an array with a space under the array's, with the cuts drawn before the routing too, which the cluster rule selects in the discovery problem, and the drawn cuts' check refuses one that it didn't hold: two of its vias that each keep the array's space among their own cuts stand that space apart, one array at its space; any other two a grid step past the reach; separate vias are never repacked into one array. Elsewhere, as two tight two-cut vias alone, under the cluster's least count of cuts, nothing applies | none |
| A larger pad's side of a shape that it comes near | the objective's, among the sides that the decide pass's discovery problem leaves, its tie broken after the gaps', which the decision carries and the draw pass holds, choosing none | In a procedural layout, `side(via, other, relation, layer = ..., shape = ...)` (IR `Sided`); Stick reports the chosen side: the via's pads on the layer and the item's shape, apart by the space that the choice keeps; of an object's, or the existing geometry's, several shapes drawn before the routing on the layer and the layers that the rules keep a space from it, `shape` names one by its place among them from 0, row by row (by the native rows that draw them, in the layout's order, frame by frame and each frame's from the top, and then those that no row draws) and within each by their rectangles' left edges, then their bottom and right edges, their layers and the request's order, an order that no offsets of the rows and the frames change (a row's own shapes move with it, a guard ring's pieces that the placement draws again for a row keep their left, bottom and right edges, and the ring's contacts, whose count changes, are on no layer that a via's pads keep a space from), and a routed item's shapes are held each |
| The order of two items that the graph leaves out, a diagram's or a script's | any relation that keeps them apart, by the IR's rule, none preferred: by line first, by line the earlier of the two in the graph's order above the later first, left to right the earlier left of the later first, where all else ties | `left_of(a, b, layers = [...])` and `above(a, b, layers = [...])` in Stick; `order(first, second, relation, layers = [...])` and `left_to_right`/`top_to_bottom` in a script; the graph's own orders |
| Where a shape stands by a matched group's gates under the same metal | a coordinate, the objective's within its bounds | bounded by `same_metal(devices, coverage = ...)` and the keep-off, never stated as a value |
| Other nets' routing off a group's gates | kept off where the group asks for no unrelated conductors, within the rule's 1 % of a member's gate area | `allow_unrelated_conductors(devices, why = ...)`, the group's keep-off waived for this layout's routing, with its reason; a placed block's group by its members' paths, `"X1/M1"` |
| Other keep-outs | none | `same_metal(devices, coverage = "none")`, `keep_clear(row)` / `keep_clear(first, through = last)` (in a script, `keep_clear(first, through = ...)`), `shield(net, by = ...)`, `spacing(a, b, times = ...)` |
| Spaces between nets | Ledare's relaxed space | `allow_min_space(nets = [...], layers = [...], why = ...)`, `spacing(a, b, times = ...)` |
| Wire widths | the least (widened by G13 up to the PDK's relaxed width where room allows) | `min_width(nets, nm, layers = [...])`, `no_widening(nets = [...], layers = [...], why = ...)` |
| Coordinates | the objective's within their bounds | none as values: the IR states no coordinate, and statements bound them, `max_centre_distance` two columns' x, or two joins' heights, at most a distance apart (the graph's `Distance`) |

The orders that a graph leaves out, a diagram's or a script's, are completed in
the solve by the IR's rule, of which neither states anything: where two objects
need an order, the solve takes any relation that keeps them apart, either left
of the other or either below the other, wherever the client draws them,
preferring none: where all else ties, by line first, by line the earlier of the
two in the graph's order above the later first, left to right the earlier left
of the later first, each choice held alike with its images under the graph's
correspondences. An order names objects, so none keeps a shape drawn before the
routing that no placed object holds from another: the proof lacks such a pair
(`Unproven`). Such an order keeps apart the two objects' own shapes, a wire's
but not its ends' pads, which the proof checks on their own; of a straight run
of several wires, the run's, named along it by its wire that faces the other
object. A block that means a relation that the graph leaves open, as where its
specs need one, states it with `left_of` / `above` in a diagram or
`order(first, second, relation, layers = [...])` in a script (the IR's
`Ordered`), its relation `"left of"`, `"right of"`, `"below"` or `"above"`, on
`layers` where it names them, as a graph's own order does, which the solve holds
at that side among the orders that the graph leaves open, found as if it weren't
stated, or on its own, on its layers, where the differences leave the pair none
of the completion's relations, which keep the two apart on every layer that they
share; the first request fails on it, naming it among the constraints that can't
all hold, only where it can't hold. A larger pad's side of a shape that it comes
near is `side`'s in a procedural layout (IR `Sided`; Stick has no `side`
statement and reports the chosen side), as an order holds more than the pad and
the shape. The lowering reports the orders that the solve took but for the
meetings of a landing with its net's metal, which no statement says, every
stated one that it held among them, as `order` would state them, each open or
forced and stated or not (`Drawn.choices` written for the block's own drawing by
`--drawn`, and `--choices` for a Stick drawing, `OrderTaken`); one that pins an
order that the solve took holds what that order holds.

A drawing reports the value that it took of each room, order, pad's side and
gap, keyed by the graph's and the rows' names (lowering.proto's `Choices`, on
`Drawn.choices`): `--drawn` writes the block's own `Drawn`
(`DrawnLayout.lowered.choices`), `--choices` writes one Stick drawing's
`DiagramChoices` in the diagram's names to the supplied path, and the
`<block>_<pdk>_choices` target and `DrawnLayout.choices` gather the block's and
subcells' reports, so that a client pins one by the statement of its kind.
Stated back so, the report draws the same shapes (the drawing's lowering cases'
`stated_tests.rs` and `stick_requests_tests.rs`, and the derived-gaps tests of
the Stick cases and of the blocks' layouts), each choice then reported as
stated, or, a side, not reported, as a stated side leaves its pads no side to
choose:

| Reported | Its key and its value | The statement that pins it | Exact |
| -- | -- | -- | -- |
| A room (`RoomTaken`) | its choice's name (`CutChoice.name`), the groups in the graph's order and then each via whose one cut a statement gives, of each choice that draws a via; the vias that it draws, each once, in the choice's order, a via that two of a drawing request's choices name in the later's room, which the drawing draws it by, each with its net and the cuts of its stack that a connection has alone at it; the way taken, `"x"`, `"y"` or `"one"`; what narrowed its ways before the solve, whether its options take every way: `"auto"` every way, `"stated"` fewer, one as a statement narrows it, or as a drawing request's decision may offer it with no statement; the group that its vias form without statements (`free`); and whether the first request's statements give it, naming each of its vias (`two_cuts`, `single_cuts`' `at`), its mode aside (`stated`) | In Stick, `cuts = "two_x"`, `"two_y"` or `"one"` on each join (or `single_cuts(nets)` for whole nets); in a procedural layout, `cuts = "two_x"` or `"two_y"` on each via word for two cuts and the block's `ledare.SingleCuts` parameters for one cut; as `statements.py` helpers (IR `TwoCuts` / `SingleCuts`), `two_cuts(at=its vias, along=its way)` and `single_cuts(its vias' nets, at=its vias, why=...)`, of each room that no statement gave | Two cuts, yes. One cut: the shapes are the same, but each via is then a choice of its own, of the group that it forms without the statement, and its connections are the block's, which the cell's records of single cuts, the objective's count of connections by one cut and the sign-off's rating of them change. A room whose group a statement of single cuts split, its `free` another name than its own: only while that statement stays |
| An order (`OrderTaken`) | as `order` states it, its two items, its relation and its layers the completion's own, in the drawing's order of its orders; `open` where its pair was among the completion's candidates of two or more relations (`Candidates.pairs`), of the last pass that completed the orders, though the differences may leave the solve one of them; `stated` where a statement of an order gives it, its pair, its side and its layers alike, however it is spelt | In Stick, `left_of(a, b, layers = [...])` or `above(a, b, layers = [...])`; in a procedural layout, `order(first, second, relation, layers = [...])` (IR `Ordered`, `statements.py` helper `order(first, second, relation, layers=...)`), of each open order that no statement gave | Yes |
| A pad's side (`SideTaken`) | its via, its pads' layer, the item that owns the shape that a pad comes near: a node or a segment of the graph's, a straight run of several segments by its first, a native object that holds the shapes drawn before the routing, or `"existing geometry"` for those that none holds; and the shape, by its place among the item's shapes drawn before the routing there, row by row and then by their rectangles' left, bottom and right edges, as `side` names it, the same in the first request and in the drawing request, however the rows' placement draws a guard ring's pieces again, where the item holds several, else None; each key once, of the pads whose side the decide pass's solve chose among two or more that its discovery problem left them, in the graph's order of the pads and the shapes; and the side, `"left of"`, `"right of"`, `"below"` or `"above"`, the via that the item, the first of the four that every pad of the via on the layer stands on of the key's shape, or of a routed item's every shape there, which a statement of it holds apart; where an item's shapes on several layers leave no side in common, the side that the solve held of the key's first pad and shape | In a procedural layout, `side(via, other, relation, layer = ..., shape = ...)` (IR `Sided`, `statements.py` helper `side(via, other, relation, layer=layer, shape=shape)`), of each side reported; Stick reports the chosen side | Yes: the statement holds each of the via's pads on the layer apart from the shape, or each of a routed item's shapes, by the space that the choice keeps, in the decide and the draw passes and the builds of a room, in place of the choice |
| A gap between rows (`GapTaken`) | its upper row's and its lower row's names and their frame's, `""` where one frame is placed, each frame's in turn, top to bottom; its nm, from the lower row's envelope's top to the upper's bottom where the drawing stands them, a drawing request's rows as its caller placed them again; and the gap as the first request's rows state it between the same two rows, open where it is `at_least`, pinned where they stand the rows where they state none; refused where the drawing stands two rows neighbours in a frame where its first request doesn't, whose gap no statement gives | `exact_gap(upper, lower, nm)` (`place_rows`' or a frame's `gaps`, the gap pinned at its nm) | Yes |
| A gap between frames (`FrameGapTaken`) | its left frame's and its right frame's names, left to right; its nm, from the left frame's envelope's right edge to the right one's left edge; and the gap as the first request's rows state it | `exact_gap(left, right, nm)` (`place_rows`' `gaps` for frames, the gap pinned at its nm) | Yes: the drawn gap is at least the required gap, which a pinned gap's larger of the two keeps |

Neither a gap's names nor an order key the report, which may hold two alike, as
a room's gaps' names may (`RowGap`); a room's key is its choice's name, and a
side's its via, its layer and its item. The way of each via's cuts, by via, is
its room's (`Choices.ways`).

`routing.pins.pinning(choices, why=...)` gives the `statements.py` records of a
report by this table (`Pins`, its fields the report's): each room that no
statement gave (`RoomTaken.stated`), in the report's order, a `two_cuts` or
`single_cuts` record of its own, at one cut for the reason `why`; each open
order that no statement gave (`order`); each side (`side`), which the report
gives only where the solve chose it; and each gap pinned at its nm, each frame's
by the frame's name, `""` where one frame is placed, as the rows' placement
(`rows_placing`, `declarations.proto`) takes them. A room or an order that a
statement gave is the layout's own, which it states already; a room of one way
that none gave, as a drawing request's decision may offer, is pinned as any
other, as its mode counts options alone. Read from a layout drawn with its
choices open, those pins go either into a request (`Pins.statements`, serialized
as `statements.proto` and applied by `draw_lowering` / `statements::stating`
before the routing is lowered, and the gaps to `rows_placing`) or back into the
layout's source in its own syntax — in Stick, `cuts` on joins, `left_of`/`above`
and `exact_gap` (Stick has no `side` statement, so it only reports chosen
sides); in a procedural layout, `cuts` on via words, `ledare.SingleCuts`
parameters, `order`, `side` and `exact_gap`. The lowering states none of them
itself.

A matched group that asks for no unrelated conductors (GF180MCU's MP.10) has
other nets' routing kept off its members' gates, all of a member's crossings
within 1 % of its gate area together, less what other nets' metal, or diffusion,
taps and poly of a net, drawn before the routing covers there; the drawing holds
each member's union where it stands the rows. Where a block's construction can't
keep it so, it states `allow_unrelated_conductors(devices, why = ...)`, naming
the group by all its members, with its reason: the lowering then keeps nothing
off those gates, the matching test still measures the group, and the sign-off
table lists the reason with it. A block that a parent's rows of cells place has
its groups held so too, from the rows' records of them, by default: within what
of the 1 % the block's own drawing leaves, and where that drawing already falls
short of it, the parent's routing adding nothing, on every layer, as a parent
routes over a block on `m1` to `m5` ([layout.md, Fill](layout.md#fill)). The
parent names such a group by its members' paths, `"XC/M1"`, to waive its
keep-off or to state the same metal of it, which measures the finished group's
whole coverage, the block's own metal among it.

## Lowering boundary and limits

Plan large layouts as [subcells](layout.md#subcells) so each part has its own
lowering. Work can grow steeply with the number of interacting shapes, the
separation constraints between them and the choices left open. The metric
solver's budgets below cover its search. Lowering also spends time building
constraints and preparing separation proofs and conflict explanations. A device
count alone gives no reliable size limit.

A solve near a build's work limits, which a small edit tips between drawing and
failing, needs fewer open choices: subcells first, then statements of the
choices that matter, the rooms of vias' cuts and the gaps between rows as a
drawing that finished chose them (for a stick diagram, its
`<block>_<pdk>_choices` target writes each as its statement;
[layout.md](layout.md#drawing-a-block-from-its-stick-diagram)).

In one downstream GF180MCU CDAC experiment, the flat 256-unit layout's drawing
action took 228 seconds, with a profile of lowering dominated by conflict
explanation work. The tiled version's eight 32-unit subcells each lowered in
about 0.6 seconds, and the block's own lowering took about 12 seconds. Use these
figures as a starting point for measurement. Time a representative tile and the
parent with the intended number of tiles. The parent still places the cells and
checks its routes against their geometry, so fast tiles can leave a slow parent.
See
[Partitioning a large array](procedural_layouts.md#partitioning-a-large-array).

The input graph has explicit connectivity, layers, directions, orders, withins,
distances and point correspondence. Lowering binds named terminals and objects
to placed geometry. Coordinates are integer grid values. Difference constraints
handle ordinary orders, withins and distances, and a problem of them alone is
solved exactly, past the metric's box too, without a solver: the least wire
length, by the least-cost flow of its dual, and among its optima each coordinate
as low as it can be, which is what the metric's tie-breaks below give. Reflected
correspondence, boundaries and the same metal's choices use a bounded integer
metric solve. Among its optima, it pulls in each edge that a boundary reaches as
far as it goes, then breaks the remaining ties by minimising each variable in
turn: the cell's edges and the reaching junctions' pulls first, then the
coordinates in the graph's order, the order in which its client writes its
things, which for a script is the order of its calls, and then the rest by name;
the binaries that place a coordinate break no tie, as the coordinates decide
them. The decide pass's one solve breaks them after its rooms', orders', gaps'
and sides', and the drawing draws its point, solving nothing. So renaming an
object moves nothing; reordering what writes them may. Metric compaction and its
tie-breaks may choose dimensions, but clearance proofs query the original
constraints, with each choice's option that the point stands in
(`Constraints::settle`), rather than treating a chosen optimum as an author
order. The metric solver, CP-SAT on one worker with presolve but without its
dual reductions, behind a native boundary (`routing/lowering/solve/cpsat.h`),
runs a solve's levels in one call, each solve after the first from the point
before it, within 50 of its deterministic units for each level of a solve and
each query (10 for each solve of a conflict's narrowing, or less where the work
limit is less), 100,000 conflicts for each search of a solve and 200 units a
metric's solves in all, a build's limits, which only a tool that a designer runs
raises, and its point is checked with exact integer arithmetic before Ledare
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
rows to a conflict shares the budget, each of its solves held to a fifth of the
work limit, 10 units at a build's, as a search that finds no more conflicts can
grow its memory with its work; its trials of a drawing's frames and items whole
may take half of the budget that it starts with, and 32 trials a level, so that
half is left for its rows; one that stops gives the rows that it has so far,
saying so. It checks the sum that a conflict without binaries reports in exact
arithmetic. A solve that meets a limit raises `metric.WorkLimit`, an
`OutOfBudget` where the limit is the budget, which holds what spent the work:
the pass whose metric met it (`pass_`, `"single_cut"`, `"decide"`, `"draw"` or
`"room"`), the level or the query whose solve met a solve's limit (`what`), the
limit at its value (`limit`, `failures.Limit`) and what each kind of the
metric's calls of CP-SAT spent, the work that the metric carried in from those
before it among it (`spent`, `failures.Spent`: solves, clearance queries, points
within half the box and conflicts' narrowings, each with its calls and units).
Where the pass's solve or its proof met it, it holds too what the pass left its
solve to choose (`open_`, `failures.OpenChoices`, None where something else met
it, as a room's search of its gaps), by the graph's names: the choices of vias'
cuts that the solve keeps more than one option of; each pair whose order the
solve chooses, by its two items, with how many relations it had, in the graph's
order, and the pairs grouped by the IR's kinds of their items, either way round
(a node's kind, `"segment"`, or an object's role, `"bound"`, `"rail"`,
`"metal"`, `"support"`, `"object"` for one of no row), the most pairs first; the
gaps between rows and between frames that the solve widens; and the choices of
its own: the pads' sides, the frame clearances (two frames' shapes' sides and a
pinned gap's larger of the stated gap and the rules'), the places by a matched
group's gates (a side of a gate kept off, or a place over the gates under equal
coverage) and the latch-up step choices, which several rows may share. Its words
give the advice that applies, in a fixed order, then the same, the three largest
groups of pairs and the others' count, as the current DAC's diagram with every
track freed, held to a work limit of 10
(`stick_draw_report --block=current_dac --pdk=gf180mcuD --diagram=blocks/current_dac/current_dac.stk --free='*' --limits=10,100000,110`),
says: "the decide pass's metric solve of the lengths reached its work limit, 10
of CP-SAT's deterministic units, which applies to each level of a solve and to
each query separately, so that what the one that stopped there would need to
finish is unknown (in all, its 1 solve spent 18.7 of them): it proves nothing of
the layouts that the routing states; to shrink the solve, state each via's cuts
and each gap between rows as a drawing that finished chose them, draw a large
layout as subcells or state an order between two items; the pass left open 379
order choices (204 between a via and a segment, 131 between two vias, 20 between
two segments and 24 between other items), 81 choices of vias' cuts, 15 gaps
between rows, 780 pads' sides of shapes and 12 places by matched groups' gates".

A work limit applies to each level of a solve and to each query separately. A
solve runs the objective's levels in one call, so the units that it spent are
those of all its levels, the earlier ones' and then the stopped level's, which
reached the limit: a solve that spent 12.15 of a limit of 10 isn't a little over
it, and what its level needs to finish is unknown, 17 to 22 units in one block's
measurement. CP-SAT applies a conflict limit to each internal search of a level
or query, and a level may run several, so that its words name the level or query
whose solve met it and say that the limit applies to each search. Stating
choices is what shrinks the solve. On that block's decide pass, which spent 21.1
units with nothing stated, each via's `cuts` as a drawing that drew chose them
brought it to 8.3, each gap between rows as chosen to 10.1 and both to 2.9, each
drawing the same cell; the words name, each where it applies, the vias' cuts and
the gaps between rows and between frames and subcells first and an order between
two items last, which, like a gap between frames, wasn't measured. The
single-cut pass models every via with room for one cut, frees every gap and
opens no choice among ambiguous orders, so its advice is subcells alone. For a
stick diagram the `<block>_<pdk>_choices` target holds what a drawing chose,
from a version of the diagram that drew, with the statement that states each
where it has one
([What the lowering chose](layout.md#drawing-a-block-from-its-stick-diagram)),
as the failure's note says too.

The drawing program locates lowering failures at the diagram's or script's
places through `draw/failure_words.rs`'s `located_with` (and `located`), which
also reports a conflict's room against the diagram's gap statements at their
lines while keeping the failure's and room's records intact. As a separate
Python client API, `ledare/layout/stick/diagram.py`'s `located` and the Python
failure classes (`ConstraintError.located` and `noted`, `Unproven.located`,
`Unanchored.located`, `BoxDependent.located`, each name given to the client's
`locate`, and `WorkLimit.noted`, whose words name nothing, so that the client
lists what its pass left open after them) perform the same locating: each gives
the failure of the same class with the same records and limits; a name in a
statement that a reason quotes keeps its words, and the lowering's message
refuses such a failure as the client's (`messages.failure_of`). A conflict's
room a Python client may say in its own words too (`ConstraintError.located`'s
`room_words`, which gives None for a room that it doesn't say), with the room's
records as they were.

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
takes as one conductor (two via pads on one run, or either side of the axis,
where what joins them between is less tall than they are), and between a via pad
on a run that leaves a native pin and the native metal that holds the pin, and
between an access's pad and other native metal of its net that it faces across
its lane, each only where the gap is under the spacing, while preserving the
chosen construction, and none narrower across the gap than the layer's least
width. The proof holds a routed shape the layer's space from every shape of its
net that it doesn't take as one conductor, drawn before the routing too: a shape
drawn before joins the pins whose terminals lie on its native piece (the shapes
of its net and layer that touch it, in turn) and what of the routing, a fill
aside, stands at them on its layer (`native_joints`); an access's landing pad
and escape are joined to every piece of their net on the landing's layer, so a
fill there may join on that layer pieces that the graph joins only through
another layer, one net's, as the fill between an access's pad and other native
metal of its net does. A routed cut keeps the cut layer's space from every cut
drawn before the routing. Where the two are one, the lowering fills a notch
between them as between two routed shapes; where the net alone joins a landing
to a piece, not the routing on that layer, the completion keeps the two apart or
has them share the layer's least width along x or y, so that no gap too narrow
to fill nor a corner is left (`SpatialOrder.meets`, which the reported choices
leave out, as no statement says it); where they aren't one, the completion
relates them as it relates two nets' shapes, where an object holds the shape
drawn before. The proof holds a fill apart from what it doesn't take as one with
it, another net's shapes and those of its own net that it isn't joined to, and a
lack of its proof names the objects whose shapes it joins, so that `draw` can
order them. Where two shapes that it takes as one conductor face each other
across a gap under the space that nothing fills, as a fill would be narrower
than the layer's least width or the gap is beside a fill, which isn't filled in
turn, the proof lacks the two where the solve put them, so that an order can
part them. `draw_finishing` (`finish/connectivity.rs`'s `notch_sites`) names a
gap under a conductor's least space between two shapes of one net that face each
other, which nothing fills, of native metal and direct drawing too. `Drawn`
(`lowering.proto`, written by `--drawn` and decoded as `DrawnLayout.lowered`)
reports points, named emitted shapes, normalized run membership and
native-access bounds for inspection, and the objective's levels at what it drew
and its passes' CP-SAT work.

This is conservative modeled clearance, not a complete DRC engine. The proof
also keeps edges on the descriptor's `no_straddle` layers out from under a
capacitor's top plate, including on its own nets: a route is disjoint from a
plate, or encloses the whole plate. Coincident edges and abutment are allowed,
without a capm.10 margin. A capacitor row's bound stands for those layers, so
orders against it can give a route room outside. As with the bottom plate's
space, a missing proof fails; the lowering makes up no detour. Where a capacitor
states how far its decks' bottom plate reaches (`plate_reach_nm`, gf180mcuD's
1.06 µm), the proof holds every routed shape of the plate's layer the
capacitor's space from the plate so grown, within the metal drawn before the
routing that touches it, the plate's own net's and one conductor with it too,
but a segment that runs on from a leg out of the reach within the leg's width,
and the room of each end pad on that layer as it holds a pad; so a via on the
plate itself, or a pad or its room within 1.2 µm of where a leg leaves the
decks' plate, is refused, or steered off where an object holds the plate. A
routed cut keeps a top plate's contact space where it is on the plate cut's GDS
layer, gf180mcuD's via4 0.4 µm from FuseTop (MIMTM.5), and sky130A's via3 0.4 µm
from `capm` by its capacitor's figure, more than its decks ask. Arbitrary
polygon unions, one conductor's wide metal's space, general hierarchy, automatic
layer selection, topology search and placement of grouped or composed row stacks
remain outside this interface. Terminal windows and fixed-object bounds must
describe the actual placed geometry. Inspect the finished cell and run the
normal sign-off checks. A geometrically reflected route can still have unequal
surroundings and parasitics.

A limit of the end pads' rooms: the room that the lowering keeps for the end pad
at a via's cut reads the line's end once, where G13 reads a cell's cuts up to
four times, each reading among the pads that the earlier drew (the crate
`relaxed_pads`'s `end_pads`): one of two cuts side by side on a pad reads the
other's pad at its far station as the line, and pads past it. The room less its
growth can then fall short of G13's pad by up to about 120 nm on each side, on
gf180mcuD where G13's width pass can't widen the via's pad: a 280 nm m4 pad
under two cuts is padded 400, then 520, then 640 nm about the cut, its room 430.
A room that reads again as G13 does moved ten gf180mcuD blocks' layout goldens,
in a first sketch, and left the folded cascode's decide pass past CP-SAT's work
limit, so it waits for an MR of its own, after the drawing's port. Meanwhile G13
keeps the drawing sound: it draws no pad that the finished cell has no room for,
skipping it with the reason that its outcome records, as beside a MIM
capacitor's bottom plate as its decks grow it ("the MIM plate's space", Commit
db73c5ca4), and the deck's DMF.5 rating reports the end left without its pad.

A limit that a client meets: beside a row of cells the lowering offers a wire's
side against the whole row alone, left, right, above or below it, so a wire
stands in a seam between two cells, or beside a short cell within the row's
height, only where its joins hold it there (stick_format.md, "Rows of cells"); a
side within the row waits for a parent that needs a wire there.
