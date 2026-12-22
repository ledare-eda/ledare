<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Physical interfaces for hierarchical layouts

Status: implemented on 2026-12-22 (proposed in #537, building on ordered
schematic port groups in #543 / #544 / #546 / #548 / #552). The text below is
the proposal as approved, so "today" describes `main` before the work. The
decisions recorded in
[decisions/layout_library.md](../../internal/decisions/layout_library.md) and
[decisions/routing.md](../../internal/decisions/routing.md) and the public
guides ([stick_format.md](../../stick_format.md),
[procedural_layouts.md](../../procedural_layouts.md),
[layout.md](../../layout.md), and
[writing_a_block.md](../../writing_a_block.md)) state what was built:

- **Bound-line positioning solver and independent verification:** #557.
- **Physical interface schema, canonical regions, child bindings, and Bazel
  boundary:** #558.
- **Pre-union `DrawingBindings` provenance and subcell flattening:** #562.
- **Stick and procedural `interface(...)` authoring, unions, line operations,
  and site filters:** #565.
- **Private subcell interfaces, whole-pin forwarding, and exact-site
  forwarding:** #572.
- **Continuable child rails, straight-path tracing, and two-end anchors:** #574.
- **Mating offers, checked abutment gating, facing-end `meet`, and `line_at`
  verification:** #576.
- **External wiring graph, `connect` coverage, `no_connect`, private-site, and
  witness checks:** #578 and #584.
- **Corpus migration across blocks, framework tests, and layout fixtures:**
  #582, #583, and #586.
- **Exact nonrectangular access-site routing, escape lanes, cut clipping, and
  symmetry:** #587.
- **Interactive layout viewer Interface mode, placed child boundaries, and
  refreshed README screenshots:** #588 and #589.
- **Retirement of `EdgePin`, `pins_at`, schematic `Port.edge`, legacy layout
  syntax (`pin = ...`, `pass_through`, `align_axes`, imperative `export`,
  standalone `abut`), `checked_interface`, and non-checked fallbacks:** #590 and
  #602.

Unchecked projections remain only for `ExternalGds` (which publication and child
validation unconditionally refuse). Syntax renames such as `expose(port(...))`
and `reaches(port_group(...))` are intentionally deferred to the separate
[explicit references proposal](../explicit_references.md).

Review the [complete layout examples](physical_interface_examples.md) alongside
the six design cases. The [implementation study](physical_interface_checks.md)
gives the attachment algorithm, the routing constraints, measurements on both
PDKs, the data flow and the migration audit. These are parts of one proposal.
The main decisions are which physical names to publish, what counts as feeding
them and which decisions belong to the parent route.

Open [the interactive study](physical_interface.html) locally. Select `topp` and
follow it from Interface to Logical to Proportional. Inspect XC's input position
ticks, mating ends and supply arrows. Go back and offset the array. In the
four-stage comparator trace the signal landmark from the switch to the preamp's
output midpoint. Remove the upper feed and compare allowing either site with
making only the lower one optional. Which hookup still works? The HTML is
self-contained and uses selected ports and illustrative faults. It runs no
layout checks.

## Reading a block's interface

Start with [the inverter](../../../blocks/inverter/inverter.stk). Its author
already sizes the pin columns for the pads of vias that **another block** will
draw. Its [buffer](../../../blocks/buffer/buffer.stk) places two inverters and
joins their pins from m4. The inverter checks that its exported columns exist on
the right nets, that its signal pins reach the top and that it can abut its
neighbours. The buffer checks whether its m4 route fits both instances. Keep the
buffer as a test of that use of the inverter.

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
            reaches("a", to = "top"),
            reaches("y", to = "top"),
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

Read the child's interface as the author of its parent.

| Section | Question | Checked where |
| -- | -- | -- |
| `landmarks` | What can I align to? | Resolve in the child and transform on placement |
| `ports` | Where can I connect? | Check correspondence and physical support in the child, then actual attachments in the assembly |
| `guarantees` | What can I rely on? | On the child alone |
| `requires_from_parent` | What must I do? | Check each placement under every hookup the assembly permits |

A **line** has an orientation and a position. A **landmark** is a geometric
reference published under a name. Start with horizontal and vertical lines. The
[four-stage comparator](#5-comparator-with-a-charge-pump) uses one from each
child. A line gives no electrical access. The same conductor can provide a
port's access and a landmark, independently.

| Expression | Result |
| -- | -- |
| `axis(halves)` | The checked axis of a whole-frame mirror |
| `midline(a)` | A straight conductor's centreline |
| `midline(a, b)` | The line halfway between two parallel centrelines |
| `landmark("signal")` | This drawing's published line named `signal` |
| `landmark_of("XA", "signal")` | XA's published line, transformed into this drawing |
| `line_at(line, x = ...)` or `line_at(line, y = ...)` | Fix a line in this drawing |
| `align_lines(a, b, ...)` | Align horizontal lines in different frames during placement |

A string alone never stands for a line. Keep the existing circuit names, pin
filters and net arguments in these examples. Changes to reference syntax across
the authored languages are a separate project.

A complete block layout declares its interface once. Only `ports` is mandatory.
The interface can come first because Stick already knows a thing above its
label. A layoutless block has no physical interface. Each
[private subcell](#private-subcells) declares the same physical access for the
nets crossing its cut. Only blocks impose wiring requirements on their parents.
Schematic ports keep their logical roles and groups. Their
[edge promises](#promising-access-at-an-edge) move into `guarantees`.

In procedural Stick, `layout()` and each private subcell function **return one
interface** after placing and wiring their rows. Helpers can construct parts of
it. Only the returned declarations publish access. See the
[complete supply wrapper](physical_interface_examples.md#procedural-supply-wrapper).
Use each constructed declaration exactly once. When a guarantee is conditional,
construct it inside the branch that adds it. A helper can return a declaration
for its caller to use. Ordinary line expressions can be reused.

### Why only two dictionaries?

The keys in `landmarks` and `sites` **introduce** local names. Stick requires
literal dictionaries for both, with the same duplicate checks and source order.
Scripts can compute either mapping. `align_lines` relates existing lines. Its
positional arguments can include several references of the same kind.

A dictionary for the whole `ports` section would work for an inverter and even a
simple wrapper. Here is the alternative I would decline.

```python
ports = {
    "a": a_pin,
    "vdd": forward("X.vdd"),
    "topp": forward("XP.top"),
}
```

The schematic already defines each destination. Here `"topp"` would assert a
mapping the instance already supplies. More importantly,
`forward_group("XP", "bottom_plates")` produces several destinations. Which
single key should precede it? The parent may have no group for those ports, or
split them among several groups. A separate list of bulk forwards would split
the answer to “where can I connect?” across two sections.

Keep one list of **declarations**, then expand to a map keyed by schematic port,
in schematic order for display. Check each insertion before a later one could
overwrite it. A collision between a group member and an explicit export names
the destination and both sources, regardless of declaration order.

### One pin can have several connection sites

The [naming rules](../../concepts.md#names-inside-a-block) stay as they are. A
block declares a **port**. An instance of that block has a **pin** of that name.
A **connection site** is a place on that pin the parent can address separately.
Each site offers **one contiguous region of conductor on one layer**. A join
requests one contact per selected site. An **attachment** is the physical
connection the parent actually makes there. A site may receive several
attachments. A join request alone proves none.

For example, the charge pump declares `busy` once. Its parent sees one pin
`XC.busy`. It can route to the two sites independently.

```python
contacts(pump, "busy", only = [site("XC.busy", "upper")])
contacts(pump, "busy", only = [site("XC.busy", "lower")])
```

- Keep the circuit reference and the site in separate fields in the API, build
  products, diagnostics and viewer. A report might say
  `X1/XC.busy: missing attachment at site lower`. Only `X1/XC.busy` is the
  reference. The [reference grammar](../../../ledare/circuit/references.rs)
  reserves the dot for a device terminal or instance pin and rejects a second
  dot. Brackets already occur in net names.
- A site name is an identifier local to a port, stable under rotation,
  reflection, reordering and local wire renames. Resolve it on the instance pin
  before mapping that pin to a parent net. Two pins tied together still have
  distinct sites. A parent can select only the sites the direct child exports.
  Keep a forwarded site's origin for diagnostics.
- The [row's numbered pins](../../layout.md), such as `stages.X1.a.0`, are local
  layout handles. Their order supplies no public identity. A procedural
  `terminal` is a routing graph node. A single site may need two such nodes to
  continue a rail in opposite directions. Keep the solver's existing
  construction choices (`Site`) independent of these public connection sites.
- Leave `v("DUT/XC.busy")` and the
  [mean over the pin's points](../../bench_format.md#a-terminals-or-a-pins-voltage)
  unchanged. Naming or regrouping access to unchanged pin shapes must neither
  move nor reweight extraction points. Measuring a voltage at one site would
  require separate semantics.

### Selecting a site on a row

Build on [per-pin selection](https://github.com/ledare-eda/ledare/pull/535).
Keep the row and parent net. A bare pin selects all its non-optional sites. A
`site` selects one named site. Both forms work in `contacts` and `contact_set`.
This extends Stick to selections
[previously left to scripts](../../internal/decisions/routing.md#stick-diagrams).
Assume both sites below are non-optional.

```python
wire(
    "vdd",
    contacts(stages, "vdd", without = [site("X3.vdd", "left")]),
    contacts(stages, "vdd", only = [site("X3.vdd", "left")], cuts = "one"),
    layer = "m4",
)
```

If X3 offers `left` and `right`, the first join still takes `right` as well as
the other instances. Writing `without = ["X3.vdd"]` instead would remove
**both** sites. This difference is visible to the attachment check. Use
`contact_set(stages, "vdd", only = [site("X3.vdd", "left")])` to position a
column over the same selection.

The string `"X3.vdd"` still identifies the schematic pin even if the instance
connects to a parent net called `avdd`. Only the net argument would change. The
child layout determines which site keys exist on this variant. Neither the
circuit grammar nor a schematic-only reader has to know them. The
[filter rules](physical_interface_checks.md#resolving-pin-and-site-filters)
cover disjoint joins, mirrored rows and suggestions for cut choices.

To select by name **across a row**, use `only_sites` or `without_sites`. Both
also work in `contact_set`. A row of identical cells can take two tracks without
listing every instance.

```python
wire("vdd", contacts(stages, "vdd", only_sites = ["upper"]), layer = "m4")
wire("vdd", contacts(stages, "vdd", only_sites = ["lower"]), layer = "m4")
```

Every participating pin must have each requested key. If X3 has no `upper`,
report X3 and its available sites. For a heterogeneous row use pin selections
instead. Choose at most one filter. Strings in `only` and `without` always name
pins. Strings in `only_sites` and `without_sites` always name sites.

### Private subcells

A [subcell](../../stick_format.md#subcells) partitions the drawing of one
circuit. Its immediate caller needs to know where it can make a connection, just
as a block placing a child does. Use the same `interface`, `ports`, `landmarks`
and `guarantees` in both places. The circuit determines the block ports. The
existing cut determines the private ports, exactly the nets crossing the cut in
that variant, including internal nets. A private port adds no schematic name.
Use `optional_sites` here too. A private layout can add access to a ground rail
without adding a contact to every wire taking the columns. At least one site on
each port must remain in the default selection. Only a block authors
`requires_from_parent` and determines whether a pin can be left open.

For example, the ADC preamp's private core exposes `busy` on a column at the
bottom and a wire at the side. Give the wire the local label `busy_side`. These
are fragments of the two interfaces.

```python
# Inside core().
port("busy", sites = {
    "bottom": edge_part(busy_c, "bottom"),
    "side": edge_part(busy_side, "right"),
})

# In the enclosing preamp, with kc := cells(core()).
port("busy", sites = {
    "bottom": contact_set(kc, "busy", only_sites = ["bottom"]),
    "side": contact_set(kc, "busy", only_sites = ["side"]),
})
```

Only the preamp owes a policy for these two sites. For example, declare
`connect("busy", any_of = ["bottom", "side"])` if either feed suffices. The next
layout can take `site("XA.busy", "side")` without testing for m2 or looking
inside `core`. The two dictionaries can use different names.

A `contact_set` used for an export must resolve to one site. Use separate
entries or an explicit `union` of individually selected contributions for
several sites. See the
[nested tiles](physical_interface_examples.md#nested-private-tiles).

**Moving a placement behind a private cut should preserve its interface.**
Suppose the block places XD and forwards its supply and bottom plates. Move XD
into `core()`. Use these same entries inside `core()` and at the block boundary.

```python
ports = [
    forward("XD.vss"),
    forward_group("XD", "bottom_plates"),
    # Other ports crossing this boundary.
]
```

XD is still a direct schematic instance. Neither its name nor the variable
number of bottom plates depends on how the drawing is partitioned. Each
destination must cross the private cut there and be a schematic port when
exported by the block. The two lists can differ where the block routes a member
internally.

If XD offers two required columns and an optional `rail`, then
`contacts(kc, "vss")` takes just the columns. The optional site is still
available through `contacts(kc, "vss", only_sites = ["rail"])`. Adding another
optional site changes neither request. A private forward carries the original
obligations through the cut. Only actual connections can discharge them.
Re-establish any geometric guarantee needed at a new boundary.

**Address geometry at the nearest boundary.** Outside `core()`, select its sites
with `contact_set(kc, ...)` and its landmarks with `landmark_of(kc, ...)`.
Neither `site("XD.vss", "rail")` nor `landmark_of("XD", "signal")` can reach
inside. A whole forward can follow XD through a private drawing only if every
intervening interface forwards the same pin. Check group forwards one member at
a time. Wiring a forwarded site locally leaves this chain intact.

**A new port ends the chain.** Suppose `core()` exposes XD's two ground columns
and a bias generator's ground separately on one crossing net.

```python
# In core()
port("vss", sites = {
    "dac_left": site("XD.vss", "left"),
    "dac_right": site("XD.vss", "right"),
    "bias": site("XB.vss"),
})
```

The enclosing block can still join the bias feed to the left column outside the
core and publish both columns. This fragment assumes both feeds are required.

```python
# In the enclosing block, with kc := cells(core())
interface = interface(
    ports = [
        port("vss", sites = {
            "left": contact_set(kc, "vss", only_sites = ["dac_left"]),
            "right": contact_set(kc, "vss", only_sites = ["dac_right"]),
        }),
    ],
    requires_from_parent = [connect("vss", all_sites = True)],
)
```

Reject `forward("XD.vss")` here even if the columns are exact copies. The
private port defines its own keys and bulk selection. The caller can depend on
that interface without depending on which internal pieces implement it. There is
no requirement to add a strap inside the core. Keep the original XD and XB
obligations for the owning block's wiring check, including when the private port
marks a column optional.

### When to name a site

Name each place that a parent must be able to select separately. A gap or a
change of layer always separates sites. A column with three legal landing
windows can still be one site. Landing windows depend on the via the parent
wants to use. They do not give the column three names or require three feeds.

```python
# Three alternative declarations of the same port.
port("vdd", edge_part(vdd_column, "top"))

port("vdd", sites = {
    "left": vdd_left,
    "right": vdd_right,
})

port("vdd", sites = {
    "upper": edge_part(vdd_column, "top"),
    "lower": edge_part(vdd_column, "bottom"),
})
```

The second positional argument of `port` and every value in `sites` accept the
same access expression. Use a whole column, wire, rail or strap, or select a
portion. Combine these with child sites using
[`union`](#one-rail-through-a-wrapper). `edge_part` runs from the edge to the
nearest join. `between_joins(run, a, b)` preserves today's two-join selection.
The run still declares `to`. In the third example a parent can be required to
feed both ends of a continuous conductor. This requires disjoint end regions. On
a column with no joins both selections take the whole column. With one join the
ends can overlap at its pad. In either case reject overlapping sites and show
their common metal. Use the whole column as one site if either end will do.

Use either one positional region (an unnamed site) or a nonempty dictionary of
named sites. In Stick require a literal dictionary with string literals as keys.
Reject duplicate keys at the second occurrence before constructing the mapping,
as [Stick does for turns](../../../ledare/layout/stick/frontend/read.rs). Keep
declaration order for editing and source locations for each key and value. Order
assigns no priority, geometry or identity. Scripts can build dictionaries
dynamically and return the same `port` values.

**The author chooses the sites.** One access expression selects all the pieces
contributing to one site. Their union must have positive area and be connected
through overlap or shared edges of positive length. A corner alone does not
connect two pieces. Preserve notches and holes. Never follow unselected metal to
bridge a gap. On one layer the interiors of distinct sites must be disjoint.

Consider [the OTA](../../../blocks/ota/ota.stk). Give the bias strap a label and
use the same declaration for every finger count.

```python
layout(
    interface = interface(
        ports = [port("ibias", bias_link), ...],
    ),
    frames = [
        frame(
            ...,
            straps = [
                bias_link := strap("ibias", contacts(bias, "ibias"), gate(bias, "ibias")),
            ],
        ),
    ],
)
```

With the nominal parameters the export is a rectangle. Doubling the bias fingers
gives four overlapping rectangles forming an inverted U on both PDKs. The parent
still requests one contact with `contacts(stages, "ibias")` for a row containing
just this instance on that net. A same-layer join may target either leg or the
crossbar wherever it fits. Even the bare via1 cut is wider than the metal on
both PDKs, so requesting an m2 landing directly on this site would fail. Neither
the child author nor the parent has to name a piece of the diode connection.
Keep the original pin records for labels and extraction. Their subdivision must
never multiply the requested contacts.

The ADC's tapered charge pump selects the part of its supply column between two
tracks. Intermediate joins divide it into four overlapping m3 pin records. A
separate rail ends on m1. Here the designer chooses to require both feeds.

```python
interface(
    ports = [
        port("vdd", sites = {
            "stacks": between_joins(vdd_a, t_vdd, b_vdd),
            "axis": edge_part(vdd_c, "left"),
        }),
        ...
    ],
    requires_from_parent = [connect("vdd", all_of = ["stacks", "axis"])],
)
```

Selecting the whole pin requests two contacts, one on the entire m3 run and one
on m1. Selecting just `stacks` requests one, even across a subdivision. For a
strap with **disconnected** arms, name each exported arm separately. See the
[selection rules](physical_interface_checks.md#selecting-one-region).

### What must the parent connect?

**Wire the net as though the sites were separate terminals.** The parent can use
the whole of one site as a conductor. It cannot rely on the child's internal
short between distinct sites. Make the same distinction at every instance on the
net, including siblings.

For the two-column supply choose one of these requirements in
`requires_from_parent`.

```python
connect("vdd", all_of = ["left", "right"])
connect("vdd", any_of = ["left", "right"])
```

With `all_of`, bring both columns onto the same external network. One strap with
two landings works. With `any_of`, bring at least one onto that network. Using
both also works. Imagine two instances with their left columns fed and their
right columns wired only to each other. LVS can pass through the internal
shorts. Under `all_of` the right branch fails at both instances. Each right
column reaches a sibling but neither reaches the feed.

The [Miller OTA](../../../blocks/miller_ota/README.md) illustrates when to keep
one site. Its output serves a feedback capacitor above and an array below.
Expose the [GF180 output column](../../../blocks/miller_ota/miller_ota.stk) as
one site. The parent can attach at both ends and use the column to carry the
signal. Splitting it into two sites and requiring both would demand a path
around the amplifier.

**Repeat `connect` when several requirements apply to the same port.** For a
bank with a choice of two feeds per bit, write one line per bit.

```python
requires_from_parent = [
    connect("vref", any_of = ["bit0_a", "bit0_b"]),
    connect("vref", any_of = ["bit1_a", "bit1_b"]),
]
```

Every active line must hold. Feeding only `bit0_a` fails the second line.
Putting all four names in one `any_of` would let a single feed satisfy the
entire bank. A site named in two choices can satisfy both. Use disjoint lists
when each choice needs a separate feed. To require every feed including future
additions, write `connect("vref", all_sites = True)` alone.

### Extra access and unused pins

A latch might need both ground columns fed while offering two convenient rail
ends for abutment. Mark the extra access on the port itself.

```python
interface(
    ports = [
        port("vss", sites = {
            "col_l": left_column,
            "col_r": right_column,
            "rail_l": left_rail_end,
            "rail_r": right_rail_end,
        }, optional_sites = ["rail_l", "rail_r"]),
        ...
    ],
    requires_from_parent = [
        connect("vss", all_of = ["col_l", "col_r"]),
    ],
)
```

The parent can use a rail end in addition to the columns. Feeding that end alone
cannot replace either column. Compare an `any_of` pair, where either member can
fulfil the requirement. Marking a site optional says nothing about whether the
parent may leave the whole pin open.

Adding optional access should leave existing routing requests alone. Both
`contacts(latches, "vss")` and a bare pin in a filter take the columns and skip
the rail ends. To include one end on X3 as well, write

```python
contacts(latches, "vss", only = ["X3.vss", site("X3.vss", "rail_l")])
```

This requests three contacts on X3. Another optional site added later would
leave this request unchanged. The drawing can still change if new metal
obstructs a route. Whole forwards, script enumeration and the viewer retain
**every** site, including optional ones.

- Account for every site of a multi-site block port, either in the active
  requirements or in `optional_sites`. Keep at least one required choice. Reject
  a choice already guaranteed by another. For example, requiring `col_l` makes
  `any_of = ["col_l", "rail_l"]` redundant. Point to both lines and suggest
  marking the extra access explicitly. See the
  [declaration checks](physical_interface_checks.md#checking-declarations).
- A single site needs no declaration. Allow `all_sites = True` even in a
  one-site variant. It always includes every site and cannot accompany
  `optional_sites`.
- Bulk selection includes **all** members of an `any_of` choice. The parent can
  request just one by name. A requirement checks the resulting hookup. It never
  instructs the router to pick a site.
- Require exactly one port entry for every schematic port in each variant,
  including forwarded ones. Reject extra exports and supports on the wrong net.
  Each region needs actual metal of that port and layer. A GDS label rectangle
  can be narrower than the run. Never widen access by following arbitrary
  connected metal.

**`connect` describes how to wire a pin when used.** A parent using
[`outn = no_connect()`](../../schematic_scripts.md) can still leave an unused
output open after its author adds a second access site. Check that the block can
meet its internal obligations without help on that port. Ledare derives
[whether a port can be left open](physical_interface_checks.md#leaving-a-pin-open).
A wrapper can make this possible by joining the branches itself. A transparent
forward alone preserves the child's answer. The child's own
[`no_connect = True`](../../schematic_format.md#ports) means zero schematic pins
on that port inside the child. Its layout still exports the port and its
substrate taps still need checking.

### Evidence of a connection

Check real vias, continuations and seams on the finished drawing. **Finishing
may improve a feed but cannot establish it.** A widening strip on a copied pin
earns no connection. A via pad that fails to fit the selected site cannot
qualify instead as an overlapping wire. A projected crossing, an isolated stub
or two labels for one landing cannot supply a second feed. The designer need not
demonstrate that a single feed would fail. Check the requirement even if
simulation passes. It promises neither independent paths nor a particular
resistance or current split. See the
[placement check](physical_interface_checks.md#checking-a-placement).

### Guarantees and implementation statements

Keep `layout.statements` for the decisions that make this layout work. Publish
the properties a parent can rely on in `interface.guarantees`. Put duties of the
parent in `interface.requires_from_parent`. Neither the solver stage nor the
time of checking determines where a declaration belongs.

| Declaration | Where it belongs |
| -- | -- |
| `abut` at a block or subcell boundary | `guarantees`. The parent placer already relies on this promise |
| `reaches` and `reaches_group` | `guarantees`. Offer specific ends for `meet` |
| `line_at` | `statements` for local positioning or `guarantees` to publish the checked coordinate |
| `connect` | `requires_from_parent`. Check the placement or carry the duty forward |
| `continuable` | `guarantees`. The caller decides whether to use the offered end |
| Inline `pin` and `pass_through` | Replace both with explicit interface exports at every level of Stick |
| Other [implementation statements](../../stick_format.md#other-statements) | Keep their existing locations, order, reasons and checks. Keep symmetry declarations in their own section |

For example, `exact_gap` and `single_cuts` both fix choices the solver would
otherwise make. Splitting them between `constraints` and `statements` would make
authors learn an extra distinction without changing the checks. `meet` both
places pins and checks a connection, and belongs with the rest of the assembly's
implementation.

For a property with both uses, moving the declaration between sections changes
only what the block advertises. Reuse its spelling, solver effects, independent
check and diagnostics. Reject duplicate active declarations across sections. A
published position must name a local landmark with `landmark(...)`. A local
statement can use the same expression or a line derived directly from
implementation geometry. Publishing a landmark alone lets a parent follow its
actual position as the design changes. A private conductor alone is never an
attachment site.

**Abutment.** Check
[the existing margins](../../layout.md#cells-that-abut-their-neighbours) on the
named local edges. Preserve `Geometry.abutting` and verify it agrees with the
published sides. The [placer](../../../ledare/layout/rows/instances.rs) checks
both facing declarations and the actual seam after placement. An edge that
happens to have enough clearance supplies no such promise. The parent may leave
a gap. Keep private subcell abutment local to its placer. No example needs a
mandatory neighbour or a special termination cell.

On a declared abutting side an exported pin needs an offered end there to
qualify for the margin exception. For example, a column offered only at the top
cannot also run to an abutting bottom edge just because it is a pin. Keep the
existing allowance for explicit local meeting wires. The
[finishing rules](physical_interface_checks.md#migrating-schematic-edges) check
what metal actually belongs to the end.

**Access.** Exporting a site authorizes a connection on its actual metal. It
promises no particular via, cut count or approach layer. A site narrow enough to
exclude every via can still accept a same-layer connection. Even two columns
that each accept a via may have no common track height. Keep the existing
construction rules that help a child draw useful pins. Solve the requested route
in the assembly and check its finished geometry there. The
[solver study](physical_interface_checks.md#routing-to-a-site) explains why this
proposal omits a standalone landing search and a public query for all legal
positions.

### Promising access at an edge

Move the
[schematic port's edge](../../layout.md#pins-and-the-edges-a-parent-joins) to
the physical interface. In the schematic write `out("y")`. The inverter's
`port("y", y_pin)` exposes the entire column. With `reaches("y", to = "top")`
the child offers its top end for `meet`. The buffer can still land partway up
it.

**Name the site on a multi-site port.** Here the two feeds leave on different
sides. Neither side alone suffices.

```python
interface = interface(
    ports = [
        port("vdd", sites = {
            "left": edge_part(left_feed, "top"),
            "right": edge_part(right_feed, "bottom"),
        }),
    ],
    guarantees = [
        reaches("vdd", to = "top", site = "left"),
        reaches("vdd", to = "bottom", site = "right"),
    ],
    requires_from_parent = [
        connect("vdd", all_of = ["left", "right"]),
    ],
)
```

Changing `all_of` to `any_of` leaves both promises intact. Derive which sides
offer enough access for the complete port from its connection policy. A private
cut can advertise the same ends without choosing a policy. An offer on an
optional site leaves the site optional.

A **site** is the whole accessible region. It can designate **one straight
conductor** within it. A **mating end** is the full width of that strip on a
particular side of the local outline. The conductor runs perpendicular to that
side. A short, wide column still runs vertically. A horizontal wire touching the
top along its length cannot offer a top end. On a U-shaped site, offer one arm
explicitly.

```python
interface = interface(
    ports = [port("vref", union(left_arm, bridge, right_arm))],
    guarantees = [reaches("vref", to = "top", along = left_arm)],
)
```

The parent can route anywhere on the U. For `meet` it aligns to the offered arm,
even if the middle of the U falls in empty space. The arm's name stays private.
For each site selected by `meet` take only the end facing the other row. Reject
the selection if any site lacks that offer. Select a subset explicitly with
`only_sites` when appropriate. Require facing offers on the same layer, zero gap
and a continuous join at least the layer's minimum width. A `continuable` end
already supplies the offer. Only `continuable` lets the parent request an
extension of that width.

An observed edge contact alone gives no mating promise. Shortening a pin during
a sweep must fail the child's declared `reaches` even without a parent. Recheck
every promise after forwarding against the wrapper's own outline.

### Positioning a line

Use ordinary length parameters and formulas. Retire `pins_at` and the special
`ledare.EdgePin` parameter type. The StrongARM can express both positions with
one optional `ledare.Length input_offset`, 590 nm on GF180 and 650 nm on Sky130.
A different design can choose independent parameters.

```python
offset = p().input_offset
input_left = -offset if offset != None else None
```

Publish `"inp": midline(inp)` and `"inn": midline(inn)` and constrain the lines
as in the [StrongARM](#3-strongarm-on-the-two-dac-arrays). Use `x` for a
vertical line and `y` for a horizontal one. `None` leaves the line free and the
landmark available. Zero fixes it at the origin. A fixed interior line can be
useful to an external GDS consumer.

A landmark can identify a different feature from the one offered for mating. For
example, mate on the left arm of a U and fix the position of its right arm.

```python
interface = interface(
    landmarks = {"sense": midline(right_arm)},
    ports = [port("vref", union(left_arm, bridge, right_arm))],
    guarantees = [
        reaches("vref", to = "top", along = left_arm),
        line_at(landmark("sense"), x = p().sense_x),
    ],
)
```

Only mating and continuation designate a strip. They must agree on one strip per
site. A parent can use `midline(site("X.vref"))` for that strip and
`landmark_of("X", "sense")` for the other line. A whole forward preserves the
strip. Reoffer its ends and republish any landmarks and positions explicitly. An
identically named landmark and port carry no implicit association.

Keep the [existing local coordinates](../../layout.md#stated-pin-positions) at
each level, including private subcells. `line_at` constrains only the freedom
the layout already has. The first frame's axis and the native origin of its
bottom row stay fixed. A parent can move a placed child where placement permits.
It cannot change the drawing inside it. See
[position checks](physical_interface_checks.md#conductors-and-positions).

Use relative constraints when the implementation only needs a bound. The
[FD OTA](../../../blocks/fd_ota/fd_ota.stk) uses
`most_gap(outp_p, outn_p, out_pin_gap)` to let the solver bring symmetric
outputs closer together. Fix a coordinate when that degree of freedom really is
gone.

### Continuing a conductor

An ordinary connection lets the parent choose its own track, subject to a legal
attachment. A **continuation** extends the designated strip beyond the child's
edge on the same layer, carrying both of the strip's side edges straight on. A
branch can widen the metal at the seam without widening the extension. The
author supplies no coordinates. A narrow pin label cannot set the width. Neither
operation requires continuing every other conductor on the net.

```python
# Child
interface = interface(
    ports = [
        port("vdd", sites = {"upper": top_rail, "lower": bottom_rail}),
    ],
    guarantees = [
        continuable("vdd", site = "upper"),
        continuable("vdd", site = "lower"),
    ],
    requires_from_parent = [
        connect("vdd", any_of = ["upper", "lower"]),
    ],
)

# Parent
wire(
    "vdd",
    contacts(stages, "vdd", only = [site("X1.vdd", "upper")], continues = True),
    layer = "m1",
    to = ["left", "right"],
)
```

Omit `continues` for an ordinary connection, even to the same site. Adding a
guarantee leaves existing ordinary requests unchanged. A full-width track or a
full-height column alone offers no continuation. Keep Stick's local tap
construction. In scripts move the request from `segment` to `terminal`,
including for tap rails. Here two
[placed rails](physical_interface_examples.md#joining-two-rails-in-a-script)
must agree across the gap.

```python
a = terminal("a", source = x1.port("s").site(), continues = True)
b = terminal("b", source = x2.port("s").site(), continues = True)
segment("bridge", a, b, layer = "m1", direction = "right")
```

Omit `continues` on b to extend only X1's conductor and land normally on X2.
Reversing the segment and its direction preserves both requests.

- `continuable("vdd")` promises a straight conductor reaching both opposite cell
  edges. Losing one end fails the child's layout. For one end use
  `continuable("vdd", to = "top")`. Directions are local to the child. The
  parent uses the transformed end in the direction its route leaves the site.
- For a rectangular site the compiler can read the strip from its coverage and
  run direction, even when several collinear pieces supply it. For a locally
  assembled branch or bend identify the conductor explicitly, e.g.
  `port("vdd", union(supply, branch))` with
  `continuable("vdd", along = supply)`. An L's entire edge can be much wider
  than the run. Two offset runs may share only a thin strip. Neither gives a
  reliable rule for inferring the author's intended width. Once selected, follow
  that full width inward from the offered end for as long as the site covers it
  continuously. Splitting a straight run at a via or extending a child's rail
  with a short piece preserves all available depth.
- Use separate sites for independently designated conductors, even on
  perpendicular arms of a bend. For example, expose disjoint west and north ends
  to offer both continuations. With `any_of` the parent may feed either one. It
  cannot rely on the internal bend to distribute power between two disconnected
  networks. To let the parent conduct through the bend, export the whole region
  as one site and designate at most one arm. Both arms remain available for
  ordinary connections.
- A continuation request applies to every selected contact. An ordinary
  connection and a continuation can share a wire through disjoint selections. A
  via along the extension leaves its width intact. An ordinary terminal on that
  layer ends the continuation. If two requested continuations meet on one
  straight run, the run must satisfy both. See the
  [routing rules](physical_interface_checks.md#resolving-continuations).

Store the checked rectangular strip and its promised ends. The site's remaining
metal stays available for ordinary connections. The
[current router](physical_interface_checks.md#resolving-continuations) can
extend only certain strips. Diagnose that limitation at the offer, separately
from the legality of the metal itself. For instance, both edges can be on the
grid while the router cannot represent the track halfway between them. Keep that
site for ordinary connections. Only the explicit offer needs the router to be
able to continue it.

The guarantee establishes the child's end geometry. The parent must still fit
and verify the actual extension. Offering a continuation imposes no duty to use
it and establishes no current capacity.

## Six designs to try before freezing the language

The fragments below use proposed syntax and omit unrelated ports and frames. The
downstream cases are reduced design problems. Use redistributable fixtures for
tests. Reproducing them must not require a separate project.

### 1. Inverter and buffer

For the inverter above, leave the
[buffer's two-stage row](../../../blocks/buffer/buffer.stk) and its
`wire("mid", contacts(stages, "mid"), layer = "m4")` intact. Bind an exported
wire itself, e.g. `y_out := wire("y", ..., to = ["left", "right"])`, then
`port("y", y_out)`. A track can contain multiple wires.

Try a legal m3 column too narrow for the buffer's m4 pad. The site remains
valid. The buffer diagnostic should name the instance, pin, requested layer and
limiting width. Move a sufficiently wide column sideways and check that the
parent can route to its new location. Switch the PDK or the well tap variant.
Resolve the same public name against the active definition only.

### 2. Digital gates and a procedural logic row

A gate can offer full-height columns and `abut("left", "right")`. Another gate
in the row can be taller. The parent's m4 track needs a **common** height where
a suitable via fits on each participating column. Even on one column, two via
stacks below the pin may leave three disjoint windows. Do not hand-maintain a
list of forbidden heights in a library README.

```python
gate = placed.instance("X4")
output = gate.port("y").site()
join = terminal("driver_output", source = output)
```

The script selects a site. Its terminal and the corresponding Stick contact use
the same region in the solve. Keep alternative positions available until the
track and the construction are chosen together. If the child offers
continuation, a script can extend a straight column to a channel and land there.
An ordinary same-layer connection can use a different width. Test a mirrored
row, a shorter neighbour, a blocked middle band and two disjoint sets of
feasible heights.

### 3. StrongARM on the two DAC arrays

Move [the StrongARM's](../../../blocks/strongarm/strongarm.stk) existing edge
and position commitments into its interface. The
[two clock columns](../../../blocks/strongarm/README.md) already join on an
internal track. Give the parent a name for each feed and require both in this
design.

```python
interface = interface(
    landmarks = {
        "inp": midline(inp),
        "inn": midline(inn),
    },
    ports = [
        port("inp", edge_part(inp, "bottom")),
        port("inn", edge_part(inn, "bottom")),
        port("outn", edge_part(outn, "top")),
        port("outp", edge_part(outp, "top")),
        port("clk", edge_part(clk, "top")),
        port("clkb", sites = {
            "left": edge_part(clkb_left, "top"),
            "right": edge_part(clkb_right, "top"),
        }),
        port("vdd", vdd),
        port("vss", vss),
    ],
    guarantees = [
        abut("top", "bottom", "left", "right"),
        reaches("inp", to = "bottom"),
        reaches("inn", to = "bottom"),
        reaches("clk", to = "top"),
        reaches("clkb", to = "top", site = "left"),
        reaches("clkb", to = "top", site = "right"),
        reaches("outp", to = "top"),
        reaches("outn", to = "top"),
        line_at(landmark("inp"), x = input_left),
        line_at(landmark("inn"), x = offset),
        continuable("vdd"),
        continuable("vss"),
    ],
    requires_from_parent = [
        connect("clkb", all_of = ["left", "right"]),
    ],
)
```

Use the [offset formulas](#positioning-a-line) above. When the offset is unset,
the input ends still have to reach the bottom. Each CDAC offers
`reaches("top", to = "top")` for its plate column. The whole column is a
straight rectangle. The wrapper can offer its other end at the bottom after
checking the column against its own outline. The CDAC cannot promise
`abut("top")` for the whole side. Its
[top margin](../../../blocks/dac_comparator/README.md) contains other metal.
Keep the existing spacing checks between actual shapes at zero gap and DRC on
the assembled cell. The assembly checks its own
[forwarded ports](physical_interface_examples.md#dac-comparator) afresh. It uses
actual end positions without hard-coding the input pitch.

The [assembly](../../../blocks/dac_comparator/dac_comparator.stk) owns these
implementation statements.

```python
statements = [
    exact_gap(comparator, arrays, 0),
    meet(contact_set(comparator, "topp"), contact_set(left(arrays), "topp")),
    meet(contact_set(comparator, "topn"), contact_set(right(arrays), "topn")),
]
```

`XP.top` meets `XC.inp` at the seam. The parent exports `topp` from the array at
the bottom. Mirror XP, keep XN upright and preserve the layer, extent and
extraction point of each forwarded clock pin. A displacement that breaks a meet
belongs to the assembly. The assembly declares `forward("XC.clkb")`. This passes
both sites and their outstanding requirement to the next parent. It makes no
clock attachment of its own.

#### One rail through a wrapper

The assembly requests both extensions with
`contacts(comparator, "vdd", continues = True)`. Today
[Stick exports just the two wings](../../stick_format.md#rows-of-cells). To give
the next parent one continuous rail, include XC's public rail too.

```python
port("vdd", union(
    run_at_end(supply_run, "left"),
    site("XC.vdd"),
    run_at_end(supply_run, "right"),
))
```

The assembly declares `continuable("vdd")` on this union after checking the
strip against its own edges. Its parent sees one unnamed site. It can land on
the middle, continue either end or conduct through the rail to another instance.
It needs no knowledge of XC. Publishing the middle is a deliberate change in
access. To demand a separate feed at each wing instead, see the
[two versions of the assembly](physical_interface_examples.md#dac-comparator).

When a parent uses the rail to feed another instance, the assembly's
electromigration check must account for the current through XC's metal. XC's own
bench cannot establish that the additional current is safe.

Use `union` wherever a site takes an access expression, including a dictionary
value. Any number of local pieces and public sites of direct children can
contribute. For example, a row of abutting gates can publish its mating rails as
one site. The selected metal must form one connected region on one layer of one
net. The
[external wiring check](physical_interface_checks.md#build-the-external-wiring-once)
must already put the contributions on one component. Merely naming two adjacent
sites of the same child cannot short them together.

#### A variable number of bottom plates

The [array's schematic](../../../blocks/cdac/cdac.schi.star) declares
`bottom_plates` under the
[port group proposal](https://github.com/ledare-eda/ledare/pull/543). Its
[parent schematic](../../../blocks/dac_comparator/dac_comparator.schi.star)
reads `array.port_group("bottom_plates")`. The fixed Stick parent selects that
same group on each instance.

```python
ports = [
    forward_group("XP", "bottom_plates"),
    forward_group("XN", "bottom_plates"),
    ...
]
```

To keep the assembly's promise as the bit count varies, use
`reaches_group("positive", to = "bottom")` and
`reaches_group("negative", to = "bottom")` in `guarantees`. Each expands to one
`reaches` per **local schematic port** in that group. The source group on XP and
XN is `bottom_plates`. Check each destination separately, even after mirroring.
The separate spelling keeps a group distinct from an individual port.

Use the schematic instance map to export `XP.b0` as `b0p` and `XN.b0` as `b0n`,
and likewise through the dummy plate. Reject collisions and missing ports before
placement. A new calibration port stays outside this group. Compare the result
with a procedural layout that explicitly enumerates the group. Keep arbitrary
repetition in scripts. `forward_group` expands to the same whole-pin forwards as
listing each member. Carry each pin's sites and outstanding requirements
independently. If another assembly ties the dummy plate to ground locally, use
`forward_group("XP", "bottom_plates", without = ["bd"])`. The exclusion uses the
child's port name. The parent still has to connect that pin. At a block boundary
reject a remaining member wired to an internal net or a duplicate destination,
naming the group, instance and member. The assembly's own schematic decides how
its ports are grouped. Mirroring XP changes physical order and preserves group
order.

The study uses the GF180 outer dimensions from the
[array](../../../blocks/cdac/cdac_layout_golden.txtpb),
[comparator](../../../blocks/strongarm/golden/strongarm_layout_golden.txtpb) and
[assembly](../../../blocks/dac_comparator/dac_comparator_layout_golden.txtpb)
goldens, and the [documented seam](../../../blocks/dac_comparator/README.md).
The seam detail enlarges the pitch. Neither pin widths nor fault drawings are
measurements.

### 4. Resistor preamp and a wrapper

Give [the preamp](../../../blocks/resistor_preamp/resistor_preamp.stk) the
two-site `vdd` example above, and likewise for `vss`. Choose `all_of` for both
supplies to exercise forwarding through a wrapper. In
[the wrapper](../../../blocks/resistor_preamp/resistor_preamp_parent.stk), name
the wires on the signal tracks and forward the supplies.

```python
ports = [
    port("inp", in_p),
    port("inn", in_n),
    port("outp", out_p),
    port("outn", out_n),
    port("ibias", bias),
    forward("X.vdd"),
    forward("X.vss"),
]
```

`forward` exports the named child pin under the connected parent port. Keep site
identity, transformed access and provenance.

**Every hookup the wrapper permits must satisfy its children.** With `forward`,
inherit the complete pin's names and requirements unchanged, even if the wrapper
also uses it. To change the public names, combine pins or route only some sites
locally, declare a new `port` and state its own requirements. The same check
applies in either spelling.

Suppose X requires both left and right. Extend each independently to a new
wrapper site, A and B respectively. Requiring both works. Offering either fails
because the next parent could legally use A alone, leaving right fed only
through X. Join the extensions with a strap and either choice works. The
[procedural parent](../../../blocks/resistor_preamp/resistor_preamp_supply_parent.stk.star)
already joins two feeds and exports one site on the strap.

The wrapper can also expose one child site directly and a new track serving the
other. Requiring both exports works without a second local strap. The wrapper
must still pass ordinary connectivity checks in isolation. Passing on a feed
requirement never licenses an open net. At the outer boundary show the wrapper's
own requirements as open for the next integrator.

**Guarantees must be established again.** If the wrapper advertises abutment,
check its own edge margins. To promise a forwarded conductor's position, publish
its midline as a landmark and check `line_at` in the wrapper's coordinates. A
forwarded rail may stop inside a wider wrapper. To offer continuation, declare
it again and verify the new boundary, extending the rail first if necessary. For
a whole forward of an L-shaped site, `continuable("vdd")` can reuse the child's
checked strip as the starting geometry, even though the L itself is irregular.
Preserving access geometry does not reserve the space above it for a future via.

### 5. Comparator with a charge pump

A switch, preamp, latch and pump each publish a horizontal line named `signal`.
In the downstream ADC today, four private wrappers reconstruct these lines from
pairs of pins. The switch wrapper even adds two short metal stubs for the
correspondence. Keep the wiring the assembly needs and remove the need to
reconstruct each child's axis.

A stage can name a checked `mirror_x` or `mirror_y` axis. Here `halves` labels a
`mirror_y`. The deliberately mismatched preamp has no such horizontal symmetry.
Its `early` pin runs 370 nm below the middle of the `fp` and `fn` outputs. Here
are alternative declarations for the same public name.

```python
# Matched stage
landmarks = {"signal": axis(halves)}

# Either preamp, with the two horizontal output wires labelled
landmarks = {"signal": midline(fp_wire, fn_wire)}

# A stage whose central rail supplies the reference
landmarks = {"signal": midline(ground)}
```

`midline` takes one straight conductor or two parallel ones. With two it bisects
their centrelines, including when their widths differ. It makes no symmetry
claim. The child finishes the drawing before the parent uses the line. A
landmark can belong to just one frame of a much larger block.

**Inside the preamp.** Today the ADC preamp aligns a ground rail called `tie` in
the logic frame with the analog core's symmetry axis in the matched variant.
When the symmetry is absent, it aligns the frame bottoms instead. Try publishing
the midpoint of the two output wires in the private `core()` in both variants.
In the enclosing preamp use that reference twice.

```python
# In the preamp's interface
landmarks = {"signal": landmark_of(kc, "signal")}

# In its implementation, with kc := cells(core())
align_lines(midline(tie), landmark_of(kc, "signal"))
```

Keep the symmetry checks conditional. The alignment moves the whole frame. If
the output wires mirror each other their midpoint already lies on the axis.
Alignment itself requires no such coincidence. Test replacing bottom alignment
in the mismatched variant against the actual placement and routing constraints.
This is a proposed experiment. The existing preamp has not been redrawn.

**Local use.** A design that needs the two output tracks centred at a particular
height can state this in the drawing that routes them.

```python
statements = [
    line_at(midline(fp_wire, fn_wire), y = 12000),
]
```

The sum of their centre heights must be 24,000 nm. Their separation can still
vary. Neither wire needs to be a pin. To make this a public promise, name the
same midpoint in `landmarks` and use `line_at(landmark("signal"), y = 12000)` in
`guarantees` instead.

See also the
[procedural wrapper](physical_interface_examples.md#positioning-the-wrappers-tracks)
for a local position and its published equivalent.

The timing matters. `align_lines` can use a landmark available at frame
placement, including one from a completed private drawing. It cannot use the
future positions of wires that this drawing has yet to route. A useful error
names the wires and suggests publishing the line from a completed subcell.

The pump also declares the following interface fragment. Assume for this test
that the design needs both feeds.

```python
landmarks = {"signal": axis(halves)},
ports = [
    port("busy", sites = {
        "upper": upper_wire,
        "lower": lower_wire,
    }),
    ...
],
requires_from_parent = [
    connect("busy", all_of = ["upper", "lower"]),
],
```

In the parent, `landmark_of` selects a placed line. To migrate `align_axes`, use
`midline(rail)` for a rail and `axis(halves)` for a frame's labelled whole-frame
mirror. The parent can route the two branches on different tracks. Both branches
join the same receiver on parent wiring. Here `pump` is the row containing XC.

```python
align_lines(
    landmark_of("XS", "signal"),
    landmark_of("XA", "signal"),
    landmark_of("XL", "signal"),
    landmark_of("XC", "signal"),
)
wire("busy", contacts(pump, "busy", only = [site("XC.busy", "upper")]), up, layer = "m2")
wire("busy", contacts(pump, "busy", only = [site("XC.busy", "lower")]), down, layer = "m2")
```

The parent can also derive a line from actual access. For example, where both
sites are horizontal wires in one placed row, the following line bisects their
centrelines. It remains meaningful even if the pump publishes no landmarks.

```python
midline(site("XC.busy", "upper"), site("XC.busy", "lower"))
```

Use `midline(contact_set(kc, "bias"))` for a single private site. A straight
conductor or a designated strip supplies a line. Ambiguous access remains usable
for routing. Never take the centre of its bounding box. Prefer
`landmark_of("XC", "signal")` when the pump should decide what defines the
signal line across variants.

A script can use `placed.instance("XC").port("busy").site("upper")` as the
source of a routing terminal. The enclosing comparator can publish the common
line with the following entry in its landmark dictionary.

```python
landmarks = {"signal": landmark_of("XA", "signal")}
```

**This line is already fixed.** Each stage occupies the only row of its frame.
The switch XS anchors the first frame and the alignments tie the other three to
it. If XS puts the line at 8 µm, a guarantee of 8 µm passes. Asking for 20 µm
fails. Report the first row and alignment linking XA to XS. Never shift the
origin or redraw a child to make the request succeed. Prototype the
[landmark constraints](physical_interface_checks.md#aligning-the-comparator) on
both fixed and movable examples before freezing `line_at`.

No synthetic subcell is needed to reconstruct an axis from two pins. Moving an
unrelated clock pin off axis leaves alignment intact. Turning the pump moves its
named sites with it. The parent may route according to their current heights
without using height as identity. Remove the lower branch. Report
`XC.busy: missing attachment at site lower`, its declaring line and the
instance, even if the child connects both internally. `busy` stays private to
this assembly.

### 6. Repeated DAC drivers

The ADC bank joins twelve drivers and a reset cell with m4 tracks. Each supply
has 37 sites, three per bit and one on the reset cell. Choose public names and a
supply policy for the bank. Here is the start of its reference supply
declaration, assuming the bit publishes `a`, `b` and `right`.

```python
ports = [
    port("vref", sites = {
        "bit0_a": site("X0.vref", "a"),
        "bit0_b": site("X0.vref", "b"),
        "bit0_right": site("X0.vref", "right"),
        "bit1_a": site("X1.vref", "a"),
        # Remaining bit sites listed the same way.
        "reset": site("XR.vref"),
    }),
    ...
],
requires_from_parent = [
    connect("vref", all_sites = True),
    ...
],
```

Here `site("XR.vref")` selects the reset cell's single unnamed site. The
[full list](physical_interface_examples.md#driver-bank-supply) is long but each
entry makes one local naming decision. Use procedural Stick for a variable
number of sites. Both forms produce ordinary names. A consumer writes
`contacts(banks, "vref", only = [site("XB.vref", "bit1_a")])`. It can keep doing
so if the bank renames X1, changes the bit's internal implementation or routes
that site itself. The inspector can still show the origin.

The bank's m4 tracks already join the columns. Even if one export on each track
would satisfy the bits' connection requirements, the bank author can require all
37 feeds again. The downstream driver experiment at `55beaf244` explains why.
Exposing just the two tracks changed where the bench fed the supplies. LVS
passed, but the reported post-layout static error rose from 9.2 µV to 24 µV
against a 10 µV limit. This motivates distributed feeds without establishing
that every column is essential.

A bank may also rely on its own `all_sites` requirement to cover branches that
remain separate outside the bits when the bits already connect those branches
internally. The bank must still pass the ordinary open check between bits. See
the
[partial ground export](physical_interface_examples.md#partial-ground-export)
for a case where merely wiring a branch to two more loads would be insufficient.

A broad m3 column and m4 track can still produce too few cuts. Inspect the
actual cut count at each attachment. Feeding every column does **not** establish
equal current per feed. Keep the existing conservative
[electromigration checks](../../writing_a_block.md) until a separate proposal
can justify different current assumptions from verified electrical evidence.

## What a human should be able to review

Put **Interface** before **Logical**, **Proportional** and **Mask** in the
[layout viewer](../../writing_a_block.md#looking-at-a-layout). Keep the existing
Mask-only path. Use one drawing of a block's interface in three contexts.

- **Interface** shows this block's outline, exported resources, promises and
  open requirements. Hide the implementation. Preserve edge order, sides of
  axes, collinearity that matters to joins and the extent of through runs.
  Distinguish a promised alignment from an incidental one. Leave electrical
  symbols to the schematic viewer.
- **Logical** opens this block one level. Draw each placed child's interface in
  place of its [instance rectangle](../../../ledare/view/layout/scene/rows.rs).
  Use the parent's logical coordinates for shared attachment points. Allocate
  readable space for other features in order. Never independently rescale a pin
  away from the wire attached to it. A parent's internal `busy` appears here and
  disappears when the assembly is collapsed.
- **Proportional** uses the same identities with transformed physical
  coordinates. Track the selected site through a view change, reflection,
  drill-down and return. Distinguish a child-local name from its parent net. In
  a dense row label the selection and group the rest until zoomed.

Show the same ordered port groups as the schematic inspector. Selecting a group
highlights every member, including separated pins. Expanding it reveals
individual ports and their sites. Preserve selection when a mirrored instance
puts the first member on the right. Keep a missing feed visible in the collapsed
group, with the instance, port and site one step away.

Show axis landmarks as named dashed lines, ends as marks on the actual run, and
abutting edges as a second outline. Selecting a port highlights its sites. Draw
the exact outline of each site as one selectable region. Keep the gap between
the OTA's arms visible. Highlight both arms and the crossbar together. In a
placement show the actual attachment, including its pad and cuts where present.
Leave any unoccupied metal visible without suggesting a via fits there. A
textual inspector gives the rule, source, owner, units and status independently
of colour.

[The implementation study](physical_interface_checks.md#drawing-a-boundary)
covers how to place these features in the existing scene.

Mark offered mating ends and show the selected conductor on hover. Distinguish
incidentally exposed metal, offers and actual joins. Derive which sides cover
the port's feeds and show any missing choice. Draw a tick for each `line_at`
guarantee on its named landmark relative to the local origin. Highlight a shared
source with a port only from the drawing bindings. Never infer a guarantee on a
port from a matching name. Show actual and requested values on failure.
Transform marks with the instance. Keep local constraints in the child's
implementation view.

Mark continuable ends with short outward arrows at the conductor's actual width.
Distinguish an offered end from an extension the parent uses. Inspect its layer,
strip, width and directions before and after placement. For a private subcell
show the same access and landmarks, omit the block obligations and link to the
enclosing block's wiring check.

A child guarantee can pass, fail or lack evidence. A valid standalone block can
have open integration obligations. On a placement, show each obligation as
satisfied locally, covered by a public requirement, deliberately unused,
violated or unchecked. Label optional sites as extra access. Show which internal
branches need help when a port cannot be left open. Selecting a union highlights
one outline and lets the reader inspect each contributing origin. Label feed
policies as authored physical requirements. An attachment check says nothing
about which hookups a bench exercised. Group repeated `connect` lines under
their port. Show “one of A, B” and “one of C, D” on separate rows with
independent results. Selecting a row highlights its sites and the wiring or
public requirement that covers it. For a failure show a permitted hookup that
leaves the branch unfed when one exists. A failed drawing may have no geometry.
In that case retain the named declaration and diagnostic without inventing a
picture.

## Proposed build boundary

Follow [hierarchical matching](hierarchical_matching.md) in keeping interface,
evidence and judgment separate. The build remains bottom up. A change to a
parent never asks its children to redraw.

1. Resolve the authored declarations per variant and PDK. Keep public names,
   local support handles, locations and policy in typed data. Keep child
   geometry out of Stick parsing and expansion. Bind child landmarks and
   selections against declared targets at placement. Lower Stick and scripts
   through the same representation.
2. Emit a versioned `physical_interface.binpb` alongside the drawn block for
   each PDK. Reuse [cell](../../../ledare/layout/cell.proto) and placement
   identities. Bind to the exact target, PDK, cell fingerprint and resolved
   declaration inputs. Changing policy alone must invalidate consumers. Store
   local bounds, exact line landmarks, ports with group membership and order
   copied from the resolved schematic for standalone viewing, sites, access
   regions, guarantees and the block's own requirements, including whole
   forwards. Include optional site flags and whether each port can be left open.
   Use schematic order for ports, authored order for site names and separate
   fields for their origins.
3. Validate each child interface before use. Reject stale or ambiguous
   interfaces, including equal drawings with different declarations. Transform
   geometry once per placement and resolve port aliases separately. Preserve
   placement paths through forwarding. A parent needs direct child interfaces
   and the cell libraries it already places. Its router must not need a child's
   source, matching reports or sign-off tests.
4. Check declared supports and local guarantees independently against the
   finished cell. Check the assembly against its children under its published
   requirements. Tie failures to the declaring and using locations. Keep actual
   attachments, cut counts and diagnostics in check outputs. Report pass/fail
   separately from public promises. Keep matching invalidation regions private
   to matching. No inferred keepout comes from a checker's search radius.
5. The viewer can draw a child boundary from its interface alone. The parent
   contributes placement, routing and integration results. Share the same region
   geometry between routing, scripts, verification and inspection. The child
   interface carries no map of possible via placements.

Preserve drawn cells, GDS pin labels and extraction points when only the
authored spelling changes. A wider region authorized for access is a separate
decision from moving an extraction point. Check changes to electrical results
explicitly. Moving `line_at(landmark(...), ...)` between statements and
guarantees must preserve the drawing and check result. Reject `abut` outside
`guarantees` at either boundary.

## Delivery and acceptance

Build on
[ordered schematic port groups](https://github.com/ledare-eda/ledare/pull/543),
including the [layout queries](https://github.com/ledare-eda/ledare/pull/546)
and [viewer support](https://github.com/ledare-eda/ledare/pull/552). This one
adds site-aware forwarding and the Interface projection.

Each step should be reviewable on its own. Update the relevant decisions, public
language references and examples with the implementation of each step. Take the
per-pin `only` and `without` selectors as a prerequisite. Extend their selector
type for sites. Try the representative rewrites early so the examples inform the
language while it is still easy to change.

0. **Prototype positioning before freezing the language.** Exercise the
   [solver stages and mirror sources](physical_interface_checks.md#aligning-the-comparator)
   on both PDKs. Verify that absolute coordinates survive gap discovery and that
   replay can free a movable row. Record which source forms the solver supports.
1. **Identity and evidence.** Build the resolved interface and the private
   drawing bindings on dedicated fixtures. Trace wire, via and terminal
   contributions through private rows, copies and finishing before building the
   attachment checker. Exercise variants, unfinished library aliases, cross-repo
   blocks, repeated placements and cold builds. Keep existing drawings and
   reports unchanged.
2. **Author and consume.** Review these changes separately in both languages.
   Carry exact regions throughout. Until the solver step, refuse routing to
   nonrectangular sites explicitly.
   - **2a.** Implement the line operations and returned script interface. Add
     ports, unions, selectors and local checks. Try the inverter, buffer and
     both comparator variants. Test all eight orientations, fractional offsets
     and renamed nets.
   - **2b.** Add private interfaces and intact pin and group forwarding through
     nested cuts. Compare a mixed script row and the nested tiles. Carry policy
     for Step 3 without claiming it has been checked.
   - **2c.** Resolve continuations from contacts and terminals in the shared
     routing graph. Check the StrongARM and DAC assembly, including ordinary
     landings on sites with an unused offer.
   - **2d.** Add site-specific `reaches`, group expansion, mating and edge
     checks. Keep the single-wire position tests and add both clock positions.
     Verify the migration of all `meet` endpoints.
3. **Forward and check.** Add attachment validation, bank exports, open-port
   derivation and diagnostics by net, occurrence and requirement. Compare the
   component test to exhaustive hookups on small assemblies. Exercise both
   drawing paths. Reject duplicate, wrong-net and inaccessible exports. Verify
   that neither an internal short nor a forwarded label masks a missing feed.
4. **Access and solver.** Test the digital row and driver examples against
   exhaustive placements on small grids for both PDKs. Include a legal
   alternative when the first landing is blocked and a full-width continuation
   past a narrow label. Check generated cuts on real drawings. Run DRC, LVS, EM
   and extraction comparisons. Document any intentional golden changes.
5. **Migrate the corpus.** Rewrite blocks, templates, generators and fixtures by
   family, leaves first. Review each multi-record port against its design and
   parent uses. Neither one site per record nor one per port is a safe
   conversion. Compare routes, labels, extraction points, excitation and
   electrical results even when child metal is unchanged. The old reader can
   coexist during development. Give old layouts no inferred policy or interim
   interface format. Switch each hierarchy to checked interfaces with its
   dependencies.
   [Migrate schematic edges](physical_interface_checks.md#migrating-schematic-edges)
   and the group record APIs with their readers. Review cell names and
   same-module conflicts as well as geometry. Remove inline Stick `pin` and
   `pass_through` in blocks and private subcells together. Replace imperative
   script exports and guarantees with returned interfaces. Retire `EdgePin` and
   its readers. Replace each use of automatic rail detection with a reviewed
   offer and request where the route needs continuation. Migrate procedural
   segment flags to requesting terminals and check which pieces continue. Audit
   all 89 `pass_through` calls counted in `ledare`, edge-filtered copies and
   single-ended tap rail exports. Run
   `//ledare/layout/stick:procedural_comparisons_test` including the paired
   tiles.
6. **Review and qualify.** Build the three projections with shared identity.
   Check the migrated corpus, keyboard navigation, standalone and embedded
   rendering, selection across modes and Mask-only operation. Trace a forward
   through two wrappers and compare proportional coordinates and logical
   contacts with the placed routes. Inspect both studies by eye. Run full build,
   tests, lint, formatting and required manual layout goldens. Check that
   editing a parent repeats no child work and that changing an interface alone
   reruns the affected parent.

### Acceptance cases for the implementation

- **Connection policy.** With the same pump drawing and only the upper feed,
  `all_of` fails and `any_of` passes. Removing the policy must fail at the
  declaration. Reflect the pump and swap declaration order. The missing site
  must still be `lower`. Keep the old voltage reading and one bulk contact per
  site.
- **Composition.** Through two wrappers test a whole forward, a renamed partial
  export and two branches that merge on a local strap. Changing only the outer
  policy to `any_of` must expose a missing branch when the strap is absent.
  Accept feedback between two pins of one instance. Reject the two siblings'
  isolated branch. Allow two loads on a single through site.
- **Repeated requirements.** Exercise one choice per bit. Fail when only one bit
  gets a feed. Check the diagnostic and inspector for the other bit. Add a site
  in just one variant and verify that explicit lists flag the omission there and
  `all_sites` includes it.
- **Optional access.** Require the columns and allow extra rail ends. Check that
  feeding the rails alone fails. Adding optional ends leaves bulk contacts
  unchanged. Select one explicitly alongside a bare pin. Verify whole forwards
  retain both ends. Reject redundant choices. Exercise a one-site variant.
- **Edges and positions.** Move one promised clock site off the top. Fail under
  either feed policy. Omit one mating offer and reject the parent's `meet` even
  if the sites touch. Test a group member, an optional site and a forwarded pin
  buried in its wrapper. Keep a fixed interior pin. Check local and published
  positions against identical geometry. Add a branch beside a positioned end
  without moving it.
- **Landmarks.** Try the private core midpoint in both preamps. Shift `early`
  alone. Re-export the line and align the four stages. Accept the fixed
  comparator height and refuse a different one. Separately change the requested
  midpoint of two free tracks and the position of a child on a movable upper
  row. Check that feasible changes reuse the child drawing on both PDKs.
- **Designated conductors.** Forward an irregular site with a mating offer. Turn
  it and verify the transformed strip even without a fresh offer. Position the
  other arm by landmark. A position alone designates no strip. Reject two
  different arms on one site, including perpendicular ones. Test an incidental
  end at an abutting side and an explicitly offered end with finishing metal.
- **Unused outputs.** Add a second site to the
  [open output fixture](../../../ledare/tests/script_layout_test/open_pin.schi.star).
  Leave the output open directly and through a wrapper. Contrast a forward that
  would strand internal loads with the same wrapper after it joins the branches
  locally.
- **Continuation.** Change the child width and move the track. Ordinary and
  continued connections can start identical. Only the latter must follow both
  changes. Remove an end, rotate a one-ended column and try two incompatible
  rails. Test the
  [full matrix](physical_interface_checks.md#resolving-continuations) in Stick
  and scripts.
- **Private cuts.** Migrate the nested tiles and a two-layer preamp analogue.
  Select one of two same-net sites, join both locally and expose them
  separately. Verify that private copies cannot satisfy a child obligation.
  Compare a direct drawing with the same placement behind one and two private
  cuts. Keep the block interface, default and named selections, outstanding
  requirements and placement verdict equivalent. Include a variable group, an
  added optional rail and a group member routed locally. Compare the resolved
  facts after transforming coordinates, allowing different local source paths
  and solver choices.
- **Through rails.** Abut two wrappers with a feed at the first one's left end.
  Compare one continuous supply site with independently required wings. Only the
  former can carry that feed across both wrappers without additional straps.
  Check the same case through another level and after a quarter turn.
- **Physical evidence.** Test split source diffusion, a substrate tap with no
  schematic device, two private rows joined outside, a via pad spanning a notch,
  a stack contacting two layers and a widened pin copy. Require the same verdict
  with and without incidental finishing metal on valid drawings.
- **Access.** Compare the tapered pump's four m3 records and separate m1 end
  before and after migration. Check two public sites, two bulk contacts and
  unchanged extraction points. Test both DAC supply wings and a split strap with
  a missing arm. Accept a notch. Reject a gap, corner-only connection or mixed
  layers within one site. Redraw the OTA at both finger counts on each PDK.
  Require one site and one contact in Stick and scripts. Subdivide a straight
  run and check that the same parent attachments remain possible.
- **Bank.** Check 37 sites per supply, then reorder the drivers, mirror the bank
  and rename a contributing instance while preserving the public names. Remove
  one feed and check the reported site. Forward the whole bank through two
  wrappers without changing a selector.
- **Grouped forwarding.** Compare expanded and explicit forwards at two bit
  counts, with an unrelated port added. Fail if one required site disappears or
  two members alias a single export. Check the inspector after mirroring.
- **Parent routing.** Extend the
  [solver experiments](physical_interface_checks.md#routing-to-a-site) to real
  pad constructors and a digital row. Include a narrow corner, a blocked band, a
  via straddling a subdivision and a case where filling a notch changes the
  legal pad. The OTA's U cannot hold even a bare via1 cut. Add a wider U that
  can. On both PDKs route a real parent to it through a wrapper with one arm and
  the crossbar blocked. Require a legal landing on the other arm, inspect the
  finished pad and cuts, and pass DRC and LVS. Block both arms and the crossbar
  to show that empty space inside the bounds cannot supply a landing.

### Separate projects

**Routing odd numbers of grid steps.** The contract concerns metal edges. A
strip can have legal edges while today's router cannot represent its centre.
Leave that routing change separate. Improving the router should expand the
offers it accepts without changing the language or stored strip.

A physical connection requirement plays the same role as a geometric
[matching intent](../../intents.md). A designer can require both supply columns
without proving that one would fail. Passing a simulation cannot waive a missing
feed. Feeding both establishes neither the voltage at each column nor the
performance of the circuit.

For
[electrical characterization](https://github.com/ledare-eda/ledare/pull/500),
explore a child-defined measurement of its environment applied both in its own
bench and to its instance in a parent session. Distinguish observed conditions
from declared limits. A setup time outside the observed range is
uncharacterized. Violating a declared minimum is a different result. Start with
passive waveform observations. Driving an impedance experiment needs a separate
analysis.

Once individual physical and electrical requirements have real uses, look for
recurring combinations that merit schematic presets like `precise_match`. A
preset should expand into requirements authors can already state separately.
Replacing it with that expansion should preserve obligations, measurements and
verdicts. Keep the source of each requirement for inspection. Leave the syntax
and where to write it open. The layout still chooses its physical sites.

For statistics, keep sample identity and correlation across analyses explicit.
The probability that an assembly works depends on shared variation, redundancy
and calibration. Do not derive a parent yield target from per-block figures.
Defer those projects, changes to supply excitation and EM policy, mandatory
neighbours, arbitrary attachment expressions and graphical editing.
