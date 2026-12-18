<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Physical interfaces for hierarchical layouts

**Draft for review.** The examples below propose a language change. Today
[Stick](../stick_format.md#edges-and-pins) exports pins on the objects that draw
them. No implementation or block migration is part of this proposal.

Open [the interactive study](physical_interface.html) locally. Select `topp` and
follow it from Interface to Logical to Proportional. Inspect XC, go back and
offset the array. Then try the four-stage comparator and remove one feed. Which
block needs changing in each case? The HTML is self-contained and uses selected
ports and illustrative faults. It runs no layout checks.

## Reading a block's interface

Start with [the inverter](../../blocks/inverter/inverter.stk). Its author
already sizes the pin columns for the pads of vias that **another block** will
draw. Its [buffer](../../blocks/buffer/buffer.stk) places two inverters and
joins their pins from m4. If an edit leaves no room for a promised m4 landing,
the inverter's own build should fail, even if nobody builds the buffer.

```python
layout(
    interface = interface(
        ports = [
            port("a", a_pin),
            port("y", y_pin),
            port("vdd", vdd_pin),
            port("vss", vss_pin),
        ],
        guarantees = [
            abut("left", "right"),
            landing("a", from_layer = "m4", min_cuts = 1),
        ],
    ),
    frames = [
        # As today, with the exports moved out of the columns.
        ...
    ],
    statements = [
        single_cuts(["vdd"], when = gf180),
        single_cuts(["a", "vdd"], when = sky130 and well_tap),
    ],
)
```

Read an interface from the point of view of the block that declares it.

| Section | Question | Checked where |
| -- | -- | -- |
| `references` | What can another layout align to? | Resolve in this layout and transform on placement |
| `ports` | Where can another layout touch each schematic port? | Check correspondence and physical support here, then check actual attachments in the assembly |
| `guarantees` | What must this implementation provide? | On this block alone |
| `requires_from_parent` | What must someone integrating this block do? | On each placement, or explicitly forward the remaining obligation |

A complete block layout declares its interface once. Only `ports` is mandatory.
The interface can come first because Stick already knows a thing above its
label. A layoutless block has no physical interface. Keep internal subcells
private and keep their existing cut and connectivity rules.

### Ports, terminals and access

A **port** is the schematic net at the boundary. A **terminal** is a separately
addressable place to connect that port. An **access region** is a piece of metal
a parent can use to reach a terminal. A physical **attachment** belongs to a
particular placement. Two possible via positions give no information about how
many attachments the designer requires.

Consider three ways to expose a supply. These are alternatives, each showing
just one port.

```python
port("vdd", supply_column)

port("vdd", access = [edge_part(supply_column, "top"),
                      edge_part(supply_column, "bottom")])

port("vdd", terminals = [
    terminal("left", vdd_left),
    terminal("right", vdd_right),
])
```

The first exports a whole run. The second offers a choice of two ends of one
terminal. The third gives the parent two stable names. The author could require
both feeds.

```python
requires_from_parent = [
    connect("vdd", all_of = ["left", "right"]),
]
```

- A single terminal needs no policy declaration. Where the schematic requires a
  connection, one attachment suffices. Existing schematic rules for unused
  instance pins still apply. A schematic port with `no_connect = True` still
  needs a physical export, as [today](../schematic_format.md#ports).
- For multiple named terminals, require an explicit policy covering the set.
  `all_of` needs an attachment at each, `any_of` at least one, with additional
  attachments permitted. Start with one of these over the entire set, or
  `all_terminals = True` for an elaborated family. Reject omissions, duplicates,
  unknown names and contradictory policies. Adding a terminal to a literal list
  requires revisiting the policy. Name a terminal within its port.
- The shorthand second argument is one access region. `edge_part` selects
  today's pin from the edge to the nearest join. `between_joins(run, a, b)`
  preserves today's two-join selection. Keep `to` on the run. A label used as a
  public name survives a local wire rename. A wire label alone exports nothing.
- Require exactly one port entry for every schematic port in each variant,
  including forwarded ones. Reject extra exports and a support on the wrong net.
  Keep schematic edge commitments. Each declared region must be supported by
  actual metal of that port and layer. A label rectangle in GDS can be narrower
  than the run. Never widen access by following arbitrary connected metal.
  Preserve the existing electrical connectivity checks, including where the
  child itself has to join pieces.
- Use the declared instance, child port and terminal for lookup. Resolve the
  parent net through the schematic connection. Turning a child changes where
  `left` stands. Tying two ports to one net leaves both identities intact.
  Ordinary `contacts(row, net)` keeps selecting the whole set for bulk joins.
  Select one named terminal for a particular route. An access choice within it
  must be legal for that route.

In the parent, count a real via, continuation or direct seam join at the
declared region. Check the resulting shapes and their provenance. A net of the
right name, a projected crossing on another layer or connectivity through the
child's own internal short cannot stand in for the missing second feed. Require
an external connection to the assembly's net, so an isolated stub cannot satisfy
a feed. Two arms of one strap touching distinct regions can. Reject ambiguous
overlapping exports that let one contact count twice. These are geometric
obligations. They say nothing about current sharing.

### Guarantees and private constraints

A checkable local property has one spelling. Put `abut("left", "right")` in
`layout.constraints` to enforce the margins locally or in `interface.guarantees`
to also promise them to users. Use the same rule, solver constraints, check of
the finished drawing and source diagnostic. Moving a publishable constraint
between sections must leave the child's geometry and local checks unchanged.
Only its advertised commitments change. A parent can still use a legal
arrangement it discovers from the geometry.

Start with these distinctions. Reject a construction in a guarantee at the
declaration, with the section where it belongs.

| Words | Meaning and placement |
| -- | -- |
| `abut`, `pins_at`, `landing` | Publishable constraints on this implementation |
| `exact_gap`, `meet`, `clear`, `shield`, `width` | Local constraints. A local row or net name has no implicit scope in a parent |
| `single_cuts`, `no_end_pads`, `least_spaces` | Construction choices or relaxations in `statements`. Their existing sign-off rules still apply |
| `connect` | Per-placement obligation in `requires_from_parent` |

Keep other words where they are pending classification. A publishable property
must be independently checkable and expressible through public objects. Do not
infer a promise from a fortunate drawing. No operation whitelist is needed.
Route through exported access and respect all applicable checks. Touching a
private same-net conductor alone is never a valid attachment.

**Abutment.** Check
[the existing margins](../layout.md#cells-that-abut-their-neighbours) on the
named local edges. The parent may leave a gap. A shared edge by itself proves
neither compatible net identities nor DRC. No example needs a mandatory
neighbour or a special termination cell.

**Landing.** For each addressed terminal there must exist a placement of a via
to the specified adjacent routing layer with at least the requested cut count.
For a port, check every terminal independently. Try the PDK's supported pad and
cut constructions on the drawing grid against the exported support, fixed
obstructions and applicable spacing, enclosure and stack rules. Use the existing
fill policy, including where parent metal displaces fill. State which local
rules were checked. Retain a possible landing for inspection. Report a failed
search with the limiting region or obstacle. An unsupported rule or incomplete
search is unchecked and cannot certify a guarantee.

A four-cut guarantee does **not** make every height available, require the
parent to draw four cuts, or prove that two terminals can share a straight
track. For instance, one terminal may accept a via only near the top and the
other only near the bottom. Show both windows. The parent must still solve its
own route and pass its own cut, DRC and current checks. The inverter's one-cut
example grants no waiver.

**Continuation.** Export the physical run, layer, width and accessible ends. A
same-layer extension must fit that support. A narrow label on a wider exported
column must not throttle its continuation. Defer a separate guarantee word until
we can specify what extra shape the child promises beyond the exported end.

## Six designs to try before freezing the language

The fragments below use proposed syntax and omit unrelated ports and frames. The
downstream cases are reduced design problems. Use redistributable fixtures for
tests. Reproducing them must not require a separate project.

### 1. Inverter and buffer

For the inverter above, leave the
[buffer's two-stage row](../../blocks/buffer/buffer.stk) and its
`wire("mid", contacts(stages, "mid"), layer = "m4")` intact. Bind an exported
wire itself, e.g. `y_out := wire("y", ..., to = ["left", "right"])`, then
`port("y", y_out)`. A track can contain multiple wires.

Narrow `a_pin` until no pad fits. The child should fail with the terminal,
requested layer and limiting width. Move the column sideways and retain access.
The child should pass and the parent should route to its new location. Switch
the PDK or the well tap variant. Resolve the same public name against the active
definition only.

### 2. Digital gates and a procedural logic row

A gate can offer full-height columns and `abut("left", "right")`. Another gate
in the row can be taller. The parent's m4 track needs a **common** height where
a suitable via fits on each participating column. Even on one column, two via
stacks below the pin may leave three disjoint windows. Do not hand-maintain a
list of forbidden heights in a library README.

```python
gate = placed.instance("X4")
output = gate.port("y").terminal()
windows = output.landings(from_layer = "m4", min_cuts = 1)
ends = output.continuations()
```

Return exact grid regions for the supported query, transformed into the parent
frame, with the pad choice that makes each region legal. Distinguish an
unsupported query from an empty result. A script can extend a column to a
channel and land there instead. The parent still checks the extension and all
other routes together. For Stick, keep alternative windows in the solve until
the track position is chosen. Test a mirrored row, a shorter neighbour, a
blocked middle band and two disjoint sets of feasible heights.

### 3. StrongARM on the two DAC arrays

Move [the StrongARM's](../../blocks/strongarm/strongarm.stk) existing edge and
position commitments into its interface. In this example the two `clkb` ends are
alternative access to one terminal. Confirm that choice with the block author
before migration. Preserve both regions even when a caller needs only one.

```python
interface = interface(
    ports = [
        port("inp", edge_part(inp, "bottom")),
        port("inn", edge_part(inn, "bottom")),
        port("outn", edge_part(outn, "top")),
        port("outp", edge_part(outp, "top")),
        port("clk", edge_part(clk, "top")),
        port("clkb", access = [
            edge_part(clkb_left, "top"),
            edge_part(clkb_right, "top"),
        ]),
        port("vdd", vdd),
        port("vss", vss),
    ],
    guarantees = [
        abut("top", "bottom", "left", "right"),
        pins_at(p().pins),
    ],
)
```

The [assembly](../../blocks/dac_comparator/dac_comparator.stk) owns these
private constraints.

```python
constraints = [
    exact_gap(comparator, arrays, 0),
    meet(contact_set(comparator, "topp"), contact_set(left(arrays), "topp")),
    meet(contact_set(comparator, "topn"), contact_set(right(arrays), "topn")),
]
```

`XP.top` meets `XC.inp` at the seam. The parent exports `topp` from the array at
the bottom. Mirror XP, keep XN upright and preserve the layer, extent and
extraction point of each forwarded clock pin. A displacement that breaks a meet
belongs to the assembly. For the parameter-sized bottom-plate family, expand a
forwarding entry over each named array's declared plate ports using the
schematic instance map. Reject collisions and missing ports before placement.

The study uses the GF180 outer dimensions from the
[array](../../blocks/cdac/cdac_layout_golden.txtpb),
[comparator](../../blocks/strongarm/golden/strongarm_layout_golden.txtpb) and
[assembly](../../blocks/dac_comparator/dac_comparator_layout_golden.txtpb)
goldens, and the [documented seam](../../blocks/dac_comparator/README.md). The
seam detail enlarges the pitch. Neither pin widths nor fault drawings are
measurements.

### 4. Resistor preamp and a wrapper

Give [the preamp](../../blocks/resistor_preamp/resistor_preamp.stk) the
two-terminal `vdd` example above, and likewise for `vss`. This is a test of a
proposed policy, not a claim that this circuit needs four feeds. In
[the wrapper](../../blocks/resistor_preamp/resistor_preamp_parent.stk), name the
wires on the signal tracks and forward the supplies.

```python
ports = [
    port("inp", in_p),
    port("inn", in_n),
    port("outp", out_p),
    port("outn", out_n),
    port("ibias", bias),
    forward("vdd", from_instance = "X"),
    forward("vss", from_instance = "X"),
]
```

`forward` exports the named child port under the connected parent port. Keep
terminal identity, transformed access, provenance and outstanding requirements.
A wrapper cannot turn two required feeds into alternatives. Recompute usable
access after wrapper routing. Check any guarantee the wrapper publishes against
the whole wrapper. Placing an obstacle above a child's pin can invalidate a
landing in the wrapper.

A strap attached to both terminals can discharge both physical obligations and
offer a new single terminal. Attaching only one and exporting a new single
terminal fails, even if LVS passes. In the first revision allow whole-port
forwarding or complete local discharge. Reject partial discharge with a
diagnostic until the residual policy and names can be expressed. At the outer
boundary list every forwarded obligation as open for the next integrator.
Forwarding alone proves no final attachment.

### 5. Comparator with a charge pump

A switch, preamp, latch and pump each declare the axis the parent should use. A
frame may contain other symmetries. Bind the relevant `mirror_y` result (e.g.
`halves := mirror_y(...)`) and export `axis("signal", halves)`. Resolve its
coordinate on the block's own drawing. Reject conflicting or undetermined axes
at that declaration. Preserve half-grid positions exactly. An exported alignment
reference makes no claim that every shape is mirrored.

The pump also declares the following interface fragment. Assume for this test
that the design needs both feeds.

```python
references = [axis("signal", halves)],
ports = [
    port("busy", terminals = [
        terminal("upper", upper_wire),
        terminal("lower", lower_wire),
    ]),
    ...
],
requires_from_parent = [
    connect("busy", all_of = ["upper", "lower"]),
],
```

In the parent, let `axis_of` select a placed reference by schematic instance.
The parent declares the alignment in its own frame and can route the two
branches on different tracks.

```python
align_axes(
    axis_of("XS", "signal"),
    axis_of("XP", "signal"),
    axis_of("XL", "signal"),
    axis_of("XC", "signal"),
)
wire("busy", contact("XC", "busy", terminal = "upper"), up, layer = "m2")
wire("busy", contact("XC", "busy", terminal = "lower"), down, layer = "m2")
```

A script can use `placed.instance("XC").port("busy").terminal("upper")`. Keep
the procedural graph's existing `terminal(name, source = ...)` for creating a
routing node. Let it accept the selected handle as `source`. For authors of
procedural children, let `export` group supports under a terminal name, e.g.
`export("busy", up, terminal = "upper")`, and publish references and policies
through the same typed declarations as Stick.

No synthetic subcell is needed to reconstruct an axis from two pins. Moving an
unrelated clock pin off axis leaves alignment intact. Turning the pump moves its
named terminals with it. The parent may route according to their current heights
without using height as identity. Remove the lower branch. Report
`XC.busy.lower`, its declaring line and the instance, even if the child connects
both internally. `busy` stays private to this assembly.

### 6. Repeated DAC drivers

Each bit exposes its supply columns. The driver bank joins the columns with m4
tracks and exposes the distributed access to its own parent.

```python
ports = [
    forward("vref", from_row = drivers),
    forward("vss", from_row = drivers),
    ...
],
requires_from_parent = [
    connect("vref", all_terminals = True),
    connect("vss", all_terminals = True),
],
```

For a row, collect whole child ports mapped to that parent net. Qualify each
exported terminal by instance and child port, including the implicit single
terminal. Never key by order in the row. Preserve each child's grouping and
local names. The bank can add an obligation on its own exports even if a local
strap already satisfied the children's requirements. Its parent can use a bulk
join or feed the terminals separately. Check a reordered row, a missing end feed
and two instances of the same bit type.

A broad m3 column and m4 track can still produce too few cuts. Compare the
available landing with the actual cut count. Feeding every column does **not**
establish equal current per feed. Keep the existing conservative
[electromigration checks](../writing_a_block.md) until a separate proposal can
justify different current assumptions from verified electrical evidence.

## What a human should be able to review

Put **Interface** before **Logical**, **Proportional** and **Mask** in the
[layout viewer](../writing_a_block.md#looking-at-a-layout). Keep the existing
Mask-only path. Use one drawing of a block's interface in three contexts.

- **Interface** shows this block's outline, exported resources, promises and
  open requirements. Hide the implementation. Preserve edge order, sides of
  axes, collinearity that matters to joins and the extent of through runs.
  Distinguish a promised alignment from an incidental one. Leave electrical
  symbols to the schematic viewer.
- **Logical** opens this block one level. Draw each placed child's interface in
  place of its [instance rectangle](../../ledare/view/layout/scene/rows.rs). Use
  the parent's logical coordinates for shared attachment points. Allocate
  readable space for other features in order. Never independently rescale a pin
  away from the wire attached to it. A parent's internal `busy` appears here and
  disappears when the assembly is collapsed.
- **Proportional** uses the same identities with transformed physical
  coordinates. Track the selected terminal through a view change, reflection,
  drill-down and return. Distinguish a child-local name from its parent net. In
  a dense row label the selection and group the rest until zoomed.

Show axes as named dashed lines, ends as marks on the actual run, and abutting
edges as a second outline. Selecting a port highlights its terminal groups. Show
alternative access regions together. For a requested via type show feasible
centres and, on selection, a pad and cuts or a limiting obstacle. Distinguish a
witness from the complete set of possibilities. Overlay actual parent
connections only for a placement. A textual inspector gives the rule, source,
owner, units and status independently of colour.

A child guarantee can pass, fail or lack evidence. A valid standalone block can
have open integration obligations. On a placement, show each obligation as
satisfied, forwarded with its destination, violated or unchecked. A failed
drawing may have no geometry. In that case retain the named declaration and
diagnostic without inventing a picture.

## Proposed build boundary

Follow [hierarchical matching](hierarchical_matching.md) in keeping interface,
evidence and judgment separate. The build remains bottom up. A change to a
parent never asks its children to redraw.

1. Resolve the authored declarations per variant and PDK. Keep public names,
   local support handles, locations and policy in typed data. Keep child
   geometry out of Stick parsing and expansion. Bind child references and
   selections against declared targets at placement. Lower Stick and scripts
   through the same representation.
2. Emit a versioned `physical_interface.binpb` alongside the drawn block for
   each PDK. Reuse [cell](../../ledare/layout/cell.proto) and placement
   identities. Bind to the exact target, PDK, cell fingerprint and resolved
   declaration inputs. Changing policy alone must invalidate consumers. Store
   local bounds, named axes in doubled grid coordinates, ports, terminals,
   access supports, public constraints and remaining obligations. Sort by stable
   identity. Keep ordered language constructs ordered.
3. Validate each child interface before use. Reject stale or ambiguous
   interfaces, including equal drawings with different declarations. Transform
   geometry once per placement and resolve port aliases separately. Preserve
   placement paths through forwarding. A parent needs direct child interfaces
   and the cell libraries it already places. Its router must not need a child's
   source, matching reports or sign-off tests.
4. Check declared supports and local guarantees independently against the
   finished cell. Check attachments and residual obligations on the assembly.
   Tie failures to the declaring and using locations. Keep actual attachments,
   via witnesses and obstruction details in check outputs. Report pass/fail
   separately from public promises. Keep matching invalidation regions private
   to matching. No inferred keepout comes from a checker's search radius.
5. The viewer can draw a child boundary from its interface alone. The parent
   contributes placement, routing and integration results. Use the same access
   queries in verification, placement, scripts and inspection. Query the placed
   cell geometry and PDK for detailed obstructions on demand. Avoid serializing
   a separate map per hypothetical via construction.

Preserve drawn cells, GDS pin labels and extraction points when only the
authored spelling changes. A wider region authorized for access is a separate
decision from moving an extraction point. Check changes to electrical results
explicitly. A constraint published or made private should only affect the
advertised contract and its consumers.

## Delivery and acceptance

Each step should be reviewable on its own. Update the relevant decisions, public
language references and examples with the implementation of each step. The
[existing decision](../internal/decisions/routing.md#stick-diagrams) to reserve
individual pin selection for scripts predates the comparator case.

1. **Identity and build products.** Project today's pins into interfaces
   alongside cells. Exercise variants, unfinished library aliases, cross-repo
   blocks, subcells, repeated placements and cold builds. Require identical
   drawing goldens and reports for this step. Do not silently guess multi-feed
   policies during migration.
2. **Author and consume.** Add explicit exports, references and selection in
   both languages. Migrate the inverter, buffer, StrongARM and DAC assembly
   first. Test all eight orientations, half-grid axes, renamed nets and the
   two-branch comparator without axis wrappers or sorting private pins.
3. **Forward and check.** Add attachment validation, family forwarding and
   per-instance diagnostics. Test an obligation through two wrappers and
   separately one satisfied inside the first wrapper. Reject dropped, duplicate,
   wrong-net and inaccessible exports. Verify that neither a same-net shortcut
   nor a forwarded label masks a missing feed.
4. **Access and solver.** Test the digital row and driver examples against
   exhaustive placements on small grids for both PDKs. Include a legal
   alternative when the first landing is blocked and a full-width continuation
   past a narrow label. Check generated cuts on real drawings. Run DRC, LVS, EM
   and extraction comparisons. Document any intentional golden changes.
5. **Reviewer workflow.** Build the three projections with shared identity. Test
   that every selected logical contact meets its parent's route, that
   proportional coordinates agree with placed geometry and that a forwarded
   terminal can be traced through both wrappers. Check keyboard navigation,
   standalone and embedded rendering, selection across modes and Mask-only
   operation. Inspect the two examples by eye.
6. **Finish migration.** Audit all in-tree block layouts, templates and
   fixtures. Replace top-level inline `pin` and implicit `pass_through` with
   explicit declarations. Preserve the supported private subcell forms. Remove
   transitional paths. Run full build, tests, lint, formatting and required
   manual layout goldens. Check that editing a parent repeats no child work and
   that changing an interface alone reruns the affected parent.

### Decisions to test before implementation

- **Are two access regions interchangeable?** Use one terminal only when either
  region suffices. Confirm the StrongARM clock case before assigning policy.
  Existing bulk joins must retain their current geometry.
- **How should a diagram forward a variable family?** Prefer an explicit
  selector of a declared port group over catching every port left over. Test a
  newly added schematic port that should have been routed locally. Keep a
  procedural enumeration available as a reference.
- **What can be certified cheaply?** Prototype adjacent-layer landing on the
  digital gates before committing to richer guarantees. If a PDK condition
  requires full context, spell out the narrower property and retain final DRC.

### Separate projects

For electrical characterization, explore a child-defined measurement of its
environment applied both in its own bench and to its instance in a parent
session. Distinguish observed conditions from declared limits. A setup time
outside the observed range is uncharacterized. Violating a declared minimum is a
different result. Start with passive waveform observations. Driving an impedance
experiment needs a separate analysis.

For statistics, keep sample identity and correlation across analyses explicit.
The probability that an assembly works depends on shared variation, redundancy
and calibration. Do not derive a parent yield target from per-block figures.
Defer both projects, changes to supply excitation and EM policy, mandatory
neighbours, arbitrary attachment expressions and graphical editing.
