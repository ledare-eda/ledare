<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: a parent simulated with its children as laid out

Status: done on 2026-12-08 (steps 1–6 landed), and its attribute replaced on
2026-12-23: `pex_overrides` names the blocks by their targets, at any depth and
with reduced wiring too, which was step 7 (decisions/blocks.md, "A variant or a
sweep without a layout names the blocks below it ..."). The splice and what the
report records are as built here. Proposed on 2026-12-07, from two downstream
reports and a discussion with the user that day
([The user's direction](#the-users-direction)), and revised the same day after
five reviews of #288, which read the simulator's side
([Where the code stands](#where-the-code-stands)). On 2026-12-08, Step 1's
repository experiments ran on real blocks (downstream SAR ADC timing remains
unmeasured), Step 2 was implemented in `ledare/toolbox/ngspice/compile` (#321),
Step 3 added `<name>_block_under_test_files` and `LedareBlockUnderTestFilesInfo`
in `ledare/block_info.bzl` and `ledare/ledare.bzl` (#322), Step 4 landed the
`child_forms` attribute on layoutless `ledare_variant`, the pure-Rust splice
program (`//ledare/spec/dut:splice`), report/summary/table wording, Starlark
refusal tests, and the two dual-PDK specimens in
`framework_tests/private/child_forms` (#323), Step 5 added the `Children`
toggle, recursive expandable box, schematic-instance badges, and plain-text
summary in `ledare/view/spec` (#324), and Step 6 landed nested `"schematic"`
child forms for form-carrying children with recursive splicing, Starlark tests,
and the three-level dual-PDK specimen (including verification view and summary
coverage) in `framework_tests/private/child_forms` (#326); conditional Step 7
(the reduced form) is deferred ([Steps](#steps); [Open](#open), 1). It did not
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
doesn't simulate as a plain schematic, by the field of the parent's parameters
that the child fills: `child_forms = {"cdac": "extracted"}`. An extracted child
is the module of cards that the child's own check after layout is given, with
that check's places, units and scale of the stress, in place of each instance
that the parent's schematic places of that field.**

```python
# In the converter's package.
ledare_variant(
    name = "sar_adc_array_laid_out",
    block = ":sar_adc",
    processes = ["gf180mcuD"],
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
- **A refusal names the child.** A child stated as extracted that has no layout
  on the process fails the build when it is analysed, with the field, the
  child's target, the process and the fixes. A child whose layout fails LVS
  fails with the child's own message.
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
  ledare/layout/extracted.py makes it of the extraction's cards, of kind
  MANUFACTURABLE, with the schematic's ports in their order, "so that a netlist
  can have both the schematic and the extracted layout of a block".
- **A schematic's module is named by its content, an extracted one by its
  schematic.** A schematic's module is its base and twelve digits of the hash of
  its content and of everything that it places
  (ledare/schematic/procedural/netlist.rs, `canonical::module_hash`). An
  extracted module is `<schematic module>_extracted` whatever its cards are, so
  two layouts of one circuit give two modules of one name. The schematic's
  builder refuses two definitions of one name, a closure takes the last, and the
  compile program gathers what a module carries by its name.
- **An instance's field is recorded.** The schematic's front end writes each
  instance with the field of the parameters whose child it places
  (`Instance.child` of declarations.proto), in the block's
  `<name>_<pdk>_declarations.binpb`. A circuit's instance has a name, a module
  and its connections only.
- **Validation allows the mix, and hashing may not.** A manufacturable module
  may place a manufacturable one, in both validators, which an extracted block
  is. The floating gates' check joins all the ports of a module of cards
  (ledare/circuit/floating.py). But the canonical form, which the hash is of,
  resolves a module's mirrored parasitics through its children's symmetry
  (ledare/circuit/canonical.rs), which a module of cards doesn't state.
- **What a block carries beside its circuit is kept by module, at any depth.** A
  fixture holds an `Annotated` for each module that has places, units, a scale
  of the stress or a source schematic (ledare/sim/compile/compile.proto).
- **The deck writer writes a module of cards below a schematic one** as a
  subcircuit, and a probe and the operating point's nets walk into it by path
  (ledare/toolbox/ngspice/compile/writer/spice_writer.rs,
  ledare/sim/compile/probed.rs, ledare/toolbox/ngspice/compile/deck.rs).
- **A card is joined to its schematic device by its places, then its units**
  (ledare/toolbox/ngspice/compile/bindings.rs). Units cover only the cells that
  vary, so a card with neither has no device in the operating point's table.
- **A Monte Carlo sample clones a module of cards placed more than once** (done
  in Step 2; previously refused by
  `ledare/toolbox/ngspice/compile/netlister.rs`, `per_instance`). Each placement
  gets a module of its own (`ledare_cards__<module>__<path>`, whose
  `ledare_cards__` prefix is rejected on PDK model `.subckt` definitions by
  `ledare/toolbox/ngspice/models/models.py` so it cannot collide with
  subcircuits loaded from PDK model files), looking up its `units` and `places`
  by its original module name and moving its `stress_scale` to its copies while
  removing the original key once replaced (so orphan scales stay refused). A
  fixture's driver places its gate's module again, the block under test's top
  or, of `child`, the module that the top places as that instance
  (`ledare/spec/runner/testbench.rs`, `gate_module`): the inverter's bench
  drives with the inverter, `driver(dut())`, the buffer's with its first stage,
  `driver(dut(), child = "X1")`. Both shapes now compile, deal independent draws
  per copy, join operating points, and pass `gf180mcuD` stress read-back
  (`cards_monte_carlo_e2e_test.rs`).
- **The read-back of the stress holds one scale a session.** A netlist that
  carries two is a problem, "which the read-back can't tell apart"
  (ledare/toolbox/ngspice/convert/readback.rs). The runner fills the report's
  records of the stress with what was netlisted and read back, and skips the
  read-back where the report starts with none (ledare/spec/runner/report.rs), as
  a schematic's does. The spec test holds the scales read back to the record's
  own choice, 0 where it declines, its own scale where it has one, else 1, and
  words a decline or a scale as the reporting block's exceptions file's
  (ledare/spec/words.rs, `estimate_problems`).
- **Every check's block under test is a build output**, a binary
  `BlockUnderTest` that its pool's rule declares
  (`RunnerPoolInfo.block_under_test`) and that its first action writes, before
  anything is planned. It holds the block as it is to be simulated, its source
  schematic and the start of its report, of an extracted block the LVS report.
  The pool is a manual, test-only target of the block's package, which no parent
  reads. A child gives its parents files by process through targets of their own
  today, `<name>_cells` and `<name>_schematic_circuits` among them, which follow
  the block's visibility and which a child named through an alias needs an alias
  of (docs/writing_a_block.md, "Blocks of blocks").
- **A check may already rewrite the message.** A test's `dut_module` is a
  program that runs before the planning in the usual one's place;
  blocks/ota/plain_pair_dut.py runs the usual one and then edits what it wrote.
- **The report has two netlists.** `SpecReport.netlist` is SCHEMATIC or
  EXTRACTED and about ten readers branch on it. `resting` is the words of what
  the netlist rests on, which the tables and the view print; the spec test
  prints the records of the chosen mismatches and of the stress, not those words
  (ledare/spec/words.rs, `print_summary`).
- **A variant already has what the new check needs**: `layout = False`, whose
  documentation names "a parent that is still a schematic"; `children`, which
  puts a child of its own in a field; `verification`, its own bench and spec;
  and checks, reports and tables of its own (docs/writing_a_block.md,
  "Variants").
- **Downstream did the swap by hand** and notes that "the ports are the same".

The simulator's side above was verified on real repository blocks in Step 1, and
multi-placed modules of cards under Monte Carlo are now supported in Step 2;
downstream timing remains unmeasured ([Not measured](#not-measured)).

## The design

### The forms

A child's form is one of:

- **`"schematic"`**: the child's schematic, with its own children as its target
  has them ([Grandchildren](#grandchildren)). It is what a child that carries no
  forms is, and no entry states it of one. Of a child that carries forms, the
  parent states it.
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

A target *carries* forms where its own `child_forms` has an entry. Only a
variant without a layout may carry forms. A target that carries none builds what
it built, byte for byte.

**Every form in effect is stated by the target that simulates it, and no target
becomes a spliced check by an edit elsewhere.** Two rules hold that:

- **A child that carries forms is stated.** A field whose effective child
  carries forms must have the entry `"schematic"`, the child as its own target
  has it; such a child has no layout, so it can't be `"extracted"`. Without the
  entry the target is refused when it is analysed, whatever kind it is, naming
  the field, the child and what to state. So a child that takes on forms breaks
  each parent that names it until that parent says so, or, where it is a block
  or has a layout and so can't, names another child.
- **`child_forms` isn't inherited.** A variant of a target that carries forms
  states its own, each field again, or `child_forms = {}` for none; one that
  leaves the attribute out is refused, naming its block's forms. So a block that
  takes on forms breaks each of its variants until it says so. Nothing of the
  block's forms reaches a child that a variant puts in a field: that child is a
  plain schematic, unstated, unless the variant states it, as `"extracted"`, or
  as `"schematic"` where it carries forms. And `{}` doesn't excuse the first
  rule: a variant whose block's child carries forms, and that keeps that child,
  still states it.

Both are as a stage added to a block breaks each of its variants until it states
the count.

The other refusals: a form that isn't one of the three, when the BUILD file
loads; and when the target is analysed, as a variant's BUILD file can't read its
block's, a field that the block's children don't have, `"schematic"` of a child
that carries no forms, which says nothing, and a `ledare_sweep` of a target that
carries forms, whose variants' forms are left for later.

### What a parent reads of a child

The child's own block under test, the file that its check's first action writes:

- of an **extracted** child, its check's after layout, which holds the module of
  cards, its places, its units, its scale of the stress, its source schematic,
  its LVS report and what its netlist rests on;
- of a **schematic child that carries forms**, its check's before layout, as
  spliced.

A block gives them to its parents through one more target of files by process,
test-only, as its pools are, with the block's visibility, as `<name>_cells` has,
and needing an alias beside an aliased child, as those do. The parent's rule
reads it of the variant's effective children, its own `children` in place of its
block's. A stated child that isn't on the process, and an extracted one that has
no layout there, is refused there, with the field, the child's target and the
process. The parent's pool depends on an extracted child's layout, extraction
and LVS through that one action, on a schematic child's own splice, and on none
of a child's simulations.

Reusing the child's file means that the parent verifies nothing again and
chooses nothing for the child: the layout that passes LVS, the fingers matched
to their devices and the child's own choice of the stress's estimate are what
was prepared for the child's own check. The file is written before that check
plans anything, so it says nothing of the child's results: a parent may simulate
a child whose own suite fails. The first sketch gave the parent's program the
child's extraction, LVS report and cells to build the block from anew, which is
the same work twice, with the child's choices to be carried over by hand.

The parent reads the whole message, though it needs a part. An edit of the
child's requirements then reruns the parent's splice, which writes the same
bytes, so nothing after it reruns.

### The splice

A program of its own, in Rust, which the pool's rule runs after the block under
test's program for a target that carries forms. It reads the parent's message,
`B`, the parent's declarations, and each such child's message, `X`, and writes
the message that the runner reads.

1. **Which instances.** The declarations name each instance's field. The
   instances of the top module whose field is the child's are swapped, and no
   others: a module that another child places below it stays as that child's
   target has it. A field that the schematic places no instance of on this
   process, as under a condition of its parameters, has nothing to swap, and the
   report records it so.
2. **By what.** `X` stands for its source schematic's top, `X.schematic.top`,
   and gives in its place its own top, `X.dut`'s: `<module>_extracted`, or a
   spliced child's module. Each swapped instance's module must be the one that
   `X` stands for. Where it isn't, the parent places the child as another
   circuit than the child's target's, and the splice refuses it, naming the
   field and both modules. This is a check of its own, of the two built files:
   the children test holds a module's generator and parameters to a declared
   child's, not which module a field's instance places. Both names are of
   circuits that the block under test's programs built, the parent's and the
   child's, so they are compared like with like.
3. **What comes along.** `X`'s modules are added, and its `Annotated`s whole.
   The places stay, though no gradient reads them
   ([Estimates, samples and gradients](#estimates-samples-and-gradients)),
   because they are what joins a card to its schematic device. Modules that the
   top no longer reaches are dropped.
4. **One name, one module.** Two modules of one name, as two layouts of one
   circuit give, or a grandchild that two children bring, must be equal in what
   they hold and in what they carry; otherwise the splice refuses them, naming
   the fields that brought them.
5. **The top's name.** Only the top's instances changed, so only the top is
   named anew, as netlist.rs names a module: its base and twelve digits of the
   hash of its content. So a module's name still says what it is, and a plan
   that holds both forms holds two modules.
6. **What stays.** `B.schematic`, the source schematic that a bench's and a
   spec's `schematic()` read, and the parameters, the requirements, the
   estimates of a mismatch and the coupling, which is 0 of every aggressor, as
   before layout.
7. **The report's start** is `B`'s, with the new top's name, the children's
   forms, and the records of the stress that the extracted children's fingers
   take ([What the report records](#what-the-report-records)).

The splice is a function of built messages, so it is the same whether Python or
Rust writes them: it doesn't wait on done/block_under_test_in_rust.md, and adds
no Python.

Step 1 settled what the spliced top keeps of its intents: clearing them is
**required**. Its symmetric pairs name instances that are one module before and
after, but hashing resolves mirrored parasitics through children's symmetry, and
keeping intents fails `validate` on `//blocks/dac_comparator` (axis-mounted
`XC = strongarm_ext`) and on mixed-form pairs, because a module of cards states
no symmetry. The source schematic was validated with its intents, `floating.py`
masks floating gates behind a module of cards (joining all its ports) so
floating-gate checks stay on the source schematic, and an extracted block's
intents are already read from its schematic. So the spliced top clears its
intents, is named by the hash of the rest, and is held to what a testbench's
block needs: its names, and each swapped instance's ports.

### Grandchildren

Each level states the forms of its direct children only, and a child is
simulated as its own target's check is given it.

- **Extracted means the whole subtree.** A child's extraction is flat. Nothing
  below it can be chosen.
- **A child stated as `"schematic"` is as its own target has it,** with its
  children in the forms that it carries. A target that carries none is
  schematics all the way down, as today.
- **A parent opts in twice over.** It names the target, with the `children` that
  a variant already has, and it states the field.

```python
# blocks/comparator: three of its children are laid out.
ledare_variant(
    name = "comparator_children_laid_out",
    block = ":comparator",
    processes = ["gf180mcuD"],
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
    processes = ["gf180mcuD"],
    layout = False,
    children = {"comparator": "//blocks/comparator:comparator_children_laid_out"},
    child_forms = {
        "comparator": "schematic",
        "cdac": "extracted",
        "dac_driver": "extracted",
    },
)
```

So every form that a parent simulates is one that a target of the child's own
states and checks. The splice needs no rule for depth: the comparator's file is
already spliced when the converter reads it.

Each level that isn't drawn lacks its own wiring: here the wiring among the
comparator's children and among the converter's. The report says so of each.

### Estimates, samples and gradients

- **The stress.** An extracted child's fingers carry their diffusion's lengths,
  and the child's scale of Ledare's estimate comes with its module, as the
  child's own exceptions chose it. A session's netlist may carry one scale, so
  every reachable `Body::Cards` module containing PDK device-class MOSFET `X`
  cards (matching `writer/stress.rs::apply_stress`, so a MOSFET-bearing child
  with zero stress-eligible fingers still enforces scale agreement while
  passive-only children such as `cdac_ext` at a different scale are ignored, as
  confirmed in Step 1) that a check's fixtures place, a driver's gate among
  them, must carry the same emitted `Annotated.stress_scale`; the splice refuses
  a check whose MOSFET-bearing children differ, naming them ([Open](#open), 6).
  The parent's report starts with no record of the stress, as a schematic's
  does, and the runner would then skip the read-back, so the splice writes one
  for each estimate that the children's fingers take. It holds three things. The
  children's one choice, as they made it, declined or their own scale: the spec
  test holds the scales read back to the record's choice, and two children at
  0.5 must not be held to 1. The fingers of the extracted modules, each as often
  as the block under test places it. And the children's targets, whose choice it
  is, a field that the record gains: the spec test then words a decline or a
  scale as the child's exceptions file's, not the parent's, and leaves whether
  the choice has anything to rest on to the child's own check, which judged it.
  The parent's own devices are a schematic's, without the stress, and the report
  says so as today.
- **Monte Carlo.** The estimates of a mismatch that a sample deals are the
  check's, so the parent's, as they are for a child's devices in a schematic
  today. An extracted child's devices are dealt by its units, which come with
  its module; the parent's own by device, as before layout. Previously a sample
  refused a module of cards placed more than once, which an extracted child hits
  wherever the parent's schematic places its field twice, a schematic child that
  is placed twice holds it, or a fixture's driver chains it. Step 2 (done) gives
  each placement of a module of cards a module of its own, as a netlist's module
  has, and moves to it what the module carries: its units and its places, found
  by the module that it was made of, and its scale of the stress. It came before
  the attribute so a variant running its block's whole suite works wherever a
  child is placed twice or a bench drives with one.
- **Gradients.** A gradient places fingers in the parent's cell, which doesn't
  exist. The pool's rule already leaves the gradients' cases to a check that
  reads cells, by whether the target gives it any, so they stay Unchecked though
  the children's places are in the fixture.
- **`layout()`.** No area and no width; the coupling into each of the parent's
  sensitive nets is 0, as the parent's wiring isn't drawn.

### What the report records

- **The netlist stays SCHEMATIC.** The module checked is the parent's, a netlist
  of its own devices, and none of the readers that branch on EXTRACTED should
  take a spliced check for one that passed LVS.
- **The forms are a record of their own**, by field: the child's target, its
  form, the module simulated, of an extracted child its LVS report's cell and
  GDS hash and what its netlist rests on, of a schematic child that carries
  forms its own children's records, and of a field that the schematic doesn't
  place, that. So a reader prints the whole tree without another target's
  report.
- **The words follow from the record**: "with cdac as extracted from its layout;
  the wiring between sar_adc's children isn't drawn", and what each extracted
  child's netlist rests on, under its field. The tables and the view print a
  report's words of what it rests on today. The spec test doesn't, so its
  summary gains the lines.
- **A target that carries no forms writes what it wrote**, byte for byte.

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
- **The circuit-only sign-off** of a target without a layout simulates the
  variant's own plain schematic, at its own parameters and children, in pools of
  its own. The forms don't reach it: its diode bias, hot carriers and resistor
  currents are a schematic's.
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

1. **The experiments** *(repository experiments done on 2026-12-08; downstream
   timing pending)*, with prototypes, not production code, measured on real
   blocks (`//blocks/buffer`, `//blocks/inverter`, `//blocks/dac_comparator`,
   `//blocks/cdac`, `//blocks/strongarm`):

   - **Intents and validation:** clearing the spliced top's `intents` is
     **required**. Keeping them fails `validate` on `//blocks/dac_comparator`
     with axis-mounted `XC = strongarm_ext` and on mixed-form pairs;
     `floating.py` masks floating gates behind a `Cards` module (joining all its
     ports), so floating-gate checks stay on the source schematic.
   - **Probes and nominal decks:** probing internal net `mid` inside extracted
     `buffer` (`DUT.XBUF.mid`) resolves and simulates cleanly in `Op` and `Tran`
     on both PDKs (`sky130A` and `gf180mcuD`), and extracted subcircuits match
     their own post-layout decks line for line.
   - **Monte Carlo:** deals a child's units cleanly for single placement; before
     Step 2, multi-placement (`driver(dut(), child = "X1")`, 5 placements) hit
     the old refusal (lifted in Step 2 below).
   - **Stress read-back (`gf180mcuD`):** passes for 1 scale — including mixed
     schematic + extracted MOSFETs and passive-only `cdac_ext` alongside a
     MOSFET child at a different scale (Step 4's same-scale check, extended to
     reachable grandchildren in Step 6, compares the emitted
     `Annotated.stress_scale` across reachable `Body::Cards` modules containing
     PDK device-class MOSFET `X` cards so passive-only children are ignored
     while MOSFET-bearing children with zero stress-eligible fingers still
     enforce scale agreement). Fails for 2 MOSFET scales with
     `"its netlist carries the estimate's scales 0.5 and 1, which the read-back can't tell apart: one a session"`.
   - **Operating point table (`op::Snapshot`):** joins cards with `Place+Unit`,
     `Place` alone, or `Unit` alone into `devices`, and puts unannotated cards
     (neither) into `unjoined`.
   - **Downstream SAR ADC timing** on `/Users/per/prog/ledare-adc-test` (the
     capacitor array spliced into the converter, timing the sine test against
     the schematic to decide [Open](#open), 7): pending (not yet run here).

2. **A module of cards placed more than once, under Monte Carlo** *(done on
   2026-12-08)*. `ledare/toolbox/ngspice/compile/netlister.rs` now gives each
   placement of a multi-placed `Body::Cards` module a module of its own
   (`ledare_cards__<module>__<path>`, via `per_instance`, with the
   `ledare_cards__` prefix enforced on PDK model `.subckt` definitions by
   `ledare/toolbox/ngspice/models/models.py` so generated `Cards` clones cannot
   collide with subcircuits loaded from PDK model files), looks up its `units`
   and `places` (`fingers`) by its original module name (`origins`), and moves
   its `stress_scale` from the replaced `Cards` module to its copies (removing
   the original key only when replaced, while still refusing any pre-existing
   orphan scale key including one spelling a generated clone name). This is the
   one step that changes the simulation pipeline
   (`ledare/toolbox/ngspice/compile`), and it stands without the rest: the old
   refusal met a check after layout whose bench drives the block with copies of
   itself, `driver(dut())`, as the inverter's does, once its spec has a Monte
   Carlo test. Unit tests (`netlister_tests.rs`) replace the old refusal
   assertion and cover multi-placed `Cards` under MC, `stress_scale` movement
   and orphan checks, gradient + MC + stress, missing-units refusal, and
   single-placed preservation. Dual-PDK end-to-end fixture tests
   (`cards_monte_carlo_e2e_test.rs`, on both `sky130A` and `gf180mcuD`) hold
   `driver(dut())`, parallel identical copies, and
   `driver(dut(), child = "X1")`: independent per-copy draws, operating-point
   join, internal-node probing inside a cloned `Cards` scope, and `gf180mcuD`
   stress read-back. Every existing netlist written from valid input annotations
   when no `Cards` module is placed more than once under Monte Carlo remains
   byte-for-byte identical. Durable decision recorded in
   [netlists_and_simulation.md](../../internal/decisions/netlists_and_simulation.md#netlists)
   and
   [ledare/toolbox/ngspice/docs/decisions.md](../../../ledare/toolbox/ngspice/docs/decisions.md#the-simulator).

3. **A block's files reach its parents** *(done on 2026-12-08)*. Added
   `LedareBlockUnderTestFilesInfo` (`ledare/block_info.bzl`) and the `testonly`,
   `manual` `<name>_block_under_test_files` target (`ledare/ledare.bzl`, listed
   in `_VARIANT_TARGETS` of `ledare/sweep/sweep_parts.bzl`) on every
   `ledare_block` and `ledare_variant` (plus the matching
   `<name>_library_block_under_test_files` alias for unfinished and spec-less
   blocks), with the block's visibility. Each target gathers
   `RunnerPoolInfo.block_under_test` per process for schematic (`schematic`) and
   post-layout (`extracted`) pools so building it executes only layout,
   extraction, LVS, and `LedareBlockUnderTest` (zero `LedareSimulate`,
   `LedareCompile`, or `LedareRunnerPlan` actions), and propagates effective
   children's `LedareBlockUnderTestFilesInfo` (merging a variant's `children`
   overrides over its base block's). Verified by analysis tests across
   `ledare/tests/{known_failure_test,variant_test,estimates_test}` (covering
   laid-out blocks, layoutless blocks/variants, spec-less blocks, cross-package
   visibility, `testonly`, aliased children, and analysis refusals), real-block
   analysis and decoded-proto tests in `framework_tests/private`, and
   `bazel aquery` artifact-closure checks on `//blocks/inverter` and
   `//blocks/buffer`. No existing check changes. Durable decision recorded in
   [specs.md](../../internal/decisions/specs.md#the-runner).

4. **The attribute, the splice and the report** *(done on 2026-12-08)*. Added
   `child_forms` on layoutless `ledare_variant` (`ledare/ledare.bzl`,
   `ledare/block_attributes.bzl`, `ledare/block_info.bzl`,
   `ledare/values_rule.bzl`) with all load-time and analysis-time refusals
   (including refusing form-carrying children in any field until Step 6,
   refusing `ledare_sweep` on form-carrying targets, and requiring explicit
   non-inherited `child_forms` or `{}` on variants of form-carrying targets).
   Added the pure-Rust splice binary (`//ledare/spec/dut:splice`) and the
   `LedareSplice` pool action (`ledare/spec/simulation.bzl`, emitted only when
   `carries_forms` is true so targets without forms remain byte-for-byte
   identical), plus `SpecReport.child_forms` (`ChildForm`),
   `ChosenStress.children`, shard-merge checks (`ledare/spec/merges.rs`),
   child-attributed wording and `print_summary` resting lines
   (`ledare/spec/words.rs`), and sign-off table normalization
   (`ledare/signoff/table/spec.rs`). Verified by Rust unit tests
   (`//ledare/spec/dut:splice_test`, `splice_judging_imports_test`,
   `reading_rust_test`, `signoff/table`), Starlark load/analysis tests
   (`//ledare/tests/child_forms_test`), and two dual-PDK (`sky130A` and
   `gf180mcuD`) specimens in `framework_tests/private/child_forms`
   (`buffer_stages_extracted` with Monte Carlo on
   `cycling`/`driver(dut(), child = "X1")` and `buffer_parent_extracted` probing
   `DUT.XBUF.mid`). Durable decisions recorded in
   [specs.md](../../internal/decisions/specs.md#the-runner) (and
   [specs.md](../../internal/decisions/specs.md#area-power-and-delay)) and
   [blocks.md](../../internal/decisions/blocks.md#all-blocks), and documented in
   [writing_a_block.md](../../writing_a_block.md#variants) and
   [writing_a_block.md](../../writing_a_block.md#blocks-of-blocks).

5. **The view and the summary** *(done on 2026-12-08)*. Added `ChildForm`,
   `child_forms`, `child_forms_unwired`, and `block_child_fields` to
   `ledare/view/spec/bench_view.proto` (populated and serialized only when
   `SpecReport.child_forms` is non-empty so targets carrying no forms keep their
   view data, JSON, static fallback, and plain-text summary unchanged), shared
   helpers in `ledare/view/spec/child_forms.rs`, the recursive `Children` tree
   at the top of `summary::render`, the top-row `"Children"` toggle with a
   compact tally by form (`ledare/view/spec/live.rs`, `js/children.mjs`,
   `children.css`), the in-place sliding recursive box (fields, forms, targets,
   LVS cell/GDS digest, unplaced notice, nested grandchildren ready for Step 6,
   and undrawn-wiring note) with Escape/freeze and scroll-into-view for
   click-opened disclosures (`js/detail.mjs`, including both the clicked row and
   its `.dclaim` detail header), `"What the results rest on"` holding and
   counting all spliced `resting` lines, and per-instance form badges
   (`"extracted"` / `"schematic"`) in the embedded schematic views
   (`js/children.mjs` resolving shared-level badge anchors,
   `js/tab_schematic.mjs`, `js/embedded.mjs`), keeping the stage label
   `"before layout"`. Targets without `child_forms` omit the Children templates
   (`live::live_for`), styles (`children.css`, `html::shadow_style_for`), and
   shared-level badge lookup so plain pages keep their baseline markup, CSS, and
   interactive Schematic tab unchanged. Verified by Rust and jsdom unit tests
   (`//ledare/view/spec/...`) and dual-PDK plus real-HTML jsdom end-to-end tests
   on `buffer_stages_extracted`, `buffer_parent_extracted`, plain
   `buffer_parent`, and plain drawn `//blocks/buffer`
   (`//framework_tests/private/child_forms/...`), documented in
   [bench_format.md](../../bench_format.md), and recorded in
   [specs.md](../../internal/decisions/specs.md#the-runner).

6. **Depth** *(done on 2026-12-08)*. Layoutless `ledare_variant` now accepts
   `child_forms = {"<field>": "schematic"}` for an effective child that itself
   carries `child_forms` (`ledare/ledare.bzl`, `ledare/spec/simulation.bzl`,
   `ledare/block_info.bzl`), validating early on `_child_variants` and
   `_block_parameters` that the child has parameters and a spec on every process
   while keeping all refusals intact (`ledare_block`, laid-out `ledare_variant`,
   unstated or `{}` form-carrying children, `"extracted"` on a form-carrying
   child, `"schematic"` on a child without forms, and `ledare_sweep` on a
   form-carrying target). `_runner_first` feeds the child's spliced
   `LedareBlockUnderTestFilesInfo.schematic[pdk]` to `LedareSplice` as
   `--child=<field>|schematic|<target>|<path>`, leaving plain and post-layout
   pools unchanged with zero `LedareSplice` actions or executable dependency.
   `ledare/spec/dut/splice.rs` validates `"schematic"` children (`SCHEMATIC`
   netlist and non-empty `child_forms`, without requiring LVS), recursively
   collects reachable modules and `Annotated` entries with one-name-one-module
   equality (deduplicating shared extracted modules brought by both a
   `"schematic"` child and an `"extracted"` sibling while refusing conflicting
   definitions), enforces same emitted MOSFET stress scale across all reachable
   `Body::Cards` MOSFET modules, aggregates placement-weighted `fingers` while
   preserving leaf extracted targets in `ChosenStress.children`, records nested
   `ChildForm` trees (`form = SCHEMATIC`, `children = child_report.child_forms`,
   `unplaced`), updates `child_forms_resting_lead` for `"schematic"` and mixed
   forms, and keeps unprefixed parent `"without ..."` resting lines only when
   the parent's own top or unswapped sub-modules still contain schematic
   MOSFETs. Verified by Rust unit tests (`//ledare/spec/dut:splice_test`,
   `splice_judging_imports_test`, `reading_rust_test`,
   `//ledare/signoff/table/...`), Starlark analysis tests
   (`//ledare/tests/child_forms_test/...`), and the three-level dual-PDK
   specimen `depth_parent_spliced` in `framework_tests/private/child_forms`
   (placing `:buffer_stages_extracted` as `"schematic"` alongside
   `//blocks/inverter` as `"extracted"`, deduplicating the shared extracted
   inverter module, probing `DUT.XBUF.mid` and `DUT.n1`, running Monte Carlo
   across both placements of the extracted inverter, verifying `gf180mcuD`
   stress read-back and sign-off table consistency, and exercising its real
   verification view, nested Children box, and plain-text summary on both PDKs
   and in jsdom). Durable decisions updated in
   [specs.md](../../internal/decisions/specs.md#the-runner) (and
   [specs.md](../../internal/decisions/specs.md#area-power-and-delay)) and
   [blocks.md](../../internal/decisions/blocks.md#all-blocks), and documented in
   [writing_a_block.md](../../writing_a_block.md#variants) and
   [writing_a_block.md](../../writing_a_block.md#blocks-of-blocks).

7. **The reduced form** *(deferred)*, if downstream timing ever asks for it, as
   a separate proposal of its own.

Steps 3 to 6 change no target that carries no forms, so they rerun no block's
pools. Step 2 changes a program that every pool runs, so every deck is written
again. It writes what is refused today and nothing else anew, so the decks
should come out as they were, and a simulation whose deck is the same doesn't
rerun; the step's merge request says what did.

## Acceptance

- The specimens' checks run on both PDKs, and each extracted child's subcircuit
  in a nominal deck is, line for line, the one that the child's own check after
  layout simulates.
- A probe of `mid`, a net of the extracted buffer's own, resolves in its
  parent's check; the operating point's table lists an extracted child's
  devices; and a Monte Carlo test of the buffer's specimen deals each
  placement's units, its driver's among them.
- On the PDK whose stress is Ledare's estimate, the specimens' reports record
  the estimate, the children's choice and what was read back of it.
- A child stated as `"extracted"` that has no layout is refused at analysis,
  naming its field, its target and the process; a child that fails LVS fails
  with its own message; and a block that names a child that carries forms is
  refused, naming the fix.
- A variant of a target that carries forms is refused where it leaves
  `child_forms` out. With `child_forms = {}` it builds where none of its
  effective children carries forms, and is refused, naming the field, where one
  that it has from its block does.
- The report, the spec test's output, the summary and the page name each child's
  form and what isn't drawn.
- Every target that exists before a step and carries no forms builds after it
  what it built at the commit before it, byte for byte: its block under test,
  its decks, its reports and its pages.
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
4. **Two proposals**, this one and done/block_under_test_in_rust.md.
5. **Monte Carlo of an extracted child that is placed more than once is "more or
   less essential"**, said of whether its step must come before the feature is
   offered. So it is step 2, before the attribute.

## Open

1. **Whether and when to build it.**
2. **The names.** This proposal writes `child_forms`, `"extracted"` and
   `"reduced"`. "View" was avoided, as Ledare's views are its pages.
3. **Where forms may be stated, and whether a parent must state a child that
   carries them.** A variant without a layout only, as written. Letting a block
   state them changes what its check before layout means; letting a target with
   a layout state them gives it a check before layout that isn't the
   schematic's. And a parent states each child that carries forms, as written.
   The alternative is that naming the target is enough, by which a child's
   package can change its parents' checks without their saying so.
4. **The variant's cost.** A variant runs its block's whole suite, on a heavier
   netlist. Its own `verification` limits it to the tests that the children's
   layouts move, at the price of a second spec file, of which the converter
   already has three downstream.
5. **The block's results under the variant's.** The page draws one check's dots
   with the other's thin range for before and after layout. The same pairing of
   the variant with its block would show what the children's layouts moved, and
   would make the variant's page build its block's whole check.
6. **Extracted children at two scales of the stress.** Refused, as written.
   Allowing them takes a read-back that tells a session's scales apart, by
   module, and then a record of the stress for each.
7. **How heavy is too heavy.** A rule: the reduced form is worth designing if
   the tests that the array's layout moves, run on the extracted array, would
   take longer than the converter's whole check takes on schematics today, about
   seven hours at two jobs downstream. Step 1 estimates their time from one
   simulation run both ways, and times them where the estimate is near the line.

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
  converter would simulate a comparator that no target of the comparator states.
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
- **Every instance of the child's module swapped, wherever the package holds
  it**, this proposal's first draft. A child that another child places below it
  would change with it, in a form that the other's target never stated, and two
  fields of one circuit couldn't differ.
- **The children's places left behind**, the first draft too, to keep gradients
  from reading them. A card would lose its schematic device in the operating
  point's table, and the pool's rule keeps the gradients' cases out already.

## Left for later

- **Wiring on the parent's own nets.** Both reports ask for it too, 2 to 8 fF on
  a net between two children, and neither form gives it: the nets aren't a
  child's ports, and the parent has no layout to extract. It grows with depth.
  It is a request of its own, an estimate that a schematic states and that the
  layout and LVS ignore.
- **Forms on a target with a layout**, and of a sweep's variants.
- **A gradient across a parent that isn't drawn.**
- **Two layouts of one circuit in one check.** Their extracted modules share a
  name, which the splice refuses. Naming an extracted module by its cards too
  would allow it.
- **The floating gates' check seeing through a module of cards**, by its source
  schematic's reach, which floating.py already names as what it would take.
- **Extraction cell by cell**, which stays deferred in decisions/signoff.md.
  This proposal reuses each child's flat extraction and extracts nothing new.

## Not measured

- **Whether the extracted array is too heavy.** The report says so of 1,028
  capacitors and about 7,200 parasitics. The only recorded figure points the
  other way: one conversion of the extracted array, driver and sampler together
  in 7 s, against 42 to 60 s for the whole converter as schematics. The two
  aren't like for like. The downstream SAR ADC timing measurement on
  `/Users/per/prog/ledare-adc-test` remains pending ([Steps](#steps), 1).
- **The simulator's side and spliced top validation** *(now measured in
  [Steps](#steps), 1, and multi-placed cards under Monte Carlo built and tested
  in Step 2)*. Only the downstream SAR ADC timing remains unmeasured.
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
  ledare/schematic/procedural/declarations.proto, netlist.rs;
  ledare/circuit/validate.rs, canonical.rs, floating.py;
  ledare/toolbox/ngspice/compile/netlister.rs, bindings.rs;
  ledare/toolbox/ngspice/convert/readback.rs; ledare/spec/spec_report.proto;
  ledare/spec/runner/report.rs, testbench.rs; ledare/spec/words.rs;
  blocks/ota/plain_pair_dut.py.
