<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Groups: explicit plans and composition

Status: the rows engine, on which this proposal built, was deleted in !230 (step
9 of [composition.md](done/composition.md)), and with it plans, stacks, their
composition and groups; native rows keep its row items (`row(...)`, `tap(...)`),
and stick diagrams compose frames of rows side by side instead
([stick_format.md](../stick_format.md#the-layout-and-its-frames)). The rest of
this proposal describes what it built as it was. The single-stack migration
(!91) and the independent-stack/own-region slice were implemented. `Plan` owns a
`Stack` or nested `Beside` composition, with local routing, typed references and
plan-local IDs. Composed stacks have independent axes, dimensions and row
counts, explicit local body membership and tap coverage, and module-wide finger
allocation. Bounded terminal/rail accesses and declared adjacent-corridor trees
are also implemented, including fanout and exposed boundary stacks at nested
joins. Passive stacks now supply intrinsic device, terminal, via and body-return
demands before packing, with straight adjacent joins and the same corridor
routing. The complete fixed-size Miller composition was the Miller OTA's GF180
layout: 2177 rather than 2930 µm², clean DRC/LVS, no new matching or coupling
failures, and every post-layout specification passed; SKY130's candidate passed
the electrical specs but was 7.7% larger and added a well-edge mismatch, so the
single stack stayed its layout there. Both are gone: no block's layout draws a
plan since the Miller OTA draws from routing pictures
(proposals/done/composition.md, step 7, !229), and step 9 of routing_pictures.md
deletes the rows engine's routing. Instance attachments, hidden child-access
exports and shared-well construction remain follow-ups. Existing single-stack
helpers retain their syntax and geometry.

Original steps 1 (Python row items), 2 (crossings beside rows), 3 (serial
annotation groups) and 10 (groups that keep unrelated columns clear) are built.
Row-end dummies from the matching proposal are built too. Steps 6–8 have a
concrete DAC case but are not implemented; rings (step 9) still need a
substrate-coupling measure.

This document incorporates the reviewed composition design. It replaces the old
rows-beside-rows intermediate model: compose independent stacks, with a single
row as the smallest stack. A stack owns its local axis and routing; serial
annotations inherit them. There is no preliminary permanent API for parts beside
each other on a single global axis. Neither the old Python API nor old
serialized plans are compatibility requirements.

The experiments in [!84](https://gitlab.com/lumiary/mic/-/merge_requests/84) and
the separate review draft in
[!89](https://gitlab.com/lumiary/mic/-/merge_requests/89) are reference
material, not implementation dependencies. Their useful cases become small
production regressions as the mechanisms arrive. This is the maintained
proposal; there is no separate contract document to reconcile.

## The implemented foundation

A block imports these constructors from `ledare.layout.layout`:

```python
layout.rows(tap("vdd"), "MP", "MN", tap("vss"))
```

The common single-stack case needs no explicit graph wrapper. For local edits
before drawing, `layout.stack` completes the same choices:

```python
core = layout.stack(
    tap("vdd", name="well_tap"),
    row("M3 | M4", name="load"),
    row("M1 | M2", name="input"),
    row("M5 M6 | M6 M5", name="bias"),
    tap("vss", name="substrate_tap"),
)
core = core.port("out", reach="top")
layout.rows(core)
```

These helpers create a stack named `core` (`layout.stack` accepts `name=`). They
use the same completion and drawing path as explicit plans. The standalone
`stack(name, rows=...)` constructor leaves choices open, and
`layout.rows(stack(...))` completes and draws in one call. `layout.plan` accepts
a `Stack` or a `Plan` and returns a completed `Plan`; `layout.rows(plan)` draws
its stated choices without recompleting them. Each leaf stack uses the local
evaluator for geometry, routing, pins and annotation keep-outs. Composition
translates those results and gives each stack its own implants, wells, taps and
rails. Simple block code need not grow as the underlying model gains
composition.

The stack carries the rows and local `twins`, `crossings`, `ports`, `columns`
and `channels`. Its `row(name)`, `tap(name)` and `group(name)` selectors return
objects from that particular stack. Rows and taps can be unnamed; named items
share one namespace through serial annotations. An annotation does not create a
frame. A duplicate label or a placement node used twice is an error.

Edits use references: `core.with_row(core.row("input"), sd="down")`,
`core.with_group(core.group("pair"), columns="clear")`, and
`core.group_rows("pair", first_row, last_row)`. Re-select after an edit.
`Plan.with_placement` carries the resulting stack into a new plan, preserving
IDs of retained nodes. An equal-looking row from another stack is not a
reference to this stack's row. Completion likewise returns new versions of rows
whose turning it fills, preserving their IDs, without changing the input plan.

When editing an existing plan, retain that plan rather than extracting its stack
to make a fresh one:

```python
core = plan.placement
core = core.port("out", reach="top")
layout.rows(plan.with_placement(core))
```

Internally, immutable replacement retains a node's logical identity;
constructing a new row creates a new identity. `dataclasses.replace` is an edit,
not a way to make another placement occurrence. Two occurrences need two
constructor calls. A plan assigns positive IDs in declaration order, retains
them through edits, and stores the next unused ID so removed IDs are not reused
after loading. No global registry, address or counter enters the stored output.
References accepted by an editor must be the exact current objects, not stale
versions with the same logical ID.

`plan.py`'s `to_proto(Plan)` / `from_proto(ledare.Plan)` store and load the
completed graph, including labels, IDs and explicit local routing. Source
locations are diagnostic metadata and are not serialized. `describe()` lists
constructor code that recreates the choices, not the stored ID history. The
reader rejects malformed IDs and unknown fields. Partial Python stacks are
completed before storage: open turnings and crossing-place items are not yet a
persisted authored-plan format.

`row.terminal(device, pin, segment=...)` makes a typed anchor and checks row
membership and segment spelling. Bounded access resolution checks its net and
owning frame. Local channel numbers remain stack-local indices; the row-relative
channel references below remain proposed. Declared accesses and inter-stack
corridor routes are implemented on the own-region foundation below.

## Independent stacks and own regions

```python
left = stack("left", rows=(tap("vdd"), "MP0 | MP0", "MN0 | MN0", tap("vss")))
right = stack("right", rows=(
    tap("vdd"), "MP1 | MP1", "MP1 | MP1",
    "MN1 | MN1", "MN1 | MN1", tap("vss"),
))
plan = layout.plan(beside("stages", left, right, align="bottom"))
left = plan.placement.stack("left")
drawn = layout.rows(plan)
left_columns = drawn.stack(left).column("y0")
```

`beside` packs children left-to-right. `align="bottom"` (the default) or `"top"`
aligns their bounding-box edges; a nested `beside` contributes its whole
bounding box. Optional `min_gap` reserves a minimum separation in integer
nanometers between adjacent children, in addition to any larger space demanded
by physical clearances or routing. Nest a `beside` to constrain selected
siblings: the Miller trial separates the two transistor stages without widening
the compensation gap. This allows deliberate body-proximity spacing without
fixing absolute positions or inventing unused routing lanes. The first child
retains its local origin. Clearance uses actual shapes and the PDK rules,
including distinct-well spacing, wide metal and reserved column extensions. No
common axis or row count is introduced. `DrawnComposition.stack(current_ref)`
returns a `PlacedStack`: its `bbox`, `pins` and `column()` are in module
coordinates, while `.local` is the local drawing and `.transform` is its
translation. Local plan views retain the enclosing plan's IDs; the complete
module plan is `drawn.plan`. A local view's finger allocation still belongs to
that complete plan.

Complete the whole composition before editing local routing. In particular, a
device repeated across stacks divides its schematic fingers across **all** its
occurrences, rather than receiving its full finger count in each stack. For an
edit, use `plan.with_placement(plan.placement.with_child(old, edited))`. That
rewrites the plan's internal body/tap references by retained lineage; external
references to replaced objects become stale. Removing a referenced row requires
editing its body/coverage records too.

Completion stores `BodyRegion(kind, bulk, members)` and `TapCoverage(row, taps)`
records on the composed plan. Members are current row/tap objects, never strings
or coordinates. Each contiguous local PMOS/tap run owns one rectangular well;
each stack's NMOS rows and substrate taps belong to one substrate service
region. Every row/tap has one membership. All substrate regions still share the
physical substrate and must agree on its bulk net. Tap defaults list the
same-region local taps reachable without crossing a well boundary; authored
coverage can select fewer of those taps. Authored records are validated
unchanged. Empty records on a partial plan request completion; a completed plan
drawn with missing records fails. Single-stack helpers retain their implicit
local body rules; explicit body records currently belong to composed plans.

At finish, fingers are recognised from actual gate/source/drain shapes and
assigned uniquely to the declared rows. The checker verifies counts, row order,
local reflection and schematic correspondence. Actual tap diffusion must cover
the served row in x, contain distributed contacts and satisfy the PDK's tap
distance. PMOS and its tap occupy the same actual well; a substrate path cannot
cross a well. Added metal or a well bridge is checked against the finished cell;
generated geometry is not its own certificate.

Without declared connections, composition exports local columns for root ports
and nets used in several stacks. Their reach is reserved before packing;
exported columns and twins extend to the composition envelope, and only
schematic ports become root pins. A root pin is still checked against the final
cell envelope if other geometry is added later. **Local exports do not connect
themselves across stacks.** These plans use the existing metal API. Plans with
declared connections use bounded accesses for internal nets, ordered corridor
routes and passive attachment demands, as described below. The `well(...)`
shared-band API remains proposed: the evaluator rejects cross-stack body
membership instead of silently joining same-net wells.

`layout/composition_test.py` covered graph ownership, storage and edit history,
module-wide allocation, explicit body/coverage failures, translation,
overlapping attribution, missing fingers/taps/contacts and accidental well
joining. `composition_check_test_{sky130A,gf180mcuD}` ran DRC, LVS and
extracted-name checks on unequal inverters (both alignments), nested frames, a
schematic pair folded between frames, and translated crossings with dummies.
Their GDS files are ordinary test outputs. These prove primitives; they do not
establish a Miller area improvement or post-layout Spec result.

## Steps

The original step numbers are retained for references elsewhere:

| Original step | State and next work |
| -- | -- |
| 1: rows in Python | Built in !50; concise helpers now create the underlying stack and plan. |
| 2: crossings beside rows | Built in !56; crossings remain local to their stack. |
| 3: groups that share | Serial annotations and nesting built in !69. They inherit the enclosing stack's frame and region. |
| 4: own extent | Independent stack extents, explicit local body membership and tap coverage are implemented. Shared wells remain a later construction. |
| 5: beside | Whole stacks with independent axes and unequal row counts are implemented. Bounded adjacent-corridor connections are implemented. One-row stacks cover rows beside rows. Miller supplies the integration case and post-layout measure. |
| 6: checked pattern claims | Evidence gate open through the DAC; implement claims checked from actual channels, independently of helpers. |
| 7: arrangement helpers | After claims, generate rows plus claims, including compatible diffusion neighbours and explicit rejection of unsupported ratios. |
| 8: dummy rows | After helpers, extend row-end dummies to checked array coverage, without requiring rings. |
| 9: guard rings | Deferred until a substrate-coupling measure exists. Needs own extent, then physical ring checks. |
| 10: clear columns | Built in !69; its independent check now runs in each translated frame. Ring-specific checks wait for rings. |

The implementation sequence for 4 and 5 is:

1. **One production model (completed in !91).** Migrate all current callers,
   storage, queries and edits; test ownership and ID stability; preserve
   geometry and run the whole repository's checks.
2. **Independent stacks and own regions (implemented in !95).** Build unequal
   side-by-side stacks in one module cell, with explicit frame attribution,
   global finger allocation and independent shape checks. Prove legal local
   wells/taps and rejected coverage cases on both PDKs. There is no general
   router yet.
3. **Bounded accesses and declared connections (first slice implemented).**
   Terminal-track and tap-rail exits reserve their demands before local packing;
   ordered corridors join adjacent children with m2 arms/m3 trunks. Fanout and
   the exposed boundary stacks of nested joins are supported. Both PDKs exercise
   a failing default with an authored lane-order solution, resizing, identity
   edits and actual-geometry mutation checks. Passive attachment demands,
   straight joins and passive side exits are implemented; instance attachments
   and paths exporting hidden accesses remain follow-ups.
4. **Complete Miller trial with separate wells (implemented).** Compare the
   existing layout with a core, second-stage and compensation composition at
   unchanged device sizes. Evaluate explicit folding/alignment choices, then
   DRC/LVS, geometric and extracted matching, coupling and every post-layout
   specification. Adopt a PDK's candidate only if the evidence justifies it;
   retain a useful experiment when it does not. GF180 adopts the 25.7% smaller
   candidate; SKY130 retains the single stack. Reproducible sweeps and
   measurements are in the
   [Miller README](../../blocks/miller_ota/README.md#complete-composition-at-fixed-device-sizes).
   This supplies a real baseline for well sharing.
5. **Shared-well construction.** Exercise the rectangular band on unequal
   inverters and Miller before adopting it. Keep local taps initially. Publish
   the area and physical checks, including rejected sharing cases.
6. **Further Miller integration and adoption.** Compare fixed-size compositions,
   then sweep design choices through ordinary cached targets. Adoption needs
   area against the !57 ceilings, matching checks and the complete post-layout
   Spec on both PDKs. StrongARM and the OTAs follow as measured cases, not
   assumed wins. No existing tolerance or waiver is relaxed.

Each step may be split into reviewable implementation MRs. Physical evaluation
of the band can proceed alongside connection work; its production API should
settle only after that evidence. Later techniques and generalizations follow
concrete layouts rather than committing all exploratory code at once.

## Composition design

Everything from here through the evaluation and edit tables describes the
planned composition extension unless explicitly identified as implemented. The
implemented single-stack, independent-stack, corridor and passive APIs are
identified above and below. Other constructor spellings illustrate reviewed
semantics that still need implementation and evidence.

## One model and its identities

`Plan` holds a placement tree, body regions, accesses, routes and root-pin
demands. It also receives the terminal and clearance demands of attached
passives or instances. Completion fills omitted choices; the completed plan
records them explicitly. Both authored and completed plans use the same
validator and geometric primitives. Python values mirror one protobuf owned by
the plan package, with source locations as diagnostic metadata. The same plan,
schematic and PDK produce the same geometry without process-global placement
state.

| Thing | Identity and ownership |
| -- | -- |
| Placement node | A returned object, such as `core`, with a name for listings and diagnostics. A `stack` lists rows or composition bands top to bottom; `beside` lists children left to right. |
| Frame and local routing | Owned by a stack. Its mirrored rows use local x = 0. Columns, crossings, tracks and their order belong to that stack, not the whole cell. |
| Annotation group | Named within its stack; can nest and state `columns="clear"`. Adding an annotation does not create a frame or change row references. |
| Row or tap | A typed object retained in a variable or selected through `core.row("load")` or `core.tap("well_top")`. The lookup covers serial annotations in that stack, not independent child stacks. |
| Device occurrence | A row reference plus a schematic device means **all places of that device in that row**. It does not mean the first matching finger or the first row containing the device. |
| Access | A returned object, such as `signal_out`, with its owning stack, checked terminal anchor, expected net, exit side and technique. |
| Body region | A returned object with explicit row/tap references and bulk net; may span stacks. |
| Corridor and route | Objects referring to their enclosing composition and endpoints. A route owns its topology and lane choices; its endpoint stacks own the local access geometry. |

### Selector spelling and scope

Use **typed, read-only selector methods**: `core.row("load")` for a transistor
row, `core.tap("well_top")` for a tap row, `core.group("pair")` for an
annotation group, `placement.stack("second")` for a child placement stack,
`placement.passives("compensation")` for a passive frame,
`compensation.device("CC")` for its device, and `stage_gap.lane("signal")` for a
corridor lane. `load.terminal("M4", "d", segment="whole")` selects a terminal
anchor from the row. These calls return a specific type or raise `PlanError`
immediately, naming the receiver, requested kind/name and available choices. A
tap requested through `row(...)` is a kind error, not a row with missing
terminal methods. The selectors create no declarations and perform no geometric
placement.

Plural fields retain their ordered contents: `core.rows` is the original tuple
of rows, taps, annotation groups and composition bands; `gap.lanes` is the
ordered lane tuple. Iteration reads the authored order, including unnamed items,
without implying a name-indexed collection or flattening the placement tree.
There is no parallel bracket-lookup API or dynamic attribute lookup such as
`core.load`.

| Considered spelling | Decision |
| -- | -- |
| `core.rows["load"]` | Workable as a separate lookup view, but `rows` already denotes an ordered, heterogeneous tree. Supporting both roles needs additional collection behavior. |
| `core.row("load")`, `core.tap("well_top")` | Chosen: kind-specific return types, explicit lookup and consistency with existing `plan.group(...)`, `instance.pin(...)` and `devices.terminal(...)`. |
| `core["load"]` or `core.load` | Reject: obscures the selected kind; dynamic attributes also collide with API members and cannot expose parameter-generated names statically. |
| A retained row/access variable | Supported directly. Helpers can return typed records of useful references without requiring callers to know internal labels. |

Names are local labels for explicit selection, listings and diagnostics. A
stack's named rows, taps, annotations and child placement nodes share one
namespace, including rows inside serial annotations. Duplicate local labels fail
when the stack is constructed. Annotation insertion leaves row selection
unchanged. Lookup stops at an independent stack: select that child explicitly,
then call its selector. `core.row("driver")` never searches a child stack or
returns whichever matching row is encountered first.

Helpers that create independent stacks may reuse internal labels. Helpers that
add several annotations to one stack must use distinct local labels, or leave
internal rows unnamed and return their references. Fixed helper exports can be
ordinary typed fields such as `stage.signal`; this is a declared field, not
dynamic lookup. `access(...)` returns its reference directly. There is no
`core.access(...)` lookup in this design because the stack does not collect
independently constructed accesses; the plan does.

These lookups inspect their receiver, with no active-plan context or global name
registry. Constructors receive objects, never unresolved `"core.load"` paths.
String device/net names in row pictures and terminal selectors still refer to
the explicitly supplied schematic.

Constructors build values, without registering them in a hidden plan. `Plan`
explicitly assembles the placement and other declarations and checks that every
reference belongs to that graph and the stated owner. An unplaced row or an
access omitted from the plan is an error even if a present object has the same
name. Using one row object twice in one placement is an error too; two
occurrences need two objects. Independent plans may explicitly reuse immutable
fragments. Membership is checked within each assembled plan, without tracking
which other plans have used an object.

For storage, lower the reference graph to typed plan-local protobuf IDs and
retain the labels. Assign new IDs deterministically from the explicit graph,
never Python memory addresses or a process-global counter. Existing IDs survive
edits of a completed plan; a separately regenerated plan need not reuse them.
Loading resolves IDs within that one document and reconstructs typed references.
Offline tools use that loaded plan's objects or explicit queries, rather than
passing unresolved paths to constructors.

References belong to an immutable graph version. Rebuilding a stack does not
retarget previously constructed access objects: those must be rebuilt against
the new stack. An edit of a graph with cross-references must preserve logical
IDs and rewrite its internal references together; it does not mutate old
references held by the caller. Selecting again from the resulting plan obtains
its current objects. This keeps independent variants free of hidden mutation.

Finger allocation stays **module-wide**: split each device's total
`fingers * multiplier` evenly over all its places, including places in different
stacks. Retain divisibility and total-count checks. A new stack does not receive
another complete copy of a device.

A terminal selector also states the local net segment: whole, left or right.
Repeated places in the selected row may feed one segment. If the requested
technique cannot reach that segment unambiguously, resolution fails; it does not
choose a convenient same-net conductor. Individual-finger and
individual-diffusion-end selectors wait for a concrete need. A row occurrence
scales with the device's finger count and follows how its terminals are routed;
a particular finger ordinal would not give that edit stability.

In the composition API, channels will be addressed as `above(row)`,
`below(row)`, or a stack's top/bottom channel, rather than by flattened row
number. A request for the channel immediately above `load` follows that row when
another row is inserted above it. A request that two rows remain adjacent is a
separate checked relation.

## Worked declarations

### An existing single stack

The base OTA keeps its current picture, now in one explicit placement stack:

```python
ota = Plan(
    placement=stack(
        "core",
        rows=(
            tap("vdd", name="well_tap"),
            row("M3 | M4", name="load"),
            row("M1 | M2", name="input"),
            row("M5 M6 | M6 M5", name="bias"),
            tap("vss", name="substrate_tap"),
        ),
    ),
)
```

Completion supplies the existing local turning/routing choices and root-pin
reach, and, in the composition extension, records body-region membership. It
must preserve schematic edge requirements. A serial
`group(..., columns="clear")` around a named row inherits this frame and leaves
its row identity intact.

The explicit single-stack path is implemented. Current callers, parameter
references to plan types, listings, queries and tests have migrated together.
The superseded reader and APIs are removed. Neither stored bytes nor old hashes
are compatibility requirements; changes to drawn geometry still need review.

### Two unequal stacks beside each other

Miller supplies a concrete composition with different row counts and axes:

```python
core = stack(
    "core",
    rows=(
        tap("vdd", name="well_top"),
        row("M5 M8 | M8 M5", name="tail"),
        group(
            name="pair",
            columns="clear",
            rows=(row("M1 M2 | M1 M2", name="input", sd="down"),),
        ),
        tap("vdd", name="well_bottom"),
        tap("vss", name="substrate_top"),
        group(
            name="mirror", columns="clear", rows=(row("M3 M4 | M3 M4", name="load"),)
        ),
        tap("vss", name="substrate_bottom"),
    ),
)
second = stack(
    "second",
    rows=(
        tap("vdd", name="well_tap"),
        row("M7", name="load"),
        tap("vss", name="substrate_top"),
        row("M6", name="driver"),
        tap("vss", name="substrate_bottom"),
    ),
)
placement = beside(
    "stages",
    core,
    second,
    align=channels(above(core.row("load")), above(second.row("driver"))),
)
```

For separate wells, this aligns the centres of the selected channels after
allocating their resources. Bottom alignment is the default; top alignment, row
diffusion faces and access landings are alternatives. One join chooses one
relation, with one anchor per child. To reproduce the spike's exact alignment,
first construct the two vdd rail-access objects and pass those to
`landings(core_vdd, second_vdd)` instead. The channel-centre example illustrates
the API; it is not a measured replacement for the spike's floorplan.

The core's `|` stays its own axis. The second stage is an unmirrored local stack
and can have a different x origin. A mirrored second stack would use its own
axis too. A bare row in `beside` is shorthand for a one-row stack; its body
membership and tap service must still be provided.

Stacks default to separate body regions; annotations inherit membership.
Completion assigns each row/tap exactly one body region and rejects conflicting
memberships. An explicit region overrides this default, for example:

```python
shared_well = well(
    "upper",
    bulk="vdd",
    boundary="rectangle",
    rows=(core.row("tail"), core.row("input"), second.row("load")),
    taps=(core.tap("well_top"), core.tap("well_bottom"), second.tap("well_tap")),
)
```

Including `shared_well` in the plan requires its members to share a legal well;
the declaration is binding. The first construction technique is the shared band
described below. Membership and a rectangular boundary alone do not specify that
placement: the channel-alignment example above is a separate placement choice,
not an additional constraint that the band technique promises to satisfy. This
is not yet a validated Miller floorplan.

Own regions remain separate even on the same net. Implants and rails follow
declared member extents, with required enclosures, rather than the cell's full
width. Incompatible bulk nets, foreign diffusion and illegal well spacing remain
errors.

Tap service is another explicit relation in the completed plan. A shared well
does not remove taps automatically. The declared served rows and rail landings
contribute width demands before packing; placement resolves the extent, which
must remain legal in its body region. A serving tap must cover the served
diffusion's full x projection and meet the maximum y distance. PMOS service
needs a connected common well; substrate service needs the existing unobstructed
path over that projection. Substrate region names partition coverage checks, not
silicon: they share the substrate bulk net and make no isolation claim.

### Constructing a shared well

Two techniques seem plausible. The recommendation for the first implementation
is **one rectangular well band across adjacent sibling stacks**. A later
technique could connect local wells with a **stepped boundary**. Selecting a
technique is binding; failure must not silently switch between them or leave the
members in separate wells.

**Shared band.** Membership must form one contiguous run of PMOS rows and well
taps in each participating stack. All stacks between the leftmost and rightmost
participant must participate. An incompatible row between members is a topology
error, not a request to reorder it. The join coordinates the band before the
stacks' row positions are frozen:

1. Pack each participating run with its declared channels, accesses and taps.
   Compute the vertical interval enclosing its diffusion and taps with the PDK's
   well enclosure. Internal row spacing remains compact.
2. Use the largest required interval height, including minimum well width, as
   the band's height. Align the runs' enclosing intervals at the band's bottom
   edge. Extra height stays above a shorter run; it is not distributed between
   that run's devices and taps.
3. Pack each stack's remaining rows below or above the band according to their
   authored order. They must clear the common well boundary, even where the
   local PMOS run is shorter. Channel capacity and other shape clearances can
   require additional space outside that boundary.
4. Place stacks in x using their own axes, widths and declared corridors. Draw
   one well rectangle spanning the members' enclosure demands and meeting
   minimum well width in x too. Snap all bounds to the PDK grid. Its complete
   footprint, including the space between stacks, participates in clearance
   checks against other regions and attached geometry.

The band reserves body space; it does not fill that space with implants, extend
every rail or share taps. Those retain their declared extents. Local tap service
moves with the packed run. A wider row can require a wider tap; a taller run can
still exceed tap reach and require an authored extra tap. Cross-stack tap
service needs its own coverage check.

For Miller, the core's tail, input pair and vdd taps occupy one run, and M7 and
its tap occupy the other. Both substrate sections go below the common bottom
boundary. Increasing M7's height grows the band upward when necessary; its width
grows the horizontal enclosure. Neither edit lets the rectangle swallow M6 or
the core's NMOS rows. Adding a compatible member means updating membership
explicitly; inserting a foreign body row between members fails. Rows above the
band move outward when it grows.

This is a finite packing rule, with an area cost: a short run reserves unused
well area beside a tall one, and rows above it must clear that height. It also
changes the evaluation contract. Shared stacks are not independently finished
rigid boxes; the parent coordinates a boundary inside them before their final
routing is drawn. Local x axes and row identities remain local. The first band
technique supports one shared band at a join of adjacent stacks. Arbitrary
overlapping band declarations and an independently chosen channel/landing
alignment on top of the band are outside that first technique. Such relations
need an explicit rule for allocating slack, not an order in which one
declaration overrides another.

**Local rectangles with a connecting strip.** Keep one enclosed well rectangle
per participating run and join adjacent rectangles through a declared,
body-clear corridor. A particularly small first variant fills their common
vertical interval across the gap. That interval must be thick enough to form a
legal well connection under the PDK's rules. For two rectangles this gives a
stepped outline when their top or bottom edges differ.

This can preserve an independently selected stack alignment and avoid the band's
unused well area. It still reserves the connection before packing: the corridor
cannot contain incompatible diffusion, and neighbouring rows, other wells and
attached passives must clear the entire resulting boundary. If resizing removes
sufficient vertical overlap, report that specific conflict. Do not discover a
dogleg, move an authored alignment or enlarge a rectangle over foreign diffusion
as a fallback. Local taps remain in place; connection alone does not establish
cross-stack tap service.

The extra work is checking the connected union's width, corners, notches and
external spacing on both PDKs, and its actual well-edge matching. A sum of legal
rectangles is not by itself a proof of a legal connected well. This technique is
credible as a later alternative, but the !84 experiments tested only rectangular
wells. It is not in the first implementation scope.

The next small construction spike should exercise the band on unequal inverters
and Miller, retaining local taps. Vary the height and width of either run, add a
member, and insert a substrate row above or below it. Check that outside rows
follow the boundary, slack stays outside compact member runs, and the result is
deterministic. Negative cases should include an incompatible row inside a run,
different bulks, a conflicting extra alignment, insufficient tap reach and a
foreign obstacle in the spanning footprint. Check the drawn region, DRC, LVS and
well-edge matching on both PDKs; area determines whether this technique is worth
adopting in a block. The construction above is a design recommendation, not new
physical evidence.

### A connection between the stacks

The parent passes access objects into the route. Row selection is scoped to the
stack object already constructed above:

```python
signal_out = access(
    "signal",
    within=core,
    net="y",
    anchor=core.row("load").terminal("M4", "d", segment="whole"),
    exit="right",
    balance="local_mate",
)
signal_in = access(
    "signal",
    within=second,
    net="y",
    anchor=second.row("driver").terminal("M6", "g", segment="whole"),
    exit="left",
)
stage_gap = corridor(
    "gap",
    within=placement,
    between=(core, second),
    lanes=("signal", "bias", "vdd", "vss"),  # left to right
)
signal = route(
    "signal",
    net="y",
    endpoints=(signal_out, signal_in),
    corridor=stage_gap,
    lane=stage_gap.lane("signal"),
)
plan = Plan(
    placement=placement,
    accesses=(signal_out, signal_in),
    corridors=(stage_gap,),
    routes=(signal,),
)
```

The assembly makes registration explicit. This excerpt shows only `y`; a
complete Miller plan also connects `ibias`, supplies, compensation and root
pins. Completion cannot omit another shared net. The optional common-well
example is a separate membership illustration; it is not included here.

The terminal constructor can check that the selected row contains M4, and the
access constructor can check that the row belongs to `core`, without knowing
final coordinates. Checking M4.d's net requires the explicitly supplied
schematic; landing size and clearance require the PDK and packing. Object
references remove unresolved layout paths, not those dependencies.

`terminal_track` extends the selected existing m2 track to a bounded landing
outside the local conductors. Its demand includes the pad for the declared
connection. `local_mate` requests a reflected local stub on the declared mate
segment and fails if no mate exists. It does not claim that the full route has
balanced parasitics.

`m2_m3_tree` joins outward-facing m2 arms to an m3 trunk in the named corridor,
with PDK vias. Several endpoints on one trunk provide fanout. The implemented
`rail_side` primitive selects a named tap and extends its m1 rail sideways to an
outside via1 and compact m2 landing, at the tap's y. It does not create an
adjacent channel track. Its complete metal and via footprint counts in row
spacing before stacking; tap diffusion stays at its intrinsic width. `access`
chooses `terminal_track` for a terminal and `rail_side` for a tap, and stores
the technique explicitly in the plan. `Route` currently has one construction,
the m2/m3 tree. Lane and channel orders are binding. Crossings need a declared
technique.

Each resolved access returns its ID, net, layer, frame, exit side and bounded
landing geometry. The parent may attach the declared wire/via there; it cannot
select another terminal or a different side. Multiple access names may reach the
same net, such as separate signal and compensation exits. They are internal
geometry, not module pins or new schematic nets.

The first connection slice was exercised in `connection_cases.py`, until !230
deleted it. Once connections are declared, every access must participate and
every net shared by stacks must have a declared connecting path. Internal nets
receive only their local routing and bounded exits; they are not promoted to
full-height local ports. Root ports retain their reach to the final cell
envelope, including later geometry. This is checked even for a plan with no
connection declarations, which can still use the existing imperative metal API.

Corridors belong to an adjacent pair of direct children of a `Beside`. A nested
child can expose its boundary leaf stack directly to that gap. An interior stack
hidden behind another child needs an explicit series of connections through
child gaps; a hidden-access export/path abstraction is not implemented. Each
route in this slice spans one gap; fanout may include several anchors on either
of its two boundary stacks. No obstacle search, implicit transit or alternative
topology is attempted.

The compact-access experiment established the need to declare compensation's
entry and placement: removing the tall internal `y` column also removes the
freedom to attach at any height. A passive attachment therefore supplies its
terminal layer/pad, selected group access, connection technique and alignment
before packing. The resistor's body return and clearance count too. Intrinsic
passive geometry can be measured first; its final placement waits. An instance
attachment will similarly use an actual child pin.

### Passive attachments implemented by composition

Passive declarations reference schematic devices, whose sizes remain in the
schematic. Existing imperative `Layout.resistors` and `Layout.capacitor` remain
available. For a composed plan:

```python
rz = resistor("RZ", flipped=True)
cc = capacitor("CC", contacts="left")
compensation = passive_stack("compensation", cc, rz).join(
    cc.terminal("a"), rz.terminal("b"),
)
signal = access(
    "compensation_signal", within=compensation, net="y",
    anchor=rz.terminal("a"), exit="left",
)
output = access(
    "compensation_output", within=compensation, net="out",
    anchor=cc.terminal("b"), exit="left",
)
body_return = access(
    "compensation_ground", within=compensation, net="vss",
    anchor=rz.terminal("body"), exit="left",
)
```

The enclosing `beside("amplifier", core, second, compensation, align="top")`
includes this passive frame alongside transistor frames. Routes join those
accesses to declared right-facing accesses on `second`, using the same
corridor/lane mechanism as inter-stack routing. Miller's `y` connects from the
core into the second-stage stack and leaves it again for compensation; no route
silently crosses a hidden frame.

`passive_stack` lists devices from top to bottom. Without a join, neighbouring
device centres align. A straight join aligns the selected terminal centres in x
and connects vertically on the higher terminal metal, with the required via
stack at the other terminal. It requires adjacent current device references and
equal terminal nets. The library does not search for a different terminal, move
the wire around an obstacle or repair a failed join. The device ordering, join
or composition must change if the declared construction cannot fit.

Intrinsic drawings are measured first. Join via pads and side-access arms/pads
count in vertical placement; intrinsic passive clearances count too. A side
access extends its selected native terminal outward and descends to m2 outside
the passive geometry, including capacitor-plate clearance. Thus a large via
stack does not have to fit in a previously packed transistor channel. The
enclosing composition reserves the complete passive footprint and its corridor
lanes before placing neighbouring frames and extending root pins. Changing
device size can change geometry or make a binding construction fail; it cannot
change the declared connection to a different terminal.

`composition.passives(name)` and `passives.device(name)` select current objects.
`passives.with_device(old, replacement)` rewrites the local join references;
`Plan.with_placement` then rewrites accesses and retains IDs by lineage, just as
for transistor rows. Device choices, joins and accesses round-trip through
`plan.proto` and `describe()`.

The finished-cell checks re-resolve native device geometry and attachment
requirements from the schematic and declarations. They check actual terminal
metal, cuts, joins, side exits, substrate contacts and the final pin envelope.
Resistor contacts have passive ownership; they do not count as transistor tap
rows or isolate the resistor body from the module's substrate.

The initial passive construction supports upright resistors (optionally flipped)
and MIM capacitors with contacts on either side, straight adjacent joins, and
left/right accesses. Module pins still use transistor-stack columns; a port
present only on passives is rejected explicitly. General passive placement,
arbitrary rotations, instance pins and hidden-child exports are not implied by
this slice. The feedback fixtures exercise both sides and resizing through
DRC/LVS on both PDKs; Miller supplies the complete production trial without a
compensation-specific router.

The straight-access construction cannot send both MIM terminals toward the same
neighbour: their native-metal paths and side landings conflict. The RC
construction takes one capacitor terminal vertically through its adjacent join.
A regression checks that both contact sides and placement sides report this
limitation on both PDKs; a declared local detour remains a future extension.

All six newly failing GF180 Miller size perturbations have authored repairs
through the existing API: corridor lane order, a different named ground tap, a
different terminal of the same signal net, or resistor orientation.
`framework_tests/miller_ota_routing_test.py` retained each default failure and
repaired plan through serialization, DRC, LVS and extraction-name checks, until
!230 deleted it. These demonstrate physical expressiveness without automatic
rescue; they do not establish electrical or matching qualification at those
changed sizes.

## From declarations to geometry

The first evaluator deliberately supports an ordered calculation:

1. **Resolve identities and topology.** Check device counts, row ownership,
   terminal nets, local segments, frame bindings and region membership.
   Completion fills open choices in a stable order and exposes the completed
   plan. Explicit choices remain binding.
2. **Collect demands through the whole tree.** Every route, access, mate stub,
   via pad, rail exit, root pin and passive/instance attachment declares its
   resources. Body regions declare their construction technique and affected row
   runs. Propagate nested requests to their owning stack. A child is not drawn
   and frozen before its parent connections and regions are known.
3. **Build and pack local resources.** Allocate fingers globally, build row
   primitives, place local columns and include exit arms/pads in track extents
   before channel packing. Reserve corridor lanes and edge-pin columns. When
   overlap depends on later placement, reserve separate ordered slots
   conservatively instead of assuming future track sharing.
4. **Place the declared composition.** With separate wells, stack rows with the
   resulting channel capacity and align children at the join's selected vertical
   datum. A shared-band join instead packs its member runs, resolves the common
   interval and places the remaining rows outside it as above. Compute
   horizontal separation from shapes, complete body boundaries and corridor
   resources. Nested joins proceed bottom up after demand collection; the
   initial shared-band technique applies to adjacent sibling stacks.
5. **Realise and validate.** Construct region boundaries, rails, landings, wires
   and pins. Extend root pins to the finished envelope, including attached
   passives. Their reserved paths must remain legal. Check tap reach, spacing,
   connectivity and all declared relations before returning geometry.

These stages may enlarge a group for declared resources. They do not retry with
a different anchor, topology, layer, lane order or body region. There is no
draw/check/grow loop until something happens to fit. If a late bound cannot be
met by this sequence, report the conflicting declarations and the unsupported
dependency, or the concrete clearance/tap/route conflict.

For the first version, two independent channel alignments between the same
stacks, a shared band combined with an additional channel alignment, or an
alignment that changes previously packed channel orders are unsupported. The
separate-well path supports the demonstrated Miller alignment. The band path is
a new recommendation requiring the construction spike above; more coupled
relations need a separately specified evaluation rule.

The implemented default fills an omitted corridor at the unique adjacent join
faced by the **authored** endpoints, then fills omitted lanes in route
declaration order. It does not choose anchors or exit sides. A named lane is
preferred when it matches the route's name; otherwise an existing corridor's
first unused lane is used. An explicit corridor must have enough lanes. The
completed plan records every choice and is idempotent. Existing local row
completion remains available. Failure asks the author to change the plan; it
does not activate a circuit-specific rescue or simulation inside layout
generation.

## What survives an edit

| Edit | Required result |
| -- | -- |
| Resize a device without changing its row or terminal net | Same access identity and anchor; recompute geometry. It may fail a real capacity, tap or matching constraint. |
| Insert an unrelated row or annotation group | Row and access references remain; coordinates and immediate channel neighbours may change. |
| Grow a member of a shared well band | Recompute the band and keep foreign rows outside it; preserve compact spacing within other member runs. Tap reach and matching can still fail. |
| Insert an incompatible row between shared-band members | Reject the declared topology; do not reorder the row, split the well or switch construction technique. |
| Fold M6 into `driver_upper` and `driver_lower` | Select `second.row("driver_lower")` to anchor M6's places there. Connect every other occurrence through the local plan. References to a removed old row fail until explicitly edited. |
| Reconnect M4.d from `y` to another net | `signal_out` fails its expected-net check, even if other metal still carries `y`. |
| Change a name through a whole-plan edit | The resulting plan keeps the object's logical ID and updates its internal references. Explicit source lookups by the old label must be updated. |
| Rebuild a stack but reuse an access object from the old version | Fails ownership validation, even with identical labels. Construct the access against the rebuilt stack. |
| Remove the access referred to by `signal_out` from the plan | Its parent route fails; another access to `y` is not substituted. |
| Turn a row so its terminal faces another channel | A terminal-relative anchor follows the terminal; an explicitly named channel must still agree or fail. |
| Move `second` to the left of `core` | The declared side/corridor relation fails until the exits and topology are edited. |
| Translate the whole composition | Geometry translates exactly; identities, local choices and checks are unchanged. |

These guarantees preserve declared meaning, not success under every edit. For
example: `stages.signal: core.signal exits left, away from stages.gap` is a
useful failure. An authored right exit must use the same evaluator and checks as
a generated right exit.

The accessor choice was exercised in a throwaway authoring probe with 14 passing
cases: both spellings select the same object; kind/label failures,
attribute-like labels, nested scope boundaries, annotation insertion, duplicate
labels, unnamed helper rows, folded devices, independent helper instances,
equal-looking foreign references, stale owners, duplicate placement and wrong
endpoint/lane ownership. The probe tests the reference semantics, not geometric
feasibility, static type checking, serialization or the whole-plan editing
implementation. The single-stack ownership, selector, stale-reference and
deterministic storage cases became production regressions in
`rows/graph_test.py`. Cross-stack and route reference, edit, storage and
geometry cases became production regressions in `layout/connection_test.py`,
until !230 deleted them; the probe itself is not production code.

## Checks and composition scope

Geometry checks must stop finding all rows from global horizontal bands. Retain
named stack/row placements as attribution candidates, recognise fingers and taps
from actual shapes, and require unique coverage, expected device
identities/counts and agreement with the declared row order. Bind reflected row
occurrences to their stack's frame and the schematic's device correspondence.
Require complete, non-overlapping coverage of the requested mirrored devices: a
physical finger cannot satisfy two different frame bindings. This introduces no
per-frame schematic net correspondence. Check reflection locally; check wells
and neighbouring metal in world coordinates and retain module-wide extracted
electrical comparisons. Inject wrong transforms, missing shapes and overlapping
attribution in tests so metadata alone cannot certify a technique. Ambiguous
parallel-device recognition remains an error; this change does not give
LVS-merged devices invented identities.

| Composition scope (subsequent MRs) | Deferred until a concrete layout needs it |
| -- | -- |
| Current row techniques, serial annotations, translated local frames, unequal and nested stacks; one datum for separate-well joins or one shared well band | Device rotation, arbitrary coupled alignments, automatic reflection of whole groups |
| Typed whole/left/right terminal-segment accesses, bounded rail exits, declared corridors and fanout | Individual-finger selection, obstacle-search routing, implicit layer changes |
| Nested connections with declared child-access exports and corridor paths | Automatic transit through intervening stacks or automatic route-topology discovery |
| Own wells, explicit tap coverage, bounded rails; one rectangular shared band across adjacent sibling stacks, subject to its construction spike | Connected local wells with stepped boundaries, arbitrary well polygons, diagonal tap shortcuts, rings and isolation claims |
| Existing passives/instances supplying attachment demands; existing root-pin edge/reach contracts | A replacement for every imperative `Layout` operation or a general passive router |

Nested exports refer to a child access and any route needed to reach the
parent's declared corridor. They introduce no net namespace. A hidden child
landing is not automatically reachable through another child. Geometry added
after composition receives ordinary checks, not retroactive replanning: anything
that constrains this plan's packing or attachments must be declared earlier.

The migration retains one module cell per finished hierarchy and independent
layout choices across independent hierarchies. It introduces no global layout
registry, simulation in block code or change to Bazel's simulation-cache
boundary. Later electrical evidence uses ordinary cached build/spec targets.

Implementation should demonstrate: existing single stacks on the one model; two
unequal stacks with local reflection and own regions; a legal common well and
tap plus rejected sharing cases; opposing routes, fanout and a nested export; an
authored alternative after default failure; and the edit cases above. Each new
physical primitive needs connectivity, DRC and LVS evidence on both PDKs and a
check against the drawn cell.

Miller is the integration case, at fixed sizes first. Adoption separately
requires area against the existing ceilings, geometric and extracted matching
checks and the complete post-layout Spec. The complete GF180 trial now supplies
that evidence. The earlier experiments established bounded access semantics;
neither they nor the Miller result establish a passing StrongARM floorplan. No
tolerance or existing waiver changes as part of this migration.

## Earlier steps and evidence

The measurements below explain the motivation. They describe the original blocks
and parameters, not the latest main or a forecast of composition's area savings.
Current block READMEs and ordinary build/spec targets are the source for
adoption decisions.

### Step 1 as built

!50 introduced Python row items, partial turnings, source-aware errors and
completion. The new explicit stack preserves those semantics. Golden tests cover
the row geometry; the migration also tests the changed API and storage.

### Step 2 as built

!56 made crossing channels explicit and checked crossings from the drawn cell.
StrongARM and double-tail offered input quads crossing next to the pair, but
their measurements did not justify adopting that choice. Retain the configurable
technique and its physical checks.

### Step 3 as built

!69 introduced nested serial annotations before own extents. Their flattened
rows draw as before unless a group requests a clear-column policy. Labels now
live in their stack's namespace; an annotation creates no local axis.

### Step 10 as built

!69 added `columns="clear"`, checked from the drawn cell. The low-offset OTA
keeps its pair clear, Miller its pair and mirror, on both PDKs; StrongARM's
selected parameters keep neither clear. This excludes unrelated columns, not
every conductor of another matched member. Rings remain separate work.

### What one stack can't say

| Technique | Findings | What it costs today |
| -- | -- | -- |
| A guard ring around one group | !38/6, !40/8 | Tap rows span the cell. The low-offset OTA has four on SKY130, each about 2 µm of height with its channel, where its designer wanted a ring around each quad; without the substrate tap row between the load and the pair, the pair's upper row is 20.9 µm from a tap (15 µm allowed). The folded cascode's input pair, in a well of its own on `tail`, has a tap row below it and none above, where a ring would close it. |
| Common centroid in two dimensions, with dummies around the array | !34/2, !34/4, !34/7, !34/11 | The mirror bank draws its array as a picture of six rows. Its dummies are a schematic device, `MD`, sized by a parameter that only the layout needs; at the units' length they are 25 % of each row's diffusion, and their gates steer the rows' turning. Nothing knows the array's centre, and nothing checks it. |
| Rows beside rows; a device on one side only | !40/7 | A picture's rows are centred one above the other, and a device in a mirrored row is split across the axis. So the folded cascode's seven bias devices go into the core's rows with two fingers each, and `bnc`'s columns run 51.8 µm through the core beside the inputs' pins, coupling 2.19 fF to each. Beside the rows they would leave the cell's area as it is. |
| Wells only as wide as their rows | !40/3 | The folded cascode's input-pair well is 40.7 × 13.6 µm under rows 24.8 µm wide (GF180MCU). Its capacitance to the substrate is on `tail`: 68.4 fF of `tail`'s 112.7 fF, at about 1.8 fF per µm of width. |
| Full-width rows | !33/9, !34/11, !38/6, !38/8, and !36/11 | The StrongARM is 155 µm² for 28 µm² of diffusion on SKY130 (188 µm² before !49's pins), and about half of the fast OTA is empty. In the double tail's wanted picture, 23 `m3` columns take 14.5 µm of its 15.8 µm width on SKY130. |

layout_coverage.md's summary counts four findings under "One stack of rows, each
across the cell" (!33/9, !34/11, !38/6, !38/8). Its aspect-ratio row lists a
fifth, !36/11, in which the columns set the width.

## Pattern claims, helpers and dummies

Claims describe what must be checked from geometry. Helpers construct a
placement and its claim; they do not certify their own output. Start with
mirrored/interdigitated arrangements, ABBA/BAAB and cross-coupled quads where
used, and weighted two-dimensional common centroids for the arrays. Keep claims
separate from precise matching intent. Shared primitives may emerge from these
cases; the API need not add a special routing or packing rule for every block.

### DAC requirements for steps 6 to 8

The [DAC's layout findings](../../blocks/current_dac/README.md#layout-findings)
and [independent channel test](../../blocks/current_dac/current_dac_test.py) add
these implementation and test requirements to the remaining steps:

- **Step 6, claims from channels.** Count every member's actual channels against
  its schematic fingers times multiplier, retaining the weighted ratios; the
  DAC's M0 to M4 are 1 : 1 : 2 : 4 : 1, with 4 : 4 : 8 : 16 : 4 channels at the
  selected sizes. Measure channel-area weighted centroids along both axes,
  rather than centroids of row labels. Include a grouped placement as a negative
  case, as the DAC's rows-engine layout offered until its picture replaced it
  (its README's finding 7), and a deliberately missing or misweighted member.
  Whether the claim stores unit counts remains an API question; the checker must
  establish them either way.
- **Step 7, compatible diffusion neighbours.** A dealing that cancels first
  moments can still isolate active fingers inside a row. The DAC's initial
  middle rows had a common centroid and end dummies but left all eight M1/M4
  fingers at diffusion edges. Its corrected picture pairs identical fingers
  before sharing sources between pairs. Exercise both pictures, both PDKs,
  ratios and nondivisible finger counts: the helper must produce compatible
  neighbours or reject the unsupported case explicitly. Never repair an
  unsupported ratio by silently changing its channel count. Check the resulting
  shapes independently of the helper.
- **Step 8, claimed dummy coverage.** Verify the requested counts, sizes,
  off-state ties and positions from the cell, including both outer ends of every
  active row and the full claimed top/bottom dummy rows. End dummies alone
  cannot fix internal diffusion breaks. Test zero coverage, missing and
  misplaced dummies, and channels at internal edges; run the matching dummies
  rule as well as the claim's coverage check. Compare dummy-row alternatives
  without rings while step 9 remains gated.
- **Keep precise matching separate.** A `CommonCentroid2d` claim establishes its
  stated first moments and coverage. Precise intent additionally checks
  dispersion, diffusion lengths, metal, well edges, wiring drops and coupling.
  The DAC's coincident centroids leave unequal second moments and diffusion
  extents; its clear group still admits its own drain columns over other
  members' gates. Keep these measured shortfalls explicit, including when the
  claim passes. A passing linear-gradient spec establishes neither
  quadratic-gradient rejection nor an unmodelled stress benefit. Do not weaken
  precise intent to make a helper pass.

The DAC sweeps pass DRC, LVS and selected area/linear-gradient tests for all six
layouts on both PDKs; full electrical acceptance is for the chosen parameters.
Retain that distinction when comparing helper output. The README holds the
measurements; these requirements do not revise the older probe's tables.
Higher-order gradients and stress models remain separate follow-ups, and
substrate isolation remains step 9's gate.

## Appendix: the probe

Historical scratch measurements, not current acceptance results. The probe ran
on `main` at 91ebd1f, during the original proposal. It draws each merged block's
layout at its own parameters in process (`LayoutGenerator.draw`) and measures
the flat cell's shapes:

- a row of transistors is a run of `diff` shapes that overlap in y;
- row fill is the sum over the rows of their diffusion's extent in x times their
  height, against the cell's width times their height;
- each n-well's width is set against its PMOS diffusion's extent plus twice the
  PDK's enclosure of diffusion by the well;
- the rules come from `Tech`.

Its StrongARM on SKY130 is the README's then, with every pin over the cell's
height: 188 µm² for 28 µm² of diffusion. Since !49, whose inputs' pins reach
only the bottom, it is 9.89 × 15.655 µm, 155 µm², for the same diffusion (its
golden file's bbox).

| Layout | Cell (µm) | Area (µm²) | Diffusion | Rows' widths, from the top (µm) | Row fill | n-wells (all on `vdd`): width, and as wide as their rows |
| -- | -- | -- | -- | -- | -- | -- |
| StrongARM, GF180MCU | 13.46 × 19.10 | 257 | 39.3 µm² (15 %) | 6.44, 2.62, 12.60, 1.96 | 47 % | 13.46 µm, 7.30 µm (−46 %) |
| StrongARM, SKY130 | 12.03 × 15.65 | 188 | 28.1 µm² (15 %) | 3.16, 1.63, 9.53, 1.97 | 37 % | 12.03 µm, 3.52 µm (−71 %) |
| OTA, GF180MCU | 31.46 × 13.68 | 430 | 121.2 µm² (28 %) | 20.52, 30.60, 9.48 | 64 % | 31.46 µm, 21.38 µm (−32 %) |
| OTA, SKY130 | 27.97 × 11.87 | 332 | 108.1 µm² (33 %) | 18.49, 27.61, 7.93 | 64 % | 27.97 µm, 18.85 µm (−33 %) |
| fast OTA, GF180MCU | 21.62 × 13.18 | 285 | 50.0 µm² (18 %) | 4.04, 7.72, 20.76 | 42 % | 21.62 µm, 4.90 µm (−77 %) |
| fast OTA, SKY130 | 16.21 × 11.37 | 184 | 34.4 µm² (19 %) | 2.57, 4.89, 15.85 | 39 % | 16.21 µm, 2.93 µm (−82 %) |
| low-offset OTA, GF180MCU | 27.96 × 36.93 | 1033 | 345.6 µm² (33 %) | 27.10, 27.10, 20.52, 20.52, 9.48 | 73 % | 27.96 µm, as wide (0 %) |
| low-offset OTA, SKY130 | 85.09 × 41.56 | 3536 | 2091.7 µm² (59 %) | 84.73 (four rows), 7.93 | 93 % | 85.09 µm, as wide (0 %) |
| preamplifier, GF180MCU | 22.50 × 28.37 | 638 | 112.2 µm² (18 %) | 3.56, 7.72, 7.72, 21.64 | 42 % | 22.50 µm, 4.42 µm (−80 %) |
| double tail, GF180MCU | 12.34 × 21.93 | 271 | 56.4 µm² (21 %) | 6.76, 5.16, 11.40, 1.96 | 61 % | two: 12.34 µm each, 7.62 and 2.82 µm (−38 and −77 %) |
| double tail, SKY130 | 10.77 × 20.69 | 223 | 34.1 µm² (15 %) | 5.41, 3.12, 5.89, 1.11 | 42 % | two: 10.77 µm each, 5.77 and 1.47 µm (−46 and −86 %) |
| mirror bank, GF180MCU | 68.98 × 31.41 | 2167 | 822.2 µm² (38 %) | 68.52 (six rows) | 99 % | none |
| mirror bank, SKY130 | 66.74 × 26.84 | 1792 | 797.9 µm² (45 %) | 66.49 (six rows) | 100 % | none |
| current mirror, GF180MCU | 9.94 × 5.27 | 52 | 19.0 µm² (36 %) | 9.48 | 95 % | none |
| current mirror, SKY130 | 8.18 × 4.48 | 37 | 15.9 µm² (43 %) | 7.93 | 97 % | none |
| inverter, GF180MCU | 3.62 × 8.44 | 31 | 4.1 µm² (13 %) | 1.16, 1.16 | 32 % | 3.62 µm, 2.02 µm (−44 %) |
| inverter, SKY130 | 3.64 × 6.71 | 24 | 2.0 µm² (8 %) | 0.68, 0.68 | 19 % | 3.64 µm, 1.04 µm (−71 %) |

What the numbers say for the design:

- **Wells.** Every well is on `vdd`, so wells as wide as their rows buy these
  blocks area only, of the wells and not of the cell, as its widest row and its
  columns set its width.
- **Rows beside rows.** Row fill bounds what they could recover. In the
  StrongARM on SKY130 and the double tail there, the widest row is 9.53 of 12.03
  µm and 5.89 of 10.77 µm: columns outside the rows set the rest.
- **Arrays.** In the arrays, groups buy rings and dummies, not width.

The rules that a ring and an own well cost, from the descriptors through `Tech`:

|  | GF180MCU | SKY130 |
| -- | -- | -- |
| space between diffusion and tap | 0.28 µm | 0.27 µm |
| n+ or p+ past diffusion | 0.23 µm | 0.125 µm |
| n+ or p+ past tap | 0.16 µm | 0.125 µm |
| a contacted tap's width | 0.36 µm | 0.17 µm |
| n-well past diffusion | 0.43 µm | 0.18 µm |
| n-well past tap | 0.12 µm | 0.18 µm |
| n-well to diffusion outside it | 0.43 µm | 0.34 µm |
| n-well to tap outside it | 0.12 µm | 0.13 µm |
| n-wells apart | 1.40 µm | 1.27 µm |
| latch-up distance | 20 µm | 15 µm |

A second historical scratch probe ran under the repository's Python 3.12 and
printed the lines at which a call over several lines runs its nested calls and
loads its strings: each nested call at its own line, a string given directly as
an argument at its own line, and a tuple of strings as one constant at the
tuple's first line.

A third, also in the MR's description, ran the original proposal's rule of where
a message points under the same Python: a holding call found its position from
its caller's frame (`f_lasti` in `co_positions()`), and the `ast.Call` at that
position in the file read through `linecache`. Every item took its own line:
strings before and after a starred argument, a string held in a variable, the
two rows of a helper spread with `*` (the helper's line), a group's `rows=`
tuple with a starred helper in it, and a group whose `rows=` is a helper's call.
With two starred arguments, the items they gave fell back to the call's line and
their index, and a string after them took its own line.

A fourth, also in the MR's description, ran the repository's ty (0.0.84, with
warnings as errors, as the repository runs it) over `group`'s and `ringed`'s
overloads as the original proposal's Python types and helpers sketched them (its
helpers, step 7, are now under
[Pattern claims, helpers and dummies](#pattern-claims-helpers-and-dummies)), on
stand-ins for the types. It accepted the forms that the original proposal wrote:
rows written out with or without `claim=` and `ring=`, a helper's value as
`rows=` with `extent=` or `columns=`, one between a ring's tap rows, and
`ringed` with either. It refused each of these: `claim=` beside a `Claimed`
given as `rows=`, beside one among a tuple's items, and beside a tuple typed as
able to hold one, for `group` and for `ringed`; `ring=` beside a `Claimed` given
as `rows=`; and a string as `rows=`. For `claim=` beside a `Claimed`, its
message names the `rows=` argument, as the one overload that takes `claim=`
wants a tuple of items there; for `ring=` beside one, it says that no overload
matches. With a `ty: ignore` comment on each refused call it passed, and with
`ring=` added to `group`'s overload for a `Claimed`, or `claim=` to `ringed`'s,
it failed on the calls that they then accepted: an ignore comment that matches
nothing is ty's `unused-ignore-comment`, a warning.
