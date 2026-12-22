<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Compiling and checking a physical interface

Status: implemented on 2026-12-22; see
[physical_interface.md](physical_interface.md) for the list of pull requests and
decisions recording what was built. The text below is the implementation study
as approved before implementation.

This is the implementation part of [physical interfaces](physical_interface.md).
The [layout examples](physical_interface_examples.md) use the proposed words.

## Migration audit

I counted syntax nodes in tracked `.stk` and `.stk.star` files at `e0d0738f9`
and in a downstream ADC checkout. Count each call or keyword once, including
inactive branches, private definitions and negative fixtures. The split of `pin`
uses the enclosing Stick function. A script loop can create many exports from
one call. These are counts of edits to inspect, not numbers of pins on silicon.

| Tree | Stick files | Scripts | Outer `pin` | Private `pin` | `pass_through` | `export` | Reads of `.pins` |
| -- | -: | -: | -: | -: | -: | -: | -: |
| `blocks` | 22 | 4 | 147 | 74 | 3 | 13 | 3 |
| `ledare` | 887 | 402 | 1320 | 357 | 89 | 557 | 31 |
| `framework_tests` | 8 | 2 | 39 | 18 | 0 | 16 | 0 |
| ADC blocks | 17 | 6 | 146 | 164 | 2 | 36 | 12 |

To repeat, parse each file as a Python syntax tree for this count only. Count
calls by bare function name and attributes by their last component. The two
deliberate `syntax_error` fixtures failed to parse and are excluded. The three
Ledare directories cover the tracked source files with these suffixes. In the
implementation also check embedded source strings, generators, the formatter,
editor operations, examples and deliberately malformed files.

### What changes in a block

For each resolved variant, inventory exports by schematic port **before**
choosing site names. Keep a record of each run, selected piece, pinned
rectangle, parent use and original source span. Compare with the new expansion.

- The 221 inline declarations in `blocks` include 116 whole runs, 96 ends, eight
  pairs of joins and one formula. Preserve
  [the existing selection rules](../../stick_format.md#edges-and-pins),
  including bracketed landings that extend beyond the named joins, a
  single-terminal strap and a through column with no joins. The
  [divider](../../../blocks/voltage_divider/voltage_divider.stk) becomes
  `port("out", edge_part(out_pin, out_edge))`.
- The [current mirror](../../../blocks/current_mirror/current_mirror.stk) uses
  `port("vss", vss, when = dummied)` and
  `port("vss", ground, when = not dummied)`. The other `ground` rail in the
  dummied variant is private. The inverter can keep a single port declaration
  because both conditional runs already share a label. Never turn alternatives
  in different variants into simultaneous sites.
- The [preamp wrapper](physical_interface_examples.md#preamp-wrapper) and
  [DAC comparator](physical_interface_examples.md#dac-comparator) replace two of
  the three bulk passes. The third, the
  [folded hierarchy](../../../blocks/fd_ota/fd_ota_top_to_bottom.stk), passes
  private subcells. Move each local export to its cut interface. Export
  `port("inp", contact_set(input_c, "inp"))`, likewise `inn` from `input_c` and
  `vcm` from `cmfb_c`. Require exactly one resolved private site for each. Bind
  the two output wires and the existing supply and bias columns. Migrate
  `align_axes` to `align_lines` with `midline(ground_b)` and the `axis` of each
  participating frame's labelled mirror. Preserve the alignment.
- Audit procedural reads by object. The CDAC iterates placed unit pins. Replace
  `export(net, piece, run = True)` with `port(net, run(piece))` in the returned
  interface. Keep the double tail's internal rail and reflected wire local. In
  the [supply wrapper](physical_interface_examples.md#procedural-supply-wrapper)
  return `port(net, track)` for each joined supply and one whole forward per
  signal. Retain the origin and obligations of every selected child site.
- In the ADC, private subcells account for over half the inline declarations.
  The two bulk passes cover a private core and a row of drivers. The latch
  exposes six ground regions, including rail ends and columns. The assembly
  selects only some by layer and position. Give independently usable supports
  names, then review the policy with the designer. A parent choosing both
  columns does not prove that the child requires both. If only the two columns
  are required, mark the four other sites in `optional_sites`. Keep the whole
  set selectable. The
  [latch example](physical_interface.md#extra-access-and-unused-pins)
  illustrates the distinction with two extra sites.

### How often straps are pins

At `e00a221f4` I counted calls in tracked declarative Stick sources using the
method above. Of 116 outer straps in Ledare blocks, three export pins. The
[OTA](../../../blocks/ota/ota.stk) and
[low-offset OTA](../../../blocks/ota/ota_low_offset.stk) expose a bias
connection. The [double tail](../../../blocks/double_tail/double_tail.stk)
exposes a clock strap in its plain variant. None of the 50 private straps in
those files or the 37 outer and one private strap in the downstream ADC at
`55beaf244` exports a pin. Scripts have their own examples, including the
[double tail's supply](../../../blocks/double_tail/double_tail.stk.star). Under
`ledare/` another 102 strap calls specify `pin`, including private and
deliberately invalid cases. Retain the
[existing variety of forms](../../../ledare/layout/stick/expansion/fixtures/strap_pins.stk)
as migration tests.

I also inspected top-cell pin records in 63 Ledare layout targets and 37 ADC
targets using the ADC's pinned Ledare. Count each variant and PDK separately. Of
728 port occurrences, 67 had multiple records. No production Stick strap in the
expansions inspected required several disjoint arms as one site. Two other
declarations illustrate why counting records alone is insufficient.

- The DAC comparator's supply wire gives two separated extensions on both PDKs.
  On GF180 the ground extensions span x from −60.565 to −7.120 µm and 7.120 to
  60.565 µm. The middle belongs to XC. Preserve both backing records. Adding
  XC's site to the exported region is a separate access decision. I checked the
  transformed XC rail against the two wings on both supplies at `880799b2a`.
  Each union spans the assembly at a constant width, 500 nm for VDD and 380 nm
  for VSS on GF180, 320 nm for both on sky130A. The wings alone leave a gap in
  all four cases.
- The ADC tapered pump's four m3 records on one column overlap at three
  intermediate joins. Their union is a rectangle 1 µm wide. The fifth supply
  record is on m1. Keep all five records under two sites. The author chose the
  ends of the column's pin to control extracted resistance. Include a
  redistributable analogue in extraction and parent routing tests.

I also inspected the drawn pins from 63 in-tree block layouts and their 24
private drawings. All 144 private net entries had one pin rectangle each. In six
available private ADC drawings, 12 of 78 net entries had multiple rectangles,
including the two `busy` layers in the preamp core. This sample motivates
testing named private access even where a singleton suffices in the in-tree
blocks. Rectangle counts cannot determine the desired sites.

### Resolution rules

Use the existing reader, variant resolution and expansion stages. Extend
[the reader](../../../ledare/layout/stick/frontend/read.rs) and its editor
together. The following signatures show argument shapes. Existing labels,
formula evaluation, locations and conditional declarations keep their current
rules.

```text
interface(*, ports, landmarks = {}, guarantees = [], requires_from_parent = [])
port(name, access, *, when = True)
port(name, *, sites, optional_sites = [], when = True)
forward(pin, *, when = True)
forward_group(instance, group, *, without = [], when = True)
union(first_access, second_access, *more_access)
edge_part(run, edge) | run_at_end(run, edge) | between_joins(run, first, last)
axis(mirror) | midline(conductor) | midline(first, second)
landmark(name) | landmark_of(instance_or_private_row, name)
line_at(line, *, x | y, when = True)
align_lines(first_line, second_line, *more_lines)  # Stick
abut(edge, *more_edges)
reaches(port, *, to, site = None, along = None, when = True)
reaches_group(group, *, to, when = True)
continuable(port, *, site = None, along = None, to = None, when = True)
site(pin, key) -> named site in a filter or access expression
site(pin) -> unnamed site in an access expression
contacts(row, net, *, only = ..., without = ..., only_sites = ..., without_sites = ..., continues = False, ...)
contact_set(row, net, *, only = ..., without = ..., only_sites = ..., without_sites = ...)
terminal(name, *, source, continues = False, ...)  # Script routing
connect(port, *, all_of | any_of | all_sites = True, when = True)
run(piece)                            # Script access
statement(position)                   # Script local position
```

Here `= None` marks optional arguments. Supply exactly one of `x` and `y` even
if its formula can evaluate to `None`. Allow at most one of the four selection
keywords where the row and operation support it. `when` belongs to declarative
Stick. In scripts use ordinary control flow and the existing procedural row and
contact operations.

1. In Stick require literal dictionaries for landmarks and sites. Check nonempty
   identifier keys, unique within that dictionary, before evaluating values.
   Reject unpacking. Resolve handles in the defining layout scope, including
   forward references. Permit labels on straps and whole-frame `mirror_x` and
   `mirror_y` declarations for this purpose. A reference counts as a use. A
   label neither changes the order of joins nor adds a symmetry. Keep references
   live through a track edit.
2. Remove inactive declarations first. Require exactly one active definition of
   each referenced label. Check each expanded port against the active circuit,
   resolve its sites and collect **all** active `connect` calls by port. Keep
   the source of each call. Check block policies below after group expansion.
   For private drawings check the cut instead.
3. Accept a run or piece, a singleton private subcell contact set, or a selected
   site on a direct child's pin, or a `union` of such expressions. Reject
   ambiguous sets, mismatched nets, ends the run does not reach and inactive
   joins. Inside a private call the same visibility rule applies to placed
   descendants. A hidden pin cannot be selected by going around a cut. Check the
   union of selected metal after lowering. Keep the existing pin selection's
   effects on construction, pad sizing, shield checks and symmetry pairing.
   Route and copy the metal as today, including physical pins for passed ports.
4. Filter the row's contacts by public identity as described below. Keep the
   existing restrictions on layers, straps, joins and cut choices.
5. In scripts require `layout()` and each private drawing function to return one
   `interface`. Keep `place_rows` and routing calls imperative. Constructing a
   port, forward, guarantee or requirement has no effect on the drawing. Publish
   only declarations in the returned interface. Remove standalone
   [exports](../../../ledare/layout/procedural/routing.rs) and guarantee calls.
   `statement` accepts only `line_at`. Record the local request with its source.
   Resolve it alongside the returned interface after the drawing function ends,
   before solving. Reject `statement(abut(...))` and other misplaced
   declarations at their calls. Track use within the drawing like the
   [frame recorder](../../../ledare/layout/procedural/frames.rs). A helper may
   pass a declaration back to its caller. Each evaluated declaration must reach
   the returned interface or a local statement exactly once. Diagnose an unused
   value at its construction and duplicate use at both consumers. An unevaluated
   branch creates nothing. Construct a conditional declaration inside that
   branch. A line value can be shared by several consumers. Check only completed
   executions, since planning stops at `place_rows`. Validate computed
   dictionaries on receipt. In generated banks check membership before inserting
   a key and fail on repetition. A replacement in an ordinary script dictionary
   loses the first entry before the reader can diagnose it.
6. In script access expressions `run(piece)` takes the whole straight run.
   Replace lists of `parts` with `union`. Accept local segment handles and
   selected sites, e.g.
   `port("vdd", union(left, xc.port("vdd").site(), right))`. Retain the
   [straight-run check](../../../ledare/layout/routing/lowering/passes/reading.rs)
   for operations that need it. Validate each contribution's handle, net and
   layer, then check exact coverage after solving. Use the same region and
   component tests as for Stick. A script's `.site()` returns the sole site or
   reports the available names. A named lookup is stable under every placement
   transform. A `terminal` with that site as its source has the entire region
   available. Multiple graph nodes for opposite continuations still refer to one
   site. Retain all backing records for obstruction checks and provenance.

### Resolving private interfaces

Resolve each [private definition](../../stick_format.md#subcells) in its own
scope, bottom up per active call. Match `port` names exactly to the existing
cut. Check coverage and duplicates as for a block, including variants where a
crossing disappears. Keep the current ownership, symmetry and connectivity
checks. A cut need not join every branch before returning it to the caller.
Validate every individual site's connected support. Preserve local `abut`
checks. Allow `reaches`, `continuable`, landmarks and `line_at` in this call's
coordinates. Reject `requires_from_parent`. On an explicit private `port`,
`optional_sites` defines which sites bulk selection omits. Require distinct
known keys and at least one site in the default selection. No policy or open
status is inferred at a private cut.

Allow `forward` and `forward_group` in the same list as `port`. Look up the
direct schematic instance of the owning block. It must occur inside this
drawing, possibly inside another private call. Use the same group order,
`without` and duplicate checks as at block scope. At a private cut the
destination of each included pin must be a crossing net. At block scope it must
be a schematic port. Check each boundary independently. A member can cross a
private cut and terminate inside the block. Omitting it from a later forward
does not remove its wiring obligations. For two pins tied to one destination,
use a single explicit `port` and choose its access.

Forward the complete pin with the original keys, optional flags and origins.
Keep every underlying requirement tied to its schematic occurrence. A private
call may wire a forwarded pin too. A copy alone makes no attachment. Require a
fresh declaration and local check for any geometric guarantee offered at this
boundary.

Use the private row handle with `contacts` and `contact_set`. Apply
[the site filters](#resolving-pin-and-site-filters) to the cut ports. Reject
halves and circuit pin filters on a private row. A contact set used as one
access expression must resolve to one site. Use a union to combine several
individually selected sites.

In [script subcells](../../procedural_layouts.md#subcells) extend the result of
`place_rows` with `instance`, keeping its current fields. In the
[mixed row](../../../ledare/tests/script_layout_test/sliced_row.stk.star),
`placed.instance("X3")` selects the schematic instance and
`placed.instance(middle)` selects the private call bound to
`middle = subcell(slice, 1)`. For a parameterless private drawing pass its
function, e.g. `placed.instance(pair)`. Reserve strings for schematic instances.
Require a unique occurrence. Bind repeated calls separately. Use the same
`.port(net).site(key)` lookup on private calls with the crossing net and on
schematic instances with the local port name. Expose all sites in declaration
order on `.sites`. Bulk `contacts(row, net)` skips optional sites in both cases.
Keep the key and occurrence with each contact.

The [planner](../../../ledare/layout/procedural/plan.rs) stops each call at
`place_rows`. Derive the crossing nets there. When executing the private calls
bottom up, check each returned interface against its cut and resolve positions
in the call's own solve. Bind actual site regions and landmarks when placing the
returned drawing.

Keep the local interface and evidence with the private drawing through the level
actions. Check each local guarantee before placement. Recheck support after
finishing in the enclosing frame and retain private identities for inspection
when flattening drops the private pins. Only the block's exports appear on its
public boundary. A call to `port` with a private contact set exports exactly
that site. Never silently filter its backing records by edge. Apply the same
rule to whole forwards and selected sites at block boundaries. Replace the
[current edge filter](../../../ledare/layout/draw/applied.rs) for passed pins.
Audit [stacked](../../../ledare/tests/script_layout_test/stacked.stk.star) and
other callers relying on that filter. To preserve its public metal, export just
the upper cell's `q` pins. The existing
[port edge check](../../../ledare/layout/finish/pinning.rs) passes as soon as
one pin reaches the top. It cannot catch accidentally exporting the lower cell's
pins too. Compare the full set of exported regions during migration.

Limit `site`, pin filters, `placed.instance` and `landmark_of` to immediate
placements. This applies inside `union` and `along` too. Across a private
boundary use the cut's own site and landmark selectors. Give the diagnostic the
intervening row and available keys. Only `forward` and `forward_group` can
follow a schematic instance through private boundaries. For each expanded member
require a chain of whole forwards naming that occurrence and pin at every
intervening cut. An individual forward and a group expansion of the same member
are interchangeable for this test. Reject missing or ambiguous occurrences. A
wire using a forwarded site does not break the chain.

An explicit private `port` breaks the chain even for an unchanged copy under the
original key. Never recover an earlier contract by matching geometry. When
`core()` exposes XD's two columns alongside XB's bias feed on `vss`, a caller
trying `forward("XD.vss")` should see the first intervening declaration, its
site keys and a suggestion to use `port` with `contact_set` on that row. See the
[mixed supply](physical_interface.md#private-subcells). In a group diagnostic
identify the member and suggest `without` for explicitly handled members. The
same rules apply to script calls.

Preserve each contributor's origin and attachments in either case. A private
copy adds no connection node. An explicit private port's `optional_sites`
controls bulk selection at this cut alone. Check XD and XB independently once at
the owning block after including its private rows and outer wiring. Test two
nested cuts, a group with one rewritten member, a local strap using a forward
and a port with a locally optional but still required child feed. Check both a
missing feed and a valid join made outside the private drawing.

### Checking declarations

Require a nonempty site dictionary when using `sites` at either boundary. A
locally declared multi-site block port needs at least one active `connect`. Each
call specifies exactly one of `all_of`, `any_of` or `all_sites = True`. The last
form stands alone and includes every site. A single site defaults to one
connection when used. Allow explicit `all_sites` on a single site and singleton
lists naming a sole named site. Whole forwards inherit all requirements and
optional flags and reject replacements.

For block ports each supplied requirement list is nonempty. Within each list,
including `optional_sites`, require distinct known site names. Optional sites
must be disjoint from all requirements. Together the lists must cover the active
sites. Reject marking every site optional. Optional sites still need metal
support and electrical connectivity. Check any end offers declared for them.
Only a named request selects one for routing.

Check redundancy **by site name before placement**. Expand `all_of` into
singleton choices and keep each `any_of` as one choice. Reject equal choices or
a choice containing another in full. Show both sources and which choice already
satisfies the other. For example `(a, b)` makes `(a, b, c)` redundant. Use
`optional_sites` for c if it is merely extra access. Allow `(a, b)` and `(b, c)`
together. Feeding b satisfies both. Never reject distinct choices because a
particular drawing happens to join their components.

Diagnose omissions at the port with the active declarations alongside it. For
example, after adding the second bit to a bank, show a repair that preserves the
first bit's requirement.

```text
vref has two sites outside its connection requirements: bit1_a, bit1_b
  existing: connect("vref", any_of = ["bit0_a", "bit0_b"])
  For a separate feed, add another connect on vref. Both lines must hold.
  Example: connect("vref", any_of = ["bit1_a", "bit1_b"])
  Extend the existing any_of only if one feed can serve the entire port.
  For extra access that cannot replace a required feed, use optional_sites.
```

For a multi-site port missing its entire policy, show both `all_sites = True`
and an explicit `any_of` listing the available names. If some sites are marked
optional, suggest lists over the remaining names instead. Do not select a policy
automatically.

### Conductors and positions

**Bind a conductor before solving.** Resolve the active local port, including a
forwarded port, and its site. Omit `site` only on a sole site. Reject an empty,
stale or ambiguous key. An optional site is eligible. A side fixes the normal
direction for an offered end.

Use the same straight run, straight piece or placed strip references for `along`
as for [continuation](#resolving-continuations). A selected run must contribute
to the site on that layer. Resolve each declaration independently. Without
`along` use the transformed designation of an intact forward if present,
otherwise use a straight source or collinear pieces covering one rectangle. Take
direction from the runs, never from the longer side. For both `reaches` and
`continuable`, with or without `along`, the conductor must run normal to the
requested side. A horizontal wire flush with the top cannot offer its top. Only
for a rectangle with no direction evidence can the side alone supply the axis.
For a locally assembled site require `along` when sources disagree or the site
branches. Never select by which coordinate passes.

Use only the selected source's contribution to this site. For example, when the
site exports `edge_part(col, "top")`, `along = col` starts with that piece, even
if a different site exports the bottom. Require one nonempty continuous
contribution across the run's width. For disjoint contributions name a single
straight piece with the [access selectors](#selecting-one-region).

**One designation per site.** All active `reaches` and `continuable`
declarations on one site must bind the same straight strip. Fix its orientation
and both transverse edges from the selected source. Find the maximal interval
containing that contribution over which the site covers the full width
continuously. For example, sweep the site's rectangle boundaries along the
selected direction, merging the transverse intervals in each slab. Stop at the
first uncovered part of the required width on either side. Require the interval
to reach every offered end. A wider pad can supply support without increasing
the selected width. A narrowing, gap or notch ends the strip. Never jump to
another interval with the same transverse edges. Compare the resulting
rectangles and orientations and name both declarations on conflict.

A line position cannot designate a strip. A landmark can follow either arm of a
U independently of the mating offer. Subdividing a straight run or adding a
position leaves the designation unchanged.

Keep the designated geometry through every intact forward, even through a
wrapper offering no ends. Transform the strip with the site. Clear the position
and end guarantees at each boundary. A wrapper may offer the other end along
that same strip if it proves coverage to its own edge. A fresh `port` can select
a new strip from its visible contributions. Never inspect a child's private runs
to find an alternative.

**Mating.** For `reaches` extend the bound strip straight to the specified local
side of the final outline. Require positive depth and full-width coverage by the
site, including the end. This is a geometric test. The additional router
conditions for extending a wire apply only to `continuable`. That guarantee also
offers its stated ends for mating. Permit an explicit `reaches` alongside it if
the strips agree there. Reject conflicting offers and duplicate explicit offers
for one (port, site, side). A whole forward needs a new offer at the wrapper's
own outline.

Expand `reaches_group` over the local schematic group in declaration order.
Require one site on each member and apply the same rules, including duplicate
checks. For a member with several sites write individual promises instead.
Report both the group and the offending member. A private cut can offer ends
individually. It has no local schematic groups.

For inspection derive the sides offering a complete set of feeds. Expand
`all_of` and `all_sites` to singleton choices, keep each `any_of` as one choice
and include the implicit sole site. For each choice show the offered sites on
that side. A side covers the port if every choice has at least one. An optional
site contributes to no choice. With two offered sites on opposite sides, either
side covers an `any_of` and neither covers an `all_of`. Report incidental edge
metal, offered ends and actual attachments separately. A parent may use ordinary
access elsewhere.

Apply the same four `contact_set` filters in Stick and scripts for `line_up` and
`meet`. Check uniqueness after expansion. A placed site may participate in at
most one `meet`, even across whole-row and half-row selections. Disjoint sets on
the same row and net can meet separately if their row movements agree.

For `meet` keep the
[row and pairing rules](../../stick_format.md#rows-of-cells), including
neighbouring rows in one frame and explicit `exact_gap(upper, lower, 0)`.
Transform the offers into the caller's frame. Take the bottom offer of every
selected upper site and the top offer of every selected lower site. A two-ended
site contributes once. Reject any selected site without the facing offer, naming
the site and the missing side. Never silently filter the set. Test a mixed-side
selection that fails in bulk and passes with `only_sites`. Sort each set by end
centre x in exact units, then layer in the existing
[placer order](../../../ledare/layout/rows/instances.rs). Reject a tied centre
on the same layer. Require equal counts, facing ends on the same layer and one
consistent on-grid displacement aligning all paired centrelines.

Keep both placement paths. Where both sides declare `abut`, check the abutting
seam. Otherwise apply spacing between actual shapes, allowing the metal being
joined to touch. Test the DAC seam on this second path and refuse it if a
neighbouring shape requires more space. Preserve the placer's same-layer
connected metal for spacing and the
[finished neck check](../../../ledare/layout/draw/applied.rs) on the complete
net. Independently require the two offered ends themselves to share a continuous
span of at least the layer's `min_width_nm` on the finished seam. Extra metal on
the net cannot rescue a short span. Report both occurrences, sides, layers,
offsets and measured width. Keep the ordinary attachment check on the whole net.

**Position.** Require exactly one keyword, `x` for a vertical line or `y` for a
horizontal one, on `line_at`. Evaluate an ordinary signed length in nm. An
absent optional value (`None`) contributes no equation in either section, makes
no promise and drops out before duplicate checking. Zero is a real request. Keep
any published name available in either case. Use the
[current origin](../../layout.md#stated-pin-positions), the first frame's axis
and the native origin of its bottom row. Restart these coordinates in every
private drawing. Targets must lie on the manufacturing grid. An off-grid
midpoint can still be published and aligned exactly to another line if the
required translation is legal.

Reject duplicate positions across statements and guarantees, including a name
and its defining expression. Resolve names to sources first, including aliases
and reversed bisectors. Two distinct lines may coincide. Carry the contributors
through expansion and
[request validation](../../../ledare/layout/routing/lowering/values/messages.rs).
For a routed line constrain its existing
[boundary anchor](../../../ledare/layout/routing/lowering/passes/graph_rows.rs)
or the transverse coordinate of its interior run. Use the
[line equations](#aligning-the-comparator) in the declaring drawing.

Independently reconstruct the line from its bound sources in the
[finished drawing](../../../ledare/layout/finish/pinning.rs). Compare its exact
quarter-nm coordinate to four times the requested nm. For one conductor this
requires `lo + hi == 2 * requested` on its transverse edges. A pad changes
neither the source nor the measurement. On a U with arms [0, 100] and [200, 300]
nm the left midline is 50 nm even if the right arm mates. Reorder and split the
backing pieces. Distinguish missing support from a wrong coordinate. Report the
declaration, frame, request and measured value. Preserve extraction points and
simulation weights.

In a StrongARM test variant add the two clock landmarks and positions to the
existing interface.

```python
landmarks = {
    "clock_l": midline(clkb_left),
    "clock_r": midline(clkb_right),
}
guarantees = [
    line_at(landmark("clock_l"), x = -6445 if gf180 else -4920),
    line_at(landmark("clock_r"), x = 6445 if gf180 else 4920),
]
```

These are [observed coordinates](#migrating-schematic-edges) in nm. Keep them
out of the default contract unless a consumer needs them. Swap the landmark
sources to trigger a failure. Renaming a site alone must leave this check
unchanged. Test the
[StrongARM positions](physical_interface.md#positioning-a-line), an empty
variant, zero, an interior wire, a mirrored wrapper and a quarter turn. Compare
Stick and scripts including a private column positioned locally. Move each arm
of the U separately. Only the selected arm controls the position.

### Migrating schematic edges

The [earlier decision](../../internal/decisions/layout_library.md) used the
schematic to preserve edge intent across layout changes. The authored interface
now has its own checked promises. Retire the schematic field without deriving
replacements from the drawn pins. An incidentally exposed edge is not a promise.
A schematic-only reader loses the ability to ask about edges before the layout
is available.

1. Remove `edge` from port constructors in both schematic languages, readers,
   formatting, validation and the Python API including `Block.edges`. Reserve
   field 4 and the name `edge` on [Port](../../../ledare/circuit/circuit.proto).
   Keep the edge enum values used by abutment and routing. Removing the field
   must not renumber physical sides. Reject the old keyword with a migration
   diagnostic. Rebuild circuit and layout artifacts together.
2. In the
   [port group implementation](https://github.com/ledare-eda/ledare/pull/546)
   remove `.edge` from child port records, both grouped and flat, and from the
   block and instance group records in procedural layouts. Update Stick facts,
   printers, viewers, tests and guides. Preserve membership, order, local names,
   connected nets, pin selectors and complement relationships. A group can still
   be read before placement. Read promised sides from the bound physical
   interface. Keep schematic symbol placement, including the sides of symbols,
   independent.
3. Review the six in-tree block schematics with edge declarations. Keep the
   inverter's two top promises, the StrongARM's clock, output and input sides,
   the Miller OTA's input and bias sides, and the resistor preamp's signal and
   bias sides. Review both GF180 bias columns individually. Use
   `reaches_group("controls", to = "bottom")` alongside the current DAC's
   individual promises. For the DAC comparator use the
   [complete assembly](physical_interface_examples.md#dac-comparator). Check
   every `meet` pair on both PDKs. Audit downstream drivers, generated fixtures
   and the StrongARM test that reads `.edges`. Preserve stricter block tests.
4. Removing a port field can change module hashes and descendant references.
   Compare geometry and extraction after mapping changed cell names. Keep the
   one-layout-per-module check within each hierarchy. Two modules once
   distinguished only by their schematic edges can now coincide. Test that
   different drawings of the same resulting module still conflict when placed
   together. Report both origins. Never pick one by load order. Where drawings
   agree, bind promises by target and placement, including for equal cells with
   different guarantees. Vary only a guarantee and check that interface
   consumers rerun without changing circuit identity.
5. Replace the use of schematic sides in
   [finishing techniques](../../../ledare/layout/draw/finishing_techniques.rs)
   and [relaxed finishing](../../../ledare/layout/draw/finishing_relaxed.rs).
   Separate unexported local meeting wires from exported ends in
   [realization](../../../ledare/layout/routing/lowering/program/realization.rs).
   Today exported runs, parts and continued rails can enter `drawn.meeting` as
   well as the pin list. Gate both paths. Preserve the local exception for
   explicit unexported meeting wires including the inverter's tap rails. On an
   abutting side only an end offered there by `reaches` or `continuable` can
   exempt an exported pin. Before finishing bind its strip to the contributing
   shapes that reach the side. Check the layer, net, transverse span and
   ownership. Refuse unrelated same-net metal inside that span. Incidental ends
   and `line_at` alone receive no exemption. Test an exported column spanning
   both abutting edges with just a top offer and an exported continued rail with
   no offers. Reject the unoffered ends. For
   [G13 candidates](../../../ledare/layout/finish/relaxed_room.rs) carry the
   originating metal into the margin test. Allow a new pad, widening strip or
   notch fill under that exception only if attached to the eligible conductor on
   its layer and net and contained within its transverse span. Recheck the
   finished cell. An addition cannot create the required offer or supply missing
   original support. Keep the
   [wrong-side refusals](../../../ledare/layout/draw/draw_abutting_pins_test.rs)
   for local and forwarded pins. Test a valid pad, an overhang and unrelated
   paint behind the edge.
6. Retire [EdgePin](../../../ledare/parameters.proto), `pins_at`, the special
   [field lookup](../../../ledare/layout/rows/stated_parameters.rs) and matching
   formula type. Remove the old subcell prohibitions in the
   [Stick reader](../../../ledare/layout/stick/frontend/parts.rs) and
   [script planner](../../../ledare/layout/procedural/plan.rs) with that API.
   Exercise both local and guaranteed line positions in private drawings. Remove
   `Circuit.edges` and `PortEdge` in
   [lowering](../../../ledare/layout/routing/lowering/lowering.proto). Replace
   `PinPosition` with bound line requests. Reserve removed fields and names. In
   [StrongARM](../../../blocks/strongarm/strongarm.proto) reserve `pins` and tag
   `13`. Give `input_offset` a fresh tag. Set it to 590 nm on GF180 and 650 nm
   on Sky130. Update variants, parameter files and examples together. Ordinary
   parameters no longer force every layout to consume them. Test both input
   positions in each supported layout and a variant with no offset. Catch
   accidental omission of a promise in those tests.

**Migration check.** I compared the published pin rectangles in the existing
`_cells.binpb` files with the sides of the corresponding layout golden boxes.
The sample covers both PDKs for the inverter, current DAC, Miller OTA, StrongARM
(both output crossings) and DAC comparator, plus the Sky130 resistor preamp.
Across 13 drawings, 95 port occurrences had edge declarations. All 102 pin
rectangles on those ports reached the stated edge, including both clock feeds.
The StrongARM's clock centres were ±6,445 nm on GF180 and ±4,920 nm on Sky130 in
both variants. These are measurements of the old drawings. Repeat after choosing
sites and policies and solving with the new constraints.

### Selecting one region

Resolve access against the routing graph before consulting coordinates. Reuse
the [existing pin expansion](../../../ledare/layout/stick/expansion/joins.rs).
Each leaf of an access expression selects a terminal, run, portion or public
child site. Preserve its contributions through lowering.

Flatten nested `union` calls and resolve each operand independently. A union
introduces no route, copy that can conduct on its own, or additional contact.
For each placed child take exactly its selected site in the wrapper's frame. A
private subcell can supply local pieces under the same visibility rules as a
simple export. Check region connectivity below, then check
[component membership](#build-the-external-wiring-once) before publishing. Use
the same checks for a union supplied as one value in `sites`.

- A whole strap on one terminal exports the terminal's metal under the
  [current pad and ownership rules](../../stick_format.md#edges-and-pins). A
  labelled diode strap exports all its selected pieces together, including bends
  and branches. Reject a bare handle only for disconnected or mixed-layer
  support under the region check below. Never require a name for an internal
  elbow.
- `edge_part` stops at the first join. `run_at_end` selects the entire straight
  run reaching that local edge. Stop where the run ends, including where a
  child's rail takes over. The DAC ground wire crosses an intermediate column on
  each side. Stopping at that column would lose part of the existing pin. Reject
  a missing or ambiguous end. Neither selector extends a route. A bare tap rail
  exports the whole rail including its extensions. In the
  [rail fixture](../../../ledare/layout/stick/expansion/fixtures/rails.stk),
  preserve the former single-edge pin with `run_at_end(top, "right")`. On a tap
  this stops at the tap body's end, keeping the complete extension even if a
  column divides it. Use `edge_part` for the outermost piece alone. Check the
  two-edge case against the full run. Review any deliberate increase in public
  metal.
- `between_joins` preserves
  [today's endpoint and bracket rules](../../stick_format.md#edges-and-pins) for
  columns, wires, rails and straps. Also accept endpoint sets on the named
  route. Match them to actual expanded stops, allowing either endpoint order.
  Require exactly one continuous subrun between the two selections. In
  particular, two opposing sets on a vertical strap must select one facing pair.
  Report no match or the competing pairs at the expression. Never choose by
  expansion index.

For example, suppose a strap labelled `bridge` joins two facing rows, with one
contact of `out` in each half of each row. This exposes the two links separately
without requiring two straps.

```python
port("out", sites = {
    "left": between_joins(
        bridge, contact_set(left(upper), "out"), contact_set(left(lower), "out"),
    ),
    "right": between_joins(
        bridge, contact_set(right(upper), "out"), contact_set(right(lower), "out"),
    ),
})
```

Use existing joins such as `gate` and contact selections including `inner` and
`outer` as endpoint references here. In this position resolve `gate` against an
existing join. Reject construction options such as `cuts` and `no_end_pads`.
References add no join, via or cut choice. A diagram must be able to identify
the endpoints with its existing selections. Use script handles when a
construction needs individual anonymous contacts that Stick cannot distinguish.
Test a mirrored pair, a third arm making one selection ambiguous, a missing arm
and a strap with several stops in series.

After lowering, require all selected contributions on the declared net and one
layer. Form their exact union in block coordinates. Reject empty or degenerate
contributions. Connect two rectangles if their interiors overlap or they share
an edge of positive length. Require one connected component. Report separated
components and their contributing runs at the declaration. A corner touch, metal
on another layer or an unselected bridge cannot repair a gap. Check the region
against the finished metal. Reject intersecting site interiors on the same layer
of a pin. Distinct ends of one conductor may be separate sites. Use the
[actual end pieces](../../../ledare/layout/stick/expansion/joins.rs) including
their extensions past a join. Test zero, one and two joins and a variant where
two end pads just touch. Never clip away an overlap to invent two sites.

For each placed block project the public sites into
[row contacts](../../../ledare/layout/rows/native.rs) once, before filtering.
Keep the original pin records for labels, physical provenance and extraction. In
the pump test, check that selecting the column produces **one** contact in both
languages and that the number and weights of voltage observations remain
unchanged. Check that the parent can straddle a clear subdivision and must
respect an obstruction at a join. Review old loops over numbered row pins and
old assertions about via counts. The number of generated attachments may change
even when the child geometry is identical.

### Resolving pin and site filters

Extend the structured pin filters in
[the Stick change](https://github.com/ledare-eda/ledare/pull/535). A selector
stores a circuit pin plus an optional site key. Permit strings and
`site(pin, key)` in the same list. Keep the existing grammar for circuit
references. A site key is a literal identifier string. Keep the literal pin
spelling on all other row kinds where pin filters already work. Reserve circuit
site selectors for block pins. Use the
[private row form](#resolving-private-interfaces) for private subcells. A
schematic device terminal has no block layout interface.

1. Check syntax, nonempty lists, duplicates and mutual exclusion of `only`,
   `without`, `only_sites` and `without_sites` at read time. Format by pin and
   then by site name. Preserve physical order when returning contacts.
2. For pin filters resolve row, half, instance, pin and parent net for every
   entry, including excluded ones. Keep static errors that can be decided on
   whole pins. Defer overlap checks that need site membership to placement.
3. At placement collect all sites on this net in the row or half. The default
   set omits optional sites and includes every member of every `any_of`. A bare
   pin denotes its part of that default. Resolve a keyed selector against
   **all** sites, rejecting stale keys even in `without`. Keep device rows
   unchanged. For `only_sites` and `without_sites`, expand each key on **every**
   participating pin of this net after row and any legal half selection. Use the
   corresponding cut ports for private rows. Check even pins tied together.
   These lists accept only literal site keys. Reject a device row, an unnamed
   site or a missing key with the offending occurrence, local port and available
   names. Never silently skip a pin.
4. With no filter take the default. For `only` take the union of the selections.
   For `without` subtract the selections from the default. For `only_sites` take
   the expanded sites. For `without_sites` subtract them from the default.
   Reject an optional site in `without` or `without_sites` and explain that it
   is already excluded. Reject an empty result. Backing records and landing
   alternatives never multiply contacts.
5. Reject overlapping selections within a filter or across joins of one wire or
   strap. Thus a bare pin and one of its optional sites can appear together in
   `only`, while a bare pin and one of its ordinary sites cannot. Check
   disjointness after subtraction too. Retain the restrictions on `inner`,
   `outer`, `over` and per-via symmetry. Never infer reflected partners from
   site names. A routing subset does not change `connect`.
6. Carry the key beside the origin pin into cut choices. Suggest the least
   specific exact filter. A bare string covers the default contacts of its pin.
   Name optional sites explicitly. A suggestion must partition the **original
   filtered set**, never reintroducing a previously excluded pin. Never name a
   backing piece or a landing alternative. For a private cut use site filters.
   If a partition cannot be expressed for the entire row, explain which
   occurrences need separate treatment instead of suggesting a circuit pin.

Carry the filters in [PinSet](../../../ledare/layout/rows/declarations.proto).
Resolve `contact_set` for `meet` and `line_up` during row placement with the
same optional exclusions and named selections. Waiting for routing expansion
would already have placed the cells using a different set of pins.

Test a pin with two sites on a renamed net, a second pin tied to it, a mirrored
copy and a missing key on one PDK. Adding an ordinary site changes the `without`
remainder. Adding an optional site leaves it unchanged. Round-trip suggestions
through formatting and expansion, including a cut override on an optional site.
Check `cuts` and `no_end_pads` on actual vias and verify the ordinary selector
tests still pass. The procedural equivalent is a lookup on a placed pin.
Enumerating its sites includes optional access.

### Resolving continuations

Replace
[automatic detection by horizontal span](../../../ledare/layout/rows/instances.rs)
for placed layout pins. Keep the construction of tap rows inside the drawing.
One site offers at most one continuable conductor, with one or two available
ends. Each is also a [mating end](#conductors-and-positions). Use the same typed
declaration and placement record for Stick and scripts. There is no separate
namespace or solver choice among conductors.

1. **Resolve the offer.** Bind the local port after expansion. Require
   `site = "key"` on a multi-site port and accept omission on a sole site.
   Reject an unknown site or a second active `continuable` for the same site,
   even on different axes. Check optional sites the same way. To expose more
   conductors, give them disjoint sites and review the resulting feed policy.
2. **Identify the conductor.** A single `to` names a local edge. The strip runs
   normal to it. Omission promises both opposite ends. With `along` select one
   straight run or straight piece contributing to the site. Accept a
   contributing placed site with a checked strip, e.g. `along = site("XC.vdd")`,
   or its private equivalent, a singleton `contact_set`. Use the placed strip in
   that case. Reject a different net or layer, a bend, a perpendicular end or a
   source outside the site. Follow the
   [common designation rule](#conductors-and-positions). For undirected
   rectangular access without `to`, require exactly one axis spanning both
   opposite edges. Otherwise ask for a directed source.
3. **Prove the strip.** Use the maximal full-width interval containing the
   selected contribution, as for mating. Require positive area, legal width and
   grid, and full coverage to the promised edge or edges of the finished local
   outline. Store the entire rectangle and local ends. Transform both with each
   occurrence. Forwarding alone offers nothing. Repeat the check on a new offer.
   Test a 500 nm strip with a branch widening the site to 1,000 nm right at the
   edge. Extend the selected 500 nm strip on its original edges. The branch
   receives no abutment exemption from this offer. Moving the branch inward must
   leave the extension unchanged. A buried arm needs real exported metal to
   reach the new edge, for example a `union` and an explicit `along` selecting
   the placed site.
4. **Check router support at the offer.** Today
   [lowering](../../../ledare/layout/routing/lowering/passes/proofs.rs) needs an
   even number of grid steps across the strip and a depth of at least half its
   width along it. Diagnose an unsupported offer in the child's layout with
   port, site, layer, dimensions and the limiting operation. On a 5 nm grid a
   255 nm strip can have legal edges. The router cannot put its centre on a grid
   point. A 1,000 nm wide strip only 400 nm deep cannot hold the current end
   anchor. Neither restriction is a new metal rule. Keep ordinary access
   available without the guarantee. Never round an edge or ask the author for a
   centre coordinate.
5. **Resolve requests on terminals.** Apply `continues = True` on Stick
   `contacts` to every selected contact. Reject it on `contact_set` and reject
   cut options on the extending join. In
   [scripts](../../../ledare/layout/procedural/routing.rs) move the flag from
   `segment` to `terminal`, also for local tap rails. Mark the terminal at
   either or both ends of a bridge. A terminal with this request must have one
   outward segment on the offered layer and axis, leaving by a promised end.
   Read direction away from the node, reversing the segment's direction at its
   finish. For both directions use two terminals on the same site. Reject
   duplicate requests on one end, an ambiguous departure, a missing offer, a
   turn or a via alone. The offer itself must have no effect on an ordinary
   landing. In particular decouple it from the
   [rail classification](../../../ledare/layout/routing/lowering/passes/reading.rs)
   that centres vias.
6. **Expand both axes consistently.** In
   [horizontal](../../../ledare/layout/stick/expansion/run.rs) and
   [upright](../../../ledare/layout/stick/expansion/upright.rs) expansion emit a
   requesting terminal for each outward direction taken, at least one. A flush
   column continuing a turned rail above and below it uses both ends. A
   perpendicular track at that same station cannot stand in for either
   extension. Test
   `strap("s", [contacts(stage, "s", continues = True), col], layer = "m1")`
   with a turned m1 rail and `col` extending above and below it. Keep the
   refusal for an obstructed upright departure. A later branch on an extended
   piece is a separate connection.
7. **Trace the straight path before sizing.** From each request follow collinear
   pieces on the same layer through junctions and intermediate vias. Stop at a
   boundary, a path end, an ordinary terminal on that layer or an opposing
   request. Check the node and its
   [via alias](../../../ledare/layout/routing/lowering/passes/proofs.rs). On m2,
   pass a via placed at an m1 pin. Stop at a via placed at an ordinary m2 pin,
   just as at the pin itself. A via to another layer or a side branch does not
   inherit the constraint or break the straight path. Reject competing
   successors in the same direction. Do this before grouping
   [runs by width](../../../ledare/layout/routing/straight_runs.rs). Otherwise
   an intervening width change could silently end the check. Constrain every
   traversed piece to the strip's two side edges. Keep both origins where traces
   meet, even if both segments point into a via. This replaces left-rail
   precedence.
8. **Place and anchor both ends.** Require equal layer and width on a shared
   path. Equate transverse edge positions in the
   [placement constraints](../../../ledare/layout/routing/lowering/passes/row_places.rs)
   where relative translations are still free. Frames translate in x. Respect
   the fixed x offsets within a frame and the y offsets fixed by alignment. Only
   free row gaps can change relative heights. Never promise the placer can
   reorder cells or reopen a solved drawing. On conflict report both offers and
   requests. Extend
   [anchor construction](../../../ledare/layout/routing/lowering/passes/graph_rows.rs)
   to either endpoint using its transformed strip, independently of segment
   order. With width `w` and depth `d`, inset the anchor from the requested end
   by `min(w/2, d - w/2)` along the strip. A 1,000 nm wide strip 600 nm deep
   gives a 100 nm inset. Measure depth through all continuous full-width
   support. At `d = w/2` the inset is zero. Two such ends abutting at a seam can
   make a direct attachment. An explicit bridge still needs
   [positive length](../../../ledare/layout/routing/lowering/passes/graph_footprints.rs).
   If both anchors coincide, diagnose the bridge and suggest using the seam or
   leaving a gap of at least one grid step. Both offers remain valid.
9. **Check the drawing.** Check the full join and each constrained piece against
   its strip. Extra pad metal may locally widen the union. Retain the run's
   contributions to check its width independently. Ordinary attachments still
   use the [neck test](#build-the-external-wiring-once). Neither operation
   exempts a route from DRC, EM or the external wiring test.

Test both axes in all eight transforms. Include a one-ended column, an L with a
short arm, both grid parities, the exact depth threshold, an ambiguous square,
offset runs and a narrowing inside a union. Change a child width and remove an
offer under identical ordinary and continued routes. Test an intact forwarded L
before and after the wrapper buries an end. Restore it with a real extension.
Check both the strip and ordinary landing area.

For a 1,000 nm wide horizontal strip join a 300 nm outer extension to a 1,500 nm
child strip. Select each in turn with `along` for the same one-ended offer.
Require depth 1,800 nm and the same anchor in both cases, even with a via
splitting the run. Introduce a narrowing at 300 nm. Selecting the outer piece
must now fail the half-width depth test. Selecting the inner piece must fail
coverage to the edge.

Run the
[via landing](../../../ledare/layout/draw/lowering_cases/rail_continues_tests.rs)
and
[ordinary terminal](../../../ledare/layout/draw/lowering_cases/expansion_e4.rs)
regressions. In the
[straddling script](../../../ledare/layout/stick/procedural_comparisons/fixtures/cells_landing_straddle_wide.stk.star)
replace both segment flags with `continues = True` on X4's terminal. Follow m2
past X1's via and stop at X6's ordinary terminal before X2's via. Test a branch
on another layer. Reverse the
[script bridge](physical_interface_examples.md#joining-two-rails-in-a-script)
and split it at a via. Compare the constrained pieces with Stick. Require the
same conflict in either order for unequal widths or fixed misalignment. Try one
ordinary endpoint and horizontal strips in rows whose gaps can change.

Check the consumers of the trace too.

- [Script images](../../../ledare/layout/procedural/images.rs) map terminals
  through `attach`. Check the paired requests there so reflecting a segment
  cannot silently lose a continuation.
- [Column ordering](../../../ledare/layout/stick/expansion/orders.rs) must
  inspect both endpoints of an upright bridge. Keep all contributing strips
  through the
  [pad and conductor checks](../../../ledare/layout/routing/lowering/passes/proofs.rs).
  Preserve spacing exemptions only where their actual geometric conditions hold.
  An offer alone proves no spacing exemption.
- Keep the existing
  [width conflict](../../../ledare/layout/routing/lowering/passes/widths.rs)
  when a stated net width disagrees with a continued strip. Identify both
  declarations.

### Aligning the comparator

**Lines and names.** Each entry in `landmarks` gives a line a public name.
Resolve `landmark("signal")` against that dictionary in this drawing, including
in a local statement. Reject an unknown name, a cycle or a bare string in a line
position. A port with the same spelling has no bearing on the lookup. A local
`line_at` accepts any line. In `guarantees` require
`line_at(landmark("signal"), ...)` with a local name. To promise a child's line,
first publish it under a local name. The same rules apply to a private drawing
and a returned script interface. Reject a guarantee on an anonymous expression
and suggest a dictionary entry.

Bind `axis(halves)` to a labelled whole-frame `mirror_x` or `mirror_y` with a
checked axis. In scripts `axis("pre_axis")` names a unique checked mirror
correspondence. A half turn, a fill request or a list of passive row pairs
without a named mirror cannot supply this reference. A script with only passive
row images can still supply its private drawing's own symmetry axis. To publish
a line use a supported conductor's `midline` or name a checked mirror. Keep
`mirror_y(axis = row)` unchanged. For a row of cells this takes the sole private
subcell's checked `twice_axis_y`. An arbitrary landmark cannot establish
reflection symmetry.

`midline(a)` takes one straight conductor. `midline(a, b)` bisects two parallel
conductors, including unequal widths. Resolve both in the caller's frame. Reject
bounds, ambiguous tracks and nested midlines.

- In Stick accept a labelled wire, column, rail or straight strap. In scripts
  accept a segment or the row value returned by `rail`. Require a common
  centreline through every piece, including the intervening rail where a wire
  crosses a child. Reject a bent or branched strap without one straight run.
- In Stick also accept a placed `site` or a `contact_set` on a private row
  resolving to exactly one site. Use the script's placed site value after
  placement. Use its transformed designation if present. Otherwise require a
  single straight conductor or its collinear subdivision. Preserve the source
  axis through forwarding and transforms. Test a 1,000 nm wide vertical column
  as its length varies from 400 to 1,200 nm. Its midline stays vertical even
  through the square case. Reject an undirected rectangle of any proportions or
  an undesignated bend. Suggest a named child landmark. Test both arms of a U, a
  square, a multi-site private selection and a turned child. Never use a site's
  bounding box as a substitute for its conductor.

Retain each source for independent checks. Two frames can contribute to a
published midpoint after placement. That does not make the midpoint available to
place those frames.

Represent a line by orientation and signed offset in quarter nm. If the
transverse sides are `l` and `r` in integer nm, the offset in these units is
`2 * (l + r)` for one conductor and `l1 + r1 + l2 + r2` for two. This also
represents existing doubled coordinates exactly. Use checked wide arithmetic.
This precision records observations. It leaves the placement grid unchanged.

**Using a landmark at placement.** `landmark_of("XC", "signal")` reads the
finished interface of a direct placement. For a single private occurrence pass
the diagram row handle, e.g. `landmark_of(kc, "signal")`, or in a script the
private function or bound call. Apply the full transform. A wrapper may publish
the result under its own name.

Replace Stick's `align_axes` with `align_lines` in the
[frame placer](../../../ledare/layout/rows/native.rs). Require at least two
lines and one horizontal reference per participating frame. Each must already
have a fixed offset from one row when that frame is placed. Examples include a
finished child's landmark, a rail and an axis determined by a self-image row.
Reject a transformed vertical line, a line spanning frames, a midpoint depending
on a free gap or a wire still to be routed. Resolve a Stick `landmark` to its
definition and apply the same test. Preserve the connected group check.

Drop the
[old restriction on rails in mirrored frames](../../../ledare/layout/stick/expansion/declarations.rs).
Aligning a line translates the entire frame. The line can be off the mirror
axis. Keep every symmetry check within that frame, and use `axis` when the axis
itself should align. In a separate test, align the upper rail of a mirrored pair
to a rail in another frame. Check that the rails line up and the pair still
reflects about its own axis halfway between its rails.

Extend the script [alignment tuple](../../../ledare/layout/procedural/frames.rs)
with line expressions available before placement, keeping one entry per frame in
order. A script can construct `landmark_of` before `place_rows`. Use a published
child line there when a placed site handle would arrive too late. Resolve the
occurrence and name within that call, after placing the rows and before
translating the frames. `placed.instance` is available only after the call
returns. A script's local `landmark` lookup needs its returned dictionary, so
reject it in the alignment tuple. Pass the available line expression directly.

For offsets `a` and `b` in quarter nm translate the second frame relative to the
first by `(a - b) / 4` nm. Require divisibility by four times the grid. On a 5
nm grid 410 and 390 align with a 5 nm shift. 410 and 400 cannot align. Show both
occurrences, values and grid. Preserve the exact differences through later gap
changes. Check alignment again after placement.

**Positioning a line.** Use the
[local origin and target rules](#conductors-and-positions). Bind the source once
and keep the row and frame translations symbolic through every solve. A fixed
source checks the request directly. No operation adds a free translation to an
already fixed origin.

- Consult the
  [actual free offsets](../../../ledare/layout/routing/lowering/passes/row_places.rs).
  Frame zero fixes x and its bottom row fixes y. Other frames can translate in x
  within spacing limits. A child line constrains that frame or row offset plus
  its transformed local coordinate. For example, an upper row carrying a line 8
  µm above its origin can meet 20 µm if the row can stand at 12 µm. A native tap
  rail uses its row offset plus the rail centre even with no routing segment. An
  alignment tied to the bottom row stays fixed. Alignment on a middle rail can
  move as a group when the gap below changes.
- For two horizontal tracks require `y1 + y2 == 2 * requested`, and likewise in
  x. Keep row and frame terms in the recorded
  [sum constraints](../../../ledare/layout/routing/lowering/solve/constraints.rs).
  Substitute pinned terms only for the current solve. Replay via `freed` must be
  able to release a previously pinned row. Check exact divisibility in quarter
  nm before conversion to solver units. Diagnose incompatible residues without
  rounding.
- For `axis` use the sources checked by
  [drawing](../../../ledare/layout/draw/strips.rs). A frame's `mirror_x` uses
  its x origin. For `mirror_y` a self-image rail, passive row or private subcell
  axis uses its row plus the local offset. For paired passive rows equate the
  sum of the two reflected edge coordinates to twice the request. For an `about`
  pair use the midpoint of the two pin windows. Constrain a free
  correspondence's centre variable directly and recheck it from eligible pairs
  in the result. Require every source of one mirror to agree. Reject a missing
  source or a source unavailable at the required stage.

**Two checks for Step 0.** First compare
[room discovery](../../../ledare/layout/routing/lowering/passes/least_gaps.rs)
with the final placement. Today `kept_rows` can hold an aligned middle row while
`frames_free` holds the first frame's bottom row. Use a stack with a free gap
below the middle rail and another frame aligned to it. Require the same absolute
target, admissible gap and final coordinate at every stage. Try retaining the
bottom anchor or translating every absolute y equation into the temporary frame,
including equations on tracks alone and boundary anchors. Check existing top and
named alignments and failure diagnostics before choosing. Second, start with a
pinned upper row in a sum, release it and require the solver to find a solution
only possible after it moves. Include a sum whose terms are all temporarily
pinned. Today `Constraints::summed` can return `Held::NotWhere` before `freed`
can replay it. Compare building with movable offsets free from the start against
delaying that refusal until the solve. Exercise a later frame moving in x as
well. Include order discovery, access bounds and the single-cut trial. Never
reopen a child's solve.

**Prototype before freezing the language.** These equations describe the
intended result. Verify that every supported source exposes the needed variables
at the right stage. Carry the constraint through gap discovery, decisions,
redraw and independent final checks. On both PDKs exercise a fixed mirror, free
rail, two unequal-width tracks and a re-exported child line. Compare against
enumeration on small grids. Include negative shifts, quarter turns, grid
conflicts, incompatible fixed lines and disconnected frame groups. Exercise both
ADC preamp variants with the private core midpoint. Check its alignment to the
logic rail, then re-export it. Vary `early` independently of the two output
wires. Check fixed and conflicting comparator heights and feasible and
infeasible upper-row requests. If a form needs a child's solve reopened or
cannot be constructed at the intended stage, revisit it before release. Do not
silently downgrade it to a post-drawing assertion.

## Checking a placement

**Check the whole net together.** A legal hookup connects all required sites to
one network outside the children. A choice needs at least one of its sites on
that network. If the net leaves the assembly, the assembly can rely on exactly
the connections its interface requires of the next parent. Prove this for every
permitted choice. The test needs no designated source, current direction or path
resistance.

For example, a pump requires both sites on `busy`. Join the upper branch to a
receiver and give the lower an isolated via. The flat net is connected through
the pump, but the lower feed fails. Joining the branches anywhere on parent
wiring works. Joining the lower branch only to another isolated branch on a
sibling still fails. Checking each instance against the presence of a neighbour
would miss that case.

### Build the external wiring once

1. Check ordinary opens and shorts on the actual finished drawing first. Keep
   [finish's components](../../../ledare/layout/finish/connectivity.rs) and the
   [existing exception for private layout parts](../../../ledare/layout/draw/finishing_checks.rs).
   A schematic block must still connect each net internally. A future feed
   cannot repair an open. The following second graph checks distribution.
2. Use the contributing shapes before union. In the drawing bindings tag each
   contribution by construction and origin. Distinguish parent routing
   (including private rows), via pads and cuts, physical terminals, forwarded
   copies and finishing additions. A shape's `scope` alone cannot distinguish a
   private row wire from a copy. Remove all direct child interiors and
   forwarding copies simultaneously. Build components of the remaining routed
   conductors and cuts with finish's connectivity tests.
3. Give each (occurrence, pin, site) one node. Preserve continuity within its
   exact public region, including across subdivisions. Two parent wires can
   communicate through one such node. Never add an edge between different sites
   merely because the child connects them, even on one continuous rail. Keep
   distinct pins tied to the same parent net separate too. A real parent strap
   landing at both can join them.
4. Connect nodes to these components only at the
   [attachments below](#what-counts-as-an-attachment). Check the transformed
   regions against the actual drawing. Include direct seams between mating sites
   of different instances. Report a failed requested landing even if another
   route supplies that feed.
5. Associate each public export with the component of its support. A selected
   child site maps directly to its node even without local routing. A copy adds
   no edge. Verify that every point of the advertised access region is supported
   by the same component. Reject an export that would manufacture a bridge
   across two child sites. Resolve every operand of a `union` against this graph
   before associating the export. For example, two adjacent sites of one child
   might form a rectangle. They still need a genuine external join before the
   wrapper can offer them as one site. Conversely, an external bridge on another
   layer cannot fill a gap in the advertised region. Report which operands lack
   a join or leave a gap.

### What counts as an attachment

**Keep the construction that made the join.** A parent via has a landing on each
layer where it meets a site. Check all required rectangles on that layer against
the exact union of **one** site, including the cut enclosures. They can cross a
subdivision but cannot straddle two sites or span a notch. A
[parent pad on the child's layer](../../../ledare/layout/routing/lowering/program/passes_tests.rs)
belongs to the via. Never retry that pad as a same-layer wire. An independent
parent wire at the same place must have its own evidence. A child-owned cut
cannot establish a parent connection.

Count landings per layer. One parent via can connect an m2 site and an overlying
m3 site of the same pin if both landings independently qualify and the actual
cut joins them. This is a real external bridge. Overlap in plan alone earns
nothing. A stack must pass the same checks at every participating layer. One
landing cannot count for two sites of a pin on the same layer. Two separate
contacts from one strap can.

**Wires and seams.** For a same-layer join require a continuous shared
cross-section at least the layer's `min_width_nm` long. At a horizontal seam
intersect the merged spans of one participant immediately below with those of
the other immediately above. Try both orders and transpose for vertical seams,
as in [the neck check](../../../ledare/layout/draw/applied.rs). For overlapping
regions also test lines through their interior. The spans are constant between
consecutive rectangle edges, so test each edge and each open interval. Only use
the actual wire and site or the two mating sites. A shallow full-width T works.
A corner touch or a narrow corner clip fails. Never add disconnected spans
together. Keep the normal width, continuity and DRC checks on the result.

**Finishing.** Exclude G13 widening strips, end-pad extensions and notch fills
from supplying an attachment or linking two components. Carry their origin
through finishing, including
[unscoped strips on forwarded copies](../../../ledare/layout/draw/finishing_hierarchy_test.rs).
Use [`relaxed_strip`](../../../ledare/layout/cell.proto) and the construction
bindings. Distinguish a via's required pad from extra metal grown around it.
Check support and ordinary electrical connectivity against the final shapes.
Retain existing finishing behaviour, including the DAC clock notch fill.

### Which parent terminals need a feed?

Include **every physical terminal piece** on this net in the parent's own
drawing, including private rows. Share the device and tap predicates of
[finish's floating-conductor check](../../../ledare/layout/finish/connectivity.rs):
net-bearing diffusion, poly crossing a channel, taps, resistor heads and
capacitor plates. Exclude its separate pin-overlap fallback. The graph already
represents public access. A pin copy alone cannot create a load.

Keep the component of each piece and its logical endpoint identity separately.
Two source islands of M1 must both be reached. They still represent one
terminal, `M1.s`, for the distinct-endpoint test. Do not invent a conductor at a
bulk terminal. Count actual substrate and well taps, including guard rings and
taps with no corresponding schematic device, as physical endpoints. Subdivision
of one tap never creates a second endpoint.

For example, attach the two source islands to opposite sites of X, which offers
either site. Export only the left branch. The second island fails even though X
connects the branches internally. Replace it with a substrate tap and expect the
same failure. Route both branches together and both pass.

### Decide which requirements hold

Reduce the declarations to lists of choices. Each `all_of` or `all_sites`
produces one singleton choice per named site. Each `any_of` produces one choice
containing the listed sites. Give each ordinary connected single site and each
parent terminal piece its own singleton. An optional site remains a node and
produces no choice. Replace each member by its component, keeping the site and
declaration for inspection. Within one choice repeated components collapse. Keep
the original declarations for diagnosis. This collapse after routing is
legitimate even where it makes two choices identical. Gather the choices
required by the placed pins and parent terminals on this net. Call these the
**internal choices**.

**Internal net.** One component must occur in every internal choice. Intersect
the sets. Require another logical endpoint for a pin that needs a connection.
Two sites of that pin alone joined by an isolated strap do not suffice. Two
distinct pins do, even on the same occurrence. A parent feedback wire joining
`X.out` and `X.inn` works without a third endpoint.

**Exported net.** Reduce the assembly's own published requirements in the same
way, including the default for a single export. Each **public choice** requires
the next parent to put at least one of those sites on its common network. For
each internal choice there must be a public choice wholly contained in it,
comparing component sets. Different internal choices may use different public
choices.

```text
for each internal choice I:
    find a public choice P with P contained in I
    if found, record the covering declaration and paths
    otherwise, report an allowed hookup that misses I
```

Every way of meeting P reaches I. Conversely, if no P is contained in I, select
one site outside I from each P. This meets every published requirement while
missing I. Report those sites as the counterexample. It describes a permission
in the contract. The checker need not find a legal route for a hypothetical next
parent. It adds no metal to the drawing.

For a concrete example let the left feed reach only export A and the right only
B. The two internal choices are `{A}` and `{B}`. A public choice `{A, B}` fits
neither. Two singleton public choices cover both. Joining the branches on parent
metal makes A and B one component, so either export then works alone.

Show the actual missing path even when every site has a landing. For the wrapper
above, point to both declarations and show one failing hookup.

```text
X.vdd requires both left and right.
  The wrapper permits A alone under connect("vdd", any_of = ["A", "B"]).
  A reaches left. The branch at right reaches only B.
  Join the branches in the wrapper or require both A and B.
```

Build components once per net. For singleton choices index mandatory public
components directly, so an `all_sites` bank needs no pairwise scan. For larger
choices index each public choice by one representative component. Try the
candidates indexed under **each** component of the internal choice and check
full containment. Keep one witness per internal choice and reconstruct paths or
a missing hookup on demand. No enumeration of the product of choices is
necessary.

### Leaving a pin open

The parent schematic's [`no_connect()`](../../schematic_scripts.md) gives an
instance pin a deliberate open of its own. Skip that occurrence's feed
requirements, including explicit ones, **only for that open**. Never infer an
open from missing metal. The child's own
[`no_connect = True`](../../schematic_format.md#ports) describes the absence of
schematic terminals inside it. Check its physical export and any actual taps as
usual.

There is one compositional check. A wrapper may depend on the next parent to
complete the external wiring between its loads. Compute whether each published
port can be left open, using the same components with **no** help from public
choices. Store the result as a derived fact on the port. No additional author
declaration is needed.

Use the same intersection as for an internal net. Count endpoints before
grouping physical pieces by component.

```text
if there are no internal endpoints: return true
if one component occurs in every internal choice: return true
if the sole endpoint is one child pin: return that pin's can_leave_open
return false
```

The second line includes every local terminal piece and tap. It deliberately
omits the distinct-endpoint test for a connected use. Suppose X requires
external help joining its receiver branches. A lone strap in the wrapper joining
both required sites satisfies the distribution condition even if nothing else
uses the signal. It would still fail as evidence that the wrapper had connected
X to another endpoint.

Without the strap, a transparent forward inherits X's restriction. Conversely,
if X is an unused leaf output with two required sites and no internal need for a
feed, it may stay open through any number of forwards. When the wrapper adds a
receiver, the last shortcut no longer applies. Check that receiver along with
every other internal choice.

If this test fails the port remains valid for connected use. Reject an actual
`no_connect()` on that port and identify the dependence in the wrapper's report.
For example, report
`X.outn is open but its receiver branches require a parent connection`. A
connected placement must always meet the published choices. This establishes
only the physical wiring condition. Any schematic restriction on leaving a
supply or clock open is independent.

### What crosses the next boundary

The following checks are at the owning block. For an intervening private cut
apply [the private rules](#resolving-private-interfaces) first.

Use `forward("X.p")` as shorthand for reproducing the complete connected pin,
including its site keys, optional flags and all its requirements. Keep those
requirements even when local wiring also uses the pin. A group expands into
whole forwards in schematic order after removing `without` members. Check the
exclusions against the source group first. Reject unknown or duplicate names.
Omitted pins keep their original wiring obligations. Excluding a pin removes
only its forward. Two declarations for the same destination still collide. To
combine several sources, select a subset, change keys or change policy, write
one new `port` with its own requirements. Apply the same component test in all
cases.

Check every selected source against the direct instance, active interface and
destination net. Reject duplicate sources, absent sites, internal destinations
and overlapping exports. Keep origins separate from public keys. Selecting
`site("XR.vref")` requires an unnamed site. A change to named sites requires an
explicit selection. In a script the entry `"bit0_a": bit.port("vref").site("a")`
in the returned port's `sites` selects the same access when `bit` is X0. Never
infer names from a loop over raw pin records.

The array can meet the comparator and still forward `XP.top`. The public site
carries the connection from the seam to the array's other end. Keep the
[existing DAC seam](../../../blocks/dac_comparator/README.md), assembly edge
guarantees and extraction points. The comparator input terminates inside.

Publish the wrapper's requirements and open status to the next parent. A wrapper
may require more feeds than its children need. Store how it covered its children
in the local report. This is what allows checking one boundary at a time.

### Test the composition rule

As a small graph experiment, partition four internal sites a–d and three exports
e–g into connected components in all 877 ways. Let parentheses denote a choice
and require every group. Try `(a)(b)(c)(d)`, `(a)(b)(cd)` and `(ab)(cd)` against
an internal net or exports with `(e)`, `(e)(f)(g)`, `(efg)`, `(ef)(g)` or
`(ef)(fg)`. Compare the set test to trying each component for an internal net or
every subset of exports meeting the public requirements. The results agreed in
all 15,786 cases.

Repeat with public choices `(e)`, `(e)(f)`, `(ef)`, `(ef)(fg)` and `(e)(fg)`.
Mark every unlisted export optional. Include hookups that also use those sites.
All 13,155 comparisons agreed. To check redundancy separately, form every
nonempty family of distinct nonempty choices on e–g. For each choice test
whether removing it changes the allowed subsets, including the empty subset. In
all 448 comparisons it was redundant exactly when another choice was a proper
subset. These experiments assume known components. They do not test recognition
on real geometry.

Build real fixtures in both drawing paths. Include two separate loads on a
through site, feedback on one occurrence, the two siblings' isolated branch, a
bank with one choice per bit, and the
[partly exported ground](physical_interface_examples.md#partial-ground-export).
Check a strap feeding both required sites through a single export, then remove
one landing while retaining flat connectivity. Try two separately exported
branches with both policies through two wrappers. Include private rows,
reflection, declaration order, real seams, duplicated pin metal and parent metal
overlapping a copied pin. Check ordinary opens independently.

Test split transistor fingers, capacitor units, a bare substrate tap and a guard
ring. Contrast a genuine wire with a via pad at the same location. Reject a pad
across a notch even if it overlaps both arms. Test a valid m2–m3 bridge, a
missing cut, and a landing spanning adjacent sites on m2. Check widening, end
pads and notch fills on copied and independently drawn metal. Verify that a
legal feed survives finishing and incidental metal alone never supplies a
missing feed. Exercise an intentionally unused two-site output through two
forwards and an open that would strand a local load.

Expanding the two bottom-plate groups at four and twelve bits in a small mapping
experiment produced 10 and 26 distinct destinations including both dummies,
identical to explicit enumeration. An extra calibration pin was ignored. Tying
the positive dummy to the first positive plate collided at `b0p`. The real tests
must exercise the schematic resolver and actual mirrored placements too. Tie
`bd` to an internal net, explicitly omit it from the forward and verify its
local attachment. Remove the exclusion and expect a destination error. Remove
the wiring and expect a connection error even with the exclusion.

## Routing to a site

The child establishes the net, layer, exact region and any declared edge
properties. It need not find a legal via to another layer. Keep the existing
[pin length rules](../../../ledare/layout/routing/lowering/passes/graph_footprints.rs)
that help size a run for a via when its width permits one. Those rules leave
narrower pins available for same-layer use.

The parent supplies the actual construction and the other constraints on its
position. Two sites can each admit a via in isolation and still have no common
track height. Conversely, failing to fit a via says little about a same-layer
route. Omit both a standalone `landing` guarantee and a public query for all
possible via positions. A library author can build a representative parent to
test an intended use, as the buffer does for the inverter.

### Containment in the parent solve

Keep today's rectangular window path for any union that fills its bounding
rectangle. For other regions start with **maximal rectangles**. These are all
axis-aligned rectangles contained in the union that cannot be enlarged in any
direction. They can overlap. Do not use a disjoint tiling as the set of choices.
A pad crossing a tile boundary could be fully supported by the union.

For a reference implementation, take every pair of distinct x edges of the
region. Across that span intersect the covered y intervals of every vertical
slab. Emit the resulting positive-height rectangles and discard duplicates and
strictly contained rectangles. Sort deterministically. Each contained
rectangular footprint can grow out to one of these rectangles. Compute the cover
once in child coordinates and transform it with the placement. Keep the cover
private to routing.

For a rectangle `[l,r] × [b,t]` and pad offsets `[u,v] × [s,q]` relative to the
contact, the allowed centre satisfies both bounds in **one** rectangle.

```text
l - u <= x <= r - v
b - s <= y <= t - q
```

Keep equality, snap inward to grid and discard empty options. For a fixed
footprint, use the existing
[choice of sets of differences](../../../ledare/layout/routing/lowering/solve/constraints.rs)
when several options remain. Keep the frame and row offsets in the bounds. A
construction with no option is unavailable. Diagnose the instance, port, site,
layer and required dimensions if none of the requested constructions fit.

Constrain each required rectangular footprint at the same contact separately.
The current
[window](../../../ledare/layout/routing/lowering/passes/graph_footprints.rs)
uses their bounding rectangle. That is exact on rectangular support. On a
plus-shaped site a horizontal and a vertical pad centred together can fit in
different arms while their enclosing rectangle covers four empty corners.

Where a [via choice](../../../ledare/layout/routing/lowering/passes/via_rows.rs)
changes the footprint, use the selected construction to fix the pad edges
relative to the contact. Constrain those edges to fit one maximal rectangle.
This lets the solver choose a construction and a position together without
enumerating all pairs in the graph. Guard optional footprints by the choice that
introduces them. Keep ordinary single-window differences cheap. Test settling
and replay, mirrored choices and conflict explanations. Measure rectangle
counts, extra variables, solver work and memory on repeated rows. Remove
rectangles too small for the particular required footprint, retaining every
option usable by a surviving choice. Include a heavily notched stress case. On
budget exhaustion report the site, footprint, counts and exhausted limit. Never
truncate the cover, use its bounding box or report geometric infeasibility from
an incomplete search.

The other encoding tested below bounds the pad by the site's box and makes it
avoid every rectangle of missing metal inside that box. These exclusions apply
only to the landing footprint and have zero clearance. They would be incorrect
as obstacles to other routing. Prefer maximal rectangles initially because they
let us discard undersized options and explain fit directly.

### Solver experiment

At `35b72cc26` I redrew the [OTA](../../../blocks/ota/ota.stk) with its default
parameters and the `bias fingers*2` size variant. The nominal m1 export is a
rectangle. The variant's four records form an inverted U. Its maximal rectangles
are the two legs and the full crossbar, with overlap at the elbows. The bounding
box centre is off the metal. The table gives dimensions in nm. The crossbar and
both legs have the same thickness.

| PDK | Nominal width × height | U width × height | Thickness | Bare via1 cut |
| -- | -- | -- | -- | -- |
| [GF180](../../../pdks/gf180mcuD/gf180mcuD.txtpb) | 230 × 715 | 3270 × 715 | 230 | 260 |
| [Sky130](../../../pdks/sky130A/sky130A.txtpb) | 140 × 675 | 2700 × 705 | 140 | 150 |

Even the bare square cut cannot fit inside either version on either PDK. That
conclusion uses containment alone. It does not certify any same-layer route.

I compared the two encodings against direct coverage for every nonempty subset
of a 3 × 3 grid and each of its 36 possible positive-area grid rectangles. All
18,396 comparisons agreed. This includes disconnected inputs for testing the
geometry independently of the declaration rules.

I then used Ledare's native constraint solver on a 5 nm grid in a scratch
experiment. Both encodings agreed with the expected feasibility of 192
individual cases, including nominal and doubled OTA regions, a subdivided pump
column and the synthetic plus. The trials varied pad size and position bounds. A
further 64 paired cases per encoding used a common track height and two
independently oriented rectangular pads. I checked the coordinates again after
settling choices and solving again. These trials exercise containment and
differences only. They bypass the full routing and finishing pipeline.

To reproduce the paired cases, put the U's lower left at the origin. Write `W`
and `H` for its width and height and `a` for half its thickness. Place a second
copy beside it, flipped top to bottom and shifted vertically by
`−5, 0, a, 2a, 3a, H−2a−5, H−2a, H−2a+5` nm in turn. Use each combination of
local x coordinates `a` and `W/2` for the two centres. Each pad is `2a × 4a` or
`4a × 2a`. At the leg the first orientation admits heights from `2a` to `H−2a`.
At the middle only the second orientation fits, centred in the crossbar. Reflect
and shift the second set of heights and intersect the sets. Exactly 23 of the 64
pairs admit a common height. These pads are synthetic.

### Inverter and buffer on two processes

I built the existing inverter and buffer layouts and decoded their
`_cells.binpb` libraries. The inverter's m3 input is 280 by 7440 nm on
[GF180](../../../pdks/gf180mcuD/gf180mcuD.txtpb) and 330 by 6800 nm on
[Sky130](../../../pdks/sky130A/sky130A.txtpb). In both buffers the input uses
two vertically spaced via3 cuts. Subtracting X1's origin puts their midpoint at
(−1195, 1205) and (−1250, 925) nm respectively. Both lie in the computed two-cut
sets.

I tested a bounded problem on these **real pin rectangles**. The m4 obstacles
are synthetic. This probe checks grid, rectangular containment and square
spacing only. It does not replay the framework's pad choices or certify either
PDK. Here are all inputs needed to repeat it, in nm.

| PDK | Input corners | m3 pad | m4 trial pad | Cut size / pitch | m4 gap |
| -- | -- | -- | -- | -- | -- |
| GF180 | (−1335, −160) to (−1055, 7280) | 280 × 380 | 280 × 520 | 260 / 520 | 280 |
| Sky130 | (−1410, −280) to (−1080, 6520) | 320 × 380 | 330 × 730 | 200 / 400 | 300 |

Centre both pads on the cut or pair midpoint. Add one pitch to both heights for
the pair. The trial upper pads are long enough to reach minimum area by
themselves. Both grids have 5 nm steps. Cover the pin's x interval with an m4
obstacle extending 200 nm either side of its middle height. For the last
experiment give two copies with the same vertical origin complementary
obstacles, one covering the upper half, one the lower.

| PDK | Cuts | No obstacle | Middle blocked | One half blocked, per copy | Common heights of complementary copies |
| -- | -: | -: | -: | -: | -: |
| GF180 | 1 | 1413 | 1118 | 599 | 0 |
| GF180 | 2 | 1309 | 910 | 495 | 0 |
| Sky130 | 1 | 3855 | 2820 | 1530 | 0 |
| Sky130 | 2 | 3615 | 2340 | 1290 | 0 |

Counts are distinct (x, y) centres. Sky130 admits three x positions. The middle
obstacle splits each column into two windows. Covering the whole column or
making the lower support 5 nm narrower than its pad left no centre. For each
case I compared the complete centre set from interval subtraction with an
independent loop over all grid points in the original rectangle. They agreed,
including at exact spacing.

```text
shrink the pin by the lower pad's four extents
for each surviving grid x
    start with the closed interval of possible y
    for each obstacle grown by the spacing
        if its interior intersects the upper pad in x
            subtract the open y interval where their interiors overlap
    emit each remaining interval snapped inward to the grid
```

This simplification has a sharp limit. Put another piece of the same net 180 nm
beside a GF180 m4 pad, overlapping it in height. Ignoring same-net obstacles
admits a gap below 280 nm. Treating every such piece as foreign also rejects the
case where joining or filling the gap is legal. The DAC
[clock pin example](../../../blocks/dac_comparator/README.md) actually needs
notch filling. Keep notch filling with the existing finishing rules. This is one
reason the simplified experiment cannot serve as a standalone landing checker.

### Other consumers of a site

- In
  [pad orientation and pin windows](../../../ledare/layout/routing/lowering/passes/graph_footprints.rs)
  use region containment before committing to an orientation. Retain the
  existing via and obstacle checks. When
  [adding cuts](../../../ledare/layout/routing/lowering/rules/cuts.rs) after
  solving, clip to the exact region and check the enclosure of each cut. Never
  count an existing child cut a second time. Independently check the
  [finished pads](../../../ledare/layout/finish/relaxed_pads.rs) against the
  selected site. The region may be wider than its label only where the author
  exports the wider metal.
- For [row placement](../../../ledare/layout/rows/instances.rs), use the middle
  of each site's bounds for ordering and `line_up`. For `meet` use
  [offered ends](#conductors-and-positions). A site's midpoint can lie in empty
  space. Extend only [declared continuations](#resolving-continuations). Check
  the selected strip even when another arm could satisfy the request.
- Compare exact transformed regions for symmetry, independent of subdivision.
  Reflect a U and test both an equivalent split crossbar and a missing leg. Use
  the same geometry for scripts and Stick.

## Data and build boundary

Use a versioned protobuf next to
[the cell format](../../../ledare/layout/cell.proto). Keep three records with
different readers. The first is a public build product, the second is local to
drawing and checking, the third is for inspection and judgment.

| Record | Contents |
| -- | -- |
| Physical interface | Version, identity, outline, ordered landmarks, ordered ports and group membership, optional sites, whether each port can be left open, guarantees and requirements |
| Drawing bindings | Source spans and local handles, run-to-shape contributions, actual instance placements and their child bindings, terminal pieces, wire and via ownership by layer, forwarded copies and finishing provenance |
| Interface report | Declaration or occurrence, result, attachment events, component paths, covering requirements or a counterexample, diagnostics |

Store each landmark by name, orientation and coordinate in quarter nm. A port
names a schematic port and has either one unnamed site or an ordered list of
uniquely named sites. Each site records one layer, a nonempty union of
rectangles in integer nm and at most one designated conductor. Also preserve the
known orientation of a straight site for `midline`, including a square with a
directed source. This alone offers no end. For a designation store its
orientation and four integer edge coordinates even for a square strip or a
forward with no new promises. Derive width and depth from those fields. Preserve
the full strip across placement, including the inward extent of a one-ended
offer. Record zero, one or two mating ends and which may be continued. Use this
same depth for the router anchor. Keep the local `along` handle in drawing
bindings. Use a deterministic representation of the region, for example disjoint
vertical slabs with merged y intervals, coalescing adjacent slabs with identical
intervals. Compare regions by coverage. Keep the contributing pieces, pin
indices and routing graph handles in drawing bindings. A name is local to the
port. Record each contributing child site by direct instance, port and site key.
A union can have several origins. Follow those references across interfaces on
demand. Copy group order and membership from the bound schematic for standalone
readers. Never author it twice. Retain the original requirement's source for
diagnostics. Each mating offer references its site's strip and local side after
group expansion. Store each published position with its local landmark name,
axis and coordinate. Keep source groups and measured witnesses in the report. A
whole forward preserves optionality. A new port declares its own optional sites.
Recompute the open status in either case. Keep identities independent of
rectangle order. Keep report evidence out of these records even when the two are
emitted by the same program.

For example, the wrapper changes `X.vdd` into `vdd`. The two records below show
the reference fields only. Each site also carries transformed support.

```text
port vdd
  left   from (X, vdd, left)
  right  from (X, vdd, right)
requires_from_parent connect vdd all_of [left, right]
```

A wrapper can move and reflect X. It can never make the second record by looking
for whatever column happens to be on the right. A guarantee gets a new source
and a new check if declared again. Preserve declarations even when their
associated check fails.

Before checking attachments, test the drawing bindings independently. Follow
each contribution from the
[lowering result](../../../ledare/layout/routing/lowering/lowering.proto)
through private row copies, flattening and finishing. Keep overlapping
contributions distinct even at identical coordinates. A required via pad, an
independent wire and a finishing extension can all cover one point. Keep the
association from a site to its backing pin records and extraction points
inspectable through placements. A union has one public identity even when
several sources contribute. Retain the existing pin voltage weights. A
site-specific probe would need its own electrical definition.

### Cells drawn elsewhere

In Step 1 read [`ExternalGds.pins`](../../../ledare/layout/cell.proto) through
the [existing cell accessor](../../../ledare/layout/model/cell_box.rs). Preserve
each declared pin rectangle, layer and net for inspection, and the GDS identity.
Label this projection unchecked. A list of rectangles alone cannot establish
grouping, internal wiring or provenance. Keep existing GDS and geometry-only
uses working without a validated interface. Refuse to publish a checked
interface or use an opaque child for the new placement check.
[Placement of external layouts](../../internal/decisions/layout_library.md#deferred)
remains separate work.

### Action dependencies

1. The schematic resolves the module, instance connections and ordered groups.
   The Stick front end resolves formulas and local references. Load only the
   selected direct child cell/interface pairs at placement. Scripts receive the
   same pairs. The parent cannot inspect private child declarations. Carry the
   schematic's instance-to-child-field map alongside the circuit package. Keep
   build labels out of circuit identity. Bind each field to its selected target,
   cells and interface. Pass this map through row placement, script execution
   and drawing, including
   [sweep variants](../../../ledare/sweep/sweep_parts.bzl). Pass the same
   bindings to every private level in `_subcell_levels`. The
   [library loader](../../../ledare/layout/model/child_cells.rs) can share
   geometry, but must retain distinct bindings even for byte-identical cells.
2. Extend
   [`block_layout` and the existing cells provider](../../../ledare/layout/layout.bzl)
   with a sibling `<name>_<pdk>_physical_interface.binpb` output. Freeze
   geometry, bind local exports and run the checks above. Publish the checked
   interface with the corresponding cells via `LedareCellsInfo`,
   [`_BlockCellsInfo` and `_children_of`](../../../ledare/ledare.bzl) and the
   existing layout inputs. The PDK maps must have the same keys. Keep the
   existing GDS, validation and unfinished library gates. No extra sign-off
   dependency.
3. Produce the report even on a failed check. Use a separate validation action
   that consumes the report and candidate interface and publishes the usable
   interface only on success. A failed drawing can still lack geometry. A
   successful child with obligations open to its next parent is valid. Require
   local guarantees to pass and every permitted hookup to satisfy the
   obligations on its own children. An unchecked result blocks publication.
   Provide inspection targets for the unvalidated drawing and report. Never
   require the successful validation output to build them.
4. Bind target label, PDK and rule digest, circuit identity including parameter
   and group choices, top cell name and fingerprint, format and semantics
   version, and digest of resolved declarations and consumed child interfaces.
   Pass an expected identity alongside the pair from the producer. Validate
   against the actual library and selected child binding. A digest copied from
   the interface itself cannot detect swapping two policies on identical
   geometry. Use deterministic encoding and exclude paths to local machines.
   Source-only rewrites may change diagnostics without changing the contract.
5. Carry field and target identity through the
   [in-process loader](../../../ledare/layout/child_cells.py) too. For Python
   callers without that map require an explicit occurrence binding if the module
   alone is ambiguous. Check candidates before deduplicating by generator and
   parameter bytes. Require identical drawing and resolved public semantics for
   an unqualified lookup. Compare the canonical public protobuf after excluding
   only target identity and its digest. Normalize equivalent region subdivisions
   first. Keep ordering, origins, policy and guarantees significant. Keep paths,
   diagnostic text and source spans outside this value. Avoid a second
   field-by-field implementation in Python. Name competing labels on failure. A
   manual caller supplies a checked pair or draws and checks the child first.

Test one policy-only change with identical cells. The parent's integration
result and interface must update. A parent-only wire edit must reuse both child
outputs. Test swapped contracts, a stale descriptor, changed group order,
distinct child variants with identical drawings, overrides, external aliases and
an empty PDK map. Verify the action graph has no edge from the router to a
child's matching judgment, bench or simulation.

### Drawing a boundary

For a private layout key its cut by the placed call inside the owning drawing.
Render its landmarks, ports and guarantees with the same symbols. Show the
continuation ends and their outward directions separately from attachments. On a
continued route highlight the constrained pieces up to the stopping terminal and
the declaration supplying their width.

Use the interface as the stable selection model. A selection is an occurrence
path, a resource kind and its public key. Identify a requirement within a port
by its form and sorted site keys. Preserve authored order for presentation. Map
it to the originating declaration, to its sites or group members and to
attachment events. Draw warnings on collapsed groups. Restore selection on
return from a child by this key. Keep selection of a landmark separate from
selection of a pin of the same name.

In [the row scene](../../../ledare/view/layout/scene/rows.rs) replace the empty
instance box with a boundary whose contact points participate in the parent's
logical coordinates. Solve the ordering of relevant x and y positions
separately. Equate each shared attachment with its parent route coordinate,
preserve the order of edge features and allocate minimum label space. Keep two
disjoint supports distinct. If several labels compete, move labels to leaders or
the inspector. If the schematic projection cannot preserve a relation, show a
labelled detail at physical scale rather than drawing a false join. Axis
coincidence promised by the parent is a hard equality. Incidental equal
coordinates can separate.

Proportional and Mask use the actual placed shapes. Interface uses the same
boundary with no internal routes. Draw the union as one selectable site,
preserving holes and notches. Suppress internal seams. Mark actual attachments
separately. Test that selecting either leg of the OTA highlights the whole U and
that its empty centre is outside the hit region. Include keyboard selection and
text for every state. Test an off-centre child, a reflected bank, sites on
opposite ends of one run, two aliases on a single wire and a failed placement
with only declaration data available.
