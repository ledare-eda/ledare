<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# The Stick format

A stick diagram describes one block's rows and routing: its rows of transistors,
taps and passive devices, the tracks between them, the columns across them, what
each wire touches, and statements of symmetry, of techniques and of the solve's
choices. It is stored as `<block>.stk`. The front end reads it and checks it in
each variant, the expansion compiles it to the rows' declarations and the
routing IR, and the lowering finds the positions. It states what the rows'
placement and the routing IR state.

Everything is written out in full. There is no short way to write a mirrored
half, a crossing or a diode connection: each wire that exists is written once,
where it stands. What is symmetric is declared in a statement and checked.

This page defines the language. Its front end, the Rust crate `stick_frontend`
in `ledare/layout/stick/frontend/`, reads it, evaluates it and checks it in each
variant (see [Reading and checking](#reading-and-checking)), and edits its
tracks (see [Editing tracks](#editing-tracks)). Its [formulas](#formulas) are
read, typed, evaluated and printed by the crate `formulas`, in
`ledare/file_format/formulas/`, which a drawn schematic's front end shares
([schematic_format.md](schematic_format.md)). A leaf block's BUILD names its
diagram as its layout, `layout = "<block>.stk"`, and the framework's build
actions draw it
([layout.md, Drawing a block from its stick diagram](layout.md#drawing-a-block-from-its-stick-diagram)).

## What a stick diagram does not say

- No coordinates. The lowering finds them. A distance is written only in a
  statement (`least_gap`, `exact_gap`, `max_centre_distance`, `min_width`), on a
  column or strap (`min_width`), and as a rail's `width`.
- How many fingers a transistor has and where each contact stands. That comes
  from the schematic and the parameters.
- The shape of a via. The lowering draws one at every join of two things on
  different layers; the diagram can say how much room for cuts it has
  (`cuts = `), and nothing else about it.
- The short metal 1 pieces from a contact to the wire that collects it.
- What a solve chose and nobody decided. The solve chooses it again. The diagram
  states a choice where the design wants it (see
  [Stating a choice](#stating-a-choice)).
- The schematic's intents. Its symmetry statements pair the points that it
  draws, and its other statements are techniques, which serve the intents and
  never weaken one (see
  [Intents, and where each statement is checked](#intents-and-where-each-statement-is-checked)).

## Three sublanguages

A stick diagram is written in Python's expression syntax, with none of Python's
meaning. It has three sublanguages:

1. **Formulas** compute values: numbers, strings, booleans and lists of strings,
   from `p()`, `pdk()` and other formulas, and choose among references to the
   circuit, as `net("inp")`. Only a formula may be conditional (`x if c else y`,
   or a table, `{"gf180mcuD": x, "sky130A": y}[pdk()]`) or compound (an
   operator).
2. **References** name things of the diagram: a label, or a reference word
   (`left`, `right`, `contact_set`) applied to labels and literals. A reference
   is never conditional and never computed: no formula yields a thing, and no
   reference holds an `if`.
3. **Definitions** make things, statements and joins: a call of a word. A
   thing's definition may carry a label, `pair := row(...)`. The definitions
   that stand in lists of entries are conditional only by `when` (see
   [Entries and conditions](#entries-and-conditions)).

No position takes a thing as a value. A thing is defined in exactly one place,
the position where it stands, and every other mention of it is a reference.

### Positions

Each position takes one sublanguage, and its signature says which:

| Signature | Takes |
| -- | -- |
| `F<T>` | a formula of type `T` |
| `Ref<K>` | a reference to a thing of kind `K` |
| a kind (`Row`, `Join`), or a list of kinds (`[Strap]`) | a definition |

So a reader knows from the signature alone whether a field is a value, a
reference, or definitions.

A few positions take a union of two sublanguages, as a join is a reference to a
column or a definition. The branches of such a union differ in their syntax, so
the front end knows which it reads before it resolves any name: a bare name is a
reference, and a call is read by its word. A union whose branches the syntax
can't tell apart isn't allowed.

### Words, keywords and names

A name stands in one of three places, and each has its own names:

| Place | Example | Whose name |
| -- | -- | -- |
| before `(` | `column(...)`, `wire(...)`, `among(...)` | a word of the format |
| before `=` inside a call | `layer = `, `sd = ` | a keyword of that word |
| anywhere else | `inp_left`, `pair`, `three_levels` | a name that the file binds |

So a file may bind any name, a word of the format too: a rail may be called
`top` and a column `gate`. A word is always written with its brackets and never
stands as a value by itself: the block's parameters are `p()` and the PDK's name
is `pdk()`. Python's own words (`in`, `is`, `if`, `not`, ...) can't be names.

What the block's schematic names is written as a **reference**, which says what
kind of thing it names: `net("inp")`, `port("X1.y")`, `part("M1")`,
`port("inp")` and `port_group("bits")` (see [Types](#types)). The names in it
are the schematic's, so `net("inp")` stands beside a column labelled `inp`
without confusion.

A quoted string alone is a fixed value or a name of another kind: the devices in
a row's pattern (`"M1 M2 | M2 M1"`), a layer (`"m2"`), an edge (`"top"`), a side
(`"up"`), a PDK (`"gf180mcuD"`), a parameter's enum value, a pin's or a
landmark's name, a `why`.

### Labels and formulas' names

`=` and `:=` look like Python's assignments, but only `=` binds a value:

- `n = formula` names a formula, at the top of the file or of a subcell, which
  any formula below it in its scope may use (see [Subcells](#subcells)).
- `n := word(...)` is a **label**: it names the thing at its definition, so that
  references can name it. A label is never a value: it can't be passed, stored
  or placed elsewhere, as a Rust loop label is used only by `break 'label`. A
  definition position never takes a label alone, and `:=` stands only at a
  definition position.

Python's syntax allows `:=` unparenthesized in a list and as a positional
argument, so the signatures put every labelled definition there.

## The file

```
file := file_comment? note? (formula_binding | subcell)* layout(...)
subcell := def name(): note? formula_binding* return layout(...)
```

After the optional file comment come an optional note, zero or more named
formulas and subcells, then the layout.

```python
gf180 = pdk() == "gf180mcuD"
three_levels = p().output_crossing == "three_levels"

layout(
    frames = [
        core := frame(
            columns = [...],
            rows = [...],
            straps = [...],
            symmetry = [...],
        ),
        frame(...),
    ],
    straps = [...],
    statements = [...],
)
```

There are no loops and no `if` blocks, and the one function is a subcell's,
`def name():`, of no arguments (see [Subcells](#subcells)). Where a value
depends on a parameter it is a formula. A list that would be empty is left out.

### File comments

A file comment is zero or more whole lines starting with `#` before the first
statement. The document keeps each line's text after the marker and one optional
space. Both `#hello` and `# hello` store `"hello"` and format as `# hello`. The
extra space in `#  hello` stays in the text. An empty comment line stores `""`
and formats as a bare `#`.

The formatter keeps the line order and leaves the text unwrapped. It trims
indentation before the marker and trailing horizontal whitespace. It drops plain
blank lines within the comment and writes one blank line after it.

```python
# Reference layout
# Drawn for the reference design.
```

## Subcells

A **subcell** is a top-level `def` of the block's own diagram: a part of the
block's layout drawn apart, which a row of cells of the block's `layout(...)`,
or of another subcell's, places by a call, `cell(name())`. It has no schematic,
module or target of its own: its devices and nets are its block's.

```python
"""The Miller OTA, its compensation drawn apart."""

layer = "m4"


def compensation():
    """CC and RZ, between out and y."""
    width = 2 * p().unit.w

    return layout(
        frames = [
            frame(
                columns = [...],
                rows = [
                    cc := capacitors("CC", contacts = "left"),
                    rz := resistors("RZ", ground := rail(net("vss")), tap = "down", turned = [part("RZ")]),
                ],
                straps = [strap(net("n"), contacts(cc), contacts(rz), layer = layer)],
            ),
        ],
    )


layout(
    frames = [
        frame(
            columns = [left_end(network), right_end(network), ...],
            rows = [..., network := cell(compensation(), mirrored = True), ...],
        ),
    ],
)
```

- **Its form.** `def name():` takes no arguments, defaults, decorators,
  annotations or type parameters, and isn't `async`. Its body is an optional
  note, its docstring (see [Notes](#notes)), then optional formulas,
  `n = formula`, then `return layout(...)`, which ends it. A subcell's name is
  no word of the format, and shares the top-level namespace with the formulas
  and the block's labels.
- **Where it stands.** Defs stand only at the top level, in any order, all
  before the final `layout(...)`, and a formula may stand between two. A def
  inside a def is refused: define it at the top level and call it from its
  parent.
- **Its names are a Python function's.** Its formulas and labels are its own:
  its labels name its own things, its formulas and `when`s name its own formulas
  first, and the file's top-level formulas are visible in it, wherever the file
  binds them, as a function sees every global bound by the time it is called. It
  sees no label of the block's layout or of another subcell. A name of its own
  may shadow a top-level formula, as Python allows, and a top-level formula that
  it names keeps its own names, the top's. Within one scope, the file's top or
  one subcell, a formula and a label may not share a name, as at the top today,
  and a formula is used below its binding.
- **Its call.** `cell(name())` places the subcell alone in its row of cells (see
  [Rows of cells](#rows-of-cells)). A call stands nowhere else: not in a
  formula, nor in a `when`, nor at a reference position, where the row of cells
  that calls it is named by its label. It stands in the block's own
  `layout(...)` or in another def's. Each subcell is called exactly once in the
  file: a subcell that nothing calls is refused, and so is a second call, a call
  of a name that no `def` binds, and a cycle of calls, a subcell that calls
  itself through others. A call is looked up as a name is, by Python's function
  scope: in a def that binds the name itself, a formula or a label of its own,
  the call names that, which is no subcell, and is refused, rename one. Where a
  variant's `when` drops the row that calls it, it isn't drawn, nor are the
  subcells that it calls.
- **Its depth.** Nesting is by calls, and the calls are a tree: a subcell that
  the block's own layout calls is of level 1, and one that a subcell of level k
  calls of level k + 1. As each is called once, its level is the same in every
  variant that draws it. The block bounds the levels, `ledare_block`'s
  `subcell_depth`, 1 by default, where no subcell calls another: Bazel must know
  how many levels to build before it reads the file, so a call deeper than that
  is refused at the call by the build's front end, naming the depth that the
  block needs, `nesting 2 levels deep needs subcell_depth = 2 on the block`.
  `stick_check`, which knows no block's depth, reads and checks any depth. A
  subcell is placed by its caller as a level-1 subcell is placed by the block,
  and its pins are its caller's to join: its caller's row of cells takes them as
  its contacts, and a net that crosses its cut and its caller's both is pinned,
  or passed through, at each level.
- **One subcell stands alone in its row of cells,** as the call is its row's
  whole pattern: a rule that a later change lifts where a block needs it.
- **Its part.** A subcell has no schematic of its own: in each variant, its part
  is a cut of the block's circuit. It owns the devices in its rows and the
  instances in its rows of cells, and what the subcells that it calls own, at
  every level. It has no ports, as it has no schematic to declare them: what its
  parent joins is the nets that cross the cut, each net that something that it
  owns joins, a device, an instance, its own metal, a rail, a wire, a column or
  a strap, or a pin of a subcell that it calls, where something on the other
  side joins it too: a device or an instance that it doesn't own, the metal of
  the block's own layout or of a subcell outside its cut, or a port of the
  block. A net that a subcell's callee joins inside alone crosses no cut of its
  caller's, as nothing outside the callee joins it, and one that the caller's
  own metal joins to its callee's pin crosses the callee's cut and not, unless
  something outside joins it too, the caller's. A tap rail of `vss` in a subcell
  crosses its cut so, as `vss` is a port of the block, and so does a net that
  the subcell's devices alone join where the block's own layout draws a tap rail
  of it. Moving a cut changes neither the netlist nor a device's name.
- **A subcell may draw some of a capacitor's units,** in rows of capacitor units
  (see [Passive rows](#passive-rows)), as a script's subcell may
  ([procedural_layouts.md, Subcells](procedural_layouts.md#subcells)): a
  capacitor that rows of units draw may stand in several diagrams of the call
  tree, the block's own layout and its subcells, each some of its units, as each
  unit is a top plate on a bottom plate of its own. Every other device, and a
  capacitor that a row of its own (`capacitors`) draws, stays whole in one
  diagram. The subcell's part owns such a capacitor and counts the units that it
  and its callees draw of it where they are fewer than its multiplier
  (part.proto's `units`); the capacitor stands outside its cut too, as the rest
  of it does, so both of its nets cross the cut. Each diagram's rows hold as
  many units of it as its own count, its part's less its callees', which the
  rows' placement checks, and `finish` counts each drawing's units by the top
  plates among its shapes. A pair whose members rows of units alone draw may
  stand in tiles, each subcell drawing as many units of one member as of the
  other about its own axis: a mirrored row of units, whose pattern has a `|`,
  `"C1 | C2"`, gives a subcell of one frame its axis, as a row of transistors'
  `|` does, on which its row of cells stands it on its placer's, and its placer
  credits it with the pair (part.proto's `pictured`).
  `ledare/tests/paired_tiles_test`'s `diagram_paired` draws a symmetric pair in
  two tiles so, one unit of each member in each, in a column on the block's
  axis, and `diagram_paired_through` in a subcell that places the two.
- **In each variant** ([Each variant checks](#each-variant-checks)), each
  subcell of the call tree there, those that the block's layout calls and those
  that they call, is resolved in its own scope, its `when`s by its own formulas,
  and checked against the block's whole circuit, with the nets that cross its
  cut as what it exports: what its `interface(exports = [...])` exports or
  forwards, and which pins the pin checks read. The subcells that it calls are
  resolved before it, so that the row of cells that calls one, in the block's
  layout or in a subcell's, takes the subcell's declared interface pins as its
  contacts, by net. They are its contacts for every check and for the symmetry
  statements, where a lone subcell, as a lone cell, may give a `mirror_x` its
  centre; where they stand is the placement's to check. A subcell whose call a
  variant's `when` drops isn't drawn there, and nothing of it is evaluated or
  checked there, its `require`s among it, nor a merge of its tracks judged there
  ([Editing tracks](#editing-tracks)), though the file reads and types whole.
- **The call tree is checked whole,** in each variant:
  - the block's layout and its subcells draw each device, and place each
    instance, of the block's circuit exactly once between them: a second is
    refused at its row, and one that none draws at the block's layout. A diagram
    without subcells leaves the latter to `finish`, as before;
  - but a capacitor that rows of capacitor units draw may stand in part in
    several diagrams, its units in all, every diagram's count together, as many
    as its multiplier, refused at the block's layout otherwise, naming each
    diagram's count; one that isn't square stands turned a quarter in the
    block's frame in every diagram that draws it or in none, each diagram's
    rows' turn composed with the turns of the rows of cells that place it,
    refused at the later diagram's row otherwise; and one that a row of its own
    draws in one diagram and rows of units in another is refused;
  - a subcell isn't named after a device or an instance of the block's circuit,
    as the row that calls it places it as an instance of its name;
  - a subcell declares in its `interface(exports = [...])` each net that crosses
    its cut (own conductors or forwarded child pins), by the net,
    `expose(net("tail"), ...)`, and declares no other, as no parent would join
    that pin;
  - no pair of the schematic's, symmetric or mirrored, is split between two
    diagrams, as nothing holds a point of one solve against one of another, a
    subcell and one that it calls among them; but a pair whose members rows of
    units alone draw stands in tiles, each diagram that draws units of a member
    drawing as many of the other, refused at its row otherwise, naming both
    counts;
  - a subcell that draws a pair, itself or through the subcells that it calls,
    some units of each member among it, has either a real vertical axis at its x
    = 0, which its rows align on — one frame, with a row, a passive row or a row
    of capacitor units whose pattern has a `|`, or a row of cells that calls a
    subcell with one, not turned a quarter, which the row stands on its own
    axis, so that a callee's axis is its caller's, level by level up to the
    block's — or, for pairs that the subcell owns whole, verified top-to-bottom
    symmetry on its one frame (`Part.top_to_bottom_devices`): a whole-frame
    `mirror_y` (without `within`) that pairs those devices' transistor rows
    (checked on placed geometry as images top to bottom) or passive rows as
    images, or a row of cells calling a subcell with verified
    `top_to_bottom_devices` not turned a quarter (distinct from
    `Part.top_to_bottom`, which records only that the subcell's own one-frame
    layout states a whole-frame `mirror_y`, is never inherited from callees, and
    confers no pair credit by itself; schematic child-block instance pairs keep
    their vertical `|` rule, and vertical `|` pairs are tracked and required
    explicitly in `Part.left_to_right_devices`, so borrowing an unpaired
    vertical axis never credits an unmirrored pair);
  - a subcell turned 90 or 270, in a row of cells of the block's or of a
    subcell's, stands as a turned child block does: its pins and its bound turn
    with it, so its pins lie across where they stood upright, at its sides, and
    a parent's tracks land on them there, and a rail pin that the turn stands
    upright is crossed by a wire and continued by a column, as a turned cell's
    is (see [Rows of cells](#rows-of-cells)); its axis, if it has one, lies
    across, so it stands by its box's middle, and a `mirror_x` of its placer
    lists those of its pins that have no image, which may be some or none, as
    pins that stand at each other's mirror places still pair. Its rows, taps and
    rings are checked where the turn puts them, and its MIM capacitors and
    resistors stand turned as its turn and theirs compose, level by level: one
    turned 90 in a subcell turned 90 stands turned 180, so that LVS's reference
    states a MIM capacitor's width and length swapped where it stands turned a
    quarter in the block, as Magic reads it, and the extraction gives it its own
    back. One is refused a quarter turn, by what it draws itself or through its
    callees: one that draws a pair of the schematic's, for good, as the turn
    would lay its vertical axis across the row's or its horizontal axis upright,
    where the block's pairs and its fill are mirrored about those axes (one with
    an axis and no pair, `"M0 | M0"`, isn't refused so);
  - a subcell's `allow_unrelated_conductors` waives only a matched group that it
    draws whole itself, or a group of a block that its rows of cells place, or
    those of a subcell that it calls, by its members' paths
    (`["X1/M1", "X1/M2"]`). A group that several diagrams draw, a subcell and
    one that it calls among them, is the block's own layout's to waive, as
    matching measures it on the block's cell, and a subcell's waiver covers its
    own drawing alone: the flatten keeps it in the subcell's scope, its members'
    paths the block's, as a subcell is transparent. The block's parameters'
    `no_matched_enclosures`, which no diagram states, are the block's, and cover
    its whole drawing, its subcells' among it;
  - a subcell's `same_metal` names only devices of its own rows, or a group of a
    block that it places, as a waiver does, by its members' paths; the block's
    own layout may state the same metal of a group that its subcells draw, at
    any depth, or that it and they draw between them, and of a group of any
    block of its call tree. Unlike a waiver, it holds the finished group: every
    drawing's metal over the members' gates counts, a placed block's own among
    it, so a subcell's own metal over one fails the block's `"none"`;
  - a group split across diagrams, some of its members drawn by a subcell and
    the rest by others, the block's own layout or other subcells, is the block's
    own layout's to state whole, at `"none"` where a subcell states its part. A
    subcell may then state the same metal of its part,
    `same_metal([part("M1")], coverage = "none")`: every member of the group
    that its own rows draw, and only those. Its lowering keeps its own routing
    off those members' gates, and its `finish` checks them; the block's
    statement holds the block's routing and checks the whole group's coverage. A
    subcell's part at `"equal"` is refused, as shares compared across separate
    solves can't be held by either solve, and so is its part where the block's
    own layout doesn't state the group whole at `"none"`, where the front end
    knows it: in the whole file's check, not a derived source's alone, whose
    block's own `finish` holds it (`Geometry.partial_same_metal`). A group that
    a subcell draws whole it names whole, as before. Without a statement, a
    subcell's lowering holds the members that it draws of a group that asks for
    no unrelated conductors, and none that it doesn't draw;
  - no name of a subcell's own, a formula's or a label's, is a top-level formula
    that its top-level formulas read: its derived source would bind it twice.
    Rename its own.
- **Symmetry across a cut.** A block with pairs and `parasitic_symmetry()` is
  compared whole and flat by its symmetry test, so a cut runs between rows,
  across the axis, and each subcell that draws a pair stands alone in its row of
  cells with its axis on the frame's. Its own statements hold its pins at the
  cut as images, as a leaf's hold its pins, and a net on the axis has its pin
  there or two pins that are images, both joined; the block's statement holds
  its own wires between the subcells' pins, and lists a pin that has no image,
  as a forwarded pin of a net on the axis. The flatten drops a subcell's pins,
  so the symmetry test compares the block's wires to them as any, and leaves out
  only the block's own pins of nets on the axis. The block's fill is mirrored
  about its own frames' axes, each frame's strip about its own where it is one
  among several; a subcell that is its own image top to bottom gets no fill of
  its own mirrored so. Ledare's fixture is `ledare/tests/subcell_test`'s
  `cut_paired`.
- **Its derived source** is the subcell printed apart as a whole diagram,
  without notes: the top-level formulas that it reads, transitively and in the
  file's order, then its own formulas, then its layout. The block's own layout
  has one too, which keeps its calls, of subcells defined apart from it. Each
  depends on its scope and those formulas alone, so a line inserted elsewhere,
  or a note's edit, leaves it as it is. The steps after the front end read a
  scope's derived source, and name the subcell and a line of it in what they
  say, `compensation:4`, and the block's own layout's as `layout`, `layout:15`,
  as its lines aren't the file's; a diagram without subcells or a note is its
  own derived source, whose steps name the file at its own lines. `stick_check`,
  the formatter and the track edits read the whole file and give its own lines.
  `stick_check` and `stick_expand` read a derived source that
  `stick_declarations` wrote, given a subcell's part, `--part=<part.binpb>`, and
  the part of each subcell that it calls, `--callee=<part.binpb>`, or, for the
  block's own layout's, the directory of its subcells, `--subcells=<dir>`. A
  subcell's derived source keeps its calls, as the block's does.
- **Drawn by the build.** `stick_declarations --subcells=<dir> --source=<dir>`
  writes what the build's steps of each subcell read, each subcell's derived
  source, rows' declarations and statements, and part, under
  `<dir>/level_<k>/<def>/`, at its level, with an empty `call.<callee>` for each
  subcell that it calls, which stands at the level below, given the block's
  depth, `--subcell-depth`, and the block's own from its derived source, which
  it writes into `--source` under the name that its sources give it, the
  diagram's or `layout`, by which `stick_check` and `stick_expand` name it. It
  refuses either directory where it holds what the run doesn't write, as an
  earlier run of another text leaves, before it writes anything. The build then
  draws each subcell by a chain of its own, and the block's layout places its
  cells ([layout.md, Subcells](layout.md#subcells)), as a tool that draws a
  diagram in its process draws them too, its steps run in the process. Without
  `--subcells`, it refuses a diagram with a subcell at each `def`;
  `stick_check`, the formatter and the track edits read and check such a diagram
  whole.

## Notes

A **note** is a docstring: the file's, its first statement, is the diagram's
note, and a subcell's, its body's first, is the subcell's. Both are optional,
and a blank one is refused. A note is prose, as a `why` is (see
[Formatting](#formatting)), and the formatter keeps it in place. A string may
stand alone only at a note's place. An entry's note is its `why`, which stays
with it.

## Types

### Values

| Type | Values | Literal |
| -- | -- | -- |
| `Bool` | true or false | `True` |
| `Int` | integers of 64 bits: lengths in nm, counts | `120` |
| `Str` | strings | `"m2"` |
| `None` | absence | `None` |
| `List[T]` | lists of a string type or a kind of reference `T` | `["m2", "m3"]`, `[part("R1"), part("R2")]` |

String types with fixed values:

| Type | Values |
| -- | -- |
| `Layer` | `"m1"` `"m2"` `"m3"` `"m4"` `"m5"` |
| `PdkLayer` | a layer of the PDK's descriptor (`"diff"`), metals included |
| `VEdge` | `"top"` `"bottom"` |
| `HEdge` | `"left"` `"right"` |
| `Edge` | `VEdge` or `HEdge` |
| `Side` | `"up"` `"down"` |
| `Axis` | `"x"` `"y"` |
| `Coverage` | `"none"` `"equal"` |
| `Cuts` | `"one"` `"two_x"` `"two_y"` |
| `HeadCuts` | `"one"` |
| `PdkName` | the block's PDKs, which its parameters files are keyed by: `"gf180mcuD"` `"sky130A"` |

References to the block's circuit, each a word around one string literal,
checked in each variant:

| Type | Written | Names |
| -- | -- | -- |
| `Net` | `net("inp")` | a net of the block's schematic by its one name (`net("M1.d")` too); another terminal or port on it is refused with the name to write |
| `PartPort` | `port("X3.y")` | a port of an instance |
| `Terminal` | `term("R1.b")` | a terminal of a device: here a passive one's, as a row's strings place its transistors |
| `Part` | `part("M1")` | a device of the schematic, or an instance of a block in it |
| `Member` | `part("M1")`, `part("X1/M1")` | a `Part`, or a device inside a placed block by its path |
| `OwnPort` | `port("inp")` | a port of the block, which its schematic declares. A subcell has none: its `interface` names the nets that leave it, `net("tail")` |
| `PortGroup` | `port_group("bits")` | an ordered port group of the block's own schematic |

A string where a reference belongs is refused with the reference to write, and
so is a reference of another kind.

A row's `Pattern` is a string in `place_rows`'s syntax, whose words are devices,
checked in each variant too.

And free text, `Text`, for `why`.

Composite:

- `VEdges` is `VEdge` or `List[VEdge]`; `HEdges` is `HEdge` or `List[HEdge]`.
- `T?` is `T` or `None`.

### Things

| Kind | Word | Labelled |
| -- | -- | -- |
| `Row` | `row(...)` | always |
| `Resistors` | `resistors(...)` | always |
| `Capacitors` | `capacitors(...)` | always |
| `CapacitorUnits` | `capacitor_units(...)` | always |
| `Diodes` | `diodes(...)` | always |
| `Cells` | `cells(...)` or `cell(...)` | always |
| `Rail` | `rail(...)` | always |
| `Track` | `track(...)` | always |
| `Column` | `column(...)` | always |
| `Wire` | `wire(...)` | where a statement names it |
| `Via` | `via(...)` | where a statement names it |
| `Join` | `contacts(...)`, `gate(...)` or a part of one, as a wire's or a strap's join | where a statement names it |
| `Frame` | `frame(...)` | where a statement names it |

Unions of kinds that the signatures use:

- `Band` = `Row` | `Resistors` | `Capacitors` | `CapacitorUnits` | `Diodes` |
  `Cells` | `Rail`: what `left_end`, `right_end`, `keep_clear` and the gaps
  name.
- `Line` = `Band` | `Track`: what `within` names.
- `Orderable` = `Column` | `Track` | `Wire` | `Via`: what `left_to_right` and
  `top_to_bottom` name.
- `GapEnd` = `Band` | `Frame`.
- `Via | Join`: what `no_end_pads`' `at` names, joins whose vias it releases.

### References made by reference words

- `Half` = `left(Ref<Row | Cells | CapacitorUnits>)` |
  `right(Ref<Row | Cells | CapacitorUnits>)`.
- `Of` = `Ref<Row>` | `Half`: whose contacts or gate straps a join takes.
- `ContactsOf` = `Of` |
  `Ref<Resistors | Capacitors | CapacitorUnits | Diodes | Cells>`.
- `ContactSet` = `contact_set(ContactsOf, Net, *, only, without, key)` |
  `inner(ContactSet, F<Int> = 1)` | `outer(ContactSet, F<Int> = 1)`: a net's
  contacts that exist, optionally narrowed by `only`, `without` or `key`, or a
  part of them (see [Halves](#halves) and [Wires and joins](#wires-and-joins)),
  which `centred_on`, `about`, `left_to_right`, `meet` and `line_up` name.

### Joins

- `Join` = `Ref<Column>` | `Via` | `contacts(...)` | `gate(...)` |
  `JoinSelection`. All but the first are definitions.
- `JoinSelection` =
  `inner(contacts(...) | gate(...) | JoinSelection, F<Int> = 1)` | `outer(...)`:
  a wire's join on a part of a half's contacts or gate straps (see
  [Halves](#halves)), which a rail and a strap don't take.
- `Among` = `among(Join, ...)`, `InOrder` = `in_order(Join | Among, ...)` and
  `FreeEnd` = `free_end("left")` | `free_end("right")`, which a wire's list
  holds beside its joins, and a strap's but for the free ends. They are no
  joins: they take no label and no `cuts`.

### Which positions take a formula

`F<T>` marks a position that takes a formula of type `T`: a literal, the name of
a formula, `p()` and its fields, `pdk()`, or a compound formula written in
place. Every other position takes a literal, a reference or a definition.

The rule behind the marks: a value that is a property of a thing or a statement
may be a formula, and what says which thing or which join is a literal:

- the net of a `column`, `rail`, `wire` or `strap`, and of a `contacts`, `gate`
  or `contact_set`. A thing on another net in some variants is another entry,
  under `when`;
- every reference;
- the dicts of the symmetry statements, and `schematic()`;
- `why`;
- `when`, which names switches (see
  [Entries and conditions](#entries-and-conditions)).

## Formulas

### Syntax

```
formula := literal
         | name                          # a formula bound above
         | p() . field . field ...       # a parameter
         | pdk()
         | formula if formula else formula
         | { literal: formula, ... } [ formula ]   # a table
         | formula op formula            # op: == != < <= > >= and or + - * // %
         | not formula | - formula
         | ( formula )
         | [ literal, ... ]              # a list of string literals or of references
         | net("...") | part("...")      # a reference, where a position takes one
```

Refused: other calls, attributes other than a parameter's path, subscripts other
than a table's, f-strings, `in`, `is`, lambdas, comprehensions, `/` (lengths are
integers), and chained comparisons (`a < b < c`). A list whose members differ by
variant is written as `["m2"] if short else ["m2", "m3"]`, not with formulas
inside the brackets.

A formula chooses among references and computes none: its name is a literal, so
`net(p().name)` is refused, and so are `==` and `!=` of references. A named
formula may be a list of references, `mirrored = [part("XP")] if wide else []`,
and not one alone, which is written where it is used.

### Typing from the parameters' descriptor

Formulas are typed once, without evaluating any variant, from the block's
parameters message as its descriptor declares it. The front end is given the
block's descriptor set and the full name of its parameters message, from the
block's BUILD, and the PDKs that the block's parameters files are keyed by.

- `p()` is the parameters message. A field reads as:
  - `int32`, `int64`, `uint32`: `Int`; `bool`: `Bool`; `string`: `Str`;
  - an enum: the string type of its values' names in lower case
    (`p().output_crossing` is `"three_levels"` | `"four_tracks"`);
  - `ledare.Length`: `Int`, in nm. A length written in µm must be a whole number
    of nm, which each variant checks;
  - another message: its fields, read by a further `.field`.
- Whether a field may be unset:
  - A scalar or enum field reads its default when unset (`[default = 2]`, else
    zero or the first value), as Python reads it, so it is a `T`.
  - A message field marked `[features.field_presence = LEGACY_REQUIRED]` is a
    `T`: `ledare.MosfetSize unit = 1 [... LEGACY_REQUIRED]`.
  - Another message field is a `T?`, `None` when unset:
    `ledare.Length vss_width = 5;`.
  - A message that may be unset, `ledare.MosfetSize spare = 8;`, is read whole
    only as a test against `None`, `p().spare != None` or `p().spare == None`, a
    `Bool` of whether it is set. Its further `.field` is read only where a test
    says that it is set, as a `T?` is narrowed (below):
    `p().spare != None and p().spare.fingers > 1`. A message that is always set
    is never `None`, and a test of it is refused.
  - A further `.field` of any other `T?` is refused.
- Other fields (`double`, `ledare.Ratio`, other repeated fields) have no reading
  and are refused.
- `pdk()` is `PdkName`.
- A string literal's type is the type of that one string. `x if c else y`, with
  `c` a `Bool`, has the union of the two sides' types; with one side `None`, it
  is `T?`.
- A table has the union of its values' types (see [Tables](#tables)).
- `==` and `!=` compare two sides of one type, or a `T?` with `None`. Two string
  types with no value in common are refused: `pdk() == "gf180"` names no PDK,
  `pdk() == "sky130A"` none of a block on gf180mcuD alone, and
  `p().output_crossing == "three_level"` no value.
- `<`, `<=`, `>`, `>=` and arithmetic take `Int`. `and`, `or` and `not` take and
  give `Bool`. (Python's `and` gives one of its operands; here it gives a
  `Bool`.)
- A formula fits a position of type `T` if its type is within `T`. A string
  formula fits when each of its possible values is one of `T`'s, so
  `chain_layer = "m2" if gf180 else "m1"` fits `Layer`. A `T?` fits only a
  position that takes `None` (see [Signatures](#signatures)). `Pattern` takes
  any string formula, and `Net`, `Part` and `Member` any formula of such
  references alone, whose values each variant checks. Each branch is held to
  that kind, whatever variant takes it, and is checked against the schematic
  where a variant takes it.
- A test of `== None` or `!= None` narrows: where it says that a parameter, or a
  formula's name, is not `None`, it is its `T` in what is read there, and a
  message that it says is set has fields there. That is the right side of an
  `and` whose left side holds it, the right side of an `or` whose left side
  fails it, and the side of an `if` that its condition chooses:
  `p().rail_width == None or p().rail_width > 0`. It holds through `not`, and
  `and` and `or` of tests. Nothing else narrows: not a switch's name, so
  `p().spare.fingers if spare_set else 0` is refused, nor an entry's `when`.

A formula that fails in a declared variant, such as `//` by zero, is refused in
that variant (see [Evaluation](#evaluation)).

### Evaluation

In each variant, a formula takes the variant's merged parameters and its PDK's
name, and evaluates as Python would evaluate it, but a table:

- An unset scalar or enum reads its default, an unset `T?` reads `None`, and an
  unset message marked `LEGACY_REQUIRED` reads as one with no field set. A
  message that may be unset is `None` where it is, and its test against `None`
  reads whether it is set; a `require` that fails says which, `p().spare = None`
  or `p().spare is set`.
- `and`, `or` and `if` evaluate only what they need, so `x != None and x > 0`
  never compares `None`.
- A table evaluates its key and the value that the key chooses, and no other
  value, where Python's dict evaluates every value:
  `{"gf180mcuD": 1, "sky130A": 1 // 0}[pdk()]` is `1` on gf180mcuD, and fails on
  sky130A alone.
- `//` and `%` round as Python's do: `-7 // 2` is `-4`, and `-7 % 2` is `1`.
- Integers are of 64 bits. A result beyond them is refused, and reading refuses
  a literal beyond them.
- A length in µm reads as its nm, which must be a whole number, finite, and
  within 64 bits, as Python's `units.length_nm` holds it. A length that holds no
  value, as an unset one marked `LEGACY_REQUIRED`, is refused.

The named formulas are evaluated in every variant, as Python evaluates a
module's bindings, so a switch that fails is always refused. A formula in an
entry that doesn't exist in the variant, by its own `when` or an enclosing
entry's, isn't evaluated there, and so can't fail there. A failure is a
diagnostic at the formula's place, in that variant: `//` or `%` by zero, a
result beyond 64 bits, a length that holds no value or doesn't read in nm, an
enum's number that the enum doesn't name, and a `require` that doesn't hold,
with its `why` and the values of the parameters that it read.

### Tables

A table chooses a value by a key, one entry for each value that the key can
take:

```python
chain_layer = {"gf180mcuD": "m2", "sky130A": "m1"}[pdk()]
```

- The key is a formula of a string type with fixed values: `pdk()`, an enum
  field, or a formula whose values are string literals (`out_edge` of
  `"bottom" if two_below else "top"`). A `Bool` key is refused, as
  `x if c else y` is the table of two; so is an `Int` or a `Str` key, which has
  no list of values to cover.
- The keys are string literals, exactly the values that the key can take, each
  once. There is no default: a table that leaves a value out, or names one that
  the key can't take, is refused.
- The values are formulas. The table's type is the union of their types, and
  `T?` if one of them is `None`.

An `else` takes every value but those that its condition tests, a PDK that is
added to the block later too. A table names each value, so a PDK added to the
block, or a value added to an enum, is refused at each table over it until the
table gives it its value there. `pdk() == "..."` and `if`/`else` stay allowed.

### Switches

A switch is a formula of type `Bool`. `when` names switches and nothing else.

## Names

### Binding

| Form | Binds | Where | Known | Bound | Used |
| -- | -- | -- | -- | -- | -- |
| `n = formula` | a formula | at the top of the file or of a subcell | below its binding in its scope, and a top-level one in every subcell | once | at least once |
| `def n():` | a subcell | at the top of the file | in the block's `layout(...)` | once | exactly once |
| `n := row(...)`, `resistors`, `capacitors`, `capacitor_units`, `diodes`, `cells`, `rail`, `track`, `column` | a thing | at its definition | in its scope | always | any number of times |
| `n := wire(...)`, `via`, `frame` | a thing | at its definition | in its scope | only where a statement names it | at least once |
| `n := contacts(...)`, `gate`, `inner`, `outer`, as a wire's or a strap's join | a join | at its definition | in its scope | only where a statement names it | at least once |

A **scope** is the file's top, with the block's own `layout(...)`, or one
subcell's body (see [Subcells](#subcells)).

Nothing else is bound: not statements, straps, `left_end` or `right_end`
entries, sets of contacts, a rail's `contacts` or `gate` joins. A join's label
names the vias that it makes, and only `no_end_pads`' `at` names one (see
[Other statements](#other-statements)); on a part of a set it stands on the
outermost word, `m1d_inner := inner(inner(contacts(left(pair)), -1))`.

- All bound names of a scope share one namespace, so a name's kind follows from
  its binding, and the top's names are a subcell's too where it binds none of
  its own. A thing is known above its label too: `left_end(pair)` in `columns`
  stands before `pair := row(...)` in `rows`, and a track in a row's `above`
  names the row that it is written in.
- **Alternatives.** A label may stand on several definitions of one kind, if in
  each declared variant at most one of them exists: a column on one net in some
  variants and on another in others. References to the label stay as they are. A
  formula is bound once.
- **Unused names.** A formula, or a label that is bound only where a statement
  names its thing, that nothing uses is refused.

A name is what a statement or a report calls the thing by, so it stays when the
thing changes: a track keeps its name when a wire is added to it. Nothing is
called by its count in a list.

### Counted references

Some references place or pair a thing, and those are counted in each variant:

| Reference | Count |
| -- | -- |
| A band in its frame's `left_end` entries that exist | exactly once |
| A band in its frame's `right_end` entries that exist | exactly once |
| A rail in `ring = ` | at most once: a rail tops one ring |
| A column in one symmetry statement's `columns` | in at most one pair (`{c: c}` is one pair) |

All other references are free. A frame is defined where it stands in `frames`,
so it stands there once.

### In each variant

- An entry that exists names only things that exist. `left_end` and `right_end`
  are the exception: a name there whose thing doesn't exist counts for nothing,
  and an entry that doesn't exist names nothing.
- A reference to a label with alternatives is to the one that exists.

## Entries and conditions

- `when = cond` on an entry means the entry exists only where `cond` is true.
  `cond` is a switch, `not` a switch, or several of those joined by `and`:
  `when = second_ring and gf180`. A condition that entries depend on is a
  formula bound to a name at the top of the file
  (`gf180 = pdk() == "gf180mcuD"`).
- `why = "..."` is a literal `Text`: a note for the reader, kept, shown, and
  without meaning. A long one is a `"""` block of prose (see
  [Formatting](#formatting)). It must be written on `allow_min_space`,
  `no_widening`, `no_end_pads`, `allow_unrelated_conductors`, `require` and
  `exclude_fill`.
- These take `when` and `why`: `frame`, `column`, `left_end`, `right_end`,
  `row`, `resistors`, `capacitors`, `capacitor_units`, `diodes`, `rail`,
  `track`, `wire`, `strap`, and every statement. Joins and the layout take
  neither.
- A frame that doesn't exist takes every entry of its lists with it, which don't
  exist either, whatever their own `when`, so their formulas aren't evaluated
  there. The frames that exist stand left to right in the order of `frames`, and
  two of them are neighbours where no frame between them exists: a gap statement
  between them, and a column after the left one's `right_end` entries, stand
  between them. A frame per variant is written so, and a frame of other rows in
  some variants is an alternative of its label
  (`core := frame(..., when = gf180)` and
  `core := frame(..., when = not gf180)`), which the statements that name it
  name in either.
- A list of entries is a literal list, never a formula: an entry comes and goes
  with `when`, and a wire whose joins differ by variant is written as two wires,
  each with its `when`.
- A statement whose argument of type `F<T?>` is `None` doesn't exist in that
  variant: `min_width([net("vss")], p().vss_width)` with `vss_width` unset.

## Signatures

`word(positional: T, *rest: T, keyword: T = default) -> Kind`. The parameters
before `*rest`, or before a bare `*`, are positional, and those after it are
keywords. A keyword with no default must be written. `[T]` is a literal list.
Entries take `when` and `why` besides (see
[Entries and conditions](#entries-and-conditions)).

Three marks for absence:

- `F<T>? = default`: a keyword that may be left out. `None`, written or
  computed, is as if not written, and the default holds.
- `F<T?>` with no default: it must be written, and a `None` value removes the
  statement in that variant.
- `T = ...`: a keyword that may be left out, and takes no `None`.

Wires are on `"m1"` to `"m5"`, and `allow_min_space` may also name a PDK layer
that is not a metal, such as `"diff"`. A rail is on m1, and unless `layer =`
says otherwise, a strap is on m1, a wire (horizontal) on m2 and a column
(vertical) on m3.

Two wires on different layers that cross are not joined. Two things are joined
only where one lists the other as a join. A wire, rail or strap lists only
columns of its own net, and joins every column that it lists (see
[Where the joins stand](#where-the-joins-stand)).

### The layout and its frames

```
layout(
    *,
    frames: [Frame],
    align: F<VEdge>? = None,
    straps: [Strap] = [],           # straps that join two frames
    statements: [Statement] = [],   # every statement but symmetry
) -> Layout

frame(
    *,
    columns: [Column | LeftEnd | RightEnd],
    rows: [Row | Resistors | Capacitors | CapacitorUnits | Diodes | Cells | Rail | Track],
    straps: [Strap] = [],
    symmetry: [Symmetry] = [],
) -> Frame
```

A frame is rows and columns that stand together. A layout of one frame is
`layout(frames = [frame(...)], ...)`. A frame takes `when` and `why` too (see
[Entries and conditions](#entries-and-conditions)): the frames of a variant are
those that exist in it.

The frames stand left to right, in the order of `frames`. How far apart two
neighbours stand is the lowering's choice unless a gap statement says (see
[Stating a choice](#stating-a-choice)); placement spaces frames side by side by
their rows' drawn shapes, not by the boxes that `exclude_fill` statements draw,
so where two frames carry separate statements whose drawn boxes stand nearer
than the PDK's fill-exclusion space (DE.4 on gf180mcuD), `finish` refuses them
and a gap statement widens the gap between the frames. Everything in one frame's
`columns` stands left of everything in the next frame's. A column that stands
between two frames is written in the left frame's list, after its `right_end`
entries. A wire or rail of either frame may list it.

Heights in two frames have nothing to do with each other, except where a strap
joins two rails, or a wire of one frame lists something of the other, or `align`
or `align_lines` is written, or a `max_centre_distance` bounds a join of one
frame and a join of the other up and down (see
[Stating a choice](#stating-a-choice)): `align = "top"` holds the tops of the
frames' top rows level, and `align = "bottom"` the bottoms of their bottom rows.
Without `align` or `align_lines`, inter-frame straps that join one rail of each
frame hold those rails' middles level. `align_lines(line, ...)` in `statements`
holds two or more frame lines (horizontal `mirror_y` axes, authored landmarks,
or rails) level at one height — across rails of different nets, subcells of
different heights, or self-image passive rows — with no inter-frame strap
required (see [Other statements](#other-statements)). Where `align_lines` covers
only a subset of frames, the remaining frames align by `align = "top"` or
`align = "bottom"`, or by inter-frame rail straps that connect them into one
spanning tree without overconstraining any two frames on different rows.

Every shape stands on the PDK's grid, so a line that falls between two grid
points can't stand level with one that falls on one. Where the lowering chooses
the gap that a subcell's `mirror_y` axis halves, it takes one that puts the axis
on the grid, a grid step wider than the rules ask where it must. It leaves alone
an axis that no gap of its choosing moves: one that halves a gap that
`exact_gap` pins, or that runs through the middle of a row or a rail an odd
number of grid steps tall. Such a subcell draws, and stands level with another
whose axis is off the grid too, which it is only where nothing that the lowering
chooses moves it: pin that one's gap with `exact_gap` as well. `align_lines`
refuses it beside a line on the grid, saying which line is off the grid, what
puts it there and what to change, such as the length to give an `exact_gap`.

So where a column joins lines of two frames, nothing says which of its joins
there stands above the other, and its run from one to the other would go up or
down by gaps that the lowering chooses. The diagram states it: it labels the two
joins, `via`s, and names both in a `top_to_bottom`, the upper first, as the
Miller OTA's `vdd_link_well2 := via(vdd_link)` on one frame's rail and
`vdd_link_top` on the other's (see [Stating a choice](#stating-a-choice)). They
order the column wherever they stand in the list. A column whose joins in two
frames no `top_to_bottom` orders is refused, with what to write.

The exception is rails that `align_lines` or inter-frame rail straps (without
`layout(align = ...)`) hold level at one height: two joins of one column on such
aligned rails stand at one height and merge into one shared station — with no
vertical segment between them and no order needed — when the rails approach the
column from opposite sides without continuing past it (or when one lands via a
strap without running into another aligned rail's metal on the same side and
layer). A `top_to_bottom` or a `max_centre_distance` of two joins at one aligned
height is refused, as is a column joining two aligned rails on the same side of
the column, within one rail's ends alongside another aligned rail, continuing
past the column into the opposing aligned rail, or through two same-side straps
on the same layer: on the same side, the farther rail's metal would run through
the nearer rail (join only the nearer rail to the column and bridge the two
rails with a strap on m2 or above, or place a column between them).

A strap whose joins are all of one frame is written in that frame. One that
joins things of two frames is written in the layout's `straps`. Symmetry
statements go in their frame's `symmetry`, and every other statement in the
layout's `statements`. The order of `straps`, `symmetry` and `statements` means
nothing.

### Rows

The list `rows` is read top to bottom.

```
row(
    pattern: F<Pattern>,
    *,
    above: [Track] = [],
    below: [Track] = [],
    sd: F<Side>,
    dummies: F<Int>? = 0,
    butted: F<Bool>? = False,
) -> Row
```

One row of transistors. `pattern` is the string that `row(...)` of `place_rows`
takes today, unchanged (`"M1 M2 | M1 M2"`; `|` is the middle), with its marks
between neighbours, `~`, `/` and `.` ([layout.md](layout.md#rows)). The other
three are that call's options, unchanged: `sd` (which side the row's sources and
drains are contacted from), `dummies` (dummy fingers at each end; their gates
can be named by joins) and `butted` (the row's end sources butt the taps beside
them). `sd` says nothing about the row's tracks: a row with `sd = "down"` may
have tracks in `above` that take its contacts.

`above` and `below` are lists of tracks that belong to this row: tracks that may
lie over the row itself, inside its outline, wherever its fingers leave room. A
wire of such a track may run on past the row's ends; only its part over the row
is inside the outline. `above` is read top to bottom, and so is `below`. A track
in `rows` stands in the channel between rows instead, outside the row's outline,
and the contacts that it names reach it by metal 1.

Which of the two a track is written in says whether it may lie over the row and
nothing else. A track in `above` is read as standing just above the row in
`rows`, one in `below` just below it, and that order binds like any other order
of tracks, and against the bands beyond the row (see
[What the order binds](#what-the-order-binds)).

#### Halves

```
left(row: Ref<Row | Cells | CapacitorUnits>) -> Half
right(row: Ref<Row | Cells | CapacitorUnits>) -> Half
```

The part of a row, of a row of cells or of a row of capacitor units, left or
right of the `|` of its pattern. A half stands where a row's name stands in
`contacts`, `gate` and `contact_set`, and nowhere else. A row whose pattern has
no `|` has no halves.

| Written | Says |
| -- | -- |
| `contacts(left(row))` | Every contact of the wire's net in the left half. |
| `gate(right(row))` | Its gate straps on that net in the right half. |

A contact that stands on the middle itself, and a gate strap that lies across
it, is in both halves. Under `mirror_x` and `half_turn` the image of one half is
the other.

A half is how a diagram names some of a net's contacts in a way that holds at
any finger count: a group of six fingers has three contacts of a net in its half
and a group of four has two, and `contacts(left(row))` is all of them.

So where a row has no `|`, a diagram names none of a net's contacts apart from
the rest by position: not one contact of a row of transistors, as the power
switch's column O lands among its row's `vvdd` contacts rather than on the last
(its README), nor one of a subcell's several pins of a net, nor one shape of a
cell port that exports several shapes. On a row of schematic instances
(`cells(...)` with a pattern) or a passive row, however, `contacts(...)` and
`contact_set(...)` can narrow by the ports or terminals that the schematic
names, with `only = [...]` or `without = [...]` (see
[Wires and joins](#wires-and-joins)). A script takes contacts by their place in
`contacts(row, net)`'s list, or by name with `route_point(name, source = ...)`
([procedural_layouts.md](procedural_layouts.md#rows-of-cells)).

```
inner(set: ContactSet, n: F<Int> = 1) -> ContactSet
outer(set: ContactSet, n: F<Int> = 1) -> ContactSet
```

A part of a half's contacts is named by their distance from the frame's axis,
the rows' `|`, as the rows place them: `inner(set, n)` is the `n` contacts of
the set nearest the axis, and `outer(set, n)` the `n` farthest from it. With `n`
negative it is all but the `|n|` at the other end. The words nest, each taking
its part of what the one inside it names. A part of a `contact_set` is a
reference, as `contact_set` is, and stands where `centred_on`, `about` and
`left_to_right` name contacts. A part of a `contacts` or a `gate` join is a
wire's join, which takes the part's contacts or gate straps, with the join's
`cuts` (see [Joins on parts](#joins-on-parts)).

| Written | Says |
| -- | -- |
| `inner(contact_set(left(r3), net("vss")))` | The left half's `vss` contact nearest the axis. |
| `outer(contact_set(right(pair), net("M10.d")))` | The right half's outermost `M10.d` contact. |
| `inner(contact_set(left(quad1), net("f1")), 2)` | The two nearest the axis. |
| `outer(inner(contact_set(left(r), net("x")), 2))` | The second from the axis. |
| `inner(contact_set(left(r), net("x")), -1)` | All but the outermost. |
| `inner(gate(left(r), cuts = "one"))` | In a wire on `x`, its join on the left half's `x` gate strap nearest the axis, with one cut. |

A part is counted from the axis, never from the left, so that it names the same
contacts at any finger count, as a half does, and its mirror image is named
alike: the image of `outer(contact_set(left(pair), net("M1.d")))` across the
axis is `outer(contact_set(right(pair), net("M10.d")))`. So the set that a part
is taken of is a half, `left(row)` or `right(row)`, whose contacts all stand on
one side of the axis, and reading refuses a part of a whole row's. `n` is a
formula, so that variants may take different parts. A part never takes no
contact: `n` is never 0, and where the set has fewer than `|n|` contacts as
placed, or as many with `n` negative, the expansion refuses it at its place, as
only the placed rows know how many a half holds.

#### Joins on parts

A wire takes a transistor set whole — and any set that it splits by
`inner`/`outer` parts: it runs from the first of what its joins take to the
last, and a transistor set's contacts that it doesn't take would be joined by
nothing. (On a row of schematic instances or a passive row, a wire may narrow a
set with `only`/`without`; see [Wires and joins](#wires-and-joins).) So a wire
that takes a part of a set as a join takes the rest of the set beside it, by the
part's complement: `inner(S, n)` beside `outer(S, -n)`, or `outer(S, n)` beside
`inner(S, -n)`, each written whole or itself parted so. The parts of one set
that a wire joins cover it exactly once, on the text, which is certain at every
finger count, and `resolve` refuses parts that don't: one without its
complement, two that overlap, a part beside the whole set. Each part's join
states its own `cuts`, which names its part's vias alone:

```python
wire(
    net("clkb"),
    outer(gate(left(pmos)), -1),
    inner(gate(left(pmos), cuts = "one")),
    inner(gate(right(pmos), cuts = "one")),
    outer(gate(right(pmos)), -1),
    clkb_left,
    clkb_right,
)
```

is the StrongARM's clkb, one cut at the gate strap of each half nearest the
axis, the middle two of four, and its neighbours' as the lowering chooses. A
contact in the middle of a set nests the words: of a half's seven,
`inner(outer(contacts(left(quad2), cuts = "one"), 3))` is the third from the
outside, beside `outer(outer(contacts(left(quad2)), 3), -1)`, the two outside
it, and `inner(contacts(left(quad2)), -3)`, the four inside it.

The parts of a set are joins as the set is, written where a `contacts` or a
`gate` join stands (see [Where the joins stand](#where-the-joins-stand)): the
rows place them, so their order among each other says nothing, and a column that
an `in_order` lists between two of them stands between their contacts as placed,
as between two sets. A contact on the axis is in both halves; where a wire takes
both halves' parts, or both halves, with no column held between, it takes that
contact once, and the contact is still each half's, so a column `centred_on`
either half, or a part of it, may stand on it. A part's join is no point of its
own: the set is, and its parts' `cuts` are compared part by part (see
[Symmetry](#symmetry)). A rail and a strap take a set whole and take no part.
But for such a contact on the axis, a wire takes each contact by one join alone,
as does a strap between things side by side: one that two of its joins take is
refused at the later join.

#### Passive rows

```
resistors(pattern: F<Pattern>, body: Rail, *, tap: F<Side>, turned: F<List[Part]>? | {Part: F<Int>} = []) -> Resistors
capacitors(pattern: F<Pattern>, *, contacts: F<HEdge>, turned: F<List[Part]>? | {Part: F<Int>} = []) -> Capacitors
capacitor_units(pattern: F<Pattern>, *, legs: F<Side>, turned: F<List[Part]>? | {Part: F<Int>} = []) -> CapacitorUnits
diodes(pattern: F<Pattern>, body: Rail) -> Diodes
```

A row of resistors holds the pattern's devices side by side, and a row of
capacitors one capacitor, as today's rows do. A row of resistors without a `|`
may also pair top to bottom with another row of resistors whose `tap` stands on
the opposite side, under a `mirror_y` or a `half_turn` about the frame's axis,
as two rows of capacitors do (see [Symmetry](#symmetry)). A row of capacitors
has no axis: a symmetric pair of capacitors is two rows that a `mirror_y`, or a
`half_turn` about the frame's axis, makes each other's images (see
[Symmetry](#symmetry)), or a row of capacitor units with a `|`, left and right
of its axis (below). `turned` turns the row's units, each counterclockwise: a
literal dict gives each unit's turn, 90, 180 or 270 degrees,
`turned = {part("R1"): 180}`, its keys parts, each once, and its values
formulas; a list, a formula, turns each unit that it names a half, so
`turned = [part("R1")]` is `{part("R1"): 180}`, and names each unit once, too: a
part written twice is refused, never merged. The formatter keeps either as
written. Each variant refuses a turn other than 90, 180 and 270 at its place,
and a part that isn't the row's at the `turned`.

A resistor turned a half stands upside down, terminal b at the top (today's
`flipped`); turned a quarter, it lies across, its strips along x and its ends at
its left and its right, terminal a at its left end turned 90 and at its right
end turned 270, and the row is as high as the unit is wide. A resistor's half
turn is the same geometry as its flip top to bottom only because its strip is
symmetric left to right; `turned` means the turn, which for another kind of unit
differs from the flip. A mirrored row's pair is turned a quarter both or
neither, which each variant refuses at the `turned` otherwise, as each lies as
its image does: `turned = {part("R1"): 90, part("R2"): 270}` in
`resistors("R1 | R2", ..., tap = "down")` lays the pair across with each one's a
at the row's outer end, mirror images. Which way each turns is the nets', as a
half turn's is: the placement checks that a turned pair's left end and its
image's right end are on nets that are each other's mirror images, and says
which to turn the other way.

`contacts` is the side of the capacitor's top plates on which its bottom plate's
cuts stand, `"left"` or `"right"`, as drawn before any turn, today's
`capacitors(..., contacts=)` unchanged. It must be written, as a row's `sd`
must: neither side is the natural one, as the side that terminal b leaves from
is the routing's choice, and the diagram's straps and columns are written on
that side. `turned` turns the capacitor, 90, 180 or 270, its drawing turned
about its origin before the row centres it, so the side of its cuts turns with
it: with `contacts = "left"`, below the top plates turned 90, at their right
turned 180, above them turned 270, and terminal b with them. A row of a
capacitor turns its capacitor once, all of its units alike, and its `turned`
names its own capacitor, which each variant refuses at the `turned` otherwise.
Turned a quarter, its width runs along y, and Magic reads its width and its
length swapped: the cell records the turn, LVS compares the capacitor with its
width and length swapped, as Magic reads them, and the extraction that
post-layout simulation reads gives it back the schematic's. A terminal is named
by its net: `contacts(chain)` in a strap on `out` names every terminal of `out`
in the row; `only = [...]` or `without = [...]` narrows it by the terminals that
the schematic names (such as `[term("R1.b")]` or `[term("C1.a")]`, never a
resistor's or diode's body rail; on `capacitor_units`, `term("C1.a")` or
`term("C1.b")` matches every unit of `C1` in the row or named half).

A row of resistors brings its own tap, below it (`tap = "down"`) or above it
(`tap = "up"`), whose metal 1 rail is the units' body. `tap` must be written, as
a row's `sd`, `contacts` and `legs` must: putting the tap on `"up"` reflects the
row top to bottom across its strips while keeping `turned`'s terminal
orientations in the placed cell (terminal a at the top unflipped, b at the top
turned 180, a at the left turned 90 and at the right turned 270), so two rows of
resistors with opposite `tap` sides are top-to-bottom mirror images. `body`, a
rail on the body's net, which each variant holds it to, takes joins, `cuts` and
`to` as any rail does, and none of a tap row's own options, `contact_rows`,
`width` and `ring`, which each variant refuses on it: the row draws its tap, and
a ring's rails are rows of taps, so a body is no ring's top or bottom. It is the
row's own tap, not a tap row placed beside it, and a band of its own, below the
strips for `tap = "down"` and above them for `tap = "up"`, which the frame's
`left_end` and `right_end` name. A row of capacitors has none. `contacts(chain)`
names the units' end terminals on its route's net, never the body.

A row of a diode holds one diode of the schematic, `pattern` its name alone,
with no axis or mark, as a row of capacitors holds one capacitor: the diode
drawn as `passives::diode` draws one, its diffusion, the middle of which stands
on the axis, its terminal on `m1` over its contacts, at least a via's pad either
way as a resistor's head is, and below it a tap of the other implant, a ring of
it around sky130A's N+ diode, whose `m1` rail is its `body`: the diode's
terminal in the substrate or the n-well, a of an N+ diode and c of a P+ one, as
its class's junction puts it. `body` is a rail on that terminal's net, which
each variant holds it to, as a row of resistors' body is held to their body, and
takes joins, `cuts` and `to` and none of a tap row's own options; a ring's top
or bottom it is not. It is a band of its own, which the frame's `left_end` and
`right_end` name, and `contacts(row)` names the diode's other terminal, its
diffusion's, never the body, even where both are on one net. A P+ diode draws
its own n-well around its diffusion and its tap, which its clearance keeps the
space of wells from the rows beside it. A diode doesn't turn: the row takes no
`turned`. `diodes("D1", body := rail(net("vss")))` (with
`expose(port("vss"), body)` in `interface(exports = [...])`) is Ledare's case
`ledare/layout/stick/cases/diodes_alone.stk`, an N+ diode from vss to g whose
cathode a column over it takes to the cell's top.

A row of capacitor units holds one unit of a capacitor of the schematic at each
place of its pattern, or none at a `-`, as a procedural layout's
`capacitor_units` draws them
([layout.md, Rows of capacitor units](layout.md#rows-of-capacitor-units)): a top
plate on a bottom plate of its own, with a leg of the bottom plate's metal on
the row's `legs` side, every place at one pitch. Its pattern is the script's,
unchanged: a capacitor's name or `-` at each place, and at most one `|`, its
halves of as many places, `-` mirroring `-`. A capacitor may stand at many
places, and in several rows of units of one frame, its units together as many as
its multiplier, which the rows' placement checks. `legs`, `"down"` or `"up"`,
must be written, as a row's `sd` must: it is the side of the channel where the
feet's track stands, which the diagram writes. `turned` turns a capacitor's
units, each about its own centre, its leg on the row's side whatever the turn,
and each variant refuses at the `turned` a mirrored pair's units turned a
quarter unalike.

`contacts(units)` names every terminal of its route's net in a row of units,
left to right: the pads over the top plates, the units' terminals a, or the
legs' feet, their terminals b. A net is the pads' or the feet's in a row, never
both, which each variant refuses at the row, as the two are joined apart and may
stand at one x. `left`, `right`, `inner` and `outer` name the row's halves and
their parts as a row of transistors', a part being a wire's join alone, and
`exclude_fill` takes the row.

The pads are joined by straps on the metal above the plates, as any passive
row's terminals are. The feet are joined by a wire of a track in `rows` in the
channel on the row's `legs` side, with only tracks between it and the row: the
one wire of a passive row's own frame that takes the row's terminals. The wire
stands on the metal above the plates, or on another whose via's stack takes the
plates' metal, and each foot leaves by a stub on the plates' metal to a via onto
the wire's layer beyond the row's bound, which an order of its own holds there
(see [What the order binds](#what-the-order-binds)). One wire may take one net's
feet of the rows on both sides of a channel, each row's legs leaving into it.
Two feet that face each other across it, their windows overlapping across, share
one via where no column is held between them: both in one `among`, or neither in
an `among` and no column held right of the one and left of the other. Each keeps
its stub and its order, as they stand too near across for a via each and too far
off for a piece between two. Where neither is in an `among` and their windows
differ across or their joins' `cuts` or `no_end_pads` ask their vias two ways,
and where two feet in one `among` (or neither in one) face each other apart,
each the other's nearest, within six times the least width and space of the
plates' metal, the lowering chooses how they join, as it does two rows' facing
joins: one via over both, a via each, or one foot's stub turned along the row at
the via's height to the other's via, which the via's order holds beyond the row;
never a turn of a foot of a matched capacitor or of a net stated
resistance-critical. Farther apart each takes a via of its own. A column parts
them where it is held between them, or in an `among` with one foot and not the
other, as it lands among its `among`'s feet: the two take a via each, and the
expansion refuses the later one's join, naming the column, where the rows place
it at or left of the earlier, as facing feet stand. Write the column in an
`among` with both feet to land it on their shared via. A column whose side of
the feet is open parts nothing. Each variant refuses, at its place, a wire that
takes feet from a track elsewhere, on the row's other side, beyond another band
or in another frame, and a strap, a rail or a column's `centred_on` that takes
feet: a strap stands at its terminals' height, within the row's bound, where the
plates' space keeps metal off, and a via on a foot stands within its own plate's
space. This is a compensation pair's frame, its columns beyond the row's ends,
so that their lower metal crosses no plate:

```python
above_plate = {"gf180mcuD": "m5", "sky130A": "m4"}[pdk()]

compensation := frame(
    columns = [
        xa_col := column(net("xa"), to = "top"),
        outa_col := column(net("outa"), to = "top"),
        left_end(cc, ground),
        right_end(cc, ground),
        outb_col := column(net("outb"), to = "top"),
        xb_col := column(net("xb"), to = "top"),
    ],
    rows = [
        cc := capacitor_units("CCa | CCb", legs = "down"),
        feet := track(
            wire(net("outa"), contacts(cc), outa_col, layer = above_plate),
            wire(net("outb"), contacts(cc), outb_col, layer = above_plate),
        ),
        ground := rail(net("vss")),
    ],
    straps = [
        strap(net("xa"), contacts(cc), xa_col, layer = above_plate),
        strap(net("xb"), contacts(cc), xb_col, layer = above_plate),
    ],
    symmetry = [
        mirror_x(nets = schematic(), columns = {xa_col: xb_col, outa_col: outb_col}),
    ],
),
```

A `mirror_y`, or a `half_turn` without `about`, that makes two rows of units
each other's images pairs them as it pairs two rows of a capacitor (see
[Symmetry](#symmetry)): their legs leave on opposite sides, which each variant
refuses otherwise, as it refuses a row of units that a statement makes its own
image, or the image of a row of another kind. A `half_turn` with `about` pairs
points alone. The statements read a row of units' pads and feet as its contacts,
a foot at the via at its stub's end, and list a unit's terminal that has no
image with their unpaired points. A subcell's rows of units are drawn, joined
and stated as the block's own are, and may draw some of a capacitor's units, the
rest of it drawn by other diagrams (see [Subcells](#subcells)). In a subcell, a
statement may pair two rows of units top to bottom when its one frame has a
whole-frame `mirror_y` (without `within`), which mirrors the subcell's fill and
records its axis height (see [Symmetry](#symmetry)); pairing rows of units only
under a scoped `mirror_y(within = ...)` or a `half_turn` without a whole-frame
`mirror_y`, or in a multi-frame subcell, is refused — add a whole-frame
`mirror_y`, draw such a pair about the subcell's vertical axis in a row with a
`|`, or draw its two rows in the block's own layout.

A passive row has no tracks of its own. Its terminals are joined by straps, each
at its terminals' height and on the strap's layer: to each other, to a column
beside the row or within it (the order of the strap's joins says between which
terminals), or to a terminal of the row above or below; no wire of the row's own
frame names them, but the wire of a row of capacitor units' channel that takes
its feet (above). The diagram does not say whether a terminal is at the top, the
bottom or an end of its unit; `turned` decides that, and a strap lands on it
where the placed row has it, at its left or its right end where a unit lies
across. A wire of a neighbouring frame may list a passive row's terminal; its
track then stands at the terminal's height.

#### Rows of cells

```
cells(
    pattern: F<Pattern>,
    *,
    mirrored: F<List[Part]>? = [],
    turned: F<List[Part]>? | {Part: F<Int>} = [],
    above: [Track] = [],
    below: [Track] = [],
) -> Cells
cell(
    child: Part | name(),
    *,
    mirrored: F<Bool>? = False,
    turned: F<Int>? = 0,
    above: [Track] = [],
    below: [Track] = [],
) -> Cells
```

A row of cells: the schematic's instances by name, left to right, each placed as
the cell that its block's own target drew. `pattern` is written as a row's, `|`
the axis, `"XP | XN"`, and names instances only, each once; an instance stands
in one row of cells at most in a variant. `cell(child)` places one cell alone in
its row: an instance, `cell(part("XC"))`, or a subcell, `cell(name())` (see
[Subcells](#subcells)). A literal pattern of one name is refused with the `cell`
to write, while a pattern that a formula chooses may hold one. The rows'
declaration that it writes is declarations.proto's `Instances`, the rows' tests'
`instances(...)`: the crates call it a row of instances, as their `CellRow`
names a row of transistors or of taps already, and only Stick's words are
`cells` and `cell`.

The `mirrored` of `cells` lists the instances mirrored left to right, each about
its cell's own y axis, and `turned` turns an instance counterclockwise about its
cell's origin, as on a row of resistors (see [Passive rows](#passive-rows)): a
dict gives each turn, 90, 180 or 270 degrees, `turned = {part("X2"): 90}`, and a
list is the shorthand for half turns, `turned = [part("X2")]` being
`{part("X2"): 180}`. On `cell`, which has one cell to say it of, `mirrored` is
true or false and `turned` is the turn, 0, 90, 180 or 270. A row of cells takes
quarter turns. A cell is mirrored first and turned after, so a cell flipped top
to bottom is `mirrored` and turned 180. A list or a dict names only the row's
own instances, each once: a literal one that writes a part twice is refused
where it is read, and a computed one by each variant.

| Written | Says |
| -- | -- |
| `stages := cells("X1 X2")` | X1 and X2 side by side, as their targets drew them. |
| `arrays := cells("XP \| XN", mirrored = [part("XP")])` | XP mirrored, left of the axis, and XN right of it. |
| `cell(part("XC"))` | XC alone. |
| `cell(part("XC"), turned = 90)` | XC turned a quarter, counterclockwise. |
| `cell(part("XC"), mirrored = True, turned = 180)` | XC flipped top to bottom. |

A row of cells' contacts are its cells' pins. `contacts(row)` names every pin of
the row's cells on its route's net, a net of the parent, whatever the port, read
through the schematic's connections, as it names a passive row's terminals of a
net: in the buffer's wire on `mid`, `contacts(stages)` is X1's `y` pin and X2's
`a` pin. On a row of schematic instances (not a subcell's row), `only = [...]`
or `without = [...]` narrows `contacts` or `contact_set` by pin (such as
`only = [port("X3.y")]` or `without = [port("X3.y")]`), so a wire can state
`cuts = "one"` or `no_end_pads` on one instance's port without changing the
others, even on an unmirrored row. Every shape of a multi-shape port is of one
pin and stays together. `contact_set`, the halves `left(row)` and `right(row)`
of a row whose pattern has a `|`, and the parts `inner` and `outer` of a half's
pins, counted from the axis, take a row of cells as they take a row of
transistors (see [Halves](#halves)). A row of cells has no gate straps, so
`gate` refuses one, and a rail joins none: a rail's joins are the contacts of a
row of transistors on m1, where a cell's pins needn't be, so a wire or a strap
joins them. Splitting one multi-shape port's shapes, or picking one of a
subcell's several pins of a net without an axis, stays a script's: a script
takes it from `contacts(row, net)`'s list (see [Halves](#halves)).

A track over a row of cells, the row's own or one that lands on its pins, may
stand over the row on `m1` to `m5`, kept its space from the cells' own shapes
there, and none takes a child's gates or other inside shapes as where it stands:
nothing holds it at a height over them, though the lowering keeps it off a
child's matched gates and a `same_metal` measures it there
([lowering.md](lowering.md#the-lowerings-choices-and-their-statements)).
Ledare's fixture that needs a wire there, `mismatched_parent`
(ledare/tests/known_failure_test), waives its child's keep-off, and its wire of
b stands over M1's gate where the lowering's solve puts it.

The front end checks a row of cells against the schematic alone: its instances
and the nets of their connections. It doesn't read the children's cells, so
whether a pin of a net stands where a join takes it, and on which layer, is
checked where the cells are, in the rows' placement and the expansion, at the
diagram's place. A wire or a strap that lands on a cell's pins has metal on its
own layer for certain, and maybe on the layers below it, down to the pin's, as
the via from a pin rises to the route: a `min_width`'s checks read the route's
layers, which settle them, and a `spacing` between lists that share a layer only
maybe isn't refused (see [Each variant checks](#each-variant-checks)).

A wire or a strap lands on each of a row of cells' pins that its join takes,
where the rows place it, as on a passive row's terminal: by a via up from the
pin's metal to the route's layer, at the pin, whose metal holds the via's pad,
or, where the pin is on the route's own layer, on the pin itself, the route
passing through its metal. A cell's pin takes no escape, which a transistor's
contact takes: its metal holds the via, and the lowering places the route. A
route never lands on a pin above its layer, by a via down, which the expansion
refuses at the join: so a landing gives its net metal on its route's layer and
maybe on those below it, as the front end reads it (above).

A column in an `among` with a row of cells' set may be on its run's own layer,
where elsewhere it lands on the run from above it: it stands on one of the pins
in its `among`, the one that `only`/`without` or a part in its `centred_on`
names, or the only one, on the pin's metal where the pin is on that layer, as
the run stops on it there, and rises from the via at the pin where the pin is
below. So the DAC comparator's arrays' `vss` pins, columns on m2 from each
array's bottom edge to its top, take the comparator's ground by columns on m2,
which a via1 joins to the comparator's ground rail continued on m1:

```python
vss_left := column(net("vss"), centred_on = contact_set(left(arrays), net("vss")), layer = "m2"),
```

with `strap(net("vss"), among(contacts(left(arrays)), vss_left), layer = "m2")`
on the arrays' line, which draws nothing of its own: its one pin is the column's
station. The lowering holds the column's end within the pin, and so the column
across, as it holds a via's pad there, and refuses a column wider than the pin,
naming the pin's window and both widths. From the pin the column may go on over
the cell, to the row's edge or beyond, as a parent's metal may stand over a
block on any of `m1` to `m5`, where the block's fill gives way to it, kept its
space from the cell's own shapes there. With two pins or more in its `among` and
no part to choose one, it is refused, as no metal of the run's joins it between
two. Two columns may stand on one pin on its layer, each on the pin's metal,
which joins them, and so need no order between them where they meet there, one
going up and the other down; over a pin below their layer, a via at the pin
rises to one column alone, and a second is refused. A piece of a column between
two of its stations on one pin, as where two tracks over the row take the pin,
stands on the pin, both its ends held within it, and needs no edge.

A via's pad on the pin's layer stands within the pin, across it and along it
both: a pin narrower or shorter than the pad can't take the via. The front end
and the expansion read no pad, so the lowering refuses it: as a conflict of its
solve that names the pin's window and the pad, at the join's place, as on
sky130A, where a via3's pad on m3 is 320 nm across a column and 380 nm along it,
which a pin column at m3's least width can't hold, however long; or, where a
statement requires a via's two cuts whose pad the pin can't hold, as geometry
that it can't draw, which names the via but no line of the diagram. A child
whose pins a parent lands on draws them a pad wide (a pin column's `width`, see
[Columns](#columns)), and its lowering holds such a pin a pad long. The other
joins that a cell can't take are refused sooner: a cell that no child gives, by
the rows' placement, and a join's net with no pin in the row and a landing from
below, by the expansion (see [Each variant checks](#each-variant-checks)).

A checked child rail that declares `continuable(...)` in its physical interface
(such as the vdd and vss rails along a cell's top and bottom) is continued by a
wire or a strap on its own layer when its join writes `continues = True`: each
piece of the route left of the rail runs on from the rail's left end, and each
right of it from its right end, as wide as the rail is across and on its middle
line, as a tap row's rail is taken on beyond its ends (see [Rails](#rails)), as
far as the route's end, the next continued rail pin that it takes, a piece
between two rail pins taking the left one on to the right one, or a pin on its
own layer that it doesn't continue, a terminal's or an upright rail pin's,
beyond which it runs on at its own width up to the next rail pin. Without
`continues = True`, a wire or strap makes an ordinary pin connection instead of
continuing a checked rail. So

```python
t_vdd := track(
    supply_run := wire(
        net("vdd"),
        contacts(comparator, continues = True),
        layer = "m1",
        to = ["left", "right"],
    ),
),
```

takes the comparator's vdd rail on at its own width to the cell's left and right
edges. In `blocks/dac_comparator/dac_comparator.stk`, the block combines both
outer runs and the comparator's rail into one full-width continuable pin with
`expose(port("vdd"), union(run_at_end(supply_run, "left"), pin(port("XC.vdd")), run_at_end(supply_run, "right")))`
and `continuable(port("vdd"))` in `guarantees` (alternatively, a parent that
only exposes the outer extensions can export them as two separate pins with
`expose(port("vdd"), pins = {"left": run_at_end(supply_run, "left"), "right": run_at_end(supply_run, "right")})`,
leaving the child's rail between them unexported). A wire that takes a continued
rail pin alone, with nothing beyond it, continues it nowhere and is refused. A
rail pin parts its route into two runs, one each side of it, and so does a
continuation's end at a pin that it doesn't continue, where the route goes on at
its own width, narrower than the rail: a column in an `among` with sets whose
first and last contacts two such runs hold can't land among them, and is
refused.

A continuable rail pin that a quarter turn stands upright is crossed by a wire,
which joins it where it passes, and continued by a column on its own layer when
the strap that lands it writes `continues = True`, as a route continues one that
lies across: each piece of the column above the rail runs up from the rail's top
end, and each below it down from its bottom end, as wide as the rail is across
and on its middle line, as far as the column's end, the next such rail pin that
it stands on, or a pin on its own layer that it stands on and doesn't continue.
So, with the stage turned a quarter,

```python
columns = [
    left_end(stage),
    s_col := column(net("s"), layer = "m1", to = ["top", "bottom"]),
    right_end(stage),
],
rows = [
    stage := cell(part("X1"), turned = 90),
],
straps = [
    strap(net("s"), among(contacts(stage, continues = True), s_col), layer = "m1"),
],
```

takes the stage's s rail on at its own width to the cell's top and bottom edges,
and declaring `expose(port("s"), union(pin(port("X1.s")), s_col))` (or exporting
its `"top"` and `"bottom"` runs separately with `run_at_end(...)`) in
`interface(exports = [...])` exports the continued rail. The column continues
the rail only where it stands on it at one station alone and no perpendicular
wire or strap crosses the same station: requesting `continues = True` where the
column meets the same contact at more than one station or where a perpendicular
run meets the same station is refused (without `continues = True`, the column
makes an ordinary pin connection at its own width). A column that stands on such
a rail alone, with nothing above or below it, is refused, and so is one with a
`min_width` of its own that continues one, as the rail sets its width. Each run
of such a column stands at its own rail's middle, so an order takes each run,
and a `max_centre_distance` of the column, or of its join on the rail, is
refused.

A row of cells has tracks of its own, which a passive row hasn't: `above` and
`below` are the tracks that may lie over the row, as a row of transistors' do,
as in the buffer, whose tracks of `vdd`, `y`, `mid`, `a` and `vss` all lie over
its two stages. A wire names a row of cells' pins as it names a row of
transistors' contacts (see [Wires and joins](#wires-and-joins)), and a
`keep_clear` keeps none. Such a track is held against the bands beyond the row,
as a row of transistors' own track is (see
[What the order binds](#what-the-order-binds)), and not against the row itself:
it may stand over the row, or complete beside it, as the lowering's solve
chooses, kept its space from the cells' own shapes on its layer, which are
objects of their own, as from the parent's own metal. A parent's metal may stand
over a block on any of `m1` to `m5`, the metals that blocks route on, where the
block's fill gives way to it in the parent's layout, so nothing in the text
states that a track crosses a cell. A run that lands on one of the row's pins
joins it, on the pin itself or by a via at it. Such tracks stand in their
written order, as every track does, and no formula reads a child's size or its
pins' places, so the buffer chooses its tracks' order by `when` on its second
stage's widths (its README); an order that follows the children's sizes waits
for a second parent that needs one.

The lowering keeps a wire its space from each of a row of cells' cells' own
shapes on `m1` to `m5`, each an object of its layer and its net: the space that
the shape asks of other metal, Ledare's relaxed space among it on gf180mcuD, of
another net's wire, and the decks' space alone, the layer's least and the wide
metal's, of a wire of its own net that it doesn't join, as the decks check two
shapes of one net. Between two cells of the row, beside their boxes, a wire may
stand only where what else the diagram states already holds it there, as a
continued rail's piece between two rail pins, or a column whose joins stand it
in the seam; elsewhere a wire stands over a cell or beside the row, as the
lowering's solve chooses.

A column written outside a row of cells' ends is ordered against its bound, as
against a row of transistors' (see [Row ends](#row-ends)). One that is unordered
against a row of cells may stand over the cells, as a track does, kept its space
from the cells' own shapes on its layer; on a pin of the row, on the pin's own
layer, the pin holds it, as above.

Two statements of the layout's `statements` speak of rows of cells alone, and
`exclude_fill` takes rows of cells, of resistors, of a capacitor and of
capacitor units (see [Other statements](#other-statements)):

```
line_up(a: ContactSet, b: ContactSet) -> Statement
meet(a: ContactSet, b: ContactSet) -> Statement
exclude_fill(*rows: Ref<Cells | Resistors | Capacitors | CapacitorUnits>, why: Text) -> Statement
```

- **`line_up(a, b)`** moves `b`'s row across so that the middle of its pins of a
  net stands at the middle of `a`'s, and joins nothing: a wire that the diagram
  writes on the net joins the pins, now near each other. `a` and `b` are
  `contact_set(of, net)` sets (whole, or narrowed with `only`/`without` on a row
  of schematic instances; without `inner`/`outer`), of a row of cells or a half
  of one, of one net, of two rows of one frame; `a`'s row stands, and `b`'s
  moves. Either may stand above the other, other rows may stand between them,
  their gap is any gap, written or not, and a set may stand in several
  statements. A set's middle is halfway between the middle of its leftmost pin
  and the middle of its rightmost, pins on every layer counted, so a set of two
  pins lines up with a set of one; the move is rounded towards zero to the PDK's
  grid, as the two middles may stand a fraction of a step apart. `b` is a half
  where its row has an axis, `left(arrays)` or `right(arrays)`, never the whole
  row: the rows' placement moves the half by the move and its image the other
  way, so that the halves spread apart or close up as mirror images and the row
  stays on the axis. A lone cell that stands with its own axis on the frame's is
  moved by none, so the other row is lined up with it, the cell's set as `a`.
  The rows stack by the rules between their shapes, as any two rows of cells do.
  A frame of rows of cells and no transistors spans its tap rows over its rows
  of cells where they stand once lined up, and the frame's box covers a row
  lined up past the others. The rows' placement refuses, after the statement's
  line, a row that two statements, a `line_up` and a `meet` among them, move by
  different amounts, naming both, and rows that place each other through either
  word.
- **`meet(a, b)`** is a `line_up` whose pins touch, and joins its two sets of
  pins by touching, where no wire joins them: the pins of `a` and those of `b`
  stand at one place across, and the metal of each pin of one touches a pin of
  the other. `a` and `b` are `contact_set(of, net)` sets (whole, or narrowed
  with `only`/`without` on a row of schematic instances; without
  `inner`/`outer`), of a row of cells or a half of one, of one net, and `a`'s
  row stands right above `b`'s, the two neighbours in their frame's `rows` with
  no track or band between them, their own tracks aside. The rows abut there,
  which the diagram writes out beside the meet, `exact_gap(upper, lower, 0)`: a
  meet without its rows' gap pinned at 0 is refused, and the refusal says what
  to write. `b` is a half where its row has an axis, `left(arrays)` or
  `right(arrays)`, never the whole row, as the rows' placement moves a mirrored
  row's half with its image. The rows' placement moves `b`'s cells so that their
  pins stand under `a`'s, as Python's `_place_under` placed the DAC comparator's
  arrays under its comparator, each pin of `b`'s at one of `a`'s, pin for pin,
  as `line_up` moves a row where the two sets' pins pair so; and the drawing
  step checks that they touch. No pin meets more than one other (disjoint
  narrowed sets on one row and net are allowed; identical sets, overlapping
  filters, or a whole row with one of its halves are refused). A meet joins two
  rows of one frame, of a layout of one frame or of several: frames side by side
  stand as far apart as the rules between their shapes ask, their cells' among
  them, so a meet whose rows stand in two frames is refused.
- **`exclude_fill(row, ..., why = ...)`** excludes foundry fill from the named
  rows of cells and passive rows, for the reason that `why` gives. A statement
  naming rows of cells alone merges each cluster of its cells' stated areas that
  stand nearer than the PDK's fill-exclusion space (drawing nothing where no two
  stand that near); a statement naming passive rows — alone or mixed with rows
  of cells — draws one bounding box over all of its passive rows' drawn bounds
  and any named cells' stated areas (not clustered by distance). A row of a
  subcell, `cell(child())`, names no instance and so adds no member: in
  `exclude_fill(sub, cap, why = "...")` the box is `cap`'s alone, whatever areas
  the subcell states. The rows' placement keeps no fill marker's space between
  two cells that it groups, where their stated areas cover the markers, nor
  between the fill exclusions of two passive rows that it groups
  (`Declarations.fill_groups`), neighbours or not, where no row of cells stands
  between them, as the merged markers keep none: so two capacitor rows either
  side of a rail stand as near as their other rules allow, and a grouped row of
  cells can stand its cells closer side by side when the fill-exclusion space
  would otherwise govern the seam (shifting its pins across relative to
  ungrouped rows that still keep that space). Where a statement's merged
  exclusion as placed already exceeds the PDK's area limit (GF180MCU's DE.3,
  15,000 µm²), the rows' placement refuses it early before lowering runs,
  leaving cross-row cell merges across free gaps, spans across gaps that
  lowering may trade, and excesses created when lowering widens a gap to
  `finish`. Each row is named at most once. Of frames side by side, a
  statement's rows stand in one frame: the rows' placement refuses one whose
  rows stand in two, as its box would join the frames across gaps that the
  routing moves; state one for each frame. The other frames' fill exclusions
  keep their space from the box that a statement draws over one row's cells, and
  across from the span of its cells' areas in two rows or more, whatever the
  rows' heights
  ([layout.md, Frames side by side](layout.md#frames-side-by-side)). Where a
  statement's named passive rows span another statement's passive row in one
  frame, the front end refuses it at the statement before drawing (mixed
  placed-block and passive spans and blocks-only bridges are left to `finish`);
  `finish` refuses any statement area (box or bridge) that overlaps or touches
  another statement's exclusion or an unnamed placed block's stated exclusion. A
  row of a diode, a row of transistors, a rail and a track are refused.

| Written | Says |
| -- | -- |
| `line_up(contact_set(upper, net("bot11")), contact_set(lower, net("bot11")))` | The lower row stands across so that the middle of its pins of `bot11` is at the middle of the upper row's, which a wire of `bot11` joins. |
| `meet(contact_set(comparator, net("topp")), contact_set(left(arrays), net("topp")))` | The left array's top plate pins stand under the comparator's `topp` pins, touching them. |
| `exclude_fill(arrays, why = "...")` | The arrays' areas, merged over the gap between them, kept from the fill. |
| `exclude_fill(c1, c2, why = "...")` | Two capacitor rows' bounding box kept from the fill, merging their fill exclusions over the gap between them. |

The block's BUILD names the blocks that its rows of cells place in `children`,
and the build gives each one's cells, as its own layout action drew them, to the
diagram's rows' step and its drawing
([layout.md, Drawing a block from its stick diagram](layout.md#drawing-a-block-from-its-stick-diagram)).

A `line_up` has placed its row by the time the graph is lowered, and the drawing
step's placing again of the rows, where the lowering widens a gap, lines the row
up again. The drawing step draws what `meet`, `exclude_fill`, and forwarded
ports in `interface(...)` say once the graph is lowered, where the rows stand
then: a copy of each forwarded child pin's metal, on its port's net, pinned as
the port; a check of each meet on the drawn cell, each pin of one set touching a
pin of the other on its layer, on the meet's net, refused at the meet's place
where one doesn't; and each `exclude_fill`, which merges each cluster of its
cells' stated areas where a statement names rows of cells alone (and where the
PDK asks it), or draws one bounding box over its named passive rows' drawn
bounds and any named cells' stated areas, refusing a cell that states none and
any statement area overlapping or touching another statement's exclusion or an
unnamed placed block's stated exclusion.

#### Rails

```
rail(
    net: Net,
    *joins: Ref<Column> | Via | contacts(Of) | gate(Of),
    contact_rows: F<Int>? = 1,
    width: F<Int>? = None,          # None: the PDK's
    ring: Ref<Rail>? = None,
    cuts: F<Cuts>? = None,
    to: F<HEdges>? = None,
) -> Rail
```

A row of taps with its metal 1 rail on `net`, across the frame: of the taps of
the transistors whose bulk `net` is, the substrate's for NMOS and a well's for
PMOS. On a ground port of the block that no transistor of the frame's rows has
as its bulk, it is a substrate tie, the substrate's taps outside wells, which
ties the substrate to `net`, where no NMOS transistor of the block has another
bulk: so a block of PMOS alone states its substrate's tie, as the power switch's
`vss_tie := rail(net("vss"))` (exported via `expose(port("vss"), vss_tie)` in
`interface(...)`) does, and a block of passive rows or rows of cells alone does
beside them, the tap spanning them, as Ledare's fixture `mim.stk` ties its
substrate below its capacitor with `tie := rail(net("s"))` (and
`expose(port("s"), tie)`). The rows' placement refuses a rail of any other net
that is no transistor's bulk, and a frame of rails alone. A diagram draws
nothing after the lowering, so a tap beside the rows is a rail. `contact_rows`
and `width` are the tap's options of today (`contact_rows`, `rail_width`). A
tap's own width (today's `tap(width=)`, a guard ring's) has no keyword yet. A
rail's net, a ring's among them, is one of the schematic's: the front end
refuses any other at the net, `<module> has no net '<net>'`, as it refuses every
net that a diagram names.

`ring` names another rail of the same net, above this one: the two are the top
and the bottom of one ring of taps, which also run up both sides, at the two
rails' ends, and join them. It is written on the bottom rail only. Everything
between the two rails in `rows` is inside the ring. Rings nest. The sides are
taps turned upright with the top rail's `contact_rows`. Rows and rails inside a
ring end inside its sides, and nothing has to say so: their ends and the ring's
may stand in one `left_end`.

Its joins:

- A column's name, or `via(column, ...)` as on a wire: that column lands on the
  rail. A column that stands beyond the rail's end is reached by the rail's
  metal 1 running on to it. (A piece on another layer from the rail's end to
  such a column is a `strap`.)
- `contacts(row)`: every contact of that row on the rail's net is strapped on
  metal 1 to the rail. The row is the nearest row above or below; tracks may lie
  between.
- `gate(row)`: every gate strap of that row on the rail's net is strapped on
  metal 1 to the rail, as its contacts are: the row's dummies' gates tied to a
  supply's tap, as sky130A's Miller OTA ties its input pair's to the well tap
  above it.

The order of a rail's joins says nothing about where they stand: `contacts` and
`gate` joins are written first, then columns in the order of `columns`. Where
along the rail a column lands is the lowering's choice, within what `columns`
says. `cuts` on the rail says it of its joins with columns, as on a wire. A rail
may have no joins.

Where a rail is taken on to a column beyond its end, and a wire on a track joins
the same column to something farther on, the rail's metal 1 and the wire share
the distance, and where nothing else places the column, the lowering chooses how
much of it each covers. It counts a length of wire alike on every layer, so it
may stand the column at the wire's far end and draw the wire as short as the
rules allow, down to a grid step, with metal 1 where the author expected `m2`.
The layout is correct and no check reports it: the electromigration check judges
the metal as drawn. To keep the distance on the wire's layer, write a strap that
lists the rail in place of the wire: it lands on the rail's end and runs on its
own layer from there (see [Straps](#straps)). List in it too every column that
the rail is taken on to beyond that end: one that the strap passes over
unlisted, the lowering can't always join to the rail's metal under it or keep
apart from it, as where a symmetry statement pairs the column's landing. Where
another strap lands on that end already, list the columns in that strap:

```python
ground := rail(net("vss"), contacts(pair), landing),
...
strap(net("vss"), step, landing, ground, layer = "m2"),
```

A column that was there for the landing alone can go, from the rail and the
strap: `strap(net("vss"), step, ground, layer = "m2")`.

#### Tracks

```
track(*wires: Wire) -> Track
```

One horizontal track: a place in its frame's order, top to bottom. It holds one
or more wires side by side, written left to right. A track written in `rows`
stands between its neighbours in the list, and a track in a row's `above` or
`below` where that list puts it (see [Rows](#rows)): a frame's tracks stand in
the order written, strictly, each wire below every wire of the tracks written
above it and above every wire of those below, on their common layers (see
[What the order binds](#what-the-order-binds)). The lowering chooses each wire's
height within that order, as the wire's net's joins pull it; nothing holds two
wires of one track at one height. A `max_centre_distance` of a labelled join on
a wire and another join bounds the wire's height, as near the other as the bound
says (see [Stating a choice](#stating-a-choice)). Runs that are to share a place
in the order are written as one track. Every track has a name, and the name is
free.

### Wires and joins

```
wire(
    net: Net,
    *joins: Join | Among | InOrder | FreeEnd,
    layer: F<Layer>? = "m2",
    cuts: F<Cuts>? = None,
    to: F<HEdges>? = None,
) -> Wire

among(*joins: Join) -> Among
in_order(*joins: Join | Among) -> InOrder
free_end(side: "left" | "right") -> FreeEnd

via(column: Ref<Column>, *, cuts: F<Cuts>? = None) -> Via
contacts(
    of: ContactsOf,
    *,
    only: List[PartPort | Terminal] = ...,
    without: List[PartPort | Terminal] = ...,
    key: str = ...,
    cuts: F<Cuts>? = None,
    continues: F<Bool>? = None,
) -> Join
gate(of: Of, *, cuts: F<Cuts>? = None, head_cuts: F<HeadCuts>? = None) -> Join
inner(join: contacts(...) | gate(...) | JoinSelection, n: F<Int> = 1) -> JoinSelection
outer(join: contacts(...) | gate(...) | JoinSelection, n: F<Int> = 1) -> JoinSelection
contact_set(
    of: ContactsOf,
    net: Net,
    *,
    only: List[PartPort | Terminal] = ...,
    without: List[PartPort | Terminal] = ...,
    key: str = ...,
) -> ContactSet
```

A wire is one horizontal piece on its track, on `net`. It runs from its leftmost
join to its rightmost. Its list says what it connects, and the list's order says
nothing: where a column has to stand on a side of the wire's contacts, or among
them, `in_order` and `among` say so (see
[Where the joins stand](#where-the-joins-stand)). A join takes the wire's net,
as it does a rail's or a strap's: `wire(net("tail"), contacts(pair))` joins the
pair's contacts on `tail`, and `contacts` and `gate` name no net of their own.
The joins:

| Join | Means |
| -- | -- |
| a column of the wire's net | The column is joined to the wire where they cross. |
| `contacts(row)` | Every source/drain contact in `row` on the wire's net. Each is strapped on metal 1 straight up or down to the wire. |
| `contacts(cells)` | Every pin on the wire's net of the cells of a row of cells, landed on by a via up from each; pass `continues = True` to continue a checked child rail on the wire's own layer (see [Rows of cells](#rows-of-cells)). |
| `contacts(units)` | Of a row of capacitor units whose channel on its `legs` side the wire's track stands in, every foot on the wire's net, each left by a stub on the plates' metal to a via onto the wire's layer beyond the row's bound, which an order holds there (see [Passive rows](#passive-rows)). |
| `via(column, cuts = )` | The same join with a column of the wire's net, written so where it says something of its own via or where a statement names it (`tail_via := via(tail_left)`, which `left_to_right`, `top_to_bottom`, `max_centre_distance` and `no_end_pads`' `at` name). Without either it is written as the column's bare name, and reads as it. |
| `gate(row)` | One via on each gate strap in `row` on the wire's net. A gate strap is the poly that joins a row's gates on `net` to one gate contact: neighbouring gates on one net share one strap. |
| `inner(contacts(left(row)), n)`, `outer(gate(...), n)` | The part's contacts or gate straps alone, beside its complement (see [Joins on parts](#joins-on-parts)). |

Beside its joins the list holds:

| Entry | Means |
| -- | -- |
| `among(join, ...)` | The columns in it stand from the first of its contacts and gate vias to the last. |
| `in_order(join, ...)` | The columns in it stand right of its contacts and gate vias listed before them and left of those listed after. |
| `free_end("left")`, `free_end("right")` | The wire ends at nothing on that side (see [Free ends](#free-ends)). |

A region that two transistors in series share, whose net nothing else joins, has
no contact: the rows draw it without one, as `row("MNA MNB")` draws x, and a
join on its net is refused at its place, naming the region, its two transistors
and the two ways out, the join dropped or a `.` between the two, which keeps the
contact ([layout.md](layout.md#rows)). A source or drain contact that no wire,
rail or strap takes, such as that region's in `row("MNA . MNB")`, needs nothing
routed: it is drawn on its own. Where a routing join takes a contact, its metal
1 pad runs on into the routing's metal, which gives it the PDK's least area.
Where no join takes any of a row's source and drain contacts of a net, a pad may
be under that area, as a pad of one contact is at the rows' usual enclosure
(fingers below 0.83 um on gf180mcuD and 0.63 um on sky130A), so the row draws
each pad of that net that is under it larger, within the box of the pad as drawn
and the rectangle of diffusion under its middle, between the gates and never
over one, until it holds the area: taller first, along the fingers at its own
width, then wider, nearest its centre within each size, where that keeps the
space at which the rows draw their metal from the row's other metal, and the
layer's space from its own net's, which it never touches. A pad grown wider can
narrow the lane beside it where a neighbour's via would stand, and the routing
then spreads the rows. A contact that a join takes is drawn as before, and so is
every other contact of its net in its row: where a join takes one of a row's
contacts of a net, the row grows none of that net's pads. Whether the net's
contacts are joined is for the layout's connectivity check to say, as before.
Where no such pad keeps those spaces, within its half of the row or across a
mirrored row's axis, the layout is refused at the row's line:
`<file>:<line>: row("MNA . MNB", sd="down", name="nmos"): its contact on x, which no wire, rail or strap takes, has m1 of 0.0884 um^2 over it, ...`.
Widen the fingers, or take the contact with a wire of its own,
`t_x := track(wire(net("x"), contacts(nmos)))`.

In `contacts` and `gate` a half may stand for the row (see [Halves](#halves)).

No contact or gate strap is written alone by a number or by its place from the
left. On a transistor row, a join names all of its net's contacts or gate straps
in a row or in a half, or a part of a half's counted from the frame's axis,
which holds at any finger count: so a wire takes all of a transistor set or none
of it, and a contact of a set has its own `cuts` where a part's join names it,
beside its complement (see [Joins on parts](#joins-on-parts)).

On a row of schematic instances (`cells(...)` with a pattern, not a subcell's
row) or a passive row (`resistors`, `capacitors`, `capacitor_units`, `diodes`),
`contacts(...)` (on a wire or a strap, never a rail) and `contact_set(...)`
accept either `only = [...]` or `without = [...]`: a non-empty list of distinct
ports, or of a passive row's terminals, on that net (such as
`only = [port("X3.y")]` or `without = [port("X3.y")]`). A wire or strap may take
a subset of a row's pins on a net, or split the net's pins across disjoint
`contacts(...)` joins — for example, `contacts(cells, without = [port("X3.y")])`
beside `contacts(cells, only = [port("X3.y")], cuts = "one")` — so `cuts` or
`no_end_pads(at = [...])` applies to the selected pins alone while connectivity
stays with `finish` and LVS. Joins of one wire or strap that narrow pins with
`only` or `without` must name disjoint pins, and a wire may not mix
`inner`/`outer` with `only`/`without` on the same set. On a mirrored row,
per-via `cuts` and `no_end_pads` symmetry across filtered joins is enforced by
the lowering on the paired vias, and any filtered pin or terminal without a
mirror image in the partner join is listed as unpaired. Which contact or gap of
a set a column stands at is the lowering's to choose, except where `centred_on`
on the column names the set's middle, a part's, or a narrowed `contact_set`'s
(see [Columns](#columns)), and a column is held beside contacts that it doesn't
join by `left_to_right` against a set, a part of one, or a narrowed
`contact_set` (see [Halves](#halves) and [Stating a choice](#stating-a-choice)).

Where the ports of a row of cells have named pins (see
[Edges and pins](#edges-and-pins)), `key = "upper"` takes the pin of that name
on each of them, an optional one too, and is refused where one lacks it:
`contacts(stages, key = "upper")` on one track and
`contacts(stages, key = "lower")` on another, without listing the row's cells.
It is how a diagram chooses among the pins of a subcell, whose row has no
schematic ports to list. One pin of one instance's port is an entry of `only` or
`without`, `only = [pin(port("X3.vdd"), key = "upper")]`. A join takes one of
`only`, `without` and `key`.

A wire runs from the first to the last contact of a `contacts` join. A `gate`
join is one via on the strap, and the wire runs to that via, not along the
strap. Where on its strap the via stands is the lowering's choice, within what
the wire says of its joins' places and what a symmetry statement holds. A wire
may have one join only (a collector that no column takes).

Two rows' joins face each other on one wire where one is a contact of the row
above, escaping down to the wire, and the other a contact of the row below,
escaping up, or a gate strap of each, on one layer below the wire's, with no
column of the wire held between them. A column is held between two where it
stands right of the one and left of the other, by an `in_order`, by `columns` or
by the frames' order; one whose side of either is open stands nowhere in
particular, and parts nothing. A contact and a gate strap never pair: a diode's
gate strap joins its drain by a `strap`, or each by a wire on a track of its
own, one above its row and one below, and a column that both reach. Where the
row leaves one form no room, the other may draw. Where one via can stand on
both, their windows overlapping across by at least the width of an escape, they
share it, the upper one's, as the inverter's two rows' gates join on one via
between the rows: `wire(net("a"), gate(pmos), gate(nmos), a_pin)`. Several joins
of the row below may share one of the row above's so. Two that stand aligned
each with the other alone, neither in an `among`, are joined as the next
paragraph says instead, with one via that both share among the choices, where
their joins' `cuts` or `no_end_pads` ask their vias two ways (see **Cuts**
below), or where another net's contact or gate strap of either row, escaping
into their gap on their layer, stands within twice the pitch of the escapes'
metal of where their windows overlap, and their windows differ across or the
wire is the two joins alone. A pair that a symmetry statement maps to such a
pair is joined so too, as its image. Aligned joins inside an `among` keep one
shared plain via, and the lowering chooses nothing there.

Two that face each other and can't share one via, each the other's nearest
across of the other row's and either both in one `among` (within six times the
pitch of the escapes' metal, not straddling a join outside it) or neither in
one, are joined as the lowering chooses: on one via at one of them, which the
other's escape reaches by turning along the track on the escapes' metal, or on a
via each. A join that pairs with none — for instance one parted from the other
by a column held between them, one in an `among` while the other is outside it,
or one of several of its row near one of the other's — takes a via of its own.

```
  upper   ▒▒        upper   ▒▒            upper    ▒▒
          │                 │                      │
  m2  ════●════     m2  ════●═══════      m2  ══●══●══
          │                 └────┐              │
  lower   ▒▒        lower        ▒▒       lower ▒▒
```

The diagram names no construction and no distance. Which construction fits at
the offset where the PDK and the devices' sizes place the two is the lowering's
to find, by the PDK's own rules, with every other choice of the layout's; where
the rest of its objective ties, it prefers a via each to a reach. What the
diagram does say constrains the choice:

- **Symmetry.** Two pairs that a symmetry statement maps to each other are
  joined alike, each the other's image, and so is a pair that a statement maps
  to itself. A pair whose image is a join of no pair, or of a pair that can't be
  joined alike, takes a via each, as does every pair that the statements link to
  it.
- **Matching and resistance.** A contact whose net the block states
  resistance-critical ([intents.md](intents.md#resistance-critical-nets)), or of
  a row where a MOSFET with a source or drain on its net is a member of a
  matched group, keeps an escape of its own straight to its via: it never turns
  along the track to the other's via, though the other's escape may reach its
  via. Whether a piece of escape-wide metal in one row's leg matters to such a
  net or group is the designer's to judge, so the rule goes by those intents,
  whatever the contacts' enclosures.
- **Cuts.** A join's `cuts` names the via that serves the join, and a
  `no_end_pads` that names the join names it too: one via that both share takes
  the `cuts` that either join states. Where both state `cuts` that differ, or a
  `no_end_pads` names one join and not the other, the two take a via each
  (unless they stand aligned in an `among`, where they keep one shared plain
  via).
- **Distance.** Two joins farther apart across than six times the pitch of the
  escapes' metal, its least width and space, take a via each without a choice;
  the pairs that symmetry statements make each other's images are judged
  together, so that if any of them is near enough, all of them are chosen alike.
- **Symmetry.** Two pairs are each other's images where a symmetry statement
  maps both joins of the one onto both of the other's. Where it maps one join
  alone, or one onto a join of no pair, both take a via each without a choice,
  and only the joins that it maps are images. A statement that maps a wire of
  two joins alone that keeps no run onto a wire that keeps its run, onto a plain
  join's via (such as an aligned shared via), or onto another such bridge end
  whose overhang turns the wrong way is refused: state of both alike what keeps
  a run, or align both pairs alike.

A wire of the two joins alone, with no column, free end, edge or pin, no `width`
of its net on its layer, no `cuts` or `no_end_pads` that names either join, and
no order that holds its run (another track of its frame with wires on its layer,
a `left_to_right` or `top_to_bottom` that names the wire or its track, or a
`mirror_y` about its track), is the construction whole: the two join on the
escapes' metal, straight or by a jog, where nothing crosses between them, and
else by a bridge on the wire's layer between a via at each, and it keeps no run
of its own on its track. Any other wire keeps one straight run through its other
stops, and the pair's vias land on it between the stops on either side of the
two, or a free end of the run beyond them, which the lowering draws as far as
the vias and the run's least area need. So exporting that wire in
`interface(exports = [...])` exports that run, and a `width` of its net sizes
it.

The one via of a shared or reached join carries both rows' current, which the
electromigration check holds, as it holds any via's.

The lowering keeps the room of the end pad of each via that such a pair's
construction lands on the wire's run on either side of the via, as it may stand
anywhere along the run. So two wires of different nets on one track whose ends
face each other, each ending at such a pair, may find no room for both: give one
of them a column beyond its pair, or each wire a track of its own.

A contact or gate strap that escapes from its row to a wire on a track two
metals or more above its own metal stands on one stacked via there. Where
another net's wire on the contact's metal stands on a track written between the
row and that track, the lowering may instead lift the stack's lower via toward
the contact and step on the metal above it, down or up, over that wire to the
upper via on the track, or step along the track, whichever its objective ranks
first; the join's `cuts` and `no_end_pads` name both vias. Tracks on different
metals keep their written order only where they share a metal (see
[What the order binds](#what-the-order-binds)), so a `top_to_bottom` holds that
wire between where it must stand there. A join on a net stated
resistance-critical, a source or drain contact of a row whose transistor on its
net is in a matched group, or a wire with no run span beyond that one join,
keeps its stacked via, as do joins that a symmetry statement maps onto a join
that can't step alike.

A join lands on its contact, terminal or pin by one via, or one stack of vias at
one place (but for such a step), whose `cuts` is its room; two joins of
different things on one terminal land by a via each, as a passive row's terminal
that a strap to a terminal above and a strap to a column both take. So one join
can't land at two places on its terminal, as the voltage divider's heads land
once with two cuts' room where its pictures landed twice, and a second landing
waits for a terminal whose one landing fails the electromigration test, as none
does (the resistor preamp's README, "Electromigration"); nor can a join step
otherwise, a via at one height and the next layer's via higher up its column. A
script writes either with a `via` for each landing or step, and a `segment`
between the steps ([procedural_layouts.md](procedural_layouts.md#the-routing)).

Which rows a wire may name: a track in a row's `above` names that row, and may
name the nearest row above it too; a track in a row's `below` names that row,
and may name the nearest row below it too. A track in `rows` names the nearest
row above it or the nearest row below it, or both, or none (a track of a
crossing joins columns only). Other tracks may lie between the wire and the row,
any number of them, never another row or a rail. A row of cells is a row here,
its own tracks in its `above` and `below` (see [Rows of cells](#rows-of-cells)).
A wire may also list a terminal of a passive row of the neighbouring frame.

`contact_set(of, net)` names a net's contacts in a row, a half or a passive row,
as `contacts` does those of its route's net, where `centred_on`, `about` and
`left_to_right` name contacts that joins take elsewhere, and `inner(set, n)` and
`outer(set, n)` a part of a half's (see [Halves](#halves)). It is a reference,
not a join: it stands outside any route, so it names its net, takes no `cuts`,
and joins nothing.

#### Where the joins stand

A row has placed its contacts already. A column that joins the same wire still
needs a place across, and the wire's list takes it in one of three forms, which
differ in where the column `x` may stand:

```
                                C     C     C
contacts(r), x            =========================   anywhere
among(contacts(r), x)           =============         from the first contact to the last
in_order(contacts(r), x)                     ======   right of all of them
in_order(x, contacts(r))  ======                      left of all of them
```

The wire runs as far as it must to reach the contacts and `x`.

**A plain list isn't ordered.** It looks as if it were, since the lists
`columns` and `rows` are, but `wire(net("t"), x, contacts(r))` and
`wire(net("t"), contacts(r), x)` are one wire, which the formatter writes the
second way. Only `in_order` makes a list of joins an ordered one.

**`among` includes the outermost contacts.** `x` may stand on the first contact
or on the last, not only between them.

What each form says:

- **A plain list** says what is connected. Of where its columns stand it says
  nothing, and `columns` and `frames` say what they do for the whole diagram:

  - Where `columns` writes the column outside the ends of a row of its frame, it
    stands on that side of the row's contacts and gate vias, whether or not it
    reaches the row. The column's `unordered` names a row whose side isn't meant
    (see [Row ends](#row-ends)).
  - Against a row of another frame it stands on the side where `frames` puts its
    own. A column that `centred_on` or an `among` stands on contacts of that
    frame is held on neither side of them, nor is one that a symmetry statement
    pairs with such a column or with a column of another frame.
  - The columns of one wire stand in the order of `columns`, so a column written
    there before one that stands left of some contacts is left of them too. The
    order holds across frames too, but not for a column that something stands on
    contacts of the other frame. Two that share no layer but the wire's, as one
    comes from above it and the other from below it, stand that layer's space
    apart.

  Every other side is open: the lowering puts the column within the contacts,
  left of them or right of them, by the objective that it chooses everything
  else by. It doesn't know what a block's specs are sensitive to, so where a
  side or a place within the contacts matters to one, the wire says so.

- **`among(...)`** holds at least one `contacts` or `gate` join and at least one
  column. Each of its columns stands at or between the leftmost and the
  rightmost contact or gate via in it, and may stand on any of them. In an
  `among` with one gate via and nothing else, the column stands on that via: the
  wire there has no length, it is a via under the column. In one with a set that
  has a single contact, it stands on that contact in the same way.

- **`in_order(...)`** holds two items or more, each a join or an `among`, with
  at least one `contacts` or `gate` join and one column among them. A column
  stands right of every contact and gate via in the items before its own, and
  left of every one in the items after: beside them, on none of them. It says
  nothing within an item, and nothing of two sets of contacts, which the rows
  have placed.

- **Together:** an `among` may stand in an `in_order`, more than one too, and a
  wire may list groups beside plain joins. Nothing else nests. A group says
  nothing of the contacts outside it, and a column in one takes no side of its
  own of those from `columns` on this wire, only what its order against the
  wire's other columns gives it. A plain column takes its side of the contacts
  in a group as if they were listed plainly. As `columns` orders them all, the
  places that a wire says can contradict each other: a column that stands right
  of some contacts and a later one that stands left of them or among them are
  refused, naming both, and so are one that stands among them and a later one
  that stands left of them.

| Written | Says |
| -- | -- |
| `wire(net("x"), contacts(load), x)` | The wire joins the row's `x` contacts and the column `x`, wherever `columns` leaves it. |
| `wire(net("tail"), among(contacts(tail), a, b))` | `a` and `b` land within the row's `tail` contacts: on the first, on the last, or anywhere between. |
| `wire(net("f1"), among(contacts(left(quad)), c))` | `c` lands within the `f1` contacts of the row's left half, however many they are. |
| `wire(net("t"), among(contacts(pair), contacts(tail), c))` | `c` lands within the `t` contacts of the two rows taken together. |
| `wire(net("inp"), among(gate(left(pair)), inp_left))` | Where the left half has one `inp` strap: one via on it, under the column. |
| `wire(net("inp"), in_order(inp_left, gate(pair)))` | The vias on the gate straps stand right of the column; the wire runs from the column to them. |
| `wire(net("ibias"), in_order(among(gate(tail), ibias), ibias_link))` | `ibias` stands at or between the first and the last gate via; `ibias_link` right of all of them. |

A column whose side of some contacts is open lands on the wire by a via, as one
in an `among` does, so it is on another layer than the wire, and nothing else
joins it at that height. A column whose `centred_on` names contacts that the
wire takes stands on them, so the wire writes it in an `among` with them.

The rows place the contacts and gate vias, so a wire can ask for an order that
they don't give. A column in an `among` lands only on or between those of its
contacts and gate vias that the rows place right of everything that the column
stands right of and left of everything that it stands left of. Where the rows
place none there, or place a contact or gate via that a column stands left of at
or left of one that it stands right of, the diagram is refused at the later of
the two joins, naming the column. A join in an `among` pairs only with a facing
join in the same `among`, never with one outside it, and does not pair across an
outside join standing between them; where it shares the via of one that faces
it, that via is one place, so a column in an `among` with one of them can't
stand on it where the column stands left or right of the other. A contact on the
frame's axis is in both halves (see [Halves](#halves)), so it stands where each
half's join puts it.

A wire lists only columns of its own net, and places only the columns that it
lists. A column of its net that it does not list is not placed against its
contacts and gate vias: the lowering puts it wherever the other rules allow. A
column of another net that passes the wire's track on the wire's own layer can't
cross the wire, and passes beyond one of its ends: where that end is a column,
`columns` orders the two (see [What the order binds](#what-the-order-binds));
where it is a contact, a gate via or a column whose side is open, the lowering
chooses the side, and `left_to_right` states it where the design needs one. A
column on another layer is held against none of the wire's contacts and gate
vias.

What a wire says must agree with `columns`, with `centred_on`, and with the
other wires that list the column. Against a band's ends:

- a column that an `in_order` lists after the band's contacts or gate straps
  stands right of its `left_end`, and one listed before them left of its
  `right_end`;
- a column in an `among` with them stands within the ends of their bands taken
  together, so a column written after `right_end(r)` can't stand in an `among`
  with contacts of `r` alone;
- in a strap between things side by side, whose rail stands first or last, the
  columns stand beyond that end of the rail.

#### Two pins too near for a column each

Two pins of a placed child stand where the child put them. Where they are too
near across for a column on each, the drawing is refused, and says how far apart
the pins let the columns stand and what the columns need, with their vias on the
pins. Moving the pins in the child, or reordering the tracks that the columns go
to so that neither column passes the other pin, is often the better fix. Where
the distance is the room of a via's end pad, the message says so, and a
`no_end_pads` statement, with its reason, releases it (see
[Other statements](#other-statements)). Where none of these suits, write one
column beside its pin rather than on it, and its wire steps across to it:

| Written | Says |
| -- | -- |
| `wire(net("d"), among(contacts(y), d_col), layer = "m4")` | `d_col` stands on `y`'s pin of `d`. |
| `wire(net("d"), in_order(d_col, contacts(y)), layer = "m4")` | `d_col` stands left of the pin, as far as the lowering needs. |
| `wire(net("d"), contacts(y), d_col, layer = "m4")` | The lowering finds `d_col` its place: on the pin, or on either side of it. |

The step keeps the columns apart and leaves the via on the pin where it is, so
it helps only where that via clears the other column.

### Columns

The list `columns` is read left to right.

```
column(
    net: Net,
    *,
    centred_on: ContactSet? = None,
    layer: F<Layer>? = "m3",
    min_width: F<Int>? = None,      # None: the layer's least
    unordered: [Ref<Band>] = [],
    to: F<VEdges>? = None,
) -> Column

left_end(*bands: Ref<Band>, why: Text? = None, when: Cond? = None) -> LeftEnd
right_end(*bands: Ref<Band>, why: Text? = None, when: Cond? = None) -> RightEnd
```

A column is one vertical wire. It runs from the highest thing that joins it to
the lowest, and on to an edge if `to` says so. Things that list a column: wires,
rails and straps of its net, of any frame, and the layout's straps. A column
that only wires of one track join has no height: it is the via between their
layers where a run changes layer.

A column that nothing lists is drawn only from one edge to the other, both in
`to`, and only as its net's exported port in `interface(exports = [...])`: a net
that the cell passes through, which a parent joins at its edges.
`expose(port("clk"), col)` is the usual spelling; `edge_part(col, "top")` or
`edge_part(col, "bottom")` names the same piece. Its metal reaches no terminal,
and the pin is what puts it on its net, so its net leaves the cell: a port of
the block, or in a subcell a net that crosses its cut. Without a pin it would be
floating metal, and the front end refuses it at its place: list it in a wire,
rail or strap that joins it, export it where its net leaves the cell, or drop
it. `centred_on` doesn't join a column, as it only places it, and a `centred_on`
that a `when` leaves unplaced is refused beside it.

A column passes over every wire and rail between its top and its bottom that
does not join it. Where such a wire or rail is on the column's own net, the
front end lists the place and does not refuse it. Passing one's own net without
a via is said only by not listing the column.

`centred_on = contact_set(row, net)` says the column stands on the net's middle
contact in that row, or between the middle two where their number is even. A
half may stand for the row, and the contacts are then the half's. A part of a
half's may stand for them too (see [Halves](#halves)), and the column then
stands on the part's middle contact, or between its middle two:
`centred_on = outer(contact_set(left(pair), net("M1.d")))` stands it on the left
half's outermost `M1.d` contact, and
`centred_on = inner(contact_set(left(quad1), net("f1")), 2)` between the two
nearest the axis. On a row of schematic instances or a passive row,
`centred_on = contact_set(row, net, only = [...])` or `without = [...]` stands
the column on the middle of the selected pins, or between the middle two.
`centred_on` only places the column: what joins it there is still written, as a
wire, a rail or a strap that lists it, and a wire that lists both the column and
those contacts writes the column in an `among` with joins that take every
contact that `centred_on` names: the whole set, `contacts(left(pair))`, whatever
part or narrowed set `centred_on` names, or, where the wire joins the set in
parts (see [Joins on parts](#joins-on-parts)) or split `only`/`without` joins,
the joins that hold them. A contact on the axis that a wire takes once, in both
halves' joins, is each half's. `centred_on` is written only where an `among`
can't say it: where the wire takes all the net's contacts as one `contacts(row)`
and the column stands on one of them, or between two next to each other. Where
the column is in an `among` with that one contact alone, the `among` says it and
`centred_on` is not written. A gate strap has no `centred_on`: a column stands
on a gate via by being in an `among` with it, so a column landed between two
gate straps' vias stands where the lowering puts it, as the StrongARM's clock
between its mirrored gates, which its `mirror_x` holds on the axis. A script
lands it there, `via(name, bottom =, top =, on = (first, second))`
([procedural_layouts.md](procedural_layouts.md#the-routing)). A column without
`centred_on` stands where the lowering puts it, within what the wires that list
it say.

Two columns may stand at one place if their heights do not overlap; they are
written next to each other, the upper one first.

`min_width` is the column's minimum width in nm, the layer's least without it;
the front end refuses one under the layer's least width, one that isn't a
multiple of twice the PDK's grid (a wire centred on its points is drawn an even
number of grid steps wide, so the drawing would widen it past the room that the
lowering keeps for its end pads), and two columns that a symmetry statement
pairs that are lowered at different widths, each its `min_width`, else that of a
`min_width` statement that sizes its net on its layer, else its layer's least.
The lowering draws the column's segments at that width; G13's finishing may
still widen any line narrower than the PDK's relaxed line width up to that
figure where the finished cell has room (for example, gf180mcuD widens m3 below
310 nm up to 310 nm) unless `no_widening(..., why = ...)` opts it out.

A pin column that a parent lands on is the greater of its layer's least width
and the widest pad, measured across the pin, of a via that lands on it: the cut
and the enclosure on its two sides, its end enclosure along the pin. The
lowering holds a parent's pad within the pin. The buffer lands on the inverter's
m3 pins from m4, by via3, whose pad on m3 is 320 nm across on sky130A, and a
via2 from below is 330 nm there, where m3's least width is 300 nm; on gf180mcuD
both pads are 280 nm across, m3's least, and fit exactly. So the inverter writes
`min_width = {"gf180mcuD": None, "sky130A": 330}[pdk()]`. Its length the column
doesn't write: the lowering holds each exported pin piece that is a pad wide a
pad long, including an `edge_part(col, "bottom")` piece from the column's edge
to its nearest join, moving the join or the cell's edge as far as it lacks
([the lowering](lowering.md#the-graphs-things)).

The `min_width` statement sets the minimum width of a net's metal on a layer,
its columns' too, and lets the lowering stand its vias in arrays; a column's
`min_width` sizes that column alone, and leaves the vias' cuts as they are.
Where both size a column, they agree: the lowering refuses a segment whose own
`min_width` differs from its net's.

#### Row ends

`left_end` and `right_end` are the left or right ends of the named bands. Every
band is named in exactly one `left_end` and one `right_end` of its frame that
exist in a variant. The names in one entry are in the order of `rows`; the entry
does not order those ends against each other. Two entries of one kind are never
neighbours (they would say no more than one).

An end takes `when`, as a column does, so that where a band's end stands among
the columns may differ by variant: a band named in two `left_end` entries, each
under its own `when`, of which one exists in each variant, has its left end at
that one's place there, and the other takes no part in that variant's order, as
a column that doesn't exist takes none. A band whose ends are written once per
PDK is so one diagram of both:

```python
gf180 = pdk() == "gf180mcuD"
...
            columns = [
                left_end(top, pair, bottom, when = gf180),
                a := column(net("outn"), to = "top"),
                left_end(top, pair, bottom, when = not gf180),
                right_end(top, pair, bottom),
            ],
```

`a` stands within the pair on gf180mcuD and left of it on sky130A. In each
variant, the ends that exist are judged as if the others weren't written: a band
that exists is named in exactly one of each kind, which refuses two that both
exist and a band whose every end of a kind the variant drops, as nothing would
place its end there; two entries of a kind are neighbours where no column or
entry of the other kind that exists stands between them; and a column's
`unordered` frees it against whichever of the band's ends exist.

A column written after `left_end(r)` and before `right_end(r)` that reaches the
height of `r` stands within `r`'s width: its centre line stands within it, and
its wire may stand past the end by up to half its width. One written before the
`left_end` or after the `right_end` stands outside.

A column's `unordered` names bands against which `columns` orders it on neither
side: it stands left of the band, over its end, within it or right of it, as its
joins, its other orders and the lowering put it. It frees the column against
both of the band's ends, and nothing else: the column keeps its place in the
list against the other columns and the other bands' ends. On a wire that lists
the column and the band's contacts plainly it leaves the column's side of them
open (see [Where the joins stand](#where-the-joins-stand)). Where the text is
judged against `columns`, an `in_order` and an `among` and the stretch that a
wire or a strap certainly runs (see
[Each variant checks](#each-variant-checks)), its place and that band's ends are
ordered only through what the order binds (see
[What the order binds](#what-the-order-binds)). So in an `among` with the band's
contacts or gate straps it needn't be written within the band's ends. And it
keeps its lane among the band's columns too, in the list's order: `columns`
orders it against each column whose metal overlaps its own in height, those that
pass the band and those within it, as before, so that a column within one band
and beside a narrower one keeps its neighbours on both sides at every size.

| Written | Says |
| -- | -- |
| `c := column(net("clk"), unordered = [input])` | `c` passes `input` where its gate via stands, on either side of the row's end or on it. |
| `vdd_left := column(net("vdd"), unordered = [tail])`, before `left_end(load)` | Outside `load`, at any sizes; against `tail`, wherever the input's dummy gate puts it. |

A band's end that `columns` binds a column against follows from the rows'
widths, which the parameters change, so a side that the design doesn't need is
true at the block's own sizes and false at others, where the expansion refuses a
column written between two ends that the rows place the other way. `unordered`
says that the side isn't meant. It names bands of the column's frame whose
height it reaches, whether it passes them or stands among their contacts or gate
straps: a row of transistors, a passive row, a row of cells (see
[Rows of cells](#rows-of-cells)), or a rail that it doesn't join. It also names
a row that the column doesn't reach, where a wire lists the column and the row's
contacts or gate straps plainly, as `columns` gives the column its side of them
there. It names no rail that it lands on, or that a strap joins to it: its side
of that rail's end is how the two join, by a landing within the rail's ends or
by the rail's metal taken on beyond one, which `columns` says.

**A rule of thumb for a size that sweeps:** write a column within the ends of
the rows whose contacts or gate straps it lands among, outside the rows that it
must stay off, as a `keep_clear`'s, and unordered against the rest. A column
whose joins give it one place, a `centred_on`, or an `among` with one gate via
or one contact, stands there whatever is unordered. One whose joins give it a
range stands, once unordered, where the lowering's objective puts it, and where
the objective is indifferent, where a tie does: give it a `centred_on` or keep
the order that held it, and say in the merge request which columns moved.

#### What the order binds

An order that the lowering keeps narrows what it may choose, and is never what
keeps the layout legal: the lowering keeps every two things apart that the PDK's
rules require apart, whatever relation it chooses between them, with no order
written. So the orders below are what a diagram means, and a diagram with fewer
of them is still drawn correctly.

Left to right, the lowering keeps the written order between

- two columns whose metal on one layer overlaps in height. A column has metal on
  its own layer along its run and, at each landing, on every layer from the
  thing it lands on up to its own. Where two columns meet only at pins of one
  row of cells, whether they overlap in height is judged by those pins' placed
  vertical ranges (extended upward or downward along each column's run), so
  columns landing on top and bottom pins at disjoint heights are not ordered
  apart;
- the columns that one wire or one strap lists, of two frames too, as
  [Where the joins stand](#where-the-joins-stand) says, but two that stand on a
  cell's pins on their own layer, which are judged as above;
- a column and the end of a band that it passes or joins, but a band that its
  `unordered` names (see [Row ends](#row-ends));
- across two neighbouring frames, each outer column — a column written after the
  left frame's last `right_end` or before the right frame's first `left_end`
  that is not anchored into a band on the other side by `centred_on` or by an
  `among` with its contacts (or coupled to such a column, or across frames, by
  symmetry) — against every band of the neighbouring frame (except a rail or
  passive body rail taken on to the column beyond its end), and each such
  right-outer column of the left frame against each such left-outer column of
  the right frame that shares its own run metal layer, on that layer (skipping
  pairs already joined on it).

A column declared in one frame that has landings in another frame (whether all
of its landings lie in other frames or it spans both its own frame and another)
has heights outside its frame's lines, so its own layer spans its frame against
its frame's bands and other columns wherever authored vertical relations
(`top_to_bottom` and horizontal run membership) do not separate them — except
two columns whose landings all lie in one shared other frame, which compare by
their heights and landings in that frame.

Between anything else the order says only how a view draws them. Against
contacts and gate vias a column is placed only by `centred_on`, by the wires and
straps that list it, and by `left_to_right` against a set of contacts or a part
of one (see [Stating a choice](#stating-a-choice)). The lowering keeps what a
wire or strap says of every column that it lists, and the side that it gives a
plainly listed one by `columns`.

Top to bottom, the lowering keeps the written order between

- every two tracks of a frame, on each layer where both have wires, whether or
  not their wires pass each other: a frame's lines, `rows` with each row's
  `above` and `below` in place, give its tracks' order, strictly;
- a track and every band, a track in a row's `above` or `below` among them, or a
  row of cells', which may lie over its own row but stands between the bands
  beyond it, on each side, but a row of cells' own track and the row of cells
  beyond its row whose pins it lands on, on its own layer, as on its own row
  (see [Rows of cells](#rows-of-cells)), though it keeps its order against the
  straps on that row's line;
- a track and a strap between things side by side on a band's line, which stands
  at the band's height (see [Straps](#straps)), as the track and the band;
- a row of capacitor units and the via at each of its feet's stubs, which a wire
  of a track in its channel takes (see [Passive rows](#passive-rows)): the via
  below the row's bound where its legs leave down and above it where they leave
  up, the two next to each other in an order of their own, on every layer with
  the via's pads. The track's order against the row, by its first piece without
  its pads, holds nothing of where a via's pad stands, which the plates' space
  must keep from its own plate, so each foot's via has this order beside it, as
  a script states one of each piece that ends at a foot's via; it holds a via on
  a track farther out in the channel too. So has, against each row whose feet
  the wire takes, every other via on that wire whose stack takes the plates'
  metal, on that metal alone: a column's where it joins the wire, as an `m3`
  column's does on SKY130, and the other row's foot's where the wire takes two
  rows' feet staggered. A via whose stack doesn't reach the plates' metal, as an
  `m5` column's on SKY130, takes none, so that a pinned channel keeps room for
  one of two cuts one over the other.

Two tracks never stand the other way round, nor side by side: runs that are to
share a place in the order are one track, and two tracks that a better layout
would reverse are written the other way round. Two tracks whose wires don't
overlap in x are ordered too, so two tracks that land on a cell's pins nearer
each other in y than the tracks' pitch can't both stand over it, as Ledare's
fixture `quartered` stands each of its quarter-turned cells in a row of its own;
a script orders only what it states, `top_to_bottom(a, b)`
([procedural_layouts.md](procedural_layouts.md#the-routing)). Where the lowering
needs an order that nothing here binds (two things at other places that would
else come too close), it chooses one by its objective and prefers none. A track
is a place in the order, not a height: runs at one height may be written as two
tracks where one may lie over a row and the other may not, and runs are written
as one track where they are to share a place in the order.

A column that passes a wire or strap of its own layer without joining it passes
beyond one of that wire's ends. `columns` says which where the column stands
outside the rows that the wire joins (by `left_end` and `right_end`), and isn't
unordered against them, or where the wire's end on that side is a column. Where
that end is a contact or a gate via within a row, nothing written binds the
side: the lowering chooses it, and `left_to_right` states it.

Once a column is unordered against a band, the order among a frame's places, its
columns' and its bands' ends, is partial, and the front end's judgements of the
text read it so: a wire's or a strap's `in_order` and `among`, a `keep_clear`'s
wires and straps and the track edits. A place is involved where it is a column
unordered against a band, or an end of a band that a column is unordered
against. A comparison with an involved place at either end reads only what the
order binds, as above, and what follows from it through other places: each two
columns' order where their metal overlaps in height, each column's side of each
band that it reaches and isn't unordered against, and each band's left end
before its right, never a place in the list. Two uninvolved places are compared
by their places in the list, as in a diagram without `unordered`. So a column
that doesn't reach a band that some column is unordered against stands on no
side of that band for these judgements, which are of two kinds:

- **A conflict check** refuses what can't hold, only where every placement that
  the order allows breaks it, and accepts where the order is unknown, as the
  lowering and `finish` hold the rest: a wire's or a strap's `in_order` and
  `among`, two rails' ends against a strap's order, and the track edits' merges.
- **A safety check** refuses what might break what nothing later holds, unless
  the order proves it safe, and says what would prove it: `keep_clear`, whose
  rows the lowering doesn't keep other nets out of. Where a place that it
  compares is involved, it accepts a column of another net, or a wire or a strap
  of another net on the cleared rows' lines, only where what the order binds
  proves it disjoint from each cleared row: its rightmost possible extent left
  of the row's left end, or its leftmost right of its right end, each link of
  the proof a bound relation, two columns related only where their metal
  overlaps in height. So it refuses a partial overlap, and a band whose end one
  entry names with the row's. A wire's free end counts with its joins: a
  symmetry statement holds it at its transform of the end's image, a column (see
  [Symmetry](#symmetry)), so it is proven clear of a row only where that maps
  the row onto itself: under `mirror_y`, which keeps x, where the image column
  is proven outside the row on the side of the wire's joins; under `mirror_x`,
  or a `half_turn` about the frame's axis that pairs the row with itself, where
  it is proven outside the row on the opposite side. A `half_turn` about two
  sets, or one that pairs the row with another, and an image that is another
  free end prove nothing. One statement that proves it is enough, as the
  lowering holds every statement's images at once; where none does, it is
  refused. To prove it, write the column's side of the row, run it across the
  row so that `columns` orders it there, or don't free the column that leaves
  the order unknown. Where nothing that it compares is involved, a column or a
  wire takes the same proof, as its place in the list proves nothing of where it
  stands unless `columns` binds it against the row: run the column across the
  row, and the columns that the wire joins. A wire with a free end has its joins
  and its free ends proven on one side of the row together, the free end where
  its images put it: run its image column across the row too.

Where the design needs one of the orders that nothing here binds, a statement
holds it: a `left_to_right` or a `top_to_bottom` (see
[Stating a choice](#stating-a-choice)).

### Straps

```
strap(
    net: Net,
    *joins: Ref<Column | Rail> | Via | contacts(...) | gate(...) | Among | InOrder,
    layer: F<Layer>? = "m1",
    cuts: F<Cuts>? = None,
    min_width: F<Int>? = None,      # None: its net's on its layer
) -> Strap

via(rail: Ref<Rail>, *, cuts: F<Cuts>? = None)   # in a strap's joins
```

A strap is straight wire that takes no track. It joins things that stand in one
line: one above the other, or side by side at one height. A strap between things
one above the other is one piece for each contact and the thing facing it. A
strap between things side by side is one piece from its leftmost join to its
rightmost, through everything that it lists; so a rail joined to a column beyond
each of its ends by two short pieces is two straps.

| Written | Is |
| -- | -- |
| `strap(net("x"), contacts(load), gate(load))` | Each `x` contact of the row joined to the gate strap beside it (a diode connection). |
| `strap(net("vss"), contacts(r5), contacts(r4))` | Each `vss` contact of `r5` joined to the one of `r4` facing it. |
| `strap(net("vss"), ground, ground2, layer = "m2")` | Two rails at one height joined end to end. This holds the two rails at one height. |
| `strap(net("vss"), tap3, s, v, layer = "m2")` | The rail's end joined to columns beyond it, at the rail's height. |
| `strap(net("n"), contacts(cc), contacts(rz), layer = "m5")` | Two terminals, one above the other. |
| `strap(net("vin"), contacts(chain), vin, layer = "m3")` | A terminal joined to a column beside the row, at the terminal's height. |
| `strap(net("top1"), contacts(chain))` | The net's terminals in the row, side by side at one height, joined. |

A strap between things one above the other is a plain list of contacts and gate
straps alone, and the rows say which is above. The formatter writes the upper
one first; where a row's label has [alternatives](#binding), the text does, and
a strap whose rows stand the other way round in some variants is two, each under
its `when`. A strap between things side by side takes the same three forms as a
wire (see [Where the joins stand](#where-the-joins-stand)), but for free ends:
`strap(net("mid"), among(contacts(chain), c), layer = "m3")` has `c` within the
net's terminals, and `strap(net("mid"), contacts(chain), c, layer = "m3")` has
it wherever `columns` leaves it. Of two columns in its `among` that stand on one
pin of a row of cells, the strap's piece takes the one that `columns` writes
first, wherever the set stands among them, and the other is joined by its own
run alone: one with no run, as `up` in `among(contacts(strips), down, up)`, is
joined to nothing, which the expansion doesn't refuse. Write that column first
in `columns`, or give each column a strap of its own, as Ledare's expansion
fixture `cells_order_pin_shared_reversed.stk` does; a script joins each by a
`segment` of its own. A rail in such a strap stands where its ends stand;
columns and other rails are written on the side of it where `columns` puts them.
The strap lands on the rail's end on that side, and nothing else is written for
that landing: its via stands flush with that end, as the rows place the rail,
also where the rail's metal 1 runs on beyond it to a column. So a rail is
written first or last among a strap's own joins, never in an `among` or an
`in_order`, with the strap's other joins on one side of it, which is all that
its place in the list says; one with joins on both sides, or with none, has no
such end, and a strap is written for each side. One end of a rail takes one
strap: a second would put its via where the first's stands, so the joins of both
are listed in one strap.

A rail whose metal 1 runs on beyond the end where a strap lands runs under the
strap, toward its other joins. A column that the rail is taken on to there and
that the strap doesn't list, standing between the landing and the strap's next
join, is of the strap's net and on its line, so the lowering joins it either
way: on the rail's metal taken on, as the text writes it, or on the strap's run,
which then passes through the column's join, by a via where the column's layer
isn't the strap's, with the rail taken on no farther. It chooses with the rest
of the layout: a strap on m2 between two frames whose middle rail is taken on to
columns on m2 in the gap joins them on the strap, as the rail's metal under the
strap would meet it unjoined, and a column on m2 under a strap on m3 between two
frames 10 µm apart may land on either. The columns beyond one end all join one
way, and so do those beyond both ends of one piece of a strap between two rails
taken on toward each other, with no join of the strap between them: each on its
own rail's metal, or all on the strap. A `cuts` or `no_end_pads(at = ...)` that
names such a column's join on the rail names its via either way, so a column on
the strap's own layer, which has no via there, then stays on the rail's metal.
Where such a column stands beyond the strap's next join, or the strap lists it
too, or the rail runs on to the cell's edge at that end, the rail's metal is
taken on as written. So it is at an end whose columns don't all stand on the
strap's layer, all below it or all above it; the other end keeps its own choice.
Two ends whose landings face each other across one piece of the strap, with no
join of the strap between them, choose together, so both keep the rail's metal
as written where one end's columns stand on another side of the strap's layer
than the other's, as an m2 column at one end and an m4 column at the other under
a strap on m3, or where the two ends' columns interleave along the strap. With a
join of the strap between the two rails, each end chooses on its own. In each of
these cases, where the lowering can't keep the rail's metal apart from the
strap's, its failure says so: list the column in the strap rather than the rail,
as `strap(net("vss"), ground_b, vss_ol, ground_o, layer = "m2")` with
`ground_o := rail(net("vss"), ...)` listing no `vss_ol`, or take the rail on to
no column beyond that end.

A strap's `min_width` sets the minimum width of its pieces in nm, as a column's
`min_width` sizes its segments, apart from its net's other wires on the layer: a
supply strap wider than the net's tracks, which a `min_width` statement would
widen too. Without it, the strap takes its net's `min_width` on its layer, or
the layer's least where no `min_width` statement sizes the net there. The front
end refuses one of 0 nm or less, one under the least width of the layer that its
pieces stand on, one that isn't a multiple of twice the PDK's grid, as a
column's, and one unlike a `min_width` statement that sizes its net on that
layer, as the lowering holds a segment's own `min_width` to its net's. A strap's
pieces all stand on its layer, so the width has one meaning; a diode's stand on
m1 on its row's contacts and gate straps, whose windows hold no wider metal, and
a diode takes no `min_width`. Two straps that a symmetry statement pairs, whose
points are each other's images, are as wide as each other, each its `min_width`,
else its net's on its layer, else the layer's least, as two paired columns are.
A strap that is a pin is a pin as wide as its pieces; one on a terminal alone,
whose pin is the terminal's own metal, draws no piece and takes no `min_width`.
A piece that continues a cell's rail pin is as wide as the rail, and a
`min_width` on a strap with one is refused. Where a piece stands on a terminal's
own metal, the lowering holds it within the terminal's window, as any wire's.

A port in `interface(exports = [...])` makes a labelled strap, or a piece of it,
a pin of its net, as it does a wire (see [Edges and pins](#edges-and-pins)):
`expose(port("out"), s)` the whole strap, each straight run of a strap side by
side and each piece of a strap one above the other or of a diode, or
`between_joins(s, a, b)` for its piece between two distinct joins of its own:
columns, or a contact and the one that it faces or its gate strap, selected by
their rows, as `between_joins(bridge, gate(left(bias)), contacts(left(bias)))`.
The two must select one piece or path, or it is refused. Its ends are the
symmetry statements' pin ends, as a wire's are. A strap runs on to no edge, so
it takes no edge in `edge_part(...)` or `run_at_end(...)`.

A strap whose one join is one terminal alone,
`s := strap(net("y"), contacts(rz))` exported by `expose(port("y"), s)` in
`interface(...)`, draws nothing but its pin, which is the terminal's own metal:
no via, segment or pad. It is allowed only where that metal holds the pad of a
via from the metal above, by the PDK's cut and enclosures, as every resistor's
terminals and a MIM capacitor's top terminal do; it is refused where the metal
holds none, as a transistor's contact or gate strap window, or sky130A's MIM
bottom terminal, a strip of m4 narrower than a via4's pad: a strap on a layer
above it to a column, or a pin column, is the pin. Its `layer` is the
terminal's, which is left out or written as that metal; another is refused. On a
cell's pin it is refused too, as it would draw nothing of the block's own: use
`forward(...)` in `interface(...)` to forward a child's pin. Without an
interface export, a strap on one terminal alone draws nothing beyond it and is
refused, as a wire that takes one terminal alone is. This is how a subcell's pin
is often written, a device's terminal that its block joins (see
[Subcells](#subcells)).

`via(rail, cuts = )` among a strap's joins is that landing, written so where it
says something of its own via, the room for its cuts, as `via(column, cuts = )`
is a join with a column (see [Stating a choice](#stating-a-choice)): the voltage
divider's vss strap lands on its row's body with two cuts side by side on
gf180mcuD, `via(body, cuts = "two_x" if gf180 else None)`. Without `cuts` it is
written as the rail's bare name, and reads as it. It takes a label where
`no_end_pads`' `at` names its via (see [Other statements](#other-statements)),
and `left_to_right` and `top_to_bottom` name no landing, which its end holds
already.

### Edges and pins

`to` runs a thing on to the cell's edge: `"top"`, `"bottom"` or both on a
column; `"left"`, `"right"` or both on a rail or a wire.

Exported ports are declared in `layout(interface = interface(exports = [...]))`
rather than by inline keywords on conductors. Each entry in `exports` is one of:

- `expose(port("a"), access)` or `expose(port("a"), pins = {...})` — gives a
  port its metal, as one unnamed pin or a dict of named pins. The schematic
  declares the port; this entry says where a parent joins it. A subcell has no
  schematic and so no ports: it names the net that leaves it instead,
  `expose(net("tail"), access)`, whether or not the net is also a port of the
  block.
- `forward(port("inst.port"))` or `forward_group(part("inst"), "group")` —
  forwards an entire child port (preserving its pins and requirements) or every
  port of a child's schematic port group directly as entries in `exports` (not
  nested inside `expose(...)`).

Access expressions written inside `expose(port("a"), ...)` or
`expose(port("a"), pins = {...})`:

| Access expression | The exported pin is |
| -- | -- |
| `col`, `wire_lbl`, `rail_lbl`, or `strap_lbl` | The whole column, wire, rail or strap; of a strap on one terminal alone that holds a via's pad, the terminal's own metal. |
| `edge_part(thing, "top")` (or `"bottom"`, `"left"`, `"right"`) | The single piece from that edge to the nearest thing joined to it. Needs the same edge in `to`. |
| `run_at_end(thing, "top")` (or `"bottom"`, `"left"`, `"right"`) | The entire straight run touching that edge (for example, one side of a split or continued rail). Needs the same edge in `to`. |
| `between_joins(thing, a, b)` | The piece between two things joined to it: two tracks or rails for a column (a rail counts as joined when a strap joins it to the column); two columns beyond one end of a rail; two joins for a wire or a strap, each a column, a join's label, or the join selected by its row, as `gate(nmos)` in `between_joins(w_input, a_pin, gate(nmos))`, which takes the run's net and no `cuts`, `head_cuts` or `continues`. On a diode strap, the path from a contact to a gate strap. Where a wire's or a strap's columns stand in an `among`, or their side is open, which leaves where they stand to the lowering, the pin is the run from the first of the vias or the free ends that they land between to the last, one rectangle: it may reach beyond `a` and `b`, and a parent lands on it wherever its pad fits and the clearance allows. |
| `pin(port("inst.port"))`, `pin(port("inst.port"), key = "key")`, or `contact_set(...)` | A single pin copied from a placed child cell or private subcell. `key` is the name that the child's author gave a pin, and is left out where the port has one unnamed pin (`contact_set(...)` in port access must match exactly one pin). |
| `union(a, b, ...)` | One public pin combining multiple exported conductor pieces or child pins on the same layer. |

A wire or a column that ends at its pin alone, joined at one end and running to
no edge, can't be written: a wire's `free_end` needs an image (see
[Free ends](#free-ends)), and a column that one line joins has no height. A
script ends its `segment` at a `junction` and returns it in `interface(...)`
([procedural_layouts.md](procedural_layouts.md#the-routing)).

Exporting a rail with both edges in its `to` (e.g. `expose(port("vdd"), vdd)`)
makes one pin from the cell's left edge to its right, at the rail's height and
as wide as it is across: its metal taken on beyond each end and the rail
between. A parent's rows read such a pin as a continuable rail when the child
interface publishes `continuable(port("vdd"))` in `guarantees` (see
[Rows of cells](#rows-of-cells)), as the StrongARM's supplies are. With one edge
in its `to`, its pin is its metal from its end to that edge; with none, the rail
itself.

### What a layout offers and asks

Beside `exports`, `interface(...)` takes what a parent may align to, what it may
rely on and what it must do.

| Entry | Says |
| -- | -- |
| `landmarks = {"signal": midline(col)}` | A line that a parent may align to, by its name: `axis(mirror)`, `midline(a)`, `midline(a, b)`, `landmark("name")` of this layout, or `landmark_of(part("XC"), "name")` of a placed child. A row of one cell stands for its child too, by its label, as in `landmark_of(comparator, "signal")`, which is how a subcell's is named. |
| `abut("left", "right")` in `guarantees` | Those edges may stand against a neighbour's. |
| `reaches(port("a"), to = "top")` | The port's pin reaches that edge, or each of several. `key = "left"` chooses one of its pins, `along = run` the conductor. In a subcell it is of a net, `reaches(net("tail"), ...)`, as `continuable` is. |
| `reaches(port_group("bits"), to = "bottom")` | Each port of the block's own schematic group reaches that edge, each by its one pin. A subcell has no group of its own. |
| `continuable(port("vdd"))` | A straight conductor of the port's pin may be continued at both ends, or at the edge that `to` names. |
| `line_at(landmark("signal"), x = 0)` | The line stands there. |
| `connect(port("vss"), any_of = ["left", "right"])` in `requires_from_parent` | A parent joins one of the pins. `all_of = [...]` asks for each named and `all_pins = True` for every one. Only the block's own layout asks. |

The ports are looked up once every entry is read, so a guarantee may stand
before or after the entry that gives its port metal. A name that is no port of
the layout and a port that no entry supplies are refused apart.

### Free ends

`free_end("left")` or `free_end("right")` in a wire's list means that the wire
stops on that side at nothing, short of its track's next wire. A wire has at
most one on each side, written in the list itself, not in an `among` or an
`in_order`, and none on a side where its `to` runs it on to the edge. A free end
has no place of its own: a symmetry statement must give it an image, and a free
end that has none is refused. It stands on its track between the wire's other
joins and the next wire of the track. A statement places it where its image is a
join with a column that the statement doesn't pair: the free end stands at that
column's mirror place. A `free_end` whose images are only other free ends, under
every statement that pairs it, is placed by none, whichever way the two point:
each gives the other no place, so its length is the lowering's, not the
diagram's, and it is listed (see
[The symmetry statements and their listed points](#the-symmetry-statements-and-their-listed-points)).
The current lowering draws a free end toward its image along its track: where
the image lies behind it, back to as near its wire's last join as the rules
allow, a stub; where it lies ahead, out toward it as far as the rules allow, as
a crossing's two ends that a `half_turn` pairs end to end reach toward one
another up to the opposing vias, whose length can balance the crossing's
parasitics. One statement that places it is enough, as a crossing's `mirror_x`
of the free end's track alone places what the frame's `mirror_x` pairs end to
end. Nothing else holds a free end: no statement bounds its length, or places it
against a clearance rather than at an image, and that waits for a block whose
symmetry check fails on an unplaced end. A crossing's run between two columns is
bounded through them, by `max_centre_distance` (see
[Stating a choice](#stating-a-choice)), as the resistor preamp's `outp` run on
`o0`, from `outp_left` to `outp_step`, could be.

### Symmetry

```
mirror_x(
    *,
    nets: {Net: Net} | schematic() = {},
    columns: {Ref<Column>: Ref<Column>} = {},
    within: [Ref<Line>, Ref<Line>]? = None,
) -> Symmetry

mirror_y(
    *,
    nets: {Net: Net} | schematic() = {},
    columns: {Ref<Column>: Ref<Column>} = {},
    within: [Ref<Line>, Ref<Line>]? = None,
    about: Ref<Track>? = None,
    axis: Ref<Cells>? = None,
) -> Symmetry

half_turn(
    *,
    nets: {Net: Net} | schematic() = {},
    columns: {Ref<Column>: Ref<Column>} = {},
    within: [Ref<Line>, Ref<Line>]? = None,
    about: [ContactSet, ContactSet]? = None,
) -> Symmetry
```

`mirror_x` swaps left and right, `mirror_y` swaps up and down, `half_turn` does
both. A statement speaks of its frame, between `first` and `last` of `within`
(bands or tracks of its own frame; the whole frame without `within`). A frame
that has no band or track in a variant has the cell's top and bottom edges as
its lines, where its columns may end, which its statements without `within`
compare.

**What is compared is points, not wires.** The points are:

- every join of a wire, a rail or a strap (the via or the landing there);
- every `free_end`;
- the top end and the bottom end of every column, and the two ends of every
  exported pin piece inside the cell: of a whole column, its two ends; of
  `edge_part(col, "top")` or `"bottom"`, that edge and the join nearest it; of
  `between_joins(col, a, b)`, its joins on `a` and `b`;
- every contact and every gate strap of every row.

Things of one net at one place are one point, not several: a column's end and
the join that it ends at; two joins of one wire that one construction joins
(contacts, or gate straps, of the row above and of the row below, facing each
other, as [Wires and joins](#wires-and-joins) says); a wire of no length; a
contact or gate strap and the join that lands on it; a pin piece's end and the
join there.

The axis of `mirror_x`, and the centre of a `half_turn` left to right, is the
middle of the frame's rows (the `|` of their patterns). Up and down, the centre
of a `half_turn` is the middle between `first` and `last`, unless `about` says
otherwise.

A point has an image when, at its mirror place, there is a point of the partner
net, on the same layers, with metal leaving it in the mirrored directions (a
join in the middle of a wire has wire to its left and right; a column's lowest
join has column above it only; an end at an edge counts as going on; a via that
a contact of the row above and a contact of the row below share has metal 1
toward both rows). Only the directions are compared, not how far the metal goes.
A point where a pin piece ends has as image only a point where a pin piece ends
(the other way is not asked). Two points being images says nothing about the
rest of their wires. A point that is its own image (a via on a gate strap that
lies across the axis, a join with a column paired with itself) stands on the
axis.

The mirror place of a point is the image of its line and the image of its place
along the line:

- Lines. Under `mirror_x` every band and track is its own image. Under
  `mirror_y` and `half_turn`:

  - The bands from `first` to `last` pair off in reverse order, the first with
    the last and so on. With an odd number the middle one is its own image.
  - A row's `above` pairs with its partner's `below`, track by track, counted
    from the rows outward.
  - The channel between two neighbours pairs with the channel between their
    partners. Their tracks (those written in `rows`) pair in reverse order: the
    top track of one with the bottom track of the other, and inward.
  - A channel that is its own image (the middle one, where the bands are even in
    number) pairs its own tracks the same way; with an odd number the middle
    track is its own image.
  - `about` on `mirror_y` names a track of the middle channel: the axis lies on
    that track. It is its own image, the tracks above it pair with the tracks
    below it, counted from it outward, and those left over have no image. When
    `within` spans tracks alone and no point on `about` pairs, the expansion
    anchors the axis height to `about`'s drawn wire, and refuses where `about`
    draws no wire or draws several separate horizontal runs that Stick does not
    hold at one height.
  - Where two lists of tracks that pair differ in length, the tracks left over
    have no image.
  - Where `first` and `last` are two tracks of one channel, or of one row's
    `above` or `below`, the tracks from one to the other pair as those of a
    channel that is its own image.

- Places. Under `mirror_y`, `columns` pairs two distinct columns of the frame,
  `{op_c: on_c}`, holding them at one x, one above the horizontal axis and one
  below, as each other's images; a column not written stays its own image (as
  `mirror_y` preserves x), and pairing a column with itself (`{c: c}`) is
  refused. Under `mirror_x` and `half_turn`: `columns` pairs columns,
  `{vss_left: vss_right}` (a column paired with itself stands on the axis; a
  column not written has no image under this statement). A net's contacts or
  gate straps in a row or a half have as image the partner net's in the image
  row or half, the set as the text names it; and within them, each contact's or
  gate strap's image is the one at its mirror place as the rows place them: the
  same across x under `mirror_y`, and mirrored about the centre under `mirror_x`
  and `half_turn`, the middle of the frame's rows or `about`'s. One with none of
  the partner net there has no image, and the statement doesn't hold it, as
  where a row's pattern repeats rather than mirrors (`M3 M4 | M3 M4`), or image
  rows place a device on opposite sides (`M1 M1 M0 | M0 M2 M2` over
  `M2 M2 M0 | M0 M1 M1` under `mirror_y`). The front end, which knows no place,
  compares the sets; the expansion pairs their contacts on the placed rows.

- `nets` pairs nets. A net not written is its own partner. `nets = schematic()`
  pairs the nets that the schematic's pairs make each other's images
  (`symmetric(part("XP"), part("XN"))`), where a diagram can't list them, as the
  DAC comparator's bottom plates, whose number follows the arrays' `bits`: each
  net whose image is another, with its image, where either of the two is a net
  of the statement's frame (a net of a device of its rows, a row of cells'
  instances' connections among them, or of its rails, wires, columns or straps),
  as a written pair would. It is written, never a default: a net that the
  schematic's pairs give no other image is its own partner, as without `nets`,
  so a `mirror_y()` in a block that declares pairs keeps its meaning. Each
  variant refuses a `schematic()` that gives its frame no pair. The expansion
  pairs its pairs' contacts on the placed rows, as a written pair's: a mirrored
  row of cells' pins, each with the partner net's at its mirror place on its
  layer, the DAC comparator's bottom plates among them. `nets` is either the
  dict or `schematic()`, not both.

- The image of a `free_end` is a `free_end`, or a join with a column that the
  statement doesn't pair (the end then stands at that column's mirror place),
  and the other way round. A free end has no place of its own, so the image of a
  wire's end that is a `free_end`, or a join with a column that the statement
  doesn't pair, is found through the wire's image. Under `mirror_y`, a join with
  a column that the statement doesn't pair at a wire's end has first its
  ordinary image, the same column joined on the image track by the partner net's
  wire; only where that isn't there is its image found so:

  1. The image track is the statement's image of the wire's track. Without one,
     the end has no image.
  2. The image wire is the partner net's wire on that track that holds the image
     of one of the wire's other column joins; failing that, the only wire of the
     partner net there; failing that, there is none.
  3. It is on the wire's layer.
  4. Its end on the mirrored side (the other side under `mirror_x` and
     `half_turn`, the same side under `mirror_y`) is the image: of a `free_end`,
     a `free_end` or a join with a column that the statement doesn't pair; of
     such a join, a `free_end` only, as this never makes two such joins each
     other's image. A pin piece's end has as image only a pin piece's end.
  5. The column's direction, up or down from its join, isn't compared, nor
     whether the mirror place on the track is free, which needs distances, so
     where it isn't, the lowering can't hold the pair.

  Two free ends that are each other's image stand where the lowering puts them,
  at mirror places, and give each other no place: neither is placed, whichever
  way the two point, so their length is the lowering's, and, unless another
  statement places it, each is listed (see [Free ends](#free-ends)).

- `about` on a `half_turn` that turns about a point not on the middle of the
  rows names two sets of contacts, or parts of them; the centre is midway
  between their first contacts.

- A part of a set (see [Halves](#halves)) is counted from the frame's axis, so
  under a statement without an off-axis `about` (`mirror_x`, `mirror_y`, or a
  `half_turn` without `about`), its image is the image set's part of the same
  word and count: two columns that such a statement pairs stand over parts
  alike, or neither over a part, which `resolve` checks. So are two sets that it
  pairs joined in parts: each part's join and the image set's part of the same
  words and counts state the same `cuts`, and a set joined whole with `cuts` has
  its image joined whole, which `resolve` checks too. A `half_turn` with `about`
  may turn about a point off the axis, which the text can't see, so the
  expansion checks on the placed rows that two columns that it pairs, one of
  them over a part, stand over contacts at each other's mirror places, as many
  as each other; of two sets that it pairs joined in parts, it pairs the
  contacts at mirror places, whatever their parts, and `resolve` compares no
  part's `cuts`.

- Two columns that a `mirror_x` or a `half_turn` makes each other's images are
  unordered against each other's bands' images (see [Row ends](#row-ends)), and
  a column that is its own image against the images of its own, which `resolve`
  checks: the correspondence carries the bound one's order to its image, so the
  text would say less than the lowering holds. Under `mirror_y`, two distinct
  columns paired by `columns` follow the same rule for every image band within
  `first` and `last` that the partner column reaches; a single column that is
  its own image asks nothing of `unordered`, so it may stand within a wide band
  and beside its narrow image, ordered against one and unordered against the
  other. Under `mirror_x` every band is its own image, a row of cells that spans
  the axis too, whose mirrored halves are each other's; under `half_turn` and
  `mirror_y` the bands pair off in reverse order, a row of cells with its image
  row of cells, or with itself where it is the middle one. A band beyond the
  statement's `first` and `last` has no image, and isn't compared.

Only points between `first` and `last` are compared. A column that passes
through takes part with the joins and ends that it has there and with nothing
else. The cell's top and bottom edges are compared only by a statement without
`within`.

The front end compares points where the written order puts them, without
distances:

- A net's contacts and gate straps that no column of the wire or strap is held
  between are one run, whose order the rows decide: the run is compared, not its
  sets' places in it. The joins of an `among` stand among each other, a strap's
  as a wire's, so the `among` is compared whole; and so is a run with the
  columns whose side of it is open. The order in which a text lists them is
  never compared.
- A row of cells' pins are a set's contacts, its instances' ports of a net: the
  front end compares them by their row, half and net, on the route's layer
  alone, as it doesn't know on which layer a child's pin stands; the expansion
  pairs them on the placed rows, each pin with the partner net's at its mirror
  place on its own layer, and under `mirror_x`, which keeps each line's height,
  at its own height: two joins on m4 whose pins stand at each other's mirror
  places on m2 and on m3, whose vias differ, aren't images, nor two pins that a
  quarter-turned cell stands mirrored across x at two heights. A strap between
  rows lands on their pins as a wire does, and is paired so too, on its own
  layer: two such straps on m4 and on m5 aren't images. A pin that has no image
  as placed, of a set that a statement compares, is listed with the statement,
  not refused, and so is a forwarded child pin in a row that a statement
  compares, that no other pin is the image of, a lone pin on the axis too (see
  [The symmetry statements and their listed points](#the-symmetry-statements-and-their-listed-points)).
- A strap that joins a row's contacts to its own gate straps (a diode
  connection) gives no direction of metal to compare.

What follows from the statements:

- A point that at least one statement gives an image is held at its mirror
  place, by every statement that gives it one.
- A `mirror_y` or `half_turn` that pairs points holds each gap between two
  adjacent bands of its frame equal (envelope to envelope) to the gap between
  their image bands whenever those images are also adjacent within the
  statement's scope, as `alike` does in a procedural layout (listed under "Gaps
  held equal" in the sign-off table). Because those gap equalities cancel across
  intervening bands, they fix the relative vertical sum of each image band pair
  from the bands' placed heights alone; when unequal image band heights push
  paired native pins (or an axis rail) past what their pin windows can absorb
  (without another unequal pair canceling the difference), no choice of gaps can
  put both sides at mirror heights, and the expansion refuses the statement
  (leaving spans whose rows carry `head_cuts`, which drawing re-places, to
  lowering), naming the conflicting bands and the unequal rows' heights.
- Two points that are each other's image say the same of their vias: a `cuts`
  written for one is written for the other, alike, and of a set joined in parts,
  for the image part's join (today a statement that names a via must name its
  image too).
- A point that no statement gives an image is listed, not refused.
- A free end without an image is refused, in a frame with no symmetry statement
  too.
- In a frame with no symmetry statement nothing else is compared and nothing is
  listed.
- Two rows of capacitors, of capacitor units or of resistors that a `mirror_y`,
  or a `half_turn` without `about`, makes each other's images, as its bands pair
  off, picture their devices as pairs, the one row's the other's images, as a
  row's `|` pictures its halves': the rows' placement holds the two rows to be
  mirror images as drawn (of rows of a capacitor that aren't turned, under
  `mirror_y` two of one `contacts` side, or the other side turned 180; under a
  `half_turn` the other side; a row turned t has as image under `mirror_y` the
  same side turned −t or the other side turned 180 − t, and under a `half_turn`
  the other side turned t or the same side turned t + 180; of rows of capacitor
  units, opposite `legs`; of rows of resistors, always opposite `tap`, neither
  with a `|`, and neither paired with itself, since a row's tap stands on one
  side of its strips — any `mirror_y`, or `half_turn` without `about`, that
  pairs two rows of resistors makes them images and refuses two rows whose `tap`
  stands on the same side, naming which row's `tap` to flip for inward or
  outward taps; its `within`, when it names a resistor row whose `tap` faces
  outward, carries that row's outer `body` rail with it), and checks each pair
  against the schematic's, capacitors' top plates against each other and
  resistors' ends and body nets against their mirror images (see
  [layout.md, Rows of resistors and of a capacitor](layout.md#rows-of-resistors-and-of-a-capacitor)).
  So the rows' order under the statement states the pair: two rows that it
  doesn't pair, as `c1` and `c2` below rows of transistors under a `mirror_y`
  without `within`, which pairs each with a row of transistors, picture nothing,
  and a pair that the schematic declares is then refused. A row of a capacitor
  that the statement pairs with itself, the middle band of an odd number, is its
  capacitor's own image. A `half_turn` with `about` turns about two contacts'
  midpoint, which needn't be the frame's axis on which a passive row is centred,
  and pictures no pair; a `mirror_x` pictures none, as every band is its own
  image under it. A single-frame subcell with a whole-frame `mirror_y` (without
  `within`) may pair two rows of a capacitor, two rows of capacitor units, or
  two rows of resistors top to bottom (`Part.top_to_bottom` and
  `Part.top_to_bottom_devices`), so its fill mirrors top to bottom, its cell
  records its own axis height, and its parent credits those pairs without
  triggering left-to-right fill. A subcell without a whole-frame `mirror_y`
  (only `mirror_y(within = ...)` or `half_turn`), or a multi-frame subcell, is
  refused when a statement pairs two passive rows.
- A `mirror_y` without `within` in a layout of one frame asks for the block's
  fill to be mirrored across the drawn box's middle row as well as across its
  axis (`Cell.top_to_bottom`), for a block whose schematic declares mirror
  images: across both x = 0 and the middle row inside the symmetric band
  `[-half, +half]` (so invariant there under a half turn about the centre too),
  and across the middle row alone beyond the band. It suits a drawing that is
  its own image top to bottom or by a half turn; nothing checks the drawn
  geometry against it (see [layout.md, Fill](layout.md#fill)). One with `within`
  asks nothing of the fill.
- In a layout of several frames, each frame's strip of the drawn box is filled
  about that frame's own axes (`Cell.strips`; see
  [layout.md, Fill](layout.md#fill)). A frame's `mirror_y` without `within` asks
  for its strip's fill mirrored top to bottom, about the height that the layout
  establishes, as finally placed and lowered: the centre of the statement's
  correspondence (its `about` pins' midpoint, or where its centre is free across
  the lines, the height about which the lowering placed its pairs), the midpoint
  of each two rows of a capacitor, of capacitor units or of resistors that it
  makes each other's images, the centre of a rail that it makes its own image,
  the middle band of an odd number of its lines, and the axis of the subcell
  that `axis` names. They must all give one height, or the drawing refuses the
  frame, naming each source and its height: two rows of a capacitor about a tie
  whose gaps differ stand off the tie, as nothing holds those gaps equal where
  the statement pairs no node. A statement with none of them is refused too, as
  no height is guessed: pair something under it, or draw a rail or a pair of
  capacitor or resistor rows on its axis. Two such statements of one frame about
  two heights are refused. A frame's `mirror_x` without `within` asks for its
  strip's fill mirrored left to right about its axis, as a pair that its rows
  mirror about it does, though it holds no pair of devices. A frame that asks
  neither and holds no pair keeps the generator's own fill.
- `axis` on a `mirror_y` without `within` names a row of cells, alone in it a
  subcell whose own layout is its own image top to bottom: the statement relies
  on the subcell's axis height for its frame's fill, as a source beside the
  others. A subcell's layout of one frame whose `mirror_y` without `within` has
  sources that give one height records it in its cell, refuses at its statement
  if its sources disagree on two heights, or, where they give none, records why,
  which a frame that relies on it quotes when the drawing refuses it; its
  placement moves the height into the frame, turned 180 or mirrored the other
  way up. Each variant refuses an `axis` on a statement with `within`, which
  asks nothing of the fill; in the block's own layout of one frame, whose fill
  is mirrored about its box's middle row and reads no source; of a row of
  another frame, of a row of the schematic's instances, of a row that turns its
  subcell a quarter, which lays the subcell's axis across, of a row that the
  statement's lines don't make their own image, the middle band of an odd
  number, as the subcell's axis then stands off the frame's, and of a row whose
  subcell's own layout states no whole-frame `mirror_y` (a wrapper without its
  own `mirror_y` doesn't inherit its callee's).

### Other statements

```
spacing(a: F<List[Net]>, b: F<List[Net]>, *, times: F<Int>) -> Statement
allow_min_space(*, nets: F<List[Net]>? = [], layers: F<List[PdkLayer]>? = [], why: Text) -> Statement
no_widening(*, nets: F<List[Net]>? = [], layers: F<List[PdkLayer]>? = [], why: Text) -> Statement
no_end_pads(
    *,
    nets: F<List[Net]>? = [],
    layers: F<List[PdkLayer]>? = [],
    at: [Ref<Via | Join>] = [],
    why: Text,
) -> Statement
keep_clear(first: Ref<Band>, through: Ref<Band>? = None) -> Statement
same_metal(devices: F<List[Member]>, *, coverage: F<Coverage>) -> Statement
min_width(nets: F<List[Net]>, value: F<Int?>, *, layers: F<List[Layer]>? = None) -> Statement
shield(net: F<Net>, *, by: F<Net>) -> Statement
allow_unrelated_conductors(devices: F<List[Member]>, *, why: Text) -> Statement
require(test: F<Bool>, *, why: Text) -> Statement
line_up(a: ContactSet, b: ContactSet) -> Statement
meet(a: ContactSet, b: ContactSet) -> Statement
exclude_fill(*rows: Ref<Cells | Resistors | Capacitors | CapacitorUnits>, why: Text) -> Statement
align_lines(*lines: LineExpr) -> Statement
```

| Statement | Means |
| -- | -- |
| `spacing(nets, nets, times = k)` | Wires of the first nets stand at least `k` times each metal's least space from those of the second, from m2 up: the layout's technique of that name. |
| `allow_min_space(nets = [...], layers = [...], why = "...")` | The layout's technique of that name: two nets' metal on the named layers may stand at the PDK's least space, where the layout draws it at Ledare's relaxed space otherwise; with `nets`, only where one of the two is of those nets. `"poly"` or `"diff"`, with no nets and no metal, keeps the rows' own figures at the least. |
| `no_widening(nets = [...], layers = [...], why = "...")` | The layout's statement of that name, of nets and metals: G13 does not widen lines of those nets on those metals below the PDK's relaxed width, keeping them as lowered; every net, or every metal, where either is left out. |
| `no_end_pads(nets = [...], layers = [...], why = "...")` | The layout's statement of that name, of nets and layers: G13 draws no end pad at the cuts of those nets' lines on those metals, and the lowering keeps no room for one. |
| `no_end_pads(layers = [...], at = [a, b], why = "...")` | The same at the vias of the joins that it names alone, the layout's `no_end_pads(..., at = ...)`: the vias that each join makes, which its `cuts` would name (see [Stating a choice](#stating-a-choice)), a `via` join's on its column, a strap's landing's on its rail, and a `contacts` or `gate` join's, or a part's, at each of its contacts or gate straps, the station of a column that rises from one among them. Its nets are its joins', so it takes no `nets`. G13 pads every other end of those nets, and the lowering keeps their rooms. A join and its image under a symmetry statement are named alike, on the same layers: G13 pads mirror images alike or not at all. |
| `keep_clear(row)`, `keep_clear(first, through = last)` | No wire or column passes over the row except those of nets that its own transistors (dummies too) are on. With `through`: over everything from `first` to `last` in `rows`, rails and channels too, except those of nets that the transistors and rails from `first` to `last` are on. |
| `same_metal(devices, coverage = "none")` | The layout's technique of that name, for the members of one matched group that asks for the same metal (`EqualMetalCoverage`), the schematic's own, or a placed block's named by its members' paths (`[part("X1/M1"), part("X1/M2")]`): no metal over their gates (`"none"`), or the same share of each one's gates under each metal, within 1 % (`"equal"`). A subcell may name, at `"none"`, its part of a group that other diagrams draw too (see [Subcells](#subcells)). |
| `min_width(nets, value, layers = [...])` | Wires, columns and straps of those nets are at least that wide, more than 0 nm, on the metals from m2 up that `layers` names, or without `layers` on all of them; G13 may still widen lines below the PDK's relaxed width unless `no_widening` opts them out. |
| `shield(net, by = net)` | The layout's technique of that name: along each column of `net` on m3 or above, at every height, the nearest metal of the column's layer on each side that isn't `net`'s (a column, a wire or a via) is of the `by` net, a supply or ground, and lands on a rail of `by` or is a pin of a port on `by`, with no other net's column on a neighbouring metal over the column or between them. |
| `allow_unrelated_conductors(devices, why = "...")` | The layout's technique of that name: the lowering doesn't keep this drawing's other nets' routing off the gates of the matched group that asks for no unrelated conductors, named by all its members, the schematic's own, or a placed block's by their paths (`[part("X1/M1"), part("X1/M2")]`); one statement for each group. |
| `require(formula, why = "...")` | The diagram is for parameters that make the formula true. For others the front end refuses, with `why` and the values of the parameters that the formula reads, and reports every `require` that fails. |
| `line_up(contact_set(a, net), contact_set(b, net))` | Two sets of pins of one net (whole, or narrowed with `only`/`without` on rows of schematic instances), of two rows of cells of one frame, in either order: `b`'s row, or its half with its image, moves across so that the middle of its pins stands at the middle of `a`'s, rounded towards zero to the grid; it joins nothing (see [Rows of cells](#rows-of-cells)). |
| `meet(contact_set(upper, net), contact_set(lower, net))` | A `line_up` whose pins touch: two sets of pins of one net (whole, or narrowed with `only`/`without` on rows of schematic instances), of rows of cells that abut, `upper` right above `lower` with `exact_gap(upper, lower, 0)` written, stand at one place across and are joined by touching (see [Rows of cells](#rows-of-cells)). |
| `exclude_fill(row, ..., why = "...")` | The layout's `exclude_fill` of those rows of cells' cells and passive rows: their areas, kept from the fill. |
| `align_lines(line, ...)` | Holds two or more frame lines (horizontal `mirror_y` axes, authored landmarks, or rails) level across frames side by side. |

`nets`, `devices` and `layers` in these statements are always lists, of one
member too, while `exclude_fill`'s rows and `align_lines`'s lines are written
one by one. (In a symmetry statement `nets` and `columns` are dicts, and `nets`
may be `schematic()`.)

### Stating a choice

```
single_cuts(nets: F<List[Net]>) -> Statement
left_to_right(*items: Ref<Orderable>, layers: F<List[Layer]>? = None) -> Statement
left_to_right(a: Ref<Column>, b: ContactSet) -> Statement
left_to_right(a: ContactSet, b: Ref<Column>) -> Statement
top_to_bottom(*items: Ref<Orderable>, layers: F<List[Layer]>? = None) -> Statement
least_gap(a: Ref<GapEnd>, b: Ref<GapEnd>, length: F<Int?>) -> Statement
exact_gap(a: Ref<GapEnd>, b: Ref<GapEnd>, length: F<Int?>) -> Statement
max_centre_distance(a: Ref<Column | Via>, b: Ref<Column | Via>, length: F<Int?>) -> Statement
```

The lowering chooses whatever the diagram leaves open: how much room for cuts a
via has and which way they stand, an order that nothing binds, how far apart two
bands are. Where the design needs another choice than the lowering's, the
diagram states it. A choice about one thing is written on that thing. A choice
between two things is a statement that names both. What the lowering chose, each
drawing reports at the diagram's places, with each room's `cuts` and each gap's
`exact_gap` that would state it as chosen (`bazel build :<block>_<pdk>_choices`;
[layout.md](layout.md#drawing-a-block-from-its-stick-diagram)). A diagram whose
solve meets its work limits may state some of them, which leaves the solve less
to search; drawing it as subcells is the larger remedy (see
[Subcells](#subcells)).

| Written | Says |
| -- | -- |
| `cuts = "one"` on a `contacts`, `gate` or `via` join | That via has room for one cut: the layout's `single_cuts` at that via. On a part's join, its part's vias alone; on a strap's `via(rail)`, its landing's via on the rail. |
| `head_cuts = "one"` on a `gate` join | Each head that the join lands on holds one cut, on every cut layer of its stack, where the rows draw two: the layout's `single_cuts` at that head, by its pin. On a part's join, its part's heads alone. Its `cuts` still states the routing's via on the head. |
| `cuts = "two_x"`, `cuts = "two_y"` on such a join | Room for two cuts, side by side left to right or one above the other: the layout's `two_cuts` at that via, `along = "x"` or `"y"`. |
| `cuts = ` on a wire, rail or strap | The same of each of its joins with columns, and a strap's of its landings on rails too. A rail's says nothing of the straps that land on it. |
| `single_cuts(nets)` | Every via of those nets has room for one cut: the layout's `single_cuts(nets)`. |
| `left_to_right(a, b, c, layers = [...])` | Each of the two things or more stands left of every later one, on those layers; without `layers`, on every layer that the two have metal on. |
| `left_to_right(c, inner(contact_set(left(r), net)))` | Column `c` stands left of each contact that the set or the part names, on every layer. |
| `top_to_bottom(a, b, c, layers = [...])` | Each stands above every later one, in the same way. |
| `least_gap(a, b, n)` | The two are at least `n` nm apart. |
| `exact_gap(a, b, n)` | The two are `n` nm apart. |
| `max_centre_distance(a, b, n)` | Columns `a` and `b` stand with their centre lines at most `n` nm apart; joins `a` and `b`, two labelled `via`s, stand at most `n` nm apart up and down. |
| `align = "top"`, `align = "bottom"` on the layout | See [The layout and its frames](#the-layout-and-its-frames). |

`cuts` is the room in one via, on each of its via layers, with the metal between
the layers wide enough to hold it, not how many cuts are drawn: where wider
metal holds more cuts, more are drawn. Where a wire and a column are on one
layer, the column's join makes no via between them: on a row of cells' pin below
that layer, the column rises from the via at the pin, which its `cuts` states,
and where it stands on the pin on the pin's own layer, or meets the wire at a
junction, no via is made and its `cuts` has no effect, as a join that makes no
via. Without any `cuts` the lowering chooses the room and its axis, and takes
two cuts wherever they fit. `cuts = None` leaves it to the lowering, as any
keyword that is `None` does, so a formula states it for some variants:
`via(inp_left, cuts = "one" if p().single_input_cuts else None)`.

Every `cuts` becomes one of the layout's statements of cuts. A join of a net
that `single_cuts` names states no `cuts` of its own, as the layout's
`single_cuts` refuses a net stated whole and by its vias. A `cuts` names only
vias that the lowering chooses for, as the layout's statements do, so it is
refused on any other, such as a via whose connection can't be by one cut. The
vias of a crossing that choose together take one `cuts`, written on each of
them, as a via and its mirror image do. A row's own contact's cut, which the
rows draw, is no via of the routing's, and needs no statement: where the size of
what it contacts holds one, a source's or a drain's width, a tap's length or a
resistor's width, and so one contact, or one cut of the straps over them up to
`m1`, the redundant cuts accept it by that size and say what holds it, "MD3's
source holds one mcon at its width: widen it for a second", and the exceptions
file pins its count as a statement's (see [Checks](layout.md#checks)). A net's
`single_cuts` still covers the rows' cuts on it, and gives them its reason, as
the StrongARM's `vdd` on gf180mcuD does for the one contact that each of two
sources 0.7 µm wide holds. A gate's head holds two cuts, one below the other
where its gates' span holds one, as their count is the rows' choice, but on a
net that `single_cuts` states, or at a head that a `gate` join states with
`head_cuts`. Any other single cut needs a statement, which a listing in the
exceptions file can't stand in for: the sign-off names a routing via that no
statement covers by its name in the block's choices, where its join is written
with `cuts = "one"`. When a `contacts` join's vias split across different cut
choices, each room's entry in the choices narrows the join with `only = [...]`
for that room's pin or pins (where `only`/`without` is allowed on that row and
separates the room's choice); the join's other pins stay on a join of their own,
such as the original with `without = [...]`.

`head_cuts = "one"` on a `gate` join states the heads that it lands on, apart
from their net: each holds one cut, on every cut layer of its stack, where its
gates' span holds one, and as many as fit along it where that is more, as on a
net that `single_cuts` states. A join's `cuts` is its via's on the head, which
the routing draws; its `head_cuts` is the head's, which the rows draw, so one
may keep one cut and the other two. The StrongARM on gf180mcuD shows why: its
two inner gate joins of `clkb` keep one cut at their vias, as the track has no
room along it for a second, while their heads keep two, as room below the row is
cheap; a statement of `clkb` whole would have given up both.

```python
wire(
    net("clkb"),
    outer(gate(left(pmos)), -1),
    inner(gate(left(pmos), head_cuts = "one")),
    inner(gate(right(pmos), head_cuts = "one")),
    outer(gate(right(pmos)), -1),
    clkb_left,
    clkb_right,
)
```

A join takes whole heads: a gate strap is one head, the poly of a run of
neighbouring gates on one net, and a part counts heads from the axis. A head
across a row's axis, which both halves' last gates on one net join, is in both
halves, so one wire's `gate(left(r))` and `gate(right(r))`, or their inner
parts, both land on it; `head_cuts` then states it whole, and every join that
lands on a head states the same, as a choice about one thing is written on it
wherever it is written: one that states it beside one that doesn't is refused at
both. Its mirror image under a symmetry statement says the same, as a via's
`cuts` does, and the rows refuse a head of a mirrored row whose image across the
axis keeps two cuts. `resolve` compares a join with its image's where the text
pairs them. The expansion records every two gate straps that a statement pairs,
from the rows' sets that it pairs, whatever joins take them and whether or not
the statement pairs any node of the routing, and the drawing step refuses two
that say otherwise: under a `half_turn` with `about`, which pairs the placed
contacts at mirror places whatever their parts, and where two rows' gate wires
leave unlike, so that the joins are no images, while the rows' gate straps still
are. When a layout pairs pins of distinct placed subcells or child blocks (under
`mirror_x`, `mirror_y`, or `half_turn`), the placing layout's drawing step also
compares their stated single-cut choices—whole-net `single_cuts`, a join's
`cuts = "one"`, and a `gate` join's `head_cuts = "one"`—across the paired pins
and refuses unequal choices ([lowering.md](lowering.md#single-cuts)). `None`
leaves the rows' two, as any keyword's `None` does, so a formula states it for
some variants, `head_cuts = "one" if p().narrow else None`. `head_cuts` is
refused on any join but `gate`, with any value but `"one"`, and on a net that
`single_cuts` names, whose heads hold one cut already. The expansion states each
such head by its pin, as `place_rows` names it, `"pmos.clkb.gate.3"`, in the
layout's `single_cuts` at the head's net, as a join's `cuts = "one"` states its
via; the rows draw it with one cut, the cell records its cuts under that name,
and the redundant cuts take them as the statement's, `clkb: contact`, which the
exceptions file pins by exact count.

#### Orders

`left_to_right` and `top_to_bottom` each list two things or more, by their
labels, each once: a column, a track, a wire or a `via` join
(`tail_via := via(tail_left)` in the wire's list). Each stands before every
later one. The FD OTA's top-to-bottom diagram so states the order of the joins
that its `vss_pin` column makes in frames whose heights nothing else relates:

```python
top_to_bottom(vss_pin_u, vss_pin_shu, vss_pin_g, vss_pin_shl, vss_pin_l),
```

A list's `layers`, `why` and `when` hold of all of it. Without `layers`, two
things are ordered on every layer that both have metal on. Two joins of one
column in a `top_to_bottom` order the column too, whatever `layers` says.

The statements are for things that may stand apart either way: a via's pad
beside the end of a wire on another track clears it to the side or above, and a
column passes beyond one end or the other of a wire of its own layer. What the
written order binds already (see [What the order binds](#what-the-order-binds))
needs no statement, and a list with two things against it is refused, as a
`top_to_bottom` that stands a track below another of its frame, both with wires
on one of its layers. One that repeats that order holds nothing more. Between
tracks, `top_to_bottom` states what the written order doesn't bind: tracks of
two frames, or a join's pad, on a layer where the other track has no wire or on
one where both have wires, as the written order keeps the wires apart and not
their joins' pads. So a via whose pad rises past its own track's wire may stand
beside the next track's wire, short of its end, unless a list names it, as the
via just below a crossing on four tracks must be held below the crossing's
lowest track. There is no word for the other way round: write the list in the
order that it reads.

**Every two neighbours of a list hold.** They have metal on one layer, one of
`layers` where the list names them, or are two joins of one column in a
`top_to_bottom`. A list whose neighbours hold nothing is refused in the variant
where they don't, naming the two and the layers of each, as it would read as if
it held them where either may stand anywhere:

```python
# via_a and via_c are on m2 and m3, and top_wire on m4 alone.
top_to_bottom(via_a, top_wire, via_c),  # refused
top_to_bottom(via_a, via_c),
```

**One order is one list.** A list doesn't start with the item, or the run of
items, that another ends with, where the two have one direction and are written
with the same `layers` and `when`. So `(a, b)` and `(b, c)` are written
`(a, b, c)`, and where each has a `why`, the one list's gives both reasons. Two
lists that share an item are then never a chain that a reader has to find by
comparing names: they branch, or they hold in another direction, on other layers
or under another condition.

Two things of a list that aren't neighbours are ordered on a layer that both
have metal on and nothing between them has. The lowering takes no order of the
two where each of them, and each thing between, stands at one height, as vias
do, since the steps between then give it. Past a column or a track of several
wires it does. Nothing holds the wires of a track at one height, so `via_a`
above one of them and `via_c` below another could else stand either way round.

A conflict that names a list of three things or more names the two that can't
hold first: `top_to_bottom(b, c) in top_to_bottom(a, b, c)`.

`left_to_right` also orders a column against contacts that it doesn't join: it
lists the two alone, one of them a column and the other a set of contacts or a
part of one (see [Halves](#halves)), which the column stands beside. It isn't
under the two rules above. The mirror bank's crossing columns, each right of its
own net's contacts, stand left of the next contact of the row's `vss`, nearest
the axis:

```python
left_to_right(outa_left, inner(contact_set(left(r3), net("vss")))),
left_to_right(inner(contact_set(right(r3), net("vss"))), outb_right),
```

Each contact is held against what stands for the column at its row, its run,
whose place across stands for all of it, or each run that reaches the row of a
column that a continued upright rail parts, or its join at the row, without
their pads; a column that has neither in its frame's lines, as one between two
frames whose joins are all in the other, is held by its piece, or else by each
of its joins, wherever they are. The column stands clear of what holds the
contact up, on every layer, as the contact is an obstacle on each: so such a
`left_to_right` takes no `layers`, and an m3 column is held beside an m1
contact. It is no order that the written order binds, so nothing refuses one
against the wires' own orders; a contradiction is the solve's conflict. Order a
column against the contacts on the far side of it from its own: held between two
supports, each an obstacle on every layer, it is held clear of both, which may
push it away from its own contacts. `top_to_bottom` takes no contacts, as the
rows place them, and `left_to_right` no two sets of them.

#### Gaps and distances

`a` and `b` in `least_gap` and `exact_gap` are two bands that are neighbours in
`rows`, tracks aside, or two frames that are neighbours in `frames`. Without a
gap statement the two stand as near as the wires between them and the PDK's
rules allow. A gap statement whose length is `None` doesn't exist in that
variant.

`a` and `b` in `max_centre_distance` are two columns of one frame, whose centre
lines stand at most `length` nm apart, each running straight: a column that
continues upright rails of cells, which parts it into runs that each stand at
their rail's middle, has no one centre line, and is refused (see
[Rows of cells](#rows-of-cells)). The bound holds a place that the lowering's
objective doesn't prefer, as a pair of steps near the frame's axis. A column and
its image under a statement that pairs both stand twice their distance from the
axis apart, so a distance from the axis needs no word of its own, and the
correspondence carries the bound to the images, which need no
`max_centre_distance` of their own. The bound may be loose: it need only be less
than the distance at the next place, so a round figure holds where the PDK's
least would. It keeps nothing apart, and the lowering keeps the two columns
apart by the rules as ever: a bound that two columns of different nets on one
layer, each running there over a height that overlaps the other's, can't meet,
under the layer's least space and half of each one's width, is refused. A nearer
one than other shapes allow fails in the lowering in one of two ways. One that
contradicts an order that the graph already holds, as two columns that land on
one track keep their vias' pads apart there, wider than their runs, is the
solve's conflict, a `ConstraintError` whose rows name the statement. One that
only rules out every order that would keep two shapes apart, left, right, below
or above, is left `Unproven`, naming the pair, the statement among the rows that
rule out each order. `max_centre_distance(outp_step, outn_step, 340)` would hold
the resistor preamp's outputs' steps, whose m2 is 200 nm wide on sky130A, at the
least that m2's 140 nm space allows, as they land on staggered tracks; the block
states none. A column that stands on a row of cells' pin alone, with no run, is
held by the pin's point, which stands within the pin's terminal. A
`max_centre_distance` whose length is `None` doesn't exist in that variant. A
column against a contact, `max_centre_distance(column, contacts)`, is to come
when a block needs it.

`a` and `b` in `max_centre_distance` may instead be two joins, each a labelled
`via`, as `top_to_bottom` takes one: `pcg_ca := via(pcg_a)` in a wire's list, or
`v := via(column)` in a rail's or a strap's. Their points stand at most `length`
nm apart up and down, each where its column meets its line. A track has no one
height, each of its wires taking its own (see [Tracks](#tracks)), so the bound
is on a join of a wire: the lowering still chooses the wire's height, and the
bound holds it near the other join, as a join on a track in a row's `above` that
the net's other joins would pull away from a rail is held near a labelled via on
the rail. The two joins may be of two frames, as a `top_to_bottom` orders them;
the bound then relates the two frames' heights (see
[The layout and its frames](#the-layout-and-its-frames)). A column and a join,
or one join twice, is refused, and so is a track, a wire, a rail by its name, a
join on contacts or gate straps or a strap's landing on a rail, each with what
to write: a labelled via on it. So are two joins of one column on one line, two
wires of one track, a rail and a strap on its line, two straps on one line, or
two rails of different frames held level by `align_lines` or inter-frame rail
straps, which stand at one point, where the column meets the line; and a join
where its column continues a cell's rail pin that stands upright (see
[Rows of cells](#rows-of-cells)), which the graph holds at each end of the rail
that the column runs on from, so that it stands at no point of its own: bound a
join of the column on a track or a tap row's rail. As between columns, the bound
keeps nothing apart, and a nearer one than the rules and the written order allow
is the solve's conflict, a `ConstraintError` whose rows name the statement.
Where a join stands in a row's lines, the bound holds the gaps between the rows
too: a gap that the diagram leaves to the lowering widens as far as the bound
needs, a pinned one that it needs wider fails with the room that it needs, and
one that only a narrower gap than the rows stand at would meet fails whatever
the gaps ([lowering.md](lowering.md#orders-withins-and-correspondences)). A
correspondence that pairs both joins carries the bound to their images, as
between columns: `mirror_y` and `half_turn` stand images at mirror heights and
`mirror_x` at equal ones. A join and its image under `mirror_y` or `half_turn`
stand twice their height from the axis apart, so
`max_centre_distance(j, j_image, 2 * n)` holds each within `n` nm of the axis.
There is no `least_gap` or `exact_gap` of joins: an exact one would state a
height, and a least one keeps two things apart, which `top_to_bottom`, `spacing`
and `allow_min_space` say.

## Intents, and where each statement is checked

The schematic's intents are the schematic's: its symmetric and mirrored pairs,
its matched groups with their presets' properties, `ParasiticSymmetry`,
`Sensitive` and `Aggressor`, and the others of [intents.md](intents.md). A stick
diagram neither states nor weakens one. Its symmetry statements say how the
construction is drawn: they pair its points, which the lowering holds at mirror
places, and say nothing of the schematic's pairs. The matching test reads the
drawn cell, and the symmetry test and the spec's checks, `layout().coupling` of
the `Sensitive` and `Aggressor` nets among them, read its extraction; they hold
the intents whatever the diagram says. The lowering reads some intents itself,
as today: it keeps other nets' routing off the gates of a matched group that
asks for no unrelated conductors, the block's own or a placed block's, unless
`allow_unrelated_conductors` names the group.

A statement of a matched group names the block's own devices by their names, a
subcell's among them (`"M1"`), and a placed block's by their paths, its
instances' names from the stating diagram's cell joined by `/` and ending in the
device (`"X1/M1"`, `"X1/X3/M1"` inside a block that X1 places). One statement
names one group whole, of the block's own or of one placed block, as groups are
module-local, so it never mixes names and paths. The matching test names such a
group `X1/M1+M2`.

A row's pattern, its dummies and its butting are techniques of the rows'
placement, which checks them as it checks `place_rows`' rows today.

Every other statement but `require` is a technique or a choice, with the meaning
of the layout's statement of its name, and is checked at three places:

1. **`resolve`**, for what the diagram, the schematic and the variant's values
   establish, as the statements' check refuses a layout's statement.
   [Each variant checks](#each-variant-checks) lists these checks.
2. **The lowering**: the expansion, which puts the statement into the routing
   IR, and gives it to the drawing program, which checks and states it; and the
   routing's lowering, which draws it. The expansion refuses what needs the
   placed rows, and the routing's lowering what needs the PDK's figures.
3. **`finish` and sign-off**, on the drawn cell, whoever drew it. `finish`
   checks each statement that the layout states against the cell's shapes: the
   rows' own metal and what is drawn after the routing, and for `shield`,
   `keep_clear`, `spacing` and `same_metal` the blocks placed in it too;
   `min_width` reads the cell's own shapes alone. DRC, LVS, the matching test,
   the symmetry test, the redundant cuts' check and the sign-off table read the
   finished cell and its extraction.

The front end does no physical check: it knows no distance, no shape and no
gate. What `resolve` can't establish from the diagram is checked on the placed
rows or the drawn cell, as below.

### Each statement's checks

- **`shield(net, by = b)`.** `resolve`: that `b` is a supply or ground, and the
  nearest metal that isn't `net`'s beside each of `net`'s columns, and its
  landing, as far as the written order binds them. The lowering: no statement of
  the IR today; the written orders keep each shield beside its column. `finish`:
  along each column of `net` on m3 or above in the drawn cell, at every height,
  the nearest shape of its layer on each side that isn't `net`'s is `b`'s,
  nearer than room for another wire of the layer, and joins `b`'s tap rail or
  pin through metal and cuts, with no other net's column on a neighbouring metal
  over the column or between (`statements::unshielded_columns`). A `shield`
  names one net, not its partner: state the partner's too. A shield column
  without an image is listed under the symmetry statements; a partner's shield
  left unstated, nothing reports.
- **`keep_clear(first, through = last)`.** `resolve`: the bands, and no other
  net's metal written within their rows' ends, which refuses a clock column
  written over a pair. The lowering: no statement of the IR today; the written
  orders between columns and the bands' ends keep other nets out. `finish`: no
  shape of another net on a conductor that cuts join (li on SKY130, and the
  metals) crosses the rows' span, from the first row's top to the last's bottom,
  over their diffusion (`techniques::stated_metal::uncleared_rows`). Sign-off:
  the matching test's no unrelated conductors holds a precise group's members to
  each one's own nets, which is stricter.
- **`spacing(a, b, times = k)`.** `resolve`: the lists, `k`, a layer where both
  have metal, and no shield kept apart from its net. The lowering: the IR's
  `Spacing`; each order between an item of one list and one of the other keeps
  the distance where they face, the separation proof asks it of each pair of
  their shapes, and where it doesn't fit, the conflict names the statement.
  `finish`: on each metal from m2 up, every shape of one list is that far from
  every shape of the other, and both have metal there
  (`techniques::stated_metal::unspaced_nets`). It keeps apart what it names, not
  partners: the correspondences carry the distance across the axis, but `finish`
  checks only what is stated.
- **`min_width(nets, value, layers = [...])`.** `resolve`: the value and the
  layers, one `min_width` for a net, each net's metal from m2 up, and partners
  sized alike. The lowering: the IR's `Width`; it lowers the nets' segments at
  `value`, fills a via between two sized wires with an array of cuts, and places
  the rows further apart where a gap allows. It refuses a layer that isn't one
  of the PDK's metals from m2 up, a value of an odd number of grid steps, one
  under a layer's least width where it sizes a segment there, and a `min_width`
  that sizes no segment; an `exact_gap` that can't hold the wider wires is a
  conflict. G13 may still widen any line narrower than the PDK's relaxed width
  up to that figure where room allows unless `no_widening` opts it out.
  `finish`: on each metal that it sizes, every wire of each net is at least that
  wide, each net has metal there, and with `layers`, metal on each and a wire on
  one (`techniques::stated_metal::narrow_wires`).
- **`same_metal(devices, coverage = c)`.** `resolve`: the devices are one
  matched group that asks for the same metal, in rows of transistors: the
  block's own layout's or any subcell's of its call tree, at any depth, where
  the block's own layout states it, and the diagram's own where a subcell does,
  or, of a subcell, at `"none"`, the part of a group that its own rows draw
  where others draw the rest, which the block's own layout states whole at
  `"none"` (see [Subcells](#subcells)); or, by their paths, one such group of a
  block that the diagram's rows of cells, or its callees', place. The expansion
  writes the paths as written, and the lowering finds a placed block's members'
  gates in the rows' records. The lowering: the IR's `SameMetal`; it refuses a
  member whose fingers aren't all drawn before the routing, and keeps every
  shape that it draws on a conductor that the matching test reads off the
  members' gates (`"none"`), or places what crosses them so that their shares
  match within 1 % (`"equal"`); where no place holds, it refuses with the choice
  that can't. `finish`: no shape of any net on those conductors over a member's
  gate, or each conductor's shares within 1 %, and each member's fingers times
  its multiplier in the cell (`techniques::matched_gates::covered_gates`): the
  gates that the cell's own drawings draw, its own and its subcells', each
  recognised in the drawing that drew it, or a placed block's, where the rows'
  records put them, under every drawing's metal, the finished group's coverage,
  so a subcell's or a placed block's own metal over a gate fails the block's
  `"none"`. G13 widens no line over them. Sign-off: the matching test measures
  the group by every rule that it asks for, whatever is stated.
- **`allow_unrelated_conductors(devices, why = ...)`.** `resolve`: the devices
  are all of one group that asks for no unrelated conductors, the block's own,
  or, by their paths, a placed block's, as for `same_metal`. The lowering: it
  doesn't keep this drawing's other nets' routing off their gates; without it,
  it keeps them off a placed block's group as off the block's own. `finish`
  records it in the cell by its members as written, a subcell's in its scope.
  Sign-off: the matching test measures the group as before, and reads each
  drawing's waiver against that drawing's own conductors, a parent's against its
  own routing over a placed block, never the block's own; the block's exceptions
  file (`known_violation`) lists what falls short, and the sign-off table gives
  `why` on the matching line with its drawing's share.
- **`allow_min_space(nets = [...], layers = [...], why = ...)`.** `resolve`: the
  layers, the rows' figures, two statements over one line, and images. The
  lowering: it states a statement of `"poly"` or `"diff"` before the rows are
  placed, as they draw by it, and draws the pairs that a statement covers at the
  PDK's least space, and others at Ledare's relaxed space. Sign-off: G13's check
  finds each pair of two nets' metal nearer than the relaxed space, which a
  statement, the pass's outcome or the block's pinned decline of G13
  (`guideline_decline` in its exceptions file) must explain, or the block's DRC
  test fails; the sign-off table's line of the relaxed metal space is OK with no
  such pair, and Not followed with each statement's count and `why` where there
  are some. A statement of `"poly"` or `"diff"` is rated Not followed on a line
  of its own, with its cells and `why`.
- **`no_widening(nets = [...], layers = [...], why = ...)`.** `resolve`: the
  layers (metals only), two statements over one line, and images. G13: leaves
  covered lines below the PDK's relaxed width as lowered (along with their
  mirror pair or matched group). Sign-off: G13 findings covered by the statement
  show as `Accepts no_widening (count): <why>`.
- **`no_end_pads(nets = [...], layers = [...], at = [...], why = ...)`.**
  `resolve`: the layers, two statements over one line, and images, of the
  schematic's pairs and, of the joins that `at` names, of the symmetry
  statements. The expansion: the vias of the joins that `at` names, by their
  names in the graph, and a join that makes none refused. The lowering: it keeps
  no room for the end pads of the cuts of those nets' lines on those metals, or
  of those vias alone with `at`, and refuses a via named without its mirror
  images, or released on other metals than they are. G13: it draws none there.
  Sign-off: their DMF.5 findings show as `Accepts no_end_pads (count): <why>`.
- **`single_cuts(nets)` and `cuts = `.** `resolve`: the nets, no join of theirs
  with `cuts`, and partners and images alike. The lowering: it states them
  before it draws, makes no room for a second cut on those nets or at a `"one"`
  join, and the rows' heads on those nets hold one cut; it refuses a `cuts` on a
  via that it doesn't choose for, and holds the vias of a crossing that choose
  together alike. `finish`: each via that a statement names is a via of the
  routing. Sign-off: the redundant cuts' check takes the single cuts as
  shortfalls, which the block's exceptions file lists under `redundant_cuts`
  with a reason, which the sign-off table gives, as the diagram's statement
  gives none, and rates Not followed; the block's parameters state none, which
  its layout's actions refuse.
- **`head_cuts = `.** Reading: on any join but `gate`, and any value but
  `"one"`. `resolve`: on a net of `single_cuts`, and a join and its image under
  a symmetry statement that say otherwise. The expansion: two joins that land on
  one head, one stating it and one not. The rows: a head of a mirrored row whose
  image across the axis keeps two cuts. The drawing step: two heads that a
  statement pairs, as the expansion records them, one keeping one cut and the
  other two, as a `half_turn` with `about` pairs on the placed rows. `finish`: a
  head of another net than its statement's. Sign-off: the redundant cuts take
  the head's single cuts as the statement's, as at a via.
- **`left_to_right`, `top_to_bottom`.** Reading: one that names fewer than two
  things, or one twice; two lists that are one (see [Orders](#orders)); a
  `top_to_bottom` that names contacts, and a `left_to_right` of contacts and
  anything but one column, or with `layers`. `resolve`: two of its things
  against the written order; two neighbours that share no layer, where the text
  shows it; of a `left_to_right` against contacts, that they exist. The
  expansion: two neighbours that hold nothing, on the metal that it made, as of
  a column that stands on a cell's pin alone; of a `left_to_right` against
  contacts, a part with fewer contacts as placed than it takes. The lowering:
  the graph's orders, of a `left_to_right` against contacts one against each
  contact's support; where one contradicts the contacts or other orders, the
  conflict names it.
- **`least_gap`, `exact_gap`.** `resolve`: neighbours. The rows' placement and
  the lowering: the gap, and its images under a symmetry statement (below).
- **`max_centre_distance(a, b, length)`.** Reading: a column or a labelled `via`
  each, with what to write of a track, a wire, a rail or a join on contacts.
  `resolve`: a column and a join, one thing twice, two columns of two frames,
  two joins of one column on one line, a length under 0, a strap's landing in
  the variant, and of two columns of different nets the least that they plainly
  stand apart (see [Each variant checks](#each-variant-checks)). The expansion:
  a column that a continued rail parts into runs and a join where its column
  continues an upright rail pin; the graph's distance of what stands for each,
  across x of two columns and up and down of two joins. The lowering: the
  distance in its solve; where it contradicts other relations, the conflict
  names it.
- **`abut(edge, ...)`.** The lowering: it states `abut`, which refuses no edge,
  and keeps each shape's margin from those edges, but what meets a neighbour
  there. `finish`: the margins in the drawn cell.
- **`require(test, why = ...)`.** `resolve` alone.
- **`line_up(a, b)`.** Reading: `contact_set(of, net, ...)` sets without
  `inner`/`outer`. `resolve`: each set of a row of cells or a half of one, and
  each exists (with valid `only`/`without` pins on a row of schematic instances,
  if narrowed); `b` a half of a row with an axis; one net; two rows, standing in
  one frame. The rows' declarations: a `LineUp` of the layout's
  (`Declarations.line_ups`), its sets its rows' labels, halves, nets and
  optional pin filters, and its source its line. The rows' placement,
  `place_rows` and the drawing program's placing again (`draw/draw_rows.rs`)
  alike, placing the meets and the line-ups in one order: `b`'s row, or its half
  with its image, moved so that the middle of its pins stands at the middle of
  `a`'s, rounded towards zero to the grid, or refused, after the line-up's
  source, where a set has no pins, where a lone cell on its own axis would move
  off it, where two statements move one row or half by different amounts, a
  mirrored row's halves other than as images or nearer than the rules allow, and
  where rows place each other through a `meet` or a `line_up`. The expansion
  writes nothing of it, and the drawing step checks nothing of it.
- **`meet(a, b)`.** Reading: `contact_set(of, net, ...)` sets without
  `inner`/`outer`. `resolve`: each set of a row of cells or a half of one, and
  each exists (with valid `only`/`without` pins on a row of schematic instances,
  if narrowed); `b` a half of a row with an axis; one net; its rows standing in
  one frame, neighbours in it, `a`'s above, their gap pinned at 0 by an
  `exact_gap`; no pin in more than one meet. The rows' declarations: a `Meet` of
  the layout's (`Declarations.meets`), its sets its rows' labels, halves, nets
  and optional pin filters, and its source its line. The rows' placement,
  `place_rows` and the drawing program's placing again (`draw/draw_rows.rs`)
  alike: `b`'s cells moved so that its pins stand under `a`'s, or refused, after
  the meet's source, where they can't. The expansion: each set's pins as placed,
  refused at the set where it has none (`Expanded.meets`). The drawing step:
  each pin of one set touching a pin of the other on its layer, on the meet's
  net, in the drawn cell, refused at the meet's place.
- **`exclude_fill(row, ..., why = ...)`.** Reading: its `why`, and a row at
  least, each a row of cells, of resistors or of a capacitor. `resolve`: each
  row named at most once, and no statement's named passive rows spanning another
  statement's passive row in one frame. The expansion: the rows of cells'
  instances (`members`) and the passive rows' names (`rows`)
  (`Expanded.fill_exclusions`). The drawing step: it states the fill exclusions
  for the placed blocks and passive rows, refusing a placed block whose own
  layout states no area, and `finish` refuses any statement area overlapping or
  touching another statement's exclusion or an unnamed placed block's stated
  exclusion. The fill: their areas kept from the fill, merged where the PDK asks
  it.
- **`align_lines(line, ...)`.** Reading: two or more line expressions
  (horizontal `mirror_y` axes, authored landmarks, or rails including a resistor
  or diode row's `body` rail). `resolve`: a layout of several frames, at most
  one item per frame per alignment group, refusing conflicting lines on a shared
  frame and overconstraining `layout(align = ...)` when every frame is already
  covered. The expansion resolves each named line to its placement-time anchor
  and emits `Declarations.align` / `Declarations.align_links` combining with
  `layout(align = "top" | "bottom")` or inter-frame rail straps. The placement
  (`place_frames`) aligns each link on the PDK's grid (refusing unset subcell
  axes, quarter-turned subcells, and a line between two grid points beside one
  on the grid), and the lowering keeps each aligned pair level through
  `place_again`, `centroids`, and the logical view.

### The symmetry statements and their listed points

`resolve` pairs each point that a statement gives an image with that image,
which the lowering holds at its mirror place, refuses a free end without one,
and lists, in the `Variant`:

- the points that no statement gives an image, by their places in the text and
  the statements that compare them;
- the free ends that the statements pair only with free ends, which places
  neither (see [Free ends](#free-ends)), by their places and the statements that
  pair them.

`stick_check` prints the list and the routing view shows it. Where a `mirror_y`
leaves an unlisted column's point without an image and another unlisted column
of the partner net matches it at the image line without a bound-order conflict,
`stick_check` adds a hint suggesting `columns = {a: b}` (and appends the same
hint if the statement is refused for pairing no point). A listed point isn't
refused, as a point without an image is the construction's, not an intent's
shortfall; nor is a listed free end. A row of cells' pin that a statement gives
no image as the rows place it, which the front end can't see, is listed so by
the expansion, by the pin and the statement, at the join or forwarded child pin
that takes it (`Expanded.unpaired`). A whole row that a `line_up` or a `meet`
moves off the axis under a `mirror_x` is held so too: its pins are paired where
they stand once moved, and those that then have no image are listed, while the
move itself adds no refusal, as the front end, knowing no child's pins, can't
tell it from 0.

A statement that compares points but pairs none, which would hold nothing, is
refused at its place, with why:

- by `resolve`, where none of its points has an image in the text, as where a
  `half_turn` over a lone track below a row, whose joins all reach up to the row
  and whose column runs down from it, would need images reaching down and up;
- by the expansion, where the front end pairs its points but the rows place no
  point of the partner net at a mirror place, so that its correspondence pairs
  no node: the front end compares two sets by their nets, without places, so a
  `half_turn` that swaps `x` and `out` over two channels pairs them in the text,
  while as placed a contact of `out` in one row mirrors onto `out`'s in the
  other, not onto `x`'s. The build's expand step prints the refusal, naming a
  contact, its mirror place and the partner net's contacts; where its points
  make no nodes at all, as a row's own contacts don't, it says so instead. A
  statement whose correspondence comes out empty isn't refused where something
  else of it shows: a cell's pin without an image that it lists
  (`Expanded.unpaired`), from its sets or forwarded child pins, a point that is
  its own image, or a `mirror_y` without `within`, which asks for its frame's
  fill mirrored top to bottom, in any frame. One with `within` beside one that
  marks the fill marks nothing, and is refused. In a layout of several frames,
  the drawing refuses a frame whose marking `mirror_y` has nothing that
  establishes its axis height (see [Symmetry](#symmetry) above).

A statement that compares no point, as a variant's `when` may leave it, is
accepted.

The two lists are seen in different places, as the front end places no rows:

- The front end's points: `stick_check` prints them. The build doesn't show
  them.
- The cells' pins: the build's expand step prints them, in the words in which
  `stick_check` lists a point, at their places and with the variant, which Bazel
  shows as that action's output whenever it runs, and
  `<block>_<pdk>_stick_expanded.txt` holds them. `stick_check` doesn't show
  them.

The expansion makes each statement a correspondence of the nodes of its pairs,
two sets' contacts each with the one at its mirror place, its centre a written
`about`'s, which binds, and states the gaps that a statement keeps each other's
images held equal (`Alike`). A statement compares points, not rows: under
`mirror_y` and `half_turn` it keeps the gaps between rows that are each other's
images only where its correspondence pairs nodes, as the gaps are what keeps its
pairs at mirror places, and one that pairs nothing holds no gap. The expansion
refuses a statement that pairs nodes and has no centre, a written `about` that
the graph doesn't take, pinned images that the rows place at different widths or
another image wider than a pinned one, and a matched group whose centroids the
gaps that the lowering derives could move apart, a row of cells counting its
subcell's MOSFETs' fingers and capacitors' units, its part's count of a
capacitor that it draws in part, and a row of a capacitor its units, and a row
of capacitor units its occupied places, though not a group of two members of one
size (one cell, one unit's width and length, as many units), each in a single
row of its own, whose centroids are apart whatever the gaps and whose second
moments a gap changes alike; and, of a subcell whose part holds some of a group
of MOSFETs or of capacitors and not all, a gap between its rows that the
lowering derives, or frames side by side, as its placer can't see what such a
gap moves (see [Subcells](#subcells)). The expansion holds the centroids, not
the second moments: where widening a gap moves the places on one side of it
whole, with a group's members in equal shares among them, each member's second
moment about the group's centroid along the motion changes by an amount that
depends on where its places that move stand, along the motion, against those
that stay, so the gap can change the difference between members whose places
stand differently, which the matching test measures at each size that it draws.
A gap between rows of one frame pinned with `exact_gap` moves nothing. Rows that
each stand every member's places at one height and in its share keep the
members' second moments across the rows equal whatever the gaps, not those along
the rows, which the rows' order and spacing set. The lowering holds each pair at
mirror places, and a point that is its own image on the axis; where the contacts
keep one off the axis, its conflict says where the axis stands. It holds the
gaps held equal as wide as each other, and refuses images that can't stand.
`finish` checks no correspondence. The symmetry test compares the extraction
through the schematic's mirror map, where its `ParasiticSymmetry` asks, and each
matched group's wiring by the electrical properties that the group asks for; the
matching test measures the groups' geometry. Neither reads the diagram's
symmetry statements, so the schematic's symmetry intents hold on the drawn cell
whatever the diagram pairs.

## Reading and checking

A text either reads, and is a document, or doesn't, and is its diagnostics, each
at its exact place in the text. What doesn't depend on a variant is checked by
reading. What does is checked in each declared variant, and a document may fail
those checks in some variants.

### Reading refuses

- Python syntax errors, and any syntax outside the format's;
- a comment outside the [file comment](#file-comments), a string standing alone
  anywhere but at a note's place, and a blank [note](#notes);
- of a subcell (see [Subcells](#subcells)): a `def` inside a `def`, which is
  defined at the top level and called from its parent; arguments, a decorator,
  an annotation, type parameters or `async`; a body that isn't its note, its
  formulas, then `return layout(...)`; a `def` after the layout; a subcell
  defined twice, named as a word of the format, or as a top-level formula or a
  label of the block's;
- of a subcell's call: a call of a name that no `def` binds; a call with
  arguments; a call anywhere but alone in a `cell(...)`, and a subcell's name in
  a formula, a `when` or at a reference position; a subcell called twice, or
  from nowhere; a cycle of calls; a call, in a def, of a name that the def binds
  itself;
- an unknown word or keyword, a keyword written twice, a required argument left
  out, a literal of the wrong kind;
- a string where a reference belongs, a reference of a kind that its position
  doesn't take, and a reference whose name isn't of its kind's form, as
  `term("R1")` is of no terminal's;
- one cell given to `cells`, a subcell's call, a part or a literal pattern of
  one name, which `cell` takes;
- a bare name at a definition position, `:=` anywhere but a definition position,
  `=` anywhere but the top of the file or of a subcell's body;
- a reference to no binding in its scope, or to a binding of a kind that its
  position doesn't allow; a label whose definitions differ in kind; a formula's
  name bound twice in its scope, or used above its binding there;
- a formula that doesn't type at its position; a table whose key isn't of a
  string type with fixed values, or whose keys aren't exactly the key's values;
- a formula, or a label that is bound only where a statement names its thing,
  that nothing uses;
- a `when` that isn't a conjunction of switches;
- a `why` that is empty or blank;
- a triple-quoted string anywhere but at a `why` or a note, whose blocks alone
  are prose; a `why`'s or a note's block that holds a `\`, or is raw, `r"""`
  (see [Formatting](#formatting));
- what the signatures exclude: a row, passive row, rail, track or column without
  its label; a label on what makes no thing (a strap, a statement, a rail's
  `contacts`, `left_end`, ...); two free ends on one side of a wire, or one in
  an `among` or an `in_order`; an `among` in an `among`, or an `in_order` in
  either; an `in_order` of fewer than two items; either on a rail;
  `between_joins(...)` of other than two join endpoints, or with `cuts`,
  `head_cuts` or `continues` on one; a positional parameter written as a
  keyword; a `turned` dict that names a unit twice, and a literal `turned` list,
  or a row of cells' literal `mirrored` list, that names a unit twice (a
  computed one, each variant refuses);
- a `no_end_pads`' `at` that isn't a list of labels, or is empty, or written
  with `nets`;
- a column's `unordered` that isn't a list of bands' labels, or is empty, or
  names a band twice;
- strings written side by side, which Python joins, and an escape of a lone
  surrogate (`\ud800` to `\udfff`), which a string can't hold;
- an integer literal beyond 64 bits, and a number that isn't an integer;
- `p()` alone, and a field read through a message field that may be unset;
- a part, `inner(...)` or `outer(...)`, of a whole row's contacts or gate
  straps, where it is of a half's (see [Halves](#halves)); a part of anything
  but `contact_set`, `contacts`, `gate` or a part, and a part among a rail's or
  a strap's joins; `only` and `without` together, empty, with a duplicate pin,
  on `gate(...)`, on a rail's `contacts(...)`, or wrapped in
  `inner(...)`/`outer(...)`; a list of fewer than two things, or of one twice;
  two lists that are one, split in two; a `top_to_bottom` that names contacts; a
  `left_to_right` of contacts and anything but one column, or with `layers` and
  a set;
- a `meet` or a `line_up` of a part (`inner`/`outer`) or other than two
  `contact_set(of, net, ...)` sets; an `exclude_fill` that names no row, or
  names other than rows of cells, of resistors or of a capacitor; an
  `align_lines` that names fewer than two lines; a symmetry statement's `nets`
  that is neither a literal dict nor `schematic()`, which takes no argument.

### Each variant checks

These need the variant's parameters, its PDK and its schematic. Each subcell's
layout is checked as the block's own is, in its own scope, against the block's
schematic; a row of cells that calls a subcell places no instance.

- **Formulas:** each evaluates (see [Evaluation](#evaluation)); each `require`
  holds; each turn of a `turned` dict is 90, 180 or 270, and a `cell`'s `turned`
  may be 0 too.
- **The schematic:** each `Net`, `Part`, `Member` and `Pattern` value against
  it, a net that it hasn't refused in the rows' and the drawing's words,
  `<module> has no net '<net>'`, and a `turned` dict's names; a `row`'s devices
  are transistors, a `resistors`' resistors, a `capacitors`' capacitors, a
  `diodes`' diode and a `cells`' instances, each instance in one row of cells at
  most; a `resistors`' body is on its resistors' body net, and a `diodes`' on
  its diode's terminal in the substrate or the well, as the PDK's descriptor
  gives its class's junction, on which the row draws its tap whatever the rail's
  net says.
- **The rows' declarations:** what the rows' placement refuses of a declaration,
  by its crate (`rows`) and in its words: a `row`'s pattern (an axis and marks
  apart from the names, one axis at most, marks between two names, halves of one
  length, the right half's marks the left's mirrored) and its `dummies`; a
  `resistors`' pattern (an axis apart from the names, one at most, halves of one
  length, no unit twice) and its `turned` units, the row's own, a mirrored row's
  pair turned a quarter both or neither; a `capacitors`' one capacitor, without
  an axis, and its `turned`, of that capacitor, once; a `diodes`' one diode,
  without an axis or a mark; a `cells`' pattern (an axis apart from the names,
  one at most, halves of one length, no instance twice) and its `mirrored` and
  `turned` instances, the row's own, each once; and a rail's `contact_rows` and
  `width`, `rail_width` of today, which a row of resistors' or of a diode's body
  states neither of. A ring's rails are the rows' placement's to check, but that
  a body is none.
- **Existence:** an existing entry's references are to things that exist; at
  most one of a label's definitions exists; each set of contacts or gate straps
  that a join or `contact_set` names exists: the row, half or passive row has a
  device whose terminal of that kind (a source or drain, a gate or a passive
  unit's end) is on that net, a row with dummies has gate straps on its bulk's
  net too, and a row of cells, or a half of one, has an instance that the
  schematic joins to that net, and no gate straps; `only`/`without` names ports
  of a row of schematic instances or terminals of a passive row (never a
  transistor row or a subcell's row), each device in the row or named half, each
  terminal a real non-body port or terminal on that net, `without` leaving at
  least one pin, filtered joins on one wire or strap disjoint and unmixed with
  `inner`/`outer`, and `centred_on` naming only pins taken by joins in the
  column's `among`.
- **Counts:** the counted references (see
  [Counted references](#counted-references)).
- **Order:** an `among` and an `in_order` each hold contacts or gate straps and
  a column; a wire or a strap lists a column once; an `in_order`'s columns are
  in the order of `columns`, but within an `among`, and contacts and gate straps
  next to each other in it in the formatter's order (see
  [Formatting](#formatting)); what an `in_order` or an `among` says agrees with
  `columns`; and no column that a wire or a strap stands right of a set is in
  `columns` before one that stands left of it or among it, nor one that stands
  among it before one that stands left of it. A column and the contacts or gate
  straps of a band that it is unordered against are compared only through what
  the order binds (see [Row ends](#row-ends)), and what is said of them is
  refused only where every placement that it allows breaks it: in an `among`
  with contacts of that band and of another, the column needn't stand within the
  other's ends.
- **Ends:** two `left_end` entries, or two `right_end` entries, never
  neighbours.
- **Nets:** a wire, rail or strap lists only columns of its own net.
- **Rows:** which rows a wire may name, a row of cells as a row of transistors,
  and a passive row only of a neighbouring frame; a rail's joins of no row of
  cells; `left` and `right` only of a row whose pattern has a `|`.
- **Cuts:** a `single_cuts` names a net at least; a net that it names has no
  `cuts` on its joins; a via and its image say the same; no two `single_cuts`
  name one net; a net that it names has its partner under each symmetry
  statement, and its image under the schematic's pairs, named too, as mirror
  images take their cuts alike; of two sets that a statement pairs joined in
  parts, each part's `cuts` and its image part's alike (see
  [Symmetry](#symmetry)).
- **Pins and interface:** every port of the block's schematic is declared in
  `layout(interface = interface(exports = [...]))` (so an undeclared port fails
  before lowering rather than in `Layout.finish`); an edge in `edge_part` or
  `run_at_end` is in `to`; `between_joins(thing, a, b)` names two distinct
  things joined to `thing`, of a rail two columns beyond one of its ends; and
  forwarded child pins must exist on their placed child interfaces.
- **Widths:** a `min_width`'s `nets` name a net at least; its value is more than
  0 nm, and its `layers` are metals from m2 up, at least one where it is written
  (`layers = []` would read as every metal, so it is refused); one `min_width`
  sizes a net; each net that it sizes has metal from m2 up in the diagram; a
  net's partner under a symmetry statement that has metal there is sized by a
  `min_width` of the same value and layers, its list of layers read as a set. A
  net's metal includes the layers that its landings pass through: a column's,
  from what it lands on to its own, and a wire's or strap's contacts and gate
  straps, from m1 to its layer; a landing on a row of cells' pins, the wire's or
  the strap's own layer for certain, and maybe the layers below it, down to a
  pin's, which is its child's and on a layer that the front end doesn't know:
  the expansion lands a route on a pin by a via up from the pin's metal, never
  down, so such a landing never gives a net metal above its route's layer, and
  the route's layers settle what a `min_width` checks. A column's `min_width` is
  more than 0 nm, at least its layer's least width and a multiple of twice the
  PDK's grid; two columns that a symmetry statement pairs are lowered as wide as
  each other.
- **Gaps:** `a` and `b` are neighbours. A `max_centre_distance` names two
  columns, of one frame, or two joins, of any frames, never one of each nor one
  thing twice, nor two joins of one column on one line, a wire's track, a rail
  or the line that a strap stands on; its length is at least 0 nm, and, of two
  columns of different nets on one layer that each run there over heights that
  overlap, at least the layer's least space and half of each one's width, the
  least that they can stand apart.
- **Unordered:** a column's `unordered` names bands of its own frame, each one
  whose height the column reaches, as against any other it frees nothing, and no
  rail that the column joins, one that lists it or that a strap joins to it (see
  [Row ends](#row-ends)). A band that doesn't exist in the variant counts for
  nothing, as in a `left_end`.
- **Rows of cells' and fill statements:** a `line_up`'s sets are of rows of
  cells or halves of them, each of which exists, of one net, `b` a half where
  its row has an axis, of two rows standing in one frame, in either order, with
  any rows between and their gap any gap, a set in as many line-ups as the
  diagram writes; a `meet`'s sets are so too, its rows in one frame, `a`'s row
  right above `b`'s in its `rows`, with nothing between but their own tracks,
  the two rows' gap pinned at 0 by an `exact_gap(upper, lower, 0)`, and each set
  is in one `meet`; a row is named by one `exclude_fill`, once, across rows of
  cells and passive rows alike, and a statement's named passive rows do not span
  another statement's passive row in one frame.
- **The schematic's nets:** a symmetry statement's `nets = schematic()` gives a
  pair of which either net is its frame's, the other's net standing in its frame
  or not.
- **Orders:** a `left_to_right` or `top_to_bottom` with two things against what
  the written order binds is refused, and so is one with two neighbours that no
  layer has metal of both. The front end judges the orders that the text binds
  without distances, on the statement's `layers` where it writes them: two
  columns of one frame whose metal on one layer overlaps in height, and two
  tracks of one frame, a row's own among them, both with wires on one layer. A
  column's metal is its layer along its height, from the highest line that joins
  it to the lowest and on to an edge in `to`, and at each landing every layer
  from what it lands on to its own. A statement that names a via reads the metal
  of that landing alone, and one that names a column all of the column's. Other
  pairs are the lowering's to judge.
- **Drawing:** what the expansion can't draw, which the text alone shows: a
  strap of columns alone, which stands at no height; a column that nothing joins
  and that doesn't run from one edge to the other; a column from edge to edge
  that nothing joins and that `interface(...)` doesn't export, floating metal,
  which nothing puts on its net; an exported column that has no height, as its
  joins all stand on one line (or at one aligned rail height) and it runs to no
  edge, or a `between_joins` naming two rails held at one aligned height; a
  column joining two rails held level by `align_lines` or inter-frame rail
  straps on the same side of the column, within one rail's ends alongside
  another aligned rail, continuing past the column into the opposing aligned
  rail, or via two same-side straps on the same layer; a `top_to_bottom` of two
  joins of one column on aligned rails; a column in an `among`, or one whose
  side is open, that something else joins at that height; one in an `among` that
  isn't above its run's layer, as it lands on the run by a via up from it, but
  on it where its sets are a row of cells' pins alone, as it stands on one; one
  whose side is open on its run's own layer, where no via lands it; a
  `centred_on` that no wire or strap places, by listing the column in an `among`
  with the contacts that it names, or whose contacts a wire takes that lists the
  column in no `among` with them, or that names a whole set that the run joins
  some parts of outside that `among`, or pins not taken by the filtered joins in
  it; a column on m1 that lands on a rail within its ends; a diode on another
  layer than m1; a strap on another layer than m1 over a transistor's contacts
  or gate straps, on which no via stands; a strap on m1 that lands on a rail; a
  strap that lists a rail between other joins, or alone, so that no end of the
  rail stands on the one side where its other joins do; and a second strap that
  lands on one end of one rail, whose via would stand where the first's does.
  What needs the placed rows is the expansion's to refuse: a column written
  between two bands' ends that the rows place the other way, of the bands that
  it isn't unordered against, columns held at equal x by `mirror_y` (directly or
  across statements) whose emitted left-to-right orders or placed band ends
  leave no valid x, a track-only `mirror_y(..., about = track)` whose `about`
  track holds no matched point and draws no wire or several separate horizontal
  runs that Stick does not hold at one height, a `mirror_y` or `half_turn` whose
  derived equal gaps make its paired native pins contradictory because image
  bands between or at them differ in height, contacts that the rows place
  against the sides that a wire's columns have of them, a contact of a strap
  between rows that faces none or two, a landing among terminals on a run's own
  metal, a wire's pin that is no piece of its run, a row of cells' pins of a
  join's net that the rows place none of, a pin above its route's layer, which a
  via up from it can't reach, a wire that takes a cell's rail pin alone on its
  own layer, which continues it nowhere, a column in an `among` with sets whose
  first and last contacts a continued rail pin stands between, and a column on
  its run's own layer with two pins or more in its `among` and no part of its
  `centred_on` to choose one, a second column over a contact below their layer,
  as a via at the contact rises to one alone, and a column `centred_on` a
  transistor's contacts that a strap takes where they are odd in number as
  placed, as it would rise from a via on the middle one, which its window can't
  hold; over an even number, it rises from a via of the strap between the middle
  two. And of the parts of sets, a part that takes more contacts than its set
  has as placed, or with `n` negative as many, and two columns that a
  `half_turn` with `about` pairs, one of them over a part, whose `centred_on`s
  don't name contacts at each other's mirror places; a part's join that takes
  more contacts or gate straps than its set has as placed, or with `n` negative
  as many; and a `centred_on` of a part that names contacts that the joins in
  the column's `among` don't take as placed. Two of these a script writes: a
  column that rises from a contact on its run's own layer, which a diagram draws
  a layer higher, at two vias more, is a `segment` on that layer from the
  contact's `access` landing; and a strap of columns alone is a `segment`
  between two junctions on them, at a height that an order holds
  ([procedural_layouts.md](procedural_layouts.md#the-routing)).
- **Parts:** a part's `n` isn't 0; the parts of one set that a wire joins cover
  it exactly once, each beside its complement (see
  [Joins on parts](#joins-on-parts)).
- **Symmetry:** a free end has an image; each column in `columns` belongs to the
  statement's frame and appears in at most one pair; `mirror_y`'s `columns`
  pairs two distinct columns (no `{c: c}`), and effective pairs (those that
  actually match a point, including top/bottom edges) cannot contradict the
  bound order (apart from columns whose metal meets only where `among`s land
  them on the pins of a row of cells where neither passes strictly through that
  row, which the expansion checks against the pins' placed heights) or an
  effective `left_to_right` statement (one whose items are guaranteed to emit
  orderable metal on a selected layer), either directly or transitively across
  `mirror_y` statements (leaving flush cell pins and columns that a continued
  upright cell rail pin may split into separate runs to the expansion); two
  columns that a `mirror_x`, a `mirror_y`, or a `half_turn` without `about`,
  pairs stand over parts alike, of the same words and counts, or neither over a
  part; two columns that a `mirror_x` or a `half_turn` makes each other's
  images, or a column that is its own, are unordered against each other's bands'
  images, of the bands between its `first` and `last`, and two distinct columns
  paired by `mirror_y` follow the same rule for each image band that the partner
  column reaches (see [Symmetry](#symmetry)); the points that no statement gives
  an image are listed (see
  [The symmetry statements](#the-symmetry-statements-and-their-listed-points)).
- **Shields:** a `shield`'s `by` is a supply or ground port of the schematic,
  not `net`; one net shields `net`; `net` has a column on m3 or above; at every
  height of each such column, the nearest metal of its layer on each side that
  isn't `net`'s, whose side of the column the written order binds (a column of
  the layer, a via that spans the layer, at its column's place, which has metal
  on each layer from the lowest that it joins to the highest, or a wire's run of
  the layer whose end on the column's side is a column), is `by`'s, and joins a
  rail of `by`, through what the diagram joins (the contacts and gate straps
  that a wire, rail or strap takes included), or is `by`'s pin, or joins the
  contacts of `by` of a row of cells forwarded as `by`'s port in
  `interface(...)`, its instances' or its subcell's; no column of another net
  than `net` and `by` on a neighbouring metal is written between the column and
  that metal. Where a column's landings all lie in one neighbouring frame, its
  coverage is checked at that frame's heights while still holding any in-between
  metal whose height can't be ruled out. Metal of `net`'s own is passed over,
  and metal whose side the written order doesn't bind is `finish`'s.
- **Clears:** a `keep_clear`'s bands are of one frame; a row of transistors is
  among them, and no row of resistors, capacitors or cells; no column, wire,
  strap or join of a net that isn't theirs (their devices' terminals and bulks,
  and their rails' nets) stands within the ends of their rows of transistors on
  a band or track from the first to the last. A wire or strap is judged where
  the written order certainly puts it: its columns and the edges in its `to`,
  its landing on a rail's end, and each of its sets of contacts or gate straps
  somewhere within its band's ends, on its side of the columns written around
  it. It is refused where the stretch that it certainly runs, from the least of
  its joins' rightmost places to the greatest of their leftmost, meets a cleared
  row's ends, or where the places of one of its sets lie strictly within them. A
  set of a band whose ends one `left_end` or `right_end` names together with the
  row's may be the wider, so it isn't within them. No column of a net that isn't
  theirs is unordered against one of their rows of transistors, wherever it is
  written: the lowering holds no `keep_clear`, and the written orders are what
  keep other nets out of its rows. Where a column's `unordered` leaves the order
  of a place against the rows' ends unknown, a column, wire or strap that what
  the order binds doesn't prove disjoint from each cleared row is refused,
  saying what leaves it unknown (see
  [What the order binds](#what-the-order-binds)). So is any such column or wire,
  with `unordered` or without, as its place in the list proves nothing of where
  it stands unless `columns` binds it against the row; a wire with a free end
  has its joins and its free ends, standing where its images put them, proven on
  one side of each cleared row together, or it is refused, saying which of them
  it doesn't place. A strap of such a net that joins contacts or gate straps one
  above the other, across a cleared row's lines, has its contacts proven clear
  of the row's ends so too, all on one side of the row: one proven left of it
  and one proven right span it across x. A strap of such a net that runs side by
  side from frame to frame past the cleared rows' frame, joining no line of it,
  is refused, as nothing relates its height to that frame's lines, unless what
  the order binds proves the whole strap, every one of its joins, on one side of
  each cleared row, as a column bound beside the rows and a rail of the next
  frame do. Only what the bound relations put within a row is refused as
  standing within it.
- **Spacings:** a `spacing`'s two lists each name a net at least, and share no
  net; `times` is at least 2; each list has metal from m2 up in the diagram, and
  the two on one such layer; it doesn't keep a net from the net that shields it.
  A list with a net that lands on a row of cells' pins may have metal on the
  layers below its route's (see Widths), which count as its metal for both: a
  list has metal from m2 up where it may, and two lists share a layer where they
  may. So two lists that share one only maybe, as a route on m4 on a cell's pin
  and a route on m2, aren't refused, and whether they share it is the pin's
  layer's, which the front end leaves to the lowering: it counts each via
  stack's metal, a pin's included, keeps the two apart on each layer that they
  share, and refuses the `spacing` where the drawn metal of the two shares no
  layer, as `finish` does.
- **Same metal:** a `same_metal`'s devices, none twice, are MOSFETs and exactly
  the members of one matched group of the schematic's that asks for the same
  metal (`EqualMetalCoverage`), or, in a subcell at `"none"`, part of one, every
  member that its own rows draw, where the block's own layout states the group
  whole at `"none"`. A group of exactly its devices that asks for the same metal
  is meant first, whatever larger group holds them too. Where the part may mean
  several larger groups, each of which it names every member that it draws of,
  and of which another diagram draws the rest, the block's own layout states any
  one of them whole: the subcell's routing is kept off the members that it names
  whichever is meant. Groups are compared as sets of members, never by their
  order. And each is in a row of transistors of the diagram, or, in the block's
  own layout, of any diagram of its call tree; or, named by their paths, all
  paths, each from an instance of the schematic's, exactly the members of one
  group of a block that the schematic places, at any depth, that asks for it and
  that a lowering holds (two MOSFET members or more), each a MOSFET, a block
  that a subcell places by its own rows of cells or its callees'.
- **Unrelated conductors:** an `allow_unrelated_conductors`' devices, none
  twice, are all the members of one matched group of the schematic's that asks
  for no unrelated conductors (`NoUnrelatedConductors`); or, by their paths, of
  a placed block's, as for the same metal.
- **Minimum space:** an `allow_min_space`'s `layers` are the PDK's metals,
  `"poly"` and `"diff"`; one of `"poly"` or `"diff"` names no net and no metal;
  no two of them cover one net on one layer, two identical ones too, which the
  statements' check lets pass; a list of layers is read as a set; a net's image
  under the schematic's pairs is covered on the same layers.
- **Widening:** a `no_widening`'s `layers` are the PDK's metals; no two of them
  cover one net on one layer, two identical ones too; a list of layers is read
  as a set; a net's image under the schematic's pairs is covered on the same
  layers.
- **No end pads:** a `no_end_pads`' `layers` are the PDK's metals; no two of
  them cover one net on one layer, or with `at` one join, or one that names
  joins and one of nets a join's net; a net's image under the schematic's pairs
  is covered on the same layers; a join that `at` names exists, and its image
  under each symmetry statement that gives it one, the image set's part of the
  same words and counts for a part, is named on the same layers, a join's layers
  being those of every statement that names it, a statement's every metal where
  it writes none, a strap's joins on a row's terminals included; `left_to_right`
  and `top_to_bottom` name no strap's landing.

A diagram that passes these can still be refused where a statement needs the
placed rows or the PDK's figures, by the expansion, the lowering or `finish`
(see
[Intents, and where each statement is checked](#intents-and-where-each-statement-is-checked)).
The lowering refuses a `cuts` on a via that isn't its to choose, too. Whatever
else fails in the rows' placement or the lowering is a bug of theirs, as the
orders that a diagram writes only narrow the solve's choices, unless the diagram
leaves the lowering more than it can complete within reasonable work, which the
diagram then gives it.

`stick_check` (`@ledare//ledare/layout/stick/frontend:stick_check`) checks a
diagram in every declared variant of its block, from the files that the block's
targets write for each (its parameters, its circuit and its nets' images in
binary, and the PDK's descriptor), and prints each diagnostic at its place with
the variants that it holds in, then the points that the symmetry statements give
no image. A diagnostic is one where its place and its words are the same in
several variants. A net that the schematic hasn't is refused in words that name
the schematic's module, `<module> has no net '<net>'`, and a module's name ends
in a hash of its content: variants whose schematics are the same share one such
diagnostic, and variants whose schematics differ, as in their devices' sizes,
get one each.

## Formatting

One canonical text, which the formatter writes. In a Ledare checkout (or a
project configured with `ledare_format` from `@ledare//ledare/format:defs.bzl`),
`bazel run //:format` formats every `.stk` file by Stick's own `stick_fmt`, and
`bazel run //:format.check` checks them; both take paths after `--`. The
formatter reads a file's shape alone, without its block's parameters: a file
whose shape doesn't read is left as it is, and its diagnostics fail both.

- The [file comment](#file-comments) first, with its lines unwrapped.
- Other lines are up to 100 characters. A call, list or dict stays on one line
  where it fits. Longer ones break after the opening bracket with one element
  per line and a trailing comma. `layout` and `frame` are always broken, and so
  are the lists `frames`, `columns`, `rows`, `straps`, `symmetry` and
  `statements`.
- Keywords in the order of the signatures, and `why` and then `when` last. A
  `None` written where a reference may be left out (`centred_on`, `ring`,
  `within`, `about`, `keep_clear`'s `through`) is left out; a formula keyword
  keeps it, as `cuts = None`.
- Parentheses where Python's precedences need them to keep the formula as read,
  around an `and`, an `or` or an `if` that is an operand of `and` or `or`
  (`a or (b and c)`), and around a formula that is broken (below).
- A `via(column)` or a strap's `via(rail)` that has no keyword and no label is
  written as the bare column or rail.
- What a wire or a strap lists, in one order, which says nothing of where it
  stands: its contacts and gate straps, those of the wire's own frame first, the
  upper row's first, a row's `contacts` before its `gate`, else as written, as
  where a row's label has [alternatives](#binding); its `among`s and
  `in_order`s; its columns in the order of `columns`; and its free ends, the
  left one first. A strap's rail stays first or last. An `among`'s joins are in
  the same order, and an `in_order`'s stay as written, as their order is what it
  says.
- A table's keys in alphabetical order, whatever its key: the formatter reads a
  file without its block's descriptor. A table that doesn't fit on one line is
  broken as a dict is, its key after the closing brace: `}[pdk()]`.
- `only` and `without` pin lists on `contacts` and `contact_set` in
  lexicographical order (`only = [port("X1.d"), port("X3.y")]`), printed before
  `cuts`.
- A string but a `why` is never broken, and a line may be longer for it. A
  formula that does not fit stands in parentheses, broken before `if` and before
  `else`, or before each `and` or each `or`.
- The file's note comes first, then a blank line; then the named formulas, one
  per line, then a blank line; then the subcells, each with two blank lines
  before it and after it; then the layout. A subcell's body is indented one
  level: its note, its formulas, a blank line where it has any, then
  `return layout(...)`. A formula written below a subcell is printed above it,
  which doesn't change what either names.
- A note is printed as `"""..."""` on its line where it fits and reads back as
  itself, else as a `why`'s block, else, where no block reads back as it, a
  `"..."` string.
- A `why` is prose, which benches and specs share the rule of
  ([bench_format.md, Prose](bench_format.md#prose)): it is a `"""` block,
  wrapped at its words, where `why = "...",` would stand past 100 columns or the
  `why` holds a paragraph break, and where the block reads back as the `why`
  exactly; else a `"..."` string, however long. `why = """` opens it at the
  keyword's indent, its text stands one level deeper, and `""",` closes it at
  the keyword's indent, before `when`. No other string is prose: a net, a
  pattern, a layer and a key are `"..."` strings.

```python
        left_to_right(
            ring_landing,
            outer_landing,
            layers = ["m2", "m3"],
            why = """
                the guard ring's vss landing, S's, left of the outer ring's vdd landing, W's, on m2
                and m3, which holds their via2 cuts too: with W's left of S's, vss's m1 rail on
                gf180mcuD carries 1.03 of its electromigration limit where vss's strap meets it
            """,
            when = second_ring,
        ),
```

## Editing tracks

Stick's front end makes three edits of a frame's tracks: `move`, `merge` and
`split`. They are what a designer's search for a better order of a channel's
tracks proposes, and what an editor offers where its user drags a track. Each
takes a document and gives a document, which prints as the canonical text, or
diagnostics at their places. `apply` (`ledare/layout/stick/frontend/edit.rs`)
makes one edit with the checks that the text alone shows; `edit` makes a
sequence of them, and checks besides, in each variant that the document passes
in, a merge's wires as the written order stands them there, and the result,
which passes every check of each of those variants and leaves no point without
an image that the document gave one.

An edit keeps a track in its list: the run of tracks in `rows` between two bands
(a channel), or one row's `above` or `below`. Across a band, or between a row's
own tracks and a channel, a track would change which rows its wires may reach or
what may lie over a row, which is a technique's choice, not the order's, and an
edit that would is refused. An edit names a track by its label, read as the
reader reads a name (normalized, as Python normalizes one, NFKC), which has one
definition: alternatives are refused. Its checks of the text see every
alternative under `when` of each label that they read, and every frame, and
refuse where any could change: they don't know which a variant takes.

- **`move`** stands a track just above or just below another track of its list.
  It is refused where it stands a track below another that a `top_to_bottom`
  stands above it (by the tracks that the statement's names are or stand on, a
  wire's or a via's too, each definition of each), and where it changes the
  lines from a symmetry statement's `within` first to its last, for any of their
  alternatives.
- **`merge`** makes two neighbouring tracks of one list, the upper named first,
  one track at the upper's place, with the upper's label. It takes the two's
  `when`, which is refused unless they write one (as a set of switches), and the
  `why` of either, refused where both have one and they differ. Its wires are
  the two tracks' wires, each track's in their written order, in the order that
  the edit is given: of each wire, left to right, which track it is of. In each
  variant, of a wire of one track and a wire of the other, the stretch that each
  certainly runs as the written order stands it, from the least of its joins'
  rightmost places to the greatest of their leftmost (a column at its place in
  `columns`, a set of contacts or gate straps anywhere within its band's ends on
  its side of the columns that are held against it, an edge in `to` at the
  frame's side), decides:
  - where the two are on one layer and their stretches overlap at more than one
    place, they pass each other, which two wires of one track can't, and the
    merge is refused;
  - where one's stretch lies wholly left of the other's, the order writes it
    first, or is refused;
  - where the stretches touch, or one has none, as of a set of contacts alone,
    whose place only the placed rows give, the text doesn't order the two, and
    the given order stands. The lowering keeps them apart as every two things,
    and the search judges by lowering whether the merge packs.
- **`split`** is a merge's inverse: it makes a track two neighbouring tracks of
  its list, the new one, with a label that the edit is given, just above the
  track or just below it, with the track's wires at the places given, each
  track's in their written order. The track keeps its label, its `why` and its
  place; the new track takes its `when`. Each of the two holds a wire at least.
  The new label is a name as the reader reads it, written as it reads, so that
  `t_ﬁx` is written `t_fix`, and free by that name: `a²`, which Python's
  identifiers don't take, is refused, and so is `t_ｏutn` where `t_outn` is
  bound.

The edits rewrite the references to the tracks that they change where the
reference means the same after, and are refused where it can't:

| Reference to a track | `merge`, of the lower track | `split`, of the track |
| -- | -- | -- |
| `within = [first, last]` | names the upper; refused where it covers one of the two and not the other, for any alternative of its first or its last | names the new track where it ends at the track on the new track's side, so that it covers both |
| `mirror_y`'s `about` | names the upper | refused: the axis would lie on one of two tracks |
| `top_to_bottom(...)` | refused where two of its things are of the two tracks, a track's wires or vias included, as one track's wires stand side by side; else names the upper, and joined with another list that then ends or starts with it (see [Orders](#orders)), both reasons in its `why` | written again beside itself for the new track, so that the order holds of both; each of the two goes from its track to the next thing on each side that it shares a layer with in a variant, leaving out those between; what stood on both sides of the track keeps its order, in a list without the track where neither of the two holds it; lists that then meet at a track are joined, as by a merge |
| `left_to_right(...)` | refused where one of its things is one of the two tracks and another is of the two, a track's wires or vias included, as the merged track would hold both; else as a `top_to_bottom` | the same |
| a column's `between_joins(col, a, b)`, of any frame | refused where it is between the two; else names the upper | names the new track where the column's joins with the track all go to it; refused where they go to both |

Gaps, `keep_clear`, `left_end` and `right_end` name bands, which no edit
changes, and a wire's or a via's label goes with its wire.

Under `mirror_y` and `half_turn` a track's image is another track, as a frame's
tracks pair (see [Symmetry](#symmetry)), and a move or a merge changes how they
pair. Under `mirror_x` a track is its own image, as is the track that a
`mirror_y`'s `about` names, so a split of one that holds a wire and that wire's
image leaves both without one. An edit of a track that has another as its image
is made with its image's edit, as one sequence, which `edit` checks whole, the
steps between unresolved: a move and its mirrored move, two merges whose merged
tracks are each other's images. A single edit is refused where the result leaves
a point without an image that the document gave one. `edit` knows a point by
what makes it, the join, end, column or row of the given text, which each edit
carries through, and by its words, the label that a merge removes read as the
upper's and the one that a split adds as the track's, never by its words alone:
a merge's points of the lower track read as the upper's, so that one that the
lower left without an image would stand for one of the upper's that the merge
leaves without one. A track's image is a variant's, by which tracks exist and
pair, `within` and `about`, and the caller reads it in each `Variant`'s symmetry
statements' judged lines.

An edit is of one scope's tracks (see [Subcells](#subcells)): the block's own
layout's, or a subcell's, which the edit names (`apply_in`, `edit_in`,
`stick_edit --subcell=NAME`). It finds its tracks by their labels in that scope,
and rewrites the references in that scope alone, as a name means one thing in a
scope: a merge in a subcell renames its lower track's references there, and a
track of the block's of the same label keeps its references. A split's new label
is free in its scope: none of its labels and formulas, nor a top-level formula,
which the scope may name.

`stick_edit` (`@ledare//ledare/layout/stick/frontend:stick_edit`) makes one edit
on a `.stk` file, in place with `--in-place` or to stdout, of the subcell's
tracks with `--subcell=NAME`:

```text
bazel run @ledare//ledare/layout/stick/frontend:stick_edit -- [--in-place] [--subcell=NAME] FILE move TRACK --above=OTHER
bazel run @ledare//ledare/layout/stick/frontend:stick_edit -- [--in-place] [--subcell=NAME] FILE merge UPPER LOWER --order=upper,lower,...
bazel run @ledare//ledare/layout/stick/frontend:stick_edit -- [--in-place] [--subcell=NAME] FILE split TRACK NEW --below --wires=2,3
```

Given a file alone, it reads the file's shape, as the formatter does, and knows
no block, so it makes the checks of the text alone: a merge's wires in each
variant, a split's steps that hold nothing, and the result's checks, are
`edit`'s, which a search makes, and `stick_check` checks the result in each
variant. A block drawn from its diagram has its own, `<block>_stick_edit`, which
gives it the block's schema and its built files on each of its PDKs, as
`stick_check` takes them, and it makes the edit on the diagram in the source
tree with `edit`: a merge's wires as the block stands them, and the result's
checks. Each variant of the block is checked by its own build, which draws it
from the edited diagram
([layout.md, Drawing a block from its stick diagram](layout.md#drawing-a-block-from-its-stick-diagram)):

```text
bazel run //blocks/<block>:<block>_stick_edit -- [--in-place] move TRACK --above=OTHER
```

A split's `--wires` counts the track's wires from 1.
