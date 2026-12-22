<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Schematic scripts

A block whose parts follow from its parameters states its schematic as a
Starlark file, `<block>.schi.star`, which a Rust host evaluates in a build
action: the block's parameters and its children's circuits in, the circuit out,
with no Python of the block's. This guide says how to write one.

## When a schematic is a script

A schematic that a person designs is drawn, a `.schi` file
([schematic_format.md](schematic_format.md)). A script is for what a drawing
can't say well: parts that follow from a parameter, as a capacitor array's bits
or a divider's taps, ports that follow from a child's, and wiring that only
connects pins to named nets, which a loop or a connection list says better than
a picture.

## The file and its BUILD

The script is usually `<block>.schi.star` in the block's package. Its name says
its dialect: `.schi` for its role, as both fill a block's `schematic`, and
`.star` the language, which editors, GitLab and Buildifier read it by. A
`.schi.star` gives a block what a `.schi` gives it, its circuit, its intents and
optionally its block symbol (`symbol(...)`), as a netlist that the script
states, with no internal drawing. A procedural layout is Starlark of another
dialect, `<block>.stk.star` ([procedural_layouts.md](procedural_layouts.md)),
whose words a schematic script doesn't have, so the name tells a reader which
host runs a file. Its first statement is a docstring that says what the block
is, as a `.schi` file's `doc` does; Buildifier's lint asks for it. The BUILD
names it as its `schematic`, with the full name of the block's parameters
message:

```starlark
ledare_block(
    name = "cdac",
    srcs = [],
    parameters_message = "blocks.cdac.CdacParameters",
    schematic = "cdac.schi.star",
    ...
    deps = [":cdac_py_pb2"],
)
```

The message is in a proto of the block's own, whose `py_proto_library` stays in
`deps`, as the layout imports it: the build finds the message in the descriptors
that it gathers from `deps`, and fails, saying that it has no such message,
where it isn't there. For a block with no parameters of its own,
`parameters_message = "ledare.NoParameters"` needs no proto in `deps`: the build
includes `@ledare//ledare:parameters_py_pb2` in its descriptor sets
automatically. The block's generator file
([The Python that builds its schematic](#the-python-that-builds-its-schematic))
names the parameters message and the `.proto` file that defines it, which the
build finds in the descriptors that it gathers from `deps` and the children.

A block's schematic is a Bazel file label for a script or a drawn schematic's
`.schi` ([schematic_format.md](schematic_format.md)) — in the block's package or
another package's exported schematic — and its BUILD file fails to load, saying
why, where it names no `schematic`, a `schematic` whose target name is neither
`.schi.star` nor `.schi` (a bare `.star`, or a procedural layout's `.stk.star`,
among them), or a missing `parameters_message`
([The Python that builds its schematic](#the-python-that-builds-its-schematic)).

A parent names its children in `children`, as any parent does: the field of its
parameters and the child's target, `{"dac": "//blocks/cdac"}`. That is what
`child("dac")` reads. A variant of the block has its script, at the variant's
parameters.

## What it reads

**`p()`** is the block's parameters message, read as a stick diagram reads it
([stick_format.md](stick_format.md)), each field by its name:

| The field | Reads as |
| -- | -- |
| `int32`, `int64`, `uint32` | an int; unset, its default, or 0 |
| `bool` | a bool; unset, its default, or False |
| `string` | a str; unset, its default, or "" |
| An enum | its value's name in lower case, a str; unset, its default's, or its first value's |
| `double` | a float; unset, its default, or 0.0 |
| `ledare.Length` | an int of nm, which a device's `w` and `l` take; unset, None |
| `ledare.Quantity` | a quantity, which `value_in` reads; unset and not required, None |
| Another message | a message, read by its fields; unset, None, or, where it is required, one with no field set |
| A repeated field | a list, each element read as a field of its type |
| `ledare.Ratio`, a map, any other scalar | no reading: the message has no such attribute |

`p()` reads the whole message when it is called, so a value of a field that the
table reads, but that doesn't read, fails the script there, whether the script
reads its field or not: an enum's number that names no value, which an open enum
holds, as a test may set one to see a layout refuse it. A field of a kind that
has no reading is left out of the message, and fails nothing.

A field named as a word that Starlark's lexer keeps for itself can't be read by
its name after a dot: `p().load` doesn't parse, nor does Buildifier read it.
`getattr(p(), "load")` reads it. Those words are the language's keywords, `and`,
`break`, `continue`, `def`, `elif`, `else`, `for`, `if`, `in`, `lambda`, `load`,
`not`, `or`, `pass` and `return`, and the words that it reserves, `as`,
`assert`, `async`, `await`, `class`, `del`, `except`, `finally`, `from`,
`global`, `import`, `is`, `nonlocal`, `raise`, `try`, `while`, `with` and
`yield`.

**`value_in(quantity, unit)`** is a quantity of `p()` in a unit, a float:
`value_in(p().reference_current, "uA")`. It refuses a unit of another dimension.

**`child(field)`** is the child that the block's BUILD names for that field: its
built circuit. Its `ports` attribute lists its module's ports in their flat
order, each with `name`; `direction`, `"input"`, `"output"` or `"inout"`;
`role`, `"signal"`, `"supply"`, `"ground"`, `"bias"` or `"clock"`; `edge`, None
or `"top"`, `"bottom"`, `"left"` or `"right"`; `complement`, None or a port's
name; and `group`, None or the port's declared port group name. Its
`port_group(name)` method returns the same port records for the child's declared
port group `name`, in declaration order, refusing an absent group and listing
the available groups. So a parent can read a child's interface without
classifying ports by exclusion:

```python
array = child("dac")
plates = [member.name for member in array.port_group("bottom_plates")]
```

Nothing else: no PDK, no file, no clock, no environment, no `print` and no
`load`. A script that must differ between PDKs reads a parameter, as each PDK
has its own parameters. Starlark's own functions are there: `len`, `range`,
`enumerate`, `zip`, `sorted`, `dict`, `fail`, and the others that its
specification names. Format strings with `%` and `+`: f-strings are off. `/`
divides two ints to a float, `3 / 2` to 1.5, and `//` to their floor, 1.
`//:format` leaves `/` as it is, as buildifier's fix of its integer-division
warning would write `//` and change what the script means, but its check warns
of a `/` between ints: write `float(a) / b` for a true division, or `a // b` for
a floor.

## References

An argument that names something of the circuit takes a reference, which says
what kind of thing the name is of:

| Reference | What it names |
| -- | -- |
| `net("tail")` | A net of the module |
| `pin("M1.d")` | A device's terminal, or a pin of an instance |
| `part("M1")` | A device or an instance |
| `port("inp")` | A port of the module |

A name that a call declares stays a string: a port's in `inp("a")`, a part's in
`nmos("M1", ...)`, an open net's in `no_connect("spare")`. So does a value, as a
class or a direction. A string where a reference belongs, or a reference of
another kind, is refused with what to write. A reference declares nothing, so it
may stand before what it names.

A reference is a value of the script's: `net("b" + bit)` names a net by a
computed name, and `.name` is the name, a str. Two are equal, and one key of a
dict, where their kinds and names are, so `net("M1.d")` and `pin("M1.d")` are
two. To compare one with a string by `==`, `!=`, `in` or `not in` is an error,
as the two are never equal: compare it with a reference, or its `.name`.

## The words

What the host gives is written with its brackets, and a bare name is one that
the script binds. Each declaration is a call at the top level, in a `for` or an
`if` there, or in a function that the script defines and calls. A port's, an
intent's, a symbol's and a pin's words give values, which state nothing until
`ports`, `intents`, `symbol` or `drawn` takes them, and `dummy_switch_size` a
size, which a MOSFET's `size` takes. The table's words, what each takes and its
defaults, are the vocabulary of a schematic, the crate `schematic_words`
(ledare/schematic/words/), which the host reads, and the finish too for the
group properties' words.

| Word | By position | By keyword |
| -- | -- | -- |
| `ports` | a list of ports or port groups, once |  |
| `port_group` | the group's name, a list of ports |  |
| `inp`, `out`, `inout`, `supply`, `ground`, `bias` | the port's name | `no_connect = False` |
| `clock` | the port's name | `complement = None`, `no_connect = False` |
| `symbol` | a symbol (`box`, `triangle`, `trapezoid` or `drawn`), once at most |  |
| `box`, `triangle`, `trapezoid` |  | `left = None`, `right = None`, `top = None`, `bottom = None`, `size = None`, `names = None`, `label = None`, `art = None` |
| `drawn` |  | `box`, `pins`, `art` |
| `net`, `pin`, `part`, `port` | a name ([References](#references)) |  |
| `symbol_pin` | `(x, y)`, direction (`"left"`, `"right"`, `"up"` or `"down"`) |  |
| `nmos`, `pmos` | the part's name, its class | `d`, `g`, `s`, `b`; `w`, `l`, `fingers = 1`, `multiplier = 1`, or `size`, `copies = 1` |
| `resistor` | the part's name, its class | `a`, `b`, `body`; `l`, `w = None`, `multiplier = 1` |
| `capacitor` | the part's name, its class | `a`, `b`; `w`, `l`, `multiplier = 1` |
| `diode` | the part's name, its class | `a`, `c`; `w`, `l` |
| `instance` | the part's name, a child | each of the child's ports |
| `no_connect` | a net's name, optional |  |
| `intents` | a list of intents, once at most |  |
| `precise_match`, `moderate_match`, `minimal_match` | a list of parts | `electrical = None`, `without = []` |
| `unit_devices`, `common_centroid` and each other group property | a list of parts |  |
| `symmetric`, `mirrored`, `differential_pair` | two parts |  |
| `parasitic_symmetry` |  | `nets = []`, `capacitance = True`, `resistance = True`, `exclude_capacitances = []` |
| `sensitive`, `aggressor`, `speed_critical`, `resistance_critical` | a net |  |
| `aging_critical` | a MOSFET, a part |  |
| `forward_biased` | a MOSFET's drain or source, a pin | `why` |
| `dummy_switch` | the dummy, a part | `switch`, `node`, `ratio` |
| `dummy_switch_size` | a switch's `ledare.MosfetSize`, a ratio |  |

- **Ports** are one list, the module's interface in the order of its SPICE pins:
  `inp` an input signal, `out` an output signal, `inout` an inout signal,
  `supply` and `ground` inout supplies, `bias` an input bias and `clock` an
  input clock, as `ledare.schematic.schematic`'s helpers. Related ports may be
  wrapped in place with `port_group(name, ports)`, expanding into the same flat
  SPICE pin order while recording `Port.group` on each member:

  ```python
  ports([
      out("top"),
      port_group("bottom_plates", [inp("b" + bit) for bit in bits] + [inp("bd")]),
      ground("vss", no_connect = True),
  ])
  ```

  A group must be non-empty (a one-member group is valid; a script omits a group
  that has no members at a variant), cannot contain another `port_group`, and
  has a unique identifier within the module in a namespace separate from nets.
  Each port and port-group value is tracked by identity: reusing the same value
  twice, passing two groups with the same name, or constructing a `port_group`
  and leaving it out of `ports([...])` is refused.

- **A block symbol** is stated with `symbol(...)`, once at most, using the same
  words as a `.schi` file
  ([schematic_format.md, Block symbols](schematic_format.md#block-symbols);
  [schematic_symbols.md](schematic_symbols.md)): `box`, `triangle`, `trapezoid`,
  or `drawn` with `symbol_pin`. An outline's side lists (`left`, `right`, `top`,
  `bottom`) are lists of ports, with `None` for a spacing slot, and may be
  computed in Starlark from `p()` or `child(...).ports`; `size` is an optional
  `(w, h)` integer tuple, `names` an optional dict from port to display name
  (`""` hides a pin label), `label` an optional interior label, and `art`
  optional SVG subset artwork.
  `drawn(box = ((x1, y1), (x2, y2)), pins = {...}, art = "...")` takes all three
  by keyword, with tuple corners and each port's pin a
  `symbol_pin((x, y), direction)` whose coordinate is an integer tuple. When
  `symbol(...)` is omitted, Ledare builds the default `box` from the declared
  ports. The symbol is validated against the declared ports when the script runs
  and written to its own file beside the declarations, never in `Declarations`,
  `Package`, or `NetImages` and never as an input to the finish. Editing
  `symbol(...)` still reruns the front end, the finish (which reads the script
  text for diagnostics), and the block's generator file (which embeds the script
  text, so the Python that builds the schematic from it reruns), while
  `circuit.binpb` and `net_images.binpb` stay byte-identical so downstream
  actions that depend only on the circuit or net images keep their cache
  entries.

- **A device** is its kind's word, the part's name and its class, the PDK's by
  the name that its descriptor gives it (`"core"`, `"thick_oxide"`,
  `"poly_high"`, `"mim"`), always written: it chooses an oxide and a voltage
  rating, so no class is a default. Schematics can place, and pre-layout benches
  can simulate, any MOSFET class that the PDK's descriptor defines, including
  `"thick_oxide"`. Layout rows draw `"core"` (thin-oxide) transistors on every
  PDK and gf180mcuD's `"thick_oxide"` (6 V) ones, classes mixed by rows within a
  frame, each row of one class, or in frames side by side; sky130A's
  `"thick_oxide"` is refused ([layout.md, Rows](layout.md#rows);
  [layout_coverage.md, Isolation](layout_coverage.md#isolation)). Then its pins'
  nets and its size, by keyword. `w` and `l` are ints of nm, as `p()` reads a
  length. A MOSFET's `w` is its total width, which the PDK splits into its
  fingers; `size = p().header` gives a `ledare.MosfetSize` in place of the four,
  and `copies = n` beside it is that many of it in parallel: the part's
  multiplier is the size's times `n`, and the rest is the size's, so a mirror's
  output `tail_ratio` times its reference is
  `size = p().bias, copies = p().tail_ratio`. `copies` is a positive count, and
  stands beside `size` alone: where a part takes its sizes by keyword,
  `multiplier` says it. A resistor's `w = None` is its class's own. A size used
  twice is a dict, `**unit`.

- **An instance** places `child("dac")` with each of its ports on a net.

- **Intents** are one list too, `intents([...])`, as a drawing's `intents=` is,
  in the author's order of the declarations, which means nothing to the circuit:
  the finished module holds them canonical, merged and sorted. A script that
  states none doesn't call it. Each declaration of ledare/schematic/intents.py
  is a word, its class's name in snake case, which takes what the class takes
  ([intents.md](intents.md)): `Symmetric(("M1", "M2"))` is
  `symmetric(part("M1"), part("M2"))`, and a helper, `precise_match`, is its own
  name. A group property alone is the word of its class over the members, as
  `common_centroid([part("C0"), part("C1")])`, `no_mim_above(...)` or
  `wiring_drop_match(...)`, one for each of the eighteen geometric and two
  electrical properties, and combines with a preset on the same members as
  `netlist.add_intents` combines them. A preset's `without` names the geometric
  properties that it leaves out by the same words, `"end_dummies"`, and its
  `electrical` the electrical ones in place of the preset's,
  `["wiring_drop_match"]`, or `[]` for none.

- **A dummy switch's `ratio`** is exact: an int, `ratio = 1`, or a pair of ints,
  its numerator and its denominator, `ratio = (1, 2)`, as `Fraction(1, 2)`; a
  float is refused, as Python refuses one.

- **A dummy switch's size** is `dummy_switch_size(size, ratio)` at its `size`,
  from its switch's, a `ledare.MosfetSize` of `p()`, and the ratio that its
  `dummy_switch` states, written alike: at the switch's length and multiplier,
  `ratio` times its fingers, each as wide as the switch's, where that is a whole
  number, so that the two share their diffusion at one width, and else as many
  fingers, each `ratio` as wide. It refuses a ratio that isn't positive and
  fingers that would be no whole number of nm wide, and takes no `copies` beside
  it. Half as wide as its switch:

  ```python
  nmos("MS", "core", d = net("x"), g = net("clk"), s = net("y"), b = net("vss"), size = p().switch)
  nmos("MD", "core", d = net("x"), g = net("clkb"), s = net("x"), b = net("vss"), size = dummy_switch_size(p().switch, (1, 2)))
  ```

  Validation holds the dummy's width to the ratio, which counts the multiplier
  on both.

- **`fail(message)`** stops the script with an error at its call, where Python
  would raise `ValueError`.

What a word takes by keyword it takes by keyword alone, so a pin without its
keyword is an error. The capacitor array:

```python
"""The binary-weighted capacitor array of a SAR ADC's DAC: bit k is 2^k unit
capacitors, and a dummy LSB of one unit ends the array."""

bits = ["%d" % k for k in range(p().bits)]
unit = dict(w = p().unit_width, l = p().unit_length)

ports(
    [out("top")] +
    [inp("b" + bit) for bit in bits] +
    [inp("bd"), ground("vss", no_connect = True)],
)

for k, bit in enumerate(bits):
    capacitor("C" + bit, "mim", a = net("top"), b = net("b" + bit), multiplier = 1 << k, **unit)
capacitor("CD", "mim", a = net("top"), b = net("bd"), **unit)

intents([
    # Precise: the units' ratios set the DAC's linearity, and the layout
    # places them as a common centroid.
    precise_match([part("C" + bit) for bit in bits] + [part("CD")]),
])
```

The list is built as any list is, and a comprehension or a function of the
script's can make its intents, as `[symmetric(a, b) for a, b in pairs]`. Each
intent stands at its own word's call, where its errors point. A port, an intent,
a symbol or a pin that no `ports`, `intents`, `symbol` or `drawn` takes is an
error at its word's call, so a value that a script forgets to give fails rather
than vanishes.

## Nets

A net exists by being named, `net("tail")`: what a bench, a spec, a stick
diagram and an intent call it.

- **A net that is no port is on two pins at least, and a port's net on one.** A
  mistyped name is otherwise a second net. The error names the part and its pin,
  and the module's nearest net.
- **A pin left open is `no_connect()` in its net's place,**
  `outn = no_connect()`, on a net of its own, named as a drawing names an
  unlabelled net, by its part and pin (`XC.outn`), or by its argument
  (`no_connect("spare")`). None isn't a pin: it is what a missed `dict.get`
  gives.
- **A port that nothing in the module connects** says so:
  `ground("vss", no_connect = True)`. That requires zero schematic pins on the
  port (refusing any pin on it); every declared port still requires a pin in the
  layout, such as a substrate tap's rail or an edge-to-edge column for a net
  that a parent joins across the cell
  ([stick_format.md, Columns](stick_format.md#columns)).
- **No two nets, and no two parts, differ only in case,** as `en` and `eN` do:
  SPICE reads them as one. The error stands at the later spelling, a port's word
  or the first pin on the net, and names the earlier one.
- **No net's first name, all of it before its first `.`, is `x` or `X` and a
  number without a leading zero,** as `x2`'s and `X1.outn`'s are (`x2a`, `x01`
  and `xx1` pass): the extraction names its devices `X0`, `X1`, ..., and ngspice
  would read the extracted nodes of a net `x2`, `x2.t0`, ..., as nodes inside
  the device `X2`. The error stands at a port's word or the first pin on the
  net. A part named `X1` leaves a pin open with `no_connect("spare")`.
- **A net's name with a dot is a pin's:** a part, `.` and a pin of it that is on
  the net and is the first of the net's pins in alphabetical order, as a drawing
  names an unlabelled net (`d = net("M1.d")` of M1's drain and M3's source
  together). A dotted name of another pin, or of no pin on the net (`a.b`) is
  refused at the first pin on the net, and one of two dots (`a.b.c`) at its
  reference. An intent names a net by that one name: another pin on it is
  refused with the name to write, "`sensitive` names `M3.s`, which is on the net
  `M1.d`; write `M1.d`".

A gate left open still fails the floating gates' check.

## Errors and bounds

An error stands at the call that made it, rendered with the script's path, line
and column, the line and carets under the call, and each call of the script's
own functions that made it, the innermost first, as `called here`:

```text
blocks/x/x.schi.star:9:5: the net `tpo` is on one pin, `b` of `C3`, and a net that is no port is on two pins at least; the nearest of the module's nets is `top`. A pin left open is `no_connect()`.
    capacitor("C3", "mim", a = net("top"), b = net("tpo"), w = 5000, l = 5000)
    ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
blocks/x/x.schi.star:14:1: called here
bit(3)
^^^^^^
```

The host checks each call's arguments where it is made, `ports` once, `intents`
and `symbol` once at most, a name stated twice, an intent that `intents` holds
twice, a keyword that the word doesn't take, a pin left out, a child that the
BUILD doesn't name; and after the run each port, intent, symbol and pin that no
`ports`, `intents`, `symbol` or `drawn` took, the nets' rule, the names that the
intents give, and the block's symbol against its declared ports. The finish then
makes each part from the PDK's class, with its checks of the size and the grid,
and expands each preset; their errors stand at the declaration's place too.
Validation reads the module whole, so its errors, as a floating gate, stand at
no place: `blocks/cdac/cdac.schi.star:` and the problems. Starlark's own errors
keep their words.

Every declared variant on each PDK evaluates the script in the build, and the
action fails, naming the block's `name_<pdk>_schematic_circuit` target, with the
errors on its output. A script is typed as it runs, so a branch that no variant
takes is unchecked.

The host bounds a script's work, so that a script that never ends fails:

- its calls nest 49 deep at most;
- it takes 1,000,000 steps at most, a step being a call or a turn of a loop, a
  comprehension's too. A block's schematic takes a few hundred, and an array of
  1,024 unit devices, a call each, a few thousand.

A comparison by `==`, `!=`, `in` or `not in` counts as a call in both.

## Formatting

In a Ledare checkout (or a project configured with `ledare_format` from
`@ledare//ledare/format:defs.bzl`), `bazel run //:format` formats a `.schi.star`
file with Buildifier, as every `.star` file and as a `.bzl` file, and
`bazel run //:format.check` holds it to that form and to Buildifier's lint at
every warning. Buildifier keeps a call on one line as it is, at any length, and
puts each argument of a call that spans lines on its own line, `key = value`.
Its lint asks for the docstring, one on a function of several statements, a dict
literal's keys in order (which `//:format` sorts), and no variable bound twice
at the top level.

## Rendering the symbol

For any `.schi.star` block or variant, the manual render target writes its
symbol as deterministic SVG and PNG files (with no schematic drawing, since a
script states no internal picture):

```text
bazel build //blocks/<block>:<block>_<pdk>_schematic_render
```

This writes `<name>_<pdk>_symbol.svg` and `<name>_<pdk>_symbol.png` under
`bazel-bin/`. A script has no interactive view, which shows a drawing: its
`<block>_<pdk>_schematic_view` fails analysis, saying so
([schematic_format.md, The interactive view](schematic_format.md#the-interactive-view)).

## The Python that builds its schematic

The tests and tools that build a block's schematic are Python, which read its
generator. The build writes no Python of the block: its target writes a
generator file, `cdac_generator.binpb`, of the script's text, its parameters
message and defining `.proto` file, and its children's generators, which every
program of Ledare's that builds the schematic is given by its path, and which a
test or a tool reads through the block's description,
`//blocks/cdac:cdac_description`:

```python
from ledare import block

cdac = block.load("//blocks/cdac").generator
```

as a drawn block's generator is read
([writing_a_block.md, BUILD](writing_a_block.md#build)). Building a block with
it runs the host's program and the finish's, from the runfiles, as the build's
actions run them, and its block describes its intents as a drawing's does, each
with its source, `(from precise_match)`. Two blocks of one package that name one
script, of one `parameters_message` and the same `children`, give one generator,
and so do a block and its variants. The block's `name_generated_module_test`
holds the circuit that the generator builds from the block's parameters to the
one that its actions wrote, byte for byte, on each PDK.

A name that a test, a tool or a bench needs from the schematic, as a capacitor
array's bottom plates, is read from the circuit, its ports or devices, not
stated again beside the script. A block (`Block`, built by its generator such as
`voltage_divider(p, pdk)`) holds its circuit in `Block.module`, with the ports
in their order (`module.ports`), the devices sorted by name
(`module.netlist.devices`) and the nets sorted (`module.netlist.nets`), and a
child's block through `Block.instance("XP")`. A bench reads them from the block
under test, `self.dut.pins`, which it gives a measurement as an argument, a
tuple, as the reader's `self` reads nothing of the bench. A parent whose ports
follow from such names is a script, which reads them from `child("dac").ports`,
as blocks/dac_comparator's does.

## Changing a script without changing its circuit

A change meant to leave the circuit as it is, as a script rewritten to read
better, is checked by the circuit's bytes:

1. Before changing anything, build every target's
   `name_<pdk>_schematic_circuit`, the block's and its variants'
   (`bazel query 'filter("_schematic_circuit$", //blocks/<block>:*)'`), and
   those of each parent that places it, whose module holds the block's, and keep
   a copy of each `*_schematic_circuit.binpb` in `bazel-bin` and of the nets'
   images beside it, `*_net_images.binpb`, which the same target writes and
   which the layout's checks read. A block without symmetric or mirrored pairs
   has empty images, a file of no bytes, as every net is its own image.
2. Change the script. A module's devices are sorted by name, so the order of the
   parts' calls doesn't change the circuit, but each part's name, class, pins'
   nets and size do.
3. Build the same targets again and compare each file with its copy, byte for
   byte (`cmp`): the module's name ends in its content's hash, so equal bytes
   are the same circuit, and the layouts, goldens and simulations that follow
   from it are unchanged. Where a bench changes too, as to read a name from its
   block under test, its simulations' requests stay the same bytes: compare the
   request and result files of the block's `*_simulations` targets, built before
   and after with `--remote_download_all`, which only then are all on disk. A
   bench that gives a measurement a new argument, as the names that it reads
   from its block, changes its plan files' `identity`, which hashes the first
   round's calls, their arguments among them, and its compile inputs
   (`Preparation.identity`, ledare/spec/runner/rounds.rs), and that is expected:
   the requests' bytes are what must stay.

## Starlark is not Python

Python fails to parse in a script where it uses what Starlark lacks: `**`
(`1 << k` is a power of two, and Starlark has no `pow`), `*` in a list or a
tuple (`[a] + [b for b in bs]`), a generator expression (a list comprehension),
an f-string (`%`), `while`, a class, `import`, and `raise` (`fail(...)`).

## Trying a piece of a script

To try a piece of a script outside its block's build, run the host as the
block's declarations action does:
`bazel aquery 'mnemonic(LedareScriptDeclarations, //blocks/<block>:<block>_<pdk>_schematic_circuit)'`
prints the action's command line, which takes a script in `scratch/` in place of
the block's.
