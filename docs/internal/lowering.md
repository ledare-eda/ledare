<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Lowering internals

Internal architecture, binary interface, specimens, and crate layout for
Ledare's routing lowering. User-facing lowering semantics, statements, and
limits are in [lowering.md](../lowering.md); the internal API contract and scope
boundaries for graphs with construction choices (`Graph.sites`) are in
[site_lowering.md](site_lowering.md).

## The lowering's caller

The drawing program (`ledare/layout/draw/lowering.rs`, the crate
`draw_lowering`) lowers a graph once, on the placed rows, with what the rows
give: `pins` maps source identities to net-labelled `Shape` windows, and
`objects` maps obstacle names to records (`Object`) of their fixed `Rect`
bounds, each standing for every layer unless it gives layers of its own, and
with the space of its own that some keep on a layer (a capacitor row's bound).
These windows and obstacles come from the actual placed geometry, not estimated
coordinates; the drawing's cell already contains the devices and their native
metal.

Block code doesn't call the lowering: it imports no routing package
([decisions/routing.md](decisions/routing.md), "Block code imports no routing
package."), and a diagram or a script is drawn by the framework's build actions.

The lowering runs as a separate process
(`//ledare/layout/routing/lowering/program:lower`) over protobuf messages
(`ledare/layout/routing/lowering/lowering.proto`): `draw_lowering::lowered`
prepares the drawing, builds an internal `snapshot` (with
`draw_lowering::snapshot_of` exposed for Rust test cases), builds the first
`Request` (`draw_lowering::request::first`), and hands it to `lower_first`,
which runs the `lower` binary; when the decide pass widens gaps, `lower_first`
places the rows again (`again`) before sending the `Drawing` request to `lower`.
After the solve, `draw_lowering::applied::applied` installs that widened
placement into the drawing (`applied::placed_again`) and applies what the
drawing request drew into the drawing's cell.

A segment's terminals must be on the same schematic net, which must be a module
port if exported. An export may name a terminal: its placed window is then the
port's pin, and it needs no wire of its own. Metal that reaches no terminal
takes the net of the exports on it, as a column that passes a net through the
cell from edge to edge, its pin; metal that reaches neither is refused
([decisions/routing.md](decisions/routing.md), "The lowering takes the net of a
graph's component from its terminals, ..."). `draw_finishing` still checks the
completed cell; normal DRC, LVS, matching and the block's specification still
apply. `lowered_graphs_cases` exercises such graphs, kept in textproto, on the
specimens of `draw/lowering_cases`'s `segment_cases.rs`, on both supported PDKs,
including an exact comparison with the explicit graph's cell.

Golden tests pin the transferred physical specimens. Review intentional geometry
changes using the existing
[golden workflow](../layout.md#changing-what-layout-code-draws), including
`//ledare/tests/segment_fixture:segments_layout_golden -- --update`, of the
routing's shapes drawn by the program: a branch, bends, a change of layer and a
dogleg. `//framework_tests/private:current_mirror_golden_test` also pins the
current mirror's M3 variant on both PDKs. They detect changes; they do not
promise identical layouts across all future PDK and framework changes.

## Lowering a request

The lowering is a program: `lower` reads a request and writes its result, each a
binary protobuf file of `routing/lowering/lowering.proto`:

```sh
bazel run //ledare/layout/routing/lowering/program:lower -- request.binpb result.binpb
```

Its paths are relative to where `bazel run` was invoked, and `-` reads stdin or
writes stdout; `--trace=<dir>` writes each request's trace there
(`trace.proto`). It is the lowering's interface for every caller, the drawing
program (`draw_lowering`, `ledare/layout/draw/lowering.rs`) among them, which
runs it as a process of its own on each request, the request on stdin and the
result on stdout, and reports any failure from the lowering's result (written to
`--failure` for drawers to raise).

Its solves are held to a build's limits (decisions/routing.md, "Budget the
metric solve's work in CP-SAT's deterministic time and its conflicts, ..."), 50
of CP-SAT's deterministic units a level or a query and 100,000 conflicts a
search of one, 200 units a metric's solves in all and 1 CP-SAT worker (a
conflict's narrowing holds each of its solves to a fifth of the work limit, 10
units at a build's, metric.rs's `NARROW_WORK_LIMIT` and `Limits::narrow_of`,
which a trace records), unless its flags give others: `--work-limit=<units>`,
`--conflict-limit=<n>`, `--budget=<units>` and `--workers=<n>`, each strictly as
`--name=<value>` (every occurrence validated, with the last valid value winning,
and a limit left out taking a build's). A work limit or a budget is a positive,
finite double, a conflict limit a whole number from 1 to 2^63 - 1, and a worker
count a whole number from 1 to 2^31 - 1 (applied to `Solve`'s lead objectives
and binary tie runs with open binaries; clearance queries, conflict narrowings
and coordinate ties always run on 1 worker); anything else is a wrong command
line (exit 2). Use `--` before a positional path beginning with `-` (bare `-`
reads stdin or writes stdout), and `-h` or `--help` to print help and exit 0. A
limit below a build's is taken too. Only a tool that a designer runs, or a test,
gives them, never a build, and the build enforces it: the drawing program takes
the same four as flags of its own and passes them on to each request
(draw/draw_arguments.rs's `LIMITS`, given by a drawer's `limits=` and by the
stick harness), which no line of the build's gives it, as the drawer-lines tests
hold. The standalone draw report tool takes them as
`stick_draw_report --limits=<work>,<conflicts>,<budget>` and `--workers=<n>`
(opt-in on any draw; `stick_search` hands them to freed draws alone). A request
(`LoweringRequest`) is one of the four that the entries take:

- `first`, a first request (`Request`, `passes::first`): the PDK's descriptor,
  the schematic's module, the statements, the placed geometry and the native
  rows, the graph, the pins and the objects, and the drawing's parts (`Parts`),
  a diagram's frames and items or a script's items by the names that are of
  each, which the drawing program gives (draw/drawing_parts.rs) and a conflict's
  narrowing drops whole before rows, each kept part named in the conflict
  (`Conflict.parts`);
- `drawing`, a drawing request (`Drawing`, `passes::drawing`): a first request
  that decided, its decision, and the rows placed again where the decision puts
  them;
- `room`, a failed lowering's room (`RoomRequest`, `passes::room_of`): the
  failed first request, its conflict, and the orders and the crossings that it
  found;
- `needed_room`, the room that a first request needs (`passes::needed_room`).

Its result (`Result`) is what the entry returned, or the failure that it raised,
and the limits that it was solved at (`Result.limits`), which every result
names, so that a tool's is never taken for a build's, and which the drawing
program's failure records carry (`LoweringRefusal.limits` in `draw/lowering.rs`
and `DrawFailure.limits` in `ledare/layout/draw_failure.proto`, surfaced on
`DrawingRefused.limits` in `drawers/diagram_drawer.py`); a failure that met a
limit names it at its value:

- `drawn`, what a first request or a drawing request drew, with its objective's
  levels at what it drew (`Objective`), each as decisions/routing.md defines it
  ("The lowering's objective is lexicographic: ..."): the connections by one
  cut, but at the vias that statements of single cuts name, the line ends, the
  lengths' terms, the cell's box's height and width, each unset where the
  request has no box, and the wire length, the bounded edges' reach and the
  choices other than their preferred options; where its decide pass solved, that
  pass's wire length and bounded edges' reach at its own point (`decided`,
  `DecidedLevels`) and its point of each node (`decided_points`), which the draw
  pass draws, each unset where nothing was open and the decide pass drew; the
  CP-SAT work of its passes (`Work`), each pass in the order that it ran, a
  drawing request's first request's before its own, each kind of call of the
  native solver with how many and their deterministic units, and its units in
  all, the passes' added in their order; and each open choice's value that it
  took, its rooms', its orders', its sides' and its gaps', by the graph's and
  the rows' names (`Choices`; "The lowering's choices and their statements").
  `--drawn` writes the block's own `Drawn` (`DrawnLayout.lowered`: `objective`,
  `decided`, `decided_points`, `work` and `choices`); `--choices` writes one
  Stick drawing's `DiagramChoices` to the supplied path, and the
  `<block>_<pdk>_choices` target and `DrawnLayout.choices` gather the block's
  and subcells' reports. The decide pass's levels and points and the work sit
  outside `results.Drawn`'s equality, as a lowering with its choices stated
  spends otherwise, and with every choice stated decides nothing, and draws the
  same; and what each pass's discovery found names that pass (`Found.pass`);
- `decision`, where a first request's solve moves the native rows, which its
  caller places there before it asks for the drawing: the gaps, and the offsets
  of the rows and the frames that the solve placed, each by its row's or its
  frame's name (`row_offsets`, `frame_offsets`), which the drawing request holds
  the rows placed again to, the work of its two passes, which the drawing
  reports before its own, the decide pass's wire length and bounded edges' reach
  at its point (`levels`), which the drawing reports beside its own (`decided`),
  and the bounds that the decide pass read before its solve, at the options that
  it took (`bounds`, `DecidedBounds`): each access's landing's by native metal
  in its lane, where it read it, with the row and the frame that its obstacle
  moves with and their offsets there (`LandingBound`), and each via's rooms of
  its end pads, which the drawing holds as read, each landing's moved by as much
  as its row and frame moved, rather than reading them again on the rows as
  placed (decisions/routing.md, "The lowering is a pure function from data to
  data, ..."); and the sides that its solve took of the pads that their rooms
  bring near other shapes, each key once (`sides`, `SideDecided`), which the
  drawing holds as statements of them would, choosing none, and reports where
  the solve chose among two sides or more (decisions/routing.md, "A pad's side
  is stated by `side`, ..."); and its point (`point`), each coordinate of its
  solve, whose ties are the coordinates' too, by its variable's name, the cell's
  box's edges among them, whose height and width the drawing reports, but the
  rows' and the frames' offsets and the rows' span's and the solve's own
  variables, which the drawing request draws: it checks the point against every
  row of its model on the rows as placed, in exact integers, and realizes the
  fills and the cuts and proves the separations, minimizing nothing and calling
  the solver for nothing but a proof; a row that the point breaks is a `Fault`
  that names it (decisions/routing.md, "The lowering is a pure function from
  data to data, ...");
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
  order that it took by two items (`OrderTaken`), a drawing request's decided
  bound of an access that its graph lacks or of a row's or a frame's offset that
  its rows lack, where the draw pass holds it, or moved past the 64 bits in
  which its message holds it, a decided room of a via that its graph lacks and a
  decided side of one, a row's coefficient whose final sum for a variable passes
  64 bits, a drawing's objective's level or a gap that it reports past the 64
  bits in which its message holds it, the gap where the first request stands its
  rows too where it states none, which it reports pinned there, a drawing
  request's gap between two rows that its first request doesn't stand neighbours
  in a frame, and native rows that the solve can't hold where it moves them,
  which placement never gives: two rows or two frames of one name, as
  `row same comes twice, where the solve moves each row by its name`, or a frame
  whose rows don't stand together, as
  `frame left's rows left and low stand apart, row right of frame right between them, ...`;
  a frame's list whose first or last row isn't its top or bottom one, where the
  cell's top or bottom edge, or its box's, which every pass but the single-cut
  one holds, moves with that row and the solve can move it apart from the
  frame's own, which the alignment's rows can't be, as
  `frame left's rows begin with right, where the first row in frame left is left: ...`;
  rows of two frames where no frames stand, where a pass optimizes the rows'
  span or a room's solve frees them as one stack, as
  `rows upper and lower are in frames 'left' and 'right', where no frames stand: ...`;
  and, where a pass optimizes the span, one frame alone, as
  `frame left is the only frame, where frames side by side are two or more; ...`
  (decisions/routing.md, "What of the native rows' names and frames the solve
  can't hold ..."); a drawing that moves no row draws them all, and a room takes
  a frame alone. An objective's term of a variable that the metric doesn't hold,
  which no request should give, is a `Fault` that names it, not a panic. A
  room's request, `room` or `needed_room`, goes on only past a conflict of the
  constraints that it builds and solves, and past what the room's solve answers:
  gaps that it can't determine, a room with `undetermined`, and an access's lane
  that native metal blocks with the rows free, a room with no gaps. Any other
  failure, a refusal of the request among them, is its result, in its words and
  at its kind, never `no_room` (decisions/routing.md, "A room's search and its
  builds go on only past a conflict of the constraints, ..."). It proves
  nothing, so it never meets a check that only a drawing's proof makes, as the
  decks' 32 bits ("A clearance proof is sought only where ...");
- 1: the request is malformed: its bytes don't decode, its kind is unset, or its
  conversion refuses it, which stderr names by its field. A request that breaks
  the messages' own rules is malformed before the lowering sees it: a graph that
  repeats a spacing's name is refused as
  `request.graph: graph.spacings: the name 'apart' repeats, ...` on stderr, and
  so for each name that the lowering asks to be unique: the nodes' and segments'
  together, the correspondences', the native accesses', the widths', the same
  metals', the withins' and the distances' (the conversion's tests,
  values/messages_tests.rs, and cases_test's `repeated_accesses_are_refused`).
  The drawing reports such a refusal as one of its request, the program's words
  after `lower: - is malformed:` (lowered_graphs_cases' case). A request's
  encoder refuses too, as a `LayoutError` in the message's words, a graph's
  record that its message can't hold, a word that its enum doesn't hold, as it
  encodes the request: a same metal's coverage "half" is refused as
  `coverage 'half': not one of none, equal`, and so a segment's direction, a
  boundary's or a native access's side, an order's direction, a pin's native
  area, a correspondence's transform or free axis and a within's end outside
  their words, an object's role outside its words, a pin shape's source that is
  none of cell.proto's and a pair or a landing of other than two names; and, in
  any value of a first request's, a drawing request's or a room's but the
  statements', a whole number past the 64 bits in which its message holds it,
  but a conflict's factors, or a str that doesn't encode to UTF-8, in words that
  name the field and its bound (proposals/done/lowering_in_rust.md, step 10b,
  lists each);
- 2: its command line is wrong;
- 3: a bug, a panic, whose message names the failed invariant on stderr, and it
  wrote no result; so too where its result holds what no message may, a
  conflict's factor of more than the 4,300 digits that the result's decoding
  takes, which stderr says. A drawer raises it as
  `ledare.layout.errors.ProgramError`, as it does a signal that ends the
  program, such as an abort of the solver's;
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

`--encode` writes a request from its text the same way. The drawing program
builds a first `Request` protobuf directly from a drawing's `Snapshot`
(`draw_lowering::request::first`, `ledare/layout/draw/lowering_request.rs`); no
Python encodes a request. In Python, `messages.message_of` encodes a result's
records, a conflict, a room, a drawing's result or its limits, and
`messages.failure_of` a failure; `conflict_of_message`, `room_of_message`,
`drawn_of_message`, `limits_of_message` and `error_of_message` read them back.

Step 17 of layout_in_rust.md held the routing's cases that moved to Rust byte
for byte to recordings of their Python tests' requests, and deleted the
recorders, the recording's format and the parity gates once every case had
moved: no recording of the lowering's requests is kept (decisions/routing.md,
"No recording of the lowering's requests is kept, ...").

## Blocks that show it

The [current-mirror block](../../blocks/current_mirror/current_mirror.stk) uses
native rows and M1/M2 routing drawn from its stick diagram, without private
Layout access or automatic routing. Its
[qualification](../../blocks/current_mirror/qualification/README.md) documents
the tested parameter points and their layout and electrical measurements. The
framework's
[mirror specimens](../../framework_tests/private/current_mirror_case.py), in
`framework_tests` with the other tests of Ledare that use real blocks, draw the
block's own layout and, over its schematic and placement, its diagram with an M3
collector, changed in memory, whose DRC/LVS and geometry golden they check on
both PDKs. The M3 variant does not extend the block's electrical qualification.

The OTA's picture added native bundles, collectors and partially reflected
groups, with its M3 trunk the output; its
[stick diagram](../../blocks/ota/ota.stk) states them since its port, the layout
of `ota` and `ota_fast`, each qualified against its unchanged spec on both PDKs.

The [mirror bank](../../blocks/mirror_bank/mirror_bank.stk) routed six native
transistor rows and four tap rails from its picture, whose symmetries related
the unit outputs' crossing by reflections and half turns; it is the first block
that draws from its [stick diagram](../stick_format.md) instead, which states
the same. Its [qualification](../../blocks/mirror_bank/qualification/README.md)
gives the parameter points swept through the full spec.

The [double-tail comparator](../../blocks/double_tail/double_tail.stk) routes
two stages from its stick diagram, written from its pictures: reflected supply
and integrating-node trunks, outer output trunks and an M4 feedback crossing. A
procedural layout of the same routing, the example of routes that depend on the
parameters (a supply via beyond a narrow rail on an M1 extension, feedback
branches that approach the gates from the axis side where their lane closes), is
the layout of a block of its own, `double_tail_procedural`
([double_tail.stk.star](../../blocks/double_tail/double_tail.stk.star),
[procedural_layouts.md](../procedural_layouts.md)). Its
[qualification](../../blocks/double_tail/qualification/README.md) gives both
layouts' results against the full spec on both PDKs.

The [preamplifier](../../blocks/preamp/preamp.stk) routes its cross-coupled quad
from its stick diagram on gf180mcuD, written from the picture that drew it
before: each pair of nets that cross the axis on four tracks above the rows, the
outputs' next to the supply's rail, and the inputs' columns over the quad's
drains on their x. Its [README](../../blocks/preamp/README.md#layout) gives its
results against the unchanged spec.

The [low-offset OTA](../../blocks/ota/ota_low_offset.stk) routes its pair's and
its load's cross-coupled quads from its stick diagram on both PDKs, written from
the picture that drew it before: `x`'s and `out`'s drains on tracks across the
axis, which a column each lands on, the inputs crossing on four tracks above the
pair, under an `m2` strip of `vss` that keeps them from the well, and both quads
kept clear (`keep_clear`). Its [README](../../blocks/ota/README.md#layout-2)
gives its results against the unchanged spec.

The [folded cascode](../../blocks/folded_cascode/folded_cascode.stk) routes
fifteen rows from its stick diagram on gf180mcuD, since its port from its
picture, its three pairs of nets that cross the axis each crossing on four
tracks in the channel where its contacts are, and its supplies' straps as wide
as their current asks (`width`). It is the largest diagram: its one lowering,
which derives its gaps, takes about 60 s. Its
[README](../../blocks/folded_cascode/README.md#layout) gives its results against
the unchanged spec.

The voltage divider's procedural layout routes on passive terminals
([voltage_divider.stk.star](../../blocks/voltage_divider/voltage_divider.stk.star),
[procedural_layouts.md](../procedural_layouts.md)). It places the units and
their tap in a row of resistors, as the divider's diagram does
([stick_format.md](../stick_format.md#passive-rows)), binds its pins to the
row's terminals (`chain.R0.a`, `chain.rail`), and the drawing step lowers it on
the row's pins and objects, as it lowers a diagram's; on SKY130 straight M1
wires join them, the last unit's ground end to the tap's rail among them; on
GF180MCU each head is left by two landings, a via each, and the chain runs on
M2, as the pictures ran it there, whose limits at 125 C an M1 run at its least
width falls short of. Its ports' pins are the diagram's, M3 straps beside the
row from edge to edge and a column from the joint between the legs to its edge,
which a parent continues from outside the cell. It draws a chain of any length,
where each picture drew one, as the layout of a block of its own,
`voltage_divider_procedural`, and its variant
`voltage_divider_units2_2_procedural`. Its
[qualification](../../blocks/voltage_divider/qualification/README.md) gives its
results when it was the divider's layout.

## The code

The routing's package separates `graph.py`, `transforms.py`, `orders.py` and the
lowering's package, `lowering/`, whose Rust crates are the lowering and its
requests' records and messages, and whose Python holds its results and native
rows and their messages (`draw/lowering.rs` is its caller's side). Neither
production code nor its tests depend on the research package or blocks. Tests
use placed passive devices and synthetic native metal; the tests of routing on
native rows that use real blocks, the current mirror's among them, are in
`framework_tests`. The terminal-window utility lives in `layout/rows/window.rs`,
shared with rows. The rows' placement, which the lowering reads the placed rows
of, is [layout.md, The rows' code](layout.md#the-rows-code).

### Choices and failures in Python

`routing.pins.pinning(choices, why=...)` gives the `statements.py` records of a
report of the lowering's choices, by the table that says which statement pins
each ([lowering.md](../lowering.md#the-lowerings-choices-and-their-statements);
`Pins`, its fields the report's): each room that no statement gave
(`RoomTaken.stated`), in the report's order, a `two_cuts` or `single_cuts`
record of its own, at one cut for the reason `why`; each open order that no
statement gave (`order`); each side (`side`), which the report gives only where
the solve chose it; and each gap pinned at its nm, each frame's by the frame's
name, `""` where one frame is placed, as the rows' placement (`rows_placing`,
`declarations.proto`) takes them. A room or an order that a statement gave is
the layout's own, which it states already; a room of one way that none gave, as
a drawing request's decision may offer, is pinned as any other, as its mode
counts options alone. Read from a layout drawn with its choices open, those pins
go into a request (`Pins.statements`, serialized as `statements.proto` and
applied by `draw_lowering` / `statements::stating` before the routing is
lowered, and the gaps to `rows_placing`), or back into the layout's source, in
its own syntax.

The drawing program locates a failure at the diagram's or script's places
(`draw/failure_words.rs`). `ledare/layout/stick/diagram.py`'s `placed` gives a
report the places of the names in a failure's records, and changes no words. For
a Python client that words a failure itself there are the failure classes'
methods (`ConstraintError.located` and `noted`, `Unproven.located`,
`Unanchored.located`, `BoxDependent.located`, each name given to the client's
`locate`, and `WorkLimit.noted`, whose words name nothing, so that the client
lists what its pass left open after them): each gives the failure of the same
class with the same records and limits; a name in a statement that a reason
quotes keeps its words, and the lowering's message refuses such a failure as the
client's (`messages.failure_of`). A conflict's room a Python client may say in
its own words too (`ConstraintError.located`'s `room_words`, which gives None
for a room that it doesn't say), with the room's records as they were.

The complete research history is checkpointed separately at `b5873ab`
(`t3/routing-research-checkpoint`). Legacy sketch scheduling, pairing proposal
generation and whole-block experimental workflows remain outside the supported
package; see [proposals/done/routing.md](../proposals/done/routing.md).
