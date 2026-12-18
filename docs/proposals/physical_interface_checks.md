<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Compiling and checking a physical interface

This is the implementation part of [physical interfaces](physical_interface.md).
The [four layouts](physical_interface_examples.md) use the proposed words. Only
the source census, existing layouts and small experiments below describe work
already done. None of the new checks runs in Ledare today.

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
  [the existing selection rules](../stick_format.md#edges-and-pins), including
  bracketed landings that extend beyond the named joins, a single-terminal strap
  and a through column with no joins. The
  [divider](../../blocks/voltage_divider/voltage_divider.stk) becomes
  `port("out", edge_part(out_pin, out_edge))`.
- The [current mirror](../../blocks/current_mirror/current_mirror.stk) uses
  `port("vss", vss, when = dummied)` and
  `port("vss", ground, when = not dummied)`. The other `ground` rail in the
  dummied variant is private. The inverter can keep a single port declaration
  because both conditional runs already share a label. Never turn alternatives
  in different variants into simultaneous sites.
- The [preamp wrapper](physical_interface_examples.md#preamp-wrapper) and
  [DAC comparator](physical_interface_examples.md#dac-comparator) replace two of
  the three bulk passes. The third, the
  [folded hierarchy](../../blocks/fd_ota/fd_ota_top_to_bottom.stk), passes
  private subcells. Keep their local `pin` declarations. Export
  `port("inp", contact_set(input_c, "inp"))`, likewise `inn` from `input_c` and
  `vcm` from `cmfb_c`. Require exactly one resolved private pin for this form.
  Bind the two output wires and the existing supply and bias columns. Preserve
  the existing frame and rail arguments to `align_axes`.
- Audit procedural reads by object. The CDAC iterates placed unit pins and
  exports a complete run with `run = True`. The double tail uses an internal
  rail and a reflected wire. Keep those local operations. In the supply wrapper
  change the final loop over placed signal pins to one `forward("X." + net)` per
  signal. Its two locally joined supplies still use `export(net, track)`. Do not
  let a direct export of a child handle erase obligations.
- In the ADC, private subcells account for over half the inline declarations.
  The two bulk passes cover a private core and a row of drivers. The latch
  exposes six ground regions, including rail ends and columns. The assembly
  selects only some by layer and position. Give independently usable supports
  names, then review the policy with the designer. A parent choosing both
  columns does not prove that the child requires both. If it needs a specific
  subset and other sites are optional, the two proposed policies cannot express
  that. Block that conversion pending a real policy decision. Never approximate
  it with `any_of` or remove unused access to make tests pass.

### How often straps are pins

At `e00a221f4` I counted calls in tracked declarative Stick sources using the
method above. Of 116 outer straps in Ledare blocks, three export pins. The
[OTA](../../blocks/ota/ota.stk) and
[low-offset OTA](../../blocks/ota/ota_low_offset.stk) expose a bias connection.
The [double tail](../../blocks/double_tail/double_tail.stk) exposes a clock
strap in its plain variant. None of the 50 private straps in those files or the
37 outer and one private strap in the downstream ADC at `55beaf244` exports a
pin. Scripts have their own examples, including the
[double tail's supply](../../blocks/double_tail/double_tail.stk.star). Under
`ledare/` another 102 strap calls specify `pin`, including private and
deliberately invalid cases. Retain the
[existing variety of forms](../../ledare/layout/stick/expansion/fixtures/strap_pins.stk)
as migration tests.

I also inspected top-cell pin records in 63 Ledare layout targets and 37 ADC
targets using the ADC's pinned Ledare. Count each variant and PDK separately. Of
728 port occurrences, 67 had multiple records. No production Stick strap in the
expansions inspected required several disjoint arms as one site. Two other
declarations illustrate why counting records alone is insufficient.

- The DAC comparator's supply wire gives two separated extensions on both PDKs.
  On GF180 the ground extensions span x from −60.565 to −7.120 µm and 7.120 to
  60.565 µm. The middle belongs to XC. Preserve the two exports.
- The ADC tapered pump's four m3 records on one column overlap at three
  intermediate joins. Their union is a rectangle 1 µm wide. The fifth supply
  record is on m1. Keep all five records under two sites. The author chose the
  ends of the column's pin to control extracted resistance. Include a
  redistributable analogue in extraction and parent routing tests.

### Resolution rules

Use the existing reader, variant resolution and expansion stages. Extend
[the reader](../../ledare/layout/stick/frontend/read.rs) and its editor
together. The following signatures show argument shapes. Existing labels,
formula evaluation, locations and conditional declarations keep their current
rules.

```text
interface(*, ports, landmarks = {}, guarantees = [], requires_from_parent = [])
port(name, access, *, when = True) | port(name, *, sites, when = True)
forward(pin, *, when = True)
forward_group(instance, group, *, when = True)
edge_part(run, edge) | run_at_end(run, edge) | between_joins(run, first, last)
axis(mirror) | axis_of(instance, landmark)
site(pin, key) -> named site in a filter or access expression
site(pin) -> unnamed site in an access expression
connect(port, *, all_of | any_of | all_sites = True, when = True)
```

1. Check both dictionary literals before evaluating their values. Require
   nonempty identifier keys, unique within that dictionary. Reject unpacking.
   Resolve handles in the defining layout scope, including forward references.
   Permit labels on straps and whole-frame `mirror_y` declarations for this
   purpose. A reference counts as a use. A label neither changes the order of
   joins nor adds a symmetry. Keep references live through a track edit.
2. Remove inactive declarations first. Require exactly one active definition of
   each referenced label. Check each expanded port against the active circuit,
   resolve the declared sites and require exactly one policy form on every
   locally defined multi-site port. Allow `all_sites = True` on any such port.
   Whole forwards inherit their policy and reject a replacement. A single named
   site needs no policy. Reject empty dictionaries of sites.
3. Accept a run or piece, a singleton private subcell contact set, or a selected
   site on a locally connected child pin. Reject ambiguous sets, mismatched
   nets, ends the run does not reach and inactive joins. Check the union of
   selected metal after lowering. Keep the existing pin selection's effects on
   construction, pad sizing, shield checks and symmetry pairing. Route and copy
   the metal as today, including physical pins for passed ports.
4. Filter the row's contacts by public identity as described below. Keep the
   existing restrictions on layers, straps, joins and cut choices.
5. In scripts, collect `export` and forwarding calls in the current drawing.
   Accept a single unnamed export or one export per named site. Use `run` or
   `parts` in that call to describe a compound run. Reject a repeated name even
   where two calls would form a connected region. Let
   `interface(landmarks = ..., guarantees = ..., requires_from_parent = ...)`
   register the other sections once in the script, with ports supplied by those
   calls. Omit it only when those sections are empty. Validate the collected
   declarations as for Stick. A script's `.site()` returns the sole site or
   reports the available names. A named lookup is stable under every placement
   transform. A `terminal` with that site as its source has the entire region
   available. Multiple graph nodes for opposite continuations still refer to one
   site. Retain all backing records for obstruction checks and provenance.

A private layout subcell has no independent block contract. If it places a
schematic instance, trace that occurrence through the private scope to its
owning block. Private row copies do not discharge an obligation. Resolve
`forward("X.p")` at that boundary only if the intervening private rows pass the
complete pin through unchanged. Reject hidden or ambiguous occurrences. For a
local reroute check the actual attachment inside the private drawing. Keep the
same rule for procedural subcells.

### Selecting one region

Resolve access against the routing graph before consulting coordinates. Reuse
the [existing pin expansion](../../ledare/layout/stick/expansion/joins.rs). Each
access expression selects a particular terminal, continuous run or portion.
Preserve its contributions through lowering.

- A whole strap on one terminal exports the terminal's metal under the
  [current pad and ownership rules](../stick_format.md#edges-and-pins). A
  labelled diode strap exports all its selected pieces together, including bends
  and branches. Reject a bare handle only for disconnected or mixed-layer
  support under the region check below. Never require a name for an internal
  elbow.
- `edge_part` stops at the first join. `run_at_end` selects the entire straight
  run reaching that local edge. Stop where the run ends, including where a
  child's rail takes over. The DAC ground wire crosses an intermediate column on
  each side. Stopping at that column would lose part of the existing pin. Reject
  a missing or ambiguous end. Neither selector extends a route.
- `between_joins` preserves
  [today's endpoint and bracket rules](../stick_format.md#edges-and-pins) for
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
`outer` as endpoint references here. They add no join, via or cut choice. A
diagram must be able to identify the endpoints with its existing selections. Use
script handles when a construction needs individual anonymous contacts that
Stick cannot distinguish. Test a mirrored pair, a third arm making one selection
ambiguous, a missing arm and a strap with several stops in series.

After lowering, require all selected contributions on the declared net and one
layer. Form their exact union in block coordinates. Reject empty or degenerate
contributions. Connect two rectangles if their interiors overlap or they share
an edge of positive length. Require one connected component. Report separated
components and their contributing runs at the declaration. A corner touch, metal
on another layer or an unselected bridge cannot repair a gap. Check the region
against the finished metal. Reject intersecting site interiors on the same layer
of a pin. Distinct ends of one conductor may be separate sites.

For each placed block project the public sites into
[row contacts](../../ledare/layout/rows/native.rs) once, before filtering. Keep
the original pin records for labels, physical provenance and extraction. In the
pump test, check that selecting the column produces **one** contact in both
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
spelling on all other row kinds where pin filters already work. Refuse site
selectors there and on private subcell rows. A schematic device terminal has no
block layout interface.

1. At read time check the syntax and reject repetitions and a whole pin
   alongside one of its sites in a list. Format by pin and then by site name.
   Never treat list order as geometric order. Keep `only` and `without` mutually
   exclusive.
2. At schematic resolution validate row, half, instance, pin and parent net for
   every entry, including excluded ones. Keep all existing static errors that
   can be decided on whole pins. Defer tests that need a site's membership. In
   particular two joins naming the same pin need not overlap.
3. At placement look up each key in the selected variant's interface. A stale
   `without` key is an error too. Use the contacts of this row or half on this
   net as the universe. For a block instance a bare pin selects one contact per
   public site. A keyed selector takes exactly one of them. Take the union for
   `only` or its complement within that universe for `without`. Reject an empty
   result. Preserve the row's physical order. Neither backing records nor
   alternative landing positions add contacts. Leave the existing multiplicity
   of device and private subcell rows alone.
4. Check disjointness of the resulting contacts across joins of one wire or
   strap. Reject a whole pin beside one of its sites. Accept two distinct sites
   or an exclusion and its exact complement. Preserve the restriction on mixing
   positional `inner` or `outer` with filters, the image checks on `over` and
   the lowering's per-via symmetry checks. Do not infer reflected partners from
   names such as `left`. A routing subset does not change `connect`.
5. Carry the key beside the origin pin into cut choices. Suggest the least
   specific exact filter. If one choice covers the whole pin, keep the bare
   string. If only one site differs, name it and keep all other selected
   contacts. A suggestion must partition the **original filtered set**, never
   reintroducing a previously excluded pin. Do not generate a selector for an
   individual backing piece or a landing alternative.

Test a pin with two sites on a renamed net, a second pin tied to it, a mirrored
copy, a missing key on one PDK and a changed `without` remainder after adding a
third site. Round-trip suggestions through formatting and expansion. Check
`cuts` and `no_end_pads` on actual vias and verify the ordinary selector tests
still pass. The procedural equivalent is a lookup on a placed pin. It does not
need a second list filter.

### Aligning the comparator

The present [frame placer](../../ledare/layout/rows/native.rs) already knows how
to translate a self-mirrored subcell's horizontal axis. A row of schematic
instances cannot supply that axis today. Extend the existing alignment item with
a reference to a **placed** child axis. Keep the existing frame and rail items
and the connected alignment group restriction.

Start with horizontal axes known when the child finishes. Accept a resolved
whole-frame `mirror_y` without `within` or its procedural
`top_to_bottom(axis = ...)` equivalent. A script registers the axis from the
same resolved symmetry handle. Do not infer it from bounds or pairs of pins. An
exported axis can be local to one frame in a block with many frames. Transform
it from that frame into the finished block. Preserve orientation, twice the
offset in nm and the source. Never round to a track.

In the parent, resolve `axis_of` after row placement and before inter-frame
translation. Apply the full placement transform to the line. Require one
horizontal item per participating frame. A quarter turn can make an axis
vertical. Display it, but reject using it for vertical displacement. For
horizontal offsets `a` and `b` in doubled nm, translate the second frame by
`(a - b) / 2` nm. On a 5 nm grid, 205 and 195 align with a 5 nm shift. 205 and
200 cannot align. Report both instances, both values and the grid.

Feed that offset into the existing frame links, preserving their common
translation freedom and rechecking after placement. For scripts let the
corresponding row alignment entry take `axis_of` before `place_rows` solves. An
axis depending on the parent's future routing is unavailable at this stage.
Reject it at its declaration. Test offset child origins, reflection,
incompatible residues, disconnected alignment groups and a changed rail height.

## Checking a placement

Take a pump whose two sites already short together inside it. Give the parent
one branch from the upper site to a receiver and an isolated via on the lower.
The flat net is connected. The lower branch still fails. Now join the lower via
to the upper branch on parent metal. Both sites pass even though the two
branches share the rest of the route.

Define the claim narrowly. Each required site reaches at least one other
endpoint of this assembly's net without using the placed instance. The other
endpoint can be a load. This is deliberately weaker than reaching a designated
supply source or having independent paths.

### A check on finished shapes

1. Preserve the origin of metal, cuts, copied pins and finishing additions
   before merging shapes. Use the same conductor components and cut overlap
   tests as [finish](../../ledare/layout/finish/connectivity.rs). Check opens
   and shorts first. Keep occurrence identity even for identical cells.
2. For occurrence H remove **all** its conductors, including other ports aliased
   onto this net, descendants and copies of H's metal made solely for pin
   forwarding. Retain independently drawn parent metal, even where it overlaps
   H. A copied rectangle is never an independent conductor. Split a merged
   rectangle by provenance or use its contributing pieces.
3. Mark the remaining components that reach an actual parent device terminal, a
   different instance's exported pin on this net, or an independently drawn
   public support of the parent. Respect the sibling's exported access at entry.
   Treat a direct seam between two public pins as a join to the opposite
   endpoint. Include real parent connections inside private rows. Mere proximity
   to another instance or a pin label supplies no endpoint.
4. Intersect each site's transformed access with the external components. Check
   each event against the exact union. A via's required footprint on the site
   layer can span a subdivision but cannot span a notch. For same-layer joins
   require overlap of the correct width or a positive-length legal seam. A
   corner touch alone cannot count. A via owned entirely by H cannot count. For
   a parent cut landing directly on H, test the other conductor for
   reachability. Attribute one landing event to at most one site of this pin.
   Reject overlapping site interiors on one layer and an indivisible landing
   spanning two sites. Two distinct contacts from one strap are two events.
   Report the attachment location and the reached endpoint or the missing path.
5. Apply the child's policy to the resulting set. An ordinary connected pin
   needs one attachment or a forward. A pin deliberately left open in the parent
   schematic has no default attachment duty. Reject leaving an explicit policy
   open that way. A child's [`no_connect = True`](../schematic_format.md#ports)
   describes its internal schematic only. Preserve its physical obligations in a
   parent that connects it.

Use this removal test as the small-case oracle. For production, partition by net
and occurrence. Build the connected pieces of the parent's own routing once,
with incident endpoints indexed by occurrence and site. A sibling already counts
at entry. No traversal through sibling internals is needed. A component with
only endpoints of H and no independent parent endpoint cannot feed H. Keep two
distinct incident occurrence IDs per component for this existence test, plus
traceable contacts for diagnostics. Account for direct seams separately. Compare
to the oracle on repeated placements and tied pins. Avoid a whole-tree
connectivity pass per occurrence.

| Physical change | Sites credited | `all_of` | `any_of` |
| -- | -- | -- | -- |
| Upper arm to a receiver, lower open or just a stub | upper | Fail | Pass |
| One strap to a receiver with two actual landings | upper and lower | Pass | Pass |
| Isolated strap between the two sites, no other endpoint | none | Fail | Fail |
| Two stubs joined only via a third pin of the same instance | none | Fail | Fail |
| Two landings on a new strap exported as a parent pin | upper and lower | Pass | Pass |

A small graph experiment varied the two direct arms, a bridge between them,
reflection and declaration order (32 cases). Flooding from the external endpoint
after removing H gave the expected sets in every case. The bridge only helped if
at least one arm reached the endpoint. This tests the graph rule. Shape
attribution still needs fixtures in both drawing paths.

### What crosses the next boundary

Treat the unit of forwarding as a complete pin. Evaluate the policy once per
placement. Keep a forwarded pin's original site keys through any number of
wrappers. Preserve the policy even when local wiring also touches the pin. This
makes forwarding a strong, explicit choice by the wrapper author.

| Wrapper operation | Check in wrapper | What the next parent sees |
| -- | -- | -- |
| Whole forward, including after a rename | All sites preserved with their supports and accessible edges as declared by the wrapper | Same policy, new instance and port name |
| Whole forward plus a local join | Check the join. Give no partial credit across the boundary | Same full policy |
| Local joining followed by a new export | All child duties met locally | New support and its own policy |
| Forward with a site dropped or renamed | Reject, even if a copied pin still connects | No usable interface |
| Many sources collected into one bank port | Every source duty met locally. Check all selected pins present | Bank-authored names and explicit bank policy |
| Two separate forwards to one destination | Reject at expansion | Use an intentional bank or a local join |

Thus the array can meet the comparator and still forward the complete `XP.top`.
The schematic's edge rule applies to the exposed copy. Keep the
[existing DAC seam](../../blocks/dac_comparator/README.md) and its extraction
points. Do not copy the comparator input that terminates inside. A wrapper may
offer a new endpoint only on independently constructed routing. A second name
for a copied pin cannot make it a new endpoint.

A bank can reuse a child's site as physical support for a newly declared port
only after meeting the child's duties locally. A strap joining several children
can do so because each occurrence sees another occurrence. Evaluate that proof
without crediting any re-exported copy. Check every source against a direct
instance, its active physical interface and the destination net. Reject
duplicate sources, absent sites, internal destinations and overlapping exports.
`site("XR.vref")` requires an unnamed site. A child switching to named sites
requires an explicit selection. Keep the origin separately for inspection.
Renaming a bank site never changes what must be checked below it.

In a script, `export("vref", bit.port("vref").site("a"), site = "bit0_a")` names
the same reuse as the bank dictionary entry when `bit` is X0. Check the selected
site and every local duty just as in Stick. Use `forward` for a whole pin with
outstanding obligations. Never interpret a loop over raw pin records as a public
naming scheme.

Expanding the two bottom-plate groups at four and twelve bits in a small mapping
experiment produced 10 and 26 distinct destinations including both dummies,
identical to explicit enumeration. An extra calibration pin was ignored. Tying
the positive dummy to the first positive plate collided at `b0p`. The real tests
must exercise the schematic resolver and actual mirrored placements too.

## Routing to a site

The child establishes the net, layer, exact region and any declared edge
properties. It need not find a legal via to another layer. Keep the existing
[pin length rules](../../ledare/layout/routing/lowering/passes/graph_footprints.rs)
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
[choice of sets of differences](../../ledare/layout/routing/lowering/solve/constraints.rs)
when several options remain. Keep the frame and row offsets in the bounds. A
construction with no option is unavailable. Diagnose the instance, port, site,
layer and required dimensions if none of the requested constructions fit.

Constrain each required rectangular footprint at the same contact separately.
The current
[window](../../ledare/layout/routing/lowering/passes/graph_footprints.rs) uses
their bounding rectangle. That is exact on rectangular support. On a plus-shaped
site a horizontal and a vertical pad centred together can fit in different arms
while their enclosing rectangle covers four empty corners.

Where a [via choice](../../ledare/layout/routing/lowering/passes/via_rows.rs)
changes the footprint, use the selected construction to fix the pad edges
relative to the contact. Constrain those edges to fit one maximal rectangle.
This lets the solver choose a construction and a position together without
enumerating all pairs in the graph. Guard optional footprints by the choice that
introduces them. Keep ordinary single-window differences cheap. Test settling
and replay, mirrored choices and conflict explanations. Measure rectangle
counts, extra variables, solver work and memory on repeated rows. Do not
truncate a cover or fall back to a bounding box on budget exhaustion.

The other encoding tested below bounds the pad by the site's box and makes it
avoid every rectangle of missing metal inside that box. These exclusions apply
only to the landing footprint and have zero clearance. They would be incorrect
as obstacles to other routing. Prefer maximal rectangles initially because they
let us discard undersized options and explain fit directly.

### Solver experiment

At `35b72cc26` I redrew the [OTA](../../blocks/ota/ota.stk) with its default
parameters and the `bias fingers*2` size variant. The nominal m1 export is a
rectangle. The variant's four records form an inverted U. Its maximal rectangles
are the two legs and the full crossbar, with overlap at the elbows. The bounding
box centre is off the metal. The table gives dimensions in nm. The crossbar and
both legs have the same thickness.

| PDK | Nominal width × height | U width × height | Thickness | Bare via1 cut |
| -- | -- | -- | -- | -- |
| [GF180](../../pdks/gf180mcuD/gf180mcuD.txtpb) | 230 × 715 | 3270 × 715 | 230 | 260 |
| [Sky130](../../pdks/sky130A/sky130A.txtpb) | 140 × 675 | 2700 × 705 | 140 | 150 |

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
[GF180](../../pdks/gf180mcuD/gf180mcuD.txtpb) and 330 by 6800 nm on
[Sky130](../../pdks/sky130A/sky130A.txtpb). In both buffers the input uses two
vertically spaced via3 cuts. Subtracting X1's origin puts their midpoint at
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
[clock pin example](../../blocks/dac_comparator/README.md) actually needs notch
filling. Keep notch filling with the existing finishing rules. This is one
reason the simplified experiment cannot serve as a standalone landing checker.

### Other consumers of a site

- In
  [pad orientation and pin windows](../../ledare/layout/routing/lowering/passes/graph_footprints.rs)
  use region containment before committing to an orientation. Retain the
  existing via and obstacle checks. When
  [adding cuts](../../ledare/layout/routing/lowering/rules/cuts.rs) after
  solving, clip to the exact region and check the enclosure of each cut. Never
  count an existing child cut a second time. Independently check the
  [finished pads](../../ledare/layout/finish/relaxed_pads.rs) against the
  selected site. The region may be wider than its label only where the author
  exports the wider metal.
- For [row placement](../../ledare/layout/rows/instances.rs), use the middle of
  each site's bounds for ordering and `line_up`. Keep the existing midpoint
  alignment for `meet`, then check actual metal on the seam. A midpoint can lie
  in empty space. A rail continuation needs a straight run of the required width
  reaching the selected end. Spanning the cell in bounding coordinates alone
  cannot establish one.
- For `pins_at`, keep the check on the actual exported end at the specified
  edge. Never substitute the midpoint of the entire site's bounds for that end.
  Check a bent strap with an off-centre end.
- Compare exact transformed regions for symmetry, independent of subdivision.
  Reflect a U and test both an equivalent split crossbar and a missing leg. Use
  the same geometry for scripts and Stick.

## Data and build boundary

Use a versioned protobuf next to
[the cell format](../../ledare/layout/cell.proto). Keep three records with
different readers. The first is a public build product, the second is local to
drawing and checking, the third is for inspection and judgment.

| Record | Contents |
| -- | -- |
| Physical interface | Version, identity, outline, ordered landmarks, ordered ports and group membership, guarantees and requirements |
| Drawing bindings | Source spans and local handles, run-to-shape contributions, actual instance placements and their child bindings, forwarded copies and finishing provenance |
| Interface report | Declaration or occurrence, result, actual attachments and external endpoints, forwarded destination, diagnostics |

Store an axis by name, orientation and doubled coordinate. A port names a
schematic port and has either one unnamed site or an ordered list of uniquely
named sites. Each site records one layer, a nonempty union of rectangles in
integer nm and any accessible straight ends. Use a deterministic representation,
for example disjoint vertical slabs with merged y intervals, coalescing adjacent
slabs with identical intervals. Compare regions by coverage. Keep the
contributing pieces, pin indices and routing graph handles in drawing bindings.
A name is local to the port. Record an origin for forwarding and for selected
child sites used in new exports. Store it as a direct instance, port and site
key. Follow successive interfaces for the full breadcrumb. Retain the original
requirement's source for diagnostics. Keep identities independent of rectangle
order. Keep report evidence out of these records even when the two are emitted
by the same program.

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

### Action dependencies

1. The schematic resolves the module, instance connections and ordered groups.
   The Stick front end resolves formulas and local references. Load only the
   selected direct child cell/interface pairs at placement. Scripts receive the
   same pairs. The parent cannot inspect private child declarations.
2. Extend
   [`block_layout` and the existing cells provider](../../ledare/ledare.bzl)
   with a sibling `<name>_<pdk>_physical_interface.binpb` output. Freeze
   geometry, bind local exports and run the checks above. Publish the checked
   interface with the corresponding cells via `LedareCellsInfo`,
   `_BlockCellsInfo`, `_children_of` and the existing layout inputs. The PDK
   maps must have the same keys. Keep the existing GDS, validation and
   unfinished library gates. No extra sign-off dependency.
3. Produce the report even on a failed check. Use a separate validation action
   that consumes the report and candidate interface and publishes the usable
   interface only on success. A failed drawing can still lack geometry. A
   successful child with obligations open to its next parent is valid. Require
   local guarantees and the obligations on its own children to have passed or,
   for obligations, to be explicitly forwarded. An unchecked result blocks
   publication. Provide inspection targets for the unvalidated drawing and
   report. Never require the successful validation output to build them.
4. Bind target label, PDK and rule digest, circuit identity including parameter
   and group choices, top cell name and fingerprint, format and semantics
   version, and digest of resolved declarations and consumed child interfaces.
   Pass an expected identity alongside the pair from the producer. Validate
   against the actual library and selected child binding. A digest copied from
   the interface itself cannot detect swapping two policies on identical
   geometry. Use deterministic encoding and exclude paths to local machines.
   Source-only rewrites may change diagnostics without changing the contract.
5. The [in-process loader](../../ledare/layout/child_cells.py) currently looks
   up a generator and parameters. Carry the pair through that path and the
   modular path. Resolve by the declared field and target when available. If
   lookup yields several candidates require equal drawing **and** equal resolved
   public semantics, including forwarded obligations. Refuse an ambiguous match
   with the competing labels. Keep placements distinct. A manual caller must
   supply the pair from the child's build or draw and check the child first.

Test one policy-only change with identical cells. The parent's integration
result and interface must update. A parent-only wire edit must reuse both child
outputs. Test swapped contracts, a stale descriptor, changed group order,
distinct child variants with identical drawings, overrides, external aliases and
an empty PDK map. Verify the action graph has no edge from the router to a
child's matching judgment, bench or simulation.

### Drawing a boundary

Use the interface as the stable selection model. A selection is an occurrence
path, a resource kind and its public key. Map it to the originating declaration,
to its sites or group members and to attachment events. Draw warnings on
collapsed groups. Restore selection on return from a child by this key. Keep
selection of a landmark separate from selection of a pin of the same name.

In [the row scene](../../ledare/view/layout/scene/rows.rs) replace the empty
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
