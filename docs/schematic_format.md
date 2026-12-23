<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Drawn schematics, `.schi` files

A block whose schematic a person designs states it as a file, `<block>.schi`:
its ports, optional block symbol, placed parts, `wires`, `labels`, and intents,
with sizes that are formulas of the block's parameters. A front end in Rust
reads it in a build action, the block's parameters and its children's circuits
(and child symbols) in, its declarations, resolved scene and block symbol out,
and the scripts' finish makes the circuit from them, with no Python of the
block's. This guide says how to write one; the geometry representation and
symbol system are in [schematic_symbols.md](schematic_symbols.md).

Every drawn block is written so; `blocks/*/*.schi` lists them. Good examples are
the inverter, [blocks/inverter](../blocks/inverter), the simplest; the buffer,
[blocks/buffer](../blocks/buffer), which places two children; the StrongARM,
[blocks/strongarm](../blocks/strongarm), with its intents, dummy switches and
docs; and the double tail, [blocks/double_tail](../blocks/double_tail), whose
dummy switches only some variants have. Ledare's fixture blocks are in
[ledare/tests/schi_block_test](../ledare/tests/schi_block_test).

## When a schematic is a `.schi` file

A schematic whose drawing helps a reader follow its topology is drawn, in a
`.schi` file. A schematic whose parts or ports follow from a parameter, as an
array's bits, or whose wiring only connects parts to named nets, is a script
([schematic_scripts.md](schematic_scripts.md)). A `.schi` file has no loops,
functions or comprehensions: a block that needs one is a script.

## The file

A file is written in Python's syntax, with none of Python's meaning, as a stick
diagram, a bench and a spec are. After an optional
[file comment](#file-comments), it binds its formulas, one a line, and calls
`schematic(...)` once.

```text
file := file_comment? formula_binding* schematic(...)
```

The inverter's,
[blocks/inverter/inverter.schi](../blocks/inverter/inverter.schi):

```python
schematic(
    ports = [
        inp("a", at = (4, 9)),
        out("y", at = (14, 9)),
        supply("vdd"),
        ground("vss"),
    ],
    symbol = drawn(
        box = ((-3, -2), (3, 2)),
        pins = {
            port("a"): symbol_pin((-3, 0), "left"),
            port("y"): symbol_pin((3, 0), "right"),
            port("vdd"): symbol_pin((0, -2), "up"),
            port("vss"): symbol_pin((0, 2), "down"),
        },
        art = r"""
            <polygon points="-2,-2 -2,2 2,0" class="outline"/>
            <circle cx="2.32" cy="0" r="0.32" class="mark"/>
            <line x1="-3" y1="0" x2="-2" y2="0" class="pin"/>
            <line x1="2.64" y1="0" x2="3" y2="0" class="pin"/>
            <line x1="0" y1="-2" x2="0" y2="-1" class="pin"/>
            <line x1="0" y1="1" x2="0" y2="2" class="pin"/>
        """,
    ),
    parts = {
        "MP": pmos("core", w = p().wp, l = p().l, at = (10, 6)),
        "MN": nmos("core", w = p().wn, l = p().l, at = (10, 12)),
    },
    wires = [
        wire(net("a"), [port("a"), x(6), term("MP.g")]),
        wire(net("a"), [(6, 9), term("MN.g")]),
        wire(net("y"), [term("MP.d"), term("MN.d")]),
        wire(net("y"), [(10, 9), port("y")]),
    ],
    labels = [
        label(net("vdd"), at = term("MP.s")),
        label(net("vdd"), at = term("MP.b")),
        label(net("vss"), at = term("MN.s")),
        label(net("vss"), at = term("MN.b")),
    ],
    doc = "A CMOS inverter.",
)
```

`schematic` takes its keywords in this order: `ports`, always written; `symbol`,
optional; `parts`, always written; `wires`, `labels`, `intents`, and `requires`,
left out where they would be empty; and `doc`. There are no loops, no `if`
blocks, no functions and no comprehensions: a value that depends on a parameter
is a [formula](#what-a-file-reads).

### Words, keywords and names

As in a stick diagram
([stick_format.md, Words, keywords and names](stick_format.md#words-keywords-and-names)):

- a word of the format stands only before `(`, always with its brackets:
  `nmos(...)`, `p()`;
- a keyword stands before `=` inside a call: `size = `, `at = `, `doc = `;
- any other bare name is a formula that the file binds: `tail` in
  `multiplier = tail`.

A quoted string is a fixed value, a name that its entry declares, or a name from
outside the drawing, such as a device's class. What an entry names of the
circuit is a [reference](schematic_scripts.md#references), which says what kind
of thing it names: `net("tail")`, `term("M1.g")` of a device, `port("X1.y")` of
an instance, `part("M1")`, or `port("inp")`, the schematic's own. The words are
the scripts', with the same arguments in the same order
([schematic_scripts.md, The words](schematic_scripts.md#the-words)), but for
what a drawing and data make other: a part takes no name and no nets
([Parts](#parts)); `schematic`, `wire`, `label`, `x`, `y`, `box`, `triangle`,
`trapezoid`, `drawn`, `symbol_pin`, `instance`, `child`, `p`, `preset_match` and
`require` are the format's own; and so are the keywords `when` and `doc`, where
a script writes an `if` and a comment.

### The BUILD

The block's BUILD names the file, with the full name of the block's parameters
message, as a script's does
([schematic_scripts.md, The file and its BUILD](schematic_scripts.md#the-file-and-its-build)):

```starlark
ledare_block(
    name = "inverter",
    parameters_message = "blocks.inverter.InverterParameters",
    schematic = "inverter.schi",
    ...
    deps = [":inverter_py_pb2"],
)
```

The extension tells the build that the file is a drawn schematic's. Its
`children` are what the file's `child("field")` reads. `srcs` lists the block's
Python but its layout's, as its bench and spec where they are Python; a block
with none leaves `srcs` out, as the current mirror does, whose schematic, bench
and spec are files. The parameters message is in a proto of the block's own,
whose `py_proto_library` stays in `deps`, where the build finds the message for
the block's generator file. Its BUILD file fails to load, saying why, where it
omits `schematic` or `parameters_message`
([The Python that builds its schematic](#the-python-that-builds-its-schematic)).

Two blocks of one package may name one file, as the OTA's `ota` and
`ota_low_offset` do. Each block builds the file at its own parameters, and the
two give one generator where their `parameters_message` and `children` are one.

## Ports

`ports` is a list, the module's interface in its order, of the scripts' port
words:

| Word | By position | By keyword |
| -- | -- | -- |
| `inp`, `out`, `inout`, `supply`, `ground`, `bias` | the port's name | `no_connect = False`, `at = None` |
| `clock` | the port's name | `complement = None`, `no_connect = False`, `at = None` |
| `port_group` | the group's name, a list of member ports |  |

`inp` is an input signal, `out` an output signal, `inout` an inout signal,
`supply` and `ground` inout supplies, `bias` an input bias and `clock` an input
clock, as a script's and `ledare.schematic.schematic`'s. A port is the
schematic's net of its name, so its name is letters and digits, as a label's is.
`complement` is a clock's complement, another port, `port("clkb")`. Every
argument is a literal: no drawn block's ports follow from its parameters, and
neither a port nor a `port_group` takes `when`.

`port_group("name", [...])` declares a named ordered collection of ports in
place without changing the module's port order:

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
]
```

A group's name uses the same identifier rule as a port or net, is unique within
the module, and lives in its own namespace separate from nets (so a group name
never claims a net's or a port's spelling). Each group must hold at least one
ordinary port declaration; nesting a `port_group` inside another, declaring the
same group name twice (even adjacently), or declaring the same port twice across
the whole `ports` list is refused at the conflicting source locations. Every
member keeps its own `at`, `edge`, `no_connect`, `complement` and symbol
coverage rules unchanged.

A port may state `at = (x, y)` (a non-negative integer grid point reached by one
wire naming `port("<name>")`) or `at = term("M1.g")` (a port flag attached
directly to a part's terminal or port). Supply and ground ports usually omit
`at` and connect through `label(net("vdd"), at = ...)` /
`label(net("vss"), at = ...)`.

A port that joins no connection, as a substrate that only the layout taps, says
so with `no_connect = True`. That tells the schematic that no device's terminal
and no child's port joins the port (and refuses any that does); every declared
port still requires a pin in the layout, such as a substrate tap's rail or an
edge-to-edge column for a net that a parent joins across the cell
([stick_format.md, Columns](stick_format.md#columns)).

## Block symbols

A `.schi` file may optionally declare `symbol = ...` to control how parent
schematics draw instances of the block
([schematic_symbols.md](schematic_symbols.md)). When `symbol` is left out,
Ledare builds the default `box` symbol from the block's ports (`inp`, `clock`,
`bias` on the left; `out`, `inout` on the right; `supply` on top; `ground` on
bottom).

The built-in outlines are `box(...)`, `triangle(...)`, and `trapezoid(...)`,
taking optional keywords:

- `left`, `right`, `top`, `bottom`: lists of ports, `[port("inp"), None]`, with
  `None` for an empty spacing slot;
- `size = (w, h)`: explicit positive even grid dimensions;
- `names = {port("inp"): "+", ...}`: display-name overrides per port (`""` hides
  a port's label);
- `label = "CS"`: optional interior label centered in the outline;
- `art = r"""..."""`: optional SVG artwork overlay in symbol-local coordinates.

Custom symbols use
`drawn(box = ((x1, y1), (x2, y2)), pins = {port("a"): symbol_pin((-2, 0), "left"), ...}, art = r"""...""")`.
Symbols are validated eagerly when the file is read against the block's declared
ports (catching missing/unknown/duplicate ports, odd or undersized dimensions,
and disallowed SVG elements or classes immediately).

## Geometry, wires, and labels

A `.schi` file places parts, ports, wires, and labels on a non-negative integer
grid (`x` running right, `y` running down):

```python
schematic(
    ports = [
        inp("vin", at = (4, 14)),
        out("vout", at = (18, 10)),
        supply("vdd"),
        ground("vss"),
    ],
    symbol = triangle(
        left = [port("vin")],
        right = [port("vout")],
        top = [port("vdd")],
        bottom = [port("vss")],
        size = (6, 6),
        label = "CS",
    ),
    parts = {
        "M1": nmos("core", size = p().input, at = (10, 14)),
        "R1": resistor("poly_high", l = p().load_length, at = (10, 6)),
    },
    wires = [
        wire(net("vin"), [port("vin"), term("M1.g")]),
        wire(net("vout"), [term("R1.b"), term("M1.d")]),
        wire(net("vout"), [(10, 10), port("vout")]),
    ],
    labels = [
        label(net("vdd"), at = term("R1.a")),
        label(net("vss"), at = term("R1.body")),
        label(net("vss"), at = term("M1.s")),
        label(net("vss"), at = term("M1.b")),
    ],
)
```

- **Part placements:** Every part in `parts` requires `at = (x, y)` (literal
  non-negative integer pair, never a formula), and accepts optional
  `flip = True|False` (mirror left-to-right about origin before turning; default
  `False`) and `turn = 0|90|180|270` (counterclockwise degrees; default `0`).
  Canonical keyword order puts `at`, `flip`, `turn` after the part's own
  keywords and before `when` and `doc`.
- **`wires`:** A list of `wire(net, steps, when = ..., doc = ...)`, in author
  order, where `net` is the wire's net, `net("out")`, and `steps` is an ordered
  list of at least two wire steps following a strict anchor/track grammar:
  - **Endpoints (anchors):** a wire must start at an anchor — `term("M1.g")` (a
    device's terminal), `port("X1.y")` (an instance's port), `port("name")` (a
    port of the schematic placed at a grid point), or `(x, y)` (an explicit grid
    point) — and ends either at an anchor or at a final track (`x(n)` or `y(n)`)
    that lands on another wire or a label of the same net (connecting to a port
    flag requires the explicit `port("name")` endpoint).
  - **Intermediate steps (tracks only):** every step strictly between the start
    and end must be an orthogonal routing track `x(n)` (vertical line `x = n`)
    or `y(n)` (horizontal line `y = n`), strictly alternating axis (`x` then `y`
    or `y` then `x`). Intermediate `(x, y)` points and consecutive same-axis
    tracks (`x(a), x(b)`) are refused.
  - **2-step auto-routing:** a wire with no intermediate tracks (`[a, b]`)
    connects collinear anchors straight; perpendicular anchors automatically
    take the single L-bend matching the directions in which their symbols' pins
    point. On a MOSFET, a 2-step wire between the terminal `b` and `s` or `d`
    (such as `wire(net("tail"), [term("M1.b"), term("M1.s")])`) automatically
    draws a tight 1-step outer box-perimeter L-hook without entering the symbol
    interior.
- **`labels`:** A list of
  `label(net, at = ..., side = ..., when = ..., doc = ...)`, in author order,
  where `at` is `term("M1.b")` or `port("X1.vdd")` (connecting it to `net`) or
  `(x, y)` (labeling a wire of `net` at that point), and optional `side` is
  `"top"`, `"bottom"`, `"left"` or `"right"`. `side` is refused on `supply` and
  `ground` ports' nets, which are always drawn upright. On a module with a
  single `supply` (or single `ground`) port, labels at MOSFETs' bulk terminals
  matching that default rail (`label(net("vdd"), at = term("M3.b"))`,
  `label(net("vss"), at = term("M1.b"))`) are folded automatically into a clean
  3-terminal MOSFET symbol and noted in the bottom-left schematic legend
  ([schematic_symbols.md, Visual style](schematic_symbols.md#visual-style)).
- **Connectivity and nets' rule:** Every present connection is on exactly one
  net (a schematic that leaves one open is a script, with `no_connect()`). A net
  that is no port must join at least two connections, and a port at least one,
  unless it is `no_connect = True`; a mistyped net name is refused naming the
  module's nearest net. Two nets, or two parts, whose names differ only in case
  (`en` and `eN`) are refused, as SPICE reads them as one. So is a net whose
  first name, all of it before its first `.`, is `x` or `X` and a number without
  a leading zero (`x2`, `X1.y`; `x2a`, `x01` and `xx1` pass): the extraction
  names its devices `X0`, `X1`, ..., and ngspice would read the extracted nodes
  of the net `x2`, `x2.t0`, ..., as nodes inside the device `X2`. A net's name
  is a letter or `_`, then letters, digits, `_`, `[` and `]`, or the connection
  that names it: a part, `.` and a terminal or port of it that is on the net and
  is the first of the net's connections in alphabetical order,
  `wire(net("M1.d"), [term("M3.s"), term("M1.d")])`. A dotted name of no such
  connection (`M3.s` there, `a.b`) or of two dots (`a.b.c`) is refused.
- **Checks, style notes, and layout conventions:** Picture checks (clearance, no
  wire through symbol interiors, no cross-net touches, no loose ends, nothing
  left unconnected, nets' rule) fail the build on violation. Non-fatal style
  notes (current flow, pair alignment, signal labels, redundant tracks, four-way
  junctions, text over wire, text overflow) print to stderr without failing the
  build. See
  [schematic_symbols.md, Drawing and layout conventions](schematic_symbols.md#drawing-and-layout-conventions)
  for quantified spacing rules, rail conventions, and the full list of picture
  checks and style notes.

## Parts

`parts` is a dict from each drawn element's name to its part, a call of its
kind's word, with the device's class first, the PDK's by the name that its
descriptor gives it (`"core"`, `"thick_oxide"`, `"poly_high"`, `"mim"`), always
written, as it chooses an oxide and a voltage rating. Schematics can place, and
pre-layout benches can simulate, any MOSFET class that the PDK's descriptor
defines, including `"thick_oxide"`. Layout rows draw `"core"` (thin-oxide)
transistors on every PDK and gf180mcuD's `"thick_oxide"` (6 V) ones, classes
mixed by rows within a frame, each row of one class, or in frames side by side;
sky130A's `"thick_oxide"` is refused ([layout.md, Rows](layout.md#rows);
[layout_coverage.md, Isolation](layout_coverage.md#isolation)):

| Word | By position | By keyword |
| -- | -- | -- |
| `nmos`, `pmos` | its class | `w`, `l`, `fingers = 1`, `multiplier = 1`; or `size`, `copies = 1` |
| `resistor` | its class | `l`, `w = None`, `multiplier = 1` |
| `capacitor` | its class | `w`, `l`, `multiplier = 1` |
| `diode` | its class | `w`, `l` |
| `instance` | `child("field")` |  |

A part takes no name, as its key is its name, and no nets, as the drawing
connects it. A name is a key once: a second is refused, where Python's dict
would drop it. The dict's order is the author's and means nothing, so a pair's
two parts can stand together; the module holds its parts sorted by name. Each
word takes `when`, for a part that only some variants have
([What only some variants have](#what-only-some-variants-have)), and `doc`.

- **`w` and `l`** are formulas of nm, and `fingers` and `multiplier` formulas of
  counts. A MOSFET's `w` is its total width, which the PDK splits into its
  fingers. A resistor's `w = None`, or a formula that is `None` in a variant, is
  its class's own width: `w = p().rz_width` of an optional length.
- **`size = p().input`** gives a `ledare.MosfetSize` in place of the four, as
  `nmos_of` takes one. It is a path to a field of that type, always set, not a
  formula ([What a file reads](#what-a-file-reads)).
- **`copies = n`,** beside `size` alone, is that many of the size in parallel:
  the part's multiplier is the size's times `n`, and the rest is the size's. So
  a mirror's output, `tail_ratio` times its reference, is
  `size = p().bias, copies = p().tail_ratio`. `n` is a formula of a count, which
  a variant refuses where it isn't positive, or where the part's multiplier
  would pass the 32 bits that a circuit holds. Where a part takes its four sizes
  by keyword, `multiplier` says it.
- **Two MOSFETs alike in parallel** are one part, also where the layout draws
  them apart: with their `w` and their `fingers` both added up, as `w` is the
  total width, or `copies = 2` of their `size`
  ([layout.md, A transistor in parts](layout.md#a-transistor-in-parts)). That is
  the simpler way to write two alike, unless something needs them apart, as a
  `symmetric` does.
- **`size = dummy_switch_size(size, ratio)`** is a dummy switch's size, from its
  switch's, a path to its `ledare.MosfetSize`, and the ratio that its
  `dummy_switch` intent states, written alike ([Intents](#intents)): at the
  switch's length and multiplier, `ratio` times its fingers, each as wide as the
  switch's, where that is a whole number, so that the two share their diffusion
  at one width, and else as many fingers, each `ratio` as wide. A variant
  refuses a ratio that isn't positive, a ratio by its path whose denominator
  isn't, and fingers that would be no whole number of nm wide; a written ratio
  whose denominator is 0 is refused when the file is read. It stands at `size`
  alone, with no `copies` beside it.
- **`instance(child("field"), at = (x, y))`** places the built circuit of the
  child that the block's BUILD names for that field. Its ports are the child's,
  which `wires`, `labels`, and port `at` connect by `port("X1.y")`.

The OTA's tail, `tail_ratio` copies of its bias's size, and an equalizer's dummy
switch, half as wide as the switch M4:

```python
"M5": nmos("core", size = p().bias, copies = p().tail_ratio, at = (16, 22)),
"M4": nmos("core", size = p().switch, at = (28, 10)),
"MD": nmos("core", size = dummy_switch_size(p().switch, (1, 2)), at = (38, 10)),
```

with, in `intents`,
`dummy_switch(part("MD"), switch = part("M4"), node = net("outp"), ratio = (1, 2))`.
Validation holds the dummy's width to its intent's ratio, which counts the
multiplier on both.

## Intents

`intents` is a list of the scripts' intent words with the scripts' arguments
([schematic_scripts.md, The words](schematic_scripts.md#the-words);
[intents.md](intents.md)): `symmetric`, `mirrored` and `differential_pair` of
two parts, `parasitic_symmetry`, the presets `precise_match`, `moderate_match`
and `minimal_match`, each group property alone, as `common_centroid([...])`,
`sensitive`, `aggressor`, `speed_critical` and `resistance_critical` of a net,
`aging_critical` of a MOSFET, `forward_biased` and `dummy_switch`. The list is
the author's order of the declarations, which the declarations keep, and in
which errors are reported; its order means nothing to the circuit. The finished
circuit holds the intents canonical: each preset expanded into its properties,
the properties on the same members merged, a repeated one once, and all of them
sorted, so `module.netlist.intents` is not in the file's order;
`block.describe_intents()` gives each with its source. The OTA's:

```python
intents = [
    mirrored(part("M1"), part("M2")),
    mirrored(part("M3"), part("M4")),
    parasitic_symmetry(),
    preset_match([part("M1"), part("M2")], level = p().input_matching),
    preset_match([part("M3"), part("M4")], level = p().load_matching),
    minimal_match([part("M6"), part("M5")]),
],
```

Their arguments are literals, but two:

- **`preset_match(members, level = formula)`** is the preset that a parameter
  chooses, for a block whose variants ask for different levels. `level` is a
  formula of the names of `ledare.MatchGroup.Level` in lower case, `"minimal"`,
  `"moderate"`, `"precise"` or `"level_unspecified"`: a field of that enum, a
  literal, or a table of them. `"precis"`, a `string` field or another enum's is
  refused when the file is read, and a variant whose level is
  `"level_unspecified"` is refused there. It takes `without` and `electrical`,
  as the three presets do.
- **A dummy switch's `ratio`** is exact: an int, `ratio = 1`, a pair of ints,
  its numerator and its denominator, `ratio = (1, 2)`, or a path to a
  `ledare.Ratio` of the parameters, `ratio = p().output_dummy_switches`, whose
  denominator a variant refuses where it isn't positive.

A pair of nets that `parasitic_symmetry` excludes is a tuple,
`exclude_capacitances = [(net("outp"), net("vdd"))]`, and a preset's `without`
and `electrical` name the group properties by their words, `["end_dummies"]`. An
intent names parts and nets as the drawing names them, an unlabelled net by its
first connection, `net("M1.d")`; another on that net, `net("M3.s")`, is refused
with the name to write. A keyword whose value is its word's default is left out,
as the formatter leaves it.

## What only some variants have

A part, wire, label, or intent that only some variants have takes a `when`. The
double tail's dummy switches, which its parameters choose with an optional
message, `dummy_switches`, read:

```python
dummies = p().dummy_switches != None

schematic(
    ...
    parts = {
        "M3": pmos("core", size = p().precharge, at = (16, 8), flip = True),
        ...
        "MD3": pmos(
            "core",
            size = dummy_switch_size(p().precharge, p().dummy_switches.precharge),
            at = (8, 8),
            when = dummies,
        ),
        ...
    },
    wires = [
        ...
        wire(net("fn"), [term("MD3.d"), y(11), x(16)], when = dummies),
        wire(net("fn"), [term("MD3.s"), y(5), x(12), y(11)], when = dummies),
    ],
    labels = [
        ...
        label(net("clkb"), at = term("MD3.g"), when = dummies),
        label(net("vdd"), at = term("MD3.b"), when = dummies),
    ],
    intents = [
        ...
        dummy_switch(
            part("MD3"),
            switch = part("M3"),
            node = net("fn"),
            ratio = p().dummy_switches.precharge,
            when = dummies,
        ),
        ...
        symmetric(part("MD3"), part("MD4"), when = dummies),
    ],
)
```

### `when`

- **`when = cond`** on a part, a wire, a label, or an intent means that it
  exists only where `cond` holds, as on a stick diagram's entry
  ([stick_format.md, Entries and conditions](stick_format.md#entries-and-conditions)):
  `cond` is a switch, a formula of type `Bool` bound at the top of the file,
  `not` a switch, or those joined by `and`, `when = dummies and not wide`. A
  condition is bound to a name, as `dummies` is, and `when` names it.
- Every part's word, `wire`, `label`, every intent's, and `preset_match` take
  `when`, after their other keywords and before `doc`. A port takes none: every
  variant has the block's ports, and a block whose ports follow from its
  parameters is a script. `require` takes none, as its test reads what it needs.
- A formula or a path of an entry that doesn't exist in a variant isn't
  evaluated there, so it can't fail there.
- A wire, label, or intent that names a part absent in a variant is refused
  naming the part's `when`, so each wire, label, and intent touching an optional
  part carries that part's `when`.
- A name is a key once, with or without a `when`: two parts of one name, each
  with its own `when`, are refused.
- A switch that fails in a variant, as `//` by zero, is refused there; whether
  the entries that it decides exist is then unknown, so the variant's geometry
  isn't checked until it is fixed.

### An optional message

A message of the parameters that isn't marked `LEGACY_REQUIRED` may be unset, as
the double tail's `dummy_switches` is where it has none. A file reads it:

- **whole only as a test, `p().dummy_switches != None`,** or `== None`, a `Bool`
  of whether it is set. A test of a message that is always set is refused, as it
  tests nothing.
- **through a field, `p().dummy_switches.precharge`, only where something says
  that it is set:** in a formula, a test of it, on the left of an `and`, as
  `p().spare != None and p().spare.fingers > 1`, or as the condition of an `if`
  on the side that it chooses; and in an entry, its `when`, whose switches'
  formulas the front end reads for such tests. `when = dummies` with
  `dummies = p().dummy_switches != None` says so, and so does
  `when = not no_dummies` with `no_dummies = p().dummy_switches == None`. A
  switch's name in a formula says nothing, nor does another entry's `when`.
  Elsewhere the field is refused when the file is read, for every variant:

```text
blocks/x/x.schi:31:53: `p().dummy_switches` may be unset, and a path reads a field of it only where its entry's `when` says that it is set: a switch `p().dummy_switches != None`
            size = dummy_switch_size(p().precharge, p().dummy_switches.precharge),
                                                    ^^^^^^^^^^^^^^^^^^^^^^^^^^^^
```

A path to the message itself, `size = p().spare`, reads where its entry's `when`
says that it is set, likewise.

## `require`

`requires` is a list of what the parameters must hold for the schematic to be
built:

```python
requires = [
    require(
        p().load.w % p().load.fingers == 0,
        why = "the load's width splits into whole fingers",
    ),
],
```

The test is a formula of type `Bool`, and `why` says why. A variant whose
parameters make a test false is refused, with its `why` and the values of the
parameters that the test read, and every one that fails is reported:

```text
blocks/x/x.schi:47:13: this `require` fails, where p().load.w = 4000 and p().load.fingers = 3: the load's width splits into whole fingers
            p().load.w % p().load.fingers == 0,
            ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
```

A variant evaluates its `require`s first, with the formulas that they read, and
one that fails any stops there: its errors are every `require` that fails, and
any error of a formula that a `require` reads, and none of the other formulas,
the parts, the drawing or the module's checks, whose errors would be what the
`require`s exist to prevent. So a `require` guards a formula that would fail
without it: with the resistor preamplifier's `tail_ratio = 0`,

```python
replica_width = p().input.w // p().tail_ratio
...
        "M0": nmos("core", size = p().bias, copies = p().tail_ratio),
...
    requires = [
        require(
            p().tail_ratio > 0 and p().input.fingers % p().tail_ratio == 0,
            why = "replica bias requires input fingers divisible by positive tail_ratio",
        ),
```

is refused by the `require` alone, not by the `//` by zero at `replica_width`
and the `copies` of 0 at `M0` as well. A test that guards a division states the
guard first, `p().tail_ratio > 0 and ...`, or `p().tail_ratio <= 0 or ...`, as
`and` and `or` evaluate only what they need; a formula that a test reads and
that fails is reported at its binding, beside the `require`.

What a word refuses by itself needs no `require`: a `copies` or a dummy switch's
ratio that isn't positive, a level that names no preset.

## File comments

A schematic can begin with a [file comment](stick_format.md#file-comments). The
document keeps its leading `#` lines, and the formatter writes them back in
order, unwrapped, with one blank line after them. Comments after the first
statement starts are refused.

## Entry documentation

The `schematic` call and each port, part, wire, label, and intent accept a
single string as their final keyword, `doc`. What a block's Python module said
in its docstring is the `doc` of `schematic`, in paragraphs. A `doc` is neither
empty nor blank; leave it out where it would say nothing.

Prose is written as the bench format writes it
([bench_format.md, Prose](bench_format.md#prose)): a `"""` block, wrapped at its
words, where it doesn't fit on its line or holds a paragraph break, and a
`"..."` string otherwise. A file's prose is every `doc`, a `require`'s `why` and
`forward_biased`'s `why`, which the circuit carries; the formatter never changes
a string's value.

## What a file reads

**`p()`,** the block's parameters, in formulas, which are a stick diagram's
([stick_format.md, Formulas](stick_format.md#formulas)): numbers, strings,
booleans and `None`, a parameter by its path, a formula bound above,
`x if c else y`, a table over an enum's values, comparisons, `and`, `or`, `not`,
and `+ - * // %` on integers. A field reads as Stick types it
([Typing from the parameters' descriptor](stick_format.md#typing-from-the-parameters-descriptor)):
an int, a bool and a string as themselves, an enum as its value's name in lower
case, a `ledare.Length` as an int of nm, and a message by a further `.field`
where it is marked `LEGACY_REQUIRED`, or where something says that one that may
be unset is set ([An optional message](#an-optional-message)). A formula is
bound once, above where it is used, and used somewhere:

```python
half = p().load.w // 2
level = {"four_tracks": "precise", "three_levels": "minimal"}[p().output_crossing]
```

**A path to a message,** where a position takes one: `size` and
`dummy_switch_size`'s first argument a `ledare.MosfetSize`, and a dummy switch's
ratio, at its intent or at `dummy_switch_size`, a `ledare.Ratio`. Each field of
the path is a message's that is always set, `LEGACY_REQUIRED`, as
`p().leg.size`, or one that its entry's `when` says is set, as
`p().dummy_switches.precharge` under `when = dummies`.

**`child("field")`,** in `instance`.

Nothing else: no `pdk()`, no quantity, no file. A schematic that must differ
between PDKs reads a parameter, as each PDK has its own parameters.

The file is typed once, against the parameters' descriptor, before any variant
is evaluated, so a formula of the wrong type, a table that leaves out a value of
its key or a path through a message that nothing says is set fails for every
variant at once. Each variant then evaluates the formulas of the entries that
exist there: one that fails, as `//` by zero or a length that holds no whole
number of nm, is refused in that variant. A file reads the fields that it names
and no other, so a field that it never reads fails nothing, where a script's
`p()` reads the whole message.

## Errors

An error stands at its place in the file, rendered with the file's path, line
and column, the line and carets under what it names, as a stick diagram's and a
script's are:

```text
blocks/x/x.schi:12:9: net `vs` joins one connection, `b` of `M2`, and a net that is no port must join two connections at least; the nearest net is `vss`
        "M2": nmos("core", size = p().input, at = (10, 14)),
        ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
```

Reading the file reports every error of its shape, types, and `symbol`, without
a variant: a word or a keyword that the format doesn't know, an argument too
many or left out, a word that can't stand where it is, a name stated twice, a
formula that doesn't type, an invalid symbol or SVG element, or a comment
outside the [file comment](#file-comments). A variant's build reports its own:
first every `require` that fails, with any error of a formula that one reads,
and nothing else where one does ([`require`](#require)); else, together and in
the order of the text, a switch, a formula or a path that fails at its
parameters, a child that the BUILD doesn't name, a wire or label referencing an
unknown or absent part (naming the `when` that fails where one does), an
unconnected terminal or port, the nets' rule, picture check failures (overlap,
wire clearance, cross-net touch, loose ends), and a part or net that an intent
names and the module lacks. The finish then makes each part from the PDK's
class, with its checks of the size and the grid, and expands each preset; its
errors stand at the part's or the intent's entry. Validation reads the module
whole, so its errors, as a floating gate, stand at no place.

Every declared variant on each PDK builds the file, and the action fails, naming
the block's `name_<pdk>_schematic_circuit` target, with the errors on its
output.

## Formatting

In a Ledare repository checkout, `bazel run //:format` writes each `.schi`
file's canonical text with the format's own formatter, `schi_fmt`, and
`bazel run //:format.check` holds every file to it (or format specific files
with `bazel run //tools/format:schi -- <files>`). The
[file comment](#file-comments) comes first, unwrapped. Other lines are up to 100
characters. The `schematic(...)` call and its lists and dicts break one entry to
a line with a trailing comma. Other calls, lists and dicts stay on one line
where they fit. A blank line follows the formulas, then `schematic` with
keywords in canonical order (`ports`, `symbol`, `parts`, `wires`, `labels`,
`intents`, `requires`, `doc`). Each word's keywords follow its order, then
geometry placement keywords (`at`, `flip`, `turn`), then `when` and `doc`. The
formatter leaves out default literals (including `flip = False`, `turn = 0`,
`side = None`, empty `wires`/`labels`, and omitted `symbol`). It keeps `wires`
and `labels` in author order, formats `art` as an indented `r"""..."""` block
where lossless, and follows the bench format's prose rules. It reads a file's
shape alone, without its block's parameters, so it formats a file that doesn't
type, and leaves one that doesn't read as it is, with its errors.

## Rendering and geometry tools

For any `.schi` block or variant, the manual render target writes both the
schematic and the block's symbol as deterministic SVGs and PNGs (and
[the view target](#the-interactive-view) an interactive page of the schematic):

```text
bazel build //blocks/<block>:<block>_<pdk>_schematic_render
```

This writes `<name>_<pdk>_schematic.svg`, `<name>_<pdk>_schematic.png`,
`<name>_<pdk>_symbol.svg`, and `<name>_<pdk>_symbol.png` under `bazel-bin/`.

Two helper binaries in `@ledare//ledare/schematic/format` support authoring
geometry schematics (use `bazel aquery` as in
[Trying a piece of a file](#trying-a-piece-of-a-file) to grab a block's exact
`--descriptors`, `--message`, `--parameters`, `--child`, and `--child-symbol`
paths). Because `bazel run` starts these binaries outside the caller's working
directory, pass absolute paths for all file arguments (for example, prefixed
with `"$PWD/"` from the repository root):

- **`schi_places`** — prints the block's own symbol, ports, every present part's
  `at`/`flip`/`turn`, world `box`, world `text_room` (including compact
  3-terminal boxes for implicit-bulk MOSFETs and 2-terminal symbols for
  implicit-body resistors), and pin coordinates with nets, plus each wire's
  resolved bends. Works even when wires fail checks, so you can look up exact
  pin coordinates while routing:

  ```text
  bazel run @ledare//ledare/schematic/format:schi_places -- \
      --script="$PWD/blocks/<block>/<block>.schi" \
      --descriptors="$PWD/bazel-bin/blocks/<block>/<block>_parameters_descriptors.binpb" \
      --message=blocks.<block>.<ParametersMessage> \
      --parameters="$PWD/bazel-bin/blocks/<block>/<block>_<pdk>_parameters.binpb" \
      [--name=blocks/<block>/<block>.schi] \
      [--child=<field>="$PWD/<child_schematic_circuit.binpb>" ...] \
      [--child-symbol=<field>="$PWD/<child_symbol.binpb>" ...]
  ```

- **`schi_shift`** — shifts every page coordinate `>= from` on `--axis=x|y` by
  `--by=<delta>` (leaving symbol-local coordinates inside `symbol = ...`
  untouched), refuses negative or overflowing coordinates, and writes
  canonically formatted `.schi` to stdout (reads `--file` or stdin):

  ```text
  bazel run @ledare//ledare/schematic/format:schi_shift -- \
      --axis=x --from=10 --by=4 \
      --file="$PWD/blocks/<block>/<block>.schi" \
      [--name=blocks/<block>/<block>.schi]
  ```

## The interactive view

For any `.schi` block or variant, the manual view target writes an interactive
page of its schematic: the drawing, to point at, select in, pan and zoom, beside
its intents, each with its declaration and its reason as the file states them.
It is what an agent shows when asked for a block's schematic, as HTML in a T3
Code reply or a browser:

```text
bazel build //blocks/<block>:<block>_<pdk>_schematic_view
```

This writes `<name>_<pdk>_schematic_view.html` under `bazel-bin/`, a whole page
that holds everything that it shows, Alpine included, and loads nothing. With
`--output_groups=fragment` it writes the view alone,
`<name>_<pdk>_schematic_view_fragment.html`, for a page that holds several.

- **Pointing** at a wire, a terminal, a port, a label or a port flag marks its
  net; at a part, the part. The panel below the drawing, or beside it where the
  view is 860 pixels wide or more, shows what is pointed at.
- **Clicking** a part or a net selects it, which the drawing colours as it does
  what is pointed at and draws heavier, a part's outline, a net's wires and its
  port's flag; nothing else of the drawing changes. The inspector gives a part's
  kind, class, size (and the file's formula for it), doc, its terminals or ports
  and their nets, the intents that name it, and its line in the file; a net's
  role (a port, a supply, a ground or an internal net), the connections that it
  joins and the intents that name it. Its names are links, which select what
  they name. A click on nothing or `Esc` clears the selection; a click on what
  is selected keeps it.
- **The intents and ports tabs:** The sidebar opens on **Intents** by default
  and offers a **Ports** tab beside it. **Intents** lists intents by kind, each
  kind in the order of its first in the file; a `preset_match` stands with the
  preset that the variant's level chose. Pointing at an intent, or clicking it
  to pin it, colours its parts and nets, draws a dashed box around each part
  with its name and size, inside which the wires take the intent's colour too,
  and a symmetric or mirrored pair's axis, and shows its declaration as the file
  writes it, without its `doc`, and its reason, the `doc` (and a
  `forward_biased`'s `why`). An intent whose `when` fails in the variant is
  listed last, under "Not in this variant", and marks nothing. **Ports** lists
  declared port groups (collapsible, with member count) and ungrouped ports in
  declaration order; pointing at or clicking a port group highlights every
  member's port flags, wires and symbol pins without moving flags or changing
  any custom symbol, and clicking a member selects its net and shows its group
  and file location. In a frame too narrow for the list beside the drawing, the
  list stands under it and shows some of its rows: an intent that is pinned by a
  link or a script has its row scrolled into view there, the list alone and
  never the page that holds the view.
- **Zoom** as in the layout view: pinch on a trackpad or a touch screen, a wheel
  with `Ctrl` or `⌘`, the `−`, `Fit` and `+` buttons, or the keys `+`, `-` and
  `0`. Scroll or drag to pan. At its fit the drawing doesn't scroll, so a wheel
  scrolls the page around it.
- **Child blocks and hierarchy:** A child block is drawn as its symbol, a box
  where it states none; selecting it names its module. Where a child's drawing
  was supplied (as `name_<pdk>_schematic_view` supplies every drawn child and
  grandchild automatically), you can descend into it by double-clicking the
  instance, clicking **Open** in its inspector entry, or pressing `Enter` while
  it is selected. Descending fits the child's drawing; the panel becomes the
  child's (its own parts, nets, intents and file places), and each port net's
  inspector names the parent net it is tied to through that instance (for
  example `` `a` is `mid` in buffer ``). A breadcrumb in the head bar names the
  instance path (such as `buffer › X2 · inverter_x3`), with each crumb a button;
  click an ancestor crumb or press `Backspace` to go up (`Esc` clears the
  selection and never navigates up). `Enter` and `Backspace` are the view's
  where the key's target is in the view or nothing on the page has the focus,
  never from a page's own control. Going up restores the parent's zoom and
  scroll and selects the instance you came from. A child without a drawing (such
  as a `.schi.star` script) is not descendable and its inspector entry says why;
  when its declarations are supplied (`--module-declarations`, passed
  automatically by `name_<pdk>_schematic_view`), the parent's part inspector
  still lists the child instance's declared port groups with each member's
  parent net (keeping distinct tied ports separate and marking open ones
  `open`), as it does for drawn children. An instance with no supplied child
  renders without **Open** and ignores double-click.

A standalone browser page fills the viewport and scrolls in short windows. An
inline T3 Code view or an HTML fragment fills its container's width and defaults
to 560 pixels of height. Set `--height=<px>` for a fixed height in any of these
contexts. The program, `@ledare//ledare/view/schematic:schematic_view`, takes
the target's inputs
(`bazel aquery 'mnemonic(LedareSchematicView, //blocks/<block>:<block>_<pdk>_schematic_view)'`
prints them), and `--id=<id>` and `--fragment`. Child modules are optional and
supplied as a graph of distinct modules (each embedded once) and edges from
parameter fields (`Instance.child`):

- `--child=<field>=<key>`: edge from the root's child field to `<key>` (a Bazel
  label or other unique key; split on the first `=`, so `<key>` may contain `/`,
  `:` and `=`).
- `--module=<key>`: begins a child module definition, followed by optional
  `--module-title=<name>` and either:
  - a drawn module: `--module-scene=<scene.binpb>`,
    `--module-declarations=<declarations.binpb>`,
    `--module-schematic=<block.schi>`, optional `--module-probe-group=<group>`,
    and zero or more `--module-child=<field>=<key>` edges to deeper modules; or
  - an undrawn child: `--module-reason=<why>`, shown in the parent's inspector.

A fragment is one element, its styles and markup encapsulated inside an open
Declarative Shadow Root and its colours the host page's theme, its CSS variables
(`--foreground`, `--background`, `--muted-foreground`, `--primary`, `--warning`,
`--border`, `--card`, `--font-sans` and others) with fallbacks of the system's
colours, so it follows a light or dark host. It holds no Alpine: the page that
holds it includes Alpine once, as `window.Alpine`, before or after the fragment,
which mounts its panel and hierarchy navigation when Alpine is there (and
honours any `x-ignore` ancestor). Without Alpine the root drawing still pans and
zooms. When inserted dynamically via `innerHTML`, the host re-inserts the
fragment's `<script>` so it executes and upgrades the Shadow Root. When a part
or a net is selected, the view dispatches `ledare:select` on `window`, with
`{kind, name, source, group}` (`source` the view's id and `group` its active
probe group: at the root its `data-probe-group`, which Bazel rules set to
`<block>@<pdk>` — e.g. `//blocks/ota:ota@sky130A` — and standalone CLI
invocations default to `<title>@<pdk>`, and at a child level that child's own
`<child block>@<pdk>`), and follows one that another view in the same probe
group dispatches, where the active drawing has what it names. Before it leaves a
level, down or up, it clears that level's selection and dispatches so in the
level's group.

A host may annotate a view's drawing: `annotate([...])` of its root's
`_schematicView` draws each annotation, `{net}`, `{part}`, `{part, pin}` or
`{point: [x, y]}` with a `text`, a `class` and, where `mark` is set, its net or
part marked, as a tag in the drawing's coordinates, so that it pans and zooms
with it. The tags are a view of a scene alone's; a view with a panel marks what
an annotation stands at and draws no tag, and in one with a hierarchy the
annotations are the root's drawing's, which marks no child's. A view of a scene
alone (`schematic_view::render_scene`), as a verification view shows a bench's
fixture, has no bar and no panel, and points and selects in plain script,
without Alpine (using the same selection rules: a click on what is selected
keeps it, and a click on nothing or `Esc` clears it); a host that gives it the
names by which the page's other views know some of its nets (`outside`) has it
tell a selection by them, its own name as `local`. Its host may be told what is
pointed at and what is selected, each `{kind, name}` or null, by setting the
view's `onPoint` and `onSelect`, and may select as a click does, telling the
page's other views, with `choose({kind, name})`. A tag of the class `value` is
quiet, on the drawing's ground; with `strong` it is drawn in `--sv-note`, and
with `near` and `bad` in the destructive colour, dashed and filled. A tag at a
part ends its leader on the part's drawn strokes, at the point of them nearest
the tag, a little short of it; at a net or a pin, at its anchor. A tag whose
corner stands within that gap of its part, or less than a pixel beyond it, is
drawn without a leader. At its fit the view's frame hides its overflow, so that
a wheel passes to the host page from its first gesture. A page that holds
several such views holds the script once (`html::shared`) and places copies of
them.

A script, `.schi.star`, states no drawing, so its block has no view: its
`<block>_<pdk>_schematic_view` fails analysis, saying so, and its
`<block>_<pdk>_schematic_render` draws its symbol.

## The Python that builds its schematic

The tests and tools that build a block's schematic are Python, which read its
generator. The build writes no Python of the block: its target writes a
generator file, `inverter_generator.binpb`, of the file's text, its parameters
message and defining `.proto` file, and its children's generators, as of a
script
([schematic_scripts.md, The Python that builds its schematic](schematic_scripts.md#the-python-that-builds-its-schematic)),
which a test or a tool reads through the block's description:
`block.load("//blocks/inverter").generator`. Building a block with it runs
`schi_declarations` and the finish from the runfiles, as the build's actions do.
Two blocks of one package that name one file, of one `parameters_message` and
the same `children`, give one generator. Each block's
`name_generated_module_test` holds the circuit that the generator builds from
its parameters to the one that its actions wrote, byte for byte, on each PDK. A
name that a layout or a bench needs of the schematic is read from the circuit,
not stated again beside the file.

## What a new file changes

A new drawn block, or a block whose schematic moves to a file, changes its own
package alone: the file; its BUILD, which names the file and
`parameters_message` ([The BUILD](#the-build)); and its README, which says that
the schematic is drawn in the file, linking this guide, and that the build
writes its generator file from it. Nothing of Ledare's or of another block's
changes.

A change meant to keep the circuit, as a file rewritten to read better or a
schematic moved to a file, keeps the bytes of the circuit and of the nets'
images that the same target writes beside it, `<block>_<pdk>_net_images.binpb`,
which a block without symmetric or mirrored pairs has empty, a file of no bytes:
compare both as
[schematic_scripts.md, Changing a script without changing its circuit](schematic_scripts.md#changing-a-script-without-changing-its-circuit)
says.

## Trying a piece of a file

To try a file outside its block's build, run its front end as the block's
declarations action does:
`bazel aquery 'mnemonic(LedareSchiDeclarations, //blocks/<block>:<block>_<pdk>_schematic_circuit)'`
prints the action's command line, which takes a file in `scratch/` in place of
the block's. `schi_declarations` exits 0 with the declarations written, 1 with
the file's errors on its output, and 2 where its inputs don't read.
