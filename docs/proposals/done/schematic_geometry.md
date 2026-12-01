<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: drawn schematics with geometry

Status: built, steps 1 to 9; every drawn schematic (`.schi`) and testbench
fixture (`.bench`) uses explicit geometry, procedural scripts declare
`symbol(...)`, and legacy ASCII `drawing`/`sheet`, the ASCII parser, and
`schematic_syntax.md` are deleted. Originally written on 2026-11-22 from a
design discussion with the user, whose decisions are in
[The user's decisions](#the-users-decisions), and from a read of the code that
[What the code has today](#what-the-code-has-today) records. The words that it
introduces, the symbols' sizes and the scene's fields are provisional until step
1 settles them. An independent review of 2026-11-22 worked the OTA, the
StrongARM and the buffer in the format on paper; what it found is in the text,
and the choices that it left are the user's decisions 14 and 15. A second, of
the same day, worked the OTA, the double tail and the buffer with a child
flipped and turned, found the first's blockers resolved, and named gaps that the
text now fills; what filled them hasn't been reviewed.

## Why

- **An ASCII drawing isn't a schematic as an analog designer reads one.** A
  designer has learnt over many years to think in the symbols and the
  arrangement of a drawn schematic: a MOSFET's symbol, the supply above and the
  ground below, a pair mirrored about its axis, the signal from left to right.
  `gM1b` between an `s` and a `d` is none of that, and a drawing in characters
  can't become it.
- **The character grid pushes a drawing towards a connection list.** A wire
  costs a line of text and can't cross much, so the drawings label instead: the
  folded cascode's has 67 labels for its 80 pins, and the StrongARM's
  cross-coupling, the first thing a designer looks for in a latch, is labels at
  the latch's gates and no wire
  ([strongarm.schi](../../../blocks/strongarm/strongarm.schi)).
- **Nothing renders a schematic today.** A layout has `name_<pdk>_render`; a
  schematic is read in its file or not at all.
- **The format was built to take this.** proposals/done/schematic_format.md kept
  the ASCII drawing as one field, `drawing`, and said that the format with
  geometry "replaces that one field and what parses it; the ports, the parts,
  the intents, the formulas, the build and the finish stay"
  ([schematic_format.md](schematic_format.md), "The aim"). It planned to design
  that format by prototyping a GUI editor first. The GUI is far off, and the
  user's decision 2 puts agents and a renderer in its place.
- **More will read the picture than a person at a file.** The user plans tools
  with which an agent answers an IC engineer in chat with an interactive page:
  the schematic with hover effects, and later simulation data along it,
  voltages, currents, perhaps waveforms (decision 5). They aren't built here,
  but what draws the schematic here is what they will stand on.

## The aim

A drawn schematic's file states where each part stands and each wire runs, in
coordinates, and the build renders it as a schematic that a designer recognises:

- **`.schi` loses `drawing`** and gains a place on each part, `at`, `turn` and
  `flip`; a place for a port's flag; a list of `wires`, each with its net and
  the lines that it runs along, its tracks, from which every bend follows; and a
  list of `labels`, each a net's name at a pin or on a wire.
- **The circuit comes from what the file states, and the picture is held to
  it.** A wire's end names its pin, so the netlist reads from the text and no
  wire connects or disconnects by where a coordinate happens to fall. The checks
  then refuse a picture that shows anything else.
- **A part that moves takes its wires' ends with it.** A wire states its tracks
  and no bend's coordinates, so moving a part changes the part's line of the
  file and, most often, nothing else.
- **A block states its own symbol,** what a parent's picture and its benches'
  draw it as: an outline of Ledare's sized from its pins, an amplifier's
  triangle or a box, or artwork that the block draws, written as SVG.
- **A renderer draws it,** one resolved scene first and an SVG from that, with a
  PNG for agents. The scene and the SVG carry the circuit's names, so that a
  later tool can add hover effects and simulation data without reading a `.schi`
  file.
- **Agents write the file as it is,** and look at the render as they look at a
  layout's. The checks, the style notes and the guide's conventions are what
  hold a drawing to what a person finds readable.
- **Bench fixtures follow,** in steps of their own after the `.schi` work, and
  the ASCII syntax and its parser are deleted with the last of them.

It says what a `.schi` file says today and nothing more of the circuit: a ported
block's circuit is the same bytes, and a ported fixture's testbench the same
request.

## Scope

- **The format:** what a `.schi` file states of its geometry, and what replaces
  sheets.
- **A block's symbol:** what a block states of how it is drawn as a child and as
  a bench's block under test, and the artwork's subset of SVG.
- **The geometry's crate:** the symbols, the connectivity from statements, the
  checks of the picture and the scene, shared by the `.schi` front end and, from
  step 7, the bench format.
- **The renderer:** scene to SVG, SVG to PNG, and their build targets.
- **The thirteen drawn blocks ported,** and Ledare's 77 `.schi` fixtures.
- **The bench fixtures:** the same geometry in a fixture, the ideal elements'
  symbols, and the 46 fixtures of 28 bench files ported.
- **The ASCII drawing deleted:** its syntax, its parser and the crate that holds
  a drawing in a file.
- **The guides and the decisions.**

Out of scope:

- A GUI editor.
- The interactive page, its hover effects and simulation data on the schematic.
  [What the later tools need](#what-the-later-tools-need) says what is built for
  them here.
- A schematic script's picture: a script states no geometry, and has none. It
  states its symbol, as a drawn block does ([Symbols](#symbols)).
- Reading or writing another editor's format (decision 10).

## What the code has today

- **The file.** `schematic(ports, drawing, parts, intents, requires, doc)`, read
  by the crate `schematic_format` (ledare/schematic/format/), which types it,
  evaluates a variant, parses the drawing of the sheets that exist and writes
  `Declarations` (ledare/schematic/procedural/declarations.proto): each part
  with each pin's net. The finish makes the circuit from them.
- **Nothing downstream of the declarations reads a drawing.** The declarations
  hold no geometry, the circuit holds no source location, and a drawing's text
  is no part of a module's hash. So the change stays inside the front end and
  what it shares.
- **What a drawing is in a file** is the crate `file_drawing`
  (ledare/file_format/drawing/), which the `.schi` front end and the bench
  format (ledare/spec/format/, ledare/spec/runner/testbench.rs) both link, over
  the parser, `schematic_parser` (ledare/schematic/parser/). The bench format's
  model holds a drawing as its text (`Drawing` in ledare/spec/format/
  format.proto).
- **The files.** Thirteen blocks' `.schi` files, of which the double tail's
  alone draws sheets; 77 of Ledare's, the front end's fixtures (40 in
  ledare/schematic/format/fixtures, 33 in declare_fixtures) and four in
  ledare/tests. 46 fixtures in 28 bench files: 31 in the 17 blocks' benches, 15
  in 11 of Ledare's. The fixtures use seven kinds of element: `dut`, `vsource`,
  `isource`, `resistor`, `capacitor`, `inductor` and `driver`.
- **Nets named by a pin.** A net that a drawing doesn't label is named by its
  alphabetically first pin, and blocks use such names: the StrongARM's intents
  and its stick diagram name `M1.d` and `M10.d`.
- **No block's or bench's drawing uses a diagonal wire,** though the syntax has
  them and one fixture of the front end's reads one.
- **No SVG or PNG writer of a schematic exists,** and the build pins no crate
  that rasterizes one. The layout's render is KLayout's, in Python
  (ledare/layout/render.py).

## The format

The inverter's file, as it would read:

```python
schematic(
    ports = [
        inp("a", edge = "top", at = (4, 10)),
        out("y", edge = "top", at = (18, 10)),
        supply("vdd"),
        ground("vss"),
    ],
    parts = {
        "MP": pmos("core", w = p().wp, l = p().l, at = (12, 6)),
        "MN": nmos("core", w = p().wn, l = p().l, at = (12, 14)),
    },
    wires = [
        wire("a", ["MP.g", x(8), "MN.g"]),
        wire("a", [port("a"), x(8)]),
        wire("y", ["MP.d", "MN.d"]),
        wire("y", [port("y"), x(12)]),
    ],
    labels = [
        label("vdd", at = "MP.s"),
        label("vdd", at = "MP.b"),
        label("vss", at = "MN.s"),
        label("vss", at = "MN.b"),
    ],
    doc = "A CMOS inverter.",
)
```

`schematic` takes `ports`, `symbol`, `parts`, `wires`, `labels`, `intents`,
`requires` and `doc`, in that order; `wires` and `labels` are left out where
they would be empty, as `intents` is, and `symbol` where the block takes the
default, as this file does ([Symbols](#symbols)). Everything else of the file is
as [schematic_format.md](../../schematic_format.md) says today: the formulas,
the parts' sizes, the intents, `require`, `doc`, `p()` and `child`.

### Coordinates

- **Integers on one grid,** x to the right and y down, as an SVG's and other
  schematic editors' are, so the top of the picture is the top of the numbers.
  Every part's place, every pin, every track and every point is on it, and none
  is negative, nor any corner of a symbol's box as it is flipped and turned. A
  symbol's artwork alone may stand between its steps.
- **A coordinate is a literal,** never a formula: a picture doesn't follow from
  the parameters. What differs between variants is an entry's `when`. A script's
  symbol is the exception, as its ports may follow a parameter
  ([Symbols](#symbols)).
- **The grid is coarse:** a MOSFET is four steps tall. The pitch is chosen so
  that a part's name and size, and later its operating point, fit beside it at
  the spacing that the checks hold.

### Parts

A part's word gains three keywords, after its own and before `when` and `doc`:

- **`at = (x, y)`** is where the symbol's origin stands. It is always written.
- **`flip = True`** mirrors the symbol left to right about its origin, as the
  right-hand transistor of a pair is drawn.
- **`turn = 90`**, `180` or `270` then turns it counterclockwise, as the page is
  seen, about its origin. The flip comes first, the order of a layout's turned
  device (ledare/layout/cell.proto), which shares the order and nothing else:
  its mirror is about the other axis, and its y runs up.

A symbol flips and turns about its origin and nothing else moves, so a flip or a
turn changes the part's line of the file and no `at`. With (dx, dy) what stands
at that offset from the origin before, a pin, a corner of the box or a text's
place, and y down:

|  | (dx, dy) becomes |
| -- | -- |
| `flip = True` | (-dx, dy) |
| `turn = 90` | (dy, -dx) |
| `turn = 180` | (-dx, -dy) |
| `turn = 270` | (-dy, dx) |

The way a pin points turns likewise.

Each kind of device has one symbol, Ledare's, drawn as designers draw it. Its
pins and its box, before a flip or a turn, from its origin, which is in its
channel's column or its body's:

| Kind | Pins | Box, from and to | Drawn |
| -- | -- | -- | -- |
| `nmos` | `d` (0, -2), `g` (-2, 0), `s` (0, 2), `b` (1, 0) | (-2, -2), (1, 2) | drain above its source |
| `pmos` | `s` (0, -2), `g` (-2, 0), `d` (0, 2), `b` (1, 0) | (-2, -2), (1, 2) | source above its drain |
| `resistor` | `a` (0, -2), `b` (0, 2), `body` (1, 0) | (-1, -2), (1, 2) | upright |
| `capacitor` | `a` (0, -2), `b` (0, 2) | (-1, -2), (1, 2) | upright, `a` its upper plate |
| `diode` | `a` (0, -2), `c` (0, 2) | (-1, -2), (1, 2) | conducting downwards |
| `instance` | its child's symbol's | its child's symbol's | as its child states ([Symbols](#symbols)) |

A pin points out of its symbol: a drain and a source up and down, a gate to the
left, a bulk to the right, each as its part's flip and turn leave it. A wire
leaves or enters a pin along that line ([Wires](#wires)).

A diode's polarity is its symbol's, so the rule that a drawing labels a diode's
pins goes with the ASCII syntax.

An instance is drawn as its child's symbol, with the instance's name and its
child's block's beside it. Its origin is its symbol's, an outline's the middle
of its box, so `at`, a flip and a turn mean for a child what they mean for a
device: two children that are a pair stand as far from their axis as two
transistors do, and a pin that is alone on its side of an outline is in `at`'s
row or column, as a gate is. So a parent's wires follow its child's symbol, as a
pin list follows its ports today: a child whose symbol moves a pin moves it in
every parent, and each parent's checks say which wires no longer run clear.

### Symbols

A symbol is four things: its origin; its box, the room that it stands in; its
pins, each with a name, a place and the way that it points; and its artwork. The
pins are a table and are never read out of the artwork: the wires and the checks
need each pin's place exactly.

- **Every place in a symbol is counted from its origin,** which is where a
  part's `at` puts the symbol and what it flips and turns about. So a pin's
  place as its symbol writes it is its offset from `at`, and the table of
  [Parts](#parts) applies to the numbers as they are written.
- **The origin is where the symbol's author puts it,** and the box may be
  lopsided about it: a MOSFET's is in its channel's column, with its gate two
  steps to the left and its bulk one to the right. An outline's is the middle of
  its box.
- **A pin stands on a whole step, on the box's edge or inside it,** and a wire
  leaves it the way it points, through what is left of the box. So artwork can
  be smaller than its box and a pin stand on it, as a supply's pin on an
  amplifier's slanted side. A pin on the edge points out of the box.
- **A label or a flag at a pin inside the box stands at the box's edge,** where
  the pin's way out reaches it, with a stub from the pin, so that it is drawn
  over no artwork.

A block states its own, `symbol = ...` in `schematic(...)`, in one of two forms.

**An outline of Ledare's, sized from its pins.** `box(...)`, `triangle(...)` and
`trapezoid(...)`, each with the block's ports on its sides in the order that
they are drawn:

```python
symbol = triangle(
    left = ["inp", "inn"],
    right = ["out"],
    top = ["vdd"],
    bottom = ["ibias", "vss"],
    names = {"inp": "+", "inn": "-"},
),
```

- **The pins stand on the box, two steps apart,** each side's centred on it, in
  its list's order, from the top on the left and the right and from the left on
  the top and the bottom. A side of n places needs 2n + 2 steps, and the box is
  as wide and as tall as its fuller side each way needs, and four steps at
  least: this one is six steps square, from (-3, -3) to (3, 3) about its origin,
  `inp` at (-3, -1), `inn` at (-3, 1), `out` at (3, 0), `vdd` at (0, -3),
  `ibias` at (-1, 3) and `vss` at (1, 3). `None` in a list leaves a place empty,
  and `size = (w, h)` states a larger box. A size is even both ways, so that the
  middle is on the grid.
- **A triangle's flat side is towards the box's left and its tip towards the
  middle of its right,** as an amplifier is drawn. **A trapezoid's long side is
  towards the left and its short side towards the right,** as a multiplexer and
  a data converter are. Both stand a step inside the box at left and right,
  which leaves each pin a stub and the tip room for a bubble. Their proportions
  are step 2's.
- **An outline's pins stand on its box's edge, and one that the outline doesn't
  reach has a stub to it,** so a triangle's and a trapezoid's pins stand where a
  box's of the same lists would, and a block that changes its outline moves no
  wire of a parent. A slanted side passes through few whole steps, which a
  symbol sized from its lists can't choose; one that is `drawn` can.
- **Every port is a pin,** one that is `no_connect = True` too: a parent and a
  bench connect it.
- **Each pin's name is written at its pin,** inside the outline where it is at
  the pin and beside the stub where it isn't. `names` gives another text for a
  pin, as an amplifier's signs here, or `""` for none.
- **`art`** is artwork drawn over the outline, as below, for what an outline
  lacks: an inverter's bubble, a clock's wedge, a comparator's hysteresis.
- **The lists may be computed,** so a script whose ports aren't a fixed list, as
  the DAC comparator's follow its array's, has a symbol that grows with them.
  This is what the outlines are for; fixed artwork can't.

**Artwork that the block draws.** `drawn(box, pins, art)` states the box, by two
of its corners, the pins and the artwork, all from the origin; the inverter as a
triangle with its bubble, its supplies' pins on its slanted sides:

```python
symbol = drawn(
    box = ((-3, -2), (3, 2)),
    pins = {
        "a": pin((-3, 0), "left"),
        "y": pin((3, 0), "right"),
        "vdd": pin((0, -1), "up"),
        "vss": pin((0, 1), "down"),
    },
    art = r"""
        <polygon points="-2,-2 -2,2 2,0"/>
        <circle cx="2.3" cy="0" r="0.3"/>
        <path d="M-3 0 H-2 M2.6 0 H3"/>
    """,
),
```

Its origin is its middle here, as nothing asks for another. A block that is
drawn as a component, a switch, puts it where a designer lines the component up,
as a MOSFET's is.

`art` is SVG, in a subset that the front end reads and checks:

- **Its coordinates are the grid's,** from the symbol's origin, y down as the
  file's are, and may be fractions and negative. Over an outline they are from
  the middle of its box.
- **The shapes are `path`, `line`, `polyline`, `polygon`, `rect`, `circle`,
  `ellipse` and `text`,** with the attributes that say where they are, and
  `class`, of the few that the guide lists, as the one that fills a shape. A
  `path` takes `M`, `L`, `H`, `V`, `C`, `Q`, `A` and `Z` and their relative
  forms, and no element a `transform`. The list is provisional, as the words
  are.
- **`art` is a run of elements,** with no root of its own.
- **It states no colour, stroke, fill, font or style.** The renderer draws every
  symbol's shapes in one style, by class ([The SVG](#the-svg)), which is what
  lets a short guide keep the blocks' symbols alike, and a page restyle them.
- **It holds nothing else:** no script, link, image, `id` or element of another
  kind. The picture ends up in an interactive page.
- **Text is `text`,** with `x`, `y` and `text-anchor`, its middle line at `y`. A
  part that is flipped or turned moves its text's place, and the side of that
  place that the text stands on, and never mirrors or upends its letters: an
  amplifier's sign that stood inside its left edge stands inside its right edge
  after a flip. How a text stands after a quarter turn is among the symbols'
  details ([Open questions](#open-questions)).

The front end reads artwork into the scene's shapes; nothing pastes a file's
text into a picture.

A block without `symbol` has a box, its ports on the sides that their words
give, in their order: `inp`, `clock` and `bias` on the left, `out` and `inout`
on the right, `supply` on top and `ground` below. That serves Ledare's fixtures
and a block that no picture shows yet. Each of the blocks states its own when it
is ported.

- **A script states its symbol in the same words,** `symbol(...)` beside its
  `ports(...)`, though it has no picture of its inside: it is drawn in its
  parents' and its benches'. The scripts' host reads it with the geometry's
  crate, artwork and all.
- **Ledare's own symbols are symbols of this form,** kept in the geometry's
  crate: a device's, an ideal element's and a port's flag are each a box, a pin
  table and artwork in the subset, read by the code that reads a block's.
- **A block's symbol is a file of its own beside its circuit,** written by the
  front end that reads the block's schematic, a `.schi` file's or a script's. It
  is no part of the circuit and none of the scene, so an edit inside a block's
  picture rebuilds no parent, and an edit of its symbol alone rebuilds its
  parents' pictures and no circuit's bytes. A parent's build and a fixture's
  picture read it there. That is new: a parent's build reads its child's circuit
  today (`--child`, ledare/schematic/procedural/script.bzl), and nothing else of
  it.
- **A block with no schematic file has the default box.** A block that a
  generator in Python builds runs neither front end, and nine of Ledare's eleven
  bench files with fixtures test such blocks. What reads a block's symbol makes
  the box from the block's ports where there is no file.
- **Only a picture needs a symbol.** The netlist comes from the statements and
  the child's ports, so the front end checks a picture where it is asked for the
  scene, as the build asks for every declared variant, and not otherwise. What
  builds a block and draws nothing passes no symbol and is unchanged:
  `ScriptGenerator` (ledare/schematic/procedural/script.py), which builds a
  block's circuit in Python, and a bench's runner.

A circle, as a mixer's or an oscillator's, is `drawn` until blocks repeat it.

What the guide holds, written at step 2's look: which blocks take which outline;
signals from left to right, the supply above and the ground below, a bias and a
clock out of the signal's way; and each mark drawn once to copy, an amplifier's
signs, an inversion's bubble, a clock's wedge.

### Ports

A port's word gains `at`, where its flag stands: the shape that marks a net as
the block's, drawn by the port's direction.

- **`at = (x, y)`** stands the flag at a point, and a wire of the port's net
  reaches it by naming the port as its end, `port("a")`, so the flag's
  coordinates are written once and a flag that moves takes its wire's end.
- **`at = "M1.g"`** stands it at a pin, and puts the pin on the port's net, as a
  label there would.
- **A flag stands beyond the end of what it marks:** on the far side of its
  place from the one wire that ends there, or the way that its pin points. Its
  shape is its port's direction's, an input's pointing into the circuit, an
  output's out of it and an `inout`'s both ways, so an input on the right of the
  picture is drawn facing left. Another wire of the net joins the first, and not
  the flag.
- **A flag is a symbol of Ledare's, with a box,** which the checks hold clear as
  they hold a part's.
- **A port has a flag, or a label of its net at least,** unless it is
  `no_connect = True`: the block's interface is in the picture. A port leaves
  `at` out where no one place is its own, a supply, a ground, or a signal as the
  StrongARM's `clkb`, which reaches four dummies' gates across the picture and
  no other pin; its labels draw it.
- `edge` stays what it is, the edge of the layout's cell where a parent joins
  the port, and says nothing of the picture.

### Wires

`wire(net, steps)` is one unbranched run of a net, stated as the lines that it
runs along and not as its bends:

- **`steps`** starts at a pin, `"M1.s"`, a port's flag, `port("a")`, or a point,
  `(x, y)`; then come its tracks, each `x(8)`, the vertical line at x = 8, or
  `y(24)`, the horizontal line at y = 24; and it ends at a pin, a flag or a
  point, or on its last track.
- **The wire runs along a chain of lines, each crossing the next, and bends
  where they cross:** the line out of its start, each track in turn, and the
  line into its end. So every segment is horizontal or vertical, tracks
  alternate, an `x` then a `y`, and no bend's coordinates are written.
- **A pin's line is its own:** a wire leaves or enters a pin the way the pin
  points, a gate along its row and a drain or a source along its column, on the
  pin's outer side.
- **A point and a flag have no line of their own.** One that lies on its
  neighbour's line takes that line: a flag in a gate's row, on the gate's outer
  side, is one segment to the gate, and a point on a track is where the wire
  starts along it. Elsewhere it takes the line that crosses its neighbour's. Two
  of them with no track between are in one row or one column.
- **So the ends say how many tracks a wire takes.** A drain to a gate takes
  none: the drain's column and the gate's row cross once. Two gates take one,
  the column that joins their rows. Two pins that face each other in one line
  take none.
- **A wire that ends on a track stops where it reaches it,** which is how a
  branch is written, with no coordinate of the run that it joins.
- **An end at a pin puts the pin on the wire's net.** That statement is the
  connection; the pin's place follows from its part's `at`, `flip` and `turn`.
- **An end at a point or on a track** stands on another wire of its net, or at a
  label of its net.
- **A dot is drawn where three or more segments of a net meet,** and none at a
  corner that two wires' ends make. Two wires of one net that cross are joined
  where they cross, with a dot.

The inverter's `a` is the two gates' rows joined by the column at x = 8,
`["MP.g", x(8), "MN.g"]`, and a branch from the port's flag to that column,
`[port("a"), x(8)]`. An input pair and its tail, mirrored about x = 18:

```python
"M1": nmos("core", size = p().input, at = (10, 20)),
"M2": nmos("core", size = p().input, at = (26, 20), flip = True),
"M5": nmos("core", size = p().bias, copies = p().tail_ratio, at = (18, 28)),
...
wire("tail", ["M1.s", y(24), "M2.s"]),
wire("tail", ["M5.d", y(24)]),
```

A part that moves takes its wires' ends with it. Moving M5 two steps to the left
changes its `at` and no wire: its drain's column still reaches `y(24)`. So a
diff of a rearrangement is the parts that moved and the tracks that moved with
them. The file's coordinates are the parts', the flags', the tracks' and those
of the labels and ends that stand at points. A pin's are written nowhere, but a
track may repeat one: a branch onto a run between two pins names that run's
line, as the inverter's `x(12)` is its drains' column, and moves when they do.

A segment at 45 degrees isn't in the format: see
[Open questions](#open-questions).

### Labels

`label(net, at = ...)` names a net where it stands, at a pin, `at = "MP.b"`, or
at a point on a wire of its net, usually its end:

- **A label on a pin puts the pin on its net,** with no wire, as a bracketed
  label beside a pin does today: a bulk on its supply, a gate on a bias net. A
  wire of its net may end at that pin too.
- **A net drawn in more than one piece has a label on each piece,** so the
  reader is told that the pieces are one net. A port's flag is its piece's.
- **A label is drawn by what its net is:** a `supply` port's as the supply's
  bar, a `ground` port's as the ground's symbol, and any other as the net's
  name.
- **A supply's bar is drawn above its place and a ground's symbol below it,
  upright always.** At a pin that points sideways, as a bulk, a short elbow
  joins the pin to it.
- **Any other label points away from its pin, or on from its wire's end,** and
  one in the middle of a run stands above it, or to the right of an upright one;
  `side = "top"`, `"bottom"`, `"left"` or `"right"` says otherwise. A supply's
  and a ground's label take no `side`.

### Nets

Every wire and every label names its net, so no net is unnamed. A net's name has
the form that it has today (ledare/schematic/words/names.rs), or, for the nets
that a drawing leaves unlabelled today, its alphabetically first pin, `"M1.d"`:
a name of that form is refused unless that pin is on the net and is its first.
So the StrongARM keeps `M1.d` and `M10.d`, its intents and its stick diagram
keep naming them, and its circuit keeps its bytes.

### What only some variants have

`wire` and `label` take `when`, as a part and an intent do, and `sheet` goes:

- A variant's picture is its entries that exist. A sheet existed because an
  ASCII drawing can't leave an element out; an entry with a place can.
- A wire or a label that names a pin of a part that doesn't exist in a variant
  is refused there, naming the `when` that fails, so it has its part's `when`,
  as an intent has.
- The double tail's dummy switches stand at the nodes that they load, each with
  its wires under `when = dummies`, where today they are a sheet apart.
- A port's `at` takes no `when`: every variant has the block's ports.

### The formatter

`schi_fmt` writes the new entries as it writes the others: one part, wire and
label a line, each word's keywords in their order, then `at`, `flip`, `turn`,
then `when` and `doc`; a wire's steps on one line where they fit; `flip = False`
and `turn = 0` left out as defaults. It keeps the author's order of wires and
labels, which means nothing to the circuit, and moves no coordinate.

### Finding a place

A wire needs no pin's coordinates, but a track that runs clear of a symbol, a
label at a point and a part set in line with another do. An author finds a place
in four ways:

- **The symbols' table,** above, in the guide: a MOSFET's drain and source are
  in its column, two steps above and below its `at`, its gate in its row, two
  steps to the left.
- **`schi_places`,** a tool that prints, for a variant, each part's box and each
  pin's place, direction and net, each track, and each wire's bends as they
  resolve. It reads the parts' entries for the first, so it prints them for a
  file whose wires don't yet pass their checks, which is when an author needs
  them. It prints the block's own symbol too, its box and each pin's place,
  which artwork over an outline is placed against.
- **Every error,** which names the places of what it refuses.
- **The render's ruler:** `--grid` draws the grid faintly, with its coordinates
  along the top and the left edge, to see where there is room. A number read off
  an image is approximate; `schi_places` is the exact one.

## The checks

The netlist is what the file states: each pin's net is its wire's or its
label's. The checks then hold the picture to it, each at its entry's place in
the file, with the coordinates of what it names, in every variant on the entries
that exist there.

### What is refused

A variant's build fails on each of these, as it fails on a drawing that doesn't
parse today.

Of the statements:

- A pin on no net, or on two: `M1.g` at the end of a wire of `inp` and under a
  label of `inn`.
- The nets' rule, as today: a net that is no port is on two pins at least, and a
  port on one, unless it is `no_connect = True`.
- A wire, a label or an intent that names a part, a pin or a net that the module
  lacks, or that a `when` leaves out.
- A wire of fewer than two steps; `port("a")` in a wire of another net, of a
  port that states no `at`, or of one whose `at` is a pin; a second wire that
  ends at one flag.

Of the block's symbol:

- A port that it names twice or not at all, or a name that is no port, in its
  pins or its `names`.
- A pin outside the box, two at one place, one that stands in another's way out
  of the box, or one on the box's edge that doesn't point out of it; a pin's way
  that isn't `left`, `right`, `up` or `down`.
- A `drawn` box whose corners aren't whole steps, the first above and to the
  left of the second, or that leaves its origin outside; an outline's stated
  size that is smaller than its pins need, or that isn't even.
- Artwork that isn't in the subset.

Nothing checks that artwork agrees with its pins, a stub drawn to where no pin
stands: that shows in the render.

Of the picture:

- **A wire whose lines don't chain.** Two in a row that run the same way: a wire
  between two gates with no track, or a track that is its neighbour's own line,
  as `y(12)` before a gate whose row is 12. Two points with no track between
  that share no row or column. A segment of no length. A wire that leaves a pin
  on its inner side, through its symbol. The error names the pin's place and its
  line, as the author wrote the pin's name and not its coordinates: "`M2.g` is
  at (24, 12) and is entered along its row, which `y(12)` is too: leave the
  track out".
- **Things of two nets that touch.** Wires of two nets may cross, each in the
  middle of a segment, which draws no dot; they share no end, no bend and no
  stretch, and neither runs over the other's pin, label or flag. This is what
  catches a mistyped net: a wire of `tial` that ends on a wire of `tail` is
  refused where they meet.
- **A loose end:** a wire's end, at a point or on a track, that is on no wire,
  label or flag of its net. The error names the nearest thing of the net, which
  is usually a step away.
- **Two wires of one net over the same stretch,** or one wire twice over its
  own.
- **A net in pieces without a label** on each, a port's flag being its piece's.
- **A label on nothing,** a port's flag that nothing reaches, or a port with
  neither a flag nor a label.
- **Symbols that overlap or stand too close,** each with the room for its text.
  A symbol states that room, a box beside its own that turns with it: a device's
  on its bulk's side, for its name and its size, and an instance's above its
  box, both provisionally. It is one size on every PDK and in every variant, so
  a picture that passes on one passes on all.
- **A wire that touches a symbol's box, its edge included,** anywhere but at a
  pin on the edge where the wire ends, or along the stretch that a pin inside
  the box points along, for a wire that ends at that pin.
- **A symbol's box that reaches a negative coordinate,** as its part's flip and
  turn leave it.

### Style notes

What makes a drawing read well and can be computed is reported, by the action
that builds the scene and by the render, without failing the build:

- **Current runs down the page:** no MOSFET is turned upside down, no supply's
  label is at a pin that points down, and no ground's at one that points up.
- **A declared pair is drawn as a pair.** The two parts of each `mirrored` and
  `symmetric` intent stand in one row, one the flip of the other, and pairs that
  stand above one another share their axis; a block of two stages side by side,
  as the double tail, has an axis for each.
- **Wires for the signal path, labels for the rest.** The note counts the pins
  that are on a signal net by a label where a wire to the net's nearest piece
  would be short.
- **A wire with tracks that it could drop and still pass the checks,** which a
  diode connection's two, round its own symbol, are not; a junction of four; a
  label or a part's text that lies over a wire; and a text that is longer than
  its room, which is counted from its characters, at a width a character that
  the crate states, so that no check needs a font. A size's text follows the
  PDK, which is why its length is a note and its room the refusal's.

A note becomes a refusal once every block passes it; which do is settled as the
ports are made ([Open questions](#open-questions)). What can't be computed, the
signal from left to right, the bias branches beside the core, is the guide's,
written from the trial ports of step 4.

## The scene and the renderer

Three pieces, each reading only the one before:

1. **The geometry's crate** resolves a variant's entries into a scene.
2. **`schematic_svg`** writes a scene as an SVG.
3. **`schematic_png`** rasterizes an SVG, for agents, who read an image.

### The scene

A scene is a variant's picture resolved, a proto beside the crate
(`scene.proto`, written `.binpb`), with the circuit's names on everything:

- **Each part:** its name, its kind, its box and its transform; each pin's name,
  place and net; what is written beside it, its name, its class and its size as
  the variant evaluates it, with the formula that the file wrote; its `doc`; and
  for an instance, its child's module's name.
- **Each symbol that a part uses, once:** its box, its pins and its shapes, an
  outline's as they resolve and artwork's as the front end read them, with each
  text apart from the shapes. A reader of the scene draws shapes and reads no
  SVG.
- **Each wire:** its net and its points, its ends and every bend, as its tracks
  resolve them; and each junction's dot. A scene holds no track: a reader of it
  draws points.
- **Each label and each port's flag:** its net, its place, its direction and how
  it is drawn.
- **The module's name, the file's path and the schematic's `doc`,** each entry's
  place in the file, and the style notes.

It names parts and nets as the circuit does, and holds nothing of the circuit
that the circuit holds: a tool that wants the intents or a device's fingers as
the PDK made them reads the circuit and joins by name.

`schi_declarations` writes the scene and the block's symbol beside the
declarations, each a file, from the one evaluation of the variant, so a file's
errors are reported once. An edit that moves a coordinate alone rewrites the
scene and leaves the circuit's bytes, so nothing downstream of the circuit runs
again.

### The SVG

`schematic_svg` reads a scene and nothing else, and its output is the same bytes
for the same scene:

- **Each element carries its names as data:** a part's group `data-part="M1"`, a
  pin `data-pin="M1.d"` and `data-net="tail"`, a wire, a junction and a label
  `data-net`, a flag `data-port`, an instance `data-child-module`.
- **Styling is by class,** `part nmos`, `wire`, `label supply`, in one `<style>`
  element that an embedding page replaces. No element states a colour, a
  symbol's shapes included, a device's and a block's alike.
- **Text is text,** so a net's name is found by searching the page.
- **A `<title>` on each part and net** gives a browser's own tooltip in the
  static file: a part's kind, class and size, a net's name.

### The PNG

Agents look at a schematic as they look at a layout, and an MR's description
shows it. `schematic_png` takes `--size` and `--window`, as the layout's render
does, to zoom in on a part of a large schematic, and `--grid`, the ruler of
[Finding a place](#finding-a-place). It needs a rasterizer and a font, which the
build has neither of today ([Open questions](#open-questions)).

### The build

- **`name_<pdk>_schematic_render`,** beside `name_<pdk>_render` and tagged
  `manual` like it, for each variant of a drawn block:
  `bazel build //blocks/ota:ota_sky130A_schematic_render` writes
  `ota_sky130A_schematic.svg` and `.png`. It is per PDK, as the sizes written
  beside the parts are. It writes the block's symbol alone too, as a parent
  would draw it, which is how an author looks at one; a script's block has that
  picture and no other.
- **The scene is built with the circuit,** so every declared variant's picture
  is checked by `bazel test //...`, whether or not anyone renders it.
- **Ledare's fixtures have golden SVGs,** which hold the renderer's output and
  make a change of a symbol visible in review.
- **A block's picture is in no file of the source tree,** a README's included:
  it is rendered from build outputs, as the tables are (decision 7).

### What the later tools need

The interactive page and the simulation data aren't built here. What is built
for them:

- **The scene is the interface.** A page is a second reader of it, beside
  `schematic_svg`, and neither reads a `.schi` file.
- **Names are the circuit's.** A bench probes a net inside the block as
  `DUT.tail`; the scene's `tail` is that net, and a device's current is its
  part's pin's. An instance names its child's module, so a page can descend into
  the child's scene with the path that a simulation's names have.
- **Room is kept beside each part,** by the spacing that the checks hold, where
  an operating point's values will be written.
- **Nothing in the SVG is flattened into paths without its names,** so a page
  can restyle a net on hover with the static file's own elements.

## The crate, and what it shares

The geometry is one crate, `schematic_geometry` (ledare/schematic/geometry/),
which depends on neither file format:

- the symbols: Ledare's own, the outlines, the reader of artwork and its subset,
  each symbol's pins and box, and the transform of a flip and a turn;
- the connectivity, from wires' ends and labels to each pin's net;
- each wire's points, from its ends' lines and its tracks;
- the checks of the picture and the style notes, each naming entries by an index
  that its caller turns into a place in its file;
- the scene.

The `.schi` front end reads its entries with Ruff's parser, as it reads the rest
of the file, evaluates each entry's `when`, and gives the crate the entries that
exist. Its module's checks (ledare/schematic/format/module.rs) keep what is the
module's, the nets' rule and what an intent names, and lose what was the
drawing's. The scripts' host gives the crate a script's symbol. From step 7 the
bench format gives the crate a fixture's entries likewise. `file_drawing` and
`schematic_parser` are deleted in step 9.

## Bench fixtures

After the `.schi` work, in steps 7 to 9. A fixture becomes:

```python
follower = fixture(
    ground = "vss",
    elements = {
        "DUT": dut(at = (20, 8)),
        "VDD": vsource(condition().vdd, at = (4, 8)),
        "CL": capacitor(r().load, at = (36, 8)),
        ...
    },
    wires = [...],
    labels = [...],
    doc = "The OTA as a follower of half the supply.",
)
```

- **Each element's word gains `at`, `flip` and `turn`,** and the fixture `wires`
  and `labels`, in the `.schi` file's words and with its checks. A fixture has
  no `when`.
- **Five ideal symbols are new:** a voltage source, a current source, whose
  arrow is its current's direction, an inductor, and the two-pin resistor and
  capacitor, drawn as the PDK's without a body. Each is a symbol of Ledare's, in
  the devices' form. `dut()` is drawn as the block's own symbol, and
  `driver(dut())` as a triangle of `a`, `y`, `vdd` and `vss`.
- **The fixture's `ground` is drawn as the ground's symbol;** a testbench has no
  ports, so every other label is its net's name.
- **A fixture is one picture for every condition,** so the scene writes an
  element's value as its file writes it, `condition().vdd`, where a schematic's
  writes a size's value.
- **The runner builds the testbench from the statements,** through the crate, in
  place of the parser (ledare/spec/runner/testbench.rs). Each net has the name
  that its wires and labels state, one of a pin's form held to the rule of
  [Nets](#nets), so a net that a drawing leaves unlabelled keeps the name that
  it has today. A testbench isn't held to the nets' rule, as today: a node on
  one pin, to read it, is a label on that pin.
- **A fixture's picture is built and checked by an action of its own,** which
  reads the block's symbol beside its circuit, or makes the default box. The
  runner draws nothing, so it and what it is given of the block
  (`BlockUnderTest`, ledare/spec/dut/dut.proto) are unchanged, and the bench
  format's checker keeps the checks of the statements, on the block's ports as
  today.
- **The hooks' spec writes a fixture without its picture,** as it writes it
  without its docs (ledare/spec/runner/hooks_spec.rs), so that an element that
  moves reruns nothing that reads the hooks. It prints a bench that is read
  again, so the fixture stays one that reads: every element at one place, no
  wire, and a label on each pin, of the pin's net, in a fixed order, the form
  that the converter writes. Nothing asks for that fixture's scene, so its
  picture isn't checked.
- **A render target of each fixture,** and the model's `Drawing` in
  ledare/spec/format/format.proto replaced by the entries.

## Porting

- **Both forms read until the last file is ported.** A `.schi` file states
  `drawing` or the new entries, never both; a fixture likewise. A block is
  ported in an MR of its own, as each needs a person's or a reviewing agent's
  look at its picture.
- **A converter writes the starting point,** a tool in ledare/schematic/format/
  that is deleted with the ASCII syntax. From a file and the parser's result it
  writes each part at its place in the drawing, scaled to the grid, and a label
  on every pin, of the pin's net. That file builds the same circuit by
  construction, before a wire is drawn.
- **An agent then draws it:** moves the parts to a designer's arrangement, puts
  wires in place of labels, and reads the render until the picture is one that
  the guide's conventions describe. The circuit's bytes are compared after every
  change, so the drawing can't change the circuit unnoticed.
- **A tool that makes room,** `schi_shift`, moves everything beyond a line by a
  number of steps, the parts, the flags, the tracks and the points, the edit
  that a text of coordinates makes costly. It is the formatter's reading and
  printing with one change between.
- **Ledare's fixtures** are converted, and those that test what goes, a sheet, a
  drawing's syntax error, a bracketed pin, are replaced by fixtures of the
  picture's checks.

## Steps

Each is an MR or a few. Steps 1 to 6 are the `.schi` work, 7 to 9 the benches'.

1. **The geometry's crate and the scene.** The symbols, Ledare's own, the three
   outlines and the reader of artwork with its subset; the connectivity, the
   checks, the notes and `scene.proto`, tested on entries built in its tests. It
   settles the words, the symbols' sizes and the grid, the spacing provisionally
   until step 2's look. Done when each refusal of [The checks](#the-checks) has
   a test at a fixture that shows it.
2. **The renderer.** `schematic_svg` and `schematic_png`, with golden SVGs of
   scenes written as `.txtpb` fixtures: every symbol of Ledare's and every
   outline in every flip and turn, with text that stays upright; the symbols of
   an amplifier, a clocked comparator, an inverter and a multiplexer as the
   guide would have a block state them; a crossing, a junction, each label's and
   flag's form, and the ruler; and one whole schematic, the OTA's, resolved by
   step 1's crate from entries written in a test, so that the text beside the
   parts, the labels at the bulks and how close the wires run are seen with the
   symbols, before the front end is built. Done when the user has looked at the
   symbols and that picture and agreed that they read as a designer's, and the
   guide's page of symbols is written from that look.
3. **The front end reads the geometry.** `at`, `flip`, `turn`, `wires`, `labels`
   and their `when`, and `symbol`, in the reader, the printer and the model; the
   scene and the block's symbol written beside the declarations, each a file,
   the picture checked where the scene is asked for, and a child's symbol read
   by its parent's build; `name_<pdk>_schematic_render`; the converter,
   `schi_places` and `schi_shift`; a fixture package in ledare/tests, a parent
   and its child, with a golden of its circuit and its SVG; the guide,
   schematic_format.md, teaching both forms. Done when the fixture's circuit is
   the bytes that its ASCII form builds.
4. **The trial ports:** the inverter, the OTA and the folded cascode, the last
   by a fresh agent from the guide alone, as the RC low-pass tried the format's
   guide; and the buffer, which places the inverter twice, so that a block's
   symbol is seen in a parent before the others' are stated. Each states its
   symbol. Done when the user has looked at the four pictures, and the guide
   holds the conventions that they taught and the notes that became refusals.
5. **The other nine blocks,** the double tail with its dummy switches under
   `when`; and `symbol(...)` in a script, with the symbols of the blocks whose
   schematics are scripts, which no trial port needs. Each MR's description
   shows its picture and its symbol. The StrongARM's and the double tail's are
   where a segment at 45 degrees is judged ([Open questions](#open-questions)).
6. **`.schi` loses `drawing` and `sheet`.** The reader, the printer and the
   model; Ledare's `.schi` fixtures converted, and the drawings that the front
   end's tests write; schematic_format.md, concepts.md and the decisions say
   what a drawn schematic is now.
7. **A fixture reads the geometry.** The ideal symbols; `at`, `flip`, `turn`,
   `wires` and `labels` in the bench format's reader, printer, model and checks;
   the runner building from the statements; the action that builds and checks a
   fixture's picture, and its render target; the hooks' spec without places;
   bench_format.md teaching both forms. Done when a fixture of Ledare's in both
   forms makes the same request, byte for byte.
8. **The 46 fixtures ported,** the blocks' in an MR for each block, Ledare's
   together, each with what its format test says of a drawing.
9. **The ASCII drawing deleted:** `drawing` in the bench format,
   `schematic_parser`, `file_drawing`, the converter, schematic_syntax.md with
   every link to it, CLAUDE.md's, AGENTS.md's and the guides' among them, the
   drawings left in tests, and the decisions that are the ASCII syntax's.

Step 2's whole schematic needs step 1's crate; the rest of step 2 needs
`scene.proto` alone. Steps 7 to 9 need step 2's renderer and step 1's crate, and
nothing of steps 3 to 6 but what the ports taught.

## Acceptance

- **The same circuits.** Every ported block's `name_<pdk>_schematic_circuit`
  writes the bytes that it wrote before, the circuit's and the nets' images',
  compared as
  [schematic_scripts.md, Changing a script without changing its circuit](../../schematic_scripts.md#changing-a-script-without-changing-its-circuit)
  says, in every declared variant on each PDK. So no layout's golden moves and
  no simulation runs again.
- **The same testbenches.** Every ported fixture's requests are the bytes that
  they were, so a port of a bench reruns no solver action: compared as the
  requests that each check's pools plan, their `requests_<stage>` and
  `mismatch_requests_<stage>` directories (ledare/spec/simulation.bzl), before
  the port and after it.
- **Every picture has been looked at:** each port's MR shows it, and a reviewer
  holds it to the guide's conventions.
- **No ASCII drawing is left,** in a block, a fixture of Ledare's, a guide or
  the code.

## What it changes of the decisions

In [decisions/schematics.md](../../internal/decisions/schematics.md), as each
step lands:

- **"ASCII drawings for hand-designed cells, code for generated structure"**
  becomes drawn schematics with geometry for hand-designed cells, with the
  reason of this proposal's "Why" and the ASCII drawing among the rejected.
- **"Rust for the ASCII schematic parser, ..."**, **"A bracketed pin in a pin
  list ..."** and **"A bracketed pin's label ..."** are removed with the syntax,
  in step 9.
- **"A diode's pins are `a`, its anode, and `c`, its cathode, which a drawing
  labels"** keeps the pins' names and loses the labelling: the symbol states the
  polarity.
- **"Code for wiring that only connects pins to named nets"** stays, reworded: a
  schematic whose every pin would be under a label is a script.
- **"A manufacturable module's net that is no port is on two pins at least,
  ..."** stays, with what it says of a drawing reworded.
- **"A drawn schematic is a file, `<block>.schi`, ..."** and **"A `.schi` file
  is written in Python's syntax ..."** name the new entries in `drawing`'s
  place.
- **"A schematic's parts that some variants lack are entries with a `when`,
  drawn on a sheet of their own, ..."** loses its sheets: a wire and a label
  take a `when`.

New entries, in "Drawn schematics' files":

- **A wire's end names its pin, and the picture is checked against the netlist
  that the statements give,** with connectivity read from coordinates, as
  schematic editors read it, among the rejected.
- **A wire states the lines that it runs along, its tracks, and its bends follow
  from them and from its ends' pins,** with every bend a point among the
  rejected.
- **A schematic's geometry is no part of its declarations or its circuit.**
- **A device's symbol is Ledare's, one a kind, and a block states its own: an
  outline of Ledare's sized from its pins, or artwork in a subset of SVG, with
  its pins a table,** with a box from the child's ports alone, a vocabulary of
  outlines and marks, and pins that a parent places among the rejected.
- **A scene is what every reader of a schematic's picture reads, and it names
  parts and nets as the circuit does.**
- **A check of the picture refuses; a style note reports,** with the list of
  each.

In "Scripts", that a script states its block's symbol and nothing else of a
picture.

In [decisions/specs.md](../../internal/decisions/specs.md), the entries of a
fixture's drawing and of how the runner builds a testbench, in steps 7 and 9.
decisions.md itself names no drawing's syntax and needs no entry.

## Risks

- **An agent's drawing may be correct and still read badly.** This is the
  proposal's main risk, and no check removes it. The trial ports of step 4 are
  where it shows, before nine more blocks are drawn; the user's look at them is
  the gate. Expect each block to take several rounds of drawing and rendering.
- **The symbols are a matter of a designer's eye.** Step 2 ends at the user's
  look for that reason, before any file depends on a symbol's size.
- **The blocks' symbols may drift apart.** Each block draws its own, and what
  keeps them alike is the outlines, the one style that the renderer draws them
  in, and a guide, with no check of proportion or of where a mark stands. Each
  port's MR shows the symbol, and a mark that blocks keep redrawing becomes an
  outline's or the guide's.
- **A child's symbol that changes moves pins in every parent and bench.** The
  checks refuse a wire that it breaks; a picture that it leaves legal and worse
  shows only in the render.
- **Artwork over an outline is placed by numbers that follow the outline's
  size,** so a block that gains a port may leave its artwork where the outline
  was. It shows in the render, and `drawn` is the form for a symbol with much
  artwork.
- **The text is no longer the picture.** A reviewer reads a schematic's change
  in an image, not in the diff, and an agent must render to see what it drew.
  The connections still read from the text, as each wire's end names its pin.
- **A moved part can reroute a wire without a word.** Its wires' ends follow it
  along their tracks, which is what keeps a diff small. A route that then runs
  through a symbol or onto another net is refused; one that is legal and ugly
  shows only in the render, so an author looks at the picture after moving a
  part, as after any edit.
- **Coordinates are costly to edit by hand.** Making room moves many numbers,
  which `schi_shift` is for; more such tools may be needed, and the trial ports
  will say which.
- **Two forms in the tree** from step 3 to step 6, and again from 7 to 9. Each
  file is one or the other, and the acceptance's comparison of bytes is what
  keeps a port from changing a circuit.
- **A rasterizer and a font are new dependencies,** in one tool's binary, and a
  reader of XML one in the front end's.

## Open questions

- **The rasterizer.** The candidate is the crate `resvg`, in `schematic_png`
  alone, with a font checked in beside it so that the image doesn't depend on
  the machine's. Its crates and their licences haven't been read; step 2 does,
  and proposes it or another to the user before pinning it.
- **The reader of artwork's XML.** The geometry's crate needs one, in the front
  end's binary. No crate has been chosen or read; step 1 proposes one to the
  user before pinning it, as step 2 does the rasterizer.
- **Which style notes refuse.** Decided at the end of step 4, from what the
  trial pictures pass.
- **The symbols' details:** an arrow or a bubble for a PMOS, a zigzag or a box
  for a resistor, the supply's bar; an outline's proportions, where a pin's name
  stands, how a text stands after a quarter turn, and the artwork's elements and
  classes. Of a triangle's proportions: a step inside its box, its stubs on its
  slanted sides come out in unlike lengths; filling its box shortens them and
  takes the room at its tip for a bubble. Settled in step 2 with the user.
- **A segment at 45 degrees.** The format has none: every segment is along a
  pin's line or a track. The user isn't sure of them (decision 9): they aren't
  essential and they widen what an author must choose between, but a diagonal
  sometimes makes a circuit easier to read, as a latch's cross-coupling drawn as
  a cross. Tracks don't rule them out: a wire's steps could take two points in a
  row, joined straight. Decided when the StrongARM and the double tail are
  drawn, in step 5, from how their cross-couplings read drawn square. Adding
  them then changes no file that is already drawn.

How the rasterizer, the style notes and the symbols' details are to be settled
is the user's decision 7.

## Not chosen

- **Rendering the ASCII drawing as it is.** Its grid of characters caps the
  picture: the parts stand where the text put them, and the labels that stand
  for wires stay labels.
- **A GUI editor first,** as proposals/done/schematic_format.md planned. It is
  far off, and the format is needed before it (decision 2).
- **Coordinates at a wire's ends too,** with connectivity read from where things
  touch, as schematic editors do and as the user first sketched. A wire one step
  off would disconnect with nothing to say so, and the netlist couldn't be read
  from the text. A net on every wire, which the user's sketch had, is kept: it
  is what makes a crossing unambiguous and catches a mistyped name.
- **Every bend a point,** `wire("a", ["MP.g", (8, 6), (8, 14), "MN.g"])`, as
  this proposal first had it. Each bend beside a pin repeats the pin's row or
  column, so an author computes every pin's place from its symbol's offsets to
  write a wire, and a part that moves leaves its wires' bends behind: each such
  wire is refused until its bends are edited, and the diff of a rearrangement is
  every wire that it touched. Tracks state what a point states and the pin
  doesn't already (decision 8).
- **A list of devices apart from `parts`.** A part would be stated twice, and
  the two held to each other by a check.
- **Sheets kept.** They are there because an ASCII drawing can't leave an
  element out.
- **xschem's or KiCad's format as the source.** Neither has typed formulas of
  the parameters, `when`, intents or the checks, and the file would be a second
  statement beside one of them.
- **Symbols and a format that another editor could open,** as the PDKs' xschem
  symbols' pin places, with an export or an import. Opening these schematics in
  another editor doesn't matter to the user, and the format is designed from
  what Ledare needs, with no other's looked up (decision 10).
- **An instance as a box from its child's ports alone,** as this proposal first
  had it: each port on the side that its word gives, in the ports' order. It
  puts the OTA's bias among its inputs, makes the order along a side the
  interface's, which nobody reorders for a picture, and draws as boxes the ten
  blocks that a designer draws as triangles, the amplifiers, the comparators,
  the buffer and the inverter, nine of them in every one of their own benches.
  It stays as the default of a block that states no symbol (decision 11).
- **A vocabulary of outlines and marks,** words for an inversion's bubble, a
  clock's wedge and an amplifier's signs. It solves little: an agent writes SVG
  without trouble, and a guide keeps the symbols alike. Nothing that reads the
  picture needs a mark's meaning; a later tool attaches to pins, parts and nets
  (decision 12).
- **Artwork alone, with no outlines of Ledare's.** SVG has no parameters, and a
  script whose ports follow a parameter needs a symbol that grows with them.
- **A child placed by a corner of its box,** as this proposal first had it. A
  flip about a corner throws the box to the other side of `at`, and a pair of
  children couldn't be stated as a pair of transistors is (decision 15).
- **Every symbol's origin the middle of its box, and every pin on the box's
  edge.** A MOSFET's gate and bulk would stand equally far from its channel, or
  its symbol be drawn oddly, and an amplifier's supply pin couldn't stand on its
  slanted side (decision 15).
- **A triangle of one fixed slope, its pins on its slanted sides,** one step
  down for two across, so that the sides pass through whole steps. It needs no
  stubs, but it reads nearly as a triangle with stubs does, its width follows
  from its height, a lone supply's pin can't stand in its middle column, and a
  block that changes from a box to a triangle moves its pins in every parent
  (decision 16).
- **Pins that a parent places,** each instance stating where its child's stand.
  A block would look different in every parent, and each bench would state its
  block's again.
- **A symbol's sides from where the block's own picture has its flags.** A
  supply has no flag, a script no picture, and a flag moved for the inside's
  sake would rearrange every parent without a word.
- **The picture placed automatically from the netlist.** A designer's
  arrangement is what makes an analog schematic read, and it is what this
  proposal exists to state.
- **A textproto for the geometry.** People and agents read and write the file,
  which stays in Python's syntax as a whole.
- **The bench fixtures in the same steps as `.schi`.** The user's decision 4:
  the fixtures follow, once the format has been tried on the blocks.

## Left for later

- **A GUI editor,** which reads and prints the file as the formatter does.
- **The interactive page and simulation data on the schematic** (decision 5).
- **A picture of a schematic script,** which would need a placement. Until then
  a block whose schematic is a script has its symbol and no picture of its
  inside, and of the blocks that place children that is every one but the
  buffer: the DAC comparator, the most hierarchical block of the tree, is a
  script.
- **More outlines,** as a circle, once blocks repeat one as `drawn`.
- **A symbol that one parent draws otherwise,** as an amplifier with its
  inverting input above. A flip and a turn move its supplies' pins with it.
- **Names for the nets that are named by a pin,** as the StrongARM's `M1.d`: a
  change of those blocks' circuits, apart from this.

## The user's decisions

Of 2026-11-22.

01. **The ASCII drawing goes from `.schi`.** It isn't good enough for an analog
    designer, who needs a schematic that looks as they are used to. The file
    states its devices with coordinates and its wires with their nets and where
    they run, every bend determined (how a bend is stated is decision 8).
02. **It is built before any GUI.** Agents write the format as it is, and are
    responsible for a layout that a person finds readable.
03. **A static tool from `.schi` to SVG is part of it,** from the start.
04. **The bench fixtures are part of this proposal, in steps of their own after
    the `.schi` work.**
05. **Later, and not in this proposal,** tools with which agents answer IC
    engineers in chat with interactive HTML: the schematic with hover effects,
    and then simulation data along it, currents, voltages, perhaps waveforms.
    The renderer is built knowing it.
06. **Four choices of the design, as recommended:** a wire's ends name pins; a
    part's place and orientation are on its entry in `parts`; sheets go, for
    `when` on wires and labels; and the blocks are ported by a converter's
    starting point that an agent then redraws against the render.
07. **The open questions are settled as the proposal says:** step 2 reads the
    rasterizer's crates and their licences and proposes it, or another, before
    pinning it; the symbols' details are settled at the user's look in step 2,
    and which style notes refuse at the end of step 4; and a rendered schematic
    is committed to no file, as the tables aren't.
08. **A wire's bends are tracks, not points.** A diff is less noisy when parts
    are only moved around. An author still needs a way to find the place of
    every pin of a part, or will have a hard time writing a schematic.
09. **A segment at 45 degrees is undecided.** Tracks don't force them out, which
    is solvable; they aren't essential, and they add to the design space, but
    they sometimes make a circuit simpler to read.
10. **No other editor's format is looked up or matched.** Opening or editing
    these schematics in xschem doesn't matter, and it is better to think about
    what this design needs than to copy others.
11. **A block's symbol is designed, and is more than a rectangle from the
    start.** A way to declare other shapes is worth designing already now.
12. **A symbol's artwork is SVG, with a set of the most basic shapes predefined
    and their width and height under the file's control,** and no vocabulary of
    its own: that solves little, as agents write SVG without trouble, and a
    basic style guide is enough to keep the symbols alike.
13. **The symbol's design is as [Symbols](#symbols) has it,** the pins a table,
    the artwork a checked subset, Ledare's own symbols in the same form and a
    box by the ports' words the default, **with a trapezoid among the outlines
    from the start:** it is known to be needed and is little code.
14. **Four choices that the review left, as recommended:** a wire's step names a
    port, so that its flag's coordinates are written once; a supply's and a
    ground's label is drawn upright, with an elbow at a pin that points
    sideways; any port may leave `at` out where its net is labelled; and step 2
    shows one whole schematic, while a script's symbol waits for step 5.
15. **A symbol states its origin, about which it flips and turns, and may be
    lopsided about it.** The middle of the box, in place of a corner, is less
    intrusive for flips and turns, but pins left and right can't always stand
    equally far from it, or a MOSFET would be drawn strangely; and a pin needn't
    stand at the very edge of a symbol, as an amplifier's needn't.
16. **An outline's pins stay on its box's edge, with stubs, and a block that
    wants its pins on its artwork draws its symbol.** A triangle of one fixed
    slope with its pins on its sides was sketched beside the two and not taken:
    it looks nearly as the stubs do, and costs a supply's pin its middle column
    and every parent its wires when a block changes its outline.
