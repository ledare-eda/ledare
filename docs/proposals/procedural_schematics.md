# Proposal: procedural schematics in Starlark

Status: proposed; steps 1 to 6 are built: the host, the finish, the build, the
five blocks ported, and `@generator` out of block code. Steps 2 to 4 are
detailed below ([Step 2 in detail](#step-2-in-detail),
[Step 3 in detail](#step-3-in-detail), [Step 4 in detail](#step-4-in-detail));
steps 1, 5 and 6 are outlined, each with what it decided, and step 7, the finish
in Rust, is a list of its parts.

## Why

- **Five blocks build their circuit in code,** `@generator` and `Netlist.add`:
  the capacitor array, the voltage divider, the DAC comparator, the current DAC
  and the power switch. The other thirteen draw theirs (`@schematic`). The
  capacitor array's and the divider's parts follow from a parameter, and the DAC
  comparator's ports from the array's; the current DAC and the power switch have
  a fixed set of parts, written as code because a loop or a connection list says
  them better than a drawing
  ([decisions/schematics.md](../decisions/schematics.md#circuits-and-drawings),
  "ASCII drawings for hand-designed cells, code for generated structure" and
  "Code for wiring that only connects pins to named nets").
- **That code is Python that the framework imports.** Eleven of Ledare's
  programs take `--generator=module:function` and run the generator in their own
  process: the parameters' merger and binary, the schematic's circuit, the
  children test, the sweep, the spec checks' runner, the block under test of the
  runner of data, and four of the layout's sign-off checks; a layout's action
  takes each child's so too. Each carries the block's code and what it imports,
  and none can rely on a block's schematic being data.
- **Its purity is a lint's word.** The purity test reads imports and names, and
  "catches mistakes, not determined circumvention" (`ledare/lint/purity.py`). A
  language whose programs can only call what their host gives them is pure by
  construction.
- **The schematic generators need little of Python.** None of the eighteen
  imports numpy or scipy, uses `while`, or defines a class; none reads anything
  of the PDK but to make a part. The five use loops, comprehensions, string
  formatting and `raise ValueError`.
- **Layouts are becoming data that build actions draw**
  ([stick_blocks.md](stick_blocks.md)), and benches and specs data that a Rust
  runner reads ([measurements.md](measurements.md)). A schematic in code is what
  still puts a block's Python in the path from its parameters to its circuit.
  [decisions/blocks.md](../decisions/blocks.md#all-blocks), "Python for block
  code", rejected "Starlark with a Rust host (purity by construction, but we
  would have to build the numerics and the layout library ourselves)": the
  numerics are the benches', which become data, and a schematic needs no layout
  library. The entry's other reason, "Writing some block parts in a second
  language would give every block two mental models", still holds of a block
  with a script, and weighs less than it did: a block's BUILD file and the dicts
  of its parameters and requirements are Starlark already, and a schematic in
  code is the exception.

## The aim

A block whose parts follow from its parameters states its schematic as a
Starlark file, `<block>.star`, which a Rust host evaluates in a build action,
data in and data out, with no Python of the block's. Code is the exception: a
schematic that a person designs is drawn, today as an ASCII drawing and later in
a data format of its own, which a GUI edits and which holds the schematic's
geometry. That format is no part of this proposal, and shares nothing with a
script but the circuit that both produce: `circuit.proto` holds no positions,
and a drawing's text is no part of the circuit.

## Scope

- **The format:** what a script reads, the declarations that it makes, and its
  errors.
- **The host,** a Rust program that evaluates a script and writes its
  declarations.
- **The finish,** which makes the circuit from the declarations: the PDK's
  parts, the intents' presets, the module's name by its content's hash, the
  canonical form, validation and the nets' images. Today's Python at first, then
  Rust (step 7).
- **The build:** `ledare_block(schematic = "<block>.star")` and its actions.
- **The five blocks ported,** so that no block states its schematic with
  `@generator`.

Out of scope: the data format for drawn schematics; procedural layouts, which
most of these blocks will need and which are to be sandboxed programs of the
same kind, in a proposal of their own; benches, whose testbenches Python still
builds with `Netlist` (18 files) until they are data; what a view shows of a
script's block, which has no drawing, deferred. `@generator` itself stays in
Ledare: 53 other files use it, 14 fixture blocks of `ledare/tests`, 36 files of
Ledare's own tests and their fixtures, and 3 tests of blocks, which place a
block in a parent of their own. A script states one module: a module of the
block's own that a generator may build and place today isn't stated, as none of
the five has one.

## The format

A script is a Starlark file whose top-level statements declare the module's
ports, parts and intents, as a BUILD file declares its package's targets. The
capacitor array:

```python
# blocks/cdac/cdac.star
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
    capacitor("C" + bit, "mim", a = "top", b = "b" + bit, multiplier = 1 << k, **unit)
capacitor("CD", "mim", a = "top", b = "bd", **unit)

intents([precise_match(["C" + bit for bit in bits] + ["CD"])])
```

A parent, the DAC comparator, whose children are their built circuits:

```python
# blocks/dac_comparator/dac_comparator.star
"""The capacitor DAC of a SAR ADC and the comparator that stands on it: two
arrays, mirror images, with the comparator on their axis."""

array = child("dac")
plates = [port.name for port in array.ports if port.name not in ("top", "vss")]

ports(
    [inp("topp", edge = "bottom"), inp("topn", edge = "bottom")] +
    [inp(b + "p", edge = "bottom") for b in plates] +
    [inp(b + "n", edge = "bottom") for b in plates] +
    [
        clock("clk", edge = "top", complement = "clkb"),
        clock("clkb", edge = "top", complement = "clk"),
        out("outp", edge = "top"),
        out("outn", edge = "top"),
        supply("vdd"),
        ground("vss"),
    ],
)

for name, side in [("XP", "p"), ("XN", "n")]:
    instance(
        name,
        array,
        top = "top" + side,
        vss = "vss",
        **{b: b + side for b in plates}
    )
instance(
    "XC",
    child("comparator"),
    inp = "topp",
    inn = "topn",
    clk = "clk",
    clkb = "clkb",
    outp = "outp",
    outn = "outn",
    vdd = "vdd",
    vss = "vss",
)

intents([
    symmetric("XP", "XN"),
    parasitic_symmetry(exclude_capacitances = [("outp", "vdd"), ("outp", "vss")]),
])
```

Both are as Buildifier formats them, which `//:format` runs on every `.star`
file, and open with a docstring, as its lint asks
([Formatting and lint](#formatting-and-lint)).

### What a script reads

- **`p()`,** the block's parameters message, read as a stick diagram reads it
  ([stick_format.md](../stick_format.md)): an integer, a bool and a string as
  themselves, an enum as its value's name in lower case, a `ledare.Length` as an
  integer of nm, which a device's `w` and `l` take, and another message by its
  fields. A scalar or an enum that is unset reads its default, and a message
  field that isn't required reads `None`. A script reads three kinds of field
  that a diagram refuses: a `double` as a float, a repeated field as a list,
  where a diagram reads the pins' alone, and a `ledare.Quantity` in a unit that
  the script names, as a number, `value_in(p().reference_current, "A")`, as
  Python reads one ([decisions.md](../decisions.md), "Every figure that a spec
  compares or a block is given is a `ledare.Quantity`, ..."). A quantity as a
  value, with arithmetic, `q("10 uA")` and `to`, as bench and spec files write
  them ([bench_format.md](../bench_format.md)), isn't given until a script needs
  it: the quantity crate evaluates a checked tree and compares nothing, so it
  would be new code, and the five read one quantity, to refuse a current that
  isn't positive. A `ledare.Ratio` has no reading until a script needs one.
- **`child("dac")`,** where the block's BUILD names children: the built circuit
  of the child of that field of the parameters, with its `ports`, each a `name`,
  role and direction.
- Nothing else: no PDK object, no file, no environment. A script that must
  differ between PDKs reads a parameter, as each PDK has its own parameters; a
  PDK's name, should a script need it, would be `pdk()`, as a diagram's, which
  the host would then be given.

What the host gives is written with its brackets, as a word of a stick diagram
is, and a bare name is one that the script binds. Starlark has one namespace, so
the host can't hold a script to it as Stick's front end holds a diagram, where a
file may bind a word's name; it is the same spelling for whoever reads both. A
port's and an intent's words give values, which state nothing until `ports` or
`intents` takes them.

A bench file's check types every expression before anything is evaluated; a
script is typed as it runs, as Starlark is, and an error stands at the call that
made it.

### Declarations

Each declaration is a call at the top level, or in a `for` or an `if` there, or
in a function that the script defines and calls.

- **Ports: `ports([...])`, once,** the module's interface in the order of its
  SPICE pins, each `inp`, `out`, `inout`, `supply`, `ground`, `bias` or
  `clock(name, edge = ..., complement = ...)`, as
  `ledare.schematic.schematic`'s. A second call, or none, is an error.

- **Devices,** each a call of its kind's name with the part's name and its
  class, then by keyword its pins' nets and its size:

  - `nmos(name, "core", d =, g =, s =, b =, w =, l =, fingers = 1, multiplier = 1)`
    and `pmos`, or `size = p().header` in place of the four sizes, a
    `ledare.MosfetSize`, as `nmos_of` takes one;
  - `resistor(name, "poly_high", a =, b =, body =, l =, w = None, multiplier = 1)`;
  - `capacitor(name, "mim", a =, b =, w =, l =, multiplier = 1)`;
  - `diode(name, "ndiode", a =, c =, w =, l =)`.

  The class is the PDK's, by the name that its descriptor gives it (`"core"`,
  `"thick_oxide"`, `"poly_high"`, `"mim"`). It is the second argument, as a
  SPICE line names an instance and then its model, so it is always written and
  takes no keyword: `class` is a word that Starlark reserves, and `kind` is what
  Ledare calls a MOSFET or a resistor (`devices.KINDS`). A size used twice is a
  dict, `**unit` above.

- **Instances: `instance(name, child("dac"), **pins)`,** each of the child's
  ports on a net.

- **Intents: `intents([...])`, once at most,** each of today's intents under its
  name in snake case, `symmetric(a, b)`, `mirrored(a, b)`,
  `precise_match(members, ...)`, in the order that the module holds them. A
  script that states none doesn't call it, and a second call is an error. The
  list is built as any list is, by a comprehension or a function of the script's
  where intents follow from the parameters. The words are all of today's: each
  of ledare/schematic/intents.py's thirty declarations, the twenty group
  properties each alone, `common_centroid(members)`, and the three presets. A
  preset's `without` names the intents that it leaves out by their names, as
  strings, where Python gives their classes, and its `electrical` the electrical
  intents in place of the preset's, where Python gives their values. A dummy
  switch's `ratio` is an int or a pair of ints, `(1, 2)`, as Starlark has no
  fraction. Status: every declaration has its word; the five blocks state six,
  `precise_match`, `moderate_match`, `minimal_match`, `symmetric`,
  `parasitic_symmetry` and `aging_critical`.

- **`fail(message)`,** Starlark's, where a generator raises `ValueError` today.

Ports and intents are each one list of the values that their words give, the
intents in the shape of a drawing's `intents=`, and devices and instances bare
calls. A port or an intent that no `ports` or `intents` takes is an error at its
word's call, after the run
([The checks and their errors](#the-checks-and-their-errors)).

### Nets

A net is a string, and exists by being named. A net's name is what a bench, a
spec, a stick diagram and an intent call it, so no value could stand in its
place, and Starlark can't see the name of the variable that holds one.

- **A net that is no port touches two pins at least, and a port's net one.** A
  mistyped name is otherwise a second net, which no check of a generator's
  circuit is for: `validate.py` counts no net's pins, though its floating gates'
  and symmetry's checks catch some, and LVS compares the layout with the same
  circuit. A drawing has the rule already, for a net without a label
  (`ledare/schematic/schematic.py`, `draw`). The error names the part and its
  pin, and the nearest net of the module. On the 59 circuits that the blocks'
  targets build today, the rule finds two nets, the `vss` of the capacitor array
  and of the power switch, both ports that nothing touches.
- **`no_connect()` in a pin's place** states a pin that is left open:
  `outn = no_connect()`. Each is a net of its own, named as a drawing names an
  unlabelled net, by its pin (`XC.outn`); `no_connect("spare")` names it. A port
  that nothing in the module connects is `ground("vss", no_connect = True)`, as
  the capacitor array's and the power switch's `vss`, which their Python states
  alike since step 1b. A gate so left still fails the floating gates' check.
- A pin without its keyword is an error, as today.

The check is the host's, on a script's declarations: the circuit holds no mark
of a pin left open, and one added to it would change the modules' hashes.

## Decided

1. **A script is Starlark that the `starlark` crate evaluates,** with statements
   at the top level (`enable_top_level_stmt`), no `load` and no type checking
   before it runs. The crate is 0.14.2 on crates.io, Apache-2.0, of Rust's 2024
   edition, which the pinned toolchain builds. Its f-strings take a bare name
   only, so the examples format with `%` and `+`. It allows recursion, an
   extension of its own, so the host bounds a script's work itself. Whether it
   builds through crate_universe here is step 1's question.
2. **Declarations are calls, not a returned value,** so that the file is the
   module, as a BUILD file is its package, and an error stands at the call.
3. **No PDK object.** A script's circuit is built for one PDK, and the finish
   makes each part from that PDK's descriptor.
4. **The host knows no PDK and names nothing at first:** it writes the
   declarations, each with its place in the script, and the finish makes the
   circuit. So the circuit is made by the code that makes it today until step 7
   moves that code, and each port's bar is the module's name unchanged, which
   holds its content's hash.
5. **A child is its built circuit,** from the target that the BUILD's `children`
   names. A script can't place a child at parameters that no target has, which
   the children test checks of a Python schematic today.
6. **A script's actions are data in, data out,** and what reads their outputs
   relies on it: the declarations from the script, the parameters and the
   children's circuits, then the circuit and the nets' images from the
   declarations and the PDK's descriptor.
7. **Python that still imports a generator imports a module that the build
   generates** ([The build](#the-build)). It is a bridge to the Python layouts,
   benches and tests, which are going, and goes with them.
8. **All five blocks are ported,** the two with fixed parts too, so that no
   block states a schematic with `@generator` and the transistors, `size =` and
   a device intent are exercised; they stay scripts when the data format comes,
   unless someone moves them.
9. **The finish moves to Rust in this proposal** (step 7).

## The host

A program of a crate in `ledare/schematic/procedural/`, protobuf in and out, as
Stick's front end and expansion are
([decisions/authored_routing.md](../decisions/authored_routing.md#stick-diagrams),
"Stick's front end and expansion are programs, protobuf in and out, ..."):

- **In:** the script; the block's built parameters in binary with the descriptor
  set of its protos, `name_parameters_descriptors`, which a block drawn from a
  diagram has today and step 4 makes for a script's; each child's circuit, by
  its field.
- **Out:** a `Declarations` message: the ports as stated, the parts in the
  script's order, each with its class and size as given or its child and its
  pins' nets, the intents in their list's order, a preset unexpanded, and the
  nets left open; each with its line and column. Or the script's errors,
  rendered at their places, and a failed action.
- **Its own checks:** `ports` once and `intents` once at most, a name stated
  twice, an unknown keyword or pin, a missing pin, a child that the BUILD's
  `children` lacks, a port or an intent that no `ports` or `intents` took, the
  nets' rule, and a name that an intent gives that is no part or net of the
  module.

A parameters message is read through buffa's reflection, as Stick's front end
reads one to type a diagram's formulas
(`ledare/layout/stick/frontend/schema.rs`), by code that the two share
(`ledare/frontend/`). The host gives a script no clock, randomness, file or
environment, so a script is a function of its inputs. It has no `while`; the
crate allows recursion, which Starlark doesn't, so the host bounds the depth of
a script's calls and the steps that it takes, and a script that passes either
fails, saying so. [Step 2 in detail](#step-2-in-detail) gives the message, the
program, each word's signature, the checks and the bounds.

## The finish

From the declarations, the PDK's descriptor and the children's circuits: each
device from its class, with the class's checks of its size and the grid; each
preset expanded into its intents; the module, named by its content's hash; the
package, canonical and validated; and the nets' images. An error of a part or an
intent names its place in the script.

At first it is a function of Ledare's Python, which replays the declarations on
today's `Pdk`, `Netlist` and intents, so that nothing is written twice
([Step 3 in detail](#step-3-in-detail)). Step 7 moves it to the host's crate.

## The build

- **`ledare_block(schematic = "<block>.star")`,** in place of `generator`, with
  which it fails when its BUILD file is loaded. A later format of schematic is
  the same attribute with another extension.
- **`parameters_type = "blocks.cdac.CdacParameters"`** states the message of the
  parameters, by its full name, as the runner's rule takes `requirements_type`
  for a spec of data (`ledare/spec/runner/runner.bzl`): a Python generator's
  decorator names its class, and a script names none.
- **`name_<pdk>_schematic_circuit` is two actions:** the host's, which writes
  `name_<pdk>_declarations.binpb`, and the finish's, which writes the circuit
  and the nets' images that the Python action writes today, under the same
  names. A parent's host action reads its children's
  `name_<pdk>_schematic_circuit.binpb`, which reach it through each child's
  `name_schematic_circuits`, as a child's cells reach a layout through its
  `name_cells`.
- **The generated module.** The block's target writes a Python module of the
  script's name in its package, `blocks.cdac.cdac`, which holds a `Generator`
  under that name, `cdac`, which is the base of the module's name, as a
  generator's function's is. It holds the script's text and its children's
  generators, and builds a block by running the host, at the runfiles path that
  the rule writes into it, and the finish in its process; so it needs no path of
  the block's, and finds nothing by a place of its own. An action writes it,
  from the script and the descriptor set of the block's protos, which names the
  Python module of the parameters' class. `LedareBlockInfo.generator` stays
  `module:function`, and the programs that take it change nothing. The 14 Python
  files that import one of the five generators and stay Python keep their
  import. A test holds the circuit that the module builds to the one that the
  actions wrote. [Step 4 in detail](#step-4-in-detail) gives the rules, the
  actions and the module's contents.
- **Names that a schematic module shares today are read from the circuit.**
  These files import more than the generator: `bottom_plates` and `devices` (the
  array's layout and bench, and the DAC comparator's layout and its generator,
  whose ports follow from the plates), `chain_nets` (the divider's layout) and
  `SOURCES` (a test of the current DAC). `layout.schematic` gives a layout its
  block: the bottom plates are the array's ports but `top` and `vss`, in their
  stated order, each capacitor the device whose `b` is on one, and the chain's
  nets the module's. The order is the ports', as a module's devices are sorted
  by name, `C10` before `C2`. The test writes its five names. Two readers hold
  no block, which their ports' MRs settle: the divider's `techniques(p, pdk)`,
  which the layout and six tests' calls give the parameters and the PDK's name,
  takes the chain's nets beside them; and the array's bench reads its
  measurement's data with its parameter and nothing of the bench (`_weights`,
  whose `self` is an `object`), so that parameter becomes the plates' names,
  which the bench gives from the pins of the block under test, in place of the
  number of bits.

## Steps

1. **The interpreter in the build.** The `starlark` crate through
   crate_universe, pinned, and a test that evaluates a script with a builtin and
   a top-level `for`. Done when it passes under `bazel test`, with the lockfiles
   of the three platforms that Ledare's crates are pinned for; the MR says what
   the crate brings with it and what it adds to a build. If it can't be built
   here, the proposal stops for a decision.

   1b. **The nets' rule in Python,** a small MR of its own before step 2:
   `Netlist.build` holds a manufacturable module to it, a net that is no port on
   two pins at least, so that the Python generators and the drawn schematics are
   held as scripts will be. It finds nothing in the blocks' circuits today
   ([Nets](#nets)): the two `vss` are ports. How a net left alone is stated is
   that MR's, as `netlist.net(name)` is also how a drawing states each of its
   labels. Testbenches are left out, where a bench may leave a node open to read
   it. Built: `Netlist.build` holds a port to one pin at least too, a pin left
   open is `no_connect()` or `no_connect("spare")` in its net's place, as in a
   script, and a port that no pin is on is stated with its port, as
   `ground("vss", no_connect=True)`; the circuit holds no mark of either
   ([schematics.md](../decisions/schematics.md#circuits-and-drawings)).

2. **The host,** its message and its program, with fixtures of scripts and their
   declarations or errors as golden text, as Stick's front end's are: every word
   of [The format](#the-format), every check of the host's, the reading of each
   kind of field, and the bounds of a script's work. Two MRs: 2a moves the
   reading of a block's parameters and the rendering of an error, which Stick's
   front end and the host share, into a crate of their own, and 2b is the host
   ([Step 2 in detail](#step-2-in-detail)). Built: 2a, the crate `frontend`, in
   `ledare/frontend/`; 2b, the host, the crate `procedural_schematic` and its
   program `script_declarations`, in `ledare/schematic/procedural/`.

3. **The finish in Python and the `Generator` of a script,** with a fixture in
   `ledare/tests` that states one block as a script and as a `@generator`, and
   holds the two packages byte for byte the same, at two sizes and on both PDKs
   ([Step 3 in detail](#step-3-in-detail)). Built: the finish and the generator
   in `ledare/schematic/procedural/`, `finish.py` and `script.py`, with their
   tests, and the fixture in `ledare/tests/script_test/`.

4. **The build:** the attribute, the two actions, `name_parameters_descriptors`
   for a script's block, the generated module, and a fixture block whose targets
   build from a script, with a parent that places it. With it, the format's
   guide, Buildifier for `.star` files, which `//:format` runs on them already
   and whose reading of one suits ([Formatting and lint](#formatting-and-lint)),
   and the edits of the decisions that say what language a schematic in code is,
   so that no block is a script before they say so
   ([Step 4 in detail](#step-4-in-detail)). Built: the attribute in
   `ledare/ledare.bzl`, its checks, actions and generated module's rule in
   `ledare/schematic/procedural/script.bzl`, with the programs
   `script_circuit.py`, `generated_module.py` and `generated_module_circuits.py`
   beside it; the fixture in `ledare/tests/script_block_test/`; the guide,
   `docs/schematic_scripts.md`; and the decisions' edits.

5. **The ports,** an MR each: the voltage divider (one kind of device, fixed
   ports), the power switch (a transistor, `size =`, a port left open, a device
   intent), the current DAC, the capacitor array, the DAC comparator. Each is
   done when its module's name is unchanged in every declared variant on each
   PDK, its layout's golden is unchanged, and its tests pass. The third, the
   current DAC's, is a trial of the format too: a fresh agent ports it, given
   the guide and the first two scripts and nothing of this proposal's history,
   and its MR counts the rounds that it took to an unchanged module name.
   Ported: the voltage divider, `blocks/voltage_divider/voltage_divider.star`,
   whose module's name, and circuit's bytes, are unchanged in its four targets
   on both PDKs at the first build; its `techniques` takes the chain's nets,
   which its layout reads from the module (`layout.schematic`) and its tests
   from the circuit that the generator builds. One behaviour moved: the host
   reads the whole parameters message for `p()`, so an enum's number that names
   no value, which an open enum holds, fails the schematic though the script
   never reads the field, where the layout refused the divider's unknown
   `routing` before. Ported too: the power switch,
   `blocks/power_switch/power_switch.star`; and the capacitor array,
   `blocks/cdac/cdac.star`, whose circuits, and the DAC comparator's that place
   it, are the same bytes on both PDKs. Its layout reads the bottom plates and
   their capacitors from `layout.schematic`, the DAC comparator's layout its
   array's ports from the instance's block, and the bench's `_weights` takes the
   plates, which `weights` binds from the DUT's pins. A sixth file read a shared
   name, the DAC comparator's generator, whose ports follow from the plates: it
   reads them from the array's block, which it builds before it states its
   ports, so it was a `Generator` of a function of the parameters and the PDK,
   as `@generator` states ports from the parameters alone, until its own port.
   And the current DAC, `blocks/current_dac/current_dac.star`, the trial: a
   fresh agent ported it from the guide and the first two scripts in one round
   to the same bytes on both PDKs, read none of the framework's code, and added
   to the guide what a generator's calls are in a script and the Python that
   Starlark lacks (!773's description holds the trial's record). Ported last:
   the DAC comparator, `blocks/dac_comparator/dac_comparator.star`, which reads
   the plates from `child("dac").ports` and places the array twice, and whose
   circuits are the same bytes on both PDKs.

6. **`@generator` out of block code:** the guide of a block's generator in code
   goes, and the rest of
   [What it changes of the decisions](#what-it-changes-of-the-decisions) is
   edited. Built without the check, the user's decision on !776: `@generator`
   stays in Ledare as it is, for its tests and fixtures and the three tests of
   blocks that make a parent of their own, and nothing refuses it in a block's
   code, as the Python that a block's author may write is being narrowed as a
   whole. An aspect that scanned block code's sources was built and reviewed,
   and the review evaded it with a helper module, an alias bound again in a
   function's scope and a re-export; moving `@generator` into a `testonly`
   library would change the imports of 55 files (schematics.md, "A block's code
   makes no generator in code, ..."). writing_a_block.md's "Schematic generator"
   is "Schematic", a drawing or a script; schematic_scripts.md's "Porting a
   Python generator" kept its byte comparison, as "Changing a script without
   changing its circuit", which serves any change meant to keep the circuit, and
   the Python that Starlark lacks, and lost its table of a generator's calls,
   which taught `@generator`, as no block has one left to port; intents.md,
   layout.md and schematic_syntax.md teach a script's words where they taught
   `Netlist.add`. The decisions are in
   [What it changes of the decisions](#what-it-changes-of-the-decisions).

7. **The finish in Rust,** in the host's crate, a part an MR, in the order that
   their imports give: the PDK's parts and their checks, with the devices'
   kinds, which the later parts read (`pdk/pdk.py`, `schematic/parts.py`,
   `circuit/devices.py`, 880 lines); the intents and their presets
   (`schematic/intents.py`, `circuit/intents.py`, 890); the symmetry and the
   exclusions that the canonical form reads, with the nets' images
   (`circuit/symmetry.py`, `electrical.py`, 730); the hash, the name and the
   canonical form (`circuit/canonical.py`, 200); and validation, with the
   floating gates (`circuit/validate.py`, `floating.py`, 880). Each is held to
   the Python on every block's circuit, the drawn ones too, whose packages the
   Rust canonicalizes and validates beside the Python. Done when a script's two
   actions run no Python and write the same bytes, and the generated module's
   finish is a second run of the program. The Python stays for what else builds
   or reads a circuit in Python: the drawn schematics, the benches'
   `Netlist.build`, the layout's reading of the symmetry and the sign-off's
   programs. So about 3,600 lines exist twice until those go, and the test that
   holds the two equal on every block's circuit stays with them.

## Step 2 in detail

Two MRs. 2a moves what Stick's front end and the host share into a crate of
their own and changes nothing that Stick does; 2b is the host: its message, its
crate and program, and their fixtures. Step 1's crate and 2a come before 2b.

### What the front ends share (2a)

The host reads a block's parameters as Stick's front end reads them, and renders
its errors as the front end renders its diagnostics. Both move out of
`stick_frontend` into the crate `frontend`, in `ledare/frontend/`, which Stick's
front end and the host depend on, and which depends on neither, nor on Ruff's
parser or the `starlark` crate:

- **`frontend::fields`:** a message's fields as its descriptor declares them,
  `fields(pool, full_name) -> Option<Vec<Field>>`, each `Field` its name, its
  number, buffa's `FieldKind`, whether it is required, and its `[default = ...]`
  as written. The two answers that buffa gives otherwise
  ([done/stick.md](done/stick.md), "The protobuf library") come from the raw
  `FileDescriptorProto`, as schema.rs read them: `raw_message` and `is_required`
  move here. And `length_nm(&DynamicMessage)`, a `ledare.Length` in nm, which
  was evaluate.rs's `length`, its four failures a `LengthError` (no value, not
  finite, no whole number of nm, beyond 64 bits) that each caller words.
- **`frontend::render(path, text, range, message)`:** `path:line:column:`, the
  message, then the line where the range starts and carets under the range on
  it, lines and columns from 1 and columns in characters: what was the body of
  `Diagnostic::render`.

Stick's `Schema` keeps its `Reading`, which it builds from `fields`, and its
`Diagnostic` keeps its variants, which it adds to the message before it calls
`render`. Done when Stick's front end, its expansion and `//framework_tests/...`
pass with every golden file unchanged.

*Rejected:* the host depending on `stick_frontend` (Ruff's parser and a layout's
checks in a schematic's program); a reading of the host's own (two readings of
`LEGACY_REQUIRED` and of defaults, where buffa answers otherwise, to keep
alike).

### The crate and its program (2b)

`ledare/schematic/procedural/` holds:

- `declarations.proto` ([The declarations](#the-declarations)), with
  `declarations_proto`, `declarations_py_pb2` and `declarations_rust_proto`,
  whose `deps` hold the circuit's crate, as it imports circuit.proto;
- the crate `procedural_schematic`, a `rust_library` on
  `@starlark_crates//:starlark`, `frontend`, `quantity_rust`,
  `circuit_rust_proto` and `declarations_rust_proto`, and on
  `@starlark_crates//:allocative`, whose trait `Allocative` every value of the
  host's own types implements, which starlark names and doesn't re-export; whose
  functions are `declare(&Inputs) -> Result<Declarations, Vec<Diagnostic>>`, the
  inputs being the script's name and text, the decoded parameters, which carry
  their descriptor pool, and the children's packages by field, each `Diagnostic`
  a range, none for the step bound's ([The bounds](#the-bounds)), a message and
  its callers' ranges, which `frontend::render` renders; and
  `describe(&Declarations) -> String`, a line for each port, part and intent,
  its fields in the proto's order and its place as `line:column`, its callers'
  after `via`, which the fixtures' golden file holds;
- the host, the program `script_declarations`, which step 4's action and step
  3's generator run:

```text
script_declarations --script=<script.star> --name=<the path that places name>
    --descriptors=<descriptor set> --message=<parameters message's full name>
    --parameters=<parameters.binpb>
    [--child=<field>=<schematic_circuit.binpb> ...]
    --output=<declarations.binpb>
```

- `--script` is the script, in UTF-8, and `--name` the path that its places and
  errors give, `blocks/cdac/cdac.star`, whose file's name without `.star` names
  the module.
- `--descriptors` and `--message` are the descriptor set of the block's protos
  and the full name of its parameters message, by which `--parameters`, the
  variant's parameters in binary, decodes.
- `--child` comes once for each field that the block's BUILD names in
  `children`: that child's circuit from its schematic, a binary
  `ledare.Package`.
- It writes a binary `ledare.procedural.Declarations` to `--output` and exits 0.
  Where the script fails, it writes nothing, prints each error at its place on
  stdout, as Stick's programs print their diagnostics, and exits 1. Where its
  inputs don't read (a flag missing or given twice, a file that can't be read, a
  descriptor set, parameters or a package that doesn't decode, a message that
  the set lacks, a package without its top module, a name whose stem is no
  module's name), it says so on stderr and exits 2.

Files in and a file out, as Stick's programs take theirs: the build writes each
input as a file, and the generator of step 3 writes them in a directory of its
own.

### The declarations

`declarations.proto`, proto3 as the framework's own protos are:

```proto
// The declarations of a schematic script, `<block>.star`, as its host
// writes them in one variant of its block: what the script's calls
// stated, each with its place
// (proposals/procedural_schematics.md, "The host"). They hold what the
// script stated, not what a PDK makes of it: a device's class by its name
// and its size as given, a preset unexpanded, and a pin left open as its
// net, marked so. The finish makes the circuit from them, the PDK's
// descriptor and the children's circuits.

syntax = "proto3";

package ledare.procedural;

import "ledare/circuit/circuit.proto";

message Declarations {
  // The module's base name, the script's file's name without `.star`,
  // which the finish names the module by, its content's hash after it.
  string module = 1;
  // The script's path, which the places are in: "blocks/cdac/cdac.star".
  string script = 2;
  // The ports in their stated order, the module's SPICE pins.
  repeated DeclaredPort ports = 3;
  // The call of `ports`.
  Place ports_place = 4;
  // The devices and instances, in the order of their calls.
  repeated Part parts = 5;
  // The intents, in the order of the list that `intents` took.
  repeated DeclaredIntent intents = 6;
}

message DeclaredPort {
  // The port as the circuit holds it: its name, direction, role, edge and
  // complement, as its word and keywords give them.
  ledare.Port port = 1;
  // `no_connect = True`: nothing in the module connects it.
  bool no_connect = 2;
  // The call of its word, `inp(...)`.
  Place place = 3;
}

message Part {
  string name = 1;
  Place place = 2;
  oneof part {
    Device device = 3;
    Instance instance = 4;
  }
}

message Device {
  enum Kind {
    KIND_UNSPECIFIED = 0;
    NMOS = 1;
    PMOS = 2;
    RESISTOR = 3;
    CAPACITOR = 4;
    DIODE = 5;
  }
  // The word that stated it.
  Kind kind = 1;
  // The PDK's class, by the name that its descriptor gives it: "core".
  string device_class = 2;
  // Each of its kind's pins, in their order: d, g, s and b; a, b and body;
  // a and b; a and c.
  repeated Pin pins = 3;
  // Its size as given, in nm. A MOSFET's width is its total width, which
  // the PDK splits into its fingers; a resistor's is unset where `w` is
  // None, for its class's own.
  optional int64 width_nm = 4;
  int64 length_nm = 5;
  // A MOSFET's; unset for the other kinds.
  optional int32 fingers = 6;
  // A MOSFET's, a resistor's and a capacitor's; unset for a diode.
  optional int32 multiplier = 7;
}

message Instance {
  // The field of the block's parameters whose child it places, as `child`
  // named it: "dac".
  string child = 1;
  // Each of the child's ports, in the child's order.
  repeated Pin pins = 2;
}

message Pin {
  // A device's pin, "d", or a child's port.
  string pin = 1;
  // Its net. A pin left open is on a net of its own: its part's name and
  // its pin's, "XC.outn", or the name that `no_connect` gave it.
  string net = 2;
  // Whether `no_connect()` left it open.
  bool open = 3;
}

message DeclaredIntent {
  Place place = 1;
  oneof intent {
    Preset precise_match = 2;
    Preset moderate_match = 3;
    Preset minimal_match = 4;
    Pair symmetric = 5;
    ParasiticSymmetry parasitic_symmetry = 6;
    AgingCritical aging_critical = 7;
  }
}

// A matching preset as stated, unexpanded: the finish expands it.
message Preset {
  repeated string members = 1;
  // `electrical`: the electrical intents in place of the preset's, by
  // their names in snake case, "wiring_drop_match"; unset for the preset's
  // own, and empty for none.
  Names electrical = 2;
  // `without`: the preset's geometric intents that it leaves out, by their
  // names in snake case, "end_dummies".
  repeated string without = 3;
}

message Names {
  repeated string names = 1;
}

message Pair {
  string a = 1;
  string b = 2;
}

message ParasiticSymmetry {
  repeated string nets = 1;
  bool capacitance = 2;
  bool resistance = 3;
  repeated Pair exclude_capacitances = 4;
}

message AgingCritical {
  string device = 1;
}

// Where a declaration stands: the call that made it, and the calls of the
// script's own functions that made that call, the innermost first; none
// for a call at the top level, or in a `for` or an `if` there.
message Place {
  Span call = 1;
  repeated Span callers = 2;
}

// A range of the script: lines and columns from 1, columns in characters,
// as an editor and the rendered errors count them; the end is past its
// last character.
message Span {
  uint32 line = 1;
  uint32 column = 2;
  uint32 end_line = 3;
  uint32 end_column = 4;
}
```

A port is circuit.proto's own `Port`, so the finish gives the circuit what the
script stated, and a word's direction and role are written once, in the host. A
place is a line and a column, which the finish renders from the script's text as
the host renders one from its offsets. The parts are one list, devices and
instances in the order of their calls, so that the finish fails on the first
that the script stated; the circuit's canonical form sorts them by name.

### The interpreter

The host evaluates a script with the `starlark` crate, 0.14.2:

- **The dialect:**
  `Dialect { enable_top_level_stmt: true, enable_load: false, enable_types: DialectTypes::Disable, enable_f_strings: false, ..Dialect::Standard }`:
  the standard's `def` and `lambda`, statements at the top level, and no `load`
  or type annotations ([Decided](#decided), 1); no f-strings, which take a bare
  name only (`f"{x}"`) and would be a second way to format beside `%`; and the
  standard's parameters in a script's functions, with no `*` for keywords alone
  and no `/`. `while`, as `class`, is a word that the crate reserves.
- **The words:** `GlobalsBuilder::standard()`, Starlark's specified functions
  (`len`, `range`, `enumerate`, `zip`, `sorted`, `fail`, ...) and none of the
  crate's extensions (`LibraryExtension`): no `print`, which would write to an
  action's stderr, which Bazel shows for every action, and no `struct`, `json`
  or `debug`. The host's words are `#[starlark_module]` functions, added with
  `.with(...)`, the intents' too, bare as the ports' are.
- **The state:** a `Host`, which the evaluator's `extra` holds
  (`ProvidesStaticType`), with the inputs and a `RefCell<Recorder>`. A word
  reads it with `eval.extra`'s `downcast_ref`, as the crate's own example
  records into a store: one that declares appends to the recorder, and one that
  reads, as `p()` and `child()`, reads the inputs.
- **The run:** `AstModule::parse(name, text, &dialect)`; in
  `Module::with_temp_heap`, an `Evaluator::new(&module)` with `extra` set and
  the bounds set ([The bounds](#the-bounds)), and `eval_module(ast, &globals)`;
  then the module's checks on the recorder, which then becomes the
  `Declarations`.
- **Frozen values:** none. A value lives on the module's heap, which
  `with_temp_heap` drops when its closure returns. Within the closure a host
  could read the script's values after the run, `eval_module`'s result and
  `Module::get`'s; only one kept past the closure would need the module frozen
  (`Module::freeze`) and read as a `FrozenValue`. The host reads none. Each word
  copies what it records, as Rust data, at its call, so that a list that a
  script changes after it has given it changes no declaration. The values that
  the host gives a script, the parameters' messages, a quantity, a child, a
  port, an intent and a pin left open, are of the host's own types
  (`StarlarkValue`s, whose `type()` is `message`, `quantity`, `child`, `port`,
  `intent` and `no_connect`), allocated on the module's heap, holding Rust data:
  `Arc`s of the inputs' readings, which a word reads back by downcasting the
  value that it is given.
- **Places:** a word reads its call's place from `eval.call_stack()`: the top
  frame is the word's own, located at its call, and the frames below it, but the
  module's, are the calls of the script's own functions that made it, the
  innermost first, a call that the crate inlined among them. An error that the
  crate raises carries the same, `Error::span()` and `Error::call_stack()`, but
  the step bound's, which has no place ([The bounds](#the-bounds)); one that a
  word returns is located at the word's call by the evaluator.

### The reading of `p()`, `value_in` and `child`

**`p()`** gives the parameters message, which the host reads whole at the first
call of `p()`, by `frontend::fields`; each later call gives the same reading. A
message is a value of the host's whose attributes are its fields that read, and
`dir()` lists them:

| The field | Reads as |
| -- | -- |
| `int32`, `int64`, `uint32` | an int; unset, its default, or 0 |
| `bool` | a bool; unset, its default, or False |
| `string` | a str; unset, its default, or "" |
| An enum | its value's name in lower case, a str; unset, its default's, or its first value's |
| `double` | a float; unset, its default, or 0.0 |
| `ledare.Length` | an int of nm; unset, None |
| `ledare.Quantity` | a quantity, which `value_in` reads; unset and not required, None |
| Another message | a message; unset, None, or, where it is required, one with no field set, as Python reads it |
| A repeated field | a list, a new one at each reading, each element read as a field of its type |
| `ledare.Ratio`, a map, any other scalar | no reading: the message has no such attribute |

Where the parameters don't read, `p()`'s call fails at its place, naming the
field's path as Stick's evaluation does: a length that holds no value or no
whole number of nm (`frontend::length_nm`), and an enum's number that its enum
doesn't name. A required field is never unset in a block's built parameters,
which the build holds to `LEGACY_REQUIRED`. A field with no reading fails as a
field that the message lacks does, at its reading, in the crate's words,
`` Object of type `message` has no attribute `ratio`  ``: an attribute of a
value can't fail with words of its own (`StarlarkValue::get_attr` gives an
`Option`), and refusing the field at `p()` would refuse a block whose script
never reads it.

**`value_in(quantity, unit)`** gives a quantity of `p()` in a unit as a float,
by the quantity crate's `convert`, as Python's `value_in` does: it refuses a
value that isn't a quantity, one without its value or its unit, a unit that the
registry doesn't read and one of another dimension, in the crate's words, after
`` `value_in`: ``.

**`child(field)`** gives the child that the block's BUILD names for that field
of its parameters: the circuit that `--child` gives. A child is a value of the
host's whose one attribute, `ports`, is a list of its module's ports, in their
order, each a `struct` (the crate's `AllocStruct`) of `name`; `direction`,
`"input"`, `"output"` or `"inout"`; `role`, `"signal"`, `"supply"`, `"ground"`,
`"bias"` or `"clock"`; `edge`, None or `"top"`, `"bottom"`, `"left"` or
`"right"`; and `complement`, None or a port's name. A field that `--child`
doesn't give fails at the call.

### The words

| Word | By position | By keyword | Gives |
| -- | -- | -- | -- |
| `p()` |  |  | the parameters' message |
| `value_in` | a quantity, a unit |  | a float |
| `child` | a field's name |  | a child |
| `ports` | a list of ports |  | None |
| `intents` | a list of intents |  | None |
| `inp`, `out`, `inout`, `supply`, `ground`, `bias` | the port's name | `edge = None`, `no_connect = False` | a port |
| `clock` | the port's name | `edge = None`, `complement = None`, `no_connect = False` | a port |
| `nmos`, `pmos` | the part's name, its class | `d`, `g`, `s`, `b`; `w`, `l`, `fingers = 1`, `multiplier = 1`, or `size` | None |
| `resistor` | the part's name, its class | `a`, `b`, `body`; `l`, `w = None`, `multiplier = 1` | None |
| `capacitor` | the part's name, its class | `a`, `b`; `w`, `l`, `multiplier = 1` | None |
| `diode` | the part's name, its class | `a`, `c`; `w`, `l` | None |
| `instance` | the part's name, a child | each of the child's ports | None |
| `no_connect` | a net's name, optional, None for none |  | a pin left open |
| `precise_match`, `moderate_match`, `minimal_match` | a list of parts' names | `electrical = None`, `without = []` | an intent |
| `unit_devices`, `common_centroid` and each other group property | a list of parts' names |  | an intent |
| `symmetric`, `mirrored` | two parts' names |  | an intent |
| `parasitic_symmetry` |  | `nets = []`, `capacitance = True`, `resistance = True`, `exclude_capacitances = []` | an intent |
| `sensitive`, `aggressor`, `speed_critical`, `resistance_critical` | a net's name |  | an intent |
| `aging_critical` | a MOSFET's name |  | an intent |
| `forward_biased` | a MOSFET's name, `"d"` or `"s"` | `why` | an intent |
| `dummy_switch` | the dummy's name | `switch`, `node`, `ratio`, an int or a pair of ints | an intent |

- What a word takes by position it takes by position alone
  (`#[starlark(require = pos)]`), and what it takes by keyword by keyword alone,
  as its `**kwargs` (`#[starlark(kwargs)]`), so that a pin without its keyword
  is an error, as today. Every word takes `**kwargs`, one that takes no keyword
  too, and the host checks them against those that the word takes, a device's
  pins and sizes, a child's ports, a port's `edge`, an intent's, or none, so
  that it words a keyword unknown or left out itself:
  `` `p` takes no `x`: it takes no keywords ``. A positional argument given by
  keyword is one that the call lacks, which the crate words.
- The host takes each argument as a `Value` and checks its type itself, so that
  every refusal of an argument is in its words; the crate words a call's arity
  alone, a positional argument too many or left out.
- A name, a class, an `edge`, a `complement`, a unit and an intent's names are
  strs, and an intent's members, nets and `without` lists of strs;
  `exclude_capacitances` is a list of pairs, each a tuple or a list of two nets.
  `electrical` is None, for the preset's own, or a list of names.
- A pin is a net's name, a str, or `no_connect()`'s value; None is refused
  ([Not chosen](#not-chosen)).
- `w` and `l` are ints of nm, as `p()` reads a length, and `fingers` and
  `multiplier` ints. `size` is a message of `p()` whose type is
  `ledare.MosfetSize`, in place of `w`, `l`, `fingers` and `multiplier`, none of
  which a call with `size` gives: `nmos_of(size)` is
  `nmos(w = size.w, l = size.l, fingers = size.fingers, multiplier = size.multiplier)`,
  which the declaration then holds.
- Each word records:
  - a port word gives a port, which states nothing until `ports` takes it, and
    notes the value as given, which the module's checks find untaken where no
    `ports` takes it: `inp` an input signal, `out` an output signal, `inout` an
    inout signal, `supply` an inout supply, `ground` an inout ground, `bias` an
    input bias and `clock` an input clock, as `ledare.schematic.schematic`'s;
    `edge` as `Port.Edge`'s value of its name in upper case; `complement` its
    name, or "" for None; its call's place;
  - `ports` records its list's ports, in order, as `DeclaredPort`s, and its own
    place as `ports_place`, and notes each value taken;
  - a device word records a `Part` with a `Device`: its kind, its class, its
    pins in its kind's order, `width_nm` from `w` or `size`'s `w`, unset for a
    resistor's None, `length_nm` from `l`, and `fingers` and `multiplier` as
    given or their defaults, or `size`'s;
  - `instance` records a `Part` with an `Instance`: the child's field and its
    pins in the child's order;
  - an intent word gives an intent, its word's name and its arguments as given
    and its call's place, which states nothing until `intents` takes it, and
    notes the value as given, as a port word does: so
    `saved = symmetric("R1", "R2")` alone is an error at its call after the run;
  - `intents` records its list's intents, in order, each as a `DeclaredIntent`
    of its word's name at its word's place, and notes each value taken.

### Nets left open and the nets' rule

A net is a str, and exists by being named, as [Nets](#nets) says. A net left
open is `no_connect()` in a pin's place, which the pin's `Pin` records with
`open`, on a net of its own: `<part>.<pin>`, `XC.outn`, as a drawing names an
unlabelled net, or the name that `no_connect("spare")` gives it;
`no_connect(None)` is `no_connect()`. A port that nothing in the module connects
is `no_connect = True` on its word. A net's name is a letter or `_`, then
letters, digits, `_`, `.`, `[` and `]`, as validation holds it (`_NET` in
ledare/circuit/validate.py), and a part's or a port's a letter or `_`, then
letters, digits and `_` (`_NAME` in ledare/schematic/schematic.py).

The nets' rule is the host's, after the run, on the declarations: every net that
is no port is on two pins at least, every port's net on one at least but one
that is `no_connect = True`, which is on none, and every net left open on its
own pin alone. It is the rule that step 1b gives `Netlist.build`, which the
finish then meets; the host's check gives each failure its place.

### The checks and their errors

A word whose call fails stops the run there, as an error of Starlark's own does,
so one error of the run is reported. After a run that completes, the module's
checks report every failure, in the order of the text. Each error is rendered by
`frontend::render`: the place of the call that made it, the message, the call's
line with carets under it, and then each caller's place, line and carets, the
innermost first, with the message `called here`:

```text
blocks/x/x.star:9:5: the net `tpo` is on one pin, `b` of `C3`, and a net that is no port is on two pins at least; the nearest of the module's nets is `top`. A pin left open is `no_connect()`.
    capacitor("C3", "mim", a = "top", b = "tpo", w = 5000, l = 5000)
    ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
blocks/x/x.star:14:1: called here
bit(3)
^^^^^^
```

At a call, the call fails:

| What fails | Its words |
| -- | -- |
| `ports` called again | `` `ports` is called once, and was at line 5 `` |
| `intents` called again | `` `intents` is called once at most, and was at line 30 `` |
| `intents` holding what is no intent, at its index | `` `intents` holds a list at index 1: a list of intents, as `symmetric("a", "b")` gives one `` |
| `intents` holding one intent twice, the same value | `` `intents` holds the `symmetric` of line 7 at index 0 and again at 2: each intent is stated once `` |
| A part's name stated twice | `` the part `C3` is stated twice, first at line 12 `` |
| A port's name stated twice, at the second port's call | `` the port `top` is stated twice, first at line 6 `` |
| A name of the wrong form | `` `3a` is no part's name: a letter or `_`, then letters, digits and `_` `` |
| A keyword that the word doesn't take | `` `capacitor` takes no `c`: its pins are `a` and `b`, and its size `w`, `l` and `multiplier` `` |
| A port that the child lacks | `` the child `dac` has no port `topp`: its ports are `top`, `b0`, `b1`, `bd` and `vss` `` |
| A pin left out | `` `nmos` takes `b = `, which is left out ``; `` the port `vss` of the child `dac` is left out: each port of a child is on a net, or `no_connect()` `` |
| A pin that is neither a str nor `no_connect()` | `` `b` is None: a pin is a net's name, or `no_connect()` for one left open `` |
| A size of the wrong type, or both kinds of size | `` `w` is a float: a size is an int of nm, as `p()` reads a length ``; `` `size` is in place of `w`, `l`, `fingers` and `multiplier`, and the call gives `w` too `` |
| A number beyond its field | `` `multiplier` is 4294967296, beyond the 32 bits that a circuit holds `` |
| An argument of another wrong type | `` `members` is a str: a list of parts' names `` |
| A child that the BUILD doesn't name | `` the block's BUILD names no child `x`: its `children` are `comparator` and `dac` `` |
| `instance` of what isn't a child | `` `instance` places a child, `child("...")`, not a str `` |
| `value_in` that doesn't convert | `` `value_in`: `` and the quantity crate's words |
| `p()` on parameters that don't read | `` `p().unit_width` is 0.0005 µm, which is no whole number of nm `` |

After the run, at the place of what fails:

| What fails | Where | Its words |
| -- | -- | -- |
| No `ports` | the end of the text | `` the script states no ports: `ports([...])` is called once `` |
| A net that is no port, on one pin | the part | as above; the nearest net is the module's net fewest single-character edits from it, the first by name of those, given where it is two edits or fewer, of the nets that no pin left open is on, as a pin can't join one |
| A port on no pin | the port's word | `` the port `vss` is on no pin: a port that nothing in the module connects is `no_connect = True` `` |
| A port `no_connect = True` that a pin is on | the port's word | `` the port `vss` is `no_connect = True`, but `b` of `M1` is on it `` |
| A net left open that another pin or a port is on | the part | `` `no_connect("spare")` leaves `c` of `D1` open on `spare`, which `b` of `R1` is on too: a net left open is a net of its own `` |
| A port that no `ports` took | the port's word | `` the port `spare` is in no `ports([...])`: a port's word states nothing until `ports` takes its value `` |
| An intent that no `intents` took | the intent's word | `` the `symmetric` intent is in no `intents([...])`: an intent's word states nothing until `intents` takes its value `` |
| A name in an intent that is no part, or no net | the intent's word | `` `symmetric` names `XQ`, which is no part of the module `` |

The crate's own errors, a syntax error, a name that nothing binds, an operator
on values that it doesn't take, an attribute that a value lacks, a call's arity
and `fail`'s, keep its words (`ErrorKind`'s, without its diagnostic) and stand
at their places, rendered alike. An intent's names are the host's to check, as
validation reads them without a place; whether `without` and `electrical` name
intents of the preset is the finish's, which knows the presets.

### The bounds

- **Depth:** `set_max_callstack_size(50)`, the crate's default
  (`DEFAULT_STACK_SIZE`), set so that an upgrade that changed the default would
  change no script's outcome. The stack holds the module's frame and a frame for
  each call that hasn't returned, the words' and the script's functions', so a
  script's calls nest 49 deep at most. Past it the crate raises a
  `StackOverflow` at the call, which the host words
  `the script's calls nest deeper than 49, the host's bound`.
- **Steps:** `set_max_tick_count(1_000_000)`. A tick is a call or a turn of a
  loop, a comprehension's included, which the crate counts, and checks every
  1,000 ticks and when the module's run ends, so a script that passes the bound
  stops within 1,000 steps of it, the same in every run. The error has no place:
  `eval_module` checks the count again after a run that the bound stopped, and
  that check's error, which carries no span, replaces the run's own
  (`src/eval.rs`, `eval_module`; `src/eval/runtime/evaluator.rs`). So the host
  renders it at no place, as the finish renders validation's
  ([Errors at the script's places](#errors-at-the-scripts-places)):
  `blocks/cdac/cdac.star: the script takes more than 1000000 steps, the host's bound: a step is a call or a turn of a loop`.
  What a function of Starlark's does in Rust, as `sorted`, is its call's one
  step. The host tells it from the crate's other errors by the evaluator's count
  (`get_total_tick_count`), as the crate's error for it is of a type private to
  the crate. Counted from their generators' calls and loops, each of the five
  scripts takes under two hundred steps, and an array of 1,024 unit devices, a
  call each, a few thousand.
- **Memory:** no bound. The crate checks one only every 1,000 ticks and calls
  its measure of a run no stable API, so a figure that passes a script on one
  version could fail it on the next; a script that allocates without end fails
  as a process that runs out of memory does.
- No clock and no cancellation (`set_check_cancelled`), so the outcome is a
  function of the inputs; and no per-statement hook (`before_stmt_for_dap`,
  public for debuggers), which would instrument every statement where the tick
  count costs nothing.

### The fixtures

As Stick's front end's ([done/stick.md](done/stick.md), step 2):

- `fixtures/*.star`, the scripts, each named for its case, which
  `.gitattributes` leaves out of `//:format` and its lint, as some don't parse
  or break the lint's rules on purpose;
- `procedural_test.proto`, `ledare.procedural_test.ProceduralTestParameters`, an
  edition 2023 message with a field of each kind of the table above, set and
  unset, required and not, with defaults, and two child fields, `left` and
  `right`;
- `fixtures/parameters.txtpb`, the parameters that every fixture reads, and
  `fixtures/<case>.txtpb` beside a fixture that reads others, each encoded to
  binary by protoc in a genrule, as Stick's variant fixtures are;
- `fixtures/children/left.txtpb` and `right.txtpb`, two `ledare.Package`s
  written by hand, encoded alike, which every fixture is given as its children;
- `fixtures_golden.txt`: for each fixture, `== <case>.star` and then what
  `declare` gives, the declarations as `describe` writes them or each error
  rendered at its place;
- `fixtures_test.rs`, which `bazel run ... -- --update` writes the golden file
  with.

The cases: every word, with its keywords and defaults; declarations in a `for`,
an `if`, a comprehension and a function of the script's, with their callers'
places; `p()`'s reading of each kind of field, set and unset, and of fields that
don't read; `value_in`; every check of the two tables above, a fixture each; the
crate's own errors (syntax, `load`, an annotation, an f-string, `print`,
`while`, a name that nothing binds, `fail`); and each bound, the steps' twice: a
script that the check every 1,000 ticks stops, in a loop, and one that passes
the bound by fewer than 1,000 steps, which only the check at the run's end
finds. Beside them, `script_declarations_test` runs the program on a fixture
that reads and on one that fails, and with inputs that don't read: its outputs
and its exit codes, 0, 1 and 2.

Done when the fixtures hold every case, and `bazel test //ledare/...` and
`//framework_tests/...` pass.

## Step 3 in detail

One MR, after 1b: the finish, the generator of a script and its fixture. No
build rule changes.

### The finish's replay

`ledare/schematic/procedural/finish.py`, the `py_library` `finish`:

```python
def finish(
    declarations: declarations_pb2.Declarations,
    text: str,
    pdk: Pdk,
    children: Mapping[str, Block],
) -> Block:
```

`text` is the script's, which places are rendered from, and `children` the child
of each field that an instance names, as `Block`s. It replays the declarations
on a `Netlist`, in their order:

| Declaration | Replayed as |
| -- | -- |
| `nmos`, `pmos` | `pdk.device_class(cls).nmos(w=width_nm, l=length_nm, fingers=fingers, multiplier=multiplier)`, or `.pmos(...)` |
| `resistor` | `pdk.resistor_class(cls).resistor(l=length_nm, w=width_nm, multiplier=multiplier)`, `w` None where `width_nm` is unset |
| `capacitor` | `pdk.capacitor_class(cls).capacitor(w=width_nm, l=length_nm, multiplier=multiplier)` |
| `diode` | `pdk.diode_class(cls).diode(w=width_nm, l=length_nm)` |
| `instance` | the child's `Block`, `children[child]` |
| Each part | `netlist.place(name, part, {pin.pin: pin.net for pin in pins})` |
| A pin left open, a port `no_connect = True` | `no_connect()`, or `no_connect(name)` where the script named it, in the pin's place; the port's helper with `no_connect=True` |
| `precise_match`, `moderate_match`, `minimal_match` | `netlist.add_intents(*precise_match(members, ...))`: `electrical`, where set, each name's value, `WiringDropMatch()` for `wiring_drop_match` and `EqualCouplingPerUnit()` for `equal_coupling_per_unit`, and left to the preset's where unset; `without`, each name's class, the geometric intent whose class's name in snake case it is, of intents.py's list of them, which becomes public (`GEOMETRIC`) |
| `symmetric` | `Symmetric((a, b))` |
| `parasitic_symmetry` | `ParasiticSymmetry(nets=..., capacitance=..., resistance=..., exclude_capacitances=...)`, tuples of what the proto holds |
| `aging_critical` | `AgingCritical(device)` |
| The module | `netlist.build(declarations.module, ports)`, each port a `PortSpec` of its `Port`'s fields, its edge by name |

Each part's size passes through the class's checks of its size and the grid, and
each preset through `_match`'s, so that nothing is written twice. Intents carry
their sources as Python's do (`precise_match`, or the class's name), outside the
circuit's hash.

### Errors at the script's places

`ScriptError`, a `SchematicError`, whose message is rendered as the host's are:
`path:line:column:`, the message, the line and carets, then each caller with
`called here`. The finish raises it for:

- a `PdkError` or a `SchematicError` of a part's class, its size or its
  placement, and the `ValueError` of a preset's `_match`, or of a name in
  `without` or `electrical` that isn't one of the preset's, at the place of the
  declaration that made it, in the error's own words: the PDK's names the class
  and the size, `gf180mcuD has no capacitor class 'mimm' (mim)`;
- validation's `CircuitError`, which `netlist.build` raises on the module whole,
  at no place: `blocks/cdac/cdac.star:` and its problems, which name the parts,
  nets and intents. Floating gates, a matched group of parts of two kinds and a
  pair that is no symmetry are among them. So too the `SchematicError` of the
  nets' rule, which `netlist.build` raises on the module whole and the host has
  checked already, at its places, so that the finish meets it only on
  declarations that aren't the host's.

A declaration that names a child that `children` lacks is a `ValueError` of the
caller's, which gave the finish other children than the host.

### The generator of a script

`ledare/schematic/procedural/script.py`, the `py_library` `script`:

```python
class ScriptGenerator(Generator[P]):
    def __init__(
        self,
        name: str,
        parameters_type: type[P],
        *,
        module: str,
        script: str,
        text: str,
        children: Mapping[str, Generator[Any]],
        host: str,
    ) -> None:
```

A `Generator`, so that it is cached and checked as any generator, and
`Generator.module` is `module`, the generated module's, by which a parent's
children test tells the block's own code from another's. `script` is the path
that places name, `text` the script, `children` the generator of each field that
the BUILD names, and `host` the host's path in the runfiles,
`_main/ledare/schematic/procedural/script_declarations`, found with
`python.runfiles` as drawing.py finds its parser. Its build:

1. builds each child, `generator(getattr(parameters, field), pdk)`;
2. in a `tempfile.TemporaryDirectory`, as `DiagramLayout` writes a variant's
   files, writes the script; the descriptor set of `parameters_type`'s file and
   of every file that it imports, each after what it imports, by `CopyToProto`,
   as ledare/spec/measurements/program.py's `_add_files` writes one for the
   measurements' programs, which moves to `ledare/descriptor_set.py` for both;
   the parameters, `SerializeToString(deterministic=True)`; and each child's
   package;
3. runs the host on them, `--message` being `parameters_type`'s full name: exit
   1 raises `ScriptError` with what it printed, and any other exit but 0 a
   `RuntimeError` with its stderr;
4. returns `finish(declarations, text, pdk, children)`, the children placed as
   the `Block`s that their generators built, which carry their origin for the
   children test.

The process is Ledare's, a deterministic function of its input run from the
runfiles, as the lowering's program is (decisions/blocks.md, "Strict scope,
enforced by the build").

### The fixture

`ledare/tests/script_test/`, a test of Ledare with a fixture of its own:

- `alike.proto`: `AlikeParameters` and `ChildParameters`, with the sizes, counts
  and a quantity that the two generators read, and a child field;
- `alike.star` and `alike.py`, one circuit as a script and as a `@generator`
  named `alike`, so that their modules share a name, and in `alike.py` the
  child's `@generator`, which both place;
- `alike_test.py`, which builds a `ScriptGenerator` of `alike.star`, its text
  read from the runfiles, at two sizes, a small and a large, each on both PDKs,
  and holds its package, `SerializeToString(deterministic=True)`, to the
  `@generator`'s, byte for byte, and its `describe_intents()` to theirs.

The circuit states every word of the format and validates on both PDKs: ports of
every word, an edge and a clock's complement, and a port `no_connect = True`; an
NMOS of `w` and `l`, with fingers and a multiplier, and a PMOS of `size`; a
resistor with `w` and one without; a capacitor; a diode; an instance of the
child with a pin left open; and the six intents, a preset with `electrical` and
with `without`. The large size has more units, so that its loops take other
turns. Beside it, in the package of the code that they test,
`ledare/schematic/procedural/`, `finish_test.py` holds each error of the finish
to its place, from declarations that it writes itself, and `script_test.py`
holds the generator's: the host's errors and the finish's as a `ScriptError`,
the children built at their fields, and the cache, with scripts of its own on
the host's fixtures' parameters (`ProceduralTestParameters`).

Done when `//ledare/tests/script_test:alike_test`,
`//ledare/schematic/procedural:finish_test` and `:script_test` pass.

## Step 4 in detail

One MR: the rules, the actions, the generated module, the fixture block and the
docs, without a port.

### The BUILD's side

```starlark
ledare_block(
    name = "cdac",
    srcs = [
        "cdac_bench.py",
        "cdac_spec.py",
    ],
    parameters_type = "blocks.cdac.CdacParameters",
    schematic = "cdac.star",
    ...
)
```

`ledare_block` takes `schematic`, a script in the block's package, and
`parameters_type`, its parameters message's full name, and `generator` becomes
optional. `schematic_problems` (ledare/schematic/procedural/script.bzl), which
the macro fails with when the BUILD file loads, refuses:

- both `generator` and `schematic`, and neither:
  `` generator and schematic: cdac names both; its schematic is a script, `schematic = "cdac.star"`, or Python's, `generator = "cdac:cdac"` ``;
- a `schematic` of another extension, or not in the package: a schematic of code
  is a script, `<name>.star`; a later format is another extension of the same
  attribute ([The build](#the-build));
- a script whose file's name without `.star` is no module's name, a letter then
  letters, digits and `_`, and no keyword of Python's, nor a name that the
  generated module imports, `ScriptGenerator` or the parameters' class, which
  its generator would hide (the generated module's writer refuses them too);
- `parameters_type` without `schematic`, whose generator's decorator names its
  class, and `schematic` without it;
- a file of `srcs` or `layout_py_srcs` of the generated module's name,
  `cdac.py`.

The script is among the files that the package exports to the block's own
targets, as a stick diagram is, and `children` names what `child()` reads. A
variant of the block, `ledare_variant`, has its block's script at its own
parameters, as it has its block's generator.

### What the block's provider holds

- **`script`**, a new field of LedareBlockInfo: for a block whose schematic is a
  script, a struct of `file`, the script; `descriptors`,
  `name_parameters_descriptors`; and `parameters_type`. None for a block whose
  schematic is Python's; a variant's is its block's.
- **`generator`** is the generated module's, `blocks.cdac.cdac:cdac`, so the
  programs that take it, the merger, the encoder, the children test, the sweep,
  the spec checks' runner and the layout's checks, change nothing.
  `_drawer_reference` keeps it too: a tool that draws a diagram block whose
  schematic is a script builds the schematic through it.
- **`circuit_writer`** is None for a script's block, as no action runs it.
- **A child's `circuits`**, beside its `cells` in `children`: a dict from each
  of its processes to the File of its circuit from its schematic.

### The actions

`_schematic_circuit` (ledare/ledare.bzl) makes, for a block or variant whose
`script` is set, two actions in place of the circuit writer's, which
`script_circuit_actions` in script.bzl builds:

| Action | Command line | Reads | Writes |
| -- | -- | -- | -- |
| The host's, `LedareScriptDeclarations` | `script_declarations --script --name --descriptors --message --parameters --child... --output` | the script, `name_parameters_descriptors.binpb`, `name_<pdk>_parameters.binpb`, each child's `name_<pdk>_schematic_circuit.binpb` | `name_<pdk>_declarations.binpb` |
| The finish's, `LedareScriptCircuit` | `script_circuit --declarations --script --pdk-descriptor --child... --circuit --images` | the declarations, the script, the PDK's descriptor (`//ledare/pdk:<pdk>_descriptor_binpb`), each child's `name_<pdk>_schematic_circuit.binpb` | `name_<pdk>_schematic_circuit.binpb`, `name_<pdk>_net_images.binpb` |

- The host is `//ledare/schematic/procedural:script_declarations`, in the exec
  configuration; `--name` is the script's short path, `--message`
  `parameters_type`, and `--child` each `<field>=<path>`.
- The finish's program is `//ledare/schematic/procedural:script_circuit`, a
  `py_binary` of `script_circuit.py`, whose `main` decodes the declarations, the
  PDK's descriptor (`Pdk(pdk_pb2.Pdk.FromString(...))`) and each child's package
  (`Block(package)`), calls `finish`, and writes the package canonical and the
  images that `images` of ledare/schematic_circuit.py gives. A `ScriptError` is
  printed without its traceback and exits 1. It runs as `single_cpu_action`, as
  the circuit writer does, which it replaces for a script's block.
- The rule takes `parameters_binary`, the block's or variant's
  `name_<pdk>_parameters_binary`, and `pdk_descriptor`, which the macros give,
  each PDK's by the PDK's name, as `block_layout`'s are given. Its default
  output stays the circuit and the images; the declarations are its
  `declarations` output group.
- A failing action names its target, `name_<pdk>_schematic_circuit`, so its
  block and process, in Bazel's line, and prints the errors at their places.

### The children's circuits

Every block and variant has `name_schematic_circuits`, a rule beside
`name_cells` (`_block_circuits`, ledare/ledare.bzl), which gathers its
`name_<pdk>_schematic_circuit` on each of its processes. A block whose schematic
is a script takes its children's in `_block`'s `children_circuits`, and
`_children_of` gives each child's as `circuits`, so that a variant of the parent
has them from the block's provider, as it has their cells. A block of Python
takes none, so its `name` builds no child's circuit.

### `name_parameters_descriptors`

A block with a script has it, as one with a stick diagram has it. Its descriptor
set is gathered from the block's `deps` and children, not from `name_code`,
which holds the generated module that is written from it. A block with a diagram
and no script keeps it from `name_code`, so its actions' inputs stay the same
bytes.

### The generated module

`name_generated_module`, a rule of script.bzl, runs
`//ledare/schematic/procedural:generated_module`, a `py_binary` of
`generated_module.py`, once per block, and writes `<stem>.py`, the script's
file's name with `.py`, in the block's package:

```text
generated_module --script=<script.star> --name=<blocks/cdac/cdac.star>
    --descriptors=<name_parameters_descriptors.binpb> --message=<parameters_type>
    --block=<label> [--child=<field>=<module:function> ...]
    --host=<the host's path in the runfiles> --output=<cdac.py>
```

The module is `--name` without `.star`, `/` as `.`: `blocks.cdac.cdac`. The
program finds the file of the descriptor set that defines the message,
`blocks/cdac/cdac.proto`, whose Python module is `blocks.cdac.cdac_pb2`, as
protoc names it, and fails on a message that the set lacks or that another
message holds, which no block's parameters message is. The rule gives it each
child's generator from the child's provider, and the host's runfiles path, which
`_rlocationpath` gives of the host. `name_code` and `name_schematic_code` take
the module in their `srcs`, `//ledare/schematic/procedural:script` in their
`deps` and the host in their `data`, so the block's code imports it as it
imported the block's generator. Its contents, the cdac's:

```python
"""The schematic of //blocks/cdac:cdac, its script cdac.star, as a
generator, for the Python that imports one: the block's layout, bench and
tests. ledare/schematic/procedural/generated_module.py writes it in the
build: edit the script."""

from blocks.cdac.cdac_pb2 import CdacParameters
from ledare.schematic.procedural.script import ScriptGenerator

cdac: ScriptGenerator[CdacParameters] = ScriptGenerator(
    "cdac",
    CdacParameters,
    module="blocks.cdac.cdac",
    script="blocks/cdac/cdac.star",
    text='# blocks/cdac/cdac.star\n"""The binary-weighted ...',
    children={},
    host="_main/ledare/schematic/procedural/script_declarations",
)
```

`text` is the script whole, as Python's `repr` writes a str. A parent's module
imports each child's generator under its field's name, `as _dac`, in the order
of the fields, and gives them as
`children={"comparator": _comparator, "dac": _dac}`. Ruff's aspect leaves a
generated file alone; ty checks it, through the block's code, as
`ScriptGenerator[CdacParameters]`.

The module's runfiles carry the host, so an edit of the host, or of the finish's
Python, reruns the actions of the programs that import a script's block, its
layout's among them, as an edit of ledare/schematic does today; what they write
is the same bytes, so nothing after them reruns.

### The tests and the fixture block

- **`name_generated_module_test`,** which `ledare_block` makes for a block with
  a script: on each of its processes, the circuit that the generated module
  builds from the block's parameters library, byte for byte the one that the
  actions wrote, `name_<pdk>_schematic_circuit.binpb`. Its program is
  `ledare/schematic/procedural/generated_module_circuits.py`, the `py_test`'s
  `main`, given the files in `args`.
- **`//ledare/tests/script_block_test`,** a fixture package, `testonly`:
  - `scripted`, a block of a script, `scripted.star`, on both PDKs: a chain of
    `units` resistors of `poly_high` from `vin` to `out`, their bodies on `vss`,
    and `moderate_match` over them, with a spec of no simulation that holds what
    its circuit has, as variant_test's `unlaid` does;
  - `scripted_long`, a `ledare_variant` of it with more units;
  - `placing`, a block of a script, `placing.star`, which places
    `child("scripted")` `p().copies` times in series, two, and reads its ports,
    its `children` `{"scripted": ":scripted"}`, with a spec alike;
  - `placing_three`, a `ledare_variant` of it with three copies, which takes its
    children's circuits from `placing`'s provider, as a variant takes their
    cells ([The children's circuits](#the-childrens-circuits));
  - `block_info_test` of `scripted`'s, `placing`'s and `placing_three`'s
    LedareBlockInfo: `script`, `generator` and the children's `circuits`;
  - `placing_circuit_test`, which reads `placing`'s and `placing_three`'s
    `name_<pdk>_schematic_circuit.binpb`: each package holds the child's module,
    the instances on their nets; and `scripted_long_circuit_test`, the variant's
    circuit held to the generated module's at its parameters. The macro makes
    each block's children, purity and generated module tests; the parent's
    children test builds it through its generated module, whose child is the
    child's. The generated module test is tagged as a check of its own,
    `generated_module`, as each of a block's generated tests is, so that
    `//blocks:generated_module_tests` gathers the blocks' (decisions/blocks.md,
    "Generated checks have a tag per check and aggregate suites over the real
    blocks and their variants"). The fixture's specs import their parameters'
    messages, so the purity test's allowlist gains its package, as it lists the
    other fixtures of blocks.
- **`//ledare/schematic/procedural:script_bzl_test`,** a unit test of
  `schematic_problems`, as listing_bzl_test.bzl is of listing.bzl, as a BUILD
  file that fails to load can't be a test's target; and
  `:generated_module_test`, of the writer: a module of a fixture's descriptor
  set with children, and the refusals.

### Formatting and lint

Buildifier formats and lints a `.star` file already: rules_lint's
`format_multirun` gives it every `*.star` file of the repository, in `//:format`
with `-lint=fix` and in `//:format.check` with `-lint=warn -warnings=all`, the
same as `.bzl` files. Tried at the pinned version, 10.1.0, on the two scripts
above and on sketches of the current DAC's and the divider's, it reads a file of
top-level calls, `for` and `if` as it reads a `.bzl` file:

- it keeps a call on one line as it is, at any length, and puts each argument of
  a call over several lines on its own line, with `key = value` as in BUILD
  files, which the examples above follow;
- its lint asks for a docstring as the file's first statement
  (`module-docstring`) and for one on a function of several statements
  (`function-docstring`), which suits a script, as a generator's module states
  what it builds; and warns of a variable bound twice at the top level
  (`redefined-variable`), a dict literal's keys out of order
  (`unsorted-dict-items`, which `-lint=fix` sorts), `/` on ints
  (`integer-division`), an unused function and names out of its conventions. It
  warns of none of the words, of top-level statements, or of a loop's variable
  bound in two loops.

So a script is formatted and checked with every `.star` file, and Ledare adds
nothing; the host's fixtures, some of which don't parse, are left out by
`.gitattributes` ([The fixtures](#the-fixtures)). The `--config=lint` aspect
visits `bzl_library` targets alone, which a script is not, so `//:format.check`
is its lint, as it is a BUILD file's.

### The decisions and the guide

Step 4 records what steps 2 to 4 decided, and edits what says that a schematic
in code is Python, so that no block is a script before they say so:

- **[decisions/schematics.md](../decisions/schematics.md)** gains a section,
  "Scripts", whose entries open with: a schematic in code is a script,
  `<block>.star`, that a Rust host evaluates in a build action; the host writes
  the declarations as stated and the finish makes the circuit; a script reads
  its parameters as a stick diagram does, and a quantity through `value_in`; a
  script's errors stand at its places; the host bounds a script's calls' depth
  and its steps, and not its memory; a net that is no port is on two pins at
  least, and a pin left open is `no_connect()`; Python imports a script's
  generator from a module that the build writes. In "Circuits and drawings":
  "ASCII drawings for hand-designed cells, code for generated structure" and
  "Code for wiring that only connects pins to named nets" (the code is a script;
  a bench's wiring stays `Netlist`'s); "A block's parameters contain the
  parameters of the blocks inside it, ..." and "A parent names its children's
  targets; ..." (a script's child is its built circuit, where a generator calls
  the child's generator); and "Module names start with a letter" (a script's
  module is named by its file's).
- **[decisions/blocks.md](../decisions/blocks.md), "All blocks":** a new entry,
  "A block's schematic is a script or Python's, never both: ..."; "Python for
  block code" (a schematic in code is a script, and the rejection of "Starlark
  with a Rust host" goes); "Strict scope, enforced by the build" (a script's
  purity is its host's, and it has no purity test); "Ledare's own data formats
  are protobuf, ..." (a script, as a stick diagram, is no protobuf); "A block's
  parameters are written in binary too, and its circuit from its schematic
  alone, ..." (a script's circuit is the host's and the finish's actions'); and
  "A block's layout is its stick diagram or Python, never both: ..." (whose
  `name_parameters_descriptors` a script's block has too).
- **[decisions.md](../decisions.md):** "Python for block code", "Strict scope,
  enforced by the build" and "Protobuf for Ledare's own data formats", as their
  entries.
- **The guide,** `docs/schematic_scripts.md`: when a schematic is a script; the
  file, its BUILD and its docstring; what it reads; each word; nets; errors and
  bounds; formatting; and the Python that imports its generator. AGENTS.md's
  table gains its row, "Write or edit a schematic script", with the guide and
  "schematics.md, Scripts". It says that a script can't read a parameter named
  as a word that the crate's lexer keeps for itself by its name after a dot, as
  `p().load`, which doesn't parse (nor in Buildifier), and that
  `getattr(p(), "load")` reads it, as the host's fixture `keyword_field.star`
  does: its keywords, `and`, `break`, `continue`, `def`, `elif`, `else`, `for`,
  `if`, `in`, `lambda`, `load`, `not`, `or`, `pass` and `return`, and the words
  that it reserves, `as`, `assert`, `async`, `await`, `class`, `del`, `except`,
  `finally`, `from`, `global`, `import`, `is`, `nonlocal`, `raise`, `try`,
  `while`, `with` and `yield`.

Step 6 keeps concepts.md and writing_a_block.md's account of a generator.

Done when the fixture package's targets build and its tests pass,
`bazel test //...` passes, its scripts pass `//:format.check`, and
`//tools/lint:markdown_links` passes.

## Acceptance

- A ported block's circuit is the one that its Python generator built: the
  module's name, which ends in its content's hash, in every declared variant on
  each PDK.
- Its layout's golden hashes, its sign-off table and its qualification table are
  unchanged.
- After step 7, `bazel aquery` of a script block's schematic actions shows no
  Python interpreter among their inputs.

## What it changes of the decisions

None is edited by this proposal: step 4 edits those that say what language a
schematic in code is, what a script's child is and how its module is named,
records what steps 2 to 4 decided, and adds the guide
([The decisions and the guide](#the-decisions-and-the-guide)); each port edits
its block's, and step 6 the rest.

- Step 4: [decisions.md](../decisions.md), "Python for block code", "Strict
  scope, enforced by the build" and "Protobuf for Ledare's own data formats",
  and their entries in [decisions/blocks.md](../decisions/blocks.md#all-blocks):
  a schematic in code is Starlark, the rejection of "Starlark with a Rust host"
  goes, a script's purity is its host's, and a script is no protobuf.
- Step 4:
  [decisions/schematics.md](../decisions/schematics.md#circuits-and-drawings),
  "ASCII drawings for hand-designed cells, code for generated structure" and
  "Code for wiring that only connects pins to named nets": the code is a script;
  the second stays as it is for benches. In the same section, "A block's
  parameters contain the parameters of the blocks inside it, ..." and "A parent
  names its children's targets; ...": a script's child is its built circuit,
  where a generator calls the child's generator. "Module names start with a
  letter": a script's module is named by its file's. Step 4 edits these three,
  which this list first gave step 6, as its fixture's parent is a script.
- Step 4: a guide of the format, which AGENTS.md's table names.
- Step 6: [concepts.md](../concepts.md), "Blocks" and "Schematics", and
  writing_a_block.md's account of a generator. Done, with an entry in
  [schematics.md, Scripts](../decisions/schematics.md#scripts), "A block's code
  makes no generator in code, ...", that no check enforces it, which
  decisions.md's "Python for block code, ..." cites, and blocks.md's "A block's
  schematic is a script or Python's, never both, ..." too; in schematics.md,
  "Schematic intents compose through `intents=`" (a script states them with its
  words, and `Netlist`'s `add_intents` is the Python of fixtures and benches),
  "ASCII drawings for hand-designed cells, ..." (a block's schematic is one of
  the two) and "A drawing may be a function of the parameters, ..." (the
  alternative rejected is a script).

## Not chosen

- **CPython in a WASM sandbox,** with an allowlist of pure Python: it keeps
  Python's whole language and Ledare's Python closure in the sandbox (the
  schematic module's is 16 modules and 5,100 lines, a layout's 46 and 23,200),
  and needs a WASI build of CPython and of protobuf, for generators that use a
  small part of the language.
- **A script that exports a function which returns the module:** the file isn't
  the module, a duplicate name in a dict is lost without an error, and the
  declarations aren't those of a data file.
- **Nets as values, `top = net("top")`:** the name is written twice and the two
  can differ, a generated net gains nothing, and intents and children's pins
  name nets by strings all the same. The two-pin rule catches the mistyped name.
- **`None` for a pin left open:** it is also what a missed `dict.get` gives.
- **A function for each class, `mim_capacitor(...)`:** the classes' names are
  each PDK's data, and a new class would be a new builtin.
- **A default class:** `"core"` is every transistor of the blocks today, but it
  chooses an oxide and a voltage rating (the user's decision).
- **The class by a keyword, `kind =`:** Ledare's word for a MOSFET or a
  resistor, and the descriptor's own word, `class`, Starlark reserves.
- **A suffix of the format's own, `.psci`, or its role before Starlark's,
  `cdac.schematic.star`,** so that a file that names a script tells what it is:
  `.star` is what editors, GitLab and Buildifier know, and the word that names a
  script can say what it loads (the user's decision).
- **`load`, for a function that two scripts share:** no block needs one once a
  parent reads its children's ports, and it wants a loader and its files among
  each action's inputs; it can come when a second script needs the same
  function.
- **A script's types checked before it runs** (the crate's `enable_types`):
  every declared variant on each PDK evaluates its whole script in the build, so
  only what stands behind an `if` that no variant takes goes unrun, and the host
  checks each call's arguments where it is made.
- **`procedural_schematic` as an attribute of its own:** a block has one
  schematic, and two attributes need a check that one is set, as `layout` and
  `layout_py` do.
- **Only the three blocks whose parts follow from a parameter ported:** two ways
  of a schematic in code would stay, and the three hold no transistor.
- **A reference of a script's own through every tool,** as a diagram's `stick:`:
  eleven programs would learn it, for Python that is going; the generated module
  keeps `module:function`.
- **A Python module beside the script that states its names again**
  (`bottom_plates`): the rule would be written twice, where the circuit holds
  its result.
- **The two-pin rule in `validate.py`, on the circuit:** a pin left open would
  need a mark in the circuit, which would change the hashes of the modules that
  hold one.
- **The data format as the script's vocabulary,** a script emitting the document
  that a drawn schematic's file states: that file holds geometry, which a script
  has none of.
- **The host depending on Stick's front end for `p()`:** a schematic's program
  would carry Ruff's parser and a layout's checks; the two share a crate of
  their own instead (step 2a).
- **A request on stdin, as the lowering's program takes one:** the host's inputs
  are four kinds of file that the build writes already, and Stick's programs
  take theirs as files.
- **The crate's own checks of a word's keywords:** they would word a pin left
  out as any call's parameter, where the host's say that `no_connect()` leaves
  one open; the crate checks a call's arity alone.
- **`print`:** it writes to an action's stderr, which Bazel shows for every
  action, also one that succeeds.
- **f-strings** (`enable_f_strings`): they take a bare name alone, and would be
  a second way to format beside `%`.
- **A bound on a script's memory:** the crate checks it only every 1,000 steps,
  by a measure that it calls no stable API, so a script could pass on one
  version of the crate and fail on the next.
- **A field that has no reading refused when `p()` is called:** a block whose
  script never reads it would fail; its reading fails instead, in the crate's
  words, as an attribute can't fail in words of its own.
- **`child().ports` as values of the port words,** which `ports` would take: a
  child's edges are its cell's, and a parent's own ports state its own.
- **The generated module written by the rule alone:** at analysis it can read
  neither the script, which the module holds, nor the descriptor set, which
  names the Python module of the parameters' class.
- **The descriptor set of a script's block gathered through `name_code`,** as a
  diagram's is: `name_code` holds the generated module, which is written from
  it, a cycle.
- **The children's circuits by their targets' labels,** which the parent's macro
  would write: a variant of the parent has only its block's provider, and a
  child without the process would be a missing target rather than an error that
  says why.
- **A test of the generated module in each variant:** a variant runs the same
  programs on the same script, which the block's test holds; the fixture's
  variant has its own.

## The user's decisions

Of 2026-11-19.

01. **Procedural schematics are real Starlark, `.star`, which the Starlark
    interpreter runs.** They aren't documents that a GUI edits. Drawn schematics
    get a data format of their own, as Stick is for layouts, which holds 2D
    geometry and may break Starlark's syntax; that is a separate matter.
02. **Code is the exception:** the data formats are preferred, and generation in
    code is for where it really helps, as a capacitor array.
03. **Top-level declarations, as a BUILD file's,** not an exported function.
04. **No `pdk.capacitor_class("mim")`:** a script runs in the context of a PDK,
    and a device is a call, `nmos("M1", ...)`.
05. **Ports, intents and components are told apart at a glance,** not three
    kinds of call in one namespace. Ports and intents are each one list,
    `ports([...])` and `intents([...])`, beside the components' bare calls;
    intents were first statements under `intent.`, which the user then replaced
    with the list, as a drawing's `intents=` is (decisions/schematics.md, "A
    schematic in code is a script, ...").
06. **Nets are strings,** with the check of a net that one pin touches, and
    `no_connect()` for a pin left open.
07. **A device's class is written,** unless a default is clear. None is:
    `"core"` chooses an oxide and a voltage rating, so it is always written.
08. **All procedural schematics are ported;** those that could be data needn't
    change to data now.
09. **A block's sub-actions are data in, data out, and later tools rely on it.**
    Today's Python layouts are going, replaced by Stick's data or by sandboxed
    programs like these, so a bridge to them may be a hack, as Python modules
    that the script's target generates.
10. **Parameters and quantities read as in Stick and the declarative specs.**
    They are one form: the bench and spec files follow Stick's, where a word of
    the format is written with its brackets and a bare name is the file's
    (`p()`, `r()`, `condition()`; decisions/specs.md, "The format of benches and
    specs", the user's decision of 2026-11-19), and this proposal writes `p()`.
    That Starlark has one namespace, so that a script's match with Stick is one
    of spelling, is acceptable. A script reads a quantity with `value_in`, as
    Python does, a number, where a spec's `to(x, "A")` is still a quantity:
    scripts have no quantities as values yet (The format, "What a script
    reads").
11. **The attribute:** the user leans to one attribute told apart by the file's
    extension, with `procedural_schematic` as the other option.
12. **The finish in Rust is part of this,** leaning yes: less Python in the
    codebase is wanted.
13. **What the proposal left open, settled as it recommended:** the attribute
    `parameters_type`; the nets' rule in `Netlist.build` too, testbenches left
    out; `load` off; no type checking before a script runs; the agent's trial as
    step 5's third port; and a device's class as its second argument, with no
    keyword.
14. **What a view shows of a script's block is deferred.**
15. **The suffix stays `.star`.** How another file names a script, as a bench
    that takes a fixture from one might, is settled when it comes, by a word of
    its own such as `load_schematic`.
