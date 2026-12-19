<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Explicit references in Ledare's authored languages

**Draft for review.** This proposes a source language change. It changes no
reader, circuit, drawing or measurement. Read the
[worked examples](explicit_references_examples.md) alongside it.

In the [StrongARM schematic](../../blocks/strongarm/strongarm.schi) the
following wire has the same spelling in two places.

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
| `part("M1")`, `part("X1")` | One schematic part. An operation needing a child checks that it is an instance |
| `port("inp")` | One logical port of the current boundary |
| `group("outputs")` | One ordered schematic port group, on the DUT in a bench |
| `source("VDD")` | A fixture element eligible for a source role |
| `probe("DUT/X1/mid")`, `probe("DUT/M1.d")` | A voltage reading inside the DUT, using the existing path and leaf rules |
| `device_terminal("DUT/M11.g")` | A hierarchical device terminal, subject to the consuming operation's eligibility checks |
| `site(pin("X3.vdd"), "left")` | Physical access on one placed pin, selected by its local key |
| `landmark("signal")`, `landmark_of(part("XC"), "signal")` | A published local line or a child's line transformed into this drawing |

The table shows the **result of resolution**. The expressions themselves carry
the kind and spelling until the appropriate scope is available. For example a
bench measurement can choose a fixture later, and a private cut can vary by
call. Keep the span of both the operation and its argument. Check the same
conditions at the same stages as today, including inactive variants.

Three details keep the rule reasonably small.

1. **Naming a net can help build it.** A schematic's wires, labels and pin
   assignments collectively establish connectivity. `net("tail")` is a typed
   name, with no side effect and no requirement for an earlier declaration.
   Check the resulting net once all endpoints are known. In a layout the circuit
   already exists and an unknown net is an error. Keep the existing
   [canonical name rules](done/names_and_terminals.md), including the check on
   which pin may name a dotted net. Never convert a pin to its net implicitly.
2. **Selectors have a receiver.** In `site(pin("X3.vdd"), "left")` only the
   sites of that pin are candidates for the second argument. Keep such keys,
   `only_sites` lists and names in a selected port's feed policy as strings. A
   key such as `"left"` is stable when a child is mirrored. It is distinct from
   the direction in `to = "left"`. Likewise keep
   `child("dac").port_group("bottom_plates")` and `bench().response`.
3. **Some arguments already have a language.** Keep row patterns such as
   `"M3 | M4"`, expressions over parameters, layer choices, quantity literals,
   result paths and lookup keys. A row pattern has its own parser and
   individually addressable members. Do not turn it into a list of calls. Keep
   the existing name grammar and
   [path parser](../../ledare/circuit/references.rs).

Use one spelling per operation after migration. No optional string shorthand,
aliases for circuit names in declarative files, or general expression language
for constructing references. Use the existing script languages for computation.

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
| No port named `ipn` | `ipn` is unknown on this boundary. Did you mean `inp`? |
| `inp` exists but no entry supplies it | Show its declaration and the active interface. Suggest `expose` or `forward` |
| The column carries `inn` | Name the column, its net and the requested port `inp` |
| A forward and an exposure both supply `inp` | Point to both producers, including a group member's origin |

A private drawing is the useful test of this explanation. It has no schematic of
its own. The [cut calculation](../../ledare/layout/stick/frontend/parts.rs)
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

**Alternative worth reviewing.** `expose("inp", input_column)` reads naturally
as defining a physical entry. It saves one call per explicit entry. I prefer
`expose(port("inp"), input_column)` because the author selects an existing
boundary object, including in a private drawing. The same reference then works
in `reaches`, `continuable` and `connect`. If we choose the shorter form,
reserve it for defining an entry and keep references in the other operations.
Avoid overloading `port` by arity to both define and select.

This is a proposed change to the spelling in
[physical interfaces](physical_interface.md). That project can proceed
independently. Preserve its ownership, site identity, default selection,
optional access and attachment checks.

## Should a join repeat its net?

[Stick](../stick_format.md) checks that the net on a wire, rail or strap agrees
with each of its joins. Compare these candidates.

```python
wire(net("outp"), outp_gates, gate(latch, net("outp")))
wire(net("outp"), outp_gates, gate(latch))
```

I would try the second form for all three owners. A join describes how to
connect the owner's net. It has no independent electrical identity before
binding. A contact set can stand alone and has a net of its own.

```python
wire(net("tail"), contacts(pair), contacts(tail_row))
column(net("ibias"), over = contact_set(pair, net("tail")))
```

The second line is a layout fragment inside a column list. Placing the bias
column over tail contacts does not join the two nets. Another use of a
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
[negative fixtures](../../ledare/layout/stick/frontend/check_fixtures/nets.stk)
deliberately violate this rule. Running the rewrite blindly on a broken file
could hide a real error.

### The mistake the repeated name catches

I tried a pair of edits to the [buffer](../../blocks/buffer/buffer.stk). Its two
inverters both contribute pins to both supply tracks. Start with one deliberate
cut choice on the positive supply. The fragments omit the unchanged layer and
edge arguments.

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
| Exchange joins with the original explicit names attached | Both fail the [net agreement check](../../ledare/layout/stick/frontend/checks.rs) at declaration time |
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

### Recommendation and cost

Make the net explicit **once per route** in declarative Stick. A reviewer can
see the changed cut choice on the two supply wires above. Swapping two otherwise
identical unqualified joins on the same row makes no change. The real loss is a
diagnostic on moving a join with a different row, selector, label or technique.
A valid destination can silently change the affected pins. That risk remains for
hand edits. Retaining both names everywhere is the conservative alternative if
reviewers value this diagnostic more.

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
+    contacts(stages, without = [site(pin("X3.vdd"), "left")]),
+    contacts(stages, only = [site(pin("X3.vdd"), "left")], cuts = "one"),
```

This assumes an ordinary left site. To add an optional site, use just `only`
alongside the default join. The default already omits it.

### Binding and editing rules

- Bind `contacts` and `gate` at their syntactic owner before existing expansion.
  Walk through halves, lists, `inner`, `outer`, labels and cut options. A label
  names the bound occurrence. Reusing the label in a statement cannot rebind it.
  Reject a free join. Keep net checks on columns, vias, rails and every
  independently named endpoint. Never search for a suitable net.
- Keep `contact_set(row, net(...))` explicit in all contexts. A script's
  `contacts(row, net(...))` also stays explicit. It returns actual terminals
  before the script may even have decided which wires to build.
- In an editor distinguish **move** from **reconnect**. Preserve the resolved
  pins on a move or refuse the move. For a reconnect show the old and new nets,
  affected endpoints and cut choices. Never carry a selection onto a different
  net during a format, reorder or migration. A source comparison tool can show
  those same differences next to a text diff.
- Test the alternative with repeated typed nets alongside the shorter form
  before freezing the grammar. Use the buffer swap, a copied join between unlike
  rows, and a changed `when` that activates a different row definition. Avoid a
  hybrid where adding a cut option changes how a join binds.

## Language inventory

The proposed boundary is circuit references in the authored formats. Operations
that already identify a particular object by a handle, receiver or specialised
syntax can keep doing so.

| Reader | Change | Keep |
| -- | -- | -- |
| [Drawn schematic](../schematic_format.md) | Nets on wires and labels, pin endpoints and positions, references in symbol lists, complements and intents | Part and port declarations, coordinates, symbol art, child lookup |
| [Schematic script](../schematic_scripts.md) | Pin assignments take nets, intents take the kinds they check, symbol port lists take ports | Computed names, child records, instance keyword names, `no_connect()` |
| [Stick](../stick_format.md) | Route nets, contact sets, filter pins, technique subjects, device keys such as `turned`, physical port and placement references | Pattern syntax, layout handles, bracket and selection semantics |
| [Layout script](../procedural_layouts.md) | Explicit nets for contact queries, typed pin filters and circuit subjects | Placed objects, local route names, row identifiers, routing terminal sources and script control flow |
| [Bench](../bench_format.md) | Fixture ground, wires, labels, measurement roles, grouped source bindings | Element declarations, fixture handles, condition formulas and values |
| [Spec](../bench_format.md#a-spec) | Circuit references in arguments that explicitly consume them | Measurement handles, result fields and map keys, test names, requirement paths |
| [Look](../looks.md) | Circuit operands of voltage and current queries, inline and altered measurement roles | Query names, selectors for tests and activities, simulation labels, existing path and extracted node semantics |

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
[inverter](../../blocks/inverter/inverter.schi) and
[preamp](../../blocks/preamp/preamp.schi). Preserve the distinct declaration
keys in `parts = {"M1": ...}`. Resolve typed keys before checking uniqueness. In
declarative dictionaries allow only the expected literal reference constructor
in such a key position. In scripts give references equality and hashing by kind
and canonical spelling within the scope that consumes them. Keep references
distinct from strings. No implicit conversion during lookup.

For [generated arrays](../../blocks/cdac/cdac.schi.star), construct the spelling
first. Keep computed device names on declarations.

```python
for k, bit in enumerate(bits):
    capacitor("C" + bit, "mim", a = net("top"), b = net("b" + bit), multiplier = 1 << k, **unit)
```

This revisits the
[decision to use string nets in scripts](../internal/decisions/schematics.md).
There is still no preliminary `top = net("top")` declaration. A script can use
loops and helpers, and can call a constructor on the existing string fields of a
[port group record](done/port_groups.md). Keep record names for display and
computation. Test tied pins, open members and independently renamed parent nets.
In particular never bind by the child's local name where the parent net is
needed.

### Bench roles

In the [StrongARM bench](../../blocks/strongarm/strongarm.bench), what does
`supply = "VDD"` name? The
[measurement schema](../../ledare/spec/measurements/library/comparator_cycles.proto)
requires a voltage source. In the
[inverter bench](../../blocks/inverter/inverter.bench)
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
[role table](../../ledare/spec/format/roles.rs) and measurement descriptions.
Require `net`, `source`, `probe` and `device_terminal` respectively for
`ledare.Net`, `ledare.Source`, `ledare.Probe` and `ledare.Terminal`. Keep the
current voltage-source and terminal eligibility rules. Check each member of a
repeated role. For the [mirror bank](../../blocks/mirror_bank/mirror_bank.bench)
keep the checked association with the DUT's group.

```python
ammeters = sources_for(
    group("outputs"),
    [source("AA"), source("AB"), source("AC"), source("AD")],
    terminal = "n",
)
```

Here `"n"` selects one end on each source. Preserve declared order and check the
correspondence on the effective fixture before lowering. Reject a transposition
even when the references all resolve. Preserve the same checks in inline and
altered calls in a look.

Use `v(net("clk"))` for a fixture voltage, `v(probe("DUT/tail"))` and
`v(probe("DUT/M1.g"))` for internal voltages and
`i(device_terminal("DUT/M1.d"))` for a device current. Retain the existing
distinction between saving a net, reading a physical point and inserting a
meter. The current reader and a measurement that breaks a MOSFET terminal can
impose different restrictions on the same kind of reference. Keep postlayout
node selections in their existing domain. Preserve the generated column names
such as `v(clk)`, result keys such as `currents["VDD"]`, and probe paths. A key
indexes a result that already exists.

## Migration and acceptance

1. **Inventory before rewriting.** Enumerate reference slots by reader and
   resolved kind, including dictionary keys, optional entries, filters, intent
   lists, private cuts, inline measurements and look overrides. Classify each
   remaining string as a declaration, reference, scoped key, embedded language
   or value. Check the readers and formatter together. Audit script globals and
   locals for collisions with proposed words. The preamp already uses `net` and
   `pin` as variables. Rename those bindings where they would mask constructors.
   Never rename circuit objects to clear such a collision.
2. **Preserve resolution.** Add a typed source node with span in each front end
   as needed. Share the spelling checks and kind vocabulary. Lower into the
   existing circuit, placement and measurement representations. Keep names,
   scope and lookup order. Reject a bad kind even if the spelling happens to
   exist in both namespaces. For `supply = net("VDD")` at a source role, show
   the role, expected source and supplied kind. Only suggest `source("VDD")` if
   that source exists. Check unknown names separately.
3. **Migrate by language.** Read and validate old inputs before changing syntax.
   Use the reader's known argument kinds, including the measurement schema.
   Never guess by punctuation or case. Preserve comments, order, conditions,
   choices and source locations for diagnostics. Skip an entire invalid owner
   and report it rather than repair a disagreement. Review computed script
   arguments and overloaded operations by hand. Keep each reader, formatter,
   guides, fixtures and examples in sync. Migrate the physical interface
   spellings once that API is available.
4. **Compare before removing old readers.** Compare canonical modules, port
   order, intents, hashes and schematic scenes. Compare resolved joins by owner,
   net, pin, site, via choice and order, followed by placement, layout goldens
   and extraction. Compare measurement parameters, plans, saved and metered
   paths, result keys and numerical reports. Separate source spans from semantic
   comparisons. Run both PDKs, variants, framework tests, negative cases,
   formatter round trips, full build, tests and lint.
5. **Exercise editing.** Change one pin to a site, move a join, reconnect it,
   change one source and undo each edit. Check that the corresponding source
   change stays local and that the viewer can select the resolved objects. These
   are tests of the source model. Building a GUI can wait.

Preserve a migration guide for external blocks, with before and after examples.
Use redistributable fixtures for automated regressions. The downstream project
is useful for design evaluation and must remain optional.

## Questions for review

- Is rebinding joins worth losing the repeated-name diagnostic in text edits?
  The buffer experiment is the decision case.
- Does `expose(port("inp"), input_column)` make the boundary clear enough to
  justify the second call? Compare the worked layout with its predecessor.
- Do the benefits of typed keys in symbol and device dictionaries justify
  extending the literal-key grammar? Compare those with the keys already scoped
  by a receiver.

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
