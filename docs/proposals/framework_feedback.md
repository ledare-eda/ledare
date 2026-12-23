<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: what building blocks taught us about Ledare

Status: a list, not one design. When an item is done, remove it here and record
any decision in [decisions/](../internal/decisions); git keeps this list's
history.

An entry is here for one of four reasons: a wrong result that every check
passed, a cost that several blocks or merge requests paid, reruns that cost
hours of simulation, or a gap that a decision or a PDK rule's answer cites by
its title. The list was trimmed to those on 2026-11-23, from 132 entries; git
keeps the rest. A cleanup that adds nothing to what an author or a maintainer
must learn goes in a new list of cleanups, taken as
[cleanups.md](done/cleanups.md)'s steps were, and a wish that one investigation
had isn't recorded: it comes back if it costs again.

## Functionality gaps

- **The lowering keeps no via's pads off a matched strip** (G5). Its
  `same_metal` solve keeps metal off a transistor group's gates, or covers each
  member alike, but nothing keeps a via that lands on a resistor's head from
  standing over that resistor's strip. On sky130A, out's via on the voltage
  divider's R1, where the picture's column rises from the joint of R1's and R2's
  upper heads, stood 0.32 µm over R1's strip on m2 and m3, 1.66 % of its area,
  and R0's and R2's none, so the units' group fell short of the matching test's
  same metal, which the block listed, until G22 widened its matched heads' li
  (proposals/done/pdk_rules.md); the group meets it since. *Proposal:* let the
  lowering hold a matched strip's body as it holds a matched group's gates,
  keeping a via that lands on its head beyond the body, or covering every member
  alike.

- **The symmetry test doesn't compare mirror images' junctions** (commit
  c52e2bd44). It compares the wiring's capacitances and resistances through the
  mirror map, not the devices' source and drain areas and perimeters, which
  Magic computes and the models turn into junction capacitance. So when Magic
  gave the StrongARM's tied dummy switches one side's diffusion each, a
  different side in each half, `outp` with 0.22 µm² more junction than `outn` on
  gf180mcuD, the symmetry test passed, and only the post-layout spec found the
  7.1 mV systematic offset that it gave, after layout and simulation, in its
  systematic offset test's 30 conditions. *Proposal:* compare the junction area
  and perimeter on each node with its mirror node's, as a pair's parasitics are
  compared (not a device's `as` with its image's: a symmetric device's source
  and drain are labels), so that an extraction or a layout that loads one side's
  junctions more fails where the asymmetry is, before the spec.

- **Nothing routes rows that no picture was written for** (commit 6e86266a7).
  The rows engine routed any rows; a picture routes the rows it was drawn for.
  So the tests over a matrix of devices now check placement alone:
  `rows_check_test`'s 41 cases (one to four fingers, widths from the narrowest
  to 10 µm, lengths to 2 µm, multipliers split across rows, mirrored halves
  drawn unalike, dummies at rows that end on other nets than their bulk) pass
  DRC unrouted, `m1`'s least area exempted on the contacts, and the checks of
  `finish` that an open cell can pass, but no LVS, so an extraction of devices
  at those sizes is checked only where a block draws them; dummies tied where
  they are keep LVS on rows of their own (the dummies' cases,
  `ledare/layout/stick/cases/dummies.py`), and a dummy whose gate is routed only
  in the resistor-load preamplifier, on sky130A; and `fingers_test`'s 400 random
  pictures per PDK, which the engine drew whole, are placed only. *Proposal:*
  the quick automatic default that decisions.md's "Routing is authored on placed
  terminals, ..." leaves to be built, first for a row of transistors and its
  taps, a column per net, which the matrix needs.

- **Coupling is coarse to control under `auto`** (commit d631136fc, commit
  64b0fff25, commit 1104ded4f). Derived gaps put metal at its least spacing. The
  levers are a gap stated `at_least(...)`, a shield, and
  `spacing(a, b, times=k)`: per pair of sets of nets, a whole multiple, on every
  metal from `m2` up (`layout.spacing`). Keeping the StrongARM's clock off its
  outputs on gf180mcuD took eight extraction runs, and its latch–pair gap stays
  `at_least(1200)`; each try was a patched layout, 2 to 3 minutes, as a sweep
  varies parameters and those gaps are layout code (commit d631136fc). The
  resistor-load preamplifier's outputs, whose coupling to each other counts
  twice in their difference, coupled 3.51 fF in its first draft (the rows
  engine's layout: 2.36), and its bandwidth after layout was 2.1 % below what
  the picture as built gives (775.4 against 792.1 MHz);
  `spacing(("outn",), ("outp",), times=2)` would hold on the crossing's four
  tracks too, whose lines alternate the two nets and which the half turn
  balances, so the picture kept them apart by order instead, an input's column
  between their columns and the tail's track between their tracks, for 1.65 fF
  (commit 64b0fff25; gap 12 in [routing_pictures.md](done/routing_pictures.md)).
  On sky130A the Miller OTA's compensation, beside the core at the 1.87 µm that
  the routing needs, coupled CC's bottom plate, `out`, to the inputs' wiring
  unequally (0.3495 fF `inn`, 0.3655 `inp`, 1.17 of the symmetry test's
  tolerance); the lever was a least gap between the frames, `compensation_gap`,
  5 µm by a sweep of five values, 96 µm² of the cell (commit 1104ded4f).
  *Proposal:* spacing per layer or per channel, or let the lowering weigh
  declared sensitive nets when it places what is free; and a layout override per
  variant of a sweep, as `--layout` already selects another generator for a
  whole run, or a target that extracts coupling only, so that a gap that no
  parameter states can be swept.

- **A bench can place another block only as a child of the block's parameters**
  (commit 5e7a6a6ab). A bench that drives a comparator's clock from the buffer,
  a gate in place of the driver that no use states, must place a cell that the
  buffer's own suite checks, which the children test allows only at a child's
  parameters: so the clock's driver would be a `BufferParameters` field of the
  comparator's parameters, named in its `children`, which a sweep would vary as
  a size of the comparator, and which would bring the buffer's code into every
  one of the comparator's actions, its layout, DRC and LVS among them, and the
  DAC comparator's, for a stimulus of its activities alone. Step 7a kept the
  comparators' clocks' ideal edges for this, and left the choice to the user.
  *Proposal:* a block's stimuli, `stimuli = {"clock_driver": "//blocks/buffer"}`
  beside `children`, whose built parameters the spec gets apart from the
  block's, which the children test accepts in the benches alone, and whose code
  only the spec's actions and the pools load.

- **A fact that no netlist reads renames its module, as a rule added to a
  matching level and a port's complement do** (commit 56136bbf9, commit
  37b5193d0, commit 3cbe6436e). A preset expands into its geometric intents
  before the module is hashed (decisions.md, "Schematic intents combine
  additively before hashing"), so G.MIM's intent, `NO_MIM_ABOVE`, which the
  moderate and precise presets include since step 8b-1, gave every module with
  such a group a new name: every golden of those blocks moved, by its drawing
  alone, and 5,476 simulations reran, 5.1 h of action time, 16 min on a 32-way
  machine, for a rule that finds nothing in any block. MP.9's,
  `NON_MINIMUM_SIZE`, did it again in 8b-4: 5,603 simulations, 5.08 h, 15.8 min,
  with the Miller OTA's lengthened pair's. Commit 56136bbf9 first brought
  G.MIM's rule with the same metal's intent to spare it, which the user rejected
  (proposals/done/signoff.md, decision 18). A port's complement does it too
  (commit 3cbe6436e): stating clk's complement beside clkb's renamed the double
  tail's module, so its 1,192 simulations, 4,274 s of action time, ran again,
  for decks that differ from main's by the module's name alone. *Proposal:* a
  group states its preset by name and version, which the checkers expand, so
  that a rule added to a level reruns the matching checks alone; or intents, and
  ports' edges and complements, which no netlist reads, kept out of a module's
  hash.

- **Where two rows' implant edges are grid-aligned and an odd number of grid
  steps apart, snapping their seam down leaves a top-to-bottom mirrored stack 5
  nm off its own reflection there.** `boundary` in
  `ledare/layout/rows/stacking.rs` puts the seam halfway between the edges that
  the two rows' implants must reach (`floor(top + bottom, 2)`) and snaps it down
  to the 5 nm grid (`tech.snap_down`); when those edges are an odd number of
  grid steps apart, each seam lands 2.5 nm (half a grid step) low, so in a stack
  mirrored top to bottom a seam and its image are both snapped down and stand 5
  nm off each other's reflection where a reflection would have one snapped up.
  PR #82's survey of layouts marked `top_to_bottom` found six such implant
  shapes on the gf180mcuD mirror bank, three on gf180mcuD `one_frame`, and three
  on the sky130A mirror bank (`nplus`). Implants only; no electrical effect was
  measured. *Proposal:* snap the seam toward the stack's axis where the
  placement knows one; it moves every affected block's implant shapes and so
  their goldens.

## Footguns

- **A bench's energy takes in the trapezoidal rule's ringing at ideal
  complementary clock edges** (commit c2361ebf9). The StrongARM's dummy switches
  turn on as its reset switches turn off, `clkb` against `clk` on both sides of
  a node, at once, with nothing before layout to damp the edges. The trapezoidal
  rule, `Tran`'s default `method`, rings there; the clock sources' currents ring
  with it, and the energy that the bench integrates from them takes the ringing
  in. Before layout the worst energy per decision is 0.462 pJ on sky130A,
  against 0.376 pJ by Gear, and 1.407 pJ against 1.378 pJ on gf180mcuD (its
  reset switches then in one finger). After layout the wiring's resistance damps
  the edges, and the two agree within 0.6 %. A schematic spec's energy passes or
  fails against its limit with the ringing in it, and nothing shows how much of
  it is the rule's. *Proposal:* a spec that integrates a source's charge
  recomputes its worst condition by Gear and reports both figures, so that a
  method that moves the figure shows where it does.

- **A measurement's explicit supply can exceed the test's supply cap** (commit
  0bfafa383). A test's conditions go through `Conditions.resolve`, which caps
  their supplies at the PDK's voltage limit. A measurement instance in a
  `.bench` can set its own condition with `at = pvt(...)`. The runner uses that
  condition as stated. *Proposal:* apply the same cap to explicit measurement
  conditions and report the requested and applied supply when they differ.
  [Runner conditions](../internal/decisions/specs.md#the-runner).

- **A run between two vias can collapse while a rail extends in its place**
  (commit 18d176680). In an earlier Miller OTA layout, an `m2` run between a
  step and a landing beyond a rail's bracket drew at zero length. The rail's
  `m1` extended beneath the 6 µm that the author expected to route on `m2`. The
  layout passed its checks, and the electromigration report gave the first clue.
  *Proposal:* flag zero-length runs by their source names in the Stick draw
  report, or place a landing beyond a bracket as near the rail's end as its
  orders allow.

- **Where a pin stands on its net decides what lies in series, which only the
  spec after layout shows** (commit f3db4c8a9, commit 0799d6898). The voltage
  divider's draft with its tap's rail as `vss`'s pin passed DRC, LVS and the
  matching and symmetry tests, and failed its ratio after layout, 0.14 % off on
  gf180mcuD: the two vias that join the last unit to the rail, 9.6 Ω, stood
  between the chain and the pin. The authored construction it replaced had
  `out`'s port at one end of its joint, so all of the joint's 0.55 Ω stood on
  the lower leg's side of it, which alone would move the ratio by 0.007 %; its
  ratio after layout was +0.0041 %, and the first picture's, with `out`'s pin
  within the joint, −0.0003 %, a difference of 0.0044 % that nothing pointed at.
  The divider's `m3` pins, added for the former `Layout.connect` API, put two
  cuts between the chain and each of `vin`'s and `vss`'s pins, +0.057 % at 2 + 1
  on gf180mcuD. Those cuts matter more for a shorter leg. The pictures in commit
  0799d6898 (its dropped branch, 63b2c448) drew every chain with the same `m3`
  pins and measured +0.1026 % at 3 + 1 on gf180mcuD, past the limit, and its
  review +0.1146 % at 4 + 1 and +0.1355 % at 5 + 1, each with a bottom leg of
  one unit, where the authored construction, whose pins have none of those vias,
  had 0.0036 % at 3 + 1. Its qualification sweep alone showed it; the divider's
  pictures on `main` draw none of those chains. The picture shows what joins
  what, not where current flows from a pin. *Proposal:* the extraction lists
  each port's resistance to each device terminal on its net, which a block with
  a ratio or a sense point reads, as the symmetry test reads couplings.

- **Magic's extraction warnings reach no check** (commit cffc31f24, commit
  16f82bbb7). SKY130's antenna probe found Magic's `extract all` leaving
  feedback entries that no test prints, as LVS passes:

  - "device missing 1 terminal; connecting remainder to node vss" at each of the
    rows' 12 end dummies in the current DAC, the mirror bank and the
    resistor-load preamplifier, which no other block's warns of;
  - "Label "vss" attached to more than one unconnected node", and `vdd`'s, in
    the DAC comparator, which `finish` finds connected.

  A warning that marks a real open or a device extracted otherwise than drawn
  would pass the same way. Magic prints none of them: the antenna check, which
  extracts every sky130A layout in DRC's action since commit 16f82bbb7, sees
  them only in `feedback count`, the same 12 and 4 before its own check, and
  keeps them out of DRC's report, as they are about the netlist that LVS
  compares. *Proposal:* the extraction reports its feedback entries with their
  text (`feedback find` gives each), and a test fails on any that it doesn't
  expect, the end dummies' named once by the rows.

- **Shapes of one net that its runs join through a bend are kept apart** (commit
  7cd391373, Commit b69545f62). The lowering keeps two items of a net a space
  apart on each layer unless a run between them joins them on its layer; one
  that joins them through bends, or through other items, doesn't. So `m3` drawn
  up from one of a resistor head's two landings, across and down to the other,
  the voltage divider's first way to join them on a second layer, was refused:
  the lowering asked 0.84 µm between the loop's leg and the other landing, which
  the head holds 0.55 µm apart at most, and the conflict named neither item nor
  the run that doesn't join them. `draw` completes orders the same way: with a
  hop from the Miller OTA's column K to a via of its own, it completed
  `wire.K.tail-well left of via.K+7.tail (on m4)`, which kept that via's pad an
  `m4` spacing from K and cost 0.515 µm of the gap to the compensation, 15.9
  µm², until the via stood on K. *Proposal:* the proof needs no separation
  between shapes of one net that its runs join on the layer, through bends too,
  so that the lowering holds none apart and `draw` completes no order between
  them; until then, the conflict names the two items and the run that doesn't
  join them.

## Usability and ergonomics

- **A measurement that raises while a spec plans names no condition** (commit
  c2361ebf9). With the StrongARM's output reset switches in two fingers on
  sky130A, the bench's threshold scan raised "threshold scan has no resolved
  negative-to-positive transition" while the spec after layout planned, and the
  plan action's traceback named no condition, test or stage. A probe that ran
  the scan at each of the 20 conditions found the one: fs, 125 °C and a common
  mode of 0.8 of the supply. *Proposal:* the planner names the condition, the
  test and the stage of a measurement that raises.
