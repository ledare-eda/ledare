<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Explicit references in Ledare's authored languages

Status: implemented on 2026-12-23 in nine pull requests (#603, #604, #608, #609,
#629, #635, #636, #651 and #653), each a row of the
[order of work](#order-of-work). The text below is the proposal as approved, so
"today" describes `main` before the work. The decisions are in
[schematics.md](../../internal/decisions/schematics.md),
[specs.md](../../internal/decisions/specs.md) and
[routing.md](../../internal/decisions/routing.md), and the guides say how to
write each language. The [appendix](#appendix) has worked examples.

People review Ledare's files without knowing the languages by heart. A string in
a layout can name a net, a pin, a part, a port, a port group, a row, a site or a
landmark. Many names could plausibly be several of these.

```python
wire("tail", contacts(pair))
forward_group("XP", "bottom_plates")
contacts("input", "clk")             # In a script. Which one is the row?
site("X3.vdd", "left")               # A direction, or a name?
```

Today a reviewer has to remember each function's signature to answer. The
proposal has one test. **Can someone who does not know the function tell what
each name identifies?** Say it with a typed reference, a keyword or a value that
is already bound. Apply the test to every name. It is not enough that a name
happens to be unambiguous in one file, since the reviewer cannot know that.

Sometimes knowing the signature is not enough either. In the
[StrongARM schematic](../../../blocks/strongarm/strongarm.schi) the following
wire has the same spelling in two places.

```python
wire("M1.d", ["M3.s", "M1.d"])
```

The first occurrence names the net. The last names one particular drain. Both
names are right. The distinction matters when a reader follows the drain into an
extracted layout, where two points on one net can have different voltages.

```python
wire(net("M1.d"), [pin("M3.s"), pin("M1.d")])
```

Aim for a reviewer to see **what decision changed** in a diff and know what to
inspect in the drawing. Nobody needs to reconstruct a comparator layout in their
head. A graphical editor should be able to change one endpoint without inventing
a name, editing a distant binding or rewriting other connections.

## What should have a type?

Use a reference when an argument identifies a circuit object. Leave names on
declarations, keep values such as `"left"`, `"m4"` and `"one"`, and keep the
handles an author already has. Make each reader check the kind before looking up
the name. A keyword describes a role. A reference says what fills it.

| Proposed expression | What the reader resolves |
| -- | -- |
| `net("M1.d")` | One net in the current module or fixture |
| `pin("M1.d")`, `pin("X1.a")` | One device terminal or instance pin in that scope |
| `part("M1")`, `part("X1")` | One schematic part, either a device or a use of a child block |
| `port("inp")` | One port at the consuming boundary |
| `port_group("positive")` | One ordered schematic port group of the block being laid out |
| `dut_port_group("outputs")` | One ordered schematic port group of the DUT in a bench |
| `source("VDD")` | A fixture element eligible for a source role |
| `net("DUT/X1/mid")`, `pin("DUT/M1.d")` | An internal net or pin where a measurement accepts a path |
| `extracted_net("DUT/opb.t3")` | A net that only the extracted circuit names, including inside an extracted child |
| `site(pin("X3.vdd"), key = "left")` | Physical access on one placed pin, selected by its local key |
| `landmark("signal")`, `landmark_of(part("XC"), "signal")` | A published local line or a child's line transformed into this drawing |

The table shows the **result of resolution**. The expressions themselves carry
the kind and spelling until the appropriate scope is available. For example a
bench measurement can choose a fixture later, and a private cut can vary by
call. A procedural layout already has the circuit, so it can resolve a part
immediately. Keep the span of both the operation and its argument. Check the
same conditions at the same stages as today, including inactive variants.

Three details keep the rule reasonably small.

1. **Naming a net can help build it.** A schematic's wires, labels and pin
   assignments collectively establish connectivity. `net("tail")` is a typed
   name, with no side effect and no requirement for an earlier declaration.
   Check the resulting net once all endpoints are known. In a layout the circuit
   already exists and an unknown net is an error. Keep the existing
   [canonical name rules](names_and_terminals.md), including the check on which
   pin may name a dotted net. Never convert a pin to its net implicitly.
2. **Selectors have a receiver.** In `site(pin("X3.vdd"), key = "left")` only
   the sites of that pin are candidates for the key. Keep such keys,
   `only_sites` lists and names in a selected port's feed policy as strings.
   Likewise keep `child("dac").port_group("bottom_plates")` and
   `bench().response`. See [naming a site](#naming-a-site) for the keyword.
3. **Some arguments already have a language.** Keep row patterns such as
   `"M3 | M4"`, expressions over parameters, layer choices, quantity literals,
   result paths and lookup keys. A row pattern has its own parser and
   individually addressable members. Do not turn it into a list of calls. Keep
   the existing name grammar and
   [path parser](../../../ledare/circuit/references.rs).

Use one spelling per operation after migration. No optional string shorthand,
aliases for circuit names in declarative files, or general expression language
for constructing references. Use the existing script languages for computation.

## Reference types and operations

**Which values can the caller use interchangeably?** A transistor and a use of a
child block can both go into a list of parts. A measurement that requires a
fixture net cannot accept an extracted net. The fixture exists before
extraction, when that extracted net may have no name or counterpart.

| Reference | Scope and identity | Operations that use it |
| -- | -- | -- |
| `Part` | A path from the current scope, ending in the [shared device and instance namespace](../../../ledare/circuit/circuit.proto) of the owning module | Local part lists and keys, or descendant subjects where the operation accepts paths |
| `Pin` | One terminal of a device or pin of a child or fixture element, qualified by its owner | Wire endpoint, pin selection, or reading where eligible |
| `Port` | One name at the boundary being described, including a private cut | Symbol, port flag, physical exposure or guarantee as appropriate to the boundary |
| `Net` | One connection in a module or fixture | Wire, routing query or net measurement |
| `Source` | An independent voltage source of the selected fixture | Source role or source current |
| `PortGroup` | One group declared on this block | Read its members in a layout script or offer a mating end for each member |
| `DutPortGroup` | One ordered group of the selected DUT | Checked source association in `sources_for` |
| `ExtractedNet` | One net named only in the extracted circuit | Voltage in a look with the relevant extraction |

A path adds scope to a reference. Only operations that accept paths can enter a
child. A parent routing operation cannot use a measurement path to reach a
grandchild. A site, a line and a routing terminal carry physical information.
Keep their existing operations separate from the circuit references above.

A procedural layout gets either a device or a use of a child block from
`part(...)`. Only a direct child block supports `.port_group(...)` and selection
in a placement. Keep sources separate. No proposed operation takes a fixture
source as a schematic part. Keep `source("VDD")` distinct from the pin
`pin("VDD.p")` and the connected fixture net `net("vdd")`. Identical spellings
in two fixtures bind separately.

### Following a connection in a script

**Design for review.** Offer the following operations in procedural layouts
where the schematic is already available. These are additions to the proposed
language. Keep declarations in the other readers independent of lookup order.

| Starting point | Result | Reason |
| -- | -- | -- |
| `member.pin`, `member.net` on a child group member | `Pin`, and `Net` or `None` for the connection | The parent chooses the connection. An open pin has none, and tied members share one |
| `member.net` on the module's own group member | Its local `Net` | The group already establishes that the member is a port |
| `port(signal)` given a local `Net` | A `Port` reference to check at the consuming boundary | A computed net may be exposed only where it crosses |

In the last row, constructing the reference takes the net's canonical spelling.
Apply exactly the same boundary check as for a literal port. Reject a pin, an
open connection and a hierarchical path. A net of the enclosing circuit may
cross a private cut and still be internal to the outer block. Check each use
against its own boundary. Never let a successful private exposure count as proof
that the block can expose that net.

```python
inputs = matched_nets(net("inp"))
positive = expose(port(inputs.a), input_wire)
negative = expose(port(inputs.b), input_right.counterpart(input_wire))
```

This operation avoids `port(inputs.a.name)` in scripts. The schematic already
knows the pair, while the layout selects the two pieces. In declarative Stick
keep `port("inp")` and `net("inp")`. Refuse redundant `port(net("inp"))` there.
No reference changes kind implicitly.

Leave four other operations out.

- **`pin("XP.b0").net`.** No script in the repository needs it. A group member
  already gives its connection. It is also harder to review. The reader has to
  look up the net in the schematic, where `net("b0p")` states it. Adding it
  later breaks nothing.
- **`port("bias").net` on an unresolved port.** A script can construct a
  reference before it knows the boundary. The
  [layout plan](../../../ledare/layout/procedural/plan.rs) determines private
  cuts from declarations through `place_rows`. Use the known net to plan the
  wiring. A group member already has a connection in the schematic.
- **`part("XP").pin("b0")`.** One literal pin already has a canonical spelling,
  `pin("XP.b0")`. Repeated wiring in the examples gets the resolved pin from a
  group. Revisit this if scripts routinely assemble qualified pin strings.
- **Arbitrary field access in declarative references.** For example, a Stick
  contact set names its net and can separately select a pin. Replacing the net
  with `pin("XP.b0").net` would remove the independent check on that pin. Keep
  reference arguments literal so a graphical edit has one clear target.

Test the script operations on both arrays in the DAC comparator. Swapping the
two parent connections must swap the answers from `.net` without changing the
pin identities. An open member gives `None`.

## Does the layout create a port?

Consider a small part of a StrongARM.

```python
# Schematic, in ports
inp("inp", at = (20, 26))

# Layout, in interface
interface(
    ports = [expose(port("inp"), input_column)],
    guarantees = [reaches(port("inp"), to = "bottom")],
)
```

The schematic declares an input called `inp`. A parent can instantiate it and a
bench can drive it before there is a layout. The layout creates **physical
access** for that port. The guarantee uses the same port to find that access
after all entries have been resolved. It need not follow the entry in source
order. A missing exposure and a misspelled logical port are different errors.

| Condition | Example feedback |
| -- | -- |
| No port named `imp` | `imp` is unknown on this boundary. Did you mean `inp`? |
| `inp` exists but no entry supplies it | Show its declaration and the active interface. Suggest `expose` or `forward` |
| The column carries `inn` | Name the column, its net and the requested port `inp` |
| A forward and an exposure both supply `inp` | Point to both producers, including a group member's origin |

### Resolve the port at each boundary

A script can use the same `supply = port("vdd")` in a private interface and
again in the block's interface. Resolve each use separately. The private drawing
must have `vdd` crossing its cut. The block must declare `vdd` in its schematic.
Never cache the first answer on the reference.

Both kinds of resolved port support exposure, site selection and geometric
guarantees. Only the schematic declaration supplies a direction, role or
schematic group membership. Only the block declares `requires_from_parent`. Keep
these distinctions in the checks without requiring authors to choose a port kind
when writing `port(...)`.

Accept local net spellings in layout port references, including a net named by a
pin and a bus's brackets. For example, `port("M1.d")` can select a net crossing
a private cut. It still needs to pass the narrower port name and declaration
checks at a schematic boundary. A slash never selects a port through another
boundary.

A private drawing is the useful test of this explanation. It has no schematic of
its own. The [cut calculation](../../../ledare/layout/stick/frontend/parts.rs)
determines which nets cross its boundary from the circuit and the ownership of
devices, placements and metal. An internal net of the enclosing block can
therefore be a port of this drawing alone. Resolve `port("bias")` against that
cut. A reference alone must never cause a net to cross. Check each expanded call
separately, including a variant where the crossing disappears.

```python
ports = [
    expose(port("bias"), bias_column),
    forward(pin("XD.vss")),
    forward_group(part("XD"), "bottom_plates"),
]
```

These three operations produce entries on the same boundary. An exposure names
its destination and supplies access. Forwarding names the source and gets the
destination from connectivity. Preserve the
[whole-forward rule](physical_interface.md#private-subcells). Re-exposing
identical metal still ends a forwarding chain.

**Rename the declaration from `port` to `expose`.** Physical interfaces shipped
with `port("inp", input_column)`. With `port("inp")` as a reference the same
word would mean both "declare access" and "this names a port". A reviewer would
have to count arguments to tell. The spelling `expose("inp", input_column)`
would make the name look like a new declaration. Keep one meaning for `port`
across exposure, geometry and wiring requirements. Named sites follow the same
form, `expose(port("vdd"), sites = {"left": vdd_left, "right": vdd_right})`.

This changes the spelling in [physical interfaces](physical_interface.md) and
nothing else. Preserve ownership, site identity, default selection, optional
access and attachment checks.

### Naming a site

A site key is a name that the child's author chose. Most are `"left"` or
`"right"`, so they read as directions.

```python
site(pin("X3.vdd"), key = "left")  # The site that X3's author named "left".
edge_part(vdd_run, "left")         # The left edge of this drawing.
```

Without the keyword the two calls have the same shape and their strings mean
different things. The key can even mislead. It is stable when a child is
mirrored, so the site named `"left"` then stands on the right.

Require `key =` on `site` in Stick and scripts. Omit it where the pin has one
unnamed site, as today. Keep the other places that already say what they take,
which are `reaches(..., site = "left")`, `only_sites = ["left"]`, the keys of
`sites` and `.port("vss").site("left")` on a placed cell.

## Should a join repeat its net?

[Stick](../../stick_format.md) checks that the net on a wire, rail or strap
agrees with each of its joins. Compare these candidates.

```python
wire(net("outp"), outp_gates, gate(latch, net("outp")))
wire(net("outp"), outp_gates, gate(latch))
```

Use the second form for all three owners. A join describes how to connect the
owner's net. It has no independent electrical identity before binding. A contact
set can stand alone and has a net of its own.

```python
wire(net("tail"), contacts(pair), contacts(tail_row))
column(net("ibias"), centred_on = contact_set(pair, net("tail")))
```

The second line is a layout fragment inside a column list. Centring the bias
column on tail contacts does not join the two nets. Another use of a
`contact_set` is selecting the actual contacts to mate across a seam.

### How much is redundant?

I parsed the declarative `.stk` files under each project's `blocks/` as Python
syntax trees. For each `contacts` and `gate` I found the enclosing `wire`,
`rail` or `strap`, removed argument two, then restored it from the owner's first
argument. I compared trees without source locations, including conditional
branches, nested selections, labelled joins and bracketed lists. Each call
counted once before variant expansion.

| Source snapshot | Files | Wire | Rail | Strap | Total |
| -- | -: | -: | -: | -: | -: |
| Ledare `bfa13e2e4` | 22 | 548 | 104 | 167 | 819 |
| Downstream ADC `55beaf2` | 17 | 1,438 | 89 | 36 | 1,563 |

All 2,382 arguments were identical literals. All 39 trees round-tripped,
including 34 calls with `cuts`. This establishes that those sources can be
rewritten mechanically. It says nothing about a later edit. The framework's
[negative fixtures](../../../ledare/layout/stick/frontend/check_fixtures/nets.stk)
deliberately violate this rule. Running the rewrite blindly on a broken file
could hide a real error.

### The mistake the repeated name catches

I tried a pair of edits to the [buffer](../../../blocks/buffer/buffer.stk). Its
two inverters both contribute pins to both supply tracks. Start with one
deliberate cut choice on the positive supply. The fragments omit the unchanged
layer and edge arguments.

```python
wire(net("vdd"), contacts(stages, cuts = "one"))
wire(net("vss"), contacts(stages))
```

Exchange just the joins. The proposed spelling leaves two plausible wires.

```python
wire(net("vdd"), contacts(stages))
wire(net("vss"), contacts(stages, cuts = "one"))
```

I replayed the buffer's declaration, row placement, expansion and draw actions
on scratch copies on GF180 and Sky130. To model inherited nets I wrote the new
owner's name into each join before giving it to today's tools. I also ran the
unchanged buffer as a control. For pin filters I passed the raw pin names that
today's reader accepts.

| Edit | Result on both PDKs |
| -- | -- |
| Exchange joins with the original explicit names attached | Both fail the [net agreement check](../../../ledare/layout/stick/frontend/checks/joins.rs) at declaration time |
| Exchange joins and rebind to the destination | Both drawings succeed. Expansion moves the single-cut instruction from `X1.vdd` and `X2.vdd` to `X1.vss` and `X2.vss`. Drawn GDS changes |
| Select `only = [pin("X1.vdd"), pin("X2.vdd")]` on the original join | Same drawn GDS bytes as the unfiltered single-cut request |
| Carry those selectors to ground while rebinding | Rejected at declaration time. Both pins belong to `vdd` |
| Rename the whole positive supply wire to ground and rebind its join | Rejected because the existing buffer loses its `vdd` pin |

On each PDK the drawn circuit protobuf was byte-identical across all four
successful cases. The buffer cell itself had 16 via3 cuts in the control and 14
in each modified drawing (GDS layer/datatype 40/0 on GF180 and 70/44 on Sky130).
Even the total cut count misses which supply changed. Compare the expanded via
names as well as the drawing.

These were construction tests. They did not run DRC, LVS or sign-off.
Connectivity alone cannot establish which landing the designer wanted to change.
A future editor should make it easy to inspect the actual affected pins. A site
key such as `"left"` can exist on both nets and gives no equivalent protection
to a specific pin.

### Decision and cost

Make the net explicit **once per route** in declarative Stick. A reviewer can
see the changed cut choice on the two supply wires above. Swapping two otherwise
identical unqualified joins on the same row makes no change. The real loss is a
diagnostic on moving a join with a different row, selector, label or technique.
A valid destination can silently change the affected pins. A join still fails
where its row or half has
[no contact of the new net](../../../ledare/layout/stick/frontend/checks/sets.rs),
so the silent case needs both nets on the same row, as the buffer's two supplies
are. That risk remains for hand edits. Accept that cost. Do not add a second
spelling or an optional `expect` assertion to a join.

Use the existing pin selectors when a decision belongs to a particular endpoint.
For example, a cut choice on X3 follows that pin even if the row grows. Copying
these joins to another supply fails the pin check.

```python
wire(
    net("vdd"),
    contacts(stages, without = [pin("X3.vdd")]),
    contacts(stages, only = [pin("X3.vdd")], cuts = "one"),
    layer = "m4",
)
```

Changing the selection from a pin to a site should be a local edit. Change both
filters together to preserve the partition.

```diff
-    contacts(stages, without = [pin("X3.vdd")]),
-    contacts(stages, only = [pin("X3.vdd")], cuts = "one"),
+    contacts(stages, without = [site(pin("X3.vdd"), key = "left")]),
+    contacts(stages, only = [site(pin("X3.vdd"), key = "left")], cuts = "one"),
```

This assumes an ordinary left site. To add an optional site, use just `only`
alongside the default join. The default already omits it.

### Binding and editing rules

- In a route declaration bind `contacts` and `gate` to the enclosing wire, rail
  or strap before expansion. Walk through halves, lists, `inner`, `outer`,
  labels and cut options. A label names the bound occurrence. Reusing the label
  in a statement cannot rebind it. Reject a join without a route. Keep net
  checks on columns, vias, rails and every independently named endpoint. Never
  search for a suitable net.
- Keep `contact_set(row, net(...))` explicit in all contexts. A script's
  `contacts(row, net(...))` also stays explicit. It returns actual terminals
  before the script may even have decided which wires to build.
- In an editor distinguish **move** from **reconnect**. Preserve the resolved
  pins on a move or refuse the move. For a reconnect show the old and new nets,
  affected endpoints and cut choices. Never carry a selection onto a different
  net during a format, reorder or migration. A source comparison tool can show
  those same differences next to a text diff.
- Keep the buffer swap as a regression for the affected endpoints. Also test a
  copied join between unlike rows and a changed `when` that activates a
  different row definition. Adding a cut option must never change how a join
  binds.

### Selecting joins on an existing route

In declarative Stick both `contacts` and `gate` take their net from the route.
In a strap declaration they request joins. In
[`between_joins`](physical_interface_checks.md) they select existing joins on
the named route. Suppose the left half of a row has one bias contact facing its
gate strap.

```python
# In straps
bridge := strap(net("ibias"), contacts(bias), gate(bias)),

# In interface.ports
expose(port("ibias"), between_joins(
    bridge, gate(left(bias)), contacts(left(bias)),
)),
```

Both selections inherit `ibias` from `bridge`. An independent
`contact_set(left(bias), net("ibias"))` can also supply the contact endpoint.
Check its explicit net and the exposed port against the route. Changing the port
cannot rebind either selection. Allow endpoint filters, including `inner` and
`outer`. Reject `cuts`, `head_cuts`, `continues` and new join labels (`:=`)
inside the selection.

Require exactly one continuous path between the selections on the named route.
Keep the endpoints and connecting pieces from
[strap expansion](../../../ledare/layout/stick/expansion/joins.rs), including
facing pairs on a row strap and junctions on a diode strap. A list of stops
along one line cannot describe every strap. Here the path is the direct drop to
the gate. If the contact faces no gate, accept the drop to its junction and the
bus from there to the selected gate when that path is unique. Exclude side
branches and never follow another route on the same net. Report missing
connections, competing endpoint pairs or multiple paths for one pair.

Test both diode paths and a row strap with two separate links. Check that
selection leaves the route, vias and cut choices unchanged. Also test a mirrored
row, a second matching pair, a missing gate and an exposure on the wrong net.

## Language inventory

The proposed boundary is circuit references in the authored formats. Operations
that already identify a particular object by a handle, receiver or specialised
syntax can keep doing so.

| Reader | Change | Keep |
| -- | -- | -- |
| [Drawn schematic](../../schematic_format.md) | Nets on wires and labels, pin endpoints and positions, references in symbol lists, complements and intents | Part and port declarations, coordinates, symbol art, child lookup |
| [Schematic script](../../schematic_scripts.md) | Pin assignments take nets, intents take the kinds they check, symbol port lists take ports | Computed names, child records, instance keyword names, `no_connect()` |
| [Stick](../../stick_format.md) | Route nets, contact sets, filter pins, technique subjects, device keys such as `turned`, physical ports, local port groups and placement references | Pattern syntax, layout handles, bracket and selection semantics |
| [Layout script](../../procedural_layouts.md) | Explicit nets for contact queries, typed pin filters, exposures, port groups and circuit subjects. Rows and frames passed as values | Placed objects, names on declarations, routing terminal sources and script control flow |
| [Bench](../../bench_format.md) | Fixture ground, wires, labels, driver child, measurement roles, grouped source bindings | Element declarations, fixture handles, condition formulas and values |
| [Spec](../../bench_format.md#a-spec) | DUT input ports in steered states and activities | Measurement handles, result fields and map keys, test names, requirement paths |
| [Look](../../looks.md) | Voltage and current operands, mismatch masks, inline and altered measurement roles | Query names, selectors for tests and activities, simulation labels, existing path and extracted net semantics |

### Schematics and scripts

Use `part("M1")` for one member of a matching group. A symmetric pair still
takes two parts, and an exclusion between nets takes two nets. Rename the symbol
geometry constructor to `symbol_pin` in both schematic readers.

```python
pins = {
    port("a"): symbol_pin((-3, 0), "left"),
    port("y"): symbol_pin((3, 0), "right"),
}
intents = [
    symmetric(part("M1"), part("M2")),
    precise_match([part("M1"), part("M2")]),
]
```

These are independent fragments from the
[inverter](../../../blocks/inverter/inverter.schi) and
[preamp](../../../blocks/preamp/preamp.schi). Preserve the distinct declaration
keys in `parts = {"M1": ...}`. Resolve typed keys before checking uniqueness. In
declarative dictionaries allow only the expected literal reference constructor
in such a key position. In scripts give references equality and hashing by kind
and canonical spelling within the scope that consumes them. Use the full path
where accepted. Keep script keys independent of source spans and the way a
lookup was written. Resolve a port key anew at each consuming boundary. Keep
references distinct from strings. No implicit conversion during lookup.

Carry these distinctions through both schematic readers, wherever they support
the operation.

| Example | What the reference selects |
| -- | -- |
| `names = {port("inp"): "+", port("inn"): "−", port("clk"): ""}` | The [StrongARM symbol](../../../blocks/strongarm/strongarm.schi) renames or hides the displayed labels. The keys select ports. The text stays literal. |
| `clock("clk", complement = port("clkb"))` | Declare one clock and refer to its complement. Permit the [later declaration](../../../blocks/dac_comparator/dac_comparator.schi.star) of the second clock. |
| `forward_biased(pin("MN.d"), why = ...)` | Name the [buck stage's junction](../../../blocks/buck_stage/buck_stage.schi) with a single pin reference. Require a local MOSFET drain or source. Preserve the device and terminal separately in the circuit. |
| `aging_critical(part("MN"))` | Select the device as a whole. |
| `outn = no_connect("spare")` | A script declares the open net's name here. Keep the string and the unnamed `no_connect()` form. |

For [generated arrays](../../../blocks/cdac/cdac.schi.star), construct the
spelling first. Keep computed device names on declarations.

```python
for k, bit in enumerate(bits):
    capacitor("C" + bit, "mim", a = net("top"), b = net("b" + bit), multiplier = 1 << k, **unit)
```

This revisits the
[decision to use string nets in scripts](../../internal/decisions/schematics.md).
There is still no preliminary `top = net("top")` declaration. A script can use
loops and helpers to compute the name before supplying a reference.

### Choosing references in Stick formulas

A [voltage divider](../../../blocks/voltage_divider/voltage_divider.stk) uses
three or four resistors depending on its parameters. The choice changes the
units turned upside down and the nets that need a minimum width. Keep one row
and one width statement.

```python
# In resistors(...)
turned = [part("R0"), part("R2")] if two_below else [part("R1")]

# In statements
min_width(
    (
        [net("bottom1"), net("out"), net("top1"), net("vin"), net("vss")]
        if two_below
        else [net("out"), net("top1"), net("vin"), net("vss")]
    ),
    p().wire_width,
    when = gf180,
)
```

**Select among literal references.** Extend the
[formula reader](../../../ledare/file_format/formulas/tree.rs) only where
[Stick's signatures](../../../ledare/layout/stick/frontend/document.rs) already
take formulas over circuit names. Keep the call and its span for each literal. A
conditional or an exhaustive table chooses a whole value. Keep table keys as
strings. For example, a shield could select its supply with
`by = {"gf180mcuD": net("vss"), "sky130A": net("vdd")}[pdk()]`. In a dictionary
of angles the keys themselves select parts.

| Position | Allowed result |
| -- | -- |
| `shield` subject and `by` | One `Net` each |
| Both sides of `spacing`, net lists in `allow_min_space`, `no_widening`, `no_end_pads`, `min_width` and `single_cuts` | List of `Net` |
| `same_metal`, `allow_unrelated_conductors` | List of `Part`, including permitted descendant paths |
| `cells` mirror list and the half-turn list form of `turned` on rows | List of local `Part` eligible for the row |

Keep named list formulas, including the
[conditional mirror list](../../../ledare/layout/stick/frontend/variant_fixtures/cells.stk).
The same fixture turns X1 a half turn in one variant and leaves it alone in the
other. On `cell` use the angle zero for that second case.

```python
mirrored = [part("XP")] if p().doubled else []

# In rows
arrays := cells(
    "XP | XN" if p().doubled else "XP XN",
    mirrored = mirrored,
    turned = {part("XP"): 90 if p().doubled else 270, part("XN"): 180},
),
again := cell(part("X1"), turned = 180 if p().doubled else 0),
```

- Type-check every branch before choosing a variant. Require one reference kind
  and shape throughout. Infer the element kind of `[]` from the other branch or
  consuming slot. Keep `None` only where already optional.
- Follow [evaluation and table rules](../../stick_format.md#formulas). Check
  membership in the circuit and row for the chosen value of an active entry. A
  misspelt kind fails even on an inactive branch. A net present only in the
  larger variant need exist only where selected.
- Keep each name literal. Reject `net(p().name)`, a raw string branch mixed with
  references, and conditionals inside list elements. A named list describes a
  selection. Keep single circuit names at their use, with no scalar reference
  aliases. Do not extend ordinary string or quantity formulas with reference
  operations.

### What a script gets back

A script should be able to pass the result of a lookup straight to the next
operation. Keep a string for spelling a new name. Return a reference when the
answer identifies a circuit object in the caller's scope.

The [DAC comparator](../../../blocks/dac_comparator/dac_comparator.schi.star)
instantiates the same [array](../../../blocks/cdac/cdac.schi.star) twice. At the
first step there is only one list of bottom plates. Nothing about the array can
tell us which side of the comparator we will wire.

```python
# Schematic script
array = child("dac")
plates = [member.name for member in array.port_group("bottom_plates")]

for name, side in [("XP", "p"), ("XN", "n")]:
    instance(
        name,
        array,
        top = net("top" + side),
        vss = net("vss"),
        **{b: net(b + side) for b in plates}
    )
```

The dictionary unpacked with `**` supplies keyword names on the selected child.
The values are nets of the parent. Read the resulting connections before
placement in a layout script. This is a procedural sketch of the assembly drawn
in [Stick](../../../blocks/dac_comparator/dac_comparator.stk).

```python
xp = part("XP")
positive = xp.port_group("bottom_plates")
negative = part("XN").port_group("bottom_plates")

def plate_contacts(arrays, member):
    if member.net == None:
        fail("open plate %s" % member.pin.name)
    return contact_set(arrays, member.net, only = [member.pin])
```

| Expression | First positive plate | First negative plate |
| -- | -- | -- |
| `member.name` | `"b0"` | `"b0"` |
| `member.pin` | `pin("XP.b0")` | `pin("XN.b0")` |
| `member.net` | `net("b0p")` | `net("b0n")` |

For the supplies the two pins `XP.vss` and `XN.vss` give the **same**
`net("vss")`. A net alone cannot tell the contact selector which side to use.
Keep both records in a tied group. Keep the pin and give `None` for an open
member under the existing
[connectivity rules](../../../ledare/circuit/port_groups.rs). Preserve the
exception for named single-pin testbench nets. Mirroring XP changes neither
order nor identity. Extend the
[existing tests](../../../ledare/layout/procedural/words_tests.rs) to pass the
results to operations and use them as dictionary keys.

### A child block in a circuit is a part

Use `part` wherever Stick or a layout script takes a schematic part reference.
Replace the
[layout script's standalone `instance("XP")` lookup](../../../ledare/layout/procedural/words.rs)
with `part("XP")`. Keep the schematic script's `instance(name, array, ...)`
declaration. It creates one use of the child, with its own wiring.

| Expression | What it gives the caller |
| -- | -- |
| `child("dac")` in the schematic script | The [child selected by parameter field](../../../ledare/schematic/procedural/values.rs), with its local port descriptions |
| `part("XP")` in the assembly's layout script | The positive array in this circuit, including its connections to parent nets |
| `part("XN")` in that script | A different part built from the same child |
| `part("M1")` in the comparator's layout script | A transistor in the comparator |

In a layout script resolve the path from the current module at the call. Report
an unknown part there. Return the specific kind found. Both a device and a child
block can be passed directly to operations taking a part. Of these parts only
direct child blocks have `.port_group(...)`. For `part("M1").port_group(...)`
explain that M1 is a transistor and that port groups belong to blocks.

This distinction concerns what operations a value supports. It requires no
inheritance mechanism in the implementation. Give a part one identity within its
module. For example, `{xp: "positive"}[part("XP")]` must succeed. There is no
second reference to obtain through `xp.part`. The schematic reader can still
defer resolution while the circuit is being declared.

### Which block owns a port group?

The [DAC comparator](#dac-comparator) forwards one group from each array and
promises access to the resulting positive and negative inputs. The assembly
chooses how to group those inputs.

```python
ports = [
    forward(pin("XP.top")),
    forward_group(part("XP"), "bottom_plates"),
    forward_group(part("XN"), "bottom_plates"),
]
guarantees = [
    reaches(port("topp"), to = "bottom"),
    reaches(port_group("positive"), to = "bottom"),
    reaches(port_group("negative"), to = "bottom"),
]
```

`part("XP")` selects the child whose group key follows. The local
`port_group("positive")` selects a group on the assembly. It remains meaningful
if the assembly renames or regroups the forwarded ports. Never infer one group
from the other. A `without` list on `forward_group` still names members of the
selected child group.

Replace `reaches_group` with this second form of `reaches`. Its argument
distinguishes one port from a whole group. Keep the
[existing expansion](physical_interface_checks.md) with only `to` and `when` on
the group form. Require one site per member, check duplicates across individual
and expanded promises, and name the group and member on failure. A private cut
has no local schematic group. It can forward a child's group. A group is never a
single net, pin or port.

In a layout script `port_group(name)` always reads the enclosing block's
schematic. A private subcell can use that information to plan its rows. Check
the owner again when applying a guarantee. For example, even if
`positive = port_group("positive")` succeeded at the top level and every member
crosses the cut, reject `reaches(positive, to = "bottom")` in the private
interface. Suggest individual promises on its cut ports.

The result is an immutable `PortGroup`. Its `.name` is the group key. Compare
and hash by kind and name within the block. Preserve iteration, length and
positive and negative indexing in declaration order. A slice returns a plain
list of members. Even `positive[:]` is unequal to `positive` and cannot stand
for it in a guarantee.

Keep `xp.port_group("bottom_plates")` as a list of member records on XP. Across
the block's own records and those read through `part` or `child`, `.name` is the
local port spelling and `.complement` and `.group` are local strings or `None`.
See [the connection fields](#what-a-script-gets-back) for what wiring is
available at each stage. The two-argument schematic `port_group(name, ports)`
remains a declaration. A [bench](#bench-roles) identifies the DUT separately.

### How far a part reference reaches

Keep paths for operations that already accept them. For example, a parent can
[describe a matching group two levels down](../../../ledare/tests/stick_block_test/over_precise_outer.stk.star)
or a look can
[vary one DUT resistor](../../../ledare/tests/look_test/masked.look).

```python
# Layout script
members = [part("X3/X1/M1"), part("X3/X1/M2")]
same_metal(members, coverage = "equal")

# Look
monte_carlo(bench().delay, samples = 8, only = [part("DUT/R1")])
```

Walk the schematic through a child block at each intermediate component. Report
the first missing component or attempt to descend through a device. Compare the
full path, so two placements of the same block have distinct members. Check the
operation's own rules afterwards, including placement and group membership for
`same_metal` and `allow_unrelated_conductors`. In a look resolve from the
selected fixture and preserve the existing subtree semantics of `only` and
`without`.

Suppose a wrapper XW connects its child XP's `b0` to an internal net `b0p`. What
could `part("XW/XP").port_group("bottom_plates")[0].net` return to XW's parent?
There may be no corresponding net there. Reject the group lookup and direct the
author to the interface of XW. Apply the same direct-child rule to placement,
orientation and placed geometry. A private layout partition introduces no new
schematic path component.

### Placing one cell or a row

Today `cells(upper(), mirrored = ["upper"])` names a private subcell with a
string. It is no schematic part, so `part("upper")` would be wrong and none of
the other kinds fits. With one cell in the row there is nothing to select and no
need for the name. A lone `cells("XC")` has the opposite problem. It names a
part, and looks like a row pattern.

Use `cell` for one selected child and `cells` for a pattern or collection. Both
declare a [row of cells](../../stick_format.md#rows-of-cells) and supply the
same row handle to contacts and tracks. In declarative Stick the following are
row entries.

```python
upper_row := cell(upper(), mirrored = True, turned = 90),
comparator := cell(part("XC"), mirrored = True),
arrays := cells("XP | XN", mirrored = [part("XP")]),
```

A diagram's private subcell still stands alone in its row. Migrate
`cells(upper(), mirrored = ["upper"])` to `cell(upper(), mirrored = True)`. Keep
`above`, `below` and conditions on the row. For one cell, `mirrored` is a
boolean and `turned` takes 0, 90, 180 or 270 degrees. Omission or `None` selects
false and zero respectively. Mirror before turning. In a diagram both scalar
arguments are formulas.

A script supplies the row name first. Give `cell` a direct child part or a bound
private call. Use `subcell(pair)` even for `def pair():`. The bare function and
a bound call are different Starlark values. Allowing both to select the same
cell would give one placement two different dictionary keys. Reject bare
functions in rows, orientation selections, landmark lookups and `placed.cell`.
The diagram's `upper()` above already denotes a call.

Bind the subcell's arguments separately so even a parameter called `mirrored`
remains available to its author. Orientation affects only placement.

```python
middle = subcell(slice, 1)
placed = place_rows([cell("row", middle, mirrored = True)])
drain = placed.cell(middle).port("d1").site()
```

Alternatively, place
[several slices beside X3](../../../ledare/tests/script_layout_test/sliced_row.stk.star)
in one row.

```python
middle = subcell(slice, 1)
x3 = part("X3")
placed = place_rows([cells(
    "row",
    [subcell(slice, 0), middle, subcell(slice, 2), x3],
    mirrored = [middle],
)])
drain = placed.cell(middle).port("d1").site()
ground = placed.cell(x3).port("vss").site()
```

In both languages `cells` keeps the pattern grammar. Scripts can also pass a
list of cell selections and retain the existing `"|"` axis marker and
[restrictions on mixed rows](../../procedural_layouts.md#subcells). Use a list
for `mirrored`. Keep both forms of `turned`. A list turns each selected member
180 degrees. A dictionary gives each member's angle of 90, 180 or 270 degrees,
as in `turned = {middle: 90, x3: 180}`. Select members by the same part or
private handle as in the row. Reject duplicates and selections outside the row.

Migrate a fixed single child to `cell`. In a diagram flag a lone literal
`cells("XC")` and suggest `cell(part("XC"))`. A pattern formula may select just
one member. In scripts accept any valid pattern or list even at length one,
since a generated value and a literal have the same representation. Reject a
single handle passed directly to `cells` in either language.

Use the canonical cut name (`Called.name`) after argument binding and default
elision for equality, hashing and placement lookup within the block. This keeps
`-0.0` and `0.0` distinct wherever the cut names distinguish them. For
`def slice(i)`, `subcell(slice, 1)` and `subcell(slice, i = 1)` must select the
same member and work as equivalent dictionary keys. A different index selects a
different cut. Keep the generated name for diagnostics.

### Rows and frames in scripts

A script names a row by repeating a string. In `gate("input", net("inp"))` the
first argument could still be a row, a net or a port. Pass the row itself.

```python
input_row = row("input", "M1 M0 | M0 M2", sd = "up")
precharge_row = row("precharge", "M3 | M4", sd = "down")
place_rows([input_row, precharge_row], gaps = [exact_gap(input_row, precharge_row, 0)])

[inp_gate] = gate(input_row, net("inp"))
clk = contacts(precharge_row, net("clk"))
```

Stick already does this with labels, and this section changes nothing there. A
label can still be used before its declaration. A script runs from the top down,
so a row must be bound before its first use. That costs nothing in expressive
power. Only a ring's bottom rail takes another row, the top rail above it.
Everything else that names one comes later, in the arguments of `place_rows` or
in the wiring.

| Words | Takes |
| -- | -- |
| `contacts`, `gate`, `bound`, `rail_bound` | A row |
| `keep_clear` | A row, and optionally another as `through` |
| `ring` on `rail` | A rail |
| `align` on `place_rows`, `alike` | Rows, in tuples |
| `axis` on `frame` and `top_to_bottom` | A row, or a `mirror_y` correspondence by its name |
| `contact_set`, `left`, `right` | A row of cells. The first also takes one of its halves |
| `exclude_fill`, `images` on `frame` and `place_rows` | Rows |
| `least_gap`, `exact_gap` | Two neighbouring rows, or two frames |
| `landmark_of` | A row of one cell, as [today](../../../ledare/layout/procedural/interface/line_words.rs) |

- **Keep the name as the first argument of the declaration.** Starlark cannot
  see what variable holds a value, and the name is part of generated names, pin
  keys and diagnostics. The author writes it twice, once as a string and once as
  a variable. Give a row and a frame `.name` for building other names, as in
  `via(row.name + ".drop", ...)`.
- **Pass rows into helpers.** A helper that names a row by its string today
  takes the row as an argument. For generated rows keep a list or a dictionary.
- **Reject a string** where a row is expected, and list the drawing's rows. A
  row of another drawing cannot get in, since a private subcell call takes no
  layout objects. Reject a row that `place_rows` did not take where the word
  needs placed geometry.
- **Keep physical keys as strings.** `support("precharge.MD3.d")` and the keys
  of `placed.pins` name one piece of placed metal.

### Passing circuit references to private subcells

The [subcell run](../../../ledare/layout/procedural/host.rs) keeps the block's
schematic and changes which cut it draws. A caller can therefore pass a circuit
reference by kind and canonical name. The receiving run has enough information
to perform the same lookup. A routing terminal, by contrast, belongs to one
drawing. Its net can cross this boundary even though its geometry cannot travel
as an argument.

For example, the [turned capacitor tiles](#turned-capacitor-tiles) can take
`subcell(unit, part("CL"), 90)`. The receiving function can use the part
directly as a key in `turned`. Likewise `subcell(feed, member.net)` can pass a
connected member's net without converting it to text and back.

| Argument | What the next run receives |
| -- | -- |
| `Net`, `Pin`, `Part` | Recreate the reference from the block's schematic, including any permitted part path. Recompute the kind of part and any requested connections there. |
| `Port` | Recreate the unresolved local name. Check membership at the boundary that consumes it. |
| `PortGroup` | Look up the group on the enclosing block. Its members and their connections come from that run's circuit. |
| Existing scalar values, flat lists and tuples | Keep the [argument rules](../../procedural_layouts.md#subcells). Allow the five reference kinds as scalar elements too. Preserve order and distinguish a list from a tuple. |

Keep the argument set closed. Reject dictionaries, nested collections, member
records, functions as data, bound subcell calls and layout objects such as rows,
placed cells, terminals, sites and lines. Name the offending argument and, for a
collection, the element. A reference confers no ownership. Only the declarations
determine the cut. Passing a part cannot let a second subcell place it, nor does
passing a net make it a private port.

**Recording and replay.** Extend the
[host argument representation](../../../ledare/procedural/calls.rs) and the
`PlainValue` oneof in [part.proto](../../../ledare/layout/model/part.proto) with
distinct alternatives for the five kinds, each carrying the canonical spelling.
Keep existing field numbers and encodings. Let the layout host recognise
references at binding and reconstruct them at
[call entry](../../../ledare/procedural/run.rs) using the same constructors as
the script. The shared host stores just the kind and name and delegates lookup
to the layout host. Never evaluate saved text as code.

Propagate errors through both steps of replay. In `Called::of_part` and
`plain_of` reject a missing argument value or an absent or unknown oneof kind.
Only the explicit `none` alternative represents `None`, as for an open
`member.net`. During allocation in `call_entry`, report a failed reference
lookup before running the function. Identify the call, argument and any element
index in both steps.

**Call identity.** Preserve
[argument binding and cut naming](../../../ledare/layout/procedural/calls.rs).
Write a reference as its constructor around the existing encoding of its name as
a string. The parentheses distinguish a reference from even a string that looks
like its constructor. Escape dots and slashes inside the spelling as usual. Use
the recorded arguments for replay.

| Call in the script | Cut name |
| -- | -- |
| `subcell(pair)` | `pair` |
| `subcell(unit, "CL", 90)` | `unit(CL,90)` |
| `subcell(unit, part("CL"), 90)` | `unit(part(CL),90)` |
| `subcell(unit, "part(CL)", 90)` | `unit(~part~28CL~29,90)` |
| `subcell(feed, net("M1.d"))` | `feed(net(~M1~2ed))` |
| `subcell(feed, pin("M1.d"))` | `feed(pin(~M1~2ed))` |
| `subcell(check, part("X1/M1"))` | `check(part(~X1~2fM1))` |

Keep the 120-character limit on the encoded name. Check it at `subcell`. Calls
with no arguments retain their existing names and empty argument records. A
migrated argument that changes from a string to a reference deliberately changes
the cut name. Update diagnostic fixtures and generated name lookups accordingly.
A subcell is flattened before GDS export.

For default arguments use an exact, kind-preserving constructor representation
such as `net("vdd")` for the
[host's default comparison](../../../ledare/procedural/calls.rs). Use it
consistently for an explicit value obtained by lookup and a literal. Thus
`def feed(signal = net("vdd"))` binds identically for `subcell(feed)` and
`subcell(feed, net("vdd"))`. Keep the existing restrictions on eliding mutable
or inexact defaults.

### Looking up a placed cell

Use `placed.cell(...)` for geometry in a particular placement. The same `x3`
above can answer wiring questions before placement and select geometry
afterwards. Check that the selected child occurs in the placement. Reject a
transistor here even though it is a part. Conversely a private call can have
geometry without any corresponding circuit part.

This replaces `placed.instance(...)`. Keep the
[visibility rules](physical_interface_checks.md#resolving-private-interfaces).
The key to `placed.cell(x3).port("vss")` belongs to the selected child. For
`placed.cell(middle).port("d1")` it belongs to the selected private cut. Keep
both keys as strings, even if a net of the same name exists locally. A schematic
pin can give access at several sites. A key in `placed.pins` can describe a
particular capacitor foot. Keep those physical keys intact.

For `landmark_of`, select a direct block with `part("XC")`. For a private cell
use its single-cell row handle in a diagram, `landmark_of(kc, "signal")`, or its
bound call in a script, `landmark_of(middle, "signal")`.

### Moving from strings to references in scripts

Change both ends of each flow together.

- Give the block's own `port_group(...)` records a `.net` for the local port's
  net. Keep `.name` for spelling. A child description from `child(...)` has no
  parent net. Its local names, including a complement or group key, stay local.
- Return a `Net` from each connected instance member, each
  [placed pin](../../../ledare/layout/procedural/rows.rs) with a net and each
  [routing terminal](../../../ledare/layout/procedural/handles.rs), including
  results of `contacts`, `gate` and `terminal`. The same connection must give
  equal keys through every route. Keep terminal `.source` as a physical key. In
  the [CDAC](../../../blocks/cdac/cdac.stk.star) compare the collected drop keys
  with `[member.net for member in port_group("bottom_plates")]`. Preserve the
  intentional sort by spelling separately from the group's declaration order.
  Sort by `.name` where needed. A reference does not imply a physical order.
- In the [double tail](../../../blocks/double_tail/double_tail.stk.star),
  `inputs = matched_nets(net("inp"))` gives two nets. Pass `inputs.a` directly
  to `gate(input_row, inputs.a)`. Keep `gate` and `contacts` results as routing
  terminals. Do not wrap a reference a second time.
- Make references immutable and usable in ordinary script lists, tuples and
  dictionaries, including at the top level. Give each reference its canonical
  spelling as `.name`. Two ways to obtain the same net must give equal keys. A
  pin and its identically spelled net must remain distinct. Preserve a list of
  members or key by pin if ties matter. Key by net only when grouping by
  connection is intended.
- In [procedural rows](../../../ledare/layout/procedural/rows.rs) use
  `rail("tie", net("vss"))`. Keep the row label. Select parts in both forms of
  `turned` on resistors, capacitors and capacitor units. In
  [script statements](../../../ledare/layout/procedural/stating.rs) apply the
  same argument kinds as in [Stick](#choosing-references-in-stick-formulas) for
  spacing, widths, end pads, shielding and matching. In a Stick `mirror_x`,
  `mirror_y` or `half_turn`, use `Net` for both sides of the `nets` dictionary.
  Keep column handles in the [columns dictionary](#strongarm).

**A migration that can quietly change a drawing.** The downstream SAR logic
chooses a half-width using membership in a list of supplies. In a Python replay
of that helper with stand-in reference values, the inputs `vdd`, `vss` and `clk`
gave 1,000, 1,000 and 380 nm. Changing only the pin's `.net` gave 380 nm for all
three. Changing the list too restored the original widths.

```python
SUPPLIES = [net("vdd"), net("vss")]

def half(contact):
    return SUPPLY_WIDTH // 2 if contact.net in SUPPLIES else SIGNAL_HALF
```

This is a test of the selection expression. No layout was built for this
experiment. A reader checking argument types cannot catch a missed branch inside
a script.

**The same mistake is as easy to write after the migration.** Make it an error.
In the pinned Starlark 0.14.2, `contact.net in ["vdd", "vss"]` asks each string
in the list whether it equals the reference. A string answers false for a value
of any other type, and the reference never gets a say. The host therefore
replaces `==`, `!=`, `in` and `not in` in a script by functions of its own
before it runs. They refuse a reference beside a string in either order, also as
members of lists and tuples or as the keys of a dictionary, and suggest the
constructor. A patch to the crate was rejected. Its label in the crates'
lockfile would break a project that uses Ledare as a module.

Hash a reference by its kind and spelling. Indexing a dictionary of strings with
a reference then fails as a missing key. Its `.get` still misses silently.

Audit equality, membership, dictionary access, sorting and generated labels as
well as calls. Add a small in-tree regression for supply and signal widths
through both `placed.pins` and routing terminals. Test both orders of a
comparison, and lists, tuples and dictionaries. Compare the drawn geometry
through migration.

### Drivers, steering and quantity maps

- In the [buffer bench](../../../blocks/buffer/buffer.bench) use
  `driver(dut(), child = part("X1"))`. Resolve the part directly inside the DUT.
  Omitting `child` selects the DUT itself. In either form `input = "a"` selects
  an input on that chosen gate, as in the
  [NAND driver](../../../ledare/tests/gate_driver_test/nand2.bench). Reject a
  fixture element or grandchild as the driver child.
- In a spec, `dc_state(..., steered = port("inp"))` and
  `activity(..., steered = port("inn"))` select DUT inputs. An activity may name
  both in turn, as in the
  [folded cascode](../../../blocks/folded_cascode/folded_cascode.spec) with
  `steered = [port("inp"), port("inn")]`. Check the DUT port even if a fixture
  wire has a different name. Preserve the existing steering checks.
- Quantity expressions index maps that already supply their keys. Keep
  `schematic().mosfets["M1"].multiplier` in the
  [mirror bank](../../../blocks/mirror_bank/mirror_bank.bench) and
  `sum(abs(layout().coupling["inp"]) * swings)` in the
  [double tail](../../../blocks/double_tail/double_tail.spec). The keys of
  `swings` must match the coupling map's strings. A spelling shared with a part
  or net does not turn a map operation into circuit lookup.

### Bench roles

In the [StrongARM bench](../../../blocks/strongarm/strongarm.bench), what does
`supply = "VDD"` name? The
[measurement schema](../../../ledare/spec/measurements/library/comparator_cycles.proto)
requires a voltage source. In the
[inverter bench](../../../blocks/inverter/inverter.bench)
`supply = condition().vdd` supplies a voltage. Leave the latter alone.

```python
decisions = comparator_cycles(
    testbench(clocked, difference = q("0 V"), common_mode = decided_common_mode, clkb_delay = q("0 s")),
    positive_source = source("VINP"),
    negative_source = source("VINN"),
    positive_input = net("inp"),
    negative_input = net("inn"),
    positive_output = net("outp"),
    negative_output = net("outn"),
    supply = source("VDD"),
    clock = source("VCLK"),
    other_clocks = [source("VCLKB")],
    differences = [smallest, -smallest, smallest, -smallest],
    commit_fraction = 0.1,
)
```

Here `decisions` illustrates a measurement entry. In the actual file keep it in
the measurements dictionary. Drive validation and migration from the
[role table](../../../ledare/spec/format/roles.rs) and measurement descriptions.
Check each member of a repeated role. For the
[mirror bank](../../../blocks/mirror_bank/mirror_bank.bench) keep the checked
association with the DUT's group.

```python
ammeters = sources_for(
    dut_port_group("outputs"),
    [source("AA"), source("AB"), source("AC"), source("AD")],
    terminal = "n",
)
```

Use `dut_port_group` here. A bare `group` could mean a matching group. The DUT
may only become known when the call selects a fixture. In contrast
`xp.port_group("bottom_plates")` already has a receiver and returns the members
immediately. Keep `port_group` for that lookup and for the existing
[port group declaration](port_groups.md) in a schematic.

Here `"n"` selects one end on each source. Preserve declared order and check the
correspondence on the effective fixture before lowering. Reject a transposition
even when the references all resolve. Preserve the same checks in inline and
altered calls in a look.

### Measuring the same object in different ways

Reuse `pin` and `net` for paths where an operation already accepts them. Let the
operation say what to measure. Consider this
[preamp recovery query](../../../framework_tests/private/looks/read.look).

```python
columns = [
    v(net("DUT/tail")),
    v(pin("DUT/M0.d")),
    v(net("ibias")),
    v(pin("DUT/M0.g")),
    i(pin("DUT/M0.d")),
]
```

M0's drain sits on `tail`. The first two voltages agree before layout. After
layout the second reads the mean over the drain's physical occurrences. The last
column reads current at that same drain by summing the meters.
[The look reader](../../../ledare/spec/look/terms.rs) already makes these
distinctions. Compare `i(source("VDD"))`, which reads a fixture voltage source's
current directly.

Keep the [measurement roles](../../../ledare/spec/measurements/roles.proto) and
their restrictions. A role can accept more than one reference kind. A reference
of the right kind can still be ineligible for a particular operation.

| Consumer | Example | Check |
| -- | -- | -- |
| `ledare.Net` | `net("inp")` | Fixture net only. Reject `net("DUT/tail")` here |
| `ledare.Source` | `source("VDD")` | Independent fixture voltage source |
| `ledare.Probe` | `net("DUT/tail")` or `pin("DUT/X1.out")` | Readable internal net, device terminal or instance pin |
| `ledare.Terminal` | `pin("DUT/M11.g")` | Breakable MOSFET drain, gate or source |
| A look's `i` inside the DUT | `pin("DUT/M1.d")` | Meterable device terminal. Reject an instance pin |

For example the
[resistor preamp](../../../blocks/resistor_preamp/resistor_preamp.bench) would
use `probes = [net("DUT/tail"), net("DUT/ref")]`. The
[fully differential OTA](../../../blocks/fd_ota/fd_ota.bench) would use
`broken_at = pin("DUT/M11.g")`. A terminal eligible for metering need not
support a loop break. Keep [query-specific rules](../../looks.md#columns) on
what the simulation saves and what an existing capture can supply.

**The difficult case is a dotted leaf.** A circuit can contain a net named
`M1.d`. [Voltage resolution](names_and_terminals.md#in-a-look) gives `DUT/M1.d`
the drain reading when the schematic names that terminal. Reject
`v(net("DUT/M1.d"))` in that case and explain that the path reads a terminal.
Accepting it as a different voltage would require a change to the measurement
model. Accepting it as the terminal would contradict the reference.

**Keep the kind through probe resolution.** The same rule applies to
`probes = [net("DUT/M1.d")]`. If the schematic names that drain, refuse the
probe and suggest `pin("DUT/M1.d")`, even when a net has the same spelling. The
[bench checker](../../../ledare/spec/format/check.rs) can check the role and
path syntax before it has the circuit. Carry each probe's kind, path and source
location through measurement binding, including inline and altered calls in a
look. In the [planner](../../../ledare/spec/runner/plan.rs) check the kind
against the fixture's actual circuit before combining requests by path.

Dispatch a `Pin` to `resolve_reading` and a `Net` to `resolve_probe` after
checking schematic pin precedence. Keep this
[lookup](../../../ledare/spec/runner/lookup.rs) typed for authored probes. After
resolution keep the existing measurement protocol and result keys.

The
[Python fixture helper](../../../ledare/spec/measurements/framework/decode_extension.rs)
receives plain paths from already bound probes. Here use
`sim_compile_reading::names_pin` on the fixture's circuit to recover the same
dispatch. A dotted net whose spelling names no pin remains a net. Retire
`reads_pin` for both paths.

**A net in the extracted circuit.** Extraction can split a schematic wire into
several nets joined by parasitic resistors. Consider a bias wire connected to
M1's gate. Suppose extraction names one of its pieces `bias.t1`.

```python
columns = [
    v(net("DUT/bias")),
    v(pin("DUT/M1.g")),
    v(extracted_net("DUT/bias.t1")),
]
```

The first reads the schematic net at the point Ledare selects for it. The second
reads the gate over its physical occurrences. The third reads exactly the named
net in this extraction. Changing the routing can make that name disappear while
the first two references remain valid.

Allow `extracted_net` only in
[look voltage queries](../../../ledare/spec/look/look.rs) that already permit
this lookup. A schematic parent can use a child's
[extracted circuit](../../writing_a_block.md) even when the parent has no
layout. The child still supplies the extracted net. Check its existence when the
netlist is available. Preserve schematic precedence. Refuse `extracted_net` if
the schematic resolves the path, even if the terminal cannot be read. Refuse a
missing `pin` even if an extracted net happens to match.

**Where to check a look.** Keep the kind until the last operation that needs it.
Check what the path means on the schematic separately from whether the selected
simulation or capture can supply its value.

1. The [format check](../../../ledare/spec/format/look_check.rs) requires an
   internal voltage path rooted at the fixture's DUT. Reject `extracted_net` for
   a current, a bare fixture net or an activity query. Activities read the
   schematic. Check uses through computed columns too.
2. The [Bazel targets](../../../ledare/look.bzl) for checking, listing the plan
   and writing tables can run independently. A Python reader can build tables
   directly. Share the [schematic walk](../../../ledare/spec/look/look.rs)
   across all three entry points for test and simulation queries as well as
   activities. Pass each the target's postlayout and child splicing information.
   Require a schematic match of the declared kind for `net` and `pin`. For
   `extracted_net` require both an unresolved schematic path and a target that
   uses extraction or splices child netlists. A stored binding cannot override
   these checks.
3. The [runner](../../../ledare/spec/runner/main.rs) can plan a preliminary
   round on the schematic even for a postlayout look. Pass the look target's
   postlayout and child splicing settings from `ledare_look` through
   [`spec_pool`](../../../ledare/spec/simulation.bzl) to `spec_runner plan`,
   including for the preliminary round. Use the same schematic checks before
   [lowering](../../../ledare/spec/runner/lowered.rs) merges voltage requests
   into saves. Never infer the target's extraction policy from that round's
   `is_extracted`. Leave the existence of an extracted net to the selected
   netlist or capture. A preliminary check must work without drawing the block.
4. For analysis plots send pins to readings and both kinds of internal nets to
   saves. Remove the [planner's fallback](../../../ledare/spec/runner/plan.rs)
   from an unrecognised pin to a save. In
   [round checks](../../../ledare/spec/look/round.rs) and
   [tables](../../../ledare/spec/look/tables.rs) use the validated kind too.
   Require a pin reading for a pin and a net probe or save for an internal net.
   Keep existing labels, sorting and deduplication of resolved requests.
5. Reading a stored test or a bias capture requests no new save. Require the
   corresponding binding and data under the
   [existing rules](../../looks.md#the-bias-point). For `test` and `simulate`, a
   bias capture holds net voltages. Reject a pin request even if the capture has
   a net with that spelling. For a net, check the exact path after validating
   its kind. Thus `keep_bias_point = True` can read
   `v(extracted_net("DUT/XX1.mid"))` if a probe or save already bound that exact
   spelling. If only `DUT/X1/mid` is bound, preserve the
   [capture reader's hint](../../../ledare/spec/look/bias.rs) where applicable,
   spelling the suggestion `v(net("DUT/X1/mid"))`. Defer this check until the
   bindings are available.
6. For an `activity` query the
   [electromigration entry](../../../ledare/spec/look/activities.rs) can publish
   a pin reading at its schematic net. Preserve this for both analysis plots and
   bias captures. Select `Reading` for a pin and `Net` for a net by validated
   kind, even when both share a path. Replace the spelling test `term.pin()` in
   `activities::published`.

Carry the reference kind with the operation and path from
[vector expressions](../../../ledare/spec/format/expression.rs) through path
validation and [column collection](../../../ledare/spec/look/columns.rs). For
example, validate both `v(pin("DUT/M1.d"))` and `v(extracted_net("DUT/M1.d"))`
even if one is hidden in a computed column. Deduplicating by spelling before
validation could silently discard the error.

Of the 41 tracked `.look` files, a search for literal `v("DUT/...")` calls found
ten dotted operands, all spelled as device terminals or instance pins. The
[lowering tests](../../../ledare/spec/runner/lowered_tests.rs) give a more
demanding example. The same query asks for `DUT/X1.out` and `DUT/XX1.mid`. Both
look like pins. Write `v(pin("DUT/X1.out"))` for the first and
`v(extracted_net("DUT/XX1.mid"))` for the second. Migration needs the circuit
and the selected simulation, even for literals.

Test a query over variants where the same path resolves to a schematic pin in
one and only an extracted net in another. Flag this for manual migration with
both variants and their resolutions. A single reference must keep its kind.
Preserve column labels such as `v(clk)`, result keys such as `currents["VDD"]`,
saved paths and meter plans.

## Five words to rename

A reference says what a name identifies. The word around it still has to say
what the statement does. These five mislead. Rename them in the same migration,
since it already edits the same readers and files. Their behavior stays the
same.

| Today | Proposed | Meaning, and what the old name suggests |
| -- | -- | -- |
| `most_gap(a, b, n)` | `max_centre_distance(a, b, n)` | The centre lines of two columns, or the points of two joins, are at most `n` nm apart. "Gap" suggests the space between edges |
| `column(..., over = set)` | `column(..., centred_on = set)` | The column stands on the middle contact, or between the middle two of an even number. "Over" suggests anywhere above the set, or a connection |
| `clear(a)`, `clear(a, b)` | `keep_clear(a)`, `keep_clear(a, through = b)` | Other nets' wires stay off everything from `a` to `b`, including the rows and rails between. Two bare names suggest those two alone |
| `least_spaces(...)` | `allow_min_space(...)` | Metal may stand at the PDK's least space where Ledare would otherwise keep its relaxed space. The old name reads as a requirement |
| `least_widths(...)` | `no_widening(...)` | Thin lines stay as lowered where finishing would otherwise widen them. The old name reads as a requirement |

A small reading test supports this. Ten models without the guide, five on each
version, answered multiple-choice questions about what a snippet means. The
author of the names also wrote the answer options, and some names echo the right
answer.

| Today | Right today | Right as proposed |
| -- | -: | -: |
| `most_gap` | 0 of 5 | 5 of 5 |
| `over` | 0 of 5 | 5 of 5 |
| `clear` | 1 of 5 | 5 of 5 |
| `least_spaces` | 3 of 5 | 5 of 5 |
| `least_widths` | 3 of 5 | 5 of 5 |

- **Rename them in Stick and layout scripts alike.** `centred_on` is for Stick
  alone, as a script has no `column`. Keep `along` on `max_centre_distance` in
  scripts. Require the keyword `through` in both languages. It replaces the
  second position in Stick and `last` in scripts.
- **Leave `over` in specs.** `peak_to_peak(..., over = "temperature")` names the
  axis that a figure is taken across.
- **Keep `least_gap` and `exact_gap`.** They do bound the space between two
  neighbours. All five readers understood `least_gap`.
- **Follow the words into every message.** Refusals, the choices report, view
  text, PDK rule answers and sign-off output quote them. For example,
  `Accepts least_widths (36)` becomes `Accepts no_widening (36)`.
- **Rename the two permissions in the IR as well.** The
  [statement's kind](../../../ledare/layout/statements/statements.rs) is by
  definition the name that a block states it by, and the sign-off table prints
  it. One name from source to report spares a translation table. Keep the field
  numbers. `least_end_caps` and `least_enclosures` stay, as no layout can write
  them. The other three words need no IR change beyond the text below.

**The drawing must not move.** Both languages name a distance in the
[routing graph](../../../ledare/layout/routing/graph.proto) by its own text,
such as `most_gap("a", "b", 340)`. The rename therefore changes object names,
request digests and cache keys, so layouts are solved again. Expect changed text
and digests in goldens. Any changed shape is an error, including one from a tie
that the solver breaks by name. Run the
[renaming cases](../../../ledare/layout/draw/lowering_cases/renaming_tests.rs)
and the StrongARM relabeling test, and compare layout goldens on both PDKs.

## Migration and acceptance

In declarative Stick the reader recognises constructor calls by syntax. The
[folded cascode](../../../blocks/folded_cascode/folded_cascode.stk) uses `gate`
as both a track label and a constructor. Keep such labels. Check private subcell
definitions separately because their names cannot be format words. In Starlark a
parameter, loop variable or other binding can hide a constructor in its scope. A
scan of assignments, parameters and loop bindings in the nine block scripts
found six using at least one of `net`, `pin`, `part` and `port`. Check where
each constructor is actually called. For example, `source = source("VAC")` in a
measurement call uses a keyword and creates no local variable.

Include all new words in the audit, among them `cell`, `port_group`, `expose`,
`site`, `landmark` and `landmark_of`. For example, migrate the
[tiled array's comprehension](../../../ledare/tests/tiled_array_test/guard.stk.star)
to `[cell(name, tile) for name, tile in rows]`. Keeping the old loop variable
`cell` would hide the constructor. An unrelated `cell` parameter in a CDAC
helper that never calls the constructor can stay.

1. **Inventory before rewriting.** Enumerate reference slots by reader and
   resolved kind, including dictionary keys, optional entries, filters, intent
   lists, private cuts, inline measurements and look overrides. Classify each
   remaining string as a declaration, reference, scoped key, embedded language
   or value. Then apply the opening test to what is left. A string that a
   newcomer cannot place needs a kind, a keyword or a bound value. Check the
   readers and formatter together. Audit script globals and locals for
   collisions with proposed words. The preamp already uses `net` and `pin` as
   variables. Rename those bindings where they would mask constructors. Never
   rename circuit objects to clear such a collision.
2. **Preserve resolution.** Add a typed source node with span in each front end
   as needed. Share the spelling checks and kind vocabulary. Preserve the kind
   through all checks and operations that depend on it, then lower to the
   existing circuit, placement and measurement representations. Keep names,
   scope and lookup order. Reject a bad kind even if the spelling happens to
   exist in both namespaces. For `supply = net("VDD")` at a source role, show
   the role, expected source and supplied kind. Only suggest `source("VDD")` if
   that source exists. Check unknown names separately.
3. **Switch each reader outright.** Accept one spelling before a change and the
   other after it. Breaking files outside this repository is acceptable, so
   write no compatibility reader, deprecation or migration guide. Keep each
   reader, formatter, guide, fixture and example in sync. Update the
   [placement examples](physical_interface_examples.md) and
   [landmark and endpoint checks](physical_interface_checks.md) together,
   including bound calls for parameterless private subcells.
4. **Rewrite declarative files with a program.** Drive it from a table of words
   and argument slots, including the measurement schema, and edit by source
   position. It then also handles fixtures that are invalid on purpose, which no
   reader can parse and print again. Never guess by punctuation or case. Report
   an owner whose joins disagree on their net and leave it alone. The program
   can be rerun as `main` moves, and a review can cover the table and a sample.
   It serves this migration alone, so it stays out of the repository.
5. **Edit the rest by hand or with agents.** Scripts, snippets inside Rust and
   Python tests, and guides need judgment. A string may be compared, sorted or
   used to build another name. Never repair a fixture that is wrong on purpose.
6. **Compare before and after.** Undo the intended changes, which are the
   wrappers, omitted join nets, `expose`, `cell`, `key`, `symbol_pin`, the five
   renamed words and renamed locals. In declarative files the old syntax tree
   must come back. For scripts compare the ordered routing calls. Compare
   canonical modules, port order, intents, hashes and schematic scenes. Compare
   resolved joins by owner, net, pin, site, via choice and order, followed by
   placement, layout goldens and extraction. Compare measurement parameters,
   plans, saved and metered paths, result keys and numerical reports. Separate
   source spans from semantic comparisons. The names of private cuts change
   where an argument becomes a reference, and those of distances with their
   word. Nothing else should.
7. **Exercise editing.** Change one pin to a site, move a join, reconnect it,
   change one source and undo each edit. Check that the corresponding source
   change stays local and that the viewer can select the resolved objects. These
   are tests of the source model. Building a GUI can wait.

### Order of work

Build two chains of pull requests. Run focused tests, the format check and the
lint build on each change. An independent reviewer approves each one. Hand
approved pull requests to the merge train in chain order. The train runs the
full suite and merges them.

| Chain | Change | Contents |
| -- | -- | -- |
| 1 | Vocabulary (done) | The kinds, spelling checks and wrong-kind messages. Reference values for scripts, with the refused comparisons |
| 1 | Schematics (done) | Drawn schematics and schematic scripts |
| 1 | Benches and specs (done) | Fixtures, roles, drivers, steering and grouped sources |
| 1 | Looks (done) | Kinds through planning, tables and captures, with `extracted_net` |
| 2 | Names (done) | The [five renamed words](#five-words-to-rename), in both layout languages, messages and reports |
| 2 | Joins (done) | `contacts` and `gate` take the net of their route in Stick |
| 2 | Rows (done) | Rows and frames as values in layout scripts |
| 2 | Stick (done) | References, `expose`, `cell`, `key` and group guarantees |
| 2 | Layout scripts (done) | The same words, returned references and references as private subcell arguments |

Names, joins and rows need no reference types, which keeps the last two changes
smaller. Renaming on its own also makes a moved shape easy to trace. Returned
references and subcell arguments must land together. Otherwise
`subcell(feed, member.net)` stops working in between. The second chain depends
on the first for the vocabulary alone.

Use fixtures in this repository for automated regressions.

### Boundary and placement regressions

- Compare the two divider variants, both PDKs and the named mirror list. Check
  empty and optional lists, a missing table arm and a wrong reference kind in
  the unselected branch. Round-trip each through the formatter.
- Compare group and individual mating promises on the DAC comparator. Reject a
  child group used as a local group and a duplicate promise on one member. Keep
  the bench source order check independent of physical placement.
- Use the same port reference at two boundaries. Accept a supply on both and
  reject an internal net at the outer boundary even after a successful private
  exposure. Run the checks in both orders.
- Accept a nested matching subject and a DUT mask. Reject a descendant used for
  local routing or placement, even when a direct child has the same leaf name.
- Compare a mirrored and turned single subcell before and after migration.
  Exercise a one-element generated list and the mixed slice row, including a
  lookup by an equivalent bound call and a refusal for a missing slice.
- Name a row by its string, use a row that `place_rows` did not take, and pass a
  row to a private subcell. Refuse each. Compare a generated list of rows and a
  helper that takes one before and after migration.
- Select the `"left"` site of a mirrored child with `key =`. Refuse the key by
  position.
- Refuse each of the five old words, `over` on a column, a second position in
  `keep_clear` and `last` in a script. Accept `over` in a spec.
- Round-trip all five reference kinds through the plan, part protobuf and fresh
  subcell run. Include a nested caller, flat lists and tuples, equivalent
  default and keyword calls, identically spelled nets and pins, and names of 120
  and 121 characters. Reject a bare function as a cell and a placed terminal as
  a call argument. Recheck a passed port and group on a private cut. Compare the
  turned tile geometry and connectivity before and after migration, accounting
  for the new cut names. Test corrupt argument records and failed lookups
  alongside a valid explicit `None`.

### Probe and look regressions

- In a bench, an inline call and an altered call, probe a drain with a
  same-spelled net. Accept the pin and refuse the net with the pin suggestion.
  Include a valid internal net and reject `pin("DUT/tail")`.
- Compare the runner's fixture view with the Python helper's for a dotted net
  naming no pin and for a drain whose spelling also names a net.
- Read a published pin voltage in an activity's plot and bias capture. Include a
  net publication with the same spelling. Refuse that pin in the bias captures
  of `test` and `simulate`.
- Give conflicting look operands distinct column labels so a duplicate heading
  cannot mask the error. Check both orders and repeat inside computed columns.
- Build the check, plan and tables independently. With matching stored data,
  reject `extracted_net("DUT/X1/mid")` for a schematic net and
  `net("DUT/XX1.mid")` for an extraction-only name even on a direct table build.
  Exercise a Python read too.
- Accept a valid extracted voltage through the preliminary schematic round and
  the final postlayout run. Also test a spliced child, a schematic-only target
  and a missing net in the selected extraction. Exercise the
  [capture cases](../../../ledare/spec/look/tables_tests.rs) with a probe, a
  save and neither, and confirm the query adds no save itself.

## Future work to discuss after this proposal

Keep these five topics for a separate discussion after settling references.

- **Negative contact counts.** Can we make exclusions such as
  `outer(inner(contacts(left(pair)), -1), -1)` understandable without looking up
  the sign convention? Include empty selections and mirrored halves.
- **Bracketed joins.** Should ordered joins and a group of joins free to stand
  among one another have more visibly different spellings? Preserve the
  geometric freedoms and test the effect on graphical editing.
- **General repetition in Stick.** Revisit the boundary with procedural layouts
  using fixed banks and variable-width arrays. Consider how a graphical editor
  would edit one member of an expansion.
- **Canonical naming.** Revisit naming only with a concrete ambiguity that
  survives typed references. Include hierarchy, buses, terminal readings and
  compatibility with existing reports.
- **Physical and electrical interface capabilities.** Collect needs beyond the
  existing physical proposal, including how a child's characterization
  conditions compare with its actual supply, loading and timing in the parent.
  Consider combined intents once their geometric and electrical checks can each
  be stated independently.

## Appendix

These examples show the proposed syntax. The current readers accept the linked
originals. Follow `out` from the filter's output terminal to the bench and then
into a result. The second example uses actual terminals in a script, where
taking the net from an enclosing wire would fail.

### RC low-pass filter

#### Schematic

Compare the [drawing](../../../blocks/rc_lowpass/rc_lowpass.schi). In the
symbol, `port("out")` selects the declared output. In the wire, the same
reference attaches its flag. `pin("R.b")` selects the resistor's other end. The
net name stays the same on both pieces of wire.

```python
schematic(
    ports = [
        inp("in", at = (4, 6)),
        out("out", at = (16, 6)),
        ground("vss"),
    ],
    symbol = box(
        left = [port("in")],
        right = [port("out")],
        bottom = [port("vss")],
        label = "RC",
    ),
    parts = {
        "R": resistor("poly_high", l = p().r_length, at = (8, 6), flip = True, turn = 90),
        "C": capacitor("mim", w = p().c_width, l = p().c_length, at = (13, 10)),
    },
    wires = [
        wire(net("in"), [port("in"), pin("R.a")]),
        wire(net("out"), [pin("R.b"), port("out")]),
        wire(net("out"), [pin("C.a"), y(6)]),
    ],
    labels = [
        label(net("vss"), at = pin("R.body")),
        label(net("vss"), at = pin("C.b")),
    ],
    doc = "A first-order RC low-pass filter.",
)
```

#### Stick

Compare the [layout](../../../blocks/rc_lowpass/rc_lowpass.stk). The strings in
the two row patterns still use the pattern grammar. The key of `turned` selects
a part. Both straps on `out` keep their original order and layers.

```python
top = {"gf180mcuD": "m5", "sky130A": "m4"}[pdk()]
pin_width = {"gf180mcuD": None, "sky130A": 330}[pdk()]

layout(
    interface = interface(
        ports = [
            expose(port("in"), in_pin),
            expose(port("out"), out_pin),
            expose(port("vss"), vss_pin),
        ],
    ),
    frames = [
        frame(
            columns = [
                vss_pin := column(net("vss"), min_width = pin_width, to = ["top", "bottom"]),
                in_pin := column(net("in"), min_width = pin_width, to = ["top", "bottom"]),
                left_end(cap, r, body),
                right_end(cap, r, body),
                out_pin := column(net("out"), min_width = pin_width, to = ["top", "bottom"]),
            ],
            rows = [
                cap := capacitors("C", contacts = "left"),
                r := resistors("R", body := rail(net("vss"), vss_pin), tap = "down", turned = {part("R"): 90}),
            ],
            straps = [
                strap(net("vss"), vss_pin, contacts(cap), layer = top),
                strap(net("out"), contacts(cap), out_pin, layer = top),
                strap(net("in"), in_pin, contacts(r)),
                strap(net("out"), contacts(r), out_pin),
            ],
        ),
    ],
)
```

#### Bench

Compare the [bench](../../../blocks/rc_lowpass/rc_lowpass.bench). Here
`net("out")` is the fixture net. Its attachment to `pin("DUT.out")` connects it
to the block. The two could have different names. The
[response schema](../../../ledare/spec/measurements/library/low_pass_response.proto)
asks for a net and a voltage source. Both measurements use the same source.

```python
passband = p().target_cutoff / 100

unloaded = fixture(
    ground = net("vss"),
    elements = {
        "DUT": dut(at = (16, 6)),
        "VIN": vsource(q("0 V"), ac = q("1 V"), at = (4, 10)),
    },
    wires = [
        wire(net("in"), [pin("VIN.p"), pin("DUT.in")]),
        wire(net("out"), [pin("DUT.out"), (21, 6)]),
    ],
    labels = [
        label(net("in"), at = (9, 6), side = "top"),
        label(net("out"), at = (21, 6), side = "right"),
        label(net("vss"), at = pin("VIN.n")),
        label(net("vss"), at = pin("DUT.vss")),
    ],
    doc = "The filter's input driven by a source of 0 V and 1 V of AC, its output unloaded.",
)

bench(
    measurements = {
        "response": low_pass_response(
            unloaded,
            output = net("out"),
            source = source("VIN"),
            start = passband,
            stop = p().target_cutoff * 100,
            per_decade = 50,
            doc = """
                The response from in to out, from a hundredth of the target cutoff to a hundred
                times it, 50 points a decade: its gain at a hundredth of the cutoff, the passband's,
                and where it has fallen 3 dB from there, the cutoff.
            """,
        ),
        "input_capacitance": input_capacitance(
            unloaded,
            source = source("VIN"),
            frequency = passband,
            doc = """
                The capacitance that the filter's input presents to what drives it, from the current
                into it at a hundredth of the target cutoff, where it is the capacitor's, with the
                wiring's, through the resistor: what a driver charges every time that it moves the
                input.
            """,
        ),
    },
)
```

#### Spec

Keep the [complete spec](../../../blocks/rc_lowpass/rc_lowpass.spec) unchanged.
Its measurement handles and result fields already identify their objects. For
example, the cutoff test binds the following two handles.

```python
measures = [response := bench().response, capacitance := bench().input_capacitance]
```

Its expressions use `response.bandwidth`, `response.gain` and
`capacitance.capacitance`. The PDK table key in `pdk().capacitor_classes["mim"]`
stays a string. Renaming just the fixture net would require changing the bench's
wires, label and measurement argument. The DUT pin, spec and circuit would stay
unchanged.

### Procedural supply wrapper

Compare the
[procedural example](physical_interface_examples.md#procedural-supply-wrapper).
The script needs a spelling for its generated via names, a net for each contact
lookup and a logical port for each exposure. A helper argument named `net` or a
loop variable named `pin` could hide a constructor. Call them `name` and
`contact`. Keep the actual terminals returned by `contacts`. The helper takes
the row that it wires, and `part("X")` selects that row's only child.

```python
def _join_supply(preamp, name, direction):
    pins = contacts(preamp, net(name))
    vias = []
    for k, contact in enumerate(pins):
        v = via("%s_via_%d" % (name, k), bottom = "m3", top = "m4", cuts = "two_y")
        segment("%s_run_%d" % (name, k), contact, v, layer = "m3", direction = direction)
        vias.append(v)
    track = segment("%s_track" % name, vias[0], vias[1], layer = "m4", direction = "right")
    if direction == "up":
        above(track, bound(preamp), name = "%s_above" % name)
    else:
        above(bound(preamp), track, name = "%s_below" % name)
    return track

def layout():
    preamp = cell("preamp", part("X"))
    place_rows([preamp])
    supply = _join_supply(preamp, "vdd", "up")
    ground = _join_supply(preamp, "vss", "down")
    return interface(
        landmarks = {
            "supply": midline(supply),
            "ground": midline(ground),
        },
        ports = [
            expose(port("vdd"), supply),
            expose(port("vss"), ground),
            forward(pin("X.inp")),
            forward(pin("X.inn")),
            forward(pin("X.outp")),
            forward(pin("X.outn")),
            forward(pin("X.ibias")),
        ],
    )
```

### Turned capacitor tiles

The [tiled array](../../../ledare/tests/tiled_array_test/turned.stk.star) places
two units of CL at different angles. A wrapper places a unit of CU and turns the
whole tile. These excerpts show the row declarations and leave out routing and
exports.

```python
def unit(capacitor, turn, copy = 0):
    turns = {capacitor: turn} if turn else {}
    place_rows([
        capacitor_units("u", capacitor.name, legs = "down", turned = turns),
    ])
    # Route this unit and return its interface.

def wrap(capacitor, turn):
    tile = subcell(unit, capacitor, turn)
    place_rows([cell("v", tile, turned = 90)])
    # Expose the cut ports using the tile's access sites.

def layout():
    tiles = [
        ("l0", subcell(unit, part("CL"), 90)),
        ("l1", subcell(unit, part("CL"), 270)),
        ("wu", subcell(wrap, part("CU"), 0)),
        # Other tiles omitted.
    ]
    rows = [cell(name, tile) for name, tile in tiles]
    # Add the tie, place the rows with their gaps and route the array.
```

In `unit`, `capacitor_units` reads a row pattern, so it needs the spelling
`capacitor.name`. The angle dictionary selects a part, so its key is `capacitor`
itself. The wrapper can pass that same reference on to another private call. Its
90-degree turn affects placement of the finished tile. The
[call identity rules](#passing-circuit-references-to-private-subcells) give the
two CL cuts distinct names even though both select the same device. Where two
units have identical arguments, retain the fixture's `copy` argument to
distinguish them.

### A StrongARM look

Compare the [slow-corner query](../../looks.md#quick-start). Its test still
comes from the spec. The columns read fixture nets. The exported table still has
the voltage columns `v(clk)`, `v(outp)` and `v(outn)`.

```python
look(
    queries = {
        "slow": query(
            test = "decisions",
            where = corners("ss") * temperatures(125) * sweep("common_mode", q("0.8 1")),
            columns = [v(net("clk")), v(net("outp")), v(net("outn"))],
            doc = """
                The decisions at ss, 125 degC and a common mode of 0.8 of the supply, as the check
                simulated them.
            """,
        ),
    },
)
```

### Five checks against larger blocks

These examples focus on what changes at the point of use. For the trial I
rewrote reference arguments in the full StrongARM schematic and Stick file, DAC
comparator schematic script and Stick file, double-tail script and fully
differential OTA bench. I applied the reference changes separately to the
physical interface version of the DAC comparator below. Stripping the wrappers,
restoring each join's net from its owner and undoing the local rename gave the
original Python syntax trees in all seven cases. This checks the sampled source
transformations. It does not validate the proposed grammar, Starlark types or
resulting drawings. The trial predates the shipped physical interfaces and row
values, so it kept legacy exports and row strings.

#### StrongARM

A drain name follows a particularly revealing path through the
[schematic](../../../blocks/strongarm/strongarm.schi). These excerpts give the
net three roles. The first wire also addresses the drain itself.

```python
wire(net("M1.d"), [pin("M3.s"), pin("M1.d")])
wire(net("M1.d"), [pin("MD9.d"), (25, 22)])
dummy_switch(
    part("MD9"),
    switch = part("M9"),
    node = net("M1.d"),
    ratio = p().internal_dummy_switches,
)
```

In [Stick](../../../blocks/strongarm/strongarm.stk) the same net appears in a
track and a reflection. The column labels refer to actual layout objects. The
two dictionaries specify corresponding electrical and physical objects.

```python
wire(net("M1.d"), m1d_trunk, contacts(latch))
mirror_x(
    nets = {net("M1.d"): net("M10.d"), net("inp"): net("inn"), net("outp"): net("outn")},
    columns = {
        vss_left: vss_right,
        clkb_left: clkb_right,
        vdd_left: vdd_right,
        m1d_trunk: m10d_trunk,
        m1d_land: m10d_land,
        clk_left: clk_right,
        outp_gates: outn_gates,
        outn: outp,
        inp: inn,
        clk: clk,
        tail_trunk: tail_trunk,
    },
    when = three_levels,
)
```

The trial removed 30 repeated join arguments in this layout. A conditional cut
choice still belongs to exactly one join, including through `inner`.

```python
wire(
    net("clkb"),
    clkb_left,
    outer(gate(left(pmos)), -1),
    inner(gate(left(pmos), cuts = "one" if gf180 else None)),
    inner(gate(right(pmos), cuts = "one" if gf180 else None)),
    outer(gate(right(pmos)), -1),
    clkb_right,
)
```

#### DAC comparator

Compare the [complete assembly](physical_interface_examples.md#dac-comparator)
with the same layout below. Use `cell` for XC and keep the pattern for the two
arrays in `cells`. The `mirrored` list names a part. In `forward_group` the part
selects the child whose group supplies the pins. In `reaches`, `port` and
`port_group` select an individual port and an ordered group on the assembly. The
first positive plate is `b0` on XP and `b0p` on the assembly. The corresponding
negative plate belongs to XN and reaches the same edge as `b0n`.

```python
layout(
    interface = interface(
        ports = [
            forward(pin("XP.top")),
            forward(pin("XN.top")),
            forward_group(part("XP"), "bottom_plates"),
            forward_group(part("XN"), "bottom_plates"),
            forward(pin("XC.clk")),
            forward(pin("XC.clkb")),
            forward(pin("XC.outp")),
            forward(pin("XC.outn")),
            expose(port("vdd"), union(
                run_at_end(supply_run, "left"),
                site(pin("XC.vdd")),
                run_at_end(supply_run, "right"),
            )),
            expose(port("vss"), union(
                run_at_end(ground_run, "left"),
                site(pin("XC.vss")),
                run_at_end(ground_run, "right"),
            )),
        ],
        guarantees = [
            reaches(port("topp"), to = "bottom"),
            reaches(port("topn"), to = "bottom"),
            reaches(port_group("positive"), to = "bottom"),
            reaches(port_group("negative"), to = "bottom"),
            reaches(port("clk"), to = "top"),
            reaches(port("clkb"), to = "top", site = "left"),
            reaches(port("clkb"), to = "top", site = "right"),
            reaches(port("outp"), to = "top"),
            reaches(port("outn"), to = "top"),
            continuable(port("vdd")),
            continuable(port("vss")),
        ],
    ),
    frames = [
        frame(
            columns = [
                left_end(arrays),
                vss_left := column(net("vss"), centred_on = contact_set(left(arrays), net("vss")), layer = "m2"),
                left_end(comparator),
                right_end(comparator),
                vss_right := column(net("vss"), centred_on = contact_set(right(arrays), net("vss")), layer = "m2"),
                right_end(arrays),
            ],
            rows = [
                comparator := cell(
                    part("XC"),
                    above = [
                        t_vdd := track(
                            supply_run := wire(
                                net("vdd"),
                                contacts(comparator, continues = True),
                                layer = "m1",
                                to = ["left", "right"],
                            ),
                        ),
                    ],
                    below = [
                        t_vss := track(
                            ground_run := wire(
                                net("vss"),
                                vss_left,
                                contacts(comparator, continues = True),
                                vss_right,
                                layer = "m1",
                                to = ["left", "right"],
                            ),
                        ),
                    ],
                ),
                arrays := cells("XP | XN", mirrored = [part("XP")]),
            ],
            straps = [
                strap(net("vss"), [contacts(left(arrays)), vss_left], layer = "m2"),
                strap(net("vss"), [contacts(right(arrays)), vss_right], layer = "m2"),
            ],
            symmetry = [
                mirror_x(nets = schematic(), columns = {vss_left: vss_right}),
            ],
        ),
    ],
    statements = [
        exact_gap(comparator, arrays, 0),
        meet(contact_set(comparator, net("topp")), contact_set(left(arrays), net("topp"))),
        meet(contact_set(comparator, net("topn")), contact_set(right(arrays), net("topn"))),
        exclude_fill(
            arrays,
            why = """
                the arrays keep the fill out, and their areas, nearer each other than the layer's
                space, merge over the gap between them
            """,
        ),
    ],
)
```

#### The double-tail comparator

In the [routing script](../../../blocks/double_tail/double_tail.stk.star) both
gate selection and the interface need the input pair. Follow these values from
the first lookup to the two entries of the returned interface.

```python
inputs = matched_nets(net("inp"))
[inp_gate] = gate(input_row, inputs.a)
[inn_gate] = gate(input_row, inputs.b)
input_left = access("input_left", inp_gate, layer = "m2", side = "down")
input_tip = junction("input_tip", layer = "m2")
input_wire = segment("input_wire", input_tip, input_left.landing, layer = "m2", direction = "right")
input_right = image(
    "input_right",
    [input_left, input_wire],
    kind = "mirror_x",
    attach = {inp_gate: inn_gate},
    about = (inp_gate, inn_gate),
)
input_ports = [
    expose(port(inputs.a), input_wire),
    expose(port(inputs.b), input_right.counterpart(input_wire)),
]
```

The script also calls `matched_nets(net("fn"))`. Those two nets are internal to
the block. The following lookup is useful for routing either side. An attempt to
expose `port(stages.a)` on the block must fail.

```python
stages = matched_nets(net("fn"))
stage_rows = [(precharge_row, contacts), (input_row, contacts), (latch_n_row, gate)]
left = [word(target, stages.a) for target, word in stage_rows]
right = [word(target, stages.b) for target, word in stage_rows]
```

#### SAR logic

This small independent example exercises the downstream design's use of names,
dictionary keys and ordering. The route generator wants one track per net
regardless of how many contacts it serves. It needs text only when naming a
route or breaking a tie in the ordering.

```python
def track_inputs(placed):
    by_net = {}
    for contact in placed.pins.values():
        by_net.setdefault(contact.net, []).append(contact)
    supplies = [net("vdd"), net("vss")]
    tracks = []
    for signal in sorted(by_net, key = lambda item: item.name):
        tracks.append((signal, "track_" + signal.name, signal in supplies, by_net[signal]))
    return tracks
```

I replayed both complete procedural programs in Python with stand-ins for
Starlark references, placement and routing. The comparisons covered the ordered
routing calls, including arguments and exports, after mapping references to
their spellings. In the double tail I varied the presence of dummies, room on
the supply rails and the relative gate positions independently. All eight
comparisons agreed. For the SAR I supplied twelve synthetic slices and a
controller with narrow, wide and closely spaced access in separate runs. All
three comparisons agreed, including the case that needed jogs. The
[half-width experiment](#moving-from-strings-to-references-in-scripts) shows why
changing the consumers of `.net` at the same time matters.

#### Fully differential OTA

The [OTA bench](../../../blocks/fd_ota/fd_ota.bench) uses the same fixture in
these three measurements. Each fragment is a value in the measurements
dictionary with its documentation omitted. The fixture establishes the scope.
The measurement establishes the role.

```python
operating_point(
    testbench(follower, output_level = q("0 V"), feedback = q("1 V/V")),
    voltages = [net("outp"), net("outn")],
    currents = [source("VDD")],
)
open_loop_response(
    testbench(follower, output_level = q("0 V"), feedback = q("1 V/V")),
    output = net("diff"),
    source = source("VAC"),
    start = q("1 Hz"),
    stop = q("10e9 Hz"),
    per_decade = 20,
)
broken_loop_gain(
    testbench(follower, output_level = q("0 V"), feedback = q("1 V/V")),
    broken_at = pin("DUT/M11.g"),
    start = q("1 Hz"),
    stop = q("10e9 Hz"),
    per_decade = 20,
)
```

A direct substitution of `pin("VDD.p")` for `source("VDD")` identifies an
endpoint of the right element but fails the source role. A current source in the
fixture is a valid element too. It fails the
[voltage source requirement](../../../ledare/spec/measurements/roles.proto). For
the loop break the MOSFET gate is essential. Substituting its net loses the
location of the break.
