<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Ordered schematic port groups

Status: implemented across four stacked pull requests, each reviewed by Opus
xhigh:

- **#544 (step 1):** circuit proto `Port.group`, Rust/Python validation parity
  and ordered lookup, `.schi` and `.schi.star` `port_group(...)`, `schi_fmt`
  canonical printing, and Python `Block.port_group`/`port_groups`.
- **#546 (step 2):** shared direct-instance resolution, `ChildValue.port_group`,
  Stick `Facts` and procedural layout `port_group(...)` /
  `instance(...).port_group(...)`, `net_problem` group hint, extraction
  preservation, and `cdac` + `dac_comparator` migrations.
- **#548 (step 3):** `sources_for(...)` call-level source binding across
  `.bench`, `.look`, and `altered(...)`, lowering to ordered source lists, and
  `cdac`, `mirror_bank`, and `current_dac` migrations.
- **step 4 (this PR):** **Ports** tabs in the schematic viewer (**Intents**
  retained as default) and layout viewer, `bench_view` group correspondence,
  language guides, and recorded decisions in `docs/internal/decisions/`.

The text below is the proposal as approved; the decisions recorded in
[schematics.md](../../internal/decisions/schematics.md),
[routing.md](../../internal/decisions/routing.md), and
[specs.md](../../internal/decisions/specs.md) state what was built.

A block can publish an ordered collection of related ports even if it has no
layout. Every member keeps its own pin, net and electrical meaning.

## A group belongs to the block that knows what it means

The [CDAC](../../../blocks/cdac/cdac.schi.star) knows which ports drive its
bottom plates and what their order means. Today its
[parent](../../../blocks/dac_comparator/dac_comparator.schi.star) reconstructs
that list by excluding `top` and `vss`. Add a calibration input and the parent
would include it on both halves. The [bench](../../../blocks/cdac/cdac.bench)
separately lists six sources. Swap two in the measurement call and the list
still has six valid sources.

Give that collection a name at its declaration. In the array's `.schi.star` the
existing `bits` runs from the least significant bit upwards.

```python
ports([
    out("top"),
    port_group("bottom_plates", [inp("b" + bit) for bit in bits] + [inp("bd")]),
    ground("vss", no_connect = True),
])
```

For five bits the group contains `b0`, `b1`, `b2`, `b3`, `b4`, `bd`, in that
order. The last member drives a dummy. Only the block and its consumers need to
understand that convention. The framework promises membership and order.

Use the same word in a [drawn schematic](../../schematic_format.md#ports). Here
is the [mirror bank](../../../blocks/mirror_bank/mirror_bank.schi) with its
output flags in their existing positions.

```python
ports = [
    bias("ibias", at = (8, 4)),
    port_group("outputs", [
        out("outa", at = (16, 4)),
        out("outb", at = (24, 4)),
        out("outc", at = (32, 4)),
        out("outd", at = (40, 4)),
    ]),
    ground("vss"),
],
```

The [current DAC](../../../blocks/current_dac/current_dac.schi.star) gives a
third case. Its controls are interleaved, `a, an, b, bn, c, cn`. A group
`controls` can express that exact order. Grouping all positive controls together
and all negative ones together would change the pin order. Keep the existing
order. A later need for overlapping selections should be addressed separately.

### Declaration rules

- A group has a unique identifier within the module and contains a nonempty list
  of ordinary port declarations. A one-member group is valid, including at the
  smallest variant. A script can omit a group with no members. Asking for an
  absent group fails and lists the available groups.
- Expand in place. The flat list is still the
  [SPICE pin order](../../../ledare/circuit/circuit.proto). Each port belongs to
  at most one group. Reject nesting, repeated group declarations even if
  adjacent, and duplicate ports across the whole list. Report the conflicting
  source locations. Preserve member locations through parsing, formatting,
  script evaluation and validation.
- A group names no electrical object. Only group selectors accept its name.
  Preserve the [reference grammar](../../concepts.md#names-inside-a-block).
  `XP.b0` is a pin. No implicit bus, alias, shared net, direction, symmetry,
  matching or layout constraint follows from membership.
- Keep the existing rules for each member, including `at`, `edge`, `no_connect`,
  complement and symbol coverage. A script must pass each constructed group to
  `ports` once. Creating a group and discarding it must still produce an unused
  declaration error.

## One declaration, several uses

### Parent schematic

Extend the [child view](../../../ledare/schematic/procedural/values.rs) with
`port_group(name)`. Return the same kind of port records as `.ports`, in
declaration order. Keep `.ports` flat. The parent can expose groups of its own
under different names. For the DAC comparator, replace the exclusion list and
the two comprehensions in its port list as follows.

```python
array = child("dac")
plates = [port.name for port in array.port_group("bottom_plates")]

ports([
    inp("topp", edge = "bottom"),
    inp("topn", edge = "bottom"),
    port_group("positive", [inp(b + "p", edge = "bottom") for b in plates]),
    port_group("negative", [inp(b + "n", edge = "bottom") for b in plates]),
    # Existing clocks, outputs and supplies follow.
    ...
])
```

Keep the existing instance connections and use `plates` for their construction
and the symbol. A new calibration port now needs its own explicit connection.
The existing missing-pin check must catch an unconnected addition. A parent may
choose to interleave, regroup or keep private the ports it connects. Never infer
its public groups from a child.

### Layout

Expose the same ordered records to a procedural layout for its own module and
its direct instances. On an instance keep the original pin and the connected
parent net separately. For example, `XP.b0` maps to `b0p`. If two pins map to
the same parent net they both remain in the group. A placement may change where
the pins stand, never their identities or group order.

Use the CDAC's procedural layout to check that the set of collected bottom plate
nets equals the declared group. Its
[column loop](../../../blocks/cdac/cdac.stk.star) sorts routed nets. Keep that
deliberate placement order. At eleven bits `b10` follows `b9` in the group, even
though a string sort puts it before `b2`. Exercise this distinction with a small
synthetic port list.

Give Stick's schematic facts the same lookup. A group can span several nets.
Passing one to a single-net operation such as `contacts(row, net)` must fail.
The separate
[physical interface proposal](https://github.com/ledare-eda/ledare/pull/537)
would use this lookup for `forward_group`, expanding one forward per pin. This
project needs no repetition syntax or physical site vocabulary.

### Bench and spec

The [CDAC measurement](../../../blocks/cdac/measurements/capacitor_weights.py)
uses source currents in role order to compute bit weights. A group can check the
correspondence without requiring the measurement algorithm to know about this
block's naming convention. Try this expression for a repeated
[Source role](../../bench_format.md).

```python
plates = sources_for(
    "bottom_plates",
    ["VB0", "VB1", "VB2", "VB3", "VB4", "VBD"],
    terminal = "p",
)
```

Resolve against the DUT of this call's fixture. Check length, distinct sources,
and, for each position, that the selected source terminal shares the fixture net
of the corresponding DUT pin. Use resolved fixture connections so renamed nets
work. Do this before simulation. For swapped entries say, for example,
`bottom_plates member b0 expects a source on DUT.b0, but VB1.p is on b1`.
Include the call location. An absent group, wrong terminal or disconnected
member must also fail.

The [mirror bank](../../../blocks/mirror_bank/mirror_bank.bench) uses the other
end of a voltage source. Its three measurements all take the same ammeters. Each
negative terminal touches one output. The positive terminals share `vo`.

```python
ammeters = sources_for("outputs", ["AA", "AB", "AC", "AD"], terminal = "n")
```

The [current DAC](../../../blocks/current_dac/current_dac.bench) shows the
limit. Its four control lists follow the schematic order, but `VA.p` drives
`drivea`, and `RDRIVEA` stands between that net and `DUT.a`. Keep the explicit
lists there. A path through an arbitrary circuit says too little about which
source drives a pin.

Require distinct DUT nets for this operation. Tied pins remain valid group
members elsewhere. Existing explicit source lists remain available for shared
excitation. The CDAC measurement still checks AC values and the top plate. No
group can establish the intended electrical experiment by itself.

The [bench schema](../../../ledare/spec/format/schema.rs) currently carries DUT
port names. Supply its group membership from the same elaborated module. Check
the binding wherever fixture connections are resolved, including each variant.
Lower a successful binding to today's ordered list of source roles. Preserve the
authored association for inspection. This keeps the
[measurement API](../../../ledare/spec/measurements/measurement_type.py),
simulation requests and spec result shapes independent of the grouping syntax. A
fixed five-bit fixture still needs explicit wiring for all five bits and the
dummy. Adding a bit must fail the stale fixture.

A spec that already reads measured weights keeps its existing expressions. Add
no automatic reductions over groups and no assumption that a result vector
follows port order. A spec operation should consume a group only when it can
state that correspondence.

### Inspection and errors

A group selection should answer two questions. Which pins belong together? What
does each connect to here?

- In the schematic viewer, list groups and ungrouped ports in declaration order.
  Expanding `bottom_plates` reveals its six members. Selecting it highlights
  their existing pins without moving flags or changing a custom symbol. On XP
  show `b0 → b0p`, and on XN show `b0 → b0n`.
- In the layout viewer, highlight available pin shapes by member, retaining all
  shapes of a split pin. Show missing geometry in the list. Mirroring swaps
  physical sides while the member list stays put. Leave geometry-only views
  usable when there is no circuit data.
- In the bench view, show the checked correspondence, e.g.
  `b0 → DUT.b0 → VB0.p`. The expanded list and diagnostics use real pin
  references. A collapsed group keeps the count and indicates any member errors.
  A net shared by two pins must not erase either occurrence.
- In reports retain the existing item keys. Add group context to a diagnostic
  issued by a group operation. An ordinary failure on one pin still names it
  directly. Clicking a member should lead to that member's declaration.

## Representation and delivery

Store the optional group name once per member on
[`Port`](../../../ledare/circuit/circuit.proto), with empty meaning ungrouped.
Build ordered group lookups from the existing flat port list. Validate that each
group occupies one contiguous run even for direct circuit inputs. Reject
duplicate declarations before flattening, since two adjacent groups with the
same name would otherwise be indistinguishable. A second table of member names
would have to be kept in sync. A separate layout file would leave schematic-only
parents without the information.

Include membership in [circuit identity](../../../ledare/circuit/canonical.rs).
A parent's script can change its circuit when a child's group changes even with
the same flat pins. Ungrouped circuits must keep their bytes and hashes.
Adopting groups can change generated module names and dependent caches. Compare
connectivity, SPICE pin order, drawing geometry and measured values after
accounting for those name changes. Preserve membership when an extracted module
represents the same interface. Require no change to external SPICE pin syntax.

Deliver and review in this order.

1. **Circuit and authors.** Add the field, validation, ordered lookup and both
   schematic forms, including formatters and error locations. Construct
   equivalent drawn and scripted examples. Check canonicalization across Rust
   and Python, unused declarations, an empty group, a one-member variant,
   nesting, duplicate names, split runs and old circuit fixtures.
2. **Hierarchy and layout.** Carry the lookup through generated blocks, child
   script values, variant and sweep targets, layout facts and extraction.
   Migrate the CDAC and DAC comparator together. Exercise two bit counts on both
   PDKs, a new unrelated input, mirroring, tied pins and a change to group
   membership alone. Require a rebuild of affected consumers. Keep existing
   geometry for both PDKs.
3. **Fixture bindings.** Check the proposed source association on the existing
   CDAC and mirror bank benches. Reject the current DAC control lists under this
   check while accepting their existing explicit form. Swap two sources, rename
   a fixture net, omit the dummy and try a stale variant. Compare the valid
   binding with the original roles and results before and after layout. Keep
   these tests independent of physical interfaces.
4. **Review and adoption.** Exercise group selection and navigation in all three
   viewers, including an ungrouped block. Check a drawn mirror bank and the
   interleaved current DAC. Update language guides and decisions, audit other
   consumers that classify ports by exclusion, and run the full build, tests,
   lint, formatting and affected manual goldens.

### Decision for review

Should the bench check belong to the fixture or to each measurement call? Start
with the call. A fixture knows the wiring but only the call states which ordered
list a measurement will read. A fixture-level declaration alone would still
allow the call to swap two ammeters. If repeated lists become common, consider
binding the checked list once for reuse within the same fixture.
