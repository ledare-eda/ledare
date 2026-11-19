# Proposal: procedural schematics in Starlark

Status: proposed; nothing is built. Steps 1 to 6 are outlined, to be detailed as
they come, and step 7, the finish in Rust, is a list of its parts.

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

intent.precise_match(["C" + bit for bit in bits] + ["CD"])
```

A parent, the DAC comparator, whose children are their built circuits:

```python
# blocks/dac_comparator/dac_comparator.star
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
    instance(name, array, top = "top" + side, vss = "vss",
             **{b: b + side for b in plates})
instance("XC", child("comparator"), inp = "topp", inn = "topn", clk = "clk",
         clkb = "clkb", outp = "outp", outn = "outn", vdd = "vdd", vss = "vss")

intent.symmetric("XP", "XN")
intent.parasitic_symmetry(exclude_capacitances = [("outp", "vdd"), ("outp", "vss")])
```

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
file may bind a word's name; it is the same spelling for whoever reads both.
`intent.<name>(...)` is a word of two parts, always called.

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

- **Intents: `intent.<name>(...)`,** today's under their names in snake case:
  `intent.symmetric(a, b)`, `intent.mirrored(a, b)`,
  `intent.precise_match(members, ...)`. The five blocks state six:
  `precise_match`, `moderate_match`, `minimal_match`, `symmetric`,
  `parasitic_symmetry` and `aging_critical`; the others come when a block needs
  them. A preset's `without` names the intents that it leaves out by their
  names, as strings, where Python gives their classes.

- **`fail(message)`,** Starlark's, where a generator raises `ValueError` today.

Ports are one list, devices and instances bare calls and intents prefixed, so
that a reader tells the three apart.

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
  the capacitor array's and the power switch's `vss`, which `netlist.net("vss")`
  states today. A gate so left still fails the floating gates' check.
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
  pins' nets, the intents as stated, a preset unexpanded, and the nets left
  open; each with its line and column. Or the script's errors, rendered at their
  places, and a failed action.
- **Its own checks:** `ports` once, a name stated twice, an unknown keyword or
  pin, a missing pin, a child that the BUILD's `children` lacks, and the nets'
  rule.

A parameters message is read through buffa's reflection, as Stick's front end
reads one to type a diagram's formulas
(`ledare/layout/stick/frontend/schema.rs`). The host gives a script no clock,
randomness, file or environment, so a script is a function of its inputs. It has
no `while`; the crate allows recursion, which Starlark doesn't, so the host
bounds the depth of a script's calls and the steps that it takes, and a script
that passes either fails, saying so.

## The finish

From the declarations, the PDK's descriptor and the children's circuits: each
device from its class, with the class's checks of its size and the grid; each
preset expanded into its intents; the module, named by its content's hash; the
package, canonical and validated; and the nets' images. An error of a part or an
intent names its place in the script.

At first it is a function of Ledare's Python, which replays the declarations on
today's `Pdk`, `Netlist` and intents, so that nothing is written twice. Step 7
moves it to the host's crate.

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
  `name_<pdk>_schematic_circuit.binpb`.
- **The generated module.** The block's target writes a Python module of the
  script's name in its package, `blocks.cdac.cdac`, which holds a `Generator`
  under that name, `cdac`, which is the base of the module's name, as a
  generator's function's is. It holds the script's text and its children's
  generators, and builds a block by running the host, at the runfiles path that
  the rule writes into it, and the finish in its process; so it needs no path of
  the block's, and finds nothing by a place of its own.
  `LedareBlockInfo.generator` stays `module:function`, and the programs that
  take it change nothing. The 14 Python files that import one of the five
  generators and stay Python keep their import. A test holds the circuit that
  the module builds to the one that the actions wrote.
- **Names that a schematic module shares today are read from the circuit.** Five
  files import more than the generator: `bottom_plates` and `devices` (the
  array's layout and bench, the DAC comparator's layout), `chain_nets` (the
  divider's layout) and `SOURCES` (a test of the current DAC).
  `layout.schematic` gives a layout its block: the bottom plates are the array's
  ports but `top` and `vss`, in their stated order, each capacitor the device
  whose `b` is on one, and the chain's nets the module's. The order is the
  ports', as a module's devices are sorted by name, `C10` before `C2`. The test
  writes its five names. Two readers hold no block, which their ports' MRs
  settle: the divider's `techniques(p, pdk)`, which the layout and six tests'
  calls give the parameters and the PDK's name, takes the chain's nets beside
  them; and the array's bench reads its measurement's data with its parameter
  and nothing of the bench (`_weights`, whose `self` is an `object`), so that
  parameter becomes the plates' names, which the bench gives from the pins of
  the block under test, in place of the number of bits.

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
   it.

2. **The host,** its message and its program, with fixtures of scripts and their
   declarations or errors as golden text, as Stick's front end's are: every word
   of [The format](#the-format), every check of the host's, the reading of each
   kind of field, and the bounds of a script's work.

3. **The finish in Python and the `Generator` of a script,** with a fixture in
   `ledare/tests` that states one block as a script and as a `@generator`, and
   holds the two packages byte for byte the same, at two sizes and on both PDKs.

4. **The build:** the attribute, the two actions, `name_parameters_descriptors`
   for a script's block, the generated module, and a fixture block whose targets
   build from a script, with a parent that places it. With it, the format's
   guide, what formats and lints a `.star` file (Buildifier, which the lint runs
   already, if its reading of such a file suits), and the edits of the decisions
   that say what language a schematic in code is, so that no block is a script
   before they say so.

5. **The ports,** an MR each: the voltage divider (one kind of device, fixed
   ports), the power switch (a transistor, `size =`, a port left open, a device
   intent), the current DAC, the capacitor array, the DAC comparator. Each is
   done when its module's name is unchanged in every declared variant on each
   PDK, its layout's golden is unchanged, and its tests pass. The third, the
   current DAC's, is a trial of the format too: a fresh agent ports it, given
   the guide and the first two scripts and nothing of this proposal's history,
   and its MR counts the rounds that it took to an unchanged module name.

6. **`@generator` out of block code:** the guide of a block's generator in code
   goes, a check refuses the decorator in a block's sources, and the rest of
   [What it changes of the decisions](#what-it-changes-of-the-decisions) is
   edited.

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
schematic in code is, and adds the guide, each port its block's, and step 6 the
rest.

- [decisions.md](../decisions.md), "Python for block code" and "Strict scope,
  enforced by the build", and their entries in
  [decisions/blocks.md](../decisions/blocks.md#all-blocks): a schematic in code
  is Starlark, the rejection of "Starlark with a Rust host" goes, and a script's
  purity is its host's.
- [decisions/schematics.md](../decisions/schematics.md#circuits-and-drawings),
  "ASCII drawings for hand-designed cells, code for generated structure" and
  "Code for wiring that only connects pins to named nets": the code is a script;
  the second stays as it is for benches. In the same section, "A block's
  parameters contain the parameters of the blocks inside it, ..." and "A parent
  names its children's targets; ...": a script's child is its built circuit,
  where a generator calls the child's generator. "Module names start with a
  letter": a script's module is named by its file's.
- [concepts.md](../concepts.md), "Blocks" and "Schematics", and
  writing_a_block.md's account of a generator; a guide of the format, which
  AGENTS.md's table names.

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
    kinds of call in one namespace.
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
