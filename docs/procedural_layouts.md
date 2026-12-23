<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Procedural layouts

A block whose layout needs a program states it as a Starlark file,
`<block>.stk.star`, which a Rust host evaluates in a build action: the block's
parameters, its schematic's circuit, the PDK's rules and its children's cells
in, the rows' declarations and the routing IR out, with no Python of the
block's. The script declares its rows, places them once, reads the placed rows
and the PDK's rules, and states its routing on them; the framework's drawing
step lowers it, as it lowers a stick diagram's ([lowering.md](lowering.md) says
what the lowering does with the IR). Its program is a function, `def layout():`,
which the host calls. This guide says how to write one.

## When a layout is a script

A block's layout is a stick diagram ([stick_format.md](stick_format.md))
wherever a diagram can state it: the diagram is data, which a reader reviews and
the edit tools and the routing view read. A script is for what a diagram can't
state: routes that the sizes choose between, read from the placed rows and the
PDK's figures, and constructions that a loop or a function says better than a
text that writes every thing out, as an image of one side made from the other. A
script reaches whatever a diagram reaches, children, subcells, frames and every
item of the graph that a diagram's expansion writes, as the escape hatch for
what a diagram can't say; it doesn't have a diagram's conveniences, tracks,
columns, joins and symmetry statements, and states the graph that they expand to
in the IR's own words, at more length. A block that places other blocks is drawn
from a diagram or a script, either of which places them in rows of cells
([Rows of cells](#rows-of-cells)), as the buffer's diagram does, and a block
draws its passives in rows of either. No layout is Python: what neither can say
is a gap of theirs to close.

## The file and its BUILD

The script is `<block>.stk.star` in the block's package. Its name says its
dialect: `.stk` for what it writes, the layout IR that a stick diagram's
expansion writes, though the script is no diagram, and `.star` the language,
which editors, GitLab and Buildifier read it by. A schematic script is Starlark
of another dialect, `<block>.schi.star`
([schematic_scripts.md](schematic_scripts.md)), so the name tells a reader which
host runs a file, and the build refuses a bare `.star`, or a `.schi.star`, as a
block's `layout`. Its first statement is a docstring that says what it draws.
The BUILD names it as the block's `layout`, told from a diagram by its
extension:

```starlark
ledare_block(
    name = "drawn",
    layout = "drawn.stk.star",
    parameters_message = "ledare.tests.script_layout_test.DrawnParameters",
    schematic = "drawn.schi.star",
    ...
    deps = [":drawn_py_pb2"],
)
```

A block's layout is its diagram or its script, one of them: a block whose BUILD
names both fails to build, saying why. A script that places other blocks names
them in `children`, as a diagram's block does, and the build gives their cells
to both its actions. The build gathers the descriptor set of the protos of the
block's code (`name_parameters_descriptors`), by which the host reads the
parameters, so the BUILD names the script alone. A variant of the block
(`ledare_variant`) draws with the block's script at its own parameters.
`@ledare//ledare/tests/script_layout_test:drawn` is Ledare's own fixture: a
matched pair over its tap, on both PDKs, with a variant, a parent drawn from its
stick diagram that places it as a row of cells, `placing`, two parents drawn
from their own scripts, `paired`, which places it twice as a mirrored row of
cells, and `stacked`, which stands two of its variant that abuts,
`drawn_abutting`, one above the other, their pins meeting, and a sweep.
`//blocks/voltage_divider:voltage_divider_procedural` is a block's: its units on
a row of resistors, joined by a choice of the PDK's, a chain of any length.
`//blocks/double_tail:double_tail_procedural` is another: the construction that
the double tail's pictures were drawn from, whose routes depend on the sizes.
Each is a block of its own over another block's schematic, spec and parameters'
message (`schematic = "double_tail.schi"`, with the double tail's code without
its layout's in its `deps`), as a procedural layout beside a block's diagram is,
a block's layout being one kind.

## Its program

**A script's program is `def layout():`,** a function of no parameters that
returns nothing, which the host calls once the script's top level has run. The
top level holds the script's functions and plain values: its docstring first,
then values that the reading words give (below) and its helpers, each of which
`layout()` calls or reads, as `turned_rc_script.stk.star`'s, abridged:

```python
"""What it draws."""

top = "m5" if pdk() == "gf180mcuD" else "m4"

def _strap(signal, layer, stops):
    """`signal`'s pin, a strap on `layer` from the cell's bottom edge to its top."""
    ...

def layout():
    """The rows, and each pin's strap."""
    place_rows([...])
    ...
    _strap("vss", top, [vss_rise, vss_joint])
```

Every word that declares, states or routes, `place_rows` and the rows' words
among them, runs in `layout()`, in a subcell's function ([Subcells](#subcells)),
which the host calls as it calls `layout()`, or in a function that either calls:
one that the top level calls, through a helper too, is refused at its call,
naming `layout()`, before its arguments are read. The reading words, `p()`,
`value_in`, `pdk()`, `rules()` and `matched_nets`, and the references
([below](#naming-what-the-schematic-names)), work at the top level and in
functions alike. The program is the module's own `def layout():`, a statement of
the top level: a script that defines no `layout`, one that binds the name
otherwise (a value, a lambda, a function that another makes, a `def` within an
`if`, or a second binding), and a `layout` that takes parameters (the script
reads the variant's by `p()`) are refused before the top level runs, at the
binding; one that returns a value (the host reads what the words recorded) once
it has run; each saying what to write. A value that a helper reads is the top
level's or the helper's argument: a name that `layout()` assigns is its own,
which no other function sees, so the double tail's `_supply` takes the placed
rows from `layout()`, and reads `r`, the top level's `rules()`.

## What it reads

A script reads these at its top level and in its functions alike:

- **`p()`** and **`value_in`**, the block's parameters, read as a schematic
  script reads them
  ([schematic_scripts.md](schematic_scripts.md#what-it-reads)): a
  `ledare.Length` as an int of nm, a field that isn't required and is unset as
  None.
- **`pdk()`**, the PDK's name, as a stick diagram's `pdk()`.
- **`rules()`**, the PDK's rules as Ledare draws by them: `grid`, in nm, and
  `width(layer)`, `area(layer)` in nm², `space(layer, other = None)`,
  `drawn_space(layer, other = None)`, `enclosure(layer, other)`, of `sides` and
  `ends`, `cut_between(below, above)`, of `name` and `size_nm`, and
  `snap_up(nm)` and `snap_down(nm)`. A layer that the PDK lacks fails at the
  call.
- **`matched_nets(net)`**, the schematic's pair of `net` and its image, of `a`,
  `b`, `capacitance` and `resistance`
  ([lowering.md, Optional schematic assistance](lowering.md#optional-schematic-assistance)).
- **`port_group(name)`** and **`part(name).port_group(group)`**, the schematic's
  ordered port groups
  ([Naming what the schematic names](#naming-what-the-schematic-names)).

Within `layout()` and a subcell's function alone, as the words that give them
run there, it reads the placed rows, the value that `place_rows` gives, and the
attributes of the handles that the routing's words give (below).

Nothing else: no file, clock or environment, no circuit beyond `matched_nets`
and the port groups, and no result of the lowering, which runs after the script,
in the drawing's action. Starlark's own functions are there; f-strings, `print`,
`struct`, `json` and `load` aren't. `/` divides two ints to a float, `3 / 2` to
1.5, and `//` to their floor, 1. `//:format` leaves `/` as it is, as
buildifier's fix of its integer-division warning would write `//` and change
what the script means, but its check warns of a `/` between ints: write
`float(a) / b` for a true division, or `a // b` for a floor. So a script can't
list its circuit's devices, nor read which net each one's terminals are on: it
names its rows' devices as its schematic names them, as a diagram does, and
where the schematic makes the names by a rule, the script states the rule again.

## Naming what the schematic names

What the block's schematic names is written as a **reference**, which says what
kind of thing it names, as in a diagram:

| Word | Names |
| -- | -- |
| `net("inp")` | a net of the block's schematic by its one name (`net("M1.d")` too); another terminal or port on it is refused with the name to write |
| `term("M1.d")` | a terminal of a device of the schematic |
| `port("X3.y")` | a port of an instance of the schematic |
| `part("M1")` | a device or an instance of the schematic, or by its path one inside a placed block, `part("X1/M1")`, where a word takes one |
| `port("inp")` | a port of the block, which its schematic declares. `port(member.net)` names it from its net. A subcell has none: its interface names the nets that leave it, `net("tail")` |
| `port_group("bits")` | an ordered port group of the block's own schematic |

A net, a part, a part's terminal or port and a port group are looked up in the
block's schematic at the call, in a subcell's function too, and one that the
schematic hasn't is refused there. The block's own port is looked up by the
interface that takes it. A string where a reference belongs is refused with the
reference to write, and so is a reference of another kind.

A reference is a value: it goes in a list, a tuple or a dict, is a dict's key,
and is passed to a function or to `subcell(...)`. Its `name` is its spelling,
for names built from it, `via(signal.name + ".drop", ...)`, and for sorting. Two
references of one kind and name are equal however a script got them, and `==`,
`!=`, `in` and `not in` between a reference and a string are errors, so
`contact.net in ["vdd", "vss"]` is refused where it would always be false: write
`contact.net in [net("vdd"), net("vss")]`. A dict of strings has no entry for a
reference, so its `get` gives its default.

What the host gives a script names nets and ports by references too:
`matched_nets(net("inp")).a`, the `net` of a route point, of a placed pin and of
a port group's member, and a member's `port`. A script passes them on as they
are: `gate(pair, inputs.a)`.

A port group's reference holds its members in the order that the schematic
declares them, to loop over, index, slice and count:

- **`port_group(name)`** gives the block's own, each member with its `name`, its
  `net`, `direction`, `role`, `complement` and `group`.
- **`part(name).port_group(group)`** gives those of a block that the schematic
  places, each with the child's own `name`, `direction`, `role`, `complement`
  and `group`, the `net` of this schematic that the port is on, None where it is
  open, and its `port`, `port("X1.b0")`. Placement and mirroring change neither
  the group nor its order, and two ports tied to one net are two members.

Both work before `place_rows` too. A group that the block hasn't is refused,
naming those that it has.

These stay strings: the names that a script gives its own things, a row's
pattern, the keys of placed metal (`"ground.rail"`, `"m1.d.sd.2"`), and a pin's,
a landmark's or a child's port group's name.

## The rows

Before the rows are placed, a script declares them with Stick's words, each
giving a value that states nothing until `place_rows` takes it. A row's name
comes first, as Starlark can't see the name of the variable that holds it. Every
other word that speaks of a row or a frame takes that value and refuses its
name. So a row is bound before its first use, a helper takes a row as an
argument, and a script that computes its rows keeps them in a list or a dict.
The value's `name` builds other names, as `via(pair.name + ".drop", ...)` does,
and a placed pin is still named by a string, `"ground.rail"`. The words are:

| Word | By position | By keyword |
| -- | -- | -- |
| `row` | the row's name, its pattern | `sd`, `dummies = 0`, `butted = False` |
| `rail` | the row's name, its net | `contact_rows = 1`, `width = None`, `ring = None` |
| `resistors` | the row's name, its pattern | `tap`, `turned = []` |
| `capacitors` | the row's name, its pattern | `contacts`, `turned = []` |
| `capacitor_units` | the row's name, its pattern | `legs`, `turned = []` |
| `diodes` | the row's name, its pattern |  |
| `cell` | the row's name, its one cell, `part("X1")` or a subcell's call | `mirrored = False`, `turned = 0` |
| `cells` | the row's name, its pattern of instances or a list of its cells | `mirrored = []`, `turned = []` |
| `least_gap`, `exact_gap` | two neighbouring rows or frames, nm or None |  |
| `frame` | the frame's name, a list of its rows, from the top down | `gaps = []`, `images = []` |
| `place_rows` | a list of the rows, from the top down, or of frames, left to right | `gaps = []`, `align = None`, `images = []` |

A pattern is the rows' own, `"M1 | M2"`, `|` the axis, with its marks between
neighbours, `~`, `/` and `.` ([layout.md](layout.md#rows)), as Python's and a
diagram's; a row's name is a name as Python reads one. A region that the rows
draw without a contact has none for `contacts` to give: `contacts` on its net is
refused, naming the region, its two transistors and the `.` that keeps its
contact ([layout.md](layout.md#when-a-layout-fails)). `turned` is a diagram's: a
dict of each unit to its counterclockwise turn, `{part("R0"): 180}`, or a list
of units each turned a half. A row of resistors also requires `tap`, `"down"` or
`"up"`, which puts its body tap below or above its strips while keeping
`turned`'s terminal orientations. A resistor turned a half stands upside down,
and one turned a quarter, 90 or 270, lies across, its ends at its left and its
right; a mirrored row's pair is turned a quarter both or neither. A capacitor
turns 90, 180 or 270, the side of its cuts that `contacts` states turning with
it ([stick_format.md, Passive rows](stick_format.md#passive-rows)):
`resistors("loads", "R1 | R2", tap = "down", turned = {part("R1"): 90, part("R2"): 270})`,
`capacitors("cap", "C1", contacts = "left", turned = {part("C1"): 90})`, as
`ledare/tests/turned_passives_test`'s `turned_rc_script` draws them. A row of a
diode holds one diode of the schematic, drawn with its own tap as a diagram's
`diodes` draws it
([stick_format.md, Passive rows](stick_format.md#passive-rows)), and takes no
keyword: `diodes("guard", "D0")`. Its tap's rail is the row's rail, the diode's
terminal in the substrate or the n-well, `guard.rail` among the placed contacts,
which a script joins as it joins a row of resistors' body, and its other
terminal a passive terminal, `guard.D0.c` of an N+ diode (the host's fixture
`diodes_rows.stk.star`, on each PDK, and
`@ledare//ledare/tests/script_layout_test:diode_row`, drawn through the build's
actions, its DRC and its LVS). A row of capacitor units is a script's word, and
a diagram's too ([Rows of capacitor units](#rows-of-capacitor-units)). **The
rows are placed once:** `place_rows` places them by the rows' own placement,
with the inputs that the schematic's intents and the statements before it give,
checks their pairs against the schematic's, and gives the placed rows, whose
`contacts` are every contact of them by name, a transistor's (`pair.outn.sd.2`),
a tap row's rail (`ground.rail`), a passive terminal (`chain.R0.a`) or a cell's
pin (`pair.X1.inp`), each with `name`, `net`, `layer` and `rect`, `rect` one of
`x0`, `y0`, `x1`, `y1`, `cx` and `cy` in nm. A word that reads the rows before
it, a row's word after it, a row that no `place_rows` takes and a second
`place_rows` of one layout, the block's own or a subcell's, are errors at their
calls. `allow_min_space` of `"poly"` or `"diff"`, which the rows draw by, comes
before it.

**Frames stand side by side** where `place_rows` is given frames in place of
rows, as a diagram's frames stand ([stick_format.md](stick_format.md)), placed
by `place_rows`:
`frame(name, rows, gaps = [...], images = [...], mirrored_fill = ..., axis = ...)`
declares a frame, its rows from the top down with the gaps between them, any
top-to-bottom row image pairs, and whether its strip of the fill is mirrored top
to bottom and about what (below), which states nothing until `place_rows` takes
it, and `place_rows` takes two frames or more, left to right, each placed about
an axis of its own, the gaps between neighbouring frames in its `gaps`, each
given the two frames, and `align`, where they stand level: `"top"`, `"bottom"`,
or a tuple of rows, one of each frame, left to right, each a rail (tap row or
resistor/diode body rail), a single-subcell `cells` row whose subcell records a
horizontal axis (`mirrored_fill(axis = ...)` or a stick subcell's `mirror_y`,
not quarter-turned), or a self-image passive row declared in
`images = [(r, r)]`, standing level at their horizontal axes (whose `2 * y`
coordinates must agree modulo `2 * grid`). Placement spaces frames side by side
by their rows' drawn shapes, not by the boxes that `exclude_fill` statements
draw, so where two frames carry separate statements whose drawn boxes stand
nearer than the PDK's fill-exclusion space (DE.4 on gf180mcuD), `finish` refuses
them; widen the gap between the frames in `place_rows`' `gaps`.

**Row images** (`images = [...]` on `frame`, or on a single-frame `place_rows`)
state that two rows of a capacitor, of capacitor units or of resistors of that
frame are each other's top-to-bottom images, writing the same
`DeclaredFrame.images` that a stick diagram's `mirror_y` or `half_turn` writes
([layout.md, Rows of resistors and of a capacitor](layout.md#rows-of-resistors-and-of-a-capacitor)).
Each entry is a 2-tuple `(upper, lower)` for `"mirror_y"`, or a 3-tuple
`(upper, lower, kind)` with `kind` one of `"mirror_y"` and `"half_turn"` (order
of the two rows doesn't matter; a row of a capacitor may also be paired with
itself as the middle band of an odd number, while two paired resistor rows must
be distinct rows without a `|` whose `tap` sides are opposite). `images` on
`place_rows` of frames (each frame states its own), `"mirror_x"` (a row of
capacitor units or of resistors uses `|` for a vertical axis), unknown rows,
rows of different or non-passive kinds, a resistor row paired with itself, with
a `|`, or two resistor rows with the same `tap` side (naming which row's `tap`
to flip for inward or outward taps), duplicate or conflicting pairs, and pairing
two different rows inside a multi-frame subcell, under `"half_turn"` inside a
subcell (a half turn turns across x as well as y, not a horizontal reflection),
or inside a single-frame subcell that has not called `mirrored_fill(...)` before
`place_rows(...)` are refused at the call. Each pair is held as two rows that
are images of each other as drawn, about their own midline: the keyword places
no row, holds no gap equal, and states nothing of a frame-wide axis, wires, or
cell fill. (In a subcell that calls `mirrored_fill()`, where a gap that the
lowering chooses moves the axis, the lowering stands the innermost pair's
midline on the grid, and with it that of each pair placed about the same
height.) Where rows either side of a rail must stand at equal distances the
script states `alike`, its wires' symmetry with `image` or `correspondence`, and
top-to-bottom fill with `mirrored_fill()`, or of a frame among several with
`frame(..., mirrored_fill = True, axis = ...)`, which may take the frame's
`images` as its axis height. The host writes declarations.proto's frames, each
named, with the frames' `gaps` and `align`, each stated gap with its source, the
script's file and the line of its word's call, as Stick's front end writes a
diagram's, and each frame's name and place, so that a report of the lowering
places a frame's offset, `$frame.<name>`, at its `frame`'s call and the calls of
the script's functions that made it (`drawing/frames_conflict.stk.star`); a
diagram's index of its frames' tracks and columns is its own, as a script has
none. A row's name is the rows' own across the frames, a frame's the frames'
own, so a frame may be named as one of its rows, as a diagram's front end names
a frame without a label by its top labelled band. One frame, rows and frames in
one list, a row in two frames or in a frame and the list, `align` left out of
frames or given of rows, a frame that no `place_rows` takes, and
`mirrored_fill()` of frames, which a frame among several states of itself
instead (`frame(..., mirrored_fill = True)`), are refused, at their calls or
once the script has run; a frame's name and its rows the rows' crate checks, as
Python's `frame` does. **A matched group's centroids** are held as Stick's
expansion holds a diagram's, by the one check that both make, once the script
has run: a group that asks for a common centroid or equal second moments, whose
members stand on the two sides of a gap that the lowering derives, between rows
or between frames, in unequal shares, is refused at its first member's row, as
the gap could move their centroids apart, but where the gaps that `alike` holds
equal move them back together (Holds). A group of two members of one size (one
cell, one unit's width and length, as many units), each in a single row of its
own, isn't judged: its centroids are apart whatever the gaps, which the matching
test reports, and a gap changes both members' second moments alike. The check
holds the centroids, not the second moments: where widening a gap moves the
places on one side of it whole, with a group's members in equal shares among
them, each member's second moment about the group's centroid along the motion
changes by an amount that depends on where its places that move stand, along the
motion, against those that stay, so the gap can change the difference between
members whose places stand differently, which the matching test measures at each
size that it draws. A gap between rows of one frame pinned with `exact_gap`
moves nothing. Rows that each stand every member's places at one height and in
its share keep the members' second moments across the rows equal whatever the
gaps, not those along the rows, which the rows' order and spacing set. A row
counts a row of transistors' places, a row of capacitor units' and a row of a
capacitor's units, and a row of cells' subcells' units of each capacitor and
fingers of each MOSFET (Subcells). It counts no row of resistors, so it holds no
group of resistors, in one layout or across subcells. The host's fixture
`frames.stk.star` places two:

```python
left = frame("left", [row("pair", "M1 M2", sd = "up"), rail("ground", net("vss"))])
tail = row("tail", "M0", sd = "up")
bottom = rail("bottom", net("vss"))
right = frame(
    "right",
    [
        rail("top", net("vdd")),
        row("loads", "M3 M4", sd = "down"),
        tail,
        bottom,
    ],
    gaps = [least_gap(tail, bottom, 200)],
)
place_rows([left, right], gaps = [least_gap(left, right, 500)], align = "bottom")
```

A frame among several may hold rows of cells, and so subcells, as a diagram's
does: the rows' placement places them as one frame's rows, about its own axis,
their cells' shapes keeping the frames apart, and a frame of rows of cells
aligns at a tap row that it holds, at a single-subcell `cells` row whose subcell
records a horizontal axis, or at its top or bottom
([layout.md, Frames side by side](layout.md#frames-side-by-side)). A `meet`
joins two rows of one frame's list, and a `line_up` lines up two rows of one
frame's list, and the host refuses either whose rows stand in two frames
(`cells_frames.stk.star`, `cells_line_up_frames.stk.star`), as the placement
does.

A frame's `axis` is what establishes its axis height: a rail of the frame, the
name of a `mirror_y` correspondence, or a row of cells of the frame that places
a subcell alone whose own layout establishes a top-to-bottom axis, whose cell
records the height, which the placement moves into the frame; one that turns its
subcell a quarter, which lays the subcell's axis across, or places none or other
cells beside it, is refused at the call, and one whose callee's own layout
declares no top-to-bottom axis (a wrapper without its own
`mirrored_fill(axis = ...)`) is refused at the host before drawing. A subcell's
script of one frame's `mirrored_fill()` takes `axis` alike, a rail, a `mirror_y`
correspondence's name or a row of cells, held to the rows once the script has
run — in a subcell, single-frame `mirror_y` `images` pairs (never `half_turn`)
are checked alongside an explicit `axis` (or used alone when `axis` is omitted),
refusing disagreement before writing `Geometry.twice_axis_y` (see
[layout.md, Fill](layout.md#fill)); in a flat multi-frame block layout, a
frame's `images` (including `half_turn`) supply its midpoint axis height as
before. Call `mirrored_fill(...)` before `place_rows(...)` when the subcell
pairs passive rows with `mirror_y` `images` so the plan records its own
top-to-bottom flag (`Part.top_to_bottom`) and placement-checked passive pairs
(`Part.top_to_bottom_devices`, tracked apart from explicit vertical `|` pairs in
`Part.left_to_right_devices`, with no borrowing an unpaired vertical axis for
unmirrored pairs); `mirrored_fill(...)` alone never credits unmirrored
transistor rows and is never inherited by a wrapper from its callees. The
block's own layout of one frame mirrors its fill about its drawn box's middle
row, which reads no source, and refuses `axis` once the script has run, as Stick
refuses a `mirror_y`'s `axis` there.

## Rows of cells

A block that places other blocks places them in rows of cells, as a diagram does
([stick_format.md, Rows of cells](stick_format.md#rows-of-cells)), each placed
as the cell that its block's own layout drew. `cell` declares a row of one cell,
an instance of the schematic, `cell("comparator", part("XC"))`, or a subcell's
call ([Subcells](#subcells)), mirrored left to right by `mirrored = True` and
turned counterclockwise by `turned`, 90, 180 or 270. `cells` declares a row of
several: the schematic's instances of its pattern, `|` its axis where it is
mirrored, `mirrored` a list of the parts mirrored left to right and `turned`
each one's turn, as a row of resistors' (`turned = [part("X2")]` turns X2 a
half). The pattern may be a list of the row's cells instead, left to right, each
a part or a subcell's call, and `"|"` the axis of a row of the schematic's
instances: `[part("XP"), "|", part("XN")]` writes what `"XP | XN"` does
(`cells_list.stk.star`), as `@ledare//ledare/tests/script_layout_test`'s
`paired_list` draws `paired`'s row. The block's BUILD names the blocks in
`children`, and the build gives each child's cells to both the script's actions;
an instance that a row of cells declared before places is refused at the call.
The parent fixture `paired` places `drawn` twice, X1 mirrored:

```python
pair = cells("pair", "X1 | X2", mirrored = [part("X1")])
place_rows([pair])
```

A row of cells' pins are its contacts: `contacts(row, net)` gives a route point
at each of its cells' pins on the parent's net `net`, left to right, read
through the schematic's connections, and
`route_point(name, source = "pair.X1.inp")` one at a pin by its name in
`place_rows`' value. `land` lands on one by a via up from its metal, which the
lowering holds within the pin, as a diagram's join does, a pin a via's pad wide;
`segment` and `image`'s `attach` and `about` take one as any route point; and
`access` and `collect` take one whose metal is a lane, as the lowering holds an
escape on a pin's own metal anywhere across the pin that the escape's end fits:
a pin as wide across as the escape's end on it, its layer's least width, at one
place, as `drawn`'s pin columns are on gf180mcuD, which the fixture `stacked`
collects and accesses; or a wider pin, as `drawn`'s 330 nm columns are on
sky130A, anywhere across it, where another net's metal beside the pin keeps the
escape's landing to the side of that metal that it leaves clear, and refuses
metal that leaves it neither side. A pin narrower than the escape's end takes no
escape, which the drawing refuses ("native access window is narrower than its
escape pad"), and is landed on instead. A cell's rail pin, one that spans its
cell from edge to edge on its own layer, is continued as a tap row's rail is, by
a segment with `continues = True` on its layer from a route point at it, one way
from each point: each end of a rail that is continued is a route point of its
own, `route_point(name, source = pin, continues = True)`, as each end of a
diagram's rail is a node of its own, and a second continuation from one route
point is refused at its call. Each piece that continues a cell's rail is
declared in the returned `interface(exports = [...])` as its own pin or combined
with `union(...)` or `expose(port(...), pins = {...})`: the rail is its child's
metal, which no pin of the block's covers, whereas a tap row's rail is the
block's own metal and its pieces can be combined into one exported pin with
`union(...)` (or `run(...)`). `gate` refuses a row of cells, which has no gate
straps. A cell's pin enters the graph with the first thing that meets it, so one
that nothing meets and nothing exports or forwards in
`interface(exports = [...])` is refused after the run, and one that only
`interface(...)` forwards is no node that an order can name: an order names its
support, `support(pin)`, the pin's route point as the rows place it, as Stick's
expansion orders a column against a cell's pin ([Holds](#holds)). Forwarding a
child port or checked child pin in `interface(exports = [...])` (by
`forward(port("X1.vdd"))`, or by giving a placed pin or a contact's route point
to `expose(port(...), ...)`) copies its metal as the block's port where the rows
stand once the graph is lowered, so the script chooses which child pins it
forwards. `paired` lands each net's pins on m4, X2's routes the image of X1's,
and exports the pin of each child's ground port as a named pin of its own:

```python
lands = [land("%s_land%d" % (signal, i), contact, top = "m4") for i, contact in enumerate(left)]
...
vss_pins = contacts(pair, net("vss"))
return interface(
    exports = [
        expose(port("in"), across_in),
        expose(port("out"), across_out),
        expose(port("vss"), pins = {"pin_0": vss_pins[0], "pin_1": vss_pins[1]}),
    ],
    requires_from_parent = [
        connect(port("vss"), any_of = ["pin_0", "pin_1"]),
    ],
)
```

Every `layout()`, and every subcell that exports, returns its
`interface(exports = [...], ...)`, whose entries are a diagram's
([stick_format.md, What a layout offers and asks](stick_format.md#what-a-layout-offers-and-asks)):
`expose(port("out"), access)` gives one port its metal, a segment, a route
point, a placed pin, `run(...)` or `union(...)` of several;
`forward(port("X1.vdd"))` hands on a child's port, with its pins, as the port of
its net; and `forward_group(part("X1"), "supply", without = [...])` each port of
a child's port group.

A placed cell is looked up by its part or its subcell's call in the value that
`place_rows` gives. An instance's pins are its ports':
`placed.cell(part("XC")).port("vdd").pin("left")` is the pin `left` of the
child's port `vdd`, `.pin()` its only one and `.pins` all of them. A port's and
a pin's names are the child's, strings. A subcell has no ports, and its pins are
of the block's nets: `placed.cell(subcell(pair)).pin(net("vdd"), key = "left")`,
or without `key` its only one there. Each pin has its `net`, `layer` and `rect`.
A `route_point`'s `source` takes one, and so do `expose`, `midline` and the
interface's guarantees.

Before `place_rows`, which takes every one stated before it, three statements of
Stick's speak of rows: `line_up` and `meet`, with the words that name their sets
of pins, of rows of cells alone, and `exclude_fill` of rows of cells and passive
rows:

| Word | By position | By keyword |
| -- | -- | -- |
| `contact_set` | a row of cells or a half of one, a net | `only`, `without`, `key` |
| `left`, `right` | a mirrored row |  |
| `line_up` | two `contact_set`s, `a` of the row that stands and `b` of the row that moves |  |
| `meet` | two `contact_set`s, `a` of the row above and `b` of the row below |  |
| `exclude_fill` | rows of cells or passive rows, one or more | `why` |

- **`line_up(a, b)`** moves `b`'s row, or `b`'s half of a mirrored row with its
  image, across so that the middle of its pins stands at the middle of `a`'s, a
  set's middle halfway between the middles of its leftmost pin and its
  rightmost, the move rounded towards zero to the grid, and joins nothing: the
  script's own routing joins the pins. Its rows stand in one frame's list, in
  either order, with rows between or not and their gap any gap; `b` is a half
  where its row has an axis; the two sets are of one net, of two rows, and a set
  may stand in several statements. The host refuses at the call a whole row with
  an axis as `b`, two nets and a row lined up with itself, and at `place_rows` a
  row that its list doesn't hold or rows of two frames, each at the statement,
  saying what to write; the rows' placement refuses the rest, as for a diagram
  ([stick_format.md, Rows of cells](stick_format.md#rows-of-cells)).
- **`meet(a, b)`** is a `line_up` whose pins touch, and joins its two sets of
  pins by touching: the rows' placement moves `b`'s row, or `b`'s half of a
  mirrored row with its image, across so that its pins stand under `a`'s, pin
  for pin, and the drawing checks that they touch. `a`'s row stands right above
  `b`'s in `place_rows`' list, and their gap is pinned at 0,
  `exact_gap(upper, lower, 0)` in `place_rows`' `gaps`, else the meet is refused
  saying what to write; `b` is a half where its row has an axis,
  `contact_set(left(arrays), net("topp"))`; the two sets are of one net, and two
  `meet` statements on the same row and net must share no pin (distinct filtered
  sets on the same row and net are allowed, whereas identical sets, a whole row
  and one of its halves, or overlapping filters are refused).
- **`contact_set(row, net, only = ..., without = ..., key = ...)`** names the
  pins on `net` of a row of cells (or `left(row)` / `right(row)`). On a row of
  schematic instances (no subcells), `only = [port("X3.y"), ...]` selects only
  the pins of the listed ports and `without = [port("X3.y"), ...]` excludes
  them, where `pin(port("X3.y"), key = "left")` lists one named pin of a port;
  lists must be non-empty without duplicates, every named port must be on `net`
  and of an instance in the row or half, and `without` must leave at least one
  pin. `key = "left"` takes the pin of that name, an optional one too, of every
  port of the set, each of which must have it. It is the one filter of a
  subcell's row, which has no ports to list. A set takes one of the three
  keywords at most, and so does `contacts(row, net, ...)`. Displayed sets
  (`str(contact_set(...))`, meet names, and diagnostics) list the filter's pins
  in lexicographical order rather than the order written.
- **`exclude_fill(row, ..., why = ...)`** excludes foundry fill from the named
  rows of cells and passive rows for the reason `why`: their areas merged over
  the gaps between them, where the rows' placement keeps no fill marker's space,
  nor a fill exclusion's between two passive rows of one statement, neighbours
  or not, where no row of cells stands between them: so two capacitor rows
  either side of a rail stand as near as their other rules allow, and a grouped
  row of cells can stand its cells closer side by side when the fill-exclusion
  space would otherwise govern the seam (shifting its pins across relative to
  ungrouped rows that still keep that space). Each row is named at most once
  over the script's calls, declared before it; of frames side by side, a
  statement's rows stand in one frame, as the rows' placement refuses one whose
  rows stand in two
  ([layout.md, Frames side by side](layout.md#frames-side-by-side)); a
  capacitor's rows of units may be split across several `exclude_fill`
  statements (keeping DE.4's 20 µm between groups on gf180mcuD) or some left
  unnamed, each unit keeping its own exclusion. Where a statement's merged
  exclusion as placed already exceeds the PDK's area limit (GF180MCU's DE.3,
  15,000 µm²), `place_rows` refuses it early before lowering runs, leaving
  cross-row cell merges across free gaps, spans across gaps that lowering may
  trade, and excesses created when lowering widens a gap to `finish`. A
  statement that names passive rows draws one bounding box covering them, so
  where another statement's passive row stands between its first and last named
  passive rows in one frame, the host refuses it at the statement before
  drawing; mixed placed-block and passive spans and blocks-only statements
  (which draw bridges that may leave an intervening row untouched) are left to
  `finish`, which decides from the drawn areas and refuses any statement area
  overlapping or touching another statement's exclusion or an unnamed placed
  block's stated exclusion.

The host's fixture `cells_dac.stk.star`, on the rows' fixtures' DAC, places a
comparator above a mirrored pair of arrays that meet it:

```python
comparator = cell("comparator", part("XC"))
arrays = cells("arrays", "XP | XN", mirrored = [part("XP")])
meet(contact_set(comparator, net("topp")), contact_set(left(arrays), net("topp")))
meet(contact_set(comparator, net("topn")), contact_set(right(arrays), net("topn")))
exclude_fill(arrays, why = "the arrays' areas, merged over the gap between them")
place_rows([comparator, arrays], gaps = [exact_gap(comparator, arrays, 0)])
```

Its fixture `cells_line_up.stk.star` lines the arrays up under the comparator's
inputs instead, their gap unpinned, which joins nothing:

```python
line_up(contact_set(comparator, net("topp")), contact_set(left(arrays), net("topp")))
place_rows([comparator, arrays])
```

A script writes what a diagram's expansion writes of these
(`@ledare//ledare/layout/stick:procedural_comparisons_test` holds `cells_dac` to
a diagram of the same rows, its pins passed through, meets, fill's exclusions
and graph, and `cells_line_up` to one of line-ups, which write no meet), so the
drawing places and draws them as a diagram's;
`@ledare//ledare/tests/script_layout_test`'s `lined_up` draws the cell that
`@ledare//ledare/tests/stick_block_test`'s `lined_up` diagram draws, a narrow
row lined up under a wide row's end. A row of cells may place a part of the
block's own layout instead, drawn apart: a subcell (below).

## Rows of capacitor units

An array of capacitor units is drawn as rows of units, which a script computes
where its rows follow from its bits; a diagram writes fixed rows of units with
the same word ([stick_format.md, Passive rows](stick_format.md#passive-rows)),
whose expansion writes each foot's stub, via and order that a script writes by
hand, held to the same rule:
`capacitor_units(name, pattern, legs = "down", turned = {...})` draws one unit
of the capacitor named at each place of `pattern`, `-` at an empty place, each a
top plate on a bottom plate of its own with a leg of the bottom plate's metal on
the `legs` side, towards the channel below or above the row; its places at one
pitch, centred on the axis by them, rows of as many places column over column
([layout.md, Rows of capacitor units](layout.md#rows-of-capacitor-units)). Its
pattern takes at most one `|` for a vertical axis (e.g. `"C1 | C2"`,
`"C1 C1 | C2 C2"`, or `"C1 C2 | C1 C2"` over `"C2 C1 | C2 C1"` for a symmetric
common centroid): halves must have equal lengths, `-` mirrors `-`, a pair's
units are turned a quarter both or neither, the row's axis and its units'
plates' middles must lie on the grid so every leg mirrors across x = 0, and
every unit of a capacitor must have units of one capacitor as its images across
every row that draws it. Two rows of units with legs on opposite sides can also
be paired top to bottom with `images` on `frame` or single-frame `place_rows`
(`(upper, lower)` for `"mirror_y"`, `(upper, lower, "half_turn")` for
`"half_turn"`), or combined with `|` when both agree;
@ledare//ledare/tests/capacitor_units_test's `pair_*` fixtures exercise both
forms on both PDKs. A capacitor's units together are as many as its multiplier,
in rows of units alone, which `place_rows` checks; where subcells draw it in
part, a layout's rows hold as many as its own count of them (Subcells, below).
`contacts(row, net)` gives a net's route points in the row, left to right: each
unit's pad over its top plate, `a`, on the top plates' net, and its leg's foot,
`b`, on its bottom plate's; `place_rows`' value names them
`<row>.<capacitor>.<a or b>.<k>`. Before `place_rows`, `exclude_fill` names the
passive rows whose units' fill exclusions merge into one box (needed on
gf180mcuD where unmerged NDMY shapes stand nearer than DE.4's 20 µm space), or
splits an array's rows across several statements so each merged NDMY shape stays
under gf180mcuD's DE.3 15,000 µm² limit while keeping DE.4's 20 µm between
groups; a matched group split across 20 µm gaps falls short of the matching
test's 5 µm compactness tolerance and lists that shortfall in its exceptions
file. A channel between rows whose members stand in them in unequal shares is
pinned (`exact_gap`), as the centroid guard counts a unit row's places, a row of
a capacitor's units, and a row of cells' subcells' units (Subcells, below).

**A foot is left by a stub to a via that an order holds beyond the row's bound,
next to it.** The lowering takes the pad and the plate that the stub joins as
one conductor, so the order is what holds the pad the plate's space from the
plate as the PDK's decks take it. After the run, each segment from a foot ends
at a via, or at a point where a via stands whose stack takes the bottom plates'
metal, at an end or within it, that one order names right after or before the
row's `bound`, the via itself or a segment that ends at the via or at the point
that it stands at; of its things' shapes with their pads (no `own`), from the
top down, the via below the bound where the legs leave down, above it where they
leave up, on every layer or on the bottom plates' metal. Else the segment is
refused, saying which it misses. The lowering holds apart only an order's
neighbours, each two by the space of the metal that both stand on, so a thing
between the bound and the via, a shield on other metal, holds nothing on the
plates'. The check is stricter than the lowering where a chain of neighbours
would hold that space, metal by metal, through things that stand on the plates'
metal: it refuses the chain, and the script orders the via, or its segment, next
to the bound too. A via at a foot, and an access or a collector of one, are
refused at their calls. The fixture's script,
@ledare//ledare/tests/capacitor_units_test's `units.stk.star`, gives each piece
of each track an order of its own, and the tracks one together, abridged:

```python
upper = capacitor_units("upper", p().upper, legs = "down")
lower = capacitor_units("lower", p().lower, legs = "down")
exclude_fill(upper, lower, why = "the units' own exclusions, merged ...")
placed = place_rows([upper, lower, rail("tie", net("vss"))], gaps = [exact_gap(upper, lower, p().channel)])
for k, foot in enumerate(contacts(upper, net("b1"))):
    landing = via("upper.b1.via%d" % k, bottom = plate, top = above_plate)
    segment("upper.b1.stub%d" % k, foot, landing, layer = plate, direction = "down")
...
top_to_bottom(bound(upper), track_b1, name = "upper.b1.held0")
top_to_bottom(bound(upper), track_bd, name = "upper.bd.held0")
top_to_bottom(bound(upper), track_b1, track_bd, bound(lower), name = "upper.channel")
```

## Subcells

A script draws parts of its block apart, as subcells, as a diagram does
([stick_format.md, Subcells](stick_format.md#subcells)): a subcell is a call of
a function of the script's top level, `subcell(name)` of `def name():`, or
`subcell(name, ...)` with arguments (below), which a row of cells places,
`cell("row", subcell(name))`; alone in its row, or, where it has no axis of its
own and draws no member of a pair, among other cells (below). Its function draws
it as `layout()` draws the block: it declares and places its rows, routes them
and exports its pins. It has no schematic, module or target of its own, its
devices and nets being its block's, and it places subcells of its own as the
block does, the calls a tree whose levels the block's `subcell_depth` bounds.

For a large layout, use these calls to divide the routing into separate
lowerings within one block. See
[Partitioning a large array](#partitioning-a-large-array) for choosing and
measuring the cuts.

`@ledare//ledare/tests/script_layout_test`'s `drawn_cut.stk.star` draws the
fixture's pair apart, abridged:

```python
def pair():
    """The pair's rows and routes, M2's the image of M1's, and its interface."""
    place_rows([
        row("pair", "M1 | M2", sd = "down"),
        rail("ground", net("vss")),
    ])
    ...
    return interface(
        exports = [
            expose(net("inp"), gate_column),
            ...
        ],
    )

def layout():
    """The pair's subcell, mirrored, with each net that leaves it exported."""
    core = cell("core", subcell(pair), mirrored = True)
    place_rows([core])
    return interface(
        exports = [
            expose(port(signal), contacts(core, net(signal))[0])
            for signal in _NETS
        ],
    )
```

- **A subcell is told by its call.** A function that `subcell` is given is a
  subcell's, any other a helper, and `cell` refuses the function itself with the
  call to write. The host knows it by its value, the one that the top level's
  own `def` bound, never by its name alone, as the host's words stay bound in
  the module under theirs: a lambda, a function defined within another, one
  whose name the top level binds otherwise too, a word of the host's or of
  Starlark's (`subcell(row, ...)`) and `layout` itself are refused at the call,
  each saying what it is.

- **A subcell with arguments is a call,** `subcell(fn, *args, **kwargs)`, which
  binds `fn` to plain values, None, a bool, an int within a signed 64 bits, a
  finite float, a str, a reference, or a list or a tuple of those that holds no
  list or tuple, and which a row of cells places, as an array places its cells,
  each call a cut of its own. `@ledare//ledare/tests/script_layout_test`'s
  `sliced.stk.star` draws three transistors so, `unit(i)` each, which `slice(i)`
  places, three calls of each, the middle slice mirrored, abridged:

  ```python
  def unit(i):
      """Mi over its tap; its gate's, its drain's and its ground's columns its pins."""
      place_rows([row("m", "M%d" % i, sd = "down"), rail("ground", net("vss"))])
      ...

  def slice(i):
      """The call of `unit` with the same index, alone in its row of cells."""
      place_rows([cell("unit", subcell(unit, i))])
      ...

  def layout():
      middle = subcell(slice, 1)
      place_rows([
          cell("top", subcell(slice, 0)),
          cell("middle", middle, mirrored = True),
          cell("bottom", subcell(slice, 2)),
      ])
      ...
  ```

  `subcell` checks its call where it stands: each argument a plain value, as the
  part that carries it to the subcell's own run holds it, each keyword a name as
  Starlark reads one, and the arguments bound to the function's parameters by
  Starlark's rules, each refusal naming the argument or the parameter. A value
  beyond those limits is refused there: a float that isn't finite (NaN equals
  not even itself, so no call of it is one call), a list that holds a list, a
  keyword that is no name, `**{"a.b": 0}`. Two calls that bind the same values
  to the same parameters are one call, `subcell(slice, 1)` and
  `subcell(slice, i = 1)`, and, of `def slice(i = 0):`, `subcell(slice)` and
  `subcell(slice, i = 0)`, as the host writes each call's arguments in one form:
  by position, those that bind the parameters from the first on, as long as each
  is given a value other than its default's; then by name, sorted, the other
  parameters given; then those of `**kwargs`, in the call's order, which the
  function sees as its `**kwargs`' order, so that order is the call's too. Its
  run calls the function with them so, Starlark giving a parameter left out its
  default. An argument is its default's value where a script writes the two
  alike and that text is the value exactly, of a value shared with no one: None,
  a bool, an int, a str, a reference, a float written without an exponent, or a
  tuple of those, so that 1, 1.0 and True stay apart. A list is never left out,
  as its default would be the one list that every call shares, nor a float
  written with an exponent, whose text rounds, `1e30` standing for
  `1.0000000000000002e30` too (`subcells_call_default_list`,
  `subcells_call_default_exact`): such an argument is kept, whatever its
  default, and its call is the function's with it.

- **A call's cut is named after its function and its arguments,** the name of
  its one instance, which the call's value gives as its `name`, a call's value
  equal to another's of the same name: the function's name, then its arguments
  in parentheses, joined by `,`, those by name as `name=value`, `slice(1)`,
  `slice(2,side=left)`, `bank([1,2],True)`. A value is written as a script
  writes it, but a str is bare where it is a name as Starlark reads one other
  than `None`, `True`, `False`, `inf` and `nan`, `left`, and else `~` and its
  characters, each but a letter, a digit and `_` as `~` and its UTF-8 bytes in
  hex, `"M1 M2"` as `~M1~20M2`; a reference is its word around its name so
  written, `unit(part(CL),90)`; and a float's point is a `p`, `0p5`, its
  exponent form taken where shorter, `1e20`. So a name is one call's alone,
  holds no `/`, which a subcell's path keeps for its levels
  (`slice(1)/unit(1)`), no `.`, which a cell's pins' names keep
  (`top.slice(0).g0`), and no `|`, `%`, space or quote, so that it names the
  build's directories as it is (`level_1/slice(1)/`), and holds a `(`, which no
  function's name holds. A name of more than 120 characters is refused at
  `subcell`. A call of no arguments, `subcell(name)`, is named after its
  function alone, and its part is a diagram's, byte for byte.

- **Its cut is read from its declarations.** A subcell owns the devices of its
  rows, the instances of its rows of cells and what the subcells that it places
  own. The nets that cross its cut are those of its own devices, instances and
  rails, and those that cross its callees' cuts, that something outside its cut
  has too, a device or an instance that it doesn't own or a rail of a cut
  outside it, or that are the block's ports; a net that its callee has inside
  alone crosses no cut of its own. Its exports, a cell's pin that it passes
  through among them, are exactly those nets, each named as one,
  `expose(net("tail"), ...)`: one that it doesn't export is refused at its
  `def`, and an export of a net that crosses no cut at the export. Where a
  diagram's cut is read from the metal on either side of it, a script's is read
  from its declarations, as the metal of the layout that places a subcell exists
  only once the subcell's cell does. So a subcell can't carry a column of a net
  that none of its devices, instances or rails has, as a diagram's subcell
  passes a strap through: the net crosses no cut of its, and its export is
  refused. Its placer runs the column itself, over the subcell on a metal of
  `m1` to `m5`, as the folded cascode's cut specimen runs its m4 straps, or on a
  net that the subcell has. A declaration that makes such a net cross the cut
  waits for a script whose subcell must carry one.

- **A subcell may draw some of a capacitor's units.** A capacitor that rows of
  capacitor units draw may stand in several layouts of the call tree, the
  block's own and its subcells', each some of its units, as each unit is a top
  plate on a bottom plate of its own; every other device, and a capacitor that a
  row of its own (`capacitors`) draws, stays whole in one layout. A diagram's
  subcell may too ([stick_format.md, Subcells](stick_format.md#subcells)), under
  the same rules, which one crate holds of both. A large array is drawn so in
  tiles, each a subcell of its own `exclude_fill`, one capacitor a bit in the
  schematic whatever the layout. `@ledare//ledare/tests/tiled_array_test`'s
  `tiled.stk.star` draws an 8-bit array, 256 units on gf180mcuD, in four tiles,
  each `tile(g)` some units of every bit under a fill exclusion of its own,
  which the block stands in a column, 20 µm apart, and whose columns it joins
  across the gaps, abridged:

  ```python
  def tile(g):
      rows = [
          capacitor_units("r%d" % r, pattern, legs = "down")
          for r, pattern in enumerate(_patterns(g))
      ]
      exclude_fill(why = "the tile's units, one exclusion under DE.3's 15000 um^2", *rows)
      place_rows(rows, gaps = [exact_gap(rows[k], rows[k + 1], 3600) for k in range(3)])
      ...

  def layout():
      rows = [cell("t%d" % g, subcell(tile, g)) for g in range(4)]
      place_rows(
          rows + [rail("tie", net("vss"))],
          gaps = [exact_gap(rows[g], rows[g + 1], 20000) for g in range(3)] + [...],
      )
      ...
  ```

  A subcell's part names such a capacitor among its devices and counts the units
  that it and its callees draw where they are fewer than its multiplier
  (part.proto's `units`). The capacitor is outside its cut too, so both of its
  nets cross it and are exported: a net that the capacitor and a device of the
  subcell's alone join crosses the cut of a callee that draws some of its units,
  and not that of the subcell where its subtree draws all of them. The plan
  refuses, at `def layout():`, a capacitor whose units in all the layouts that
  draw it in part are other than its multiplier, naming each layout's count; at
  the later layout's row, one that isn't square whose units stand turned a
  quarter in one layout and not in another, each layout's rows' turn composed
  with the turns of the rows of cells that place it, a quarter and three
  quarters alike; and one that a row of its own draws in one layout and rows of
  units in another. Each layout's `place_rows` holds its rows to its own count
  of the capacitor, its part's less its callees'. `finish` counts a layout's
  units by the top plates among its shapes: a subcell's own `finish` refuses a
  plate left out of its drawing, and records its count in its cell, which its
  placer holds to its part, refusing a difference by the subcell's name, before
  it counts the subcell's plates as its own. The centroid guard counts a row of
  cells by each subcell's units of a capacitor and fingers of a MOSFET, so a gap
  between tiles in unequal shares is pinned as one between rows of units is; and
  a subcell whose subtree holds some of a group's units and not all, of a group
  of capacitors or of MOSFETs, states every gap between its rows (`exact_gap`)
  and places one frame, refused at its `place_rows` otherwise, as its placer
  sees it as one count. A group of resistors is left unguarded, as it is in one
  layout. A subcell waives a matched group only where its own rows draw every
  unit of every member, so a group drawn in tiles is the block's own layout's to
  waive, and a tile's own conductors over its units are named as what no waiver
  covers. A pair of the schematic's may stand in tiles too, each tile picturing
  it about its axis at its x = 0, which its row of cells stands on its placer's,
  the tiles in a column on the block's axis. Each layout that draws units of one
  member draws as many of the other, refused at its row otherwise. A subcell
  pictures the pair where its own rows that draw units of a member are mirrored
  rows of units (`|`), and each subcell that it places that draws units of
  either pictures it, alone in its row of cells and turned no quarter, one of
  the two at least (part.proto's `pictured`), and its placer credits it with the
  pair. Once a layout places a subcell that draws units of a pair's member,
  every contribution there pictures the pair about that one axis, each refused
  naming it otherwise: each such subcell; each row of capacitor units that draws
  units of a member, mirrored; and no such row that `images` pictures top to
  bottom, about an axis across the frame, the refusal naming the row and the
  subcell. A subcell's own rows' refusal names the subcell, as calls of one
  function, `tile(g)`, share their rows' lines. A tile that draws units of one
  member and not as many of the other, so that the pair's two members stand
  apart in two tiles, is refused, and so are tiles side by side about one axis.
  `@ledare//ledare/tests/paired_tiles_test`'s `paired` draws a symmetric pair in
  two tiles, one unit of each member in each, `C1 | C2`, in a column of the
  block's own layout, and `paired_through` in a subcell that places the two,
  each passing the symmetry test. `@ledare//ledare/tests/tiled_array_test`'s
  `nested` draws a capacitor's four units in the block's own layout, a subcell,
  that subcell's callee and a sibling, and its `turned` draws units turned in
  tiles: a capacitor that isn't square a quarter in one tile and three quarters
  in another, a square one at the four turns in four tiles, and a unit upright
  in a subcell that a wrapper turns a quarter, which stands turned a quarter,
  and one turned a quarter in a subcell that a wrapper turns a quarter, which
  stands turned a half; the block's cell records the plates that stand turned a
  quarter, each device once for each turn, and LVS and the extraction read each
  unit at its schematic's size.

- **The call tree is held together** by the rules that hold a diagram's, one
  crate's (`ledare/layout/model/cuts.rs`), each refusal at the script's line: a
  subcell is placed once, a call placed twice refused at the second, naming the
  first's line, alone in its row of cells where it has an axis or draws a member
  of a pair, while calls of one function with other arguments stand anywhere in
  the tree; no subcell places itself, or one that places it, and no function a
  call of itself, directly or through others, whatever its arguments; the
  block's layout and its subcells draw each device and place each instance once
  between them, a capacitor that rows of units draw in part aside (above), and
  one that none draws is refused at `def layout():`; no pair of the schematic's
  is split between two layouts, but one that rows of units alone draw, in tiles
  (above); a subcell that draws a pair, itself or through those that it places,
  has either a real vertical axis at its x = 0, in its one frame (a subcell of
  frames side by side has no one axis), through a row whose pattern has a `|` (a
  row of capacitor units' included, whose vertical axis the cut carries and
  whose pairs its parent's check credits, as of a mirrored row of resistors) or
  a row of cells that places a subcell with one, turned no quarter, or — for
  pairs that the subcell owns whole — verified top-to-bottom pair membership
  (`Part.top_to_bottom_devices`): placement-checked passive rows paired by
  single-frame `mirror_y` `place_rows(..., images = ...)` (never `half_turn`)
  after `mirrored_fill(...)`, composed device-by-device across lone 0°/180°
  callees (`Part.top_to_bottom` itself records only the subcell's own
  top-to-bottom fill / axis declaration, is never inherited from callees, and
  confers no pair credit for unmirrored transistors; vertical `|` pairs are
  tracked separately in `Part.left_to_right_devices` so a dual-axis subcell
  keeps left-to-right fill in its parent); a paired subcell is turned no quarter
  itself (a quarter turn lays a vertical axis across or a horizontal axis
  upright); a subcell is named after no device or instance of the circuit,
  waives (`allow_unrelated_conductors`) only a matched group that it draws whole
  itself, and states the same metal (`same_metal`) of its own rows' devices
  alone, of the devices that it names directly, where the block's own layout may
  name any: of a group whole, or, at `"none"`, of every member that its rows
  draw of a group that other layouts draw too, as a diagram's subcell may
  ([stick_format.md, Subcells](stick_format.md#subcells)); a part at `"equal"`
  is refused at its statement, and one that leaves out a member that its rows
  draw after its run. A subcell's run doesn't see the block's own layout's
  statements, which the plan stops at its rows, so that the block's own layout
  states such a group whole at `"none"` is its `finish` check, from the
  subcell's cell's record of its statement and of the groups that it may mean,
  as the call tree's checks find them (`Geometry.partial_same_metal`), of which
  the block states any one whole
  ([stick_format.md, Same metal](stick_format.md#each-variant-checks)); a
  block's own layout that names part of a group is refused at its statement.
  Either statement may name a child block's matched group whole by its members'
  paths, where the subcell places that child, in its own rows of cells or
  through the subcells that it places, as a subcell's
  `same_metal([part("X1/M1"), part("X1/M2")], coverage = "equal")` of a child X1
  in its row of cells, whose group the child draws whole; a statement that names
  a placed block's group by its members' paths names a block that its layout's
  rows of cells place, or the subcells that they place, at any level; and a
  placing deeper than the block's `subcell_depth` is refused at it, naming the
  depth that the block needs. `contact_set` of a subcell's row takes a net that
  crosses the subcell's cut.

- **Several cells in a row.** A row of cells' list places subcells side by side,
  and beside the schematic's instances, as an array places its cells,
  `cells("bits", [subcell(bit, i) for i in range(n)])`, each named in `mirrored`
  and `turned` by its call, its pins its own, `contact_set` and `left` and
  `right` taking each cell's. A subcell among other cells has no axis of its own
  and draws no member of a pair of the schematic's: the row's centring would
  move its axis off the row's, or decide silently its place against the block's
  axis, on which the pair's symmetry rests. The plan refuses one that does at
  its row, and the rows' placement too, as it refuses a diagram's.
  `@ledare//ledare/tests/script_layout_test`'s `sliced_row.stk.star` places
  `sliced`'s three slices in one row, the middle one mirrored, beside X3, an
  instance of `drawn`:

  ```python
  middle = subcell(slice, 1)
  place_rows([cells(
      "row",
      [subcell(slice, 0), middle, subcell(slice, 2), part("X3")],
      mirrored = [middle],
  )])
  ```

  A subcell stands in no row with an axis, `"|"`, which is refused at its
  `cells`: a mirrored row's halves are each other's images, each two cells at
  mirrored places one cell, and each call of a subcell is a cut and a cell of
  its own, placed once, so it would stand across the axis from another cell
  (`subcells_row_mirrored`); `mirrored` mirrors its cell in a row without one. A
  diagram's subcell stands alone in its row and takes no arguments (the user's
  decision 06: arrays are a script's).

- **A placer joins its subcells' pins through a channel of its own.** A
  subcell's solve sizes its gaps for its own routing alone, by design, so its
  pins are as long as that makes them, and a placer's tracks, were they to run
  within the row's height on the pins, would find no room there that the
  subcells kept for them. The placer lands on each pin, by a via up from it or
  on its own layer, rises out of the row, and runs its tracks in its own channel
  beside the row, whose gap its own solve sizes. Over the subcell it may run on
  `m1` to `m5`, where the fill of the blocks inside gives way to its metal, kept
  the space of the subcell's own shapes there
  ([layout.md, Fill](layout.md#fill)). The landing needs the via's whole pad to
  fit on the pin, across it and along it: a pin a pad wide and a pad long, as a
  subcell whose pins a placer lands on draws them, and no pin narrower, however
  long, as sky130A's m3 at its least width, 300 nm, under a via3's pad 320 nm
  across. A column on a pin's own layer may go on from the pin over the cell, to
  the row's edge or beyond, kept its space from the cell's own shapes there
  ([stick_format.md, Rows of cells](stick_format.md#rows-of-cells)).

The host draws a script with subcells in three modes (ledare/layout/procedural/
script_layout.rs), each writing what Stick's chain writes of a diagram's, so
that every step after it, the rows of cells' placement, the drawing, the flatten
and the attribution of what fails, is the diagram's:

1. **the plan**, `--plan=<dir>` at the block's `--subcell-depth`: from
   `layout()` down the calls, it runs each cut's function only up to its
   `place_rows`, which records the rows that it takes and stops it, and writes
   each subcell's part at its level, as `stick_declarations --subcells` writes a
   diagram's, `level_<k>/<subcell>/part.binpb`, with an empty `call.<callee>`
   for each subcell that it places, a call's part recording its function and its
   arguments (part.proto's `function` and `arguments`), none for a call of none;
2. **a subcell**, `--part=<part.binpb>` and a
   `--callee=<part.binpb>|<cells.binpb>` for each subcell that it places: its
   function run whole, called with the arguments that its part records, its rows
   placed with its callees' cells, writing what a leaf writes; it plans the tree
   again, in milliseconds, holds its part to the plan's, and checks its exports
   and statements against the planned cut once its function has run;
3. **the block**, `--subcells=<dir>` and `--subcell-cells=<dir>`, level 1's
   parts and the cells that their drawings drew: `layout()` run whole.

### Partitioning a large array

1. Plan the full array's unit pattern, orientations and gaps before choosing
   cuts. Start with rows or tiles that can route most of their connections
   locally. Keep each device whole in one cut, but for a capacitor drawn in rows
   of capacitor units, which several cuts may each draw some units of
   ([Subcells](#subcells)), and keep both devices of each declared symmetry
   pair, and a capacitor that is a member of one, in the same cut. A matched
   group can span cuts. Preserve the intended centroid and dispersion in the
   placed array, including the offsets and gaps between tiles. Each tile's
   lowering works on its local geometry.
2. Export the nets that cross each cut. Give the pins enough width and length
   for the parent's via pads, and put the inter-tile routes in the parent's own
   channels. Plan where shield routes join or continue across the seams and
   where the fill exclusions must meet the PDK's area and spacing rules. Check
   the assembled array with DRC, LVS and matching, and use extracted results to
   check the electrical effects of the shared wiring.
3. Measure a representative tile with its local routes and pin landings, then
   measure the parent's placement and drawing at the intended tile count.
   Candidate pairs and nearby shapes affect the work as well as the number of
   units. The [lowering timings](lowering.md#lowering-boundary-and-limits) give
   one GF180MCU example. Recheck both levels when changing the cut.

### Building a script with subcells

A block whose script places subcells states nothing of them in its BUILD but the
levels that they nest, as a diagram's block does, 1 by default, where no subcell
places another:

```starlark
ledare_block(
    name = "drawn_nested",
    layout = "drawn_nested.stk.star",
    subcell_depth = 2,  # `outer` places `pair`
    ...
)
```

A placing deeper than that is refused at the row's call, naming the depth that
the block needs. The build draws each variant on each process as it draws a
diagram's subcells, the host in place of Stick's front end and of each subcell's
rows and expansion ([layout.md, Subcells](layout.md#subcells)):

1. **the plan**, an action of its own, `script_layout --plan --parts`, which
   writes each subcell's part at its level,
   `<block>_<pdk>_layout_script_subcells/level_<k>/<subcell>/`, and level 1's
   parts apart, `<block>_<pdk>_layout_script_parts/`;
2. **each level**, from the block's `subcell_depth` down to 1, the deepest
   first, a `map_directory` template that runs, for each of its subcells, the
   host's run of its function (`--part`, a `--callee` for each subcell that it
   places) and the drawing program in its script mode (ledare/layout/draw,
   `draw --script --part`), which writes its cells,
   `<block>_<pdk>_layout_script_level_<k>_cells/<subcell>/`, and its Drawing,
   and nothing else. Independent subcell actions can run in parallel and are
   cached separately;
3. **the block's** host run and drawing, given level 1's parts and the cells
   that their drawings drew (`--subcells`, `--subcell-cells`), its drawing
   placing and flattening each subcell, so that the block's GDS, LVS,
   extraction, golden and checks read one cell.

`bazel build :<block>_<pdk>_layout_script` shows what each step wrote, the
plan's and each level's among it. Each step reads the script itself, as a
subcell's function may read its top level's values and each drawing quotes its
lines in what it says, so an edit of the script, a comment's included, reruns
the plan and every host run and drawing, a subcell's included, whatever their
outputs; drawn cells of the same bytes spare only the checks that read them. A
script's call tree may follow from its parameters, as `drawn_nested_flat`'s
does, which places no subcell, and whose levels draw nothing. A subcell's steps
name it by its cut's name, `the procedural layout's subcell pair`,
`... subcell slice(1)`. A script without subcells plans none, and its levels
draw nothing. `@ledare//ledare/tests/script_layout_test`'s fixtures are drawn so
on both PDKs, through DRC, LVS, sign-off and the symmetry test: `drawn_cut`,
drawn's pair drawn apart and placed mirrored; `drawn_turned`, the same subcell
turned a half, `turned = 180`, as a subcell that draws a pair turns a half or
not at all; `quarter`, a transistor's subcell turned 90, as one that draws no
pair may; `drawn_nested`, at `subcell_depth = 2`, the same subcell one level
deeper, and its variant `drawn_nested_flat`, which places none; and
`cut_across`, a block with two pairs and `parasitic_symmetry()` cut between its
rows across its axis, as `ledare/tests/subcell_test`'s `cut_paired` is cut from
its diagram, whose routes, one side the image of the other, join its mirrored
subcells' pins, and whose symmetry test compares them as any wire
(`cut_across_test`); and `sliced`, at `subcell_depth = 2`, three transistors,
each drawn by a call of `unit` with its index, which a call of `slice` with the
same index places, three calls at each level, the middle slice mirrored; and
`sliced_row`, the same slices side by side in one row, the middle one mirrored,
beside X3, an instance of `drawn`. The host's fixtures `subcells_*` hold each
plan and each refusal (`@ledare//ledare/layout/procedural:fixtures_test`),
`subcells_nested_calls` a call's part with its arguments, the refusals of a call
those of `subcells_call_*`, `subcells_row` three calls in one row, and
`subcells_row_*` the refusals of a row's list, of a subcell with an axis and of
one that draws a pair's member among other cells; and
`@ledare//ledare/layout/stick:procedural_comparisons_test` holds a script's
subcell, `subcells_tail`, to a diagram's: the same parts, byte for byte, though
each reads the cut by its own rule, and the subcell's rows declared and placed
alike.

A block's parameters' single cuts of nets whole are stated in every drawing, the
block's own and each subcell's, as each holds its own cuts of those nets. One
that names vias (`at`) names each in the drawing that draws it: a subcell's by
its path, the names of the subcells that place it from the block's own layout
down and its own, then `/` and the via's name in it, as the sign-off shows it,
and the block's own by its name alone:

```starlark
"single_cuts": [{
    "at": [
        "vss_above",                # the block's own layout's via
        "upper/vss_landing",        # the subcell upper's
        "outer/pair/xn_foot",       # pair's, which outer places
        "slice(1)/unit(1)/vss_landing",  # a call's, by its cut's name
        "upper/pair.xn.gate.1",     # a head of upper's row pair, by its pin
    ],
    "nets": ["vss", "xn"],
    "why": "...",
}],
```

A script's names hold no `/`, nor do its calls' cuts' names, so an entry's path
is all of it before its last `/`. A head's name is its pin's in its drawing,
which holds no `/` either. Distinct subcells that a layout pairs are compared
for no cut choice, not a net stated whole, not a via's `cuts`, not a head
([lowering.md](lowering.md#single-cuts)), so a subcell's run refuses a head
named by its path on a net that the subcell exports any pin of, in any form, at
the first `expose` of the net; a head on a net that it exports nothing of draws.
Each run states its own entries by their names there, so two subcells may name
their vias alike, and a via that its drawing doesn't draw is refused there,
`nonesuch is no routing object of the layout`. An entry whose path names no
subcell that the variant draws, as one whose parameters change its call tree may
leave out, is refused before anything draws, as a stale entry, naming it and the
paths of the subcells that the variant draws.

## The routing

After the rows are placed, each word makes things of the routing IR on them and
writes them into the graph in the order of its calls, which the lowering breaks
its ties by:

| Word | By position | By keyword | Gives |
| -- | -- | -- | -- |
| `route_point` | its name | `source`, `native_area = False` | a node at a placed pin |
| `contacts` | a row, a net | `only`, `without`, `key` | the row's contacts of the net, left to right |
| `gate` | a row, a net |  | the row's gate straps of the net, left to right |
| `bound` | a row |  | the row's bound, `row.<name>`, for orders and withins |
| `junction` | its name | `layer`, `reaching = False` | a junction |
| `boundary` | its name | `layer`, `side` | a point at the cell's edge |
| `via` | its name | `bottom`, `top`, `at = None`, `on = None`, `cuts = None` | a via, or a landing between two vias |
| `land` | its name, a collector or a cell's pin | `top`, `cuts = None` | a via on the collector's track, or up from the pin |
| `segment` | its name, its start, its end | `layer`, `direction`, `min_width = 0`, `continues = False` | a straight segment |
| `access` | its name, a route point | `layer`, `side`, `cuts = None`, `landing = None`, `envelope = []` | `landing`, its via, and `escape` |
| `reach` | its name, a route point | `landing`, `side` | `turn`, `escape` and `piece`, to `landing` |
| `collect` | its name, a list of route points | `layer`, `side`, `spine = None`, `spine_layer = None`, `cuts = None` | `taps`, `spine`, `accesses` and `buses` |
| `image` | its name, a list of things | `kind`, `attach`, `about`, `free = []` | an image, whose `counterpart(thing)` is a thing's |
| `correspondence` | its name, a list of pairs of nodes | `kind`, `about = None`, `free = []`, `unpaired = []` | None |
| `interface` | — | `exports = []`, `landmarks = []`, `guarantees = []`, `requires_from_parent = []` | the block's or subcell's returned physical interface (`expose(...)`, `forward(...)`, `forward_group(...)`, `run(...)`, `union(...)`, `abut(...)`, `reaches(...)`, `continuable(...)`, `line_at(...)`, `connect(...)`) |
| `left_to_right`, `top_to_bottom` | two things or more | `layers = []`, `name = None`, `own = False`, `label = None` | None |
| `max_centre_distance` | two things, nm or None | `along = "x"` | None |
| `within` | a thing, a rows' object | `end = None`, `layers = []`, `points = False`, `name = None`, `label = None` | None |
| `rail_bound` | a tap row |  | its rail, `native.<row>.rail`, for orders and withins |
| `support` | a pin's name or a route point |  | its support, `native.<pin>`, for orders and withins |

- **A thing is a handle:** a word takes the handles that others give, so a
  misspelt variable fails as a name that nothing binds, and a composite's parts
  are its attributes, `reach.landing`, `track.taps[0]`. A handle compares and
  hashes by its thing, so it keys a dict.

- **Each thing that the graph names takes its name first,** any string that
  doesn't begin with `$` and holds no `/`, once (a `/` separates a subcell's
  path from its via's name, below): the IR is keyed by names, which statements,
  tests and the lowering's reports read. A composite names its parts after its
  own, an access's `<name>.via` and `<name>.escape`, a reach's `<name>.turn`,
  `<name>.escape` and `<name>.piece`, a collector's `<name>.via<i>`,
  `.escape<i>`, `.access<i>` and `.bus<i>`, an image's copies `<image>.<thing>`.

- **`image`** is the image of its things under `kind`, `"mirror_x"`,
  `"mirror_y"` or `"half_turn"`, each of their route points attached to its
  image (`attach`, a dict), about the centre of two route points (`about`), free
  on the axes in `free`: one side is made from the other.

- **`correspondence(name, pairs, kind =, about =)`** is the graph's
  correspondence of nodes that the script made already, as a diagram's symmetry
  statement writes the nodes that its joins made, where `image` makes their
  copies: `pairs`, a list of tuples of two nodes, a route point, a junction, a
  via or a boundary each, that are images under `kind`, a node and itself for
  one that the lowering holds on the centre, as Stick's expansion pairs a via
  that two mirrored rows' facing gate straps share; about the centre of two
  route points, one twice for its own window's centre; free on the axes in
  `free`. It pairs what it names alone, as the expansion pairs the nodes that
  stand at each other's mirror places and leaves the others, and lists in
  `unpaired` the rows of cells' pins that it compares and gives no image as
  placed, each a route point at a cell's pin (`Expanded.unpaired`), which the
  drawing's output shows, as a diagram's: of no pairs, it writes those alone,
  and no correspondence. Named by its name, which a diagram's statement's text
  is, and its provenance its call. A pair given twice, either way round, a
  boundary whose image isn't a boundary at the edge that `kind` takes it to,
  which the lowering refuses, `about` left out of pairs or given of none, and an
  unpaired pin of a row's own contacts, or one that it pairs, are refused at the
  call; and so are two route points that it pairs, or `about`'s two, that the
  rows place at no mirror places of each other: on one layer, mirrored across x
  about the centre where `kind` reflects x and free isn't, at one x where it
  doesn't, and at one height under `mirror_x`, as Stick's expansion pairs a
  contact with its image as placed, so that a route point is its own image only
  where its window is centred there, and one of a frame paired about another
  frame's is refused, as the lowering would find it contradictory.

- **`via(name, bottom =, top =, on = (first, second))`** is a landing on the
  track of `bottom` between two vias made already, each reaching that metal, one
  via twice for a track of one (graph.proto's `Via.on`), as Stick's expansion
  lands a column among the sets in its brackets: `land` lands on a collector's
  track, between its first tap and its last, and `on` on any. A landing stands
  at no node, so `on` beside `at` is refused; and once the script has run, so is
  one between two vias that no straight run of `bottom` joins, segments right or
  left end to end of one width, each sized by its net's `min_width` statement,
  by the lowering's own rule, which the two share (the crate `straight_runs`'s
  `track`), in its words.

- **`access(name, point, side =, landing = via)`** escapes to a via made
  already, from the route point's metal, in place of a via of its own, so that
  two route points land on one via, as Stick's expansion lands two rows' facing
  gate straps or contacts on the upper one's via (`landing` beside `layer` or
  `cuts`, which are the via's, is refused); `envelope`, a list of vias, the vias
  whose landings share its lane (`NativeAccess.envelope`), as a collector's
  accesses share their track's. Two accesses share a landing only where their
  route points face each other, as Stick's expansion shares the upper one's via:
  a row's contact, or gate strap, escaping down and the one of the same kind and
  net of a row below it escaping up, their windows overlapping across x;
  another, or a third, is refused at its call. An envelope's vias share the
  landing's track where the lowering's solve finds their heights equal, which no
  rule apart from the solve decides, so the drawing refuses one off its track,
  naming the access. The host's fixture `facing.stk.star` lands each output's
  facing contacts on one via and a column on that via's track alone:

  ```python
  down = access(signal + "_load", upper, layer = "m2", side = "down")
  access(signal + "_drain", drain, side = "up", landing = down.landing, envelope = [down.landing])
  lift = via(signal + "_lift", bottom = "m2", top = "m3", on = (down.landing, down.landing))
  ```

- **`reach(name, point, landing = via, side =)`** joins a route point to the via
  that another route point's access lands on, where the two face each other from
  two rows but stand too far apart across for one via over both and too near for
  a via each: its escape on the route point's metal leaves it on `side` to its
  turn, `<name>.turn`, a junction, and its piece runs from the turn along the
  track on that metal to the via, towards the other route point as the rows
  place the two, `<name>.escape` and `<name>.piece`. Its copper group,
  `<name>.group`, holds the two escapes, the piece and the via, with a cover
  that the turn owns between them, which the lowering draws as one conductor
  once it proves it one, and it refuses another net's escape across the piece or
  the cover ([lowering.md](lowering.md#the-graphs-things)). A reach is refused
  at its call where `landing` is no via from the route point's metal, or one
  that stands at a node or on a track; where no access lands on it, or more than
  one, or a reach does already; where the two route points don't face each other
  as two that share a landing do, a row's contact or gate strap escaping down
  and the one of the same kind and net of the row below escaping up, but
  wherever across their windows stand; and where their windows' middles stand at
  one x, as two route points whose windows overlap there share the via by
  `access(..., landing = ...)`; and where the reach's escape or the access's
  leaves its contact another way than the rows place its native escape. An
  access onto a via that a reach lands on is refused, and so is an image that
  copies a reach without the access whose via it reaches, or a reach's turn,
  escape or piece without the reach, which would copy a turn and a piece to a
  via that no escape keeps or that no copper group joins; a correspondence makes
  nothing, so it pairs a reach's nodes as they stand. The host's fixture
  `reach.stk.star` joins the pair's contact of `outn` to the via of the loads'
  above it, which stands across from it as the pair's devices are written the
  other way round:

  ```python
  [upper] = contacts(loads, net("outn"))
  [lower] = contacts(pair, net("outn"))
  kept = access("kept", upper, layer = "m2", side = "down")
  reach("reached", lower, landing = kept.landing, side = "up")
  ```

- **`left_to_right` and `top_to_bottom`** are one order of their things, left to
  right or from the top down, named `name` or else by their text: the graph's
  nodes and segments, and the rows' objects, a row's `bound`, a tap row's
  `rail_bound` and a pin's `support`. `own = True` orders their own shapes
  alone, their pads apart (graph.proto's `SpatialOrder.own`), as Stick's
  expansion orders a column's run against what it passes, a wire's body apart
  from its end pads. `label` is how the lowering's reasons name it
  (`SpatialOrder.label`), as a diagram's order carries its statement's text,
  `left_to_right(a, b)`, for a script that means to write a diagram's order
  exactly; without it the label is empty, and the lowering names the order by
  its name. A graph's order from the bottom up is `top_to_bottom` of its items
  reversed. A script orders only what it states, so it has no `unordered`, which
  frees a diagram's column from an order that its columns' text writes.

- **`max_centre_distance(a, b, length, along = "x")`** is Stick's: the graph's
  distance, `a` and `b` at most `length` nm apart along `along`, each held by
  its point. Along `"x"`, left and right, as a diagram holds two columns, each
  is a via, a junction, a route point or a segment that runs up or down, whose
  ends share an x; along `"y"`, up and down, as a diagram holds two labelled
  joins, each is a via, a junction, a route point or a segment that runs left or
  right, whose ends share a y (graph.proto's `Distance.across_y`). A diagram's
  kinds say the axis, a column's x or a join's height, where a script's via or
  junction has both, so a script says it. Named and labelled by its text,
  `max_centre_distance("<a>", "<b>", <length>)`, the names quoted, and along y
  `max_centre_distance("<a>", "<b>", <length>, along = "y")`, which the
  lowering's reasons quote. An axis that is no `"x"` or `"y"`, one thing twice,
  a length under 0, a boundary and a segment the other way are refused at the
  call, the axis first, and a length of None states nothing and reads neither
  thing, as a diagram's drops the statement. Along y, things of two rows or two
  frames stand where their rows' gaps put them, so the bound holds the gaps too,
  as a diagram's does
  ([stick_format.md, Stating a choice](stick_format.md#stating-a-choice)).
  Nothing bounds a distance from below, nor the cell's width: a script that must
  reach a width widens what it draws, as the capacitor array widens `vss`'s
  column (`vss_width`) to hold its cell at the SAR ADC's column's width.

- **A record is a dict,** and a function that gives a few things gives a tuple.

`@ledare//ledare/layout/stick:procedural_comparisons_test` holds what
`correspondence`, `on`, `landing` and frames write to what Stick's expansion
writes of its own fixtures, each script beside the fixture itself, naming each
thing as the expansion names it, `~` standing for its `/`, which a script's
names don't hold, and making it in the order in which the expansion writes it,
the graph's lists compared in their order, but for the nodes of cells' pins,
which enter a script's graph with what first meets them, and the statements'
names, each format's text; and the unpaired pins and the frames: two facing gate
straps on one via (`gates_facing.stk`), the same under a `mirror_x` that pairs
that via and the column's with themselves (`gates_facing_mirrored.stk`), a
column landed between two vias of a row of cells' wire
(`cells_landing_straddle_wide.stk`), a correspondence of a part of a lone cell's
pins, which lists the rest (`cells_layers.stk`), two frames side by side under a
`mirror_y` of one (`frames_mirror_y.stk`), and a matched group in two frames,
refused in the same words where the gap between them is derived and taken where
it is pinned (`centroids_frames_derived.stk`, `centroids_frames_pinned.stk`), in
procedural_comparisons/fixtures/. The procedural package's script_test draws
facing gate straps on one via, and a column landed between it and a via left of
the rows that a self-pair holds on the axis, where it stands left of it without
(drawing/facing.stk.star), two frames side by side (drawing/frames.stk.star),
and a conflict that places a frame's offset (drawing/frames_conflict.stk.star).
The two cells' fixtures aren't drawn: their children are the expansion's
hand-written cells, which no block's schematic places by their cells' names.

The fixture's script, its pair's routing one side and its image:

```python
def _drain(signal, drains):
    """The drain's contacts `drains`, on `signal`, left below the row.

    A drain of several contacts is collected on m2 and landed up to m3 on
    its track, one of a contact is reached on m3: a choice by the sizes.
    """
    if len(drains) > 1:
        track = collect(signal + "_track", drains, layer = "m2", side = "down")
        foot = land(signal + "_foot", track, top = "m3")
        made = [track, foot]
    else:
        reach = access(signal + "_reach", drains[0], layer = "m3", side = "down")
        foot = reach.landing
        made = [reach]
    bottom = boundary(signal + "_bottom", layer = "m3", side = "bottom")
    column = segment(signal + "_column", foot, bottom, layer = "m3", direction = "down")
    return made + [column], foot, column

def layout():
    """The pair's rows and routes, M2's the image of M1's, and the cell's pins."""
    pair = row("pair", "M1 | M2", sd = "down")
    place_rows([pair, rail("ground", net("vss"))])

    [inp] = gate(pair, net("inp"))
    [inn] = gate(pair, net("inn"))
    outn = contacts(pair, net("outn"))
    outp = contacts(pair, net("outp"))
    drain_made, foot, drain_column = _drain("outn", outn)
    side = image(
        "outp_side",
        drain_made,
        kind = "mirror_x",
        attach = dict(zip(outn, reversed(outp))),
        about = (inp, inn),
    )
    return interface(
        exports = [
            expose(port("outn"), drain_column),
            expose(port("outp"), side.counterpart(drain_column)),
            ...
        ],
    )
```

### Stepping a run aside

Two pins of a placed child stand where the child put them. Where they are too
near across for a straight run up or down at each, the drawing is refused, and
says how far apart the pins let the runs stand and what the runs need, with
their landings. Moving the pins in the child, or reordering the tracks that the
runs go to so that neither run passes the other pin, is often the better fix, as
it leaves both runs straight. Where the distance is the room of a landing's end
pad, the message says so, and a `no_end_pads` statement, with its reason,
releases it ([Statements](#statements)). Where none of these suits, take one run
a short way across first, on its own metal, from its landing to a `junction`,
and run it on from there:

```python
[d] = contacts(core, net("d"))
d_land = land("d_land", d, top = "m4")
d_foot = junction("d_foot", layer = "m4")
segment("d_step", d_land, d_foot, layer = "m4", direction = "left")
d_edge = boundary("d_edge", layer = "m4", side = "top")
d_run = segment("d_run", d_foot, d_edge, layer = "m4", direction = "up")
```

The script says which run steps and which way; the lowering finds how far. The
step keeps the runs apart and leaves the landings where they are, so it helps
only where the landing that it leaves clears the other run: step the run that
would pass the other pin, not the one that starts beyond it.

## Holds

A diagram's columns, rails and straps hold their places by where its text writes
them, and Stick's expansion writes those holds into the graph; a script states
each, as it states the graph:

- **`within(item, object)`** is the graph's within (graph.proto's `Within`):
  `item`, a via or a segment, held across x within `object`, a rows' object, its
  own shapes between the object's edges, on `layers` where it names some, and
  flush with its `end`, `"left"` or `"right"`, where it names one; or with
  `points = True` its points, a via's, a junction's or a segment's two ends',
  between the edges, its wire and pads free to stand past them by up to half
  their width. A column that a diagram writes between a row's `left_end` and
  `right_end` is held so by its points,
  `within(column, bound(xp), points = True)` for each row whose height it
  reaches, and a strap's landing on a rail's end flush with that end on the
  rail's metal,
  `within(landing, rail_bound(ground), end = "right", layers = ["m1"])`. It is
  named `name` and labelled `label`, which the lowering's reasons give it, for a
  script that means to write a diagram's within exactly, as a diagram's carries
  its statement's text, `left_end(xp), outn_col, right_end(xp)`; each else by
  its text, `within("<item>", "<object>", ...)`, the names quoted. A junction
  without `points`, an end or layers with `points`, a layer that the PDK doesn't
  draw, one twice, one where the item has no shape, and a second within of the
  same name are refused at the call, as the lowering refuses the first two.
- **`rail_bound(row)`** is a tap row's rail as the rows place it,
  `native.<row>.rail`, which Stick holds and orders what has metal on m1 by the
  row against, where the row's `bound` stands for its own layers. A row without
  a rail is refused.
- **`support(pin)`** is a pin's support, `native.<pin>`, the rows' object that
  stands for its route point as the rows place it: a contact's, a passive's
  terminal's or a cell's pin's, by the pin's name or by a route point at it.
  Stick orders a column against each contact that
  `left_to_right(column, contact_set(...))` names, and against a cell's pin that
  it stands on, by its support; a script names the contacts by name, so that no
  route point of theirs joins the graph unmet, and a cell's pin that only
  `expose` takes, which is no node of the graph, by its support: an order or a
  statement of a choice that names a route point at a cell's pin that nothing
  meets is refused after the run, saying so. A tap row's rail has no support,
  `rail_bound` standing for it.

A run that goes on from a rail's end keeps its length only where its landing is
held there. Where a segment that `continues` a rail takes it on to a landing,
and a run above goes on from the landing the same way, the rail's metal and the
run share the distance, and where nothing else places the landing, the lowering
chooses how much of it each covers. It counts a length of wire alike on every
layer, so it may draw the run as short as the rules allow, down to a grid step.
The layout is correct and no check reports it. To hold the run, land it on the
rail itself, flush with its end, in place of the continuation, as a diagram's
strap that lists the rail does
([stick_format.md, Rails](stick_format.md#rails)):

```python
end = route_point("ground.end", source = "ground.rail")
landing = via("landing", bottom = "m1", top = "m2", at = end)
within(landing, rail_bound(ground), end = "left", layers = ["m1"])
segment("run", step, landing, layer = "m2", direction = "right")
```

`@ledare//ledare/layout/stick:procedural_comparisons_test` holds the withins and
the orders against supports that `holds.stk.star` and `gaps_and_pads.stk.star`
write to those that Stick's expansion writes of a diagram of the same columns,
straps and statement, field by field; @ledare//ledare/tests/stick_block_test's
`over_precise_script` holds its columns of a and n within X1's row, and draws
what its diagram, `over_precise`, draws.

## Statements

A script states the layout's other statements with Stick's words, each checked
at its call by the statements' check (`statements::stating`): `spacing`,
`min_width`, `same_metal`, `allow_min_space`, `no_widening`, `no_end_pads`
(below), `keep_clear`, `shield`, `allow_unrelated_conductors`, `abut`, and
`statement(line_at(...))`; and the values of choices that the lowering leaves
open, `order(first, second, relation, layers = [])` and
`side(via, other, relation, layer =, shape = None)`, whose things are a node, a
segment or a rows' object, as an order's. A statement names nets and devices by
references, `min_width([net("out")], 1200)`,
`shield(net("bias"), by = net("vss"))`. A via's room for two cuts is
`cuts = "two_x"` or `"two_y"` on the words that make vias.
`no_end_pads(nets = [...], layers = [...], why = ...)` and
`no_end_pads(at = [...], layers = [...], why = ...)` are Stick's: the vias of
`nets` keep no end pads on `layers`, every net and every metal where either is
left out; or, with `at` in place of `nets`, only the vias that it lists, by
their handles, a `via`, a `land`, an access's `landing` or a collector's `taps`
and `spine`, which the statement writes sorted, each once, as Stick's writes the
vias of the joins that its `at` names. An `at` names its vias' nets, as a
diagram's names its joins': the host finds the net that each via is joined to,
through the graph to a route point, once the script has run, and then checks
every statement from it on again in the order of the calls, each against those
before it, as a diagram's are. An empty `at`, an `at` of None and `at` beside
`nets` are refused, and so, as the lowering pads mirror images alike or not at
all, is a via whose image under an `image`, the graph's correspondence of two
vias, no `at` lists, and a via and its images whose end pads the statements
release on unalike metals, every `no_end_pads` read. **Single cuts are the
parameters':** a script's block states them in its parameters' one top-level
repeated `ledare.SingleCuts` field, with their reasons, and its exceptions file
lists them in `guideline_decline` under `redundant_cuts`; the host states them,
and the matched devices' least enclosures (`ledare.NoMatchedEnclosures`), before
the script runs. Their `at` names vias of the routing, and may name a row's gate
head by its contact's name in the placed rows, `"tail.bias.gate.0"`, which the
rows then draw with one cut where they draw two by default, apart from the
head's net and its vias, as a diagram's `head_cuts` states it
([lowering.md](lowering.md#single-cuts)). So that a name of `at` is a head's or
a via's alone, the host refuses, after the run, once the rows are placed, any
via whose name is a head's pin, whatever its `cuts`: one made before
`place_rows`, and an image's copy, `pair.inn.gate.0` of an
`image("pair.inn", ...)` that copies a via `gate.0`, at the call that made it. A
`correspondence` or an `image` that pairs two heads of which the parameters keep
one at one cut and not the other, by route points at them or vias that stand at
those, is refused at its call; its `about`, the centre, pairs nothing. Where the
parameters name a head, the routing records the heads that each correspondence
and image pairs, which the drawing step compares again. When a `correspondence`
or `image` pairs pins of placed subcells or child blocks, the placing layout's
drawing step also compares the stated single-cut choices reaching each paired
pin—whole-net `single_cuts`, named gate heads, and named routing vias—across the
subcells and nested subcells ([lowering.md](lowering.md#single-cuts)); a
subcell's head on an exported net may be named by its path (`<path>/<pin>`) when
unpaired, or paired with a matching named head on its mirror partner. A row's
own contact's cut, which the rows draw, needs no statement where the size of
what it contacts holds one, as a diagram's doesn't
([stick_format.md, Stating a choice](stick_format.md#stating-a-choice)). A
routing via's single cut that no statement covers fails the sign-off whether or
not the exceptions file lists it, and the failure names the via by its `at`
entry, a subcell's path, `/` and its name (`first/landing`). Where a single cut
that no via drew needs its net whole, the failure asks for the net, with its
mirror image, in an entry's `nets` with no `at`, which states it in every
drawing, and says what goes of each entry that names the net's vias: every net
stated whole and its vias, the entry dropped where it names no via then. Vias
stated alone go into one entry, each named once, with their mirror images, which
the lowering refuses a via named without. **`same_metal` and
`allow_unrelated_conductors` name a matched group** as a diagram's do
([stick_format.md](stick_format.md#intents-and-where-each-statement-is-checked)):
the layout's own devices, `part("M1")`, or a group of a block that its rows of
cells place by its members' paths, its instances' names from the script's own
cell joined by `/` and ending in the device (`part("X1/M1")`, `part("X1/X3/M1")`
inside a block that X1 places), which the host writes unchanged, as Stick's
expansion writes a diagram's. Each names one group whole, of the layout's own
devices or of one placed block, never both, and a same metal names MOSFETs
alone, as the statements' check and the lowering refuse at the call. A path
names a block that a row of cells that `place_rows` takes places: the call is
refused where the rows are placed, and a waiver stated before them, which a
statement of the same metal, a technique stated after the rows, can't be, is
refused at its call once the script has run. A statement's `why` is a Starlark
string, taken as written: where a diagram's `"""` block is prose, whose lines
its front end joins, a script's triple-quoted string keeps its newlines and
indent, so a long reason is written as strings joined by `+`.

**A parent routes over a block on any of `m1` to `m5`,** where the block's fill
gives way to its metal in the parent's layout
([layout.md, Fill](layout.md#fill)), and neither states anything for it. A
parent's `finish` refuses its shapes over the block on a layer that the block
fills other than `m1` to `m5`, its diffusion, its poly or sky130A's li. The
fixture's parent's stick diagram lays its tracks on m4 over the script's cell
and lands them on its pins by vias; the cell keeps its fill and its marks on
every layer, `Metal3_BLK` and `Metal4_BLK` among them on gf180mcuD, whose fill
keeps a ring 6 um wide inside a block's box clear, so that a cell that small has
no dummy squares.

A statement's image under the schematic's symmetry, as a net's relaxation and
its image's, may be stated by a later call: the host checks the images after the
script has run, and the drawing step states the statements together.

**What a diagram's symmetry statements say of the drawing as a whole a script
states itself,** as it states its images:

- **`mirrored_fill()`** asks for the block's fill to be mirrored across the
  drawn box's middle row as well as across its axis (`Expanded.top_to_bottom`,
  `Cell.top_to_bottom`), as a one-frame stick diagram does by `mirror_y` without
  `within`: for a block whose schematic declares mirror images, fill inside the
  symmetric band `[-half, +half]` is mirrored across both x = 0 and the middle
  row (so invariant there under a half turn about the centre too), while fill
  beyond the band is mirrored across the middle row alone. It suits a drawing
  that is its own image top to bottom or by a half turn; nothing checks the
  drawing against it. Where the drawing is neither, mirroring across the middle
  can drop fill squares (shown for the top cell's own fill in the sign-off
  table's ungraded `Note` line "Fill mirrored across the middle"), though it
  cannot put fill on metal. Separately from whether the drawing is symmetric,
  the fill action also refuses a layout where it can't be sure how a measured
  well or thick-oxide boundary continues across the middle row, naming the layer
  and shape (for example, two mirrored rectangles meeting at a 70 µm middle row
  or an L-shape spanning 60 to 90 µm across a 70 µm middle row are refused,
  whereas a single rectangle across the row — even unevenly — or an L-shape
  spanning 70.002 to 90 µm across a 70.0025 µm middle row, starting 0.5 nm below
  the row, fills; the refusal about the axis is separate and unchanged — see
  [layout.md, Fill](layout.md#fill)). Stated twice, or of frames side by side,
  is refused: a frame among several states it of its own strip. Its `axis` is a
  subcell's alone, the height about which the subcell's own layout is its own
  image, which its cell records for a frame of its placer that relies on it
  (single-frame `mirror_y` `images` — never `half_turn` — are always checked
  alongside an explicit `axis`, or used alone when `axis` is omitted, and
  disagreeing sources are refused before writing `Geometry.twice_axis_y`;
  calling `mirrored_fill(...)` before `place_rows(...)` also lets single-frame
  `mirror_y` `images` pair passive rows into `Part.top_to_bottom_devices`, while
  conferring no pair credit by itself); the block's own layout refuses `axis`,
  as its fill reads no source.
- **`frame(..., mirrored_fill = True, axis = ...)`** asks for that frame's strip
  of the fill to be mirrored top to bottom about its axis height, as a diagram's
  frame does by its `mirror_y` without `within` (`Cell.strips`;
  [layout.md, Fill](layout.md#fill)). A script's correspondence belongs to no
  frame, and its wiring may cross a seam, so the frame names what establishes
  the height, as a script names its pins: `axis` is a rail of the frame, whose
  centre it is; a `mirror_y` correspondence by its name, whose centre it is, the
  midpoint of its `about` pins or, where its centre is free across the lines,
  the height about which the lowering placed its pairs; or a row of cells of the
  frame that places a subcell alone whose own layout establishes a top-to-bottom
  axis, the height that its cell records, moved where the row places it. Any
  `mirror_y` `images` on the frame (never `half_turn`) are always checked
  alongside `axis` (or used alone when `axis` is omitted), and every source must
  agree on one height. `mirrored_fill = True` with neither (or with only
  `half_turn` `images`), `axis` without it, an `axis` that names a row of the
  frame that is neither a rail nor such a row of cells, a row of cells whose
  callee's own layout declares no top-to-bottom axis, and an `axis` that names
  no `mirror_y` that the script made are refused, at the call or once the script
  has run; the drawing refuses a frame whose sources give two heights. Nothing
  of a script's states a frame's strip mirrored left to right: a pair that its
  rows mirror about its axis does.
- **`alike(gaps, why = ...)`** holds the gaps between rows equal, each by its
  two rows, the upper first, `alike([(loads, pair), (pair, tail)], why = ...)`
  (an `Alike` statement), as Stick's expansion holds the gaps that a diagram's
  symmetry statements keep each other's images, and the `Expanded` holds it
  after the vias' cuts, as Stick's does. Checked at its call by the statements'
  check, once the rows are placed: two gaps or more, each of two neighbouring
  rows, each once, and a reason. As Stick's expansion refuses them, so is a set
  whose pinned gaps the rows place at different widths, or that holds one wider
  than a pinned one, which no gap can move to meet.

## Errors and bounds

An error stands at the call that made it, rendered with the script's path, line
and column, the line and carets under the call, and each call of the script's
own functions that made it, `called here`, as a schematic script's
([schematic_scripts.md](schematic_scripts.md#errors-and-bounds)). Each word
checks its arguments as the IR's own checks would; the rows' own problems stand
at their row's word; after the run, the host checks that the rows were placed,
that `place_rows` took every row and every frame, that something meets every
route point, that no order or statement of a choice names a cell's pin that
nothing meets, that the block's own layout exports every port of its module, and
the statements' images, and of a subcell's run its exports and its statements
against its cut ([Subcells](#subcells)). A conflict of the lowering's names each
of the script's things with its place, each of the placed rows' objects, a row's
bound, its rail, its metal or a pin's support, and each row's offset,
`$row.<row>`, at the call of its row's word, and each frame's, `$frame.<frame>`,
at its `frame`'s, as the `Expanded`'s provenance traces every object of the
placed rows with its row, as Stick's expansion traces a diagram's, and shows
each place's line with its callers:

```text
contradictory geometry constraints: these 2 can't all hold, ...:
  order there: d_column (conflict.stk.star:10:12) left of g_column (conflict.stk.star:10:12) on m3, ...
Where the script writes them:
conflict.stk.star:10:12: d_column: the segment `d_column` on m3, from `d_reach.via` up to `d_column_edge`
    return segment(name, start, edge, layer = "m3", direction = direction)
           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
conflict.stk.star:28:16: called here
    d_column = _column("d_column", drain.landing, "top", "up")
               ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
```

A script's order without a `label` names itself in a conflict by its name,
`order <name>`, and shows its place and callers after the others. The host
bounds a script's work as a schematic script's: its calls nest 49 deep,
`layout()` among them, and it takes 1,000,000 steps at most, its top level's and
its program's together.

## What the build does with it

The framework draws the script on each of the block's processes, and each
variant's at the variant's own parameters, in two build actions
(ledare/layout/layout.bzl, `_script_actions`), after the plan, which always
runs, and the levels that draw its subcells, which make no drawing actions where
the plan finds none
([Building a script with subcells](#building-a-script-with-subcells)):

1. **the host's** (`LedareScriptLayout`), `script_layout`
   (ledare/layout/procedural/), evaluates the script, given the children's cells
   (`--cells`), and writes the rows' declarations, the statements that they draw
   by, the rows placed and the routing IR, Stick's `Expanded`, which
   `bazel build :<block>_<pdk>_layout_script` shows, with them all as text
   (`<block>_<pdk>_layout_script_outputs.txt`);
2. **the drawing** (`LedareLayout`), the drawing program in its script mode
   (ledare/layout/draw, `draw --script=…` in place of a diagram's `--diagram=`),
   given the children's cells (`--child-cells`), places the rows again, states
   the statements, lowers the graph once, draws what the `Expanded` says of rows
   of cells and finishes, and writes what a diagram's drawing writes, which the
   block's checks, golden, tables and parents read.

`bazel build :<block>_<pdk>_layout` draws it. To draw the block at other
parameters, declare a [variant](writing_a_block.md#variants), or a
[sweep](sweeps.md) of many: each point's layout is drawn by the same steps. To
compare two nets' routes and what is near them, read what the lowering drew
([lowering.md, Geometric inspection](lowering.md#geometric-inspection)). To try
a piece of a script outside its block, run the host as the block's action does:
`bazel aquery 'mnemonic(LedareScriptLayout, //blocks/<block>:<block>_<pdk>_layout)'`
prints its command line, which takes a script in `scratch/` in place of the
block's.

## Formatting

In a Ledare checkout (or a project configured with `ledare_format` from
`@ledare//ledare/format:defs.bzl`), `bazel run //:format` formats a `.stk.star`
file with Buildifier, as every `.star` file, and `bazel run //:format.check`
holds it to that form and to Buildifier's lint at every warning, as a schematic
script ([schematic_scripts.md](schematic_scripts.md#formatting)). The lint asks
a public function's docstring for `Args:` and `Returns:`, so a script's
functions are private, `_drain`, each docstring opening with a summary line.
`layout`, public by the host's name, takes and returns nothing, and its
docstring, which the lint asks of it where it holds more than a few statements,
is a summary line; so is a subcell's, which may be public as `layout` is,
`pair`, its name the subcell's.

## Starlark is not Python

Python fails to parse in a script where it uses what Starlark lacks: `**`, `*`
in a list or a tuple, a generator expression, an f-string, `while`, a class,
`import` and `raise` (`fail(...)`). An integer division that rounds up is
`-(-a // b)`. A name that a function assigns is the function's own throughout
it, as Starlark has no `global`: `layout()` reads a top-level value that it
doesn't assign, but a running sum that it adds to starts in `layout()`,
`total = 0`, as `total += k` of a top-level `total` fails, read before its
assignment.
