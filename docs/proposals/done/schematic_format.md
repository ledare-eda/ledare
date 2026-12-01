<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: drawn schematics as data, `<block>.schi`

Status: built, steps 1 to 8; every drawn block's schematic is a `.schi` file.

1. The rename, `ledare/frontend` to `ledare/file_format`.
2. What is shared: the formulas' crate, which Stick's front end uses (2a); a
   drawing in a file, which the bench format uses (2b); the words of a
   schematic, `schematic_words` (ledare/schematic/words/), which the scripts'
   host and the finish read (2c); and `copies` and `dummy_switch_size` in it and
   in scripts (2d).
3. The front end's crate, `schematic_format` (ledare/schematic/format/), which
   reads a file, types its formulas and paths and formats it, `schi_fmt` (3a),
   writes a variant's declarations, `schi_declarations`, which a fixture in
   ledare/tests holds to a `@schematic`'s circuit, the same bytes (3b), and
   reads `copies` and `dummy_switch_size` (3c)
   ([Step 3 in detail](#step-3-in-detail)).
4. The build of a `.schi` file, its formatter's hookup, a fixture package, the
   guide, [schematic_format.md](../../schematic_format.md), and the decisions.
5. The twelve ports without conditions: the inverter, the current mirror, the
   preamplifier, the buck stage, the RC low-pass, the folded cascode, the Miller
   OTA, the buffer, the mirror bank, the StrongARM, the resistor preamplifier
   and the OTA, the mirror bank's Python bench and spec reading its outputs'
   nets and weights from its circuit, and the OTA's two blocks sharing one file;
   the RC low-pass was the trial of the guide, ported from it and the first two
   files in one round.
6. `when` on parts, intents and sheets, a drawing in sheets, and an optional
   message's test and the path through one where a `when` says that it is set
   ([Step 6 in detail](#step-6-in-detail)).
7. The double tail, its dummy switches' parts, intents and sheet each with
   `when = dummies`.
8. The guides teach a drawn schematic as a `.schi` file alone, the decisions'
   entry of a drawing as a function of the parameters folded into that of
   `when`, the guide's gaps that the ports found filled, and `ledare_block`'s
   `srcs` defaulting to none.

Steps 3 and 6 are detailed below as they were built; the others are outlined,
each with what it was done by.

## Why

- **Thirteen blocks draw their schematic in Python,** `@schematic`: the buck
  stage, the buffer, the current mirror, the double-tail comparator, the folded
  cascode, the inverter, the Miller OTA, the mirror bank, the OTA, the
  preamplifier, the RC low-pass, the resistor preamplifier and the StrongARM.
  The other five are scripts
  ([procedural_schematics.md](procedural_schematics.md)).
- **That Python does little.** Each file is a drawing, a list of ports, a list
  of intents and a function that returns a dict from each element's name to its
  part. Beyond that, counted over the thirteen files: six multiply a size's
  multiplier by a ratio; three define a helper function for that, and one of
  them loops over a table; three raise `ValueError` on parameters that the
  circuit can't be built for; two read whether an optional field is set; three
  compute their intents from the parameters; one chooses its drawing by the
  parameters. None reads anything of the PDK but to make a part.
- **It is Python that the framework imports,** as a generator in code was:
  eleven of Ledare's programs take `--generator=module:function` and run the
  block's code in their process, and its purity is a lint's word
  (procedural_schematics.md, "Why").
- **A block's other parts are data already, or becoming so:** a bench and a
  spec, `.bench` and `.spec` ([bench_format.md](../../bench_format.md)); a
  layout, `.stk` ([stick_format.md](../../stick_format.md)); a schematic in
  code, `.star`. The drawn schematic is what still puts a block's Python between
  its parameters and its circuit in those thirteen blocks.
- **Most of what this needs exists:**
  - A bench's fixture is already a drawing with each element's kind and value
    beside it, in a file of Python's syntax that a Rust crate reads, and the
    runner builds its circuit in Rust with the drawing's parser linked in
    (`ledare/spec/format`, `ledare/spec/runner/testbench.rs`;
    [bench_format.md, Fixtures](../../bench_format.md#fixtures)).
  - A script's build is data in and data out: a host writes `Declarations`, the
    ports, parts and intents as stated, and the finish makes the circuit from
    them. `ledare_block(schematic = ...)`, `parameters_type`, the children's
    circuits and the Python module that the build writes for the Python that
    still imports a generator are all built.
  - The user's decision 16 of procedural_schematics.md already says that a
    schematic of data joins that finish
    ([The user's decisions](procedural_schematics.md#the-users-decisions)).

## The aim

A drawn schematic is a file, `<block>.schi`, a schematic with its intents: the
block's ports, its drawing, the part that each drawn element is, and its
intents. A front end in Rust reads it, types it, evaluates it for one variant of
the block and writes `Declarations`, which the scripts' finish makes the circuit
from. No Python of the block's runs.

It says what the `@schematic` file says and nothing more: a ported block's
circuit is the same bytes.

The ASCII drawing stays, as the file's `drawing`. The format that is to replace
ASCII drawings, with geometry and for a GUI editor, replaces that one field and
what parses it; the ports, the parts, the intents, the formulas, the build and
the finish stay. That format is no part of this proposal.

## Scope

- **The format:** what a `.schi` file states, what it reads and what it refuses.
- **The front end,** a Rust crate with two programs: one writes a variant's
  declarations, one formats a file.
- **What it shares,** moved to where both users can reach it: the words of a
  schematic, with the scripts' host; the formulas, which are Stick's today; and
  what a file does with a drawing, which is the bench format's. The prose rule
  is a crate already, `prose_blocks`, which the front end links.
- **Two words that scripts gain,** so that the two formats stay one vocabulary:
  `copies` and `dummy_switch_size`.
- **The build:** `ledare_block(schematic = "<block>.schi")` and its actions.
- **The thirteen blocks ported,** so that no block states its schematic in
  Python.
- **The guide and the decisions.**

Out of scope:

- The format with geometry, and its editor.
- The benches' testbenches, which Python builds with `testbench`, `draw` and
  `Netlist` until each bench is data.
- `@schematic` itself, which stays in Ledare for its tests and fixtures, as
  `@generator` did (three test files outside `blocks` use it today).
- The finish, which step 7 of procedural_schematics.md made Rust's, and which is
  done: a `.schi` file's declarations go through the finish that a script's do,
  and this proposal changes it only to read its group properties' words from the
  vocabulary (step 2c).

## The format

A file is written in Python's syntax, with none of Python's meaning, as a stick
diagram, a bench and a spec are. It binds its formulas at its top and then calls
`schematic(...)` once:

```
file := formula_binding* schematic(...)
```

The OTA's (`blocks/ota/ota.schi`, which step 5 ported), with the drawing and its
`doc` cut short:

```python
schematic(
    ports = [
        inp("inp"),
        inp("inn"),
        out("out"),
        bias("ibias"),
        supply("vdd"),
        ground("vss"),
    ],
    drawing = r"""
                [vdd]                    [vdd]
                  |                        |
                  s                        s
          *-----gM3b---[vdd]      [vdd]---bM4g---[x]
          ...
""",
    parts = {
        "M1": nmos("core", size = p().input),
        "M2": nmos("core", size = p().input),
        "M3": pmos("core", size = p().load),
        "M4": pmos("core", size = p().load),
        "M5": nmos("core", size = p().bias, copies = p().tail_ratio),
        "M6": nmos("core", size = p().bias),
    },
    intents = [
        mirrored("M1", "M2"),
        mirrored("M3", "M4"),
        parasitic_symmetry(),
        preset_match(["M1", "M2"], level = p().input_matching),
        preset_match(["M3", "M4"], level = p().load_matching),
        minimal_match(["M6", "M5"]),
    ],
    doc = """
        A five-transistor OTA: an NMOS differential pair M1/M2 with a PMOS current-mirror load
        M3/M4, which turns the pair's differential current into a single-ended output.

        The tail M5 mirrors the bias current, which flows into ibias through the diode-connected
        M6, tail_ratio times.
    """,
)
```

There are no loops, no `if` blocks, no functions and no comprehensions. A value
that depends on a parameter is a formula; an entry that exists only in some
variants has a `when`. A block whose parts or ports follow from a parameter, as
an array's bits, is a script.

`ports`, `drawing` and `parts` are always written. `intents` and `requires` are
left out where they would be empty, as a stick diagram leaves out a list.

### Words, keywords and names

Stick's rule
([stick_format.md, Words, keywords and names](../../stick_format.md#words-keywords-and-names)):
a word of the format stands only before `(`, always with its brackets
(`nmos(...)`, `p()`); a keyword stands before `=` inside a call; any other bare
name is a formula that the file binds. A quoted string is a fixed value or a
name from outside the file's formulas: a port, a net, a part, a device class, a
pin.

The words are the scripts' wherever a script has the word, with the same
arguments in the same order
([schematic_scripts.md](../../schematic_scripts.md)), so that who reads both
reads one vocabulary, and both front ends take them from one crate
([The words, shared](#the-words-shared)). What differs is what a drawing and a
file of data are:

- A part's word takes no name, as its key in `parts` is its name, and no pins'
  nets, as the drawing connects them. A drawing leaves no pin open, so it has no
  `no_connect()`.
- `preset_match`, `sheet`, `when`, `require` and `doc` are a `.schi` file's
  alone. A script chooses a preset with an `if`, states a part in one, and
  carries its notes as comments.

### Ports

`ports` is a list, the module's interface in the order of its SPICE pins, of the
scripts' port words: `inp`, `out`, `inout`, `supply`, `ground`, `bias` and
`clock`, each with the port's name, then `edge = None` and `no_connect = False`,
and `complement = None` on `clock`. Every argument is a literal, and a port
takes no `when`: no drawn block's ports follow from its parameters.

### The drawing

`drawing` is one raw string, `r"""..."""`, in the syntax of
`schematic_syntax.md`, which doesn't change. The file holds it as a bench's
fixture holds its own: raw, as the formatter writes it, and one that isn't raw
reads where it holds no `\`
([bench_format.md, Fixtures](../../bench_format.md#fixtures)).

A schematic with parts that only some variants have is drawn on several sheets,
each with the `when` of what it draws:

```python
drawing = [
    sheet(r"""
         [vdd]                  [vdd]
         ...
""", doc = "The circuit."),
    sheet(r"""
          [fn]                   [fp]
         ...
""", when = dummies, doc = "The dummy switches, each with its drain and source on its node."),
],
```

- A variant's drawing is its sheets that exist, in the list's order, with an
  empty line between two, so that nothing of one touches another. One net label
  names one net across sheets, and an element is drawn once across them, as
  today where a Python file joins two strings.
- An error of the drawing stands at its character in the file, in the sheet that
  holds it.
- Sheets come with step 6, for the double tail, the one block that needs a
  `when` on one. The resistor preamplifier, which joins two strings that every
  variant has, is ported before it as one drawing.

### Parts

`parts` is a dict from each drawn element's name to its part, a call of its
kind's word, with the device's class first, the PDK's by the name that its
descriptor gives it, always written, as in a script. A name is a key once: the
reader refuses a second, which Python's dict would drop.

| Word | By position | By keyword |
| -- | -- | -- |
| `nmos`, `pmos` | its class | `w`, `l`, `fingers = 1`, `multiplier = 1`; or `size`, `copies = 1` |
| `resistor` | its class | `l`, `w = None`, `multiplier = 1` |
| `capacitor` | its class | `w`, `l`, `multiplier = 1` |
| `diode` | its class | `w`, `l` |
| `instance` | `child("field")` |  |

- `w` and `l` are formulas of nm, and `fingers`, `multiplier` and `copies`
  formulas of counts. A MOSFET's `w` is its total width, as in a script. A
  resistor's `w = None`, or a formula that is `None` in a variant, is its
  class's own width, which is how the Miller OTA's `rz_width` reads where it is
  unset.
- **`size = p().input`** gives a `ledare.MosfetSize` in place of the four, as
  `nmos_of` takes one. It is a path to a field of that type, not a formula: no
  formula yields a message.
- **`copies = n`,** beside `size` alone, is that many of the size in parallel:
  the part's multiplier is the size's times `n`, and the rest is the size's.
  `size = p().bias, copies = p().tail_ratio` is a mirror's output, `tail_ratio`
  times its reference. It is new, and scripts gain it too
  ([The words, shared](#the-words-shared)); where a part takes its four sizes by
  keyword, `multiplier` says it.
- **`size = dummy_switch_size(p().reset, p().output_dummy_switches)`** gives the
  size of a dummy switch: what `intents.dummy_switch_size` computes, from a path
  to its switch's `ledare.MosfetSize` and its ratio. The ratio is a path to a
  `ledare.Ratio`, or written, an int or a pair of ints, `(1, 2)`, as a script
  writes a dummy switch's. It is refused in a variant, in the Python's words,
  where the ratio isn't positive, where a ratio by its path has a denominator
  that isn't positive, as `units.fraction` refuses one, or where the fingers
  would be no whole number of nm wide; a written ratio whose denominator is 0 is
  refused when the file is read, as a script's is. The word stands only at
  `size`, takes no `copies` beside it, and scripts gain it too.
- **`instance(child("first"))`** places the built circuit of the child that the
  BUILD's `children` names for that field, as a script's `child` is. Its pins
  are the child's ports, which the drawing connects, usually in a pin list.
- The class is a string literal. No file reads the PDK's name: a schematic that
  must differ between PDKs reads a parameter, as a script does.
- Each part's word takes `when` and `doc`.

The dict's order is the author's and has no meaning, so a pair's two parts can
stand together.

### Intents

`intents` is a list, in the order that the module holds them, of the scripts'
intent words with the scripts' arguments: `symmetric`, `mirrored`,
`parasitic_symmetry`, `precise_match`, `moderate_match`, `minimal_match`, each
group property alone, `sensitive`, `aggressor`, `speed_critical`,
`resistance_critical`, `aging_critical`, `forward_biased` and `dummy_switch`
([schematic_scripts.md](../../schematic_scripts.md), the table of words). Their
arguments are literals, but:

- **A dummy switch's `ratio`** is a path to a `ledare.Ratio`,
  `ratio = p().output_dummy_switches`, or written as a script writes it. A ratio
  by its path whose denominator isn't positive is refused in the variant that
  has it, as `units.fraction` refuses it.
- **`preset_match(members, level = formula)`** is the preset that a parameter
  chooses, for a block whose variants ask for different levels, as the OTA's
  `input_matching`. It takes `without` and `electrical`, as the three presets
  do, and the declarations hold the preset that it chose, so the finish learns
  no new word.
  - `level` is a formula of a string type with fixed values, each of them a name
    of `ledare.MatchGroup.Level` in lower case: `"minimal"`, `"moderate"`,
    `"precise"` or `"level_unspecified"`. So a field of that enum fits, and so
    does a literal or a table of them; `level = "precis"`, a `string` field or
    another enum's is refused when the file is typed, without a variant.
  - A variant whose level is `"level_unspecified"` is refused, as the Python
    refuses it today.

Each intent's word takes `when` and `doc`. An intent names parts and nets as the
drawing names them, an unlabelled net too, by its alphabetically first pin
(`"M1.d"`, as the StrongARM's dummy switches name theirs).

### `when`, `require` and prose

- **`when = cond`** on a part, an intent or a sheet means that it exists only
  where `cond` is true, as on a stick diagram's entry
  ([stick_format.md, Entries and conditions](../../stick_format.md#entries-and-conditions)):
  `cond` is a switch, a formula of type `Bool` bound at the top of the file,
  `not` a switch, or those joined by `and`. A formula in an entry that doesn't
  exist in a variant isn't evaluated there.
- **`requires = [require(test, why = "...")]`,** a keyword of `schematic`, says
  what parameters the schematic is for, where the Python raises `ValueError`:
  the front end refuses a variant whose parameters make a test false, with its
  `why` and the values of the parameters that the test reads, and reports every
  one that fails. It is Stick's `require`. A variant evaluates its `require`s
  first, and one that fails any stops there, so that what a `require` guards, a
  `//` by its divisor, fails nothing more.
- **`doc = "..."`** is the bench format's
  ([bench_format.md, Entry documentation](../../bench_format.md#entry-documentation)):
  a file has no comments, as a GUI is to edit the model and print it back. A
  `doc` is optional, the last keyword, one string, with no meaning. `schematic`,
  a sheet, each port, each part and each intent take one. What a Python file
  says in its module's docstring is the `doc` of `schematic`, in paragraphs.
- **Prose is written as the bench format writes it**
  ([bench_format.md, Prose](../../bench_format.md#prose)): a `"""` block wrapped
  at its words where it doesn't fit on its line or holds a paragraph break, and
  a `"..."` string otherwise, the block only where it reads back as its string
  exactly. A `.schi` file's prose is every `doc`, a `require`'s `why` and
  `forward_biased`'s `why`. The last is in the circuit, and its bytes are safe:
  the printer never changes a string's value.

### What a file reads

- **`p()`,** the block's parameters, in formulas, which are Stick's
  ([stick_format.md, Formulas](../../stick_format.md#formulas)): numbers,
  strings, booleans and `None`, a parameter by its path, a formula bound above,
  `x if c else y`, a table over an enum's values, comparisons, `and`, `or`,
  `not`, and `+ - * // %` on integers. A field reads as Stick types it
  ([Typing from the parameters' descriptor](../../stick_format.md#typing-from-the-parameters-descriptor)):
  an int, a bool and a string as themselves, an enum as its value's name in
  lower case, a `ledare.Length` as an int of nm. Formulas are typed once from
  the parameters' descriptor, before any variant is evaluated.
- **A path to a message,** where a position takes one: `size` and
  `dummy_switch_size`'s first argument a `ledare.MosfetSize`, a ratio a
  `ledare.Ratio`.
- **`child("field")`,** in `instance`.
- Nothing else: no `pdk()`, no quantity, no file. Every figure that the thirteen
  schematics read is an exact size or a count.

**A file reads the fields that it names, and no other,** as a stick diagram
does: each formula and path reads its own field of the variant's parameters. It
doesn't read the whole message first, as a script's `p()` does. So an enum's
number that names no value, in a field that the file never reads, fails nothing
here, and the tests that set one to see a layout refuse it keep passing
(`blocks/strongarm/strongarm_layout_test.py`,
`blocks/double_tail/double_tail_authored_layout_test.py`).

The double tail needs two things of the formulas that Stick's don't give today,
as its dummy switches are an optional message, `dummy_switches`:

- `p().dummy_switches != None`, the test of whether an optional message is set,
  a `Bool`. Stick reads `!= None` of an optional length alone, and refuses a
  message at the end of a path.
- `p().dummy_switches.precharge`, a path through an optional message, where the
  message is known to be set, and nowhere else. Stick refuses a further field of
  a message that may be unset.

And one thing of the front end: **an entry's `when` narrows what the entry
reads.** A `when` names switches, so the front end reads each switch's formula
for the tests of `!= None` that hold where the switch does, or fails under
`not`, through `and` and `not`, as the typing reads the left side of an `and`
today. With `dummies = p().dummy_switches != None`, an entry with
`when = dummies` reads `p().dummy_switches.precharge`. Step 6 adds all three
([Steps](#steps)).

### What each block needs

| Block | Beyond ports, a drawing, sizes by `size` and literal intents |
| -- | -- |
| Inverter, current mirror, RC low-pass | Sizes by keyword |
| Buck stage | `forward_biased`, `aging_critical` |
| Preamplifier, folded cascode | `copies` |
| Miller OTA | `copies`, `w = None`, a preset's `without` |
| Buffer | `instance(child(...))` |
| Mirror bank | `copies` with a product, five times over; what its bench and spec read of its table `OUTPUTS` |
| Resistor preamplifier | `copies`, `require`, `//` and `%` on a width and on fingers |
| OTA | `copies`, `preset_match`; two blocks of one package that share one file ([The build](#the-build)) |
| StrongARM | `dummy_switch_size`, a ratio by its path |
| Double tail | `dummy_switch_size`, a ratio by its path; `when` on parts, intents and a sheet; the optional message |

The mirror bank's `OUTPUTS`, each output transistor's net and weight, is the one
name but a generator that anything imports from the thirteen modules: its Python
bench and spec do. It isn't stated again beside the file. A name that a bench
needs of the schematic is read from the circuit
([decisions/schematics.md](../../internal/decisions/schematics.md#scripts),
"Python imports a script's generator from a module that the build writes"): each
of M1 to M4's drain's net, and its multiplier over M0's. Its port reads them so.
If the bench's or the spec's code turns out to hold no block to read them from,
the port stops for a decision rather than stating the table again.

## The same circuit

A ported block's circuit is the bytes that its Python built, in every target on
each PDK. What the front end writes is held to what `@schematic` does
(`ledare/schematic/schematic.py`, `draw` and `Netlist.build`):

- **The module's name** is the file's name without `.schi`, as it is the Python
  function's today in all thirteen, and the finish adds its content's hash.
- **The parts** are written sorted by name, as Python sorts strings, which is
  the order in which `draw` places them. The canonical form sorts a module's
  nets, instances and devices too (`ledare/circuit/canonical.py`), so the order
  guards what an error names first, not the bytes.
- **Each pin's net** is the parser's: a label's name, or for an unlabelled net
  its alphabetically first pin.
- **The ports** and **the intents** are in the file's order, without those whose
  `when` fails.
- **A size** is the integers that the Python gives the PDK's class: `size` as
  `nmos_of` reads a `ledare.MosfetSize`, `copies` as the helpers multiply, and
  `dummy_switch_size` as `intents.dummy_switch_size` computes one.

This is argued from reading the code, not shown by a run. Step 3's fixture shows
it before any block is ported ([Risks](#risks)).

## The front end

A crate, `schematic_format`, in `ledare/schematic/format/`, as `spec_format` is
in `ledare/spec/format/`, with two programs:

- **`schi_declarations`** writes one variant's `Declarations`. Its arguments are
  the scripts' host's (`script_declarations`): the file, the name that its
  places print, the descriptor set of the block's protos and the full name of
  its parameters message, the variant's parameters in binary, each child's
  circuit by its field, and the output. It exits as the host does: 0, 1 with the
  file's errors rendered at their places on standard output, 2 where its inputs
  don't read. So the build's action and the Python module that the build writes
  run either program the same way.
- **`schi_fmt`** writes a file's canonical text, from its shape alone, without
  its block's parameters, as `stick_fmt` and `spec_fmt` do:
  - lines up to 100 characters; a call, list or dict that fits on one line is on
    one, else it is broken after its opening bracket with one element a line and
    a trailing comma; `schematic(...)` and its `ports`, `parts`, `intents` and
    `requires` are always broken;
  - the formulas first, one a line, then a blank line, then `schematic(...)`,
    its keywords in the order `ports`, `drawing`, `parts`, `intents`,
    `requires`, `doc`;
  - a word's keywords in its signature's order, then `when`, then `doc`;
  - `parts` and `intents` in the author's order, a table's keys in alphabetical
    order;
  - a drawing as it is, raw; prose as
    [bench_format.md, Prose](../../bench_format.md#prose) writes it; no other
    string broken.

What `schi_declarations` does, in order:

1. **Reads** the file with Ruff's parser, as Stick's front end and `spec_format`
   do, and holds it to the format's structure: the bindings, then one call of
   `schematic`, each word with its keywords, each part's name once.
2. **Types** every formula and path against the parameters' descriptor, without
   a variant's values. A file that types is typed for every variant.
3. **Evaluates** the `require`s, with the formulas that they read, on the
   variant's parameters, and stops where any fails, reporting each that fails;
   else the switches and the formulas of the entries that exist.
4. **Parses** the variant's drawing with the parser's crate
   (`ledare/schematic/parser`), given each existing part's pins: a MOSFET's `d`,
   `g`, `s` and `b`, a resistor's `a`, `b` and `body`, a capacitor's `a` and
   `b`, a diode's `a` and `c`, and an instance's child's ports.
5. **Checks** the module, each failure at its place:
   - every part that exists is drawn, once, and every drawn element is a part
     that exists;
   - every pin is connected, and none is alone on an unlabelled net;
   - the nets' rule: a net that is no port is on two pins at least, a port on
     one unless it states `no_connect = True`, and such a port on none
     ([decisions/schematics.md](../../internal/decisions/schematics.md#circuits-and-drawings),
     "A manufacturable module's net that is no port is on two pins at least,
     ..."), with the nearest net by name as a hint. A label that is no port and
     on no pin is refused here, as the declarations hold no net but through a
     pin;
   - every part and net that an intent names is one of the module's.
6. **Writes** the declarations ([The same circuit](#the-same-circuit)), each
   part and intent with the place of its entry, so that the finish's errors, as
   a size off the PDK's grid, stand at the entry.

The finish holds the nets' rule and validates the module again, as it does a
script's. The scripts' host has the same checks on its own recorder
(`ledare/schematic/procedural/checks.rs`), which is the model for the wording;
they aren't shared, as a drawn schematic's stand at places in the drawing.

The parse needs a variant where the block has children, as an instance's pins
are its child's ports. So the drawing is parsed in each variant's action, and no
check of a drawing runs without one.

## The words, shared

Both front ends write the same `Declarations`, so they build the same messages:
the device's kind, the intent's `oneof`, a preset, a dummy switch. Everything
after it is one copy: the finish, the PDK's classes, the presets' expansion and
validation. What isn't shared today is the vocabulary. The host's `words.rs`
states each word inline, in code that reads Starlark's values: which port word
gives which direction and role, which device word which kind, pins and sizes,
each intent word's arguments and defaults. The twenty group properties' names
were stated three times, in the host's macro, the Rust finish's `GROUPS` and the
classes of `ledare/schematic/intents.py`, which the circuit parity test's copy
of the Python finish reads its table from, with tests between, until step 2c.

A crate, `schematic_words`, in `ledare/schematic/words/`, holds the vocabulary,
on the declarations' and the circuit's protos alone, with neither Starlark nor
Ruff:

- **The tables:** the port words, each with its direction, its role and whether
  it takes a complement; the device words, each with its kind, its pins and its
  size keywords; the intent words, each with what it takes by position and by
  keyword and its defaults; and the group properties' words, once, each with its
  class's name, the source that the finish gives a group of it, and its
  property.

- **The constructors,** from plain Rust values to the declarations' messages,
  with the checks that don't depend on a file's syntax: a name's and a net's
  form, by the host's rule as `words.rs` has it, a ratio whose denominator is 0,
  a `ledare.MosfetSize` with its `copies` as the four sizes, and
  `dummy_switch_size`.

- **What holds the two front ends to it:**

  - a `match` over the declarations' intents and over the devices' kinds with an
    arm for each and no `_`, which gives each its word, so that a new one in
    `declarations.proto` fails to compile until it has a word
    ([decisions.md](../../internal/decisions.md), "Code that branches on a
    device's kind matches every kind, ...");
  - in each front end, a test that the words that it reads are the tables',
    every one and no other, but those that are its own
    ([Words, keywords and names](#words-keywords-and-names)).

  The `.schi` reader looks a call's word up in the tables. The host can't: the
  `starlark` crate's macro needs each function's name when it compiles, so the
  test is what holds it, as `words_tests.rs` holds its group words today.

The names' rule is the host's, moved as it is, so that step 2c changes nothing
that a script may state. `ledare/circuit/names.rs` has another, validation's,
which takes a name with one final newline, as Python's `$` does; the vocabulary
doesn't use it.

What stays each front end's: reading a word's arguments, Starlark's values as a
script runs or a typed tree with formulas; where an error stands; and the words
that are its own.

**`dummy_switch_size` in Rust is held to the Python's.** Python keeps its own,
which the routing pictures' cases and [intents.md](../../intents.md) use
(`ledare/schematic/intents.py`). A test of the crate's runs both over a corpus
of sizes and ratios, each refusal among them, as the circuit parity test holds
the Rust finish to the Python (`ledare/circuit/parity`).

**The finish reads the vocabulary's group properties.** Step 7 of
procedural_schematics.md was done when step 2c was built, so 2c removed the
finish's `GROUPS`: the finish expands a group, and a preset's `without` and
`electrical`, from `schematic_words::GROUP_WORDS`, each word with its class's
name, the source that it gives a group, and its property, and the twenty are
stated once. The circuit parity test's copy of the Python finish reads
intents.py's classes, as it did, and the parity holds it to the Rust.

## Where the code lives

| What | Where |
| -- | -- |
| The front end, its two programs and its fixtures | `ledare/schematic/format/` (new), crate `schematic_format` |
| The words of a schematic and their constructors | `ledare/schematic/words/` (new), crate `schematic_words` |
| The drawing's parser | `ledare/schematic/parser/`, unchanged, linked as a crate |
| `declarations.proto`, the finish, the build's checks, actions and rule (`script.bzl`), the generated module's writer and the generator's class | `ledare/schematic/procedural/`, where they are |
| How `p()` reads a message, a length in nm, and an error rendered at its place | `ledare/file_format/`, which is `ledare/frontend/` renamed |
| The formulas: their tree, their reading from Ruff's, typing, evaluation and printing | `ledare/file_format/formulas/`, crate `formulas`, moved out of Stick's front end (step 2a) |
| A drawing in a file: its reading from Ruff's string and its printing, the bound of its size, its line endings, and the parser's line and column as a place in the file | `ledare/file_format/drawing/` (new), crate `file_drawing`, moved out of `spec_format` |
| The prose rule: how a `"""` block reads, which strings are wrap-safe, and a block's lines | `ledare/file_format/prose/`, crate `prose_blocks`, which is `ledare/frontend/prose/` moved with its parent |
| The formatter's hookup | `tools/format/`, beside `stick_format.py` and `spec_format.py` |
| Each block's file | `blocks/<block>/<block>.schi` |

- **`ledare/frontend` is renamed `ledare/file_format`,** crate `file_format`
  (the user's decision): "frontend" says nothing of what it is a front end of,
  and it stands beside `ledare/layout/stick/frontend`, which is another thing.
  It holds what Ledare's file formats share. The formats themselves stay in
  their areas.
- **`file_format` itself stays without Ruff's parser,** as its crate promises
  today (`ledare/file_format/lib.rs`): the scripts' host links it, and a script
  is no file of Python's syntax. So what reads Ruff's tree is in crates of its
  own beneath it, `formulas` and `file_drawing`, which the host doesn't link.
  `prose_blocks`, beneath it too, reads no tree of Ruff's.
- **`declarations.proto`, the finish and `script.bzl` stay in `procedural/`,**
  though both kinds of file use them: step 7 of procedural_schematics.md, which
  is done, built the finish there, and this proposal changes none of them but
  the finish's group words (step 2c). Moving them to a package that names
  neither front end is a rename of its own, left for later
  ([Left for later](#left-for-later)).
- **The formulas move out of Stick's crate** rather than the schematic's front
  end depending on Stick's, which the scripts' host was refused: "Ruff's parser
  and a layout's checks in a schematic's program"
  ([decisions/schematics.md](../../internal/decisions/schematics.md#scripts), "A
  script reads its parameters as a stick diagram does, ...", rejected). A
  `.schi` file's program does link Ruff's parser, as the file is Python's
  syntax; it is a layout's checks that it must not link. The formulas were
  `typing.rs`, `schema.rs`, the formulas' part of `evaluate.rs` and the
  expression's types of `document.rs` in `ledare/layout/stick/frontend/`, the
  first three 1,900 lines together, written against Stick's own modules, with
  their reading in `read.rs` and their printing in `print.rs` there, which step
  2a moved. The bench format's expressions are another evaluator, of quantities
  as doubles, and don't serve: a size is an exact integer of nm.
- **The prose rule is a crate already,** `prose_blocks`
  (`ledare/file_format/prose/`), which `spec_format` and Stick's front end link
  since Stick's `why` took the rule
  ([decisions/routing.md](../../internal/decisions/routing.md#stick-diagrams),
  "A long `why` is printed as a wrapped `\"\"\"` block where that is lossless,
  ..."). It moved with its parent in step 1 and kept its crate's name. The
  `.schi` front end is its third user, with a module of its own that lays a
  block out at the format's width and words its refusals, as
  `ledare/spec/format/prose.rs` is the bench format's.

## The build

- **`ledare_block(schematic = "<block>.schi")`,** with `parameters_type`, as a
  script's block states both. The attribute is told apart by the file's
  extension, as the user's decision 11 of procedural_schematics.md leaned.
- **The build's code stays in `ledare/schematic/procedural/script.bzl`** and
  `ledare/ledare.bzl`, and learns the second extension. `.star` is written into
  each of these, which step 4 changes:
  - `schematic_problems` and the generated module's rule in `script.bzl` (its
    `script` attribute's `allow_single_file`, its output's name, its default
    host);
  - the `script` attribute of the block's rule and the default host in
    `ledare.bzl`, and the macro's `schematic.removesuffix(".star")`;
  - the writer, `generated_module.py`, which refuses another suffix.
- **`name_<pdk>_schematic_circuit` is two actions,** as a script's:
  `schi_declarations` in the host's place, then the finish, unchanged. A
  parent's action reads its children's circuits as a script's parent does.
- **The generated module.** The Python that imports a generator, a layout, a
  Python bench and tests, imports the module that the build writes, as of a
  script: `blocks.ota.ota`, holding `ota`. `ScriptGenerator` takes the program
  to run, so it serves both once the writer gives it the file's.
- **Two blocks of one package that share a file.** The OTA's package has two
  `ledare_block`s with one schematic, `ota` and `ota_low_offset`
  (`generator = "ota:ota"` in both). A script's block writes its module as
  `<stem>.py` from a target of the block's own, `name_generated_module`, and two
  blocks naming one file would both declare `ota.py`, which Bazel refuses. No
  script met this. So:
  - the module's target is the file's, `<stem>_schematic_module`, and its
    docstring names the file, where it names the block today;
  - the first `ledare_block` of a package that names the file makes the target,
    and a later one finds it (`native.existing_rule`) and depends on it;
  - the later one's `parameters_type` and `children` are the first's, as the
    module imports one class and its children's generators; where they differ,
    the BUILD file fails to load, saying so. Two blocks that share a file with
    other children is a case for when a block needs it.
- **Formatting.** `//:format` and `//:format.check` run `schi_fmt` on every
  `.schi` file, through `tools/format`, as they run `stick_fmt` on `.stk` files.
  `.gitattributes` gives `*.schi` GitLab's Python highlighting, as it gives
  `*.stk`, and leaves the front end's fixtures out of the formatters
  (`rules-lint-ignored`), as some don't read. The macro makes no test that holds
  a file to its canonical text: `//:format.check` does, as it does a stick
  diagram, where a bench and a spec have a test of their block's besides.
- **No purity test** for a `.schi` file, as for a script: it can state nothing
  but its module.

## Steps

Each is an MR, or several where it says so. A step is done when its own tests
and `bazel test //...` pass, with `bazel test //framework_tests/...` where it
touches Ledare, and the lint and format checks.

1. **The rename:** `ledare/frontend` to `ledare/file_format`, crate
   `file_format`, and with it `ledare/frontend/prose` to
   `ledare/file_format/prose`, whose crate stays `prose_blocks`. The crate's
   users are Stick's front end and the scripts' host, and the prose crate's
   Stick's front end and `spec_format`; a path or the crate's name also stands
   in comments of their code, in the finish's (`finish.rs`), in the decisions
   that [What it changes of the decisions](#what-it-changes-of-the-decisions)
   lists and in procedural_schematics.md. Nothing else changes. Done when
   nothing names an old path or the old crate.

2. **What is shared,** four MRs. The first three change no behaviour.

   2a. **The formulas** into `ledare/file_format/formulas/`, a crate of its own:
   the expression's tree, its reading from Ruff's tree, its typing from a
   descriptor, its evaluation on a message and its printing. Stick's front end
   uses the crate. The boundary is the MR's to settle, as only the files'
   imports and signatures were read for this proposal; what is Stick's alone, as
   the pins' type, may stay with the formulas where pulling it out would change
   them. Done when Stick's golden texts of fixtures, checks and variants are
   unchanged.

   Built: the crate `formulas`, with nothing that Stick does changed. It holds
   the tree (`Node`, `Binding`, `Formula<T>`), the reading of a formula from
   Ruff's tree (`read::node`), the `Schema` and the `Typer`, the `Evaluator` of
   a variant and the printer, with the formula types of every format (`Bool`,
   `Int`, `List<T>`, `T?`) and the `Diagnostic` and `Span` that Stick's front
   end re-exports. What a format words itself, the crate asks of its front end:
   reading asks a `read::Host` for the names that a formula uses, for its string
   literals and for the words of a call or a `:=` that a formula can't be, and
   the `Evaluator` refuses a variant of another block with a `Mismatch` that the
   front end words. The pins (`Pins`, a `repeated ledare.EdgePin` field's
   values) and `pdk()` stay in the formulas, as pulling them out would change
   them: no position of a `.schi` file takes `Pins`, and its reading is to
   refuse `pdk()`. Stick keeps its signatures' string types, its entries' `when`
   and its switches, the walk that evaluates the formulas of the entries that
   exist, and its strings' reading and its names' binding.

   2b. **A drawing in a file** into `ledare/file_format/drawing/`, a crate of
   its own: what `spec_format` does with a fixture's drawing that isn't a
   fixture's own, which is the rule of the raw string, the bound of a drawing's
   cells, its line endings, the mapping of the parser's line and column to a
   place in the file, and how the printer writes it (`read.rs`, `check.rs` and
   `print.rs` there). `spec_format` uses the crate. Done when `spec_format`'s
   tests and golden texts are unchanged. The MR says what moved and what stayed,
   and why.

   2c. **The words** into `ledare/schematic/words/`
   ([The words, shared](#the-words-shared)): the tables, the constructors and
   the `match`, with the host's `words.rs` rewritten on them and its test of the
   words. Done when the host's golden texts of fixtures are unchanged, and every
   script's circuit is the same bytes.

   2d. **`copies` and `dummy_switch_size` in scripts:** the two constructors,
   the host's `nmos` and `pmos` taking `copies` beside `size`, and
   `dummy_switch_size(size, ratio)` at `size`, its ratio an int or a pair of
   ints; the parity test of `dummy_switch_size`; the guide,
   [schematic_scripts.md](../../schematic_scripts.md), whose account of a
   dummy's size by hand goes; and the current DAC's script, which writes four
   sizes by keyword twice to scale a multiplier, on `copies`. Done when the
   current DAC's circuits are the same bytes, and the decisions are edited
   ([What it changes of the decisions](#what-it-changes-of-the-decisions)).

   Built: `MosfetSize::copies` and `COPIES`, beside `SIZE` in a MOSFET's
   `by_size`; `dummy_switch_size(MosfetSize, Ratio)`, the one word of a new
   table, `SIZE_WORDS`; and `Ratio::read`, a `ledare.Ratio` of the parameters,
   refused as `units.fraction` refuses one, where `Ratio::new` is a written
   ratio. Copies are refused where they aren't positive or pass 32 bits, alone
   or times the size's multiplier; a dummy's size in the Python's words, and
   where its fingers pass 32 bits or its width 64, which Python's protobuf
   refuses in its own. Python's `dummy_switch_size` gained the refusal of a
   switch whose fingers aren't positive, which divided by 0, so that the two
   refuse alike. The parity test, `dummy_switch_size_parity_test` beside the
   crate, holds 5,746 cases equal, results and words: twelve widths, seven
   counts of fingers and two multipliers with their lengths, each with sixteen
   ratios written and read and two read alone, whose denominator is 0; and
   seventeen switches of one finger, each with a ratio written and read, whose
   refusals write a finger's width at the boundaries of `:g`'s rounding and from
   terms past 64 bits, which `python_format::true_divide_wide` divides correctly
   rounded, as Python's `float(Fraction)` does. A written ratio over 0 is in no
   case, as the Rust refuses it when it reads it and Python's `Fraction` raises
   `ZeroDivisionError`. The host's `size` takes a `dummy_switch_size(...)`
   value, and refuses `copies` beside it and beside the four keywords. The
   current DAC's circuits and nets' images are the same bytes on both PDKs; it
   has no variant and no parent.

3. **The front end, without conditions:** the crate and its two programs, for
   every word of [The format](#the-format) but `when`, `sheet` and the optional
   message. With it:

   - fixtures of files with their declarations or errors as golden text, as the
     scripts' host and Stick's front end have: every word, every refusal, each
     kind of field;
   - a fixture in `ledare/tests` that states one block as a `.schi` file and as
     a `@schematic`, and holds the two packages byte for byte the same, at two
     sizes and on both PDKs, as `ledare/tests/script_test` holds a script to a
     `@generator`. The block has a MOSFET by `size`, one with `copies` and one
     by keyword, a dummy switch with its intent and its size by
     `dummy_switch_size`, a resistor, a capacitor, a labelled and an unlabelled
     net, a preset and a `preset_match`.

   Done when both pass. If the bytes differ, the proposal stops here for a
   decision ([Risks](#risks)).

   Built in three commits ([Step 3 in detail](#step-3-in-detail)): 3a, the
   reading, the typing and the formatter; 3b, a variant's declarations and the
   fixture in `ledare/tests`; and 3c, `copies` and `dummy_switch_size`, after
   step 2d. The bytes are the same.

4. **The build:** the attribute by its extension, the action, the generated
   module for either kind of file, one module's target for a file that two
   blocks name, the formatter's hookup, and a fixture package in `ledare/tests`
   with a block of a `.schi` file, a variant of it, a parent that places it, and
   two blocks that share a file, as `ledare/tests/script_block_test` is for
   scripts. With it, the guide, `docs/schematic_format.md`, and the edits of the
   decisions
   ([What it changes of the decisions](#what-it-changes-of-the-decisions)), so
   that no block is a `.schi` file before they say so.

   Built: `SCHEMATIC_KINDS` in script.bzl tells the two kinds of file by their
   extension, each with its front end, which `name_<pdk>_schematic_circuit` runs
   before the finish (mnemonic `LedareSchiDeclarations` for a `.schi` file). The
   generated module's target is the file's for either kind,
   `<stem>_schematic_module`, which renames a script's `name_generated_module`
   and changes its docstring, and nothing of its circuit; a later block that
   names the file shares it, its `parameters_type` and `children` held to the
   first's by `shared_module_problems`. The fixture package is
   `ledare/tests/schi_block_test`: `stage`, its variant `stage_long`,
   `second_stage`, which shares `stage.schi`, and `chain`, which places two
   stages. Step 3's fixture builds `alike.schi` through the rule that writes a
   block's module, its `@schematic` renamed `alike_python.py`, as the module is
   `alike.py`.

5. **The ports that need no condition,** an MR each, in rising order of what
   they need, so the OTA isn't first though its bench and spec are data already:
   the inverter; the current mirror; the RC low-pass; the buck stage; the
   preamplifier; the folded cascode; the Miller OTA; the buffer; the mirror
   bank; the resistor preamplifier; the OTA; the StrongARM. Each MR removes the
   block's Python schematic and is done by [Acceptance](#acceptance). The third
   is a trial of the guide, as the current DAC's port was of the scripts': a
   fresh agent ports it from the guide and the first two files, with nothing of
   this proposal, and its MR says how many rounds it took and what the guide
   lacked.

6. **Conditions:** `when` on parts and intents, `sheet`, the two things of an
   optional message in the formulas' crate, and an entry's `when` narrowing in
   the front end, with their fixtures; the guide gains them.

   - The test of an optional message and the path through one widen the formulas
     for Stick too. A diagram that typed before types the same, and two refusals
     narrow: a message at the end of a path, which stays refused but where it is
     an optional one compared with `None`, and a field of a message that may be
     unset, which stays refused where nothing says that it is set. Of Stick's
     reading's golden text, one diagnostic moves, in its words alone: that of
     `p().spare.fingers` in `parameters_that_do_not_read.stk`
     (`ledare/layout/stick/frontend/fixtures_golden.txt`), which says today that
     a formula reads the fields of a required message only.
   - An entry's `when` narrowing is the schematic's front end's, which gives the
     typing what holds; Stick's front end gives it nothing, so a diagram's
     `when` narrows nothing, as today.

   Done when the fixtures pass, Stick's golden texts differ by that one
   diagnostic alone, and [stick_format.md](../../stick_format.md) and the
   decisions say what widened.

   Built in three commits ([Step 6 in detail](#step-6-in-detail)): 6a, a `when`
   and its switches shared, in the formulas crate; 6b, an optional message's
   test and the path through one there, and `Holds`, what a caller says holds;
   and 6c, `when`, sheets and an entry's narrowing in the front end. Stick's
   golden texts differ by that one diagnostic.

7. **The double tail,** the last port.

8. **The Python's end in block code:** the guides teach a drawn schematic as a
   `.schi` file alone, and the decisions' entry of a drawing as a function of
   the parameters goes
   ([What it changes of the decisions](#what-it-changes-of-the-decisions)).

   Built: concepts.md, writing_a_block.md, intents.md, schematic_syntax.md,
   schematic_scripts.md and layout.md teach the file's words, `@schematic` named
   only as Ledare's, for its tests and fixtures; the decisions' entry went into
   that of `when`, and "Schematic intents compose through ..." says that a
   schematic states them as one list. The guide gained what the ports found it
   lacked: good examples in place of a list of the blocks written so, which
   would go stale; a block with no Python of its own leaving `srcs` out, which
   `ledare_block` now defaults to none, rather than stating `srcs = []`; what a
   new file changes, its package alone; and the nets' images beside the circuit
   in the comparison, empty for a block without pairs. schematic_scripts.md's
   comparison says that a bench's new argument changes its plan files'
   `identity`, as expected, while the requests' bytes stay.

Steps 1 to 4 are in order, 2a to 2d in any order but 2d after 2c. Steps 5 and 6
are independent of each other.

## Step 3 in detail

Three commits on one branch. 3a reads a file, types it and formats it; 3b
evaluates it in a variant, parses its drawing, checks its module and writes its
declarations, with the fixture that holds a `.schi` file to its `@schematic`
byte for byte; 3c reads `copies` and `dummy_switch_size`, once step 2d made them
words of the vocabulary
([copies and dummy_switch_size (3c)](#copies-and-dummy_switch_size-3c)).

### The crate (3a)

`ledare/schematic/format/`, the crate `schematic_format` (the target
`//ledare/schematic/format`, as `spec_format` is `//ledare/spec/format`), on
`formulas`, `file_format`, `file_drawing`, `prose_blocks`, `schematic_words`,
buffa's descriptors and Ruff's parser, and on no layout's check and no Starlark:

- `Schema::new(pool, message)`: the block's descriptors and the full name of its
  parameters message, which type a file. A `.schi` file reads no PDK, so its
  formulas' schema has none: the formulas crate gains `Schema::without_pdks` and
  `Evaluator::without_pdk`, which change nothing of Stick's, and the reader
  refuses `pdk()` wherever a formula reads it.
- `read(text, &schema) -> Result<Document, Vec<Diagnostic>>`: the file's
  `Document`, its formulas and its `Schematic`, each part of it with its range,
  or every diagnostic of reading, which are the formulas crate's, rendered as
  Stick's are. A `Document` is a file whose names all resolve and whose formulas
  and paths all type, in every variant.
- `print(&document)` and `format(text)`, the canonical text, `format` of a
  text's shape alone, which `schi_fmt` prints, as `stick_fmt` does:
  `schi_fmt [--name=PATH] < in.schi > out.schi`, exiting 1 with its diagnostics
  on stderr where the shape doesn't read.
- The modules: `document` (the model), `read` (the reader, the formulas'
  `Host`), `paths` (a path to a message), `types` (the positions' formula
  types), `words` (the lookup), `print` and `prose` (the format's width and its
  refusals of prose).

### Words and their arguments (3a)

- **Each call's word is looked up** in the vocabulary's tables, `PORT_WORDS`,
  `DEVICE_WORDS`, `INTENT_WORDS` and `GROUP_WORDS`, or among the format's own,
  `schematic`, `instance`, `child`, `p`, `preset_match` and `require`; what a
  word takes by position and by keyword is its table's. A test holds the words
  that the reader reads to the tables', every one and no other, but its own.
  `when` and `sheet` are refused, as any unknown keyword and word, until step 6.
- **A position takes the words of its kind:** `ports` a port's, `parts` a
  device's or `instance`, `intents` an intent's, a group property's or
  `preset_match`, `requires` `require`; another word there is refused, naming
  what the position takes.
- **The words of reading's refusals are Stick's** for a call's shape (a
  positional argument too many or left out, a keyword written twice, unknown or
  left out, a positional one written as a keyword), and **the host's** for a
  name's form, a size's keywords and a name stated twice, "the part `M1` is
  stated twice, first at line 17". Every argument of a port and an intent is a
  literal, so a name's and an edge's form is checked when the file is read,
  where the host checks them at a call.
- **A `doc` is the last keyword,** as the bench format's reader holds it, and
  neither empty nor blank; `require` takes none, as its `why` says why.
- **A written ratio is an int or a tuple of two ints,** `(1, 2)`, and a pair of
  `exclude_capacitances` a tuple of two strings, `("outp", "vdd")`: one way to
  write each, where a script takes a list too. A denominator of 0 is refused
  when the file is read.
- **`preset_match`'s level is of the type `Level`,** the names of
  `ledare.MatchGroup.Level` in lower case, which a test holds to the enum.
- **An identifier is refused where it reads as another,** in both of reading's
  modes, as the bench format refuses one: Ruff reads an identifier as Python
  does, normalized (NFKC), so `ﬁx` would print as `fix`, and `ｉｆ` as `if`, one
  of Python's own words, which reads as no name. A binding's, a name's, a
  word's, a keyword's and a field's are each refused where they are written.
- **A name stated twice is refused whether or not either entry reads,** a port's
  and a part's alike.

### Paths (3a)

A path to a message, `size = p().input` or a ratio's `p().dummies`, is no
formula: `paths.rs` types it against the descriptors, once, as a formula is
typed against its schema. Each field but the last is a message's that is always
set (`LEGACY_REQUIRED`), as a formula reads the fields of one alone, and the
last is a field of the position's message, `ledare.MosfetSize` or
`ledare.Ratio`, always set too: a path to one that may be unset is refused, as
every drawn block's sizes and ratios are required. Step 6 widens this to a path
through an optional message where its `when` says that it is set.

### The canonical text (3a)

As [The front end](#the-front-end) gives it, and:

- **A literal keyword whose value is its table's default is left out,** as it
  says nothing, as Stick leaves a `None` reference out and the bench format a
  `typical = False`: a port's `edge = None`, `complement = None` and
  `no_connect = False`, a preset's `electrical = None` and `without = []`,
  `parasitic_symmetry`'s `nets = []`, `capacitance = True`, `resistance = True`
  and `exclude_capacitances = []`. A keyword whose value is a formula keeps it
  as written, `fingers = 1` and a resistor's `w = None` too, as Stick keeps a
  formula keyword's `None`. The defaults are the vocabulary's tables'
  (`Keyword::default`), which the reader fills an omitted keyword with and the
  printer compares a value with, neither stating one of its own; a test holds
  both to the tables, keyword by keyword.
- A drawing that holds `"""` is written `r'''...'''`, as `file_drawing` prints
  it.
- **The formatter reads its output back,** as the bench format's does, and
  leaves a file as it is, with a diagnostic, where its canonical text doesn't
  read, or reads to another document but for its ranges: a fault of the
  printer's, which no file meets.

The fixtures (`fixtures/*.schi`, `fixtures_golden.txt`) hold what each file
reads to: a file that reads prints back to itself, or the golden text holds its
canonical text, which the formatter prints too and which reads back to it; a
file that doesn't has each diagnostic at its place. `every_word.schi` states
every word, and `schi_fmt_test` runs the program on it, on an untidy file and on
one that doesn't read.

### The declarations (3b)

`Inputs::new(name, text, parameters, children)` and
`declare(&inputs) -> Result<Declarations, Vec<Diagnostic>>`, as the host's: the
file's schema is its parameters' own descriptors and message, and a child is its
top module's ports. `declare` stops where a file doesn't read or type; else
where a `require` fails, reporting every one that fails with any error of a
formula that one reads; else it evaluates the rest of the variant, parses the
drawing and checks the module, and reports the failures of all three together,
in the order of the text; else it writes the declarations, refusing what the
vocabulary's constructors refuse, a count beyond 32 bits, at its entry.

- **The variant** (`variant.rs`): first every `require`, in an evaluator of its
  own on `Evaluator::without_pdk`, so that its failures are the `require`s' and
  those of the formulas that they read; where none fails, every formula bound at
  the top and the formulas of every entry that exists, on a second, whose words
  a failure keeps. A variant that fails a `require` reports neither the other
  formulas' failures nor the drawing's nor the module's, which are what the
  `require`s exist to prevent: the resistor preamplifier's `tail_ratio = 0` is
  refused by its `require` alone, not by a `//` by zero at both replica formulas
  and a `copies` of 0 at M0 too. A size by its path reads its four fields as
  formulas, `p().input.w` and the others at the path's place, so that a length
  that holds no whole number of nm fails in the formulas' words; a ratio by its
  path is read as `units.fraction` reads it, and refused in its words where its
  denominator isn't positive: "`p().dummies`: a ratio's denominator is positive,
  got 1/0". A `preset_match` whose level is `"level_unspecified"` is refused at
  the level.
- **The module** (`module.rs`): the drawing parsed by `file_drawing` with each
  part's pins, an instance's its child's ports; a child that the BUILD doesn't
  name refused at its field in the host's words. Then the checks, each at its
  place: a part not drawn at its entry, and a drawn element of no part, a pin
  not connected and a pin alone on an unlabelled net at the element's name in
  the drawing, in the bench format's words; a net that is no port on one pin, at
  its pin's element, and a port on no pin or `no_connect = True` with a pin, at
  its call, in the host's, with the nearest net as a hint; a label that is no
  port and on no pin at its first label in the drawing, which the parser doesn't
  place and the module checks find by its text; and a part or net that an intent
  names and the module lacks, at the intent's call, in the host's words. A
  drawing can't leave a pin open, so the hint "A pin left open is
  `no_connect()`" is the host's alone.
- **The places:** a port's and an intent's call, a part's entry from its key to
  the end of its call, `ports_place` the list; none has callers, as a file calls
  no function of its own.

`schi_declarations` takes `script_declarations`' flags, `--script` the file too,
so that `ScriptGenerator` runs it in the host's place, as step 4's rule is to.
The declare fixtures (`declare_fixtures/`, with their parameters and the child
`leg`) hold what each file declares, as the host's `describe` writes it, so that
a script's and a file's read alike, or its errors; `schi_declarations_test` runs
the program, its exit codes 0, 1 and 2.

### The fixture (3b)

`ledare/tests/schi_test`: `alike.schi` and its `@schematic`, `alike.py`, a
differential pair with resistive loads, a capacitor between its outputs, a tail
mirrored from a diode, an equalizer and its dummy switch on one output, so its
pairs are `mirrored`; MOSFETs by `size`, with `copies` (the tail) and by keyword
(the diode), a dummy switch with its intent and its size by `dummy_switch_size`,
a preset and a `preset_match`, a labelled net and an unlabelled one, the tail,
which an intent names by its first pin. `alike_test` builds the file through a
`ScriptGenerator` whose host is `schi_declarations` and whose finish is
`script_circuit`, and holds its package and its intents' sources to the
`@schematic`'s at two sizes, of another level each, on both PDKs; and it runs
the two programs as the build's actions do, and holds the images of the nets
that the finish writes beside the circuit to those that
`schematic_circuit.images` gives of the `@schematic`'s, the inputs each other's:
**the same bytes**, as [The same circuit](#the-same-circuit) argued, the
`@schematic`'s tail `multiplier = p.bias.multiplier * p.tail_ratio` and its
dummy Python's `dummy_switch_size`.

### copies and dummy_switch_size (3c)

The two words of step 2d, read from the vocabulary as every other: `COPIES`
among a MOSFET's `by_size` keywords, and `dummy_switch_size` the word of
`SIZE_WORDS`, which stands at `size` alone and is refused elsewhere, as any word
where its position doesn't take it.

- **`copies = n`** is a formula of a count, beside a size by its path alone,
  kept as written by the printer, `copies = 1` too, as a formula keyword is. It
  is refused beside the four sizes by keyword and beside `dummy_switch_size`, in
  the host's words. In a variant, `MosfetSize::copies` makes the size, and its
  refusals, of copies that aren't positive or a count past 32 bits, alone or
  times the size's multiplier, stand at the formula.
- **`size = dummy_switch_size(p().switch, ratio)`** takes the switch's size by
  its path, typed as `size`'s is, and its ratio as a dummy switch's intent takes
  one: an int, a pair of ints, or a path to a `ledare.Ratio`, read by
  `Ratio::read`. In a variant, the vocabulary's `dummy_switch_size`, held to
  Python's by step 2d's parity test, makes the size, and its refusals, in the
  Python's words, stand at the call.

`every_word.schi` of both fixtures' sets gains both; `sizes.schi` each refusal
of reading, and `copies_fails`, `copies_multiply_beyond`, `dummy_size_fails` and
`dummy_size_not_whole` each of a variant; `alike.schi` states its tail by
`copies` and its dummy by `dummy_switch_size`, with the same bytes as before.

## Step 6 in detail

Three commits of code on one branch, then the guide's and the decisions': 6a
shares a `when` and its switches, 6b widens the formulas by an optional message,
and 6c reads, prints, evaluates and draws the conditions in the front end.

### `when`, shared (6a)

A stick diagram's `When`, `WhenTerm` and `Switches` move to the crate `formulas`
(`when.rs`), with the reading of a `when` (`read::when`), as the notes of 2a
allowed, so that the two formats read a `when` with one code and in one set of
words. `When::node` is the formula that a printer writes. `Switches::evaluate`
and `Switches::unknown` make a variant's switches, and `Switches::exists` takes
an entry's `Option<&When>`, as what an entry is stays each format's. The
`read::Host` gains `formula_type`, the type of a switch's formula, which a
`when` holds to `Bool`. Stick re-exports them, and nothing that it does changed:
its golden texts are the same.

### An optional message in the formulas (6b)

- **`p().msg != None` and `p().msg == None`** are a `Bool` of whether a message
  that may be unset is set: the one place that reads a message whole. It
  evaluates to `Value::Message` where the message is set and `None` where it
  isn't, and a `require` that fails names it `p().msg is set` or
  `p().msg = None`. A message marked `LEGACY_REQUIRED` compared with `None` is
  refused, as it tests nothing, and an optional message alone is refused with
  the hint of its test.
- **`p().msg.field`** reads where a test says that the message is set, as a `T?`
  is narrowed: on the right of an `and` that holds the test, of an `or` that
  fails it, on the chosen side of an `if`, through `not`. Elsewhere it is
  refused, as before, in words that say where it reads.
- **`Holds`** is what a caller says holds where a position's formula is read:
  `Holds::of(test, truth)`, the values that `test` says aren't `None` where it
  is `truth`, by the typing's own reading of an `and`'s left side, and
  `Holds::and`. `Typer::position_where` types a formula where it holds, and
  `Holds::parameter` says whether it holds that a path is set, for a front end's
  paths. The crate reads no `when` for what holds; its caller says. Stick's
  front end says nothing, so a diagram's `when` narrows nothing, as before.

### Conditions in the front end (6c)

- **`when`** is a keyword of every part's word, every intent's, every group
  property's, `preset_match`'s and `sheet`'s, after the signature's keywords and
  before `doc`. A port takes none, refused in words of its own; nor do
  `schematic`, `require`, `child` and `dummy_switch_size`, as any keyword that a
  word doesn't take.
- **An entry's `when` narrows what it reads.** The reader keeps each formula
  bound at the top and, at an entry's `when`, reads each switch's formula for
  what holds where the switch does, or fails under `not`
  (`Holds::of(formula, !negated)`), and types the entry's formulas and paths
  where all of it holds. A switch's formula is read through `and`, `or` and
  `not`, as a formula's test is, and not through the names of other formulas in
  it. A path is narrowed along it and at its end alike: with
  `spare = p().spare != None`, `size = p().spare` reads where `when = spare`, as
  `p().spare.w` does in a formula. A `require` takes no `when`, and its test
  narrows itself.
- **`drawing`** is one raw string or a list of one sheet or more,
  `sheet(r"""...""", when = ..., doc = ...)`. The canonical text writes one
  sheet with neither a `when` nor a doc as the string, and a list of sheets with
  each `sheet(...)` broken, as a drawing holds lines.
- **A variant's drawing** is `file_drawing::Sheets`: the sheets that exist,
  their texts joined in order, each on lines of its own and an empty line
  between two, so that nothing of one touches another and a label names one net
  across them. Each of the parser's places, an error's or an element's, stands
  at its character in the sheet that holds it. Where the Python joins two
  strings with one empty line, the file has three; a drawing's places never
  reach the circuit, so its bytes are the same.
- **In a variant,** the switches are evaluated with the formulas bound at the
  top, and each part, intent and sheet exists where its `when` holds. The
  formulas and paths of an entry that doesn't exist aren't evaluated there.
  Where a switch fails, whether an entry exists is unknown: the variant's
  failures are given, and its drawing is neither parsed nor checked.
- **The module's checks** are of the entries that exist, and say so where a
  `when` is why one is missing: a part that exists and is drawn only on a sheet
  that doesn't, a drawn element whose part doesn't exist, and an intent that
  names a part that doesn't, each with the `when` that fails.

The fixtures: `conditions.schi` of both sets reads, prints back to itself and
declares without and with its optional message (the declare fixtures' test
declares a fixture again in each variant beside it,
`<fixture>.<variant>.txtpb`); `sheets_formatting` is printed canonical;
`optional_messages`, `when_refused`, `sheets_refused`, `sheets_none` and
`sheet_not_in_a_list` hold each refusal of reading, and `sheet_error`,
`when_mismatched`, `intent_when_mismatched`, `switch_fails` and `not_evaluated`
each of a variant.

### What step 7 is to state

The double tail's parts, intents and drawing are each stated by the above, and
none needs more: `dummies = p().dummy_switches != None`; MD3, MD4 and MD11 with
`when = dummies`, their sizes
`dummy_switch_size(p().precharge, p().dummy_switches.precharge)` and the tail's;
the three `dummy_switch` intents, with `ratio = p().dummy_switches.precharge` or
`.tail2`, and the pair `symmetric("MD3", "MD4")`, each with `when = dummies`,
after the intents that every variant has, as the Python appends them; and two
sheets, the circuit and the dummy switches with `when = dummies`. One thing is
the port's to judge: where `dummy_switch_size` refuses a size, the Python names
the field and its ratio before the refusal (`_dummy_size`,
"dummy_switches.precharge, 1/2 of precharge: ..."), and the file gives the
vocabulary's refusal at the call, whose place names the field.

## Acceptance

- A ported block's schematic circuit is the same bytes as before its port,
  wherever it is built, on each PDK, the nets' images beside it too: every
  target of its package, its variants in other packages, as the inverter's
  `//blocks/buffer:inverter_x3`, and the parents that place it, whose packages
  hold its module. The module's name, which ends in its content's hash, says so
  at a glance. [schematic_scripts.md](../../schematic_scripts.md), "Changing a
  script without changing its circuit", gives the comparison.
- Its layout's golden hashes, its sign-off table and its qualification table are
  unchanged.
- No file of the block's package defines a `@schematic`, and the block's
  `ledare_block` states no `generator`.

## What it changes of the decisions

None is edited by this proposal's own MR. Each step edits what it changes, so
that no file is what the decisions don't say.

- Step 1:
  [decisions/schematics.md, Scripts](../../internal/decisions/schematics.md#scripts),
  "A script reads its parameters as a stick diagram does, ..." and "A script's
  errors stand at its places": the crate that the front ends share is
  `file_format`. And the two entries that name the prose crate's path:
  [decisions/specs.md](../../internal/decisions/specs.md#the-format-of-benches-and-specs),
  "A long prose string is printed as a `\"\"\"` block, ...", and
  [decisions/routing.md](../../internal/decisions/routing.md#stick-diagrams), "A
  long `why` is printed as a wrapped `\"\"\"` block where that is lossless,
  ...".
- Step 2c: the same section gains an entry: the words of a schematic are one
  crate's, `schematic_words`, which both front ends read, with the `match` and
  the tests that hold them to it.
- Step 2d: the same section, "A schematic in code is a script, `<block>.star`,
  that a Rust host evaluates in a build action", whose account of a dummy's size
  as the script's arithmetic and whose rejection of `dummy_switch_size` as a
  word are replaced: it is a word, of the shared crate, held to Python's by a
  test; and `size` takes `copies`. procedural_schematics.md's "What stays in
  Python" and `ledare/schematic/procedural/intents.rs`'s opening say that
  `dummy_switch_size` stays Python's, which they then don't.
- Step 4: [decisions.md](../../internal/decisions.md), "Python for block code,
  but a schematic in code is a Starlark script, and benches and specs are data",
  and its entry in
  [decisions/blocks.md](../../internal/decisions/blocks.md#all-blocks): a drawn
  schematic is a `.schi` file, or Python's until its block's port. In
  decisions.md too, each with its entry of the same name in blocks.md: "Strict
  scope, enforced by the build" (a `.schi` file has no purity test, as a script
  has none) and "Protobuf for Ledare's own data formats", in blocks.md "Ledare's
  own data formats are protobuf, ..." (a `.schi` file is no protobuf, as a stick
  diagram and a script aren't). In blocks.md, "A block's schematic is a script
  or Python's, never both, ...": a file of either kind, or Python's.
- Step 4: [decisions/schematics.md](../../internal/decisions/schematics.md)
  gains a section that a change to a `.schi` file reads, whose entries open
  with: a drawn schematic is a file, `<block>.schi`, that a Rust front end reads
  in a build action; it writes the declarations that a script's host writes, and
  the same finish makes the circuit; its formulas are Stick's and its prose the
  bench format's; a file reads the fields that it names and no other; it has no
  loops or functions, and a block that needs one is a script. In "Circuits and
  drawings": "ASCII drawings for hand-designed cells, code for generated
  structure" and "Rust for the ASCII schematic parser" (the front end links the
  parser; Python still runs it as a subprocess, for the benches).
- Step 4:
  [decisions/schematics.md, Scripts](../../internal/decisions/schematics.md#scripts),
  "Python imports a script's generator from a module that the build writes" (a
  `.schi` file's too, one module for a file that two blocks name) and "A block's
  code makes no generator in code: ...".
- Step 4: a guide of the format, which AGENTS.md's row "Draw or edit a
  schematic" names beside `schematic_syntax.md`, which stays the drawing's
  syntax.
- The OTA's port:
  [decisions/schematics.md](../../internal/decisions/schematics.md#symmetry-and-matching),
  "A family's preset choices are typed parameters that expand into intents": its
  `intents=` function is `preset_match`. The parameter stays the enum, so the
  entry's rejection of string choices stands.
- Step 6: [stick_format.md](../../stick_format.md), the test of an optional
  message and the path through one; and
  [decisions/routing.md](../../internal/decisions/routing.md#stick-diagrams), "A
  diagram's formulas are typed once, ... and a test of `== None` narrows a
  `T?`", whose "nothing else narrows" holds of a diagram and no longer of the
  crate, which narrows by what its caller says holds. The new section of
  schematics.md gains: a schematic's parts that some variants lack are entries
  with a `when`, drawn on a sheet of their own, and an entry's `when` narrows
  what it reads.
- Step 8: [concepts.md](../../concepts.md), "Schematics";
  [writing_a_block.md](../../writing_a_block.md) and
  [intents.md](../../intents.md), which teach `@schematic`; schematics.md, "A
  drawing may be a function of the parameters, ...", which goes, replaced by the
  section's entry of `when`; and "Schematic intents compose through `intents=`".

## Risks

- **The same bytes aren't shown yet.** `draw` declares each label's net and then
  places the parts sorted by name; the finish places the declarations' parts in
  their order, and the canonical form sorts the module's nets, instances,
  devices and intents. By reading, the finish gets from the front end what
  `Netlist` gets from `draw`, as the scripts' ports gave the same bytes as their
  `@generator`s. Nobody has run a drawn block through the finish. Step 3's
  fixture does, before any block depends on it.
- **How cleanly the formulas would leave Stick's crate wasn't known,** as their
  typing and evaluation were written against Stick's document and schema types.
  Step 2a moved them with nothing that Stick does changed, its golden texts the
  same.
- **Step 7 of procedural_schematics.md, built beside this, is done,** and was
  before step 2c: the finish is Rust's, in `ledare/schematic/procedural/`, and
  finish.py is gone. So no step here waits on it or edits a table of its: this
  proposal changes neither `declarations.proto` nor what the finish makes, as
  `preset_match` writes the preset that it chose, and `copies` and
  `dummy_switch_size` the sizes that they computed; step 2c rewrote the host's
  `words.rs` and made the finish read the vocabulary's group words, its own
  `GROUPS` gone.

## Not chosen

- **Waiting for the format with geometry.** It is to be designed by prototyping
  its editor first, and thirteen blocks would keep their Python until then. All
  of a `.schi` file but its `drawing` is what that format will state too.
- **A script for each drawn schematic.** A script connects pins by nets' names,
  and a connection list is what a drawing is for
  ([decisions/schematics.md](../../internal/decisions/schematics.md#circuits-and-drawings),
  "ASCII drawings for hand-designed cells, code for generated structure"); and
  code is the exception (the user's decision 02 of procedural_schematics.md).
- **Loops, functions or comprehensions.** They cost the format its typing before
  a variant is evaluated and its editing by a GUI, to save a few repeated lines
  in the mirror bank and the cascodes.
- **A textproto.** Protobuf is Ledare's format for data
  ([decisions.md](../../internal/decisions.md), "Protobuf for Ledare's own data
  formats"), but a file that people read and write, with formulas and a drawing,
  is in Python's expression syntax, as a stick diagram, a bench and a spec are.
- **The drawing in a file of its own,** beside a file of the parts. The parts'
  dict is checked against the drawing each way, and one file keeps the two
  together, as a fixture does.
- **The bench format's `fixture` for both.** A fixture's elements are ideal,
  with values that are quantities; a schematic's are the PDK's devices, with
  exact sizes. They share the drawing and how a file holds it, which step 2b
  moves, and not their entries.
- **The preset's level as three entries with a `when` each,** which needs no new
  word: three entries and three switches for each group, and `when` before the
  OTA's port.
- **The preset's level as any string, checked in each variant.** A misspelt
  level would surface late, which the decisions reject of string choices; typed
  against the enum's names, it fails when the file is read.
- **A dummy switch's size written out in formulas,** as a script computed it:
  the rule of `dummy_switch_size`, more fingers where that is a whole number and
  wider ones otherwise, is a conditional over an exact fraction, which formulas
  of integers would state again in each file.
- **A size's multiplier scaled by four keywords,** as a script wrote it: six of
  the thirteen files and the current DAC's script scale a size by a ratio, which
  `copies` says in one.
- **The front ends sharing the reading of a word's arguments,** beyond its
  table: one reads Starlark's values as a script runs, the other a typed tree
  with formulas, and neither's errors would stand at the other's places.
- **The checks of the module shared with the scripts' host.** The host's stand
  at a call of the script, and a drawn schematic's at an element of the drawing;
  the finish holds both to the same rule.
- **The mirror bank's table stated beside its file,** in its bench: its weights
  would stand twice, in the file's sizes and in the table, with nothing between.
- **`.sch`,** which is xschem's and KiCad's, and **`.sci`,** which is Scilab's.

## Left for later

- **`pdk()`,** as a stick diagram has, when a schematic needs it.
- **Quantities,** when a schematic reads one.
- **Moving `declarations.proto`, the finish and `script.bzl`** out of
  `procedural/`, to a package that names neither front end, a rename of its own
  now that step 7 of procedural_schematics.md is done.
- **`@schematic` out of Ledare,** when the benches' testbenches are data and its
  tests have another fixture.

## The user's decisions

Of 2026-11-19.

01. **Drawn schematics become a data format, as `.bench`, `.spec` and `.stk`
    are,** which states what the `@schematic` Python files state, with no Python
    interpreter. Moving away from ASCII drawings is a separate, later step.
02. **The extension is `.schi`,** a schematic with intents.
03. **No loops or functions.** A block that wants one is a script.
04. **A dummy switch's size is a word of the format,** which does what
    `dummy_switch_size` does, in Rust, rather than a `ledare.Ratio` in formulas.
05. **A drawing that differs between variants is sheets, each with a `when`.**
06. **The front end is in `ledare/schematic/format/`,** crate
    `schematic_format`, and `declarations.proto` and the finish stay where they
    are while step 7 of procedural_schematics.md is built.
07. **`ledare/frontend` is renamed `ledare/file_format`,** a name that says that
    it is about file formats.
08. **The formulas are extracted from Stick's front end first,** rather than
    depended on there or copied.
09. **Parts and intents share their definitions and code with the scripts**
    where they can, as Rust's enums, to keep the two in step.
10. **Long prose is written as commit 52dbdedc4 writes a bench's,** a wrapped
    `"""` block.
11. **`copies` beside `size`,** applied to scripts too, so that the two formats
    stay consistent.
