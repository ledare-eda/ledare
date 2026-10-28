# Layout

A block's layout generator draws its layout with a `Layout`, which holds the
block's schematic: sizes come from the schematic, every shape carries the
net it belongs to, and `finish` checks the connections before DRC and LVS
run. The result is a `Cell`: data (`ic/ledare/layout/cell.proto`), which
the framework writes to GDS.

A block's transistors are placed in named rows (`layout.place_rows`), or
in frames of rows side by side (`layout.place_frames`), and
routed from [routing pictures](pictures.md): drawings of the wires on the
placed rows, which expand into [authored routing](routing.md). That is a
block's default layout wherever a picture can state its routing; the
inverter's (`ic/blocks/inverter/inverter_layout.py`) is the example that
[writing_a_block.md](writing_a_block.md#layout-generator) walks through.
The automatic rows engine (`layout.rows`), whose routing authored routing
is to replace, draws no block's layout since the last, the Miller OTA's,
drew from pictures (proposals/composition.md, step 7), and its routing is
to be deleted (step 9). A block can mix the ways to draw:

| | For | How |
|---|---|---|
| `layout.place_rows` or `place_frames`, then a picture's `parse`, `expand` and `draw` | Transistors: amplifiers, comparators, mirrors, logic-like cells; and resistors and capacitors among them, or alone | Rows placed from named declarations, with explicit orientations, and gaps normally `auto`, which the lowering widens to the room that the routing needs ([routing.md](routing.md#native-transistor-rows)); rows of resistors and of a capacitor among them (`resistors("R1 \| R2", name="loads")`, `capacitors("CC", name="cc", contacts="left")`); frames of such rows side by side, aligned at their top or bottom rows or at named rows' rails, the gaps between them `auto` too unless stated (`frame`, [routing.md](routing.md#frames-side-by-side)); the picture states the routing, which the lowering sizes and places ([pictures.md](pictures.md)) |
| `Design` calls ([routing.md](routing.md)) | Routing that a picture can't state | Typed wires, vias, paths and orders on placed terminals, lowered alike |
| `layout.rows(...)` | No block's layout now; its routing is to be deleted (proposals/composition.md, step 9) | Rows written in Python, from the top down; placement and routing by net are automatic, and a [plan](#plans) can state the decisions they make ([Rows](#rows)) |
| `layout.instance`, `side_by_side`, `connect` | Blocks made of blocks | Place the blocks' cells, join their pins by net |
| `layout.resistors`, `layout.capacitor` | PDK resistors and MIM capacitors that no row of `place_rows` draws | Drawn at their sizes; placed and wired by the generator |
| `layout.add`, `via`, `wire`, `column`, `route`, `pin` | Anything else: arrays, special wiring | Rectangles on named layers, in nm |

[layout_coverage.md](layout_coverage.md) sets the analog layout techniques
that designers use (common centroid, dummies, guard rings, ...) against
what these ways can express, and how each can be checked. This page
describes the rows engine and its plans (with the pins and the edges
where a parent joins them, which hold for every layout), then blocks of
blocks, passives, shapes, checks and golden files.

## Rows

A block gives `layout.rows` items from the top of the layout down. They
make one stack named `core`:

```python
layout.rows(
    tap("vdd"),
    "M7 M5 | M6 M8",
    "M9    | M10",
    "M3    | M4",
    row("M1 | M2", sd="up"),
    "M0    | M0",
    tap("vss"),
)
```

* A row of transistors is a string, the row string: schematic devices,
  left to right, separated by spaces. A device's fingers (fingers ×
  multiplier) are split evenly between all its places in the rows:
  `"M1 M2 M2 M1"` interdigitates two devices.
* Neighbouring transistors share diffusion where their facing ends are on
  the same net and their fingers are of one width; each is turned to make
  that happen as often as possible. Neighbours of different widths each
  get a diffusion region of their own, with a gap between them, even where
  their facing ends are on one net.
* `|` is the axis of a symmetric layout: each half is drawn from its own
  transistors and the right one mirrored, so names at mirrored places are
  pairs, of one size, or the same device (`M0 | M0`). Mirroring
  maps nets too (M1's drain to M2's), and the routing follows it, so that
  the two sides get the same parasitics. The schematic's symmetric and
  mirrored pairs must be mirrored, and every pair of different transistors
  that the rows mirror must be one of them. Electrical equality is
  declared separately with `ParasiticSymmetry()`. Declare pairs as symmetric pairs if they are a symmetry of the circuit (with the
  pairs of other parts that it needs, which the error names), and mirrored
  pairs (`Mirrored(...)` in `intents=`) if they are mirrored only to match
  them, as a current mirror load is, whose diode is on one side.
* `tap("vss")` is a row of taps for the transistors whose bulk is `vss`:
  substrate taps for NMOS, well taps for PMOS. Every transistor row needs
  one within the PDK's latch-up distance: in its well for PMOS, and without
  a well between them for NMOS. A well tap row needs a PMOS row in its well.
  A well joins the bulks of the rows in it, so PMOS rows on different bulk
  nets need a row outside wells between them; NMOS rows are all on the
  substrate, one net.
* `row("M1 | M2", sd="up")` is a row of transistors with options: here its
  turning, which a row string alone leaves to the rows engine (see
  [Completing a partial plan](#completing-a-partial-plan)); and
  `row("M4 M4 | M4 M4", dummies=1)`, a dummy finger at each end of the
  row's diffusion (each half's outer end, in a mirrored row), which a row
  string alone doesn't have (see [Dummies](#dummies)).
* `crossing("inp")`, between two rows, is no row: it says that the pair of
  nets that `inp` is in, which cross the axis (below), cross it in the
  channel where the item stands, rather than above the rows (see
  [Where a pair crosses](#where-a-pair-crosses)).
* `group(name="pair", columns="clear", rows=("M1 | M2",))` puts rows in a
  group, named, which may hold groups of its own; `columns="clear"` keeps
  other nets' columns off its rows (see
  [Groups and columns kept clear](#groups-and-columns-kept-clear)). A
  group changes nothing else that is drawn.
* A row string holds nothing else: a comment is Python's, after the
  string; each row is an item of its own; and a row of taps is
  `tap(...)`. A string that isn't a row (a second `|`, sides of different
  lengths, no names, several lines, `"tap vss"`) is an error at once,
  after its line: `<file>:<line>: "tap vss": a row string names
  devices; write a tap row as tap("vss")`.
* Items are Python values, so a block can compute them: a helper returns
  rows as a tuple, which `*` puts among the others (`*quad("M1", "M2")`),
  and a parameter can choose between rows. Messages name a row by the
  line of code that wrote it: a row string's line in the call that holds
  it, and the line of the `row(...)` or `tap(...)` that made a row. A row
  string whose line the call doesn't show is named by the call's line and
  its place among the items, counted from 0 (`<file>:<line>, item 3`,
  the fourth item): one that a helper returns behind a `*`, one written
  between two such `*`s, whose place the call doesn't fix, and one whose
  file can't be read or no longer holds the call as it ran. So a helper
  makes its rows with `row(...)`.

### Dummies

`row(..., dummies=n)` puts n dummy fingers at each outer end of the row:
fingers of the end finger's width and length, sharing its outer region,
so that the end fingers have a gate beside them on both sides, as the
others do, and more diffusion beyond them. A dummy's gate is on another
net than the end finger's (unless that is on the bulk too), so the
region they share is as long as between any two neighbouring groups on
different gates: the row's pitch where the gates' heads allow it, and
longer where a head, a contact and its enclosure, reaches past the gates
it joins. That is always the pitch on gf180mcuD, and on sky130A for
gates of 300 nm and more; but at sky130A's 150 nm a head reaches 90 nm
past a single gate, so a dummy is 300 nm from an end group of two
fingers or more and 390 nm from one of a single finger, against the
280 nm between a group's own gates (two dummies, whose head spans both,
are 280 and 300 nm from them). A dummy's sources and
drains are on the net of the region it shares, so that it conducts
nothing, and its gate on the row's bulk, so that it stays off:

* A row that ends on its bulk (the mirror bank's, whose units' sources
  are on `vss` at the row's ends) gets dummies whose terminals are all on
  the bulk, tied where they are: their regions joined to the end region
  on `m1`, and their gates to the outermost region round the row's end.
  They need nothing routed and add no terminal to the row.
* A row that ends on another net (an input pair's, on its tail; a load's,
  on an output) gets dummies whose sources and drains are on that net,
  joined to the end region on `m1`, and whose gates are a terminal on the
  bulk, which is routed as any gate is: straight to the rail of a tap row
  of the bulk that the gates face, or to the bulk's track in the channel
  that they face. The dummies then load the net with their junctions and
  their gates' overlap, and their gates count when the rows are turned.

The rows choose a row's flips to share diffusion as before; a row with
dummies then ends on its bulk where it can, of the ways that share as
often. So a row may end on its bulk only because it has dummies, and its
terminals then differ from what they are without them: the mirror bank's
top row ends on `outd` without dummies and on `vss` with them, and two
fingers whose drain is on the bulk share it without dummies, and their
source with them, so that the row ends on the drain. Dummies at a row's
ends don't reach fingers whose diffusion ends inside the row: at an axis
where the halves' nets differ, or beside a neighbour of another width.
The cell reports the dummies that it draws (`Cell.dummies`, each a
MOSFET of its nets and size, named `dummy1`, `dummy2`, ... by the
layout; `layout.dummies` before `finish`), as the schematic doesn't have
them: LVS compares the layout with the schematic's netlist and these
devices added to it, and the checks that compare its devices with the
schematic's take them as dummies (see [Checks](#checks)).

Block code imports `tap`, `row`, `crossing`, `group` and `Item`, the type
of an item, from `ic.ledare.layout.layout`. The rows engine's tests keep their
corpora of rows as pictures, a line per row with `tap <net>` for a row of
taps and `#` before a comment, which `rows/testing.py` reads into items;
blocks don't write pictures.

Each transistor row has its sources and drains on one side and its gates
on the other, and the rows are turned so that each net is joined in as few
places as possible (or the next fewest, where the straps in a channel would
cross each other's tracks). That, the order of each channel's tracks and of
the columns, and how nets cross the axis, below, are the rows engine's
decisions, which a block can make otherwise: a row's turning in its item,
and any of them in a [plan](#plans). Between rows are channels of
horizontal `m2` tracks; straps on `m1` join each terminal to its net's
track, or straight to the rail of a neighbouring tap row. A net that is in
more than one place gets a vertical `m3` column joining its tracks and
rails. Every port gets a column, which is its pin: over the whole height
of the cell, so that a parent can join it anywhere, or, as a plan can say,
from what it joins to the cell's top or bottom edge, where the schematic
says that a parent joins it (see
[Pins and the edges a parent joins](#pins-and-the-edges-a-parent-joins));
one, if the net crosses the axis, unless its plan pins both of its
columns (see below).

`layout.describe()` describes the rows as drawn, and the errors `finish`
raises end with the description. For the StrongARM on GF180MCU (some
columns left out):

```text
    tracks: outn(X) outp(X) | outn(X) outp(X) | outn(X) outp(X) | outn(X) outp(X)
ntap vdd
    tracks: M1.d M10.d outn(L) outp(R)
pmos M9x1 M7x1 M5x1 | mirrored (sources and drains up)
    tracks: outn(R) outp(L) | clk
nmos M3x1 | mirrored (sources and drains down)
    tracks: outn(L) outp(R) | M1.d M10.d | tail
nmos M1x6 | mirrored (sources and drains up)
    tracks: clk inn inp
nmos M0x1 | mirrored (sources and drains down)
    tracks: tail
ptap vss
column M1.d at x = -3.04 um
column M10.d at x = 3.04 um
column clk at x = 0 um
...
column inp at x = -3.06 um, reaching the bottom edge
column outn(L) at x = -0.89 um, reaching the top edge
column outn(R) at x = 1.45 um
...
column vdd at x = -2.24, 2.24 um
```

Rows are listed from the top. A transistor row shows its places (`M1x6`:
six fingers of M1 in one place), only the left half's if it is mirrored,
its dummies at each end if it has any (`a dummy at each end`), and which
way it is turned. A `tracks:` line is the channel between the
rows above and below it (the first, above the top row): the nets on its
`m2` tracks from the top track down, `|` between tracks, and nets on one
track side by side. A `column` line gives the x of a net's `m3` columns,
and the edge that they reach if they reach only one (a pin's, or a
port's twin's, see [Pins and the edges a parent joins](#pins-and-the-edges-a-parent-joins)).
Nets without a name in the schematic are named after a terminal on them
(`M1.d`).

In a symmetric layout, a net with terminals on both sides of the axis whose
mirror image is another net (the outputs of a cross-coupled latch) is routed
on each side separately, `outn(L)` and `outn(R)`, and its two columns are
joined in the channel above the rows, or in the one where a `crossing` item
or the plan puts it, where it crosses its image (`outn(X)` and `outp(X)`)
on four `m2` tracks by default, above any others there. One net runs on
the lowest track from its left column, steps up to the second just short
of the axis and crosses it there to its right column; the other does the
same turned half a turn, from its right column on the highest track down
to the third and across. Each also runs on the other's tracks from its
columns towards the axis, so that each side's column meets the tracks its
image's does, and the lowest and highest tracks are mirror images. Two nets
that swap sides can't be mirror images where they cross the axis, but they
cross it only on the middle two tracks, which are each other's image turned
half a turn, so the two get the same parasitics (see
[decisions/rows.md](decisions/rows.md)); apart from nets with no image (see below),
the crossings are the only place where the layout isn't symmetric. Each
pair of such nets has four tracks of its own, the pairs one above the
other. If the net is a port, only one of its two columns is its pin:
the left one of the net whose name comes first (`outn(L)`), and the right
one of its image (`outp(R)`), so that the pins are mirror images; the
other column reaches only from the channels it joins to the crossing. A
plan can make both columns of each net pins (`pins="both"`), so that a
parent can join either side without passing through the crossing. A net
on both sides whose image is on one side only, because its other
terminals are in a row that isn't mirrored, has nothing to cross: one
track (`net(X)`) joins its two columns, both pins if it is a port.

`layout.rows` returns what it drew, and where (`DrawnRows`), in nm in the
cell's coordinates, so that a block can draw beside its rows without
reading their pins back out of the cell:

* `bbox`: the extent of the rows' shapes.
* `column(net)`: the x of the net's `m3` columns, from the left;
  `column("outn", "L")` for one side of a net routed on each side of the
  axis. `columns` has every segment's.
* `reach`: the segments whose columns reach an edge of the cell, the
  ports' pins (of a port that crosses its image, the pinned sides') and
  the columns of ports' twins, with how far each reaches: `"full"`, over
  the cell's height, or `"top"` or `"bottom"`, from what it joins to that
  edge. `full` has those that span the cell's height. The others span
  only the channels and rails they join.
* `tracks`: the y of each segment's `m2` track centre, by channel, from 0
  above the top row down, and segment. A crossing's tracks are left out.
* `channels`: by channel, numbered as in `tracks`, the y of its track
  indices from the bottom up, the crossings' included.
* `description`: what `describe()` shows.
* `plan`: the plan drawn, the engine's completion of the items (see
  [Plans](#plans)).

Limits, for now:

* Rows draw only core (thin-oxide) transistors.
* The rows engine turns at most 12 rows of transistors whose turning is
  open; a block with more states the turnings of the others.
* A tap row must be the bulk net of NMOS or of PMOS transistors in the
  rows. PMOS rows next to each other (or to well tap rows) are in one
  well, so they share its bulk net, and all NMOS transistors share the
  substrate's.
* A net whose terminals mirror to more than one net, such as a current
  mirror's gates when the diode is on one side (a five-transistor OTA's
  load, `M3 | M4`), has no image, and neither have the nets it would mirror
  to: those nets are routed as they come, and `describe()` lists them as
  "not mirrored". The transistors are still mirror images where both halves
  share diffusion alike, as a mirror load's do. So that the nets with images
  still have the same around them on both sides, two such nets that the
  rows mirror only to each other (and to themselves) are twins, which
  `describe()` names (the OTA's `x` and `out`): their columns are mirror
  images, both as tall as either needs and, if one is a port, as far as
  its pin reaches (the cell's height, unless a plan says otherwise), and
  so are their tracks, each reaching as far as the other's image, and in a
  channel where only one has terminals, the other has a track there from its
  column. Where twins' tracks in a channel would overlap (each has a
  terminal on the other's side), they are at different heights, each across
  both sides as far as either reaches, and if their straps there all come
  from one row, next to it. The columns of other such nets (a net that would
  mirror to two others, and those two) go where their terminals are, but
  their tracks too reach across both sides, and if their straps there all
  come from one row, keep beyond the tracks of nets with images, away from
  it. Such tracks' straps, though, end at different heights where their
  images' don't, so the nets with images beside them may differ by up to
  about the symmetry test's tolerance. And the straps come first: where a
  strap from below meets another net's from above, the one from below has
  the lower track; of the tracks kept low (overlapping twins' whose straps
  come from below, other such nets' whose straps come from above), the
  others, and the tracks kept high, a track is below one of a group before
  its own only where the straps put it, directly or through other tracks,
  below a track of that group or of one before it. Nothing mirrors such a
  net's column: it can stand beside one net of a mirrored pair's columns
  and not the other's, which can break the pair's symmetry many times over
  (with a mirrored pair at the ends of `no_twins`' row, `x`'s column beside
  `m`'s and not `o`'s made their capacitances to `x` differ by 25 times the
  tolerance on GF180MCU). Keeping columns a few pitches apart barely helps:
  a port's column runs as far as its pin, the whole height unless a plan makes
  it reach one edge, and its field reaches far (see `decisions/rows.md`). Make nets
  with images whose columns would pass such nets' columns or tracks internal
  where they can be, so that their columns stay in their rows (in
  `rows_check_test`'s `above_no_twins`, making `c` and `e` internal took the
  worst difference from 0.38 and 0.47 of the tolerance to 0.12 and 0.06, on
  SKY130 and GF180MCU), and check the layout's symmetry.
* `rows` draws one set of rows, or one plan, per cell, centred on x = 0.
* A channel whose straps from above and below must cross each other's tracks
  both ways round, however the rows are turned, is an error; reorder the
  rows or the transistors in them.

## Plans

Beyond its rules, the rows engine decides six things for a block's rows,
and a **plan** (`Plan`) stores them in each placement `Stack`:

* which way each row of transistors is turned: sources and drains up and
  gates down (`sd="up"`), or the other way round;
* which pairs of nets without a mirror image are *twins*, whose columns
  and tracks are placed as mirror images of each other (the OTA's `x` and
  `out`, above);
* for each pair of nets that cross the axis: in which channel it crosses,
  which pair crosses lower, which net of the pair rises, and so which of
  each net's two columns is its pin, and the crossing's style and pins
  (one column of each net, or both);
* how far each port's pins reach: over the cell's height (`"full"`), or
  from what they join to the cell's top or bottom edge (`"top"`,
  `"bottom"`);
* the order in which the `m3` columns are placed: each goes to the free x
  nearest its terminals, so a column placed earlier stays nearer them;
* each channel's `m2` tracks from the bottom up, in *bands*: a band's
  tracks may share a height (a track index) where they don't overlap, and
  are all above the bands below.

A block draws its rows in one of three ways, all drawn by the same rules:

1. `layout.rows(tap("vdd"), "MP", "MN", tap("vss"))`: complete the items'
   open choices and draw the resulting plan;
2. `core = layout.stack(...)`: complete a stack without drawing, edit its
   local choices, then draw `layout.rows(core)`;
3. `layout.rows(Plan(placement=Stack(...)))`: draw a complete authored plan.

Both item helpers create a stack named `core`; `layout.stack` accepts a
different `name=`. They use the same completion and drawing as explicit
plans. The standalone `stack(name, rows=...)` constructor leaves choices
open: `layout.rows(stack(...))` completes and draws it, and
`layout.plan(stack_or_plan)` completes it without drawing and returns a
`Plan`.

`plan.placement` holds the stack or a `Beside` composition. `core.row("load")`, `core.tap("well_top")`
and `core.group("pair")` select current objects by kind and local label.
Rows and taps are named with `name=`; labels are unique through a stack's
serial annotations. Editors check exact object membership. Keep the returned
plan and use `with_placement` to retain logical node IDs through edits; old
references do not silently retarget. Protobuf stores those IDs and their
allocation history. `describe()` recreates the choices with fresh IDs.

Block code imports the plan's names from `ic.ledare.layout.layout`, the
only module of the layout packages that it may import: the items `tap`,
`row`, `group`, `crossing` and `stack`, `Item`, and `CrossingPlace`, which
`crossing` makes; `Plan`, `Stack`, and its statements `Taps`, `Transistors`,
`Group`, `Twins`, `Crossing`, `Port` and `Channel`, `Seg`, `segs` and
`tracks`, the choices' types (`Sd`, `Style`, `Pins`, `Reach`, `Extent`,
`Columns`), a segment's side (`Part`), `Row` and `CellRow`, `grouped`,
which gives a plan's groups where they stand (`Grouped`), `PlanError`,
and `style_from_proto`, `pins_from_proto`, `reach_from_proto` and
`columns_from_proto` for a block parameter that holds one of the plan's
choices. `print(plan)`, or `plan.describe()`, lists a plan as the code
that makes it, and `drawn.plan` is the plan that `rows` drew, so a plan
written in full can start from the engine's.

### Independent stacks

Use the standalone `stack` constructor for each local picture, then complete
and draw them together:

```python
small = stack("small", rows=(tap("vdd"), "MP0", "MN0", tap("vss")))
large = stack("large", rows=(tap("vdd"), "MP1", "MP1", "MN1", tap("vss")))
plan = layout.plan(beside("stages", small, large))
small = plan.placement.stack("small")
drawn = layout.rows(plan)
placed_small = drawn.stack(small)
```

`beside(name, *children, align="bottom", min_gap=0)` places independent stacks or nested
compositions left-to-right, with bottom or top bounding-box alignment. `min_gap`
is a minimum separation in integer nanometers between adjacent children;
clearances and routing can require more. Nest a composition to apply the
separation to selected siblings. This expresses a physical separation without
fixing the children’s positions or reserving unused routing lanes. Each
stack has its own axis, widths, channels and row count. Fingers are divided
among all a device's occurrences in the module. A completed stack's routing
choices are checked as written; compose partial stacks before completion when
their devices or exported nets depend on the rest of the module.

`DrawnComposition` retains the full plan. A `PlacedStack` exposes its local
`DrawnRows` as `.local`, its translation as `.transform`, and module-coordinate
`bbox`, `pins` and `column(net, part)` values. Select it with a current stack
reference from the completed plan. `with_child(old, replacement)` edits one
composition child; `Plan.with_placement` retains IDs and updates internal
body/tap references. It rejects removed references and stale external ones.

Composed plans store each row/tap's own body region and explicit tap coverage.
Separate stacks keep separate wells even when their bulk nets match. NMOS
substrate service regions do not isolate the shared substrate. `finish`
recognises actual fingers and checks unique row attribution, local reflection,
well membership, contacted tap coverage and the existing row techniques in
each frame. DRC/LVS and extracted matching remain separate required checks.

### Declared connections between stacks

Construct compact accesses against the stack and its named row or tap, then
connect those objects. For example, for two stages with internal net `link`:

```python
source = access("signal", within=first, net="link",
                anchor=first.row("n").terminal("MN0", "d"), exit="right")
sink = access("signal", within=second, net="link",
              anchor=second.row("n").terminal("MN1", "g"), exit="left")
plan = layout.plan(Plan(
    placement=beside("stages", first, second),
    accesses=(source, sink),
    routes=(route("signal", net="link", endpoints=(source, sink)),),
))
```

This excerpt shows the signal only: declare connections for **every shared
net**, including supplies. [`connection_cases.py`](../layout/connection_cases.py)
contains complete examples. A terminal access selects a row occurrence,
device, pin and optional `segment="left"`/`"right"` for a split track. The
expected net is checked against the schematic. It extends that existing m2
track to a finite landing outside the intrinsic local conductors. A tap
anchor, such as `first.tap("ground")`, instead chooses `rail_side`: a short
m1 rail extension, outside via1 and m2 landing at the rail's y. It does not
widen the tap diffusion. Both reserve their full footprint before local
channel and row packing. `balance="local_mate"` adds a reflected stub on the
local mate's net; it requires a mate and outward, noncrossing extensions,
and makes no claim about full-route parasitic balance.

A route has m2 arms and one m3 trunk with via2 landings. Its endpoints must
face one gap between adjacent children. Several endpoints provide fanout.
Missing corridors are created at that gap; missing lanes follow route
declaration order. Authored choices are binding, and completion never
retries a different anchor, order or path. To select the order explicitly:

```python
gap = corridor("gap", within=placement, between=(first, second),
               lanes=("ground", "signal", "power"))
signal = route("signal", net="link", endpoints=(source, sink),
               corridor=gap, lane=gap.lane("signal"))
```

Include `gap` in `Plan.corridors`. To reorder an existing completed corridor,
use `plan.with_corridor(gap, replace(gap, lanes=(...)))` with its current lane
objects; `with_access` similarly rewrites route references after an access
edit. `Plan.with_placement` rewrites row/stack references by retained identity.
Old external references remain stale. Serialize a completed plan with
`to_proto`; `describe()` recreates its choices with fresh identities.

Nested joins support the boundary leaf stacks facing the gap. A hidden
interior access cannot cross another child implicitly. Routes through more
than one gap need explicit intermediate accesses and routes; the general
child-export/path API and instance attachment demands remain future
work. Geometry added afterwards does not trigger replanning.

With declared connections, internal nets are no longer exported as local
full-height pins. Actual root pins keep their declared reach to the final
cell envelope, including later geometry, whether or not routes are declared.
`finish` checks the declared landing, mate, route,
via coverage and clearance from the cell's actual shapes, including later
obstacles, including transformed child-instance shapes. Opaque external GDS
provides only its exposed pin geometry to this check. A different same-net
connection cannot substitute for a required path. DRC/LVS and extracted matching remain separate checks. A composition
without connection declarations still exports shared nets for explicit
metal wiring, as in [`composition_cases.py`](../layout/composition_cases.py).
Shared wells remain a later slice in [groups.md](proposals/groups.md).

### Declared passive attachments

A composed plan can place intrinsic passive drawings beside its transistor
stacks, with their terminal geometry, via pads and clearances known before
packing:

```python
rz = resistor("RZ", flipped=True)
cc = capacitor("CC", contacts="left")
compensation = passive_stack("compensation", cc, rz).join(
    cc.terminal("a"), rz.terminal("b"),
)
feedback = access(
    "feedback", within=compensation, net="y",
    anchor=rz.terminal("a"), exit="left",
)
```

Include `compensation` as a child of `beside`, `feedback` in `Plan.accesses`,
and a route joining it to a facing stack access. Declare the other passive
connections too, including resistor body returns. The `attachments` fixture
in [`connection_cases.py`](../layout/connection_cases.py) and the plan of
[`miller_ota_routing_test.py`](../../framework_tests/miller_ota_routing_test.py),
the composition that the Miller OTA's layout drew on gf180mcuD until it
drew from pictures, are complete examples.

`passive_stack` orders devices top-to-bottom. A straight join aligns its
adjacent terminal centres in x and connects vertically on their higher metal;
without a join, device centres align. A side access extends on the terminal's
native metal and descends to m2 outside the intrinsic geometry, respecting
capacitor-plate clearance. The existing ordered corridor tree joins that
bounded landing. The library reports conflicts instead of searching for a
different terminal or path.

Both terminals of a MIM capacitor cannot currently exit toward the same
neighbour: the straight native-metal paths cross a terminal strip and their
side landings overlap. Changing the contact side or corridor lane order does
not resolve that local conflict. The series-RC example uses a vertical join
for one capacitor terminal and a side access for the other. A local detour
for two same-side accesses remains a future construction; this one reports
the conflict.

Select current objects with `placement.passives(name)` and `bank.device(name)`.
`bank.with_device(old, replacement)` rewrites its joins; carry the edit into
the plan with `Plan.with_placement`. Serialization and stale-reference checks
work as for rows. `DrawnComposition.passives` exposes the passive frames, and
`frame(current_reference)` selects either kind of frame.

The final cell includes the passive envelope before root pins are extended.
The checker verifies actual device geometry, joins, accesses and substrate
contacts. Passive frames do not provide substrate isolation. This first
construction supports upright/flipped resistors, MIM contact-side choices and
straight adjacent joins. Ports present only on passives are rejected: root
pins currently require transistor-stack columns. Existing imperative passive
placement remains available for other layouts.

That plan's [routing
regression](../../framework_tests/miller_ota_routing_test.py) shows six
resized layouts of the Miller OTA's schematic repaired by editing lane order,
choosing another named tap or same-net terminal, or flipping a resistor. Each
edited plan passes DRC and LVS after serialization. These are authored
alternatives; completion never retries them automatically.

### Default column priority and manual control

When completing an open stack, the generator reads the schematic's local
`Sensitive` and `Aggressor` classifications, including bias/clock role defaults.
It orders sensitive units first, unclassified units next, and aggressors last.
A segment and its mirror image or twin are one unit; sensitivity of either
member takes precedence over aggression. Within each class, paired segments
come first, then longer reach (ports rank as spanning every row), then segment
name. Nets without a column in a stack have no effect there.

This is a deterministic first attempt. The ordinary column placer still uses
the nearest legal x, so priority promises no physical adjacency, separation or
improvement in circuit behavior. Use `shield` and `spacing` for physical
requirements. The resulting order is stored in `Stack.columns` and exposed by
`describe()` and Plan serialization.

A completed or authored plan retains its order. To replace a generated order,
edit the stack with `with_columns(...)` and carry it into the plan with
`plan.with_placement(core)`. That order is placement priority, not a physical
left-to-right sequence. Drawing and revalidating a completed plan never apply
the default priority again. All existing validation and physical checks still
apply; see [An edited plan](#an-edited-plan).

### Completing a partial plan

Items are a partial plan: the plan's rows, each row's turning stated or
open and its dummies, and the places where pairs cross, and nothing else.
A row string leaves its row's turning open and has no dummies, and
`row(..., sd=..., dummies=...)` states them; the engine never adds
dummies to a row; a
`crossing` item states the channel where a pair crosses, and may state
which of its nets rises and its pins (`crossing("inp", rising="inn",
pins="both")`); the twins, the other crossings, how far each port's pins
reach, the columns' order and each channel's tracks are open. The rows
engine completes the plan: it keeps what the items state and decides the
rest.

* **The turnings.** It tries the ways of turning the open rows, those
  that join nets in the fewest places first, each stated row turned as
  stated, and takes the first of up to 256 whose channels' straps can be
  ordered and that leaves room for every column. These are the ways of
  turning every row, in the same order, less those that turn a stated
  row otherwise, so stating a row as the engine would turn it changes
  nothing. The 12 rows that it can turn count only the open ones.
* **The crossings.** Each pair that a `crossing` item names crosses in
  the channel where the item stands: after k rows, channel k. Of two
  items in one channel, the higher one's pair crosses above the other's.
  The other pairs cross in channel 0, above the top row, in the order of
  their names, below any that an item puts there. Of each pair, the net
  whose name comes first rises and has the left pin, unless the item says
  otherwise. An item whose net crosses nothing, a second one for a
  pair, or one whose `rising=` isn't in its pair, is an error after its
  line, before any turning is tried.
* **The rest.** The twins, the columns' order and each channel's tracks,
  decided for those turnings and crossings as for any rows, and every
  port's pins over the cell's height, whether the schematic declares the
  top edge, the bottom or none (the rows refuse the left and right).

So a block that wants a row turned otherwise states its turning, and gets
the columns and the tracks decided for it. The preamplifier's tail row
with its sources and drains up, on GF180MCU (the preamplifier's one PDK),
where the engine turns them down:

```python
layout.rows(
    tap("vdd"),
    "M3 | M4",
    "M1 M2 | M1 M2",
    "M2 M1 | M2 M1",
    row("M5 M0 | M0 M5", sd="up"),
    tap("vss"),
)
```

The tail row's sources and drains, on `tail`, `vss` and `ibias`, then
face the channel above it, and the engine orders the columns and every
channel's tracks for that turning. Turning the row of the completed plan
instead, with `core.with_row(core.row("tail"), sd="up")` (name the tail row first),
decides nothing again: the
channel still lists the tracks it had, and validation says which no
longer fit (see [What a plan must state](#what-a-plan-must-state)).
`ic/framework_tests/preamp_plan_test.py` checks both.

`layout.plan(stack(...))` returns the completed `Plan`, which is also
`drawn.plan` after drawing. `layout.plan(plan)` validates an already completed
plan without changing its choices. A stack with open turnings or crossing
places can be completed; other local routing must be either entirely open
or complete. Partially supplied routing is rejected rather than overwritten.
`layout.rows(plan)` draws only completed plans. Storage likewise requires
completed turnings and crossing choices.

### What the library decides

The library draws every plan that validates by the same rules, whoever
made it: they are the contract that a plan relies on. They change only
for a DRC fix, a new PDK or a bug, each recorded in
[decisions/rows.md](decisions/rows.md), and the golden hashes show every layout
that a change moves (see
[Changing what layout code draws](#changing-what-layout-code-draws)).
From the plan, the schematic and the PDK's rules, the library decides:

* **The fingers.** A device's fingers (fingers × multiplier) are split
  evenly between its places in the rows; neighbouring groups are flipped
  to share diffusion as often as they can, and a mirrored row's halves
  are mirror images. A row with dummies ends on its bulk at as many of
  its outer ends as it can, of the flips that share as often (counting
  the axis as shared wherever the net there is its own image).
* **The dummies.** A row's `dummies` stand at each of its outer ends,
  each half's in a mirrored row: fingers of the end finger's width and
  length, sharing its outer region, their sources and drains on its net,
  joined to it on `m1`, and their gates on the row's bulk, tied to their
  outermost region where that is the bulk, and otherwise a terminal on
  the bulk, routed as any gate (see [Dummies](#dummies)).
* **What is routed as what.** A net's mirror image follows from the
  mirrored rows. A net with terminals on both sides of the axis whose
  image is another net is routed on each side apart (`outn(L)` and
  `outn(R)`), and crosses its image in the channel that its crossing
  names if the image is split too, each side's column reaching that
  channel; if not, a track of its own above the rows (`outn(X)`) joins
  its two sides. A segment in more than one place (a channel, or a tap row's
  rail) gets a column, and so do each side of a split net, each port and
  the twin of a net that gets one. A port's column is its pin, which
  reaches as the port's `Port` says: over the cell's height (`"full"`),
  or from the lowest place that the column joins up to the cell's top
  edge (`"top"`), or from the highest down to its bottom (`"bottom"`); a
  port's twin's column reaches as the port's pin does. Of a port that
  crosses its image, only the sides that its crossing pins are pins (with
  `pins="one"`, the rising net's left side and the falling net's right;
  with `"both"`, both sides of each), and another side spans only its
  places. Other columns span the places they join, and twins' the places
  that either of them joins.
* **The columns' x.** In the plan's order, each column takes the free x
  nearest the middle of its terminals, in steps of a column pitch from
  where it would meet another: mirror images, and twins, at x and -x on
  the side of their terminals off the axis; a net that is its own image
  on the axis or as a pair either side of it; each side of a split net on
  its side. A group whose columns are clear takes its span (its rows,
  and the extent of their diffusion) for the columns of nets that aren't
  its own, wherever their extents meet its rows: such a column, a pin
  among them, is free only beside the span, its `m3` clear of it. Which of a pair of mirror images is listed is part of the
  plan: the listed one's terminals decide where the pair goes. Twins go by
  the middle of both's terminals, the other's mirrored, rather than by
  the listed one's alone.
* **The tracks.** Each track spans its straps and its column in the
  channel. Twins' tracks are made mirror images of each other: each
  reaches as far as the other's image, and where the two overlap, both
  span both's reach on each side of the axis. A twin without terminals in
  a channel where its twin has a track gets a track there, the image of
  its twin's, where that reaches its column. The track of a net without
  an image that has no twin spans its reach on each side of the axis. In
  the plan's order, each track goes on the lowest index above the bands
  below, above every earlier track of its band that it overlaps, and
  above every earlier track whose straps from below would meet its straps
  from above; a track and its mirror image or twin share an index where
  they don't overlap.
* **The crossings.** Each on two or four tracks of its pair's own, as its
  style states, above the
  other tracks of its channel, the pairs of a channel one above the other
  in the plan's order. In a channel between two rows, the straps of the
  row above, and those of the row below to the rail of a tap row above,
  pass the crossing on `m1` to their tracks below it (see
  [Where a pair crosses](#where-a-pair-crosses)).
* **The rest.** The rows' heights, the wiring, the tap rows across the
  cell, the implants and wells, the pins, and each row's distance to its
  tap, which shows only once the rows are stacked.

### What a plan must state

`rows` validates a plan before it draws anything, against the schematic
and the ports, in four stages, as each stage's rules assume those before
it. A `PlanError` (in a `LayoutError` that names the block) lists the
problems of the first stage that has any, each after the line of code
that made its statement, if it has one, and ends with the plan. Within a
stage, a few checks wait for those whose rules they assume, so that
their problems aren't merely what an earlier one causes: the taps and
bulks wait until every row names core MOSFETs of the schematic of one
polarity, the taps' reach until the rows' bulk nets agree, and the ports
until the taps are right; a channel's bands wait until it lists exactly
its tracks, and its order against the straps until its bands are right.
The stages:

1. **The rows.** No crossing's place among them, in a group or not, as a
   plan to draw is complete (that problem alone, as the others would
   count it as a row). Each group named once, in letters, digits and
   `_`, its rows a tuple that holds a row of transistors, in it or in a
   group inside it, its extent and columns the plan's choices. The rules
   below are the cell's rows', each group's in their places. One channel
   above each of the cell's rows and one below the last. At
   least one row of transistors; each turned up or down, its dummies a
   whole number from 0; each names one or more, all core MOSFETs
   of the schematic, all NMOS or all PMOS, and a mirrored row as many on
   each side. Each device's fingers split evenly between its places, and
   mirror images of one size and as many fingers per place, each device
   mirrored to one other or to itself. Each tap row the bulk of NMOS
   transistors (substrate taps) or of PMOS ones (well taps), and a well's
   taps in a well with a PMOS row. A row's transistors on one bulk net,
   the rows of a well on one, and the rows outside wells on one, the
   substrate's. A tap row of each transistor row's bulk that reaches it,
   with no well between them for NMOS and in its well for PMOS. Then every
   port on a transistor or tap of the rows.
2. **The twins, crossings and ports.** Twins are two nets without an
   image, each in one pair: any two, not only those that the engine
   pairs. A crossing is two nets that cross the axis and are each other's
   image, each net in one crossing, in one of the plan's channels, and
   every pair that crosses is in one; the crossings are listed from the
   lowest up, those of lower channels (higher numbers) first.
   Each port of the rows is in one `Port`, whose reach keeps the edge where
   the schematic says that a parent joins the port: `"top"` only the top
   edge, `"bottom"` only the bottom, and `"full"` any; a port whose
   schematic declares no edge may be joined anywhere, so its pins span the
   cell (see [Pins and the edges a parent joins](#pins-and-the-edges-a-parent-joins)).
   Mirror images that are both ports (`inp` and `inn`) reach alike, and
   so do twins that are both ports, as their columns are mirror images.
3. **The columns.** Each a segment of the rows, a split net's by its side;
   each segment that needs a column placed once, by itself or by its
   mirror image or twin; none for a segment that needs none; and room
   for each, beside the rows of the clear groups that keep it off,
   within the search's reach (which nothing but other columns bounds
   today, so that no plan of today's blocks lacks it).
4. **The channels.** Each lists exactly the segments that have tracks in
   it, once each, in bands that aren't empty. A segment and its mirror
   image or twin whose tracks don't overlap are in one band, as they share
   an index. A track whose straps from below would meet another's straps
   from above is listed before it, a pair that shares an index counting
   where the first of the two is listed; and the straps can be ordered at
   all. A twin that would have a track only from its column, where its
   twin has terminals, may be listed whether it gets one or not, as that
   depends on the sizes.

Each problem says what is wrong and what would be valid. The
preamplifier's plan with its tail row turned the other way
(`plan.with_row(4, sd="up")`, below) starts:

```text
preamp_9ad5fc6d8b8d: channels[4] (below "M2 M1 | M2 M1"): tail has straps
here but isn't listed; this channel's tracks are ibias, inn(L), inn(R),
inp(L), inp(R), tail, vss
```

The channel was generated, so it has no line of code; the edit put its
line on the row it turned and on the plan.

A plan numbers its rows and channels from the top, as items list rows:
channel k is above row k, and the last is below the bottom row. Rows in
groups count among the cell's rows (`plan.cell_rows()`), each group's
rows in their places, and channels and `with_row` count those; a
problem names a row in a group by its path among the plan's rows, with
the cell's row where they differ (`rows[2].rows[1] (the cell's row 3)`),
and a channel between two rows of a group says which (`channels[3]
(below "M1 M2 | M1 M2", in pair)`). (The
engine's error for rows whose straps can't be ordered however the open
rows are turned, `channel N: ...`, still numbers channels from the
bottom.) A plan's mirrored pairs are checked as items' are, once it is
drawn and before it is added to the cell, each problem after its row's
line and statement.

### An edited plan

In the rows engine's plan of the preamplifier's rows, the inputs cross
the axis below the outputs, next to the supply's rail, which gave them the
layout's largest mismatch (0.317 against 0.310 fF to vdd, 0.58 of the
symmetry test's tolerance, on GF180MCU). To try the outputs there instead,
as the block's picture crosses them (ic/blocks/preamp):

```python
core = layout.stack(
    tap("vdd"),
    "M3 | M4",
    "M1 M2 | M1 M2",
    "M2 M1 | M2 M1",
    row("M5 M0 | M0 M5", name="tail"),
    tap("vss"),
)
core = core.crossings_from_bottom("outn", "inn")
layout.rows(core)
```

The rows, the columns and the tracks are the engine's for these rows at
these sizes, and the crossings are above the top channel's tracks either
way, so the edited plan is valid. The edits:

* `with_row(core.row("tail"), sd="up")` turns the named tail row, and nothing
  else (stating the turning in the items decides the rest for it), and
  `with_row(core.row("tail"), dummies=1)` puts a dummy at each of its ends (a row that
  ends on another net than its bulk then needs its dummies' gates on the
  bulk's track or rail, which validation checks the channels for);
* `with_twins("out x")` gives every pair of twins (the OTA's; the
  preamplifier has no nets without an image, so it has none);
* `crossing("outn", rising="outp")` changes the crossing that `outn` is in
  (and `style=`, `pins=` and `channel=`): with one pin per net, the pins
  follow the rising net, so this puts them on the other columns; a
  crossing moved to another channel goes among that channel's crossings
  where its place in the list puts it, so that they stay listed from the
  lowest up;
* `crossings_from_bottom("outn", "inn")` orders every crossing, each named
  by one of its nets, from the lowest up: a crossing in a lower channel
  (a higher number) can't be named before one in a higher channel, so
  the order it chooses is that within each channel;
* `port("outn", reach="top")` changes how far a port's pins reach;
* `with_columns("outn(L) outn(R) inn(L) inn(R) ibias vdd vss tail")`
  gives the columns' order;
* `with_tracks(4, "inn(L) inp(R) inp(L) inn(R) / ibias")` gives channel
  4's tracks, its bands separated by `/`.

Each returns a new stack, which `layout.rows(core)` draws as edited. When
editing an existing `Plan`, use `plan.with_placement(core)` to preserve its
ID history, then draw that plan.
An edit that names a row, a channel or a
crossing that the plan doesn't have fails at once, with its own line, and
so does one that is wrong whatever the schematic (a segment listed twice,
a net in two pairs of twins):

```text
<file>:<line>: crossings_from_bottom("out", "inn"): out crosses
nothing; the plan's crossings are inn/inp and outn/outp
```

A plan doesn't hold the schematic's nets, so whether the segments of
`with_columns` and `with_tracks`, and the nets of `with_twins`, are the
rows' is for validation to say, when the plan is drawn.

An edit decides nothing else again. Turning a row moves its terminals to
the channel on its other side, so the tracks that the plan lists there no
longer fit, and validation names each that is missing or has none, with
the tracks that the channel has (as in the example above). It can change
which segments need columns too: one that is then in two places needs
one, and one that is then in only one, and is neither a port nor a side
of a split net, has none. (In the tests' `PAIR`, turning the pair's row
`M1 | M2` up sends `t`, its sources, to the channel above it, while the
tail's drains stay on `t` in the channel below, so `t` then needs a
column.) Validation names those first, as the columns are checked before
the channels: a block that turns a row lists those channels' tracks, and
may have to change its columns, too. A block that wants a row turned and
the rest decided for it states the turning in its items instead (see
[Completing a partial plan](#completing-a-partial-plan)).

### A plan written in full

An inverter's, drawn by the rows engine (not the inverter block's
layout), which draws what its items draw:

```python
layout.rows(
    Plan(
        placement=Stack(
            rows=(
                Taps("vdd"),
                Transistors(("MP",), sd="up"),
                Transistors(("MN",), sd="down"),
                Taps("vss"),
            ),
            twins=(),
            crossings=(),
            ports=(
                Port("a", reach="full"),
                Port("y", reach="full"),
                Port("vdd", reach="full"),
                Port("vss", reach="full"),
            ),
            columns=segs("a vdd vss y"),
            channels=(
                tracks(),  # above vdd's taps
                tracks("y"),  # MP's drain
                tracks("a"),  # the gates
                tracks("y"),  # MN's drain
                tracks(),  # below vss's taps
            ),
        )
    )
)
```

A mirrored row is `Transistors(("M5", "M6"), ("M6", "M5"), sd="down")`,
its left half and its right; a pair of twins `Twins("out", "x")`; a
crossing `Crossing("outn", "outp", style="four_tracks", pins="one")`,
with `channel=3` if it crosses in a channel other than 0; a port's pins
`Port("outp", reach="top")`; a segment's label is its net's name, with
its side if the net is split, `outn(L)`. Every choice is stated, as a
keyword, so that a plan draws the same if the engine's defaults change;
a crossing's channel defaults to 0, where every crossing was before plans
had channels, which the library's contract fixes.

A plan states relations, not positions, so it draws at other sizes too,
with the columns and tracks where those sizes put them. A channel's order
follows its straps, though, which move with the sizes, and an order that
holds at one size may not at another. So may its bands: mirror images
and twins whose tracks don't overlap must share a band, and whether they
overlap depends on the sizes too. In the StrongARM as it was before its
PMOS shared one row, the engine's order in the channel below `M9 | M10`
put `vdd`'s track below `M1.d`'s, which two of its size variants forbid.
A plan written in full should hold at every size that its block's
sweeps try, which a sweep over those sizes shows.

A block that offers one of the plan's choices in its parameters declares
the field with the plan's enum, so that a sweep names the choice as a
stored plan does, and turns it into the plan's choice with
`style_from_proto`, `pins_from_proto`, `reach_from_proto` or
`columns_from_proto`. No block offers one now; the Miller OTA
(`ic/blocks/miller_ota`) offered its input pair kept clear of other nets'
columns until it drew from pictures, which state it (`clear`):

```proto
import "ic/ledare/layout/rows/plan.proto";

message MillerOtaParameters {
  ...
  ledare.Stack.Group.Columns pair_columns = 15;
  ...
}
```

```python
def _kept(columns: int, name: str, item: Item) -> Item:
    if columns and columns_from_proto(columns) == "clear":
        return group(name=name, columns="clear", rows=(item,))
    return item

pair = _kept(p.pair_columns, "pair", row("M1 M2 | M1 M2", sd="down"))
```

### Pins and the edges a parent joins

Where a parent joins a port is intent, which the schematic declares on
the port: `out("outp", edge="top")` says that a parent joins `outp` at
the cell's top edge, and `edge="bottom"`, `"left"` or `"right"` at its
bottom, left or right; a port that declares no edge may be joined
anywhere, as the rows' pins over the cell's height allow. The edges are
the cell's own, before a
parent turns it. A port's `edge` is part of the circuit, so a block that
declares one is another module than one that doesn't, with a cell of its
own.

The rows' pins are columns, which reach the top and bottom edges only, so
the rows refuse a port of theirs that the schematic joins at the left or
right, naming it. A routing picture's arrow reaches any edge
([pictures.md](pictures.md#pins-at-the-cells-edge)), as authored
routing's `boundary` does ([routing.md](routing.md#authoring-and-lowering)).

How far a port's pins reach is technique, which the plan states, and
which a block may choose through its parameters: `Port("outp",
reach="full")`, over the cell's height, as the engine plans every pin;
`"top"`, from the lowest place that its column joins up to the top edge;
`"bottom"`, from the highest down to the bottom edge. The column beyond
the places it joins is only pin, which a parent joins at one height: the
rest of it adds capacitance, and couples to the columns beside it. A
crossing's `pins` say which of the columns of a pair that crosses the axis
are pins: one of each net (`"one"`), or both (`"both"`), so that a parent
can join either side without passing through the crossing.

Validation keeps the technique to the intent, and to the layout's
symmetry: a pin that reaches only the top edge where the schematic says
that a parent joins the port at the bottom, or declares no edge, is
refused, naming both; so are a port and its mirror image (`inp` and
`inn`), or twins, that reach differently, as their pins would no longer be
mirror images. A plan whose port `out` reaches only the top, where the
schematic declares no edge for `out`, is refused so:

```text
amp_layout.py:48: Port("out", reach="top"): out's pins reach only the
cell's top edge, but the schematic declares no edge for out, so a parent
may join it anywhere along the cell's height; give it reach="full", or
declare edge="top" on the port in the schematic, if a parent joins it
there
```

`finish` checks both from the drawn cell (`ic/ledare/layout/pinning.py`):
that each port with an edge has a pin that reaches that edge of the
cell, whoever drew it (rows, `column`, `pin` or `connect`); and that the
rows' pins are what their plan states, each reaching its edge and ending
at the other end exactly where its column's last cut to the metal below
has its pad, and on the sides of the axis that its crossing pins.
`describe()` names the edge that a column reaches if it reaches only one:
`column outn(L) at x = -0.89 um, reaching the top edge`.

A parent's `connect` joins pins that reach an edge where they overlap:
side by side, bottoms level, an output's pin that reaches the top from
below the gates and an input's that reaches the bottom from the gates
overlap between them (`hierarchy_test`'s `stages`). It refuses pins that
don't overlap, naming where each runs: an output's pin that reaches the
top and an input's that reaches the bottom may not overlap if one cell
is raised beside the other, where pins that reach the same edge would.

### Stated pin positions

Where a pin stands along its edge is part of the block's layout, fixed
before any parent exists: a parent never changes it, and places the block
so that its pins meet a neighbour's. A block that a parent needs to meet
at a given place states it in its parameters, in a repeated field of the
framework's `ledare.EdgePin` (`parameters.proto`), named `pins`, and
passes it to `layout.pins_at`:

```text
pins { port: "inp" at { nm: -560 } }
pins { port: "inn" at { nm: 560 } }
```

Each place is along the edge where the schematic says a parent joins the
port, in the cell's own frame: x for the top and bottom edges, from the
axis (x = 0) for rows; y for the left and right, from the bottom of the
lowest row's diffusion (y = 0) for rows; for frames of rows side by side
(`place_frames`), the first frame's axis and its lowest row's. `pins_at` refuses a port without
an edge, where a place along one means nothing. The lowering of authored
routing puts the boundary that ends each stated port's exported wire at
its edge there, as a constraint of the block's own solve
([pictures.md](pictures.md#pins-at-the-cells-edge)), and `finish` checks
from the drawn cell that a pin of each stated port at its edge is centred
there. A block has one such field, at the top level of its parameters
message: the framework finds it by its type and refuses a message with
two (one in a nested message, such as a child block's parameters, is the
child's, which drawing the child checks). A layout drawn from parameters
that set it must pass them to `pins_at`, or drawing it fails, so that a layout of the block that can't
place them refuses them rather than ignoring them. A block's parameter
files state the places that the parent it is drawn for needs, as the
StrongARM's do for the SAR ADC's DAC under it
([ic/blocks/strongarm](../../blocks/strongarm/README.md#standing-on-the-dac));
an arrangement for another consumer is a variant of the block
(decisions.md, "A block at other sizes, or for another use, is a variant
of it"), which may state what differs from its block's parameters in
`parameters` (see
[writing_a_block.md](writing_a_block.md#build)), where `"pins": []`
leaves its pins to the lowering though its base's files state them.

### Where a pair crosses

The rows engine crosses every pair of nets that cross the axis in the
channel above the top row, which suits a crossing whose nets are in the
upper rows, as the preamplifier's outputs are. A pair whose nets are in
the lower rows, as a cross-coupled quad's inputs and drains are, then
runs a column on each side from the quad up past every row above it.
Where a pair crosses is technique, which the plan states
(`Crossing(..., channel=k)`, from the top, 0 above the top row) and a
block's items place: a `crossing` item between two rows says that the
pair of nets that its net is in crosses in the channel where the item
stands. The double tail's input pair as a quad, crossing below it, as the
double tail's rows-engine layout drew it until it was removed:

```python
layout.rows(
    tap("vdd"),
    "M11 M9 | M10 M11",
    "M7 M5 | M6 M8",
    tap("vss"),
    "M0    | M0",
    "M1 M2 | M1 M2",
    "M2 M1 | M2 M1",
    crossing("inp"),  # the inputs cross here: channel 7
    crossing("fn"),  # and the quad's drains, below the inputs
    tap("vss"),
    "M3 | M4",
    tap("vdd"),
)
```

A completed plan's crossing can be moved too, with
`plan.crossing("inp", channel=7)`. The library draws each pair on its four
tracks above its channel's other tracks, and each side's column reaches
the crossing there rather than above the rows. In a channel between two
rows, the straps of the row above, and those of the row below to the rail
of a tap row above, pass the crossing on `m1`, under its `m2`. Away from
the axis a strap passes one net on both middle tracks, as its image passes
the other net at the same heights, so the two see mirror images; within
the crossing's steps, about half a micron either side of the axis, a strap
passes the rising net on one track and the falling net on another, which
agree only to first order. In `rows_check_test`'s quads, whose upper row's
gates or tail's straps pass a crossing so, the parasitics that those
straps touch differ from their mirror images' by at most 0.22 of the
symmetry test's tolerance on SKY130 and 0.38 on GF180MCU, and the cases
pass the test on both PDKs. Moving a crossing moves its four tracks from
one channel to another, so the cell is as tall as before; what it saves is
the columns' length. A channel's crossings put the rows on either side
further apart, which can take a row out of its tap's reach, as the taps'
distance check reports, and spread a quad whose rows they are between: the
double tail's, crossing between its rows, has them 8.23 µm apart on
GF180MCU, past the 5 µm that the matching test's compactness allows a
precise pair.

`finish` checks from the drawn cell that each pair crosses where its
plan says (`ic/ledare/layout/techniques.py`): each net of the pair has
`m2` across the axis in its crossing's channel, between the rows above
and below it, which the cell's bands of diffusion and taps give. So the
check holds for a plan that a block edits or writes, as for the engine's.

The double tail and the StrongARM offered their input pairs as quads in
their parameters (`input_pair: CROSS_COUPLED_QUAD`), crossing above the
rows, between the quad's rows or below them (`quad_crossings`), which
their rows-engine layouts drew until they were removed; their READMEs
compare them ("Plain pair or quad"). Next to it, the StrongARM's quad
decided in 405 rather than 588 ps on SKY130, within its limit where
above the rows it wasn't, and the double tail's in 698 rather than
730 ps on GF180MCU. Neither adopted the quad, and the StrongARM's
parameter files said so (`input_pair: PLAIN`): a plain pair is faster
still, in half the area, and what the quad buys, offset under a
gradient, is small: at the gradients that every spec assumes
(`ic/blocks/process.py`, 10 mV/mm and 1 %/mm), the specs' gradient
tests find the plain pair's offset from them a fortieth of its limit or
less (their READMEs' "Plain pair or quad").

### Crossing styles

`Crossing.style` chooses `"four_tracks"` (the default) or `"two_tracks"`,
also stated by `crossing("inp", style="two_tracks")` among the rows or
by an edit, `plan.crossing("outn", style="two_tracks")`. A stored plan
uses `Stack.Crossing.Style.FOUR_TRACKS` or `TWO_TRACKS`, converted by
`style_from_proto` for block parameters.

On two tracks, the rising net crosses straight on the lower track and
the falling net on the upper, each on `m2`, joining each column once.
Their columns need only the ordinary mirror pairs' axis clearance,
rather than the space for a four-track pair's steps. Either style stays
above its channel's other tracks, and pairs of mixed styles stack in the
plan's order. Its channel, pins and ports' reach are independent choices.

`finish` checks the style from the cell's horizontal metal around each
pair's axis tracks as well as its channel. Two tracks give the nets
different surroundings; the extracted symmetry test still uses its
existing tolerances. Choosing the technique grants no exemption. The
StrongARM offered it through `outputs_crossing`, with four tracks the
default, until its rows-engine layout went; its README's "Two-track
crossing experiment" records the
comparison and why accepting intentional asymmetry remains a design
question.

### Groups and columns kept clear

A group holds a run of rows, and states what attaches to them. Its
extent is `"shared"`, the only one so far: the rows around it and its own
are drawn as if it weren't a group, their tap rows, implants and wells
across the cell. Its columns are `"any"`, any net's column crossing its
rows as it would without the group, or `"clear"`: only the columns of its
own nets (its devices' terminals and bulks, and its tap rows' nets) cross
its rows, and the library places the others beside the extent of its
rows' diffusion, wherever their extents meet its rows, whatever their
pins' reach. A comparator's input pair, kept clear of the clock's and
the supply's columns, whose pins span the cell (the StrongARM's rows,
as its rows-engine layout drew them until it was removed):

```python
layout.rows(
    tap("vdd"),
    "M9 M7 M5 | M6 M8 M10",
    "M3       | M4",
    group(name="pair", columns="clear", rows=("M1 | M2",)),
    "M0       | M0",
    tap("vss"),
)
```

A group's rows are items, read as a call's are, so its row strings name
their lines in it; groups nest; and its name is unique among the stack's
named groups, rows and taps.
Select it with `core.group("pair")`; edit it with
`core.with_group(core.group("pair"), columns="clear")`. To wrap a run,
use `core.group_rows("pair", first_row, last_row)` with current row references.
Its name also appears in the rows' description, which ends with a line per
group and its region. A group changes nothing else: its rows, turned and routed as
without it, and a plan whose rows are put in a group that shares, with
its columns any, draws what it drew. An edit that makes a group clear
moves columns that the plan's channels were listed for, so that a twin
may gain or lose a track from its column, which validation names; state
the group in the items, and the rows engine lists the channels for it.

What clear keeps off, and what it doesn't: a clear group's own nets'
columns still cross it, a member's gates among them. A plain pair kept
clear has nothing of another net over its gates. A cross-coupled quad
kept clear still has each input's column over the other device's gates,
which the matching test's "no unrelated metal" counts, as they aren't
the member's own terminals: 16.5 % of each member's gate area in
`matching_test`'s quad on sky130A, clear or not. The columns kept off
stand beside the group, so the cell may be wider, and their tracks
longer: what that costs is the spec's to say after layout, and what it
buys the matching test's.

`finish` checks from the drawn cell that no `m3` of a net that isn't a
clear group's crosses its span, the span that the library keeps clear:
its rows, and in x the extent of their diffusion, every `diff` shape in
their bands, dummies included (`techniques.uncleared`). So it holds for
a plan that a block edits or writes, and a block's own column
(`layout.column`) across a clear group's rows, or over its end regions
beside the gates, is refused too.

A block offers it by a parameter of type `ledare.Stack.Group.Columns`
(import `ic/ledare/layout/rows/plan.proto` in its proto), which
`columns_from_proto` reads, and puts the rows in a group only where the
parameter says clear, so that its layout without it is drawn as before
and keeps its golden hashes; then a sweep compares the two after layout.
The Miller OTA's input pair, until it drew from pictures:

```python
pair = row("M1 M2 | M1 M2", sd="down")
if p.pair_columns and columns_from_proto(p.pair_columns) == "clear":
    pair = group(name="pair", columns="clear", rows=(pair,))
```

The Miller OTA kept its pair and mirror clear, which its README
compares, and its pictures state them clear; the StrongARM offered its pair
kept clear, in its rows-engine layout until it was removed, and didn't
choose it. decisions/blocks.md
says why each chose as it did ("The blocks offer their precise groups
kept clear, and adopt it where it costs little"). A routing picture
states the rows that it keeps clear (`clear`, see
[pictures.md](pictures.md#techniques)), as the low-offset OTA's does both
its quads.

### Shielded columns

`core.shield("ibias", by="vss")` flanks every `ibias` column with `vss`
columns one column pitch to either side, over its full extent, including a
port's reach. It also shields its routing image or twin. `by` must be a supply
or ground port with a tap rail inside each shielded column's extent. Each
shield joins every rail of its net that it crosses, through an `m1`–`m3` via
stack; it adds no channel tracks. Neighbouring victims may share a shield.

State shields on an uncompleted stack, before the column search:

```python
from ic.ledare.layout.layout import stack

core = stack("core", rows=(tap("vss"), *rows, tap("vss")))
core = core.shield("ibias", by="vss")
layout.rows(core)
```

The immutable editor retains rows and their identities. `layout.plan(core)`
completes it; a retained Plan stores the shields in its placement Stack and
lists them in `describe()`. An edited completed plan retains its column and
track orders, which validation checks against the new shields; start from
uncompleted rows when the generator should choose routing around them.

The column search reserves each victim and its flanks together, respecting
clear groups for both victim and shield. The drawn-cell check in `finish`
finds victim columns from their metal, checks continuous shield metal a pitch
away and via stacks to each tap rail in the extent. Removing shield metal,
introducing a gap, or omitting a rail connection fails before DRC and LVS.
In a `Beside` composition, each stack owns its shield declarations. Exported
columns keep their flanks to the composition envelope, which packing reserves
before translating frames. The check reads actual metal in each local frame,
including reach beyond its local bounds; a same-net column in another frame
does not acquire that stack's requirement. Bounded accesses reserve the shield
and its via footprints as part of their intrinsic envelope.
`Sensitive` and `Aggressor` classify nets for measurements; this explicit
layout choice supplies the shield. `Spec.coupling` and the block's behavioral
tests measure its benefit and cost. See [proposals/coupling.md](proposals/coupling.md).

### Spaced columns

`core.spacing("outd", "ibias", pitches=10)` keeps the nets' columns at least
ten column pitches apart wherever their vertical extents overlap, including
pins' reach. Each side accepts one net or a nonempty tuple of nets; every
pair across the sets is constrained. Both sets must be disjoint, each net
must have a column in this stack, and `pitches` is a positive integer.

```python
core = stack("core", rows=(tap("vss"), *rows, tap("vss")))
core = core.spacing("outd", "ibias", pitches=10)
layout.rows(core)
```

The constraint also holds for each pair's simultaneous routing images or
twins. `spacing("outn", "inp", pitches=2)` also keeps `outp` from `inn`;
`spacing(("outp", "outn"), ("inp", "inn"), pitches=2)` keeps every output
from every input. Crossing a pair in another channel does not change which
nets the statement keeps apart. Disjoint column extents may reuse an x.

`Spacing` is exported beside `Shield`. The immutable editor stores it in
`Stack.spacings`, preserving rows and Plan IDs; serialization and `describe()`
retain it. Net order within a set and the order of the two sets do not matter;
identical edits are idempotent and overlapping bounds combine by maximum.
State spacing before completion so the generator orders tracks for the
constrained positions. An edited completed plan keeps its explicit orders,
which validation checks rather than replacing.

The column search reserves spacings, shields, mirror columns and clear-group
keep-outs together. A spacing between a shield and its victim greater than
one pitch is an error. `finish` reads actual `m3` in each local frame, checking
a metal gap of `pitches * column_pitch - column_width` wherever y overlaps.
That is the centre distance for ordinary columns; widened metal, landings and
export extensions must preserve the gap too. It does not trust the placer or
pin coordinates. Connected export tiles count even when their widths or
centres differ from the local column, including `m3` landings reached through
other conductors and vias. Connection paths may leave and re-enter the frame's
x projection; only `m3` overlapping that projection is measured. In a
composition, each stack's same-net columns retain their own constraint.
The mirror bank's column-spacing replay used this API and measured its
transient, loading and matching trade-off (decisions/rows.md, "Column
spacing's evidence gate is met by a transient/matching trade-off").

## Blocks of blocks

```python
@layout(schematic=buffer)
def buffer_layout(p: BufferParameters, layout: Layout) -> None:
    layout.side_by_side(
        layout.instance("X1", inverter_layout),
        layout.instance("X2", inverter_layout),
    )
    for net in ("vss", "a", "mid", "y", "vdd"):
        layout.connect(net)
```

* `instance(name, generator)` places the layout of schematic instance
  `name`, made by `generator` from the parameters the schematic gave it.
  Move it with `move`, `place` and `orient`.
* `side_by_side(*instances)` places them left to right, bottoms level, as
  close as the rules between their shapes allow (e.g. their wells' space).
* `connect(net)` joins the instances' pins on `net` with a horizontal `m4`
  wire across them, at the lowest height clear of everything drawn so far
  (by the rules' spaces, from shapes of its own net too unless it joins
  them), with vias down to each. If `net` is a port, the wire spans the cell
  and is its pin. Connect after placing every block and device.

The contract between levels: cells drawn with rows use `m1` to `m3`, with
pins on vertical `m3` columns over their height, or reaching the edge
where the schematic says that a parent joins them; `connect` uses `m4`
over them, at a height that every pin it joins reaches. A pin shorter than
the pad of the via that `connect` lands on it, such as an `m1` run of the
least width, holds `connect`'s via at no height: `connect` refuses it,
naming the pin, its height and the pad's. A cell placed in another is
drawn once however often it is used, and LVS compares each cell with its
own subcircuit. A block may offer parameters that change only its layout.
Independent hierarchies may choose different layouts of the same circuit;
`finish` checks that every module has one layout within the hierarchy it
finishes, including nested blocks. Equal cells share one library entry;
different cells of one name fail before the connections are checked. A
block whose pins are `connect`'s `m4` wires can't be joined by `connect`
one level up yet.

### Cells that abut their neighbours

Blocks compose the way a designer composes them by hand. A child's layout
never depends on its parent: its pins are where its own layout puts them,
reaching the edges where its schematic says a parent joins them, at
places that its parameters may state ([Stated pin
positions](#stated-pin-positions)). The parent adapts locally: it places
the children, moving and mirroring them, so that their pins meet, or
draws a short route of its own between pins that don't line up. Nothing
is solved across the hierarchy.

Pins meet best by abutment, the children edge to edge with nothing
between them. A cell drawn for that says so, naming the sides, before its
routing is drawn:

```python
layout.abut("top", "bottom", "left", "right")    # the StrongARM's
layout.abut("top", "bottom")
```

`abut()` without sides is refused: a side keeps its margins only where
the routing places that edge (a picture's arrow reaches it), so a cell
names the sides where it meets its neighbours.

It then keeps every shape its margin from those edges
(`abutment.margins`): half its layer's spacing, or, for a shape that needs
more space around it (wide metal, a MIM capacitor's bottom plate), what it
needs less the half that a neighbour's narrow shape keeps. So two such
cells keep the rules' spacing across them, but for the shapes that are to
meet a neighbour's: a wire that the routing ends at that edge and exports
(a picture's arrow to a port, a strap) or that takes a rail on to it, and
a pin of a port that the schematic joins there. The lowering of a picture or of
authored routing keeps that margin where it places the edges that its
wires reach, and `finish` checks it from the drawn cell, naming each shape
too near an abutting edge. Rules between two layers are DRC's. A cell
that abuts is larger by its margins (the StrongARM, drawn to abut on
every side with its inputs' jogs, is 16 % larger on gf180mcuD, whose
wells keep 0.7 um from its edges, and 20 % on sky130A), and a parent
that places cells with `side_by_side` or by their clearance needs none,
so the rule holds only
for the cells that state it (see "A cell states that it abuts its
neighbours, and then keeps a margin from those edges" in
[decisions/layout_library.md](decisions/layout_library.md)).

Supplies compose by abutment and straps, by a convention of each PDK
([decisions/layout_library.md](decisions/layout_library.md), "Supplies
compose by rails and straps"): a tap row's `m1` rail drawn on to the
cell's left and right edges continues into an abutting neighbour's rail
at the same height, and a strap, a vertical `m3` column from the bottom
edge to the top, exported whole, lets a parent's horizontal `m4` grid land
anywhere along it. Pictures draw both ([pictures.md](pictures.md#rails-to-the-cells-edges)).

`ic/blocks/dac_comparator` composes a SAR ADC's DAC and its comparator
so: the comparator, which abuts its neighbours and states where its
inputs stand, on the two capacitor arrays, the left one mirrored and each
moved so that its top plate's column, which its own layout places, stands
under an input; the pins meet at the seam with no wire between them, and
the comparator's rails go on across the arrays' tops to the cell's edges,
where the arrays' ground columns rise to meet the ground rail.

## Resistors and capacitors

```python
@layout(schematic=rc_lowpass)
def rc_lowpass_layout(p: RcLowpassParameters, layout: Layout) -> None:
    r = layout.resistors("R")
    pitch = layout.column_pitch()
    x_in = layout.tech.snap_up(r.bbox.x1 + r.clearance + pitch // 2)
    x_out = x_in + pitch
    c = layout.capacitor("C")
    c.place(left=x_out + pitch // 2 + c.clearance, bottom=r.bbox.y0)
    x_vss = layout.tech.snap_up(c.bbox.x1 + c.clearance + pitch // 2)
    layout.route("in", r.terminal("R", "a"), x_in)
    layout.route("out", r.terminal("R", "b"), x_out)
    layout.route("out", c.terminal("C", "a"), x_out)
    layout.route("vss", c.terminal("C", "b"), x_vss)
    layout.route("vss", r.terminal("R", "body"), x_vss)
    for net, x in (("in", x_in), ("out", x_out), ("vss", x_vss)):
        layout.column(net, x)
```

* `resistors(*names)` draws matched resistors of one size side by side,
  each multiplier a strip, with a substrate tap for their body terminal: the
  body net is the substrate's.
* `capacitor(name)` draws a MIM capacitor's multipliers on one bottom
  plate. Its width is along x, as Magic extracts it, so it can't be turned
  by a quarter unless it is square.
* Both return `Devices` at the origin, placed like instances (`move`,
  `orient`, `place`), with their terminals (`terminal(name, "a")`) and the
  space they need around them (`clearance`). `route(net, shape, x)` joins a
  terminal to a `column` of the net at x; `column(net, x)` spans the
  finished cell and is the pin of a port; `wire(net, layer, *points)` draws
  a Manhattan path.
* A capacitor's plates are on the metals a parent's wires use (`m3`/`m4` on
  SKY130, `m4`/`m5` on GF180MCU): `connect` across such a block keeps the
  space its bottom plate needs (1.2 um) and that of wide metal, so it
  needs pins that reach above or below the capacitor.
* On GF180MCU, NDMY over a capacitor's bottom plate keeps the foundry's fill
  out, which DRC would otherwise ask for under a large one (DCF.1a). NDMY
  shapes are 20 µm apart or merged (DE.4): capacitors closer together in a
  block need NDMY over both, and `side_by_side` keeps blocks with it that
  far apart.

See `ic/blocks/rc_lowpass`. The authored construction that
`ic/blocks/voltage_divider` keeps beside its pictures joins such resistors
with authored routing instead (see [routing.md](routing.md)).

Resistors that stand among a block's rows, or that a picture routes, as the
voltage divider's units and the resistor-load preamplifier's loads are, are
a row of `place_rows` instead, `resistors("R1 | R2", name="loads")`, drawn as
`resistors` draws them, centred on the axis and stacked among the other rows
by the rules between their shapes and the drawing's clearance, which a
lowering places again with them; a picture's labels are their terminals
(`R1.a`, see [pictures.md](pictures.md#passive-terminals), and
[routing.md](routing.md#native-transistor-rows) for the row). So is such a
capacitor, a row of its own, `capacitors("CC", name="cc",
contacts="left")`, drawn as `capacitor` draws it, its top plates centred on
the axis; the lowering keeps other metal of its bottom plate's layer the
plate's space (1.2 µm) from it, and a picture reaches its terminals,
`CC.a` and `CC.b`, by runs on the metal above the plate. Passive rows
that stand beside the rows rather than among them, as a Miller
compensation does beside its stages, are a frame of their own, which
`place_frames` places beside the rows' frames
([routing.md](routing.md#frames-side-by-side)).

## Shapes

Coordinates are integer nanometers on the PDK's grid. Layers have the same
names on every PDK, mapped to GDS layers by the PDK's descriptor
(`layout` in `ic/ledare/pdk/<pdk>.textproto`):

| Layer | What |
|---|---|
| `diff`, `tap` | Diffusion of transistors and of taps |
| `poly` | Gates and poly wires |
| `li` | Local interconnect (SKY130 only) |
| `m1` to `m5` | Metals |
| `contact`, `mcon`, `via1` to `via4` | Cuts: diffusion and poly to the first conductor, `li` to `m1`, `m1` to `m2`, ... |
| `nplus`, `pplus`, `nwell`, `npc` | Implants, wells, SKY130's nitride poly cut |
| `resistor`, `capm`, `capm_via`, and markers | Resistor bodies, MIM capacitors' top plates and their cuts, and the PDK's markers around them, which `resistors` and `capacitor` draw |

```python
layout.add("m2", Rect(0, 0, 4000, 280), net="out")
layout.via("out", x=2000, y=140, bottom="m2", top="m3")
layout.wire("out", "m3", (2000, 140), (2000, 3000))
layout.pin("out", "m3", Rect(1860, 0, 2140, 3000))
```

A pin must be on one shape of its net, here the wire. `layout.column("out",
2000)` would draw an `m3` column over the cell's height instead, and make
it the pin.

`Rect.centered`, `grown`, `moved` and `Rect.bounding` help with
arithmetic. `layout.tech` has the PDK's rules (`tech.width("m2")`,
`tech.space("m2")`, `tech.enclosure("m2", "via1")`).

For arrays of passives, `layout.capacitor_unit(name)` draws one of a MIM
capacitor's multipliers on a bottom plate of its own, to place one by one
(see [ic/blocks/cdac](../../blocks/cdac)); a block without transistors
ties its substrate to a net with `layout.substrate_tap`, and keeps the
foundry's fill out of a large area without diffusion with
`layout.exclude_fill` (GF180MCU's NDMY).

## Checks

`finish` (called after the generator returns) checks that every port has a
pin on a shape of its net, that a port's pins reach the edge where the
schematic says that a parent joins it and the rows' pins are what their
plan states (see
[Pins and the edges a parent joins](#pins-and-the-edges-a-parent-joins)),
the rows' pairs cross the axis in the channels that their plan states
(see [Where a pair crosses](#where-a-pair-crosses)), each row has the
dummies at its ends that its plan states (the outermost fingers of its
band of diffusion, their gates on its bulk and their diffusion of one
net, the innermost sharing it with the row's end finger), no `m3` of a
net that isn't a clear group's own crosses its span, its rows and their
diffusion's extent (see
[Groups and columns kept clear](#groups-and-columns-kept-clear)); these
three take what they check from the plans that the layout drew
(`Layout.plans`), which a block's tests can read too;
the pins that the parameters state are where they state (see [Stated pin
positions](#stated-pin-positions)), a cell that abuts its neighbours keeps
its shapes from those edges (see [Cells that abut their
neighbours](#cells-that-abut-their-neighbours)),
every schematic device is drawn with all its fingers, every instance is
placed, shapes and placements are on the PDK's grid, and that the shapes
connect as their nets say: a short names both nets and where they touch, an
open names the net and its pieces, and taps of two nets in one n-well or in
the substrate short the nets through it. Blocks placed in the cell are
checked with it, their own nets named by their path (`X1/n3`). These checks
take milliseconds; DRC and LVS (`:<block>_<pdk>_drc`, `_lvs`) are what
decides.

`ic/ledare/layout/fingers.py` recognises every transistor finger of a
finished cell from its shapes, the blocks placed in it included: a `diff`
shape without a net is a channel, the `poly` across it its gate, and the
`diff` on either side its source and drain, whose nets, with the gate's,
name its device, or the dummy that its cell reports on those nets (of
its width and length, if several are). Each finger comes with which way
its gate runs, which side its source is on, the run of diffusion it is
in, the n-wells' edges within 20 um, and whether it is a dummy. A channel
that is no device's or dummy's, or that could be either of two parallel
devices on the same nets (whatever their polarity or cell; LVS merges
those of one cell and length), or a device and a dummy, is an error, and
so is a device or a dummy with other than its fingers times its
multiplier in the cell.

A cell's dummies (see [Dummies](#dummies)) reach the checks that compare
its devices with the schematic's by the cell: `ledare_block`'s layout
writes the cells as data beside the GDS (`<block>_<pdk>_cells.binpb`, a
`Library`), and the netlist that LVS compares the layout with is the
schematic's with each cell's dummies added to its module's subcircuit
(`ic/ledare/layout/dummies.py`), so that LVS checks them by their
connections and sizes as it checks every device; the extraction's names
check takes an extracted device on a dummy's nets as that dummy, and
reports a dummy that isn't extracted; and the symmetry test's terminals
leave them out, as devices that aren't the schematic's. Post-layout
simulation has them from extraction, as devices that stay off and load
the nets of the regions they share. Each block's
golden test recognises the fingers of every layout it reads or draws (see
[Changing what layout code draws](#changing-what-layout-code-draws)).

The matching test, `:<block>_<pdk>_matching`, measures the schematic's
matched groups (matching presets in `intents=`; see
[intents.md](intents.md#matching-helpers-and-overrides)) from those fingers, by
the geometric properties that each group declares, and says which fall short. It
reads the cells that the block's layout action drew, as the golden test
reads its Drawing, so it takes about a second however long the layout
takes to draw, without PDK files or extraction:

| Level | Rules (`RULES` in `ic/ledare/layout/matching.py`) |
|---|---|
| minimal | unit devices (one channel width and length), gate direction, distance (members joined by fingers within 20 um of each other) |
| moderate | also: current direction (the same fraction of each member's sources on the left), interdigitation (centroids within 0.4 of the group's extent of each other), dummies (a gate beside every finger on both sides, in its diffusion: another member's, a schematic dummy's or one that the cell reports), same diffusion lengths (within 2 %), same metal (within 1 % of the gate area, layer by layer) |
| precise | also: common centroid (within 10 nm), dispersion (equal second moments, within 5 %), compactness (nothing else in the group's array, no gap over 5 um in a row or between rows), same well edges (within 0.01 plus 2 % of the largest), no unrelated metal (at most 1 % of each member's gate area under other nets' metal) |

Members are compared per unit, finger for finger, so a ratioed mirror is
compared as a pair of one size is. The groups of the blocks placed in the
cell are measured too, by every rule of their levels, where the parent
places them: named by their instance's path (`X1:M1/M2`), under the
parent's metal and beside its transistors, diffusion and wells, and at the
sizes that the parent gives the block. A rule that such a group falls
short of is the placed block's, not the parent's, only if the cell of the
parent's instance that holds the group, one level down (X1's, for
`X1/X3:M1/M2`), is the cell that its block's own matching test checks, and
the group falls short there, by itself, by as much: that test reports it
then. Otherwise it counts against the parent: its shapes added to it, or
the cell is of the parent's own code, such as an array's unit cell, which
no test of its own checks. A cell that another block's code made must be
one that a block's own test checks, of the blocks that the block depends
on, and the children test holds its module to a child's parameters: the
matching test fails for one that no test draws, naming the instance and
whose code it is. `ledare_block` tells the test which cells blocks' own
tests draw, and whose code each module is, from every block that the
block's library depends on. A sweep tells it neither, so a variant that
places a child at other sizes (the buffer with its second stage wider) is
measured with every shortfall the parent's, not refused. Groups of
resistors, capacitors and instances are listed as not checked; their rules
are to come. The test prints each rule that a group falls short of, with
what it measured and the limit, for example
`//ic/ledare/known_failure_test:mismatched_gf180mcuD_matching`, a pair
drawn side by side that is to match precisely:

```text
Matching of mismatched_78dcbfe8c50d on gf180mcuD: 1 of 1 groups fall short of their level
  M1/M2 (precise): meets minimal; current direction: sources on the left: 0 of
    M1's 1 finger and 1 of M2's 1, 100 % apart (limit 0 %), known: the pair
    shares its source, between its halves; interdigitation: centroids 0.8 um
    apart along x, 1.00 of the group's extent there (0.8 um) (limit 0.4),
    ...
```

A placed block's shortfalls that are its own are named at the end of its
group's line, as `mismatched_parent_gf180mcuD_matching`'s, which places
that pair under a wire of `b` across its gates, shows:

```text
  X1:M1/M2 (precise): meets minimal; no unrelated metal: 25 % of M1's gate area
    under m4 of b (limit 1 %), known: a test of what a parent adds: the wire of
    b across M1's gate; as in X1's cell by itself, which its block's own test
    checks: current direction, interdigitation, dummies and common centroid
```

Its `matching_report.textproto` (a `MatchingReport`) has every rule's
value, limit and verdict, and the highest level that each group meets. A
layout that falls short on purpose, such as a pair drawn side by side
because a quad is too slow, lists the rules in its block's BUILD file, by
PDK and group, with why (`known_mismatches`; see
[writing_a_block.md](writing_a_block.md#build)); the test passes if the
rules that fall short are exactly those, so a group's other rules stay
checked. The groups' electrical properties are the symmetry test's
(`:<block>_<pdk>_symmetry`, `ic/ledare/layout/mirror.py`): in the
extracted netlist, the members' drops in the wiring at the operating
point that the spec names (`moderate_match` and `precise_match` ask for
them by default), and their drains' coupling to the nets that they
share, where the pairs don't compare it (`precise_match`'s default);
`known_mismatches` lists those as it lists the others, and
the symmetry test reads them. Where the rules and their tolerances come
from is in [proposals/done/matching.md](proposals/done/matching.md).

The fingers also give a spec the places that a gradient across the die
shifts (`ic/ledare/layout/places.py`; see "Gradients across the die" in
[writing_a_block.md](writing_a_block.md#gradients-across-the-die)). After
layout, the extraction says where Magic found a point of each
transistor's channel, and every block's post-layout spec test checks,
in its `Places` case, that each extracted transistor is in one drawn
channel, of the schematic device on its nets, and each channel holds
one.

## When a layout fails

`bazel build //ic/blocks/<block>:<block>_<pdk>_layout` runs the generator
and shows a `LayoutError` with its traceback.

* Raised while drawing, by `rows`, `instance`, `connect` and the like, it
  says what the call can't do, e.g. for items, after the line that wrote
  the row: ``<file>:<line>: no `tap("vss")` row reaches these NMOS
  transistors' bulk without crossing a well``, for rows whose only
  `tap("vss")` is left out. A string that isn't a row fails at once, after its
  line. For a plan, it lists the problems of the first stage of
  validation that has any, each after the line that made its statement,
  then the plan (see
  [What a plan must state](#what-a-plan-must-state)); an edit that names a
  row, channel or crossing that the plan doesn't have raises a
  `PlanError` at once, naming its own line.
* Raised by `finish`, it lists every problem: ports without pins, devices
  with the wrong number of fingers, unplaced instances, pins off their
  net's shapes; once those are fixed, shorts (`a and y are shorted: m1
  (...)-(...) um (a) touches m1 (...)-(...) um (y)`) and opens (`y is in 2
  unconnected pieces, e.g. at ...`). Coordinates are in um, in the cell's
  frame (rows are centred on x = 0). After the problems comes the rows'
  description, as `describe()` prints it, to tell which row, track or
  column is where. A layout that `finish` rejects has no GDS, so it can't be
  rendered either.

Once it is drawn, `bazel test` the block's `_drc` and `_lvs` targets. The
DRC test prints the violations by rule, and its outputs
(`bazel-testlogs/ic/blocks/<block>/<block>_<pdk>_drc/test.outputs/`) have
the report; on GF180MCU, KLayout's `drc/drc.lyrdb` has where each violation
is. The LVS test prints netgen's verdict, with its report, `lvs.report`, in
its outputs. To see where shapes are, render the layout (below).

## Looking at a layout

```sh
bazel build //ic/blocks/strongarm:strongarm_sky130A_render
# bazel-bin/ic/blocks/strongarm/strongarm_sky130A.png
```

See [writing_a_block.md](writing_a_block.md#looking-at-a-layout) for
zooming in.

## Changing what layout code draws

Golden files pin every block's layout, the picture layouts' size
variants and the rows engine's pictures, so that a change meant to draw
the same (a refactor of the rows engine, a port) shows that it does, and
one meant to draw something else shows which layouts it changes:

* `<block>_layout_golden.textproto` in each block's package (or the path in
  `ledare_block`'s `layout_golden` attribute), checked by
  `:<block>_layout_golden`: the block's layout on every PDK of its
  parameters, with the cells of the blocks it places, an entry per PDK,
  which the test reads from what the block's layout action
  (`:<block>_<pdk>_layout`) drew, rather than drawing it again; a layout
  that a block keeps beside its own (the StrongARM's four tracks, the
  double tail's authored construction) has one of its own, of the same
  parameters, which draws it;
* `ic/framework_tests/golden/<layout>_size_variants_golden.textproto`,
  checked by `//ic/framework_tests:<layout>_size_variants_golden`: the
  picture layouts and the double tail's authored construction at sizes
  that no block declares, each `ledare.MosfetSize` field of the
  parameters with one more finger, twice the fingers, each half as wide,
  or twice the length (`layout_golden_test`'s `changes`; see
  `ic/ledare/layout/block_golden.py`). They are Ledare's tests: what a
  change to Ledare draws at other sizes, and how far a picture draws
  beyond its block's ([decisions/layout_library.md](decisions/layout_library.md),
  "The picture layouts' size variants are Ledare's tests, of three
  changes"). `bazel test //ic/ledare/...` doesn't run them: after a
  change to Ledare, run `bazel test //ic/framework_tests/...` too;
* `ic/ledare/layout/rows/golden.textproto`, checked by
  `//ic/ledare/layout/rows:golden_test`: on every PDK, the nine pictures of
  `rows/testing.py`, with their ports and without, the eight that can't be
  laid out, the quad with its inputs' crossing placed in each of its
  channels and both its pairs between its rows, six of the pictures with
  one and with two dummies at each end of every row, and 400 random
  pictures from fixed seeds (see `rows/golden_test.py`).

The tests' other pictures and layouts aren't pinned: the pictures that the
rows engine's tests draw inline; the layouts of `rows_check_test.py`,
`layout_test.py`, `hierarchy_test.py` and `check_test.py`, some with tap
rows between rows of transistors, or NMOS below their substrate tap, which
no pinned picture has; and the resistors, capacitors and via stacks of
`passives_test.py`, `passives_check_test.py` and `primitives_test.py`. A
change meant to draw the same compares what those draw before and after
it, as well as running the golden tests (see "The rows engine's golden
test" in [decisions/rows.md](decisions/rows.md)).

An entry is the SHA-256 of a layout's canonical form (`Drawing` in
`ic/ledare/layout/golden.proto`: every cell's shapes, pins, placements
and dummies, sorted, what was drawn of each device and the bounding box;
rows drawn on their own are one cell, with the dummies that they report),
with its numbers of shapes, pins and cells and its bounding box beside it,
and the SHA-256 of the rows' description (`describe()`); or, if it can't
be drawn, the error, word for word (a block's own layout that can't be
drawn fails its layout action instead, and its golden test fails to
build). A block's cells are named after the
hash of its schematic's circuit, and the names are part of what is drawn,
so a change to a block's schematic changes its entries even if it draws
the same shapes. The tests take seconds. One that fails names each entry
that changed and how: which of those facts changed, or that the drawing or
only the description differs, or how the error changed. It also writes the
golden file that `--update` would write, with every error in full, to
`bazel-testlogs/<package>/<test>/test.outputs/`.

An expensive golden test of size variants sets `layout_golden_test`'s
`shard_count`. Bazel distributes the ordered entries round-robin, and each
shard draws only its own, checking them against its share of the golden
file's entries in order. A failed shard writes its partial golden file,
named with `.shard_<i>_of_<n>` before `.textproto`, under
`bazel-testlogs/<package>/<test>/shard_<i>_of_<n>/test.outputs/`.
`bazel run <test> -- --update` and `--dump` draw every entry, and `bazel
run` refuses a sharded test without `--test_sharding_strategy=disabled`,
which `golden_update` passes.

A block's golden test, and a test of size variants, also recognises the
transistor fingers of each layout it reads or draws
(`ic/ledare/layout/fingers.py`;
see [Checks](#checks)), and fails, naming the entries, if they aren't the
schematic's devices'. That isn't in the golden file, so `--update`
doesn't clear it: it writes the file, names those entries and doesn't fail
for them, so that `golden_update` goes on to the other files, and the
test fails until the layout draws the schematic's fingers.

After a change to what is drawn, or to a block's parameters (such as
adopting a sweep's variant), update every golden file and commit them with
the change, so that its diff shows which layouts changed. Where an entry's
`bbox` changes, so does the size that the block's README gives, and its
area in the table of [ic/blocks/README.md](../../blocks/README.md#area-and-power):
update them too, as nothing checks them (the block's spec checks the
cell against its area limit, which stays where it was set). The
capacitor array's width is also the column of the comparators and the
preamplifier above it (`column_width` of `SAR_ADC` in
`ic/blocks/cdac/requirements/sar_adc.bzl`, which their specs hold them to at
most): the array's spec fails a cell narrower than that, so a change that
makes the array narrower changes `column_width` too, and with it their room.
A change that rewords the description and draws the same changes only the
entries' `description_sha256`, so its diff shows that nothing drawn changed
(but for an entry that `Layout.finish` fails, whose error ends with the
description; none does yet):

```sh
bazel run //ic/ledare/layout:golden_update
```

(`bazel run //ic/ledare/layout:golden_update -- //ic/blocks/ota/...`
updates those under a pattern, and `bazel run
//ic/blocks/ota:ota_layout_golden -- --update` one.)
Each writes a golden file that a merge left conflicts in anew, from what
the merged code draws. A block's own golden test reads what its layout
action drew, so a layout that can't be drawn fails it to build:
`golden_update` updates the others, then names it with the layout's
error, and fails. To see which shapes changed, write each entry's
Drawing as a textproto without the change and with it, and diff them; a
dump has a shape, pin or placement per line, so the diff shows each one
that changed whole, with its layer and net:

```sh
bazel run //ic/ledare/layout/rows:golden_test -- --dump=scratch/before
# ... with the change:
bazel run //ic/ledare/layout/rows:golden_test -- --dump=scratch/after
diff -r scratch/before scratch/after
```

## Adding a PDK

1. Fill in the PDK's descriptor (`ic/ledare/pdk/pdk.proto`) from its
   signoff rules, with the rule names in comments: the `layout` section
   (`LayoutRules`, with the `resistors` and `capacitors` layouts of its
   resistor and capacitor classes) and `source_drain`.
2. Add the PDK to the layout tests, which list the PDKs they run on: the
   three `for pdk in [...]` loops in `ic/ledare/layout/BUILD.bazel`
   (`check_test_<pdk>`, `rows_check_test_<pdk>` and
   `passives_check_test_<pdk>`), the PDK tuples of `tech_test`,
   `primitives_test`, `passives_test`, `hierarchy_test`, `layout_test` and
   `source_drain_test`, with its descriptor in their `deps`, and the rows
   engine's tests' `PDKS` in `ic/ledare/layout/rows/testing.py`, with its
   descriptor in the `deps` of the `testing` target there.
3. Run `//ic/ledare/layout/...`: on the new PDK, the tests draw rows of
   every kind, via stacks, resistors and capacitors and check them with its
   DRC decks and LVS, and check that DRC, LVS and extraction catch what they
   should. `//ic/ledare/layout/rows:golden_test` fails until step 4: it
   draws the rows engine's pictures on the new PDK, which its golden file
   doesn't have yet.
4. Update the golden files (see
   [Changing what layout code draws](#changing-what-layout-code-draws)),
   which then pin the rows engine's pictures on the new PDK too.
