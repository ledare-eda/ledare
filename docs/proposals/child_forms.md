<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: a parent simulated with its children as laid out

Status: proposed on 2026-12-07, from two downstream reports and a discussion
with the user that day ([The user's direction](#the-users-direction)). Nothing
is built; whether and when to build it is open ([Open](#open), 1). It does not
wait on [block_under_test_in_rust.md](block_under_test_in_rust.md), written the
same day ([The splice](#the-splice)). The figures of this repository are of main
`8d3e1dd98`; those of the downstream repository were read there on 2026-12-07,
at its pin of Ledare, `35571c24d`, and not by this proposal's author
([Not measured](#not-measured)).

A block that places other blocks is simulated before its own layout with every
child as its schematic, and after its layout as one flat extraction. Between the
two there is nothing: a parent that isn't drawn yet, or never will be, can't be
simulated with the children that are. This proposal lets a variant of the parent
state, for each child, the form that its check simulates it in: its schematic,
as today, or the netlist extracted from the child's own layout.

## Why

A downstream 12-bit SAR ADC met the gap twice, in two reports filed
independently.

- **The comparator**, three of whose five children were laid out while the rest
  and the comparator itself were still schematics ("A parent's schematic
  simulation can't take in a laid-out child's parasitics, or an estimate of
  wiring on its own nets"). The children's layouts moved the parent's design:
  4.1 fF on the second stage's ramp nodes delays its edges by 77 to 95 ps of a
  margin of about half a nanosecond, and 51 to 88 fF on the inputs change the
  kickback.
- **The converter**, whose capacitor array's layout adds 2.48 pF from its top
  plate to ground (the DAC's gain 0.987 for 0.999), 0.1 to 5 pF on each bottom
  plate and 5 to 71 Ω in series with each plate ("A parent can't simulate with
  an estimate of a child's layout parasitics: ..."). The top plate is a net
  inside the converter, not a port, and the converter has no layout.

What it cost without the feature:

- **Stand-ins that are devices.** The converter's schematic holds a MIM
  capacitor, 33.5 µm square, from the top plate to ground, behind a parameter
  that the layout's task must unset. The comparator's capacitors of a few
  femtofarads are PMOS gates on the supply. Series resistance has no stand-in:
  the PDK's resistors are 374 and 1029 Ω a square.
- **Copied blocks.** The comparator took five extra blocks to stand for it after
  layout. #267 has since let a variant without a layout be of a laid-out block,
  which the downstream pin predates.
- **Figures copied by hand.** The array's check after layout measures its three
  figures; they are then typed into its README, a `.bzl` file's constants and a
  bench's literals, and nothing holds the copies to the measurement.
- **A day of tooling outside the build.** The comparator's tuning was done on
  decks edited by hand, a child's subcircuit replaced by its extracted one, with
  a script that matched each extracted finger to its schematic device so that
  Monte Carlo deviates reached it: no report, and no test to hold the result.

That last workaround is this proposal done by hand, and what it found decides
which form comes first. With one stage as extracted, the stand-ins were wrong in
ways that a capacitor to a rail can't say: of a tail's 33.3 fF, 9.7 fF is to the
other tail, which moves with it, and as 33.6 fF to ground it made the suite fail
where the extracted netlist passes; and a coupling of 0.07 fF to one output and
none to the other left 0.15 mV after cancellation. A child as extracted needs no
figure typed anywhere and holds both. So the extracted form is built first, and
a reduced model of a child's ports only for a child that is measured too heavy
to simulate as extracted ([The reduced form](#the-reduced-form)).

The stand-ins did find two things that the schematic alone didn't show, a
cancellation that overran its half period at the slow hot corner and a loop gain
a sixth higher, so the need is real, and it recurs at every parent whose
children are drawn before it is.

## What

**A variant without a layout states the form of each child that its spec check
simulates otherwise than as its schematic, by the field of the parent's
parameters that the child fills: `child_forms = {"cdac": "extracted"}`. An
extracted child is the module of cards that the child's own check after layout
simulates, with that check's units and scale of the stress, in place of every
instance of the child's schematic.**

```python
# In the converter's package.
ledare_variant(
    name = "sar_adc_array_laid_out",
    block = ":sar_adc",
    layout = False,
    child_forms = {"cdac": "extracted"},
)
```

What the parent's writer sees:

- **The schematic, the bench and the spec are unchanged.** The swap is made of
  the built circuits. `child("cdac")` in the schematic file and the children
  test stay as they are.
- **The block's own check is unchanged.** It states no forms and simulates
  schematics, as fast as before, and a child whose layout stops drawing can't
  break it. The variant is the heavier check, with its own name, reports, tables
  and exceptions, and its own `verification` where it should run fewer tests
  than the block's.
- **A probe into an extracted child names the schematic's net**, as it does
  after layout today.
- **A refusal names the child.** A child without a layout on the process fails
  the build when it is analysed, with the field, the child and the fixes. A
  child whose layout fails LVS fails with the child's own message.
- **The report says what it rests on**: each child's form, its target and its
  LVS, and that the wiring between the parent's children isn't drawn.
- **A test that needs the parent's drawn layout stays Unchecked**, as for any
  target without a layout: its area and the gradients' cases.
- **A child's layout edit reruns the variant's check**, and not the block's.

What it leaves out is the wiring on the parent's own nets, which nothing has
drawn ([Left for later](#left-for-later)).

## Where the code stands

- **A child is its schematic before layout and part of one flat extraction
  after** (decisions/signoff.md, "Post-layout netlists of hierarchical layouts
  are extracted flat."). Extracting cell by cell is listed there as deferred.
- **An extracted block is a module that fits where the schematic's does.**
  ledare/layout/extracted.py makes it of the extraction's cards, named
  `<schematic module>_extracted`, of kind MANUFACTURABLE, with the schematic's
  ports in their order, "so that a netlist can have both the schematic and the
  extracted layout of a block".
- **A module's name holds the hash of its content and of everything that it
  places** (ledare/schematic/procedural/netlist.rs, `canonical::module_hash`),
  so a child's module in its parent's package and in its own are one name
  exactly when they are one circuit.
- **Validation allows the mix.** A manufacturable module may place a
  manufacturable one (ledare/circuit/validate.rs), which an extracted block is.
  The floating gates' check joins all the ports of a module of cards and notes
  that "no manufacturable module places one yet" (ledare/circuit/floating.py).
- **What a block carries beside its circuit is kept by module, at any depth.** A
  fixture holds an `Annotated` for each module that has places, units, a scale
  of the stress or a source schematic (ledare/sim/compile/compile.proto), and
  `fixture_proto` gathers them from every block placed in the testbench,
  refusing two blocks of one module that carry different ones.
- **Probes walk the circuit** (decisions/netlists_and_simulation.md), and a
  module of cards gives its ports and its cards' nets as nodes
  (ledare/circuit/cards.rs).
- **Every check's block under test is a build output**, a binary
  `BlockUnderTest` that its pool's rule declares
  (`RunnerPoolInfo.block_under_test`), which holds the block as simulated, its
  source schematic and the start of its report. The pool is a manual target of
  the block's package, which no parent reads. A child gives its parents files by
  process through targets of their own today, `<name>_cells` and
  `<name>_schematic_circuits` among them.
- **A check may already rewrite the message.** A test's `dut_module` is a
  program that runs before the planning in the usual one's place;
  blocks/ota/plain_pair_dut.py runs the usual one and then edits what it wrote.
- **The report has two netlists and one record of the stress.**
  `SpecReport.netlist` is SCHEMATIC or EXTRACTED and about ten readers branch on
  it; `resting` is the words of what the netlist rests on, which the spec test,
  the tables and the view print; `stressed` holds one record for each estimate
  of the stress, which the runner fills with what its sessions netlisted and
  read back (ledare/spec/runner/report.rs).
- **A variant already has what the new check needs**: `layout = False`, whose
  documentation names "a parent that is still a schematic"; `children`, which
  puts a child of its own in a field; `verification`, its own bench and spec;
  and checks, reports and tables of its own (docs/writing_a_block.md,
  "Variants").
- **Downstream did the swap by hand** and notes that "the ports are the same".

Read by a subagent on 2026-12-07 and checked by file and header, not run: the
deck compiler writes a module of cards as a subcircuit at any depth, the probe
walk, the operating point's join and the mismatch's dealing work by module and
instance path, and the circuit-only sign-off of a target without a layout runs
pools of its own on the plain schematic.

## The design

### The forms

A child's form is one of:

- **`"schematic"`**, the default, which no entry states: the child's schematic,
  with its own children as its target states them
  ([Grandchildren](#grandchildren)).
- **`"extracted"`**: the netlist extracted from the child's layout on the
  process, flat, so with everything below it and the wiring between.
- **`"reduced"`**, later: the child's schematic with a stated model of what its
  layout adds at its ports ([The reduced form](#the-reduced-form)).

The attribute is a dict so that one attribute holds every form and a child
appears once.

### Where they are stated

On a `ledare_variant` that states `layout = False`, and nowhere else at first
([Open](#open), 3).

- **A variant, not the block,** so that the block's check before layout keeps
  meaning one thing, schematics all the way down, and stays independent of its
  children's layouts.
- **Without a layout,** because a target with one has a check after layout that
  extracts everything flat, and a check before layout that the tables read as
  the schematic's.

A form that isn't one of the three, and `"schematic"` stated, are refused when
the BUILD file loads; a field that the block's children don't have, when the
target is analysed, as a variant's BUILD file can't read its block's. Two fields
whose children are one circuit state one form, which the splice refuses
otherwise, as the swap is of a module's every instance.

### What a parent reads of a child

The child's own block under test, the file that its check's first action writes:

- of an **extracted** child, its check's after layout, which holds the module of
  cards, its units, its scale of the stress, its source schematic, its LVS
  report and what its netlist rests on;
- of a **schematic child whose target states forms**, its check's before layout,
  as spliced.

A block gives them to its parents through one more target of files by process,
as `<name>_cells` and `<name>_schematic_circuits` are. The parent's pool depends
on the child's layout, extraction and LVS through that one action, and on none
of the child's simulations.

Reusing the child's file means that the parent verifies nothing again and
chooses nothing for the child: the layout that passes LVS, the fingers matched
to their devices and the child's own choice of the stress's estimate are what
the child's check simulated. The first sketch gave the parent's program the
child's extraction, LVS report and cells to build the block from anew, which is
the same work twice, with the child's choices to be carried over by hand.

The parent reads the whole message, though it needs a part. An edit of the
child's requirements then reruns the parent's splice, which writes the same
bytes, so nothing after it reruns.

### The splice

A program of its own, in Rust, which the pool's rule runs after the block under
test's program for a target that states forms or has a child that does. It reads
the parent's message, `B`, and each such child's, `X`, and writes the message
that the runner reads.

1. `X` stands for the module `X.schematic.top`, the child's schematic, and gives
   in its place its own top, `X.dut`'s: `<module>_extracted`, or a spliced
   child's module.
2. `B`'s package must hold the module that `X` stands for. Where it doesn't, the
   parent places the child at other parameters than the child's target's, which
   the children test fails too; the splice refuses it, naming the field.
3. In every module of `B`'s package, each instance of that module becomes an
   instance of `X`'s top, whose ports are the same. `X`'s modules are added, and
   its `Annotated`s, without their places
   ([Estimates, samples and gradients](#estimates-samples-and-gradients)).
   Modules that the top no longer reaches are dropped.
4. Each module whose instances changed is named anew, from the leaves up, as
   netlist.rs names a module: its base and the first twelve digits of the hash
   of its content. So a module's name still says what it is, and a plan that
   holds both forms holds two modules.
5. `B.schematic`, the source schematic that a bench's and a spec's `schematic()`
   read, stays as it is, and so do the parameters, the requirements, the
   estimates and the coupling, which is 0 of every aggressor, as before layout.
6. The report's start is `B`'s, with the new top's name, the children's forms
   and the words that follow from them
   ([What the report records](#what-the-report-records)).

The splice is a function of built messages, so it is the same whether Python or
Rust writes them: it doesn't wait on block_under_test_in_rust.md, and adds no
Python.

Whether the validator passes the spliced package as it stands is for step 1 to
find. A symmetric pair's two instances are one module before and after. But an
instance on its parent's axis maps its ports by its own module's symmetry, which
a module of cards doesn't state. The source schematic was validated, and an
extracted block's intents are already read from its schematic, so the fallback
is to hold the spliced package to the rules of names and ports alone.

### Grandchildren

Each level states the forms of its direct children only, and a child is
simulated as its own target simulates itself.

- **Extracted means the whole subtree.** A child's extraction is flat. Nothing
  below it can be chosen.
- **A schematic child carries its target's forms.** A block or a variant that
  states none is schematics all the way down, as today.
- **A parent opts in by naming the target**, with the `children` that a variant
  already has.

```python
# blocks/comparator: three of its children are laid out.
ledare_variant(
    name = "comparator_children_laid_out",
    block = ":comparator",
    layout = False,
    child_forms = {
        "latch_amp": "extracted",
        "input_switch": "extracted",
        "gain_control": "extracted",
    },
)

# blocks/sar_adc
ledare_variant(
    name = "sar_adc_children_laid_out",
    block = ":sar_adc",
    layout = False,
    children = {"comparator": "//blocks/comparator:comparator_children_laid_out"},
    child_forms = {"cdac": "extracted", "dac_driver": "extracted"},
)
```

So every form that a parent simulates is one that the child's own suite ran. The
splice needs no rule for depth: the comparator's file is already spliced when
the converter reads it.

Each level that isn't drawn lacks its own wiring: here the wiring among the
comparator's children and among the converter's. The report says so of each.

### Estimates, samples and gradients

- **The stress.** An extracted child's fingers carry their diffusion's lengths,
  and the child's scale of Ledare's estimate comes with its module, as the
  child's own exceptions chose it. The report's record of an estimate holds one
  choice a check, so two extracted children that take one estimate differently,
  one declining it, are refused until the record holds a choice for each
  ([Open](#open), 6). The parent's own devices are a schematic's, without the
  stress, and the report says so as today.
- **Monte Carlo.** The estimates of a mismatch that a sample deals are the
  check's, so the parent's, as they are for a child's devices in a schematic
  today. An extracted child's devices are dealt by its units, which come with
  its module; the parent's own by device, as before layout.
- **Gradients.** A gradient places fingers in the parent's cell, which doesn't
  exist. The child's places stay behind, and the gradients' cases stay
  Unchecked, as for any target without a layout.
- **`layout()`.** No area and no width; the coupling into each of the parent's
  sensitive nets is 0, as the parent's wiring isn't drawn.

### What the report records

- **The netlist stays SCHEMATIC.** The module checked is the parent's, a netlist
  of its own devices, and none of the readers that branch on EXTRACTED should
  take a spliced check for one that passed LVS.
- **The forms are a record of their own**, by field: the child's target, its
  form, the module simulated, of an extracted child its LVS report's cell and
  GDS hash and what its netlist rests on, and of a schematic child that carries
  forms, its own children's records. So a reader prints the whole tree without
  another target's report.
- **The words follow from the record**, among those that the spec test, the
  tables, the summary and the view already print: "with cdac as extracted from
  its layout; the wiring between sar_adc's children isn't drawn", and what each
  extracted child's netlist rests on, under its field.
- **A target that states no forms writes what it wrote**, byte for byte.

### The verification view

On the variant's own page, in four places. A mock of the buffer's page showed
them to the user, who chose the first's shape
([The user's direction](#the-users-direction)).

- **A toggle in the top row**, "Children" with a tally by form ("2 extracted"),
  as the sign-off view's Legend is one button that opens a box under the bar. It
  opens in place, closed at first. The tally grows with the forms, not with the
  children, so it fits a converter's row as it fits a buffer's.
- **The box** lists each child by its field: its form, its target, of an
  extracted child that its LVS passes, of a schematic child that carries forms
  its own children's, and under them what isn't drawn.
- **"What the results rest on"** holds the report's words, counted with the
  rest.
- **A badge on each child's instance** in a line's schematic gives its form.

Whatever a click opens out of sight is scrolled into view. The summary's text,
which agents read in place of the page, starts with the same tree. The stage's
word stays "before layout": the parent's layout isn't read, and the toggle says
the rest.

### The other checks

- **The children test** reads schematics and is unchanged.
- **The circuit-only sign-off** of a target without a layout simulates the plain
  schematic in pools of its own and is unchanged: the variant's diode bias, hot
  carriers and resistor currents are its block's.
- **The floating gates' check** was made of the source schematic. Through an
  extracted child it would see what it sees through any module of cards, all
  ports joined, so the splice doesn't run it again.

### The reduced form

Not designed here, and built only if step 1 measures a child too heavy to
simulate as extracted. What the discussion settled of its shape:

- **A wrapper around the child's unchanged module,** so that LVS, the layout and
  the children test see nothing new: ideal resistance in series with a port,
  capacitance from a port to ground, and capacitance between two ports, which a
  DAC's bit weights need.
- **Stated in the child's data as increments,** what the layout adds beyond the
  schematic: the array's top plate is 2.48 pF in all and 2.26 pF more than its
  schematic has.
- **Held by the child's own check after layout,** which fails when the
  extraction drifts from the model, on every quantity that a parent relies on
  together: for the array, gain, settling and switched charge.
- **A target's, in its stated forms,** so that a grandchild's parasitics aren't
  counted twice.

Two things it must solve that the extracted form doesn't: ideal elements are
refused in a manufacturable module and a manufacturable module may not place
another kind (validate.rs), so the wrapper needs a kind or a rule; and a lumped
resistance and capacitance at a port is a first-order model of a distributed
network, good for gain and power and approximate for 12-bit settling.

## Steps

1. **The experiments,** with a prototype, not production code: a `dut_module`
   program in a framework test that splices the inverter's two extracted blocks
   into the buffer's message. It finds whether the validator passes the package,
   the deck compiles and simulates, a probe of a net inside an extracted child
   resolves, a Monte Carlo sample deals a child's units, the read-back of the
   stress holds on a PDK whose stress is Ledare's estimate, and what the
   operating point's table lists. Downstream, the same splice of the capacitor
   array into the converter times one conversion against the schematic's 42 to
   60 s, which decides whether the reduced form is needed at all.
2. **A block's files reach its parents.** The target of files by process, and
   its provider. No check changes.
3. **The attribute, the splice and the report.** `child_forms` on a variant
   without a layout, with its refusals; the splice's program and the pool's
   action; the report's record and its words; a specimen in
   `framework_tests/private`, the buffer with both stages extracted, on both
   PDKs. Recorded in decisions/specs.md and decisions/blocks.md, and written in
   docs/writing_a_block.md's "Variants" and "Blocks of blocks".
4. **The view and the summary.** The toggle, the box, the badges and the tree,
   described in docs/bench_format.md.
5. **Depth.** A schematic child that carries its target's forms: the pool's rule
   takes such a child's file, and a specimen of three levels holds it.
6. **The reduced form,** if step 1 asks for it, as a design of its own.

Steps 2 to 5 change no target that states no forms, so they rerun no block's
pools.

## Acceptance

- The specimen's check runs on both PDKs, and each child's subcircuit in a
  nominal deck of it is, line for line, the one that the child's own check after
  layout simulates.
- A probe of a net inside an extracted child resolves, and a Monte Carlo test of
  the specimen deals that child's units.
- A child without a layout is refused at analysis, naming its field, and a child
  that fails LVS fails with its own message.
- The report, the spec test's output, the summary and the page name each child's
  form and what isn't drawn.
- Every target of this repository that states no forms builds the same block
  under test, reports and pages, byte for byte.
- Downstream, the converter with its array extracted runs as a target with a
  report, without the MIM stand-in and without a figure typed by hand, and the
  comparator's tuning on hand-edited decks is a variant's check.

## The user's direction

On 2026-12-07, in discussion. None of it is a decision to build.

1. **It matters.** "This seems like a fairly important thing."
2. **A dict from child to form, on a variant, the extracted form first and the
   reduced model as the fallback** was "moving in the right direction", after
   four ways of stating it were compared ([Rejected](#rejected)) and a second
   review proposed the dict.
3. **The view's top row can't hold a chip that lists the children**: it "won't
   scale". It is "something that you can expand by hover or click, click is
   probably more consistent", as the sign-off view has one. What a click opens
   is scrolled into view.
4. **Two proposals**, this one and block_under_test_in_rust.md.

## Open

1. **Whether and when to build it.**
2. **The names.** This proposal writes `child_forms`, `"extracted"` and
   `"reduced"`. "View" was avoided, as Ledare's views are its pages.
3. **Where forms may be stated.** A variant without a layout only, as written.
   Letting a block state them changes what its check before layout means;
   letting a target with a layout state them gives it a check before layout that
   isn't the schematic's.
4. **The variant's cost.** A variant runs its block's whole suite, on a heavier
   netlist. Its own `verification` limits it to the tests that the children's
   layouts move, at the price of a second spec file, of which the converter
   already has three downstream.
5. **The block's results under the variant's.** The page draws one check's dots
   with the other's thin range for before and after layout. The same pairing of
   the variant with its block would show what the children's layouts moved, and
   would make the variant's page build its block's whole check.
6. **Two extracted children that take the stress's estimate differently.**
   Refused, as written, or the report's record given a choice for each child.

## Rejected

- **The form as a target named in `children`**
  (`children = {"cdac": "//blocks/cdac:cdac_extracted"}`). No new attribute, and
  the form travels with the target. But every laid-out block gains a target with
  no suite of its own, and a parent derives its children's other targets from
  their names.
- **The form by measurement, in the spec**
  (`extracted(bench().sine, children = [...])`). Only the tests that need it pay
  for it, in one target and one table. But Bazel must know the inputs before it
  reads the spec, so the BUILD file states them anyway, and a child whose
  extraction fails then takes the parent's schematic tests with it. It stays the
  natural second step if second spec files prove to be duplication.
- **A third check of every parent**, with its children extracted unless listed.
  The whole suite a third time by default, redundant for a parent with a layout,
  and tables, sweeps and views are written for two checks a target.
- **A field of the parent's parameters.** Bazel can't make a dependency depend
  on a file that an action reads, and the form isn't a property of the design.
- **`dut(extracted = [...])` in a fixture.** A fixture serves every test and the
  check after layout, and it would name instances, not children.
- **A path in the grandparent** (`{"comparator.latch_amp": "extracted"}`). The
  converter would simulate a comparator that no target of the comparator
  checked.
- **A capacitor of a fixture on a net inside the block**, the reports' second
  option. The spec would judge a circuit that isn't the block, the same bench
  would count the capacitance twice after layout, and a fixture can't put
  resistance in series with a net.
- **An estimate's element in the parent's schematic for a child's figures**, the
  reports' first option. The parent would state a figure of the child's layout,
  which is the copying by hand again. For the parent's own wiring it is another
  matter ([Left for later](#left-for-later)).
- **The reduced form first.** It rests on the extracted array being too heavy,
  which nobody measured, and it can't say what the comparator needed.
- **The child's extracted block built anew in the parent's program**, the first
  sketch ([What a parent reads of a child](#what-a-parent-reads-of-a-child)).

## Left for later

- **Wiring on the parent's own nets.** Both reports ask for it too, 2 to 8 fF on
  a net between two children, and neither form gives it: the nets aren't a
  child's ports, and the parent has no layout to extract. It grows with depth.
  It is a request of its own, an estimate that a schematic states and that the
  layout and LVS ignore.
- **Forms on a target with a layout**, and of a sweep's variants.
- **A gradient across a parent that isn't drawn.**
- **The floating gates' check seeing through a module of cards**, by its source
  schematic's reach, which floating.py already names as what it would take.
- **Extraction cell by cell**, which stays deferred in decisions/signoff.md.
  This proposal reuses each child's flat extraction and extracts nothing new.

## Not measured

- **Whether the extracted array is too heavy.** The report says so of 1,028
  capacitors and about 7,200 parasitics. The only recorded figure points the
  other way: one conversion of the extracted array, driver and sampler together
  in 7 s, against 42 to 60 s for the whole converter as schematics. The two
  aren't like for like. Step 1 measures it.
- **The simulator's side.** That the deck compiler, the probes, the operating
  point's join and the dealing of a mismatch take an extracted module below a
  schematic one was read, mostly by a subagent, and not run. Step 1 runs it.
- **The validator on a spliced package**, and the read-back of the stress in
  one.
- **The downstream facts.** The reports' figures are their authors'. The copies
  by hand, the timings and the pin were read from the downstream repository by a
  subagent on 2026-12-07.
- **The view.** The mock was the buffer's real page before layout with the
  toggle, the box, the note and the badges patched in; its figures were the
  plain schematic's, and the reduced model's table was invented.

## Sources

- The two downstream reports, quoted by their titles above, in the downstream
  repository's `ledare_bugs/`.
- docs/writing_a_block.md, "Variants" and "Blocks of blocks".
- docs/internal/decisions/signoff.md, "Post-layout netlists of hierarchical
  layouts are extracted flat."; decisions/specs.md, "A spec check before layout
  reads none of the block's layout, ..." and "What only Python builds of a spec
  check's block, ..."; decisions/netlists_and_simulation.md, "Probes walk the
  circuit." and "Ledare writes the SPICE that ngspice reads of an extracted
  block from the block's typed cards, ...".
- ledare/layout/extracted.py; ledare/spec/dut/dut.proto;
  ledare/sim/compile/compile.proto (`Fixture`, `Annotated`);
  ledare/spec/spec_report.proto; ledare/spec/runner/report.rs;
  ledare/circuit/validate.rs, floating.py;
  ledare/schematic/procedural/netlist.rs; blocks/ota/plain_pair_dut.py.
