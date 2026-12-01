<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: Stick, a stored form of a block's rows and routing

Status: built, steps 1 to 5 ([Steps](#steps)). The front end, the crate
`stick_frontend` in `ledare/layout/stick/frontend/`, reads a stick diagram,
prints it, evaluates its formulas and checks it in each variant of its block,
and the seven example diagrams pass in every declared variant of their blocks,
but the Miller OTA's on sky130A. No block draws from one yet. The format is
defined in [stick_format.md](../../stick_format.md), and the decisions are in
[decisions/routing.md, Stick diagrams](../../internal/decisions/routing.md#stick-diagrams),
with buffa's in decisions/pdks_and_tools.md and the build's inputs in
decisions/blocks.md. The paper prototype explored the format: readers'
translations of four blocks, seven example documents, sketches of a view, and a
comparison with today's layout files. That MR stays unmerged as the record. Two
proposals build on this one: [routing_view.md](routing_view.md), the view that
draws a stick diagram and any lowered layout, and
[stick_blocks.md](stick_blocks.md), the lowering of a stick diagram to the
routing IR and the blocks' port from pictures. An editor will be a proposal of
its own.

Built, MR by MR:

- **The build's inputs** (commit f57ad331d): each variant's merged parameters in
  binary, `name_<pdk>_parameters.binpb`, and its circuit from its schematic
  alone, `name_<pdk>_schematic_circuit.binpb`.
- **Step 1, buffa in the build** (commit 42e521769): the crates,
  `buffa_rust_library` in `tools/buffa/defs.bzl`, its test, and the circuit's
  crate, `//ledare/circuit:circuit_rust_proto`.
- **Step 2, read and print** (commit d12976f0c): Ruff's crates, `Schema`,
  `read`, `print`, `format` and `stick_fmt`, `.stk` files in `//:format` and
  `//:format.check`, Ledare's fixtures of reading, and the seven examples in
  `framework_tests/stick/`, read and printed back byte for byte by
  `//framework_tests:stick_diagrams_test`.
- **Step 3, each variant's values** (commit 9b7b951f3): `switches` and
  `evaluate`, with Ledare's fixtures of evaluation, and the seven evaluated in
  their blocks' 21 declared variants and PDKs.
- **The checks' contract** (commit 28f48f5dc, docs): which checks of each
  statement are `resolve`'s, the lowering's and `finish`'s
  ([stick_format.md, Intents, and where each statement is checked](../../stick_format.md#intents-and-where-each-statement-is-checked)).
- **Step 4, the checks in each variant** (commit 6e6c2bf06): `Facts`, the nets'
  images under the schematic's pairs (`name_<pdk>_net_images.binpb`, written by
  the circuit's action), `resolve` and its `Variant`, `stick_check`, Ledare's
  check fixtures, and the seven resolved in every variant, their unpaired points
  pinned in `framework_tests/stick/<block>_unpaired.txt`. The checks found
  nothing to correct in the seven.
- **Step 5, the decisions and the reference** (commit cf1a538d1, which moved
  this page): the decisions recorded, stick_format.md made to say what the front
  end settled, and the decisions that a stick diagram departs from saying so.

Where the steps departed from this page:

- **Step 1 runs buffa's code generator as a binary** over the descriptor sets
  that `proto_library` builds, not buffa's protoc plugin, whose files are one
  per proto and per package, which the rule would declare before it knows the
  packages. So `buffa-codegen` is a third pinned crate. The rule refuses a proto
  that imports another `proto_library`'s files, until a proto needs it.
- **Step 2 narrows `T?` by tests of `== None`**, which stick_format.md had ruled
  out: three of the seven examples don't type without it. It prints a table's
  keys alphabetically, whatever its key, as the formatter of `//:format` reads a
  file without its block's descriptor and can't know an enum's order. It adds
  `format(text)`, which reads a text's shape alone, for that formatter.
- **Step 3 names the collection of a variant's values `Values`**, as
  `Evaluated<T>` is each formula's value and one type can't be both: `evaluate`
  returns `Values`, and `resolve` takes `&Values` where "The functions" below
  writes `&Evaluated`.
- **Step 4 settled how `resolve` judges symmetry and the written order without
  distances**, which stick_format.md now states, and changed nothing in the
  format.

## Names

**Stick** is the format. A block's file in it is its **stick diagram**,
`<block>.stk` in the block's package. "Stick diagram" is the practitioners' word
for a layout drawn by its topology and not to scale, which is what the file
says. The front end is the Rust crate `stick_frontend`, and Stick's
**expansion**, which compiles a checked variant into the rows' declarations and
the routing IR, is beside it in `ledare/layout/stick/expansion/`. The routing
view shows a stick diagram in the **stick view**, and the lowered layout, to
scale, in the **layout view** ([routing_view.md](routing_view.md)).

## Why

- **A picture is a poor thing to read and write by hand.** A routing picture
  (pictures.md, deleted since) is a good abstraction, and agents edit it well,
  but an analog designer who isn't its author can hardly review one. Swapping
  two columns and their mirror images in the folded cascode is 60 to 80 lines of
  its picture and 4 of its stick diagram.
- **A stored form that tools read and write.** A viewer, and later an editor,
  need a document that they can read and write without parsing a drawing. A
  stick diagram is one, and it lowers to the general IR that the lowering takes
  from each of its clients ([lowering.md](lowering.md), "A program on a general
  IR").
- **Every row, rail, track and column has a name** that an edit elsewhere
  doesn't move, so a statement or a report names what it means. A picture has no
  room to name them all.
- **One diagram covers every variant and PDK**: formulas over the parameters and
  the PDK's name, and `when` on entries that come and go. One document covered
  the voltage divider's four pictures and both PDKs.
- **Mistakes that a picture draws are refused.** A column on the wrong net is a
  diagnostic at its place in the text.

Against it, from the paper prototype: a stick diagram is four to five times as
long as the picture, and its geometry and symmetry can't be reviewed without a
view. The routing view answers the second.

## What a stick diagram is

One file per block, in Python's expression syntax with none of Python's meaning.
The front end reads it: Python never runs it.

- Three sublanguages: formulas compute values from the parameters (`p()`) and
  the PDK's name (`pdk()`); references name things; definitions make things,
  statements and joins. No position takes a thing as a value, so each thing is
  defined in exactly one place.
- `n := word(...)` labels a thing where it is defined, and `n = formula` names a
  formula. Every row, rail, track and column is labelled.
- Everything is written out, with no shorthand for a crossing or a mirrored
  half. A symmetry is a statement, which the front end checks.
- The diagram states a choice of the solve where the design wants one (a via's
  cuts, an order, a gap), in the forms of today's statements. What a solve chose
  and nobody decided isn't written.
- Its orders narrow the solve's choices and never keep the layout legal: a
  diagram with fewer orders still draws correctly
  ([stick_format.md, What the order binds](../../stick_format.md#what-the-order-binds)).
- One canonical text, which the formatter writes.

The voltage divider, for its two chains (2 + 1 and 2 + 2 units) on both PDKs:

```python
gf180 = pdk() == "gf180mcuD"
two_below = p().bottom_units == 2
out_edge = "bottom" if two_below else "top"
chain_layer = {"gf180mcuD": "m2", "sky130A": "m1"}[pdk()]
end_layer = {"gf180mcuD": "m3", "sky130A": "m1"}[pdk()]

layout(
    frames = [
        frame(
            columns = [
                vin_pin := column("vin", to = ["top", "bottom"], pin = True),
                left_end(chain, body),
                out_pin := column(
                    "out",
                    over = contact_set(chain, "out"),
                    to = out_edge,
                    pin = out_edge,
                ),
                right_end(chain, body),
                vss_pin := column("vss", to = ["top", "bottom"], pin = True),
            ],
            rows = [
                chain := resistors(
                    "R0 R1 R2 R3" if two_below else "R0 R1 R2",
                    body := rail("vss"),
                    turned = ["R0", "R2"] if two_below else ["R1"],
                ),
            ],
            straps = [
                strap("vin", vin_pin, contacts(chain, "vin"), layer = end_layer),
                strap("top1", contacts(chain, "top1"), layer = chain_layer),
                strap("out", [contacts(chain, "out"), out_pin], layer = chain_layer),
                strap("bottom1", contacts(chain, "bottom1"), layer = chain_layer, when = two_below),
                strap("vss", contacts(chain, "vss"), vss_pin, layer = end_layer),
                strap(
                    "vss",
                    body,
                    via(vss_pin, cuts = None if gf180 or two_below else "one"),
                    layer = "m2",
                ),
            ],
        ),
    ],
    statements = [
        width(
            (
                ["bottom1", "out", "top1", "vin", "vss"]
                if two_below
                else ["out", "top1", "vin", "vss"]
            ),
            p().wire_width,
            when = gf180,
        ),
        width(["out", "vin", "vss"], p().wire_width, when = not gf180),
        require(
            p().top_units == 2 and (p().bottom_units == 1 or two_below),
            why = "the chains are written for 2 + 1 and 2 + 2 units; the authored construction draws any",
        ),
    ],
)
```

`p().wire_width` is a `ledare.Length` that may be unset, so its type is `Int?`,
and a `width` whose value is `None` doesn't exist in that variant. The divider's
layout refuses a width of 0 nm today; `width` checks that of any value.

The layers are tables, which name each of the divider's PDKs: a PDK added to the
divider is refused at each until it is given its layers there. `gf180` is a
switch, whose `not gf180` is every other PDK, one added later too.

On gf180mcuD the divider's layout does two things that this diagram doesn't say.
Each head that the chain leaves is left by two landings, for electromigration
(decisions/blocks.md, "On GF180MCU, each head that the divider's chain leaves is
left by two landings, ..."), which a diagram can't write
([stick_blocks.md](stick_blocks.md), "Porting a picture"). And `vss`'s landing
on the rail keeps one cut of via1, which its parameters state today: a strap's
landing on a rail's end, which a diagram can't name ("Open questions", "One
contact of a set"). The divider's port settles both.

## The front end

A Rust crate, `stick_frontend`, in `ledare/layout/stick/frontend/`: a stick
diagram declares a layout's rows as well as its routing. It reads a stick
diagram and checks it; Stick's expansion, in `ledare/layout/stick/expansion/`,
lowers it ([stick_blocks.md](stick_blocks.md)), and depends on the front end,
never the reverse ([decisions/routing.md](../../internal/decisions/routing.md),
"Stick's expansion depends on its front end, never the reverse, ..."). The front
end is Rust so that the view, and later an editor in a browser, use the same
code, and as Ledare ports Python to Rust where Python strains its Bazel build.

### Parsing

Ruff's parser crates (`ruff_python_parser`, `ruff_python_ast`,
`ruff_text_size`), from crates.io, where Astral publishes them from Ruff's
repository. They are pre-1.0 and versioned with Ruff, so the version is pinned
and an upgrade is an MR of its own. Ruff's syntax tree stays inside `read`: the
front end's own types are what every other function takes. Every node keeps its
text range, so each diagnostic stands at its exact place.

### The functions

```rust
impl Schema {
    pub fn new(pool: &DescriptorPool, parameters: &str, pdks: &[Pdk])
        -> Result<Schema, Vec<Diagnostic>>;
}
pub fn read(text: &str, schema: &Schema) -> Result<Document, Vec<Diagnostic>>;
pub fn print(document: &Document) -> String;
pub fn switches(document: &Document, parameters: &DynamicMessage, pdk: Pdk) -> Switches;
pub fn evaluate(document: &Document, parameters: &DynamicMessage, pdk: Pdk)
    -> Result<Evaluated, Vec<Diagnostic>>;
pub fn resolve(document: &Document, switches: &Switches, evaluated: &Evaluated, facts: &Facts)
    -> Result<Variant, Vec<Diagnostic>>;
```

- **`Schema`:** the parameters' field types, read from a `DescriptorPool` of the
  block's descriptor set and the full name of its parameters message, and the
  PDKs that the block's parameters files are keyed by, which the block's BUILD
  gives. Formulas are typed against it at reading, without any variant's values.
- **`read`** refuses everything that
  [stick_format.md, Reading refuses](../../stick_format.md#reading-refuses)
  lists, so a `Document` is a stick diagram whose names all resolve to things of
  the kinds their positions allow and whose formulas all type.
- **`Document`:** the tree as written, with each node's text range.
  - A definition position holds
    `Labelled<T> { label: Option<Label>, thing: T }`.
  - A reference position holds `Ref<K>`, a name known to be bound to things of
    kind `K`.
  - A formula position holds a `Formula<T>`, typed.
  - So a thing has one place in the `Document` by construction.
- **`print`** is the formatter. `print(read(t))` is `t` for every canonical text
  `t`, and `read(print(d))` is `d` but for text ranges.
- **`switches`** evaluates each switch in a variant, so each entry's presence,
  and **`evaluate`** each formula, as `Evaluated<T> { value, source }`, the
  source being a literal, a parameter or a computation. Formulas name no things,
  so neither needs a reference resolved. `switches` can't fail: a switch that
  fails to evaluate is unknown, and its failure is `evaluate`'s diagnostic.
- **`Facts`:** what the checks read of the block in the variant: the PDK's
  layers, and of the variant's circuit its nets; its devices, their kinds and a
  MOSFET's terminals, whose nets `clear` allows over its rows; its ports, their
  roles (a `shield`'s `by` is a supply or ground) and their edges (`pins_at`);
  and its matched groups, their members and the properties that they ask for
  (`MatchGroup.geometry`: `same_metal` serves `EQUAL_METAL_COVERAGE`, and
  `allow_unrelated_conductors` names a group of `NO_UNRELATED_CONDUCTORS`). The
  build writes the circuit from the schematic alone, before the layout
  (`name_<pdk>_schematic_circuit.binpb`, a binary `Package`, commit f57ad331d),
  and `circuit_rust_proto` reads it. The circuit lacks one thing that the checks
  need: the images of its nets under the schematic's pairs, which `single_cuts`
  and `least_spaces` read. It holds the pairs (`SymmetryPair`, `MirroredPair`),
  and Python computes the images from them over the package's modules
  (`symmetry.partial`, ledare/circuit/symmetry.py), as `Layout.state` reads them
  today. The action that writes the circuit writes them too, in a message of
  their own, so that one function defines them for the layout and the front end.
- **`resolve`** runs every check of
  [stick_format.md, Each variant checks](../../stick_format.md#each-variant-checks),
  each statement's included, and returns a `Variant`: the entries that exist,
  with ids, each reference to the one definition that exists, each formula's
  value, and the points that no symmetry statement gives an image
  ([stick_format.md, The symmetry statements and their listed points](../../stick_format.md#the-symmetry-statements-and-their-listed-points)).
  A `Variant` is only of a variant that passes every check, and it is what the
  lowering reads.
- **`Diagnostic`:** a text range, a message, and the variants that it holds in,
  or none for one of reading.

The view draws from a `Document`, its `Switches` and its `Evaluated`, so a
variant that fails a check still draws, its diagnostics at their places
([routing_view.md](routing_view.md)).

### The parameters

The front end takes each variant's parameters as a decoded message, and parses
no text format. Its caller decodes the variant's merged parameters in binary,
which the build writes beside the textproto that it writes today (Python merges
the parameter files). The front end types them by the real descriptors, not by a
schema of its own.

### The protobuf library

**buffa**, for Ledare's Rust but the solver kernel and the merge tool, which
keep prost.

The blocks' parameter protos are edition 2023, all 18, and so are Ledare's
`parameters.proto` and `units.proto`. Neither prost-build (0.13.1,
rules_rust_prost's toolchain; its master too, tokio-rs/prost#1031) nor
prost-reflect (0.16.5; its master too) reads edition 2023: prost-build fails
with "unknown syntax: editions", and prost-reflect panics while it builds that
error. The schemas stay as they are. buffa 0.9.2's `DescriptorPool` and
`DynamicMessage` read them: tested on the Miller OTA's descriptor set and its
sky130A variant, `has()` right, nested messages read, and the bytes written back
the same. Two of its answers the `Schema` takes from the raw
`FileDescriptorProto` instead:

- `presence()` is `Explicit` for every singular message field, also one marked
  `LEGACY_REQUIRED` (a choice of buffa's, `pool.rs`);
- an unset scalar reads zero, not its `[default = ...]`.

The solver kernel and the merge tool keep prost (`@rrprd//:prost`): what the
kernel links and the bytes that the merge tool writes are in every solver
action's key, so a change to either reruns every simulation, about 28 CPU-hours
at commit 22a235d3c (decisions/netlists_and_simulation.md, "A solver action runs
the kernel alone, ..." and "Merging is a Rust program, ..."). Keeping them on
prost means that no upgrade of buffa reruns a simulation. A codec of the
kernel's own is out of scope.

## Decided

In discussion of the paper prototype and of this proposal. Each is recorded in
[decisions/routing.md, Stick diagrams](../../internal/decisions/routing.md#stick-diagrams),
but buffa's, in decisions/pdks_and_tools.md.

- **The format is distinct from the IR, and lowers to it.** A stick diagram is a
  client of the IR, as a picture is.
- **Its orders narrow the solve's choices; they don't keep the layout legal.** A
  layout that fails with fewer orders shows a bug in the lowering, not a binding
  that the diagram lacks, unless the diagram asks more than the lowering can
  complete within reasonable work (decisions/routing.md, "A diagram that the
  lowering fails on, ...").
- **No preference for the written order** where it doesn't bind, as for
  pictures.
- **Keeping a layout the same across edits isn't a goal of its own.** Where a
  relation matters, the diagram states it.
- **Cuts in the forms of today's statements.**
- **No argument decides a word's result kind,** and keywords that mustn't be
  written together are one keyword: `pin` takes an edge, `True` or two things,
  and `row` is for transistors, with `resistors` and `capacitors` for passive
  rows.
- **Labels, not values.** `:=` labels a thing where it is defined; `=` binds
  formulas only. Frames are defined where they stand, and labelled where a
  statement names them.
- **A `Document` is only of a text that reads.** Dangling names, wrong kinds and
  unused formulas are refused at reading, not held for later checks. An editor
  defines a formula at its first use and removes it with its last, and offers
  only references of the kinds that a position allows. Whether deleting a thing
  that others name refuses or removes the references too is the editor's
  question; the format allows both.
- **No comments.** A note is a `why`, which stays with its entry through the
  formatter; reading refuses `#` comments, which `print` couldn't keep in place.
- **Tables beside `if`/`else`.** A choice by the PDK or an enum may be a table,
  `{"gf180mcuD": "m2", "sky130A": "m1"}[pdk()]`, which names every value that
  its key can take, with no default, and `pdk()` is of the block's own PDKs. A
  `Bool` stays `if`/`else`, which a table of `True` and `False` would only write
  backwards.
- **Single cuts are the diagram's, with no reason of their own.** `cuts = "one"`
  and `single_cuts(nets)`, under a formula where they are some variants'; a
  block on Stick has no `single_cuts` in its parameters. The reason is written
  once, where the sign-off reads it: the block's BUILD lists each net and cut
  layer that keeps single cuts, with its count and a reason (`redundant_cuts`),
  and repeats the parameters' reasons today.
- **The schematic's intents stay the schematic's, and each statement is today's
  technique, checked where today's is.** A diagram neither states nor weakens an
  intent: its symmetry statements pair the construction's points, and the
  matching test, the symmetry test and the extracted checks hold the intents on
  the drawn cell. `resolve` checks what the diagram, the schematic and the
  variant's values establish, as `expand` and `Layout.state` do today; the
  lowering states each statement on the layout, as `Layout.state` does, and
  draws it; `finish` and sign-off check the drawn cell. The front end does no
  physical check
  ([stick_format.md, Intents, and where each statement is checked](../../stick_format.md#intents-and-where-each-statement-is-checked)).
- **The front end takes decoded messages**, typed by the real descriptors.
- **buffa, and prost for the kernel and the merge tool,** as above.
- **Ruff's parser,** not one of the project's own.
- **The view is needed to use the format; an editor isn't.** Agents and people
  edit the text.

## Steps

Each step is an MR, or a few. The seven example documents of the paper
prototype, which are in this format since its version 18, are the fixtures of
real blocks: they go in `framework_tests`, which may depend on the blocks'
descriptors and circuits, as a test of Ledare that needs real blocks does. The
rules' own fixtures are Ledare's, in the crate.

1. **buffa in the build.**

   - `buffa` and `buffa-descriptor` (its `reflect` feature) from crates.io,
     pinned in `//third_party/rust`'s lockfiles.
   - A rule, in `tools/buffa/defs.bzl`, that generates buffa's Rust from a
     `proto_library` with its protoc plugin, for the messages that Ledare's Rust
     reads with fixed types: the circuit, and the lowering's messages once they
     exist (lowering.md, step 11).
   - A test beside the rule that reads an edition 2023 descriptor set and a
     message of it, dynamically, with `LEGACY_REQUIRED` fields and a scalar
     default, on a test proto of its own.
   - decisions/pdks_and_tools.md's entry on Rust crates and the protobuf runtime
     edited to say buffa, and that the kernel and the merge tool keep prost and
     why.

   Moving the schematic parser from prost to buffa isn't needed by any later
   step, and can come at any time.

2. **Read and print.** Ruff's crates; the `Schema`; `read`, with every rule of
   reading; `print`; a `stick_fmt` binary, and `.stk` files in `//:format` and
   `//:format.check`. Done when the seven read and print back to themselves byte
   for byte, and Ledare's fixtures refuse each rule of reading with its
   diagnostic at its place, in golden files.

3. **Each variant's values.** `switches` and `evaluate`, on each variant's
   merged parameters in binary, which the build writes (commit f57ad331d). Done
   when every formula of the seven evaluates in every declared variant of their
   blocks, and Ledare's fixtures fail each way that a formula can.

4. **The checks in each variant.** `Facts` from each variant's circuit, which
   the build writes from its schematic (commit f57ad331d), and the images of its
   nets under the schematic's pairs, which the action that writes the circuit
   writes too. `resolve` with every check of stick_format.md's "Each variant
   checks", each statement's included, as
   [stick_format.md, Intents, and where each statement is checked](../../stick_format.md#intents-and-where-each-statement-is-checked)
   assigns them to it, and none of the lowering's or `finish`'s; and `read`
   refuses a blank `why`, which `Layout.state` refuses today. A `stick_check`
   binary, which checks a diagram in every declared variant of its block and
   prints each diagnostic with its place and its variants, and the points that
   each symmetry statement leaves without an image. Done when the seven pass in
   every variant of their blocks, and Ledare's fixtures fail each check. No
   reader checked the seven against their blocks, so this step corrects them
   where they are wrong, and its MR lists what it corrected.

5. **The decisions and the reference.**

   - decisions/routing.md gains a section, "Stick diagrams", with the decisions
     above.
   - The decisions that a stick diagram departs from say so:
     - decisions.md's "Python for block code" and "Protobuf for Ledare's own
       data formats", and their entries in decisions/blocks.md: a block's stick
       diagram is a `.stk` file, which people and agents read and write and the
       front end types;
     - decisions/rows.md's "Blocks write their rows in Python", which rejects a
       text notation as a language to learn, with a parser to keep and no editor
       or type checker that knows it: a stick diagram writes them too, in
       Python's syntax, with Ruff's parser, typed and checked by its front end.
   - stick_format.md drops its note that nothing reads the format yet, and says
     whatever the front end settled differently.
   - The proposal moves to `done/`.

   CLAUDE.md gains its row for stick diagrams when a block first draws from one
   ([stick_blocks.md](stick_blocks.md)).

Steps 2 to 4 come in order, each after the one before it; step 1 comes before
step 2's `Schema`.

## Open questions

Answered by the steps:

- **Narrowing** of a `T?` by a test of `== None`, which the format had ruled out
  "until a diagram needs it": three of the seven need it, and step 2 built it.
- **Four changes to the paper prototype's version 17**, which stick_format.md
  states, and which step 2 built as it states them:
  - every file ends in `layout(...)`, and a frame takes its symmetry statements
    as `symmetry`: in version 17 a file ends in a `frame` or a `side_by_side`,
    and which statements a frame takes depends on where it stands;
  - `contact_set(of, net)`, a reference, where `over` and `about` name a net's
    contacts: version 17 writes `contacts(of, net)` there, which is a join that
    takes `cuts` everywhere else;
  - one `cuts` keyword of type `"one"` | `"two_x"` | `"two_y"`, and the
    statement `single_cuts(nets)`: version 17 writes `cuts = 1` or `cuts = 2`
    with `along =` exactly where `cuts` is 2, two keywords that constrain each
    other, and `cuts(1, nets = ...)`, whose `1` is its only value;
  - `least_gap(a, b, n)` and `exact_gap(a, b, n)`: version 17's
    `gap(a, b, least = , exactly = )` takes exactly one of two keywords of one
    type, which a signature can't say, and doesn't say what a `None` length
    means.
- **The side of a capacitor's contacts** (`capacitors(contacts=)`, which today's
  row requires, as a row of transistors its `sd`), which the Miller OTA states:
  stick_blocks.md's step 1b made it a required keyword,
  `capacitors(pattern, *, contacts, turned = [])`, rather than a side that the
  rows' placement chooses.

Still open:

- **What today's rows declare that the format doesn't:** a tap's own width
  (`tap(width=)`, a guard ring's, which a ring's sides take), which no block
  uses today.
- **Today's statements that the format lacks.** `least_widths`, `no_end_pads`,
  `no_notch_fill`, `least_enclosures` and `least_end_caps`, which keep G13's
  minima for a reason (pictures.md, "Techniques", deleted since), and which no
  block states today; and `no_matched_enclosures`, which the double tail's
  sky130A parameters and the StrongARM's variant state, before anything is
  drawn, as the rows draw by it. Whether a diagram states them, or the
  parameters keep them, waits for the port of a block that states one: the
  double tail and the StrongARM state the second.
- **Fields with no reading:** `double`, `ledare.Ratio` and repeated fields other
  than the pins, until a diagram needs one.
- **Frames per variant:** closed by the Miller OTA's port, whose diagram holds
  its two PDKs' constructions, three frames on gf180mcuD and two on sky130A: a
  frame takes `when`, as an entry does (decisions/routing.md, "A frame takes
  `when`, as an entry does, ..."; stick_blocks.md, step 5).
- **Single cuts in a variant that the diagram's author didn't foresee.** Today a
  sweep's variant states its own in its parameters. A diagram states them under
  a formula, so a new variant that needs another via at one cut needs the
  diagram edited, or gets what the solve leaves.
- **Cuts beyond today's statements:** two cuts with their axis left to the
  solve, more than two, two on every via of a net, and what a `cuts` on one of
  two joins that stand at one place means for the other. Each waits for a block
  that needs it.
- **One contact of a set.** Eleven vias of the seven can't be named: one end of
  a set that a wire takes whole, a contact or gate strap in the middle of a set,
  and a strap's landing on a rail's end. The diagrams leave them to the solve.
- **A group of a row's pattern**, for a row without a `|`, or one of two groups
  of a device in one half.
- **A via held on the mirror axis** when its net has a partner net.
- **A column between two bands' ends, whose order the rows' placement decides.**
  The rows' placement centres every row on the axis and sizes it from its
  devices, so which of two bands' left ends stands further left follows from
  their widths, which the parameters may change; nothing in a diagram orders
  them, and one `left_end` naming both doesn't. A column written between them,
  `left_end(a), x, left_end(b)`, stands inside `a` and outside `b`, which holds
  only where `a` is the wider. In a variant where `b` is, no lowering can draw
  it, and nothing says so. It first showed in the current DAC, whose picture
  draws its three switch rows' brackets nested, which the diagram can't say and
  doesn't need to: no column stands between those ends. Closed in two parts: the
  expansion refuses such a column at its place, on the placed rows
  (decisions/routing.md, "The expansion takes the front end's judgements of the
  text from the `Variant`, ..."), and a column whose side of a band the design
  doesn't need is written `unordered` against it, which `columns` then orders it
  on neither side of (proposals/done/stick_column_places.md, step 1;
  decisions/routing.md, "A column's `unordered` names the bands that `columns`
  orders it on neither side of, ...").

## Not chosen

- **A proto of the document's own.** The document's model is the crate's types,
  which the parser, the formatter and the view share and the formatter writes
  back as text.
- **A parser of the project's own.** Ruff's parses Python's expressions exactly,
  with exact ranges.
- **A `Document` that holds any text that parses**, with dangling names and
  wrong kinds for later checks: every function would handle broken trees, for an
  editor that need not make them.
- **Parsing the parameters' textprotos in the front end.** Decoding is the
  caller's, and the build merges the parameter files already.
- **The schemas moved to proto3,** for prost. Every block's parameters would
  change, with what edition 2023 says of presence.
- **prost-reflect, and Google's Rust protobuf.** The first doesn't read edition
  2023, and the second documents no reflection.
- **`pdk()` read only through tables,** so that every choice by the PDK would
  name each PDK, and adding one to a block would name every choice to make: not
  until an `else` over PDKs is seen to hide one.
- **Tables in place of `if`/`else`:** a table over a `Bool` writes the same
  choice backwards.
- **`pin_between`** beside `pin`: two keywords that mustn't be written together.
- **`row` for passive rows,** with `turned` and no `sd`: the schematic would
  decide which keywords `row` takes.
