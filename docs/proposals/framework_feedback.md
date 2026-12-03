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

- **Rows of cells, and a new well, fold a bound beyond a neighbour into one gap,
  as passive rows did.** PR #83 gave the lowering a passive row's bound beyond
  its neighbour itself where the rows as placed satisfy what would be given
  ([routing.md](../internal/decisions/routing.md#the-lowering), "A passive row's
  bound beyond its neighbour is the lowering's, ..."). Two other bounds still
  fold into one gap: in a stack of three rows or more that holds a row of cells
  (`beyond_neighbours`), `faced` folds its bound into the gap below the upper
  row and `least_apart` keeps every gap as placed
  ([routing.md](../internal/decisions/routing.md#the-lowering), "Where a row of
  cells keeps the rules from a row beyond its neighbour, each gap's least is the
  gap as placed."); and the stacking's rule that a new well stands apart from
  the last one below folds into the gap above the intervening row, which can
  stay in the zero-gap least (and keeps gaps as placed if a passive bound also
  fires and a gap stands under its least). Where a statement (`mirror_y`,
  `half_turn`, or `alike`) ties a gap widened by such a fold to another gap, the
  other gap would take the fold too and pay the bound twice. A survey of 252
  layouts (December 2026; subcells' own drawings not surveyed) found none that
  does today. *Proposal:* carry those bounds to the lowering as #83 carries a
  passive row's, when a layout meets it.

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

- **A parameter that changes only the layout makes two cells of one name**
  (commit 4f51b3de7). Cells are named after their circuit's hash
  (layout_library.md, "A layout is a cell per module, ..."), and the inverter's
  `well_tap_between_rows` changes its layout but not its circuit, as the
  StrongARM's stated `pins` do theirs. So a buffer whose second stage has the
  first's widths and the well tap fails to finish: "two different cells are
  named inverter_a18e6074aa0c", which names neither the instances nor the
  parameter that differs. No declared target meets it, but sweeps.md's example
  of the buffer's sweep did, whose first stage at inverter_x3's widths lacked
  the tap that inverter_x3 sets, and the review found it only by running the
  example. *Proposal:* the error names both instances and the fields in which
  their parameters differ.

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

- **What the room for second cuts costs is nowhere reported** (commit
  7889cfe87). The lowering widens the rows for the second cuts that it tries,
  and nothing says by how much: the double tail's second cuts on `fn` and `fp`
  took 32 of gf180mcuD's 249 µm² and 13 of sky130A's 168 µm² before its dummy
  switches, and 41 of 272 µm² and 7.5 of 179 µm² with them; its tries at
  `clkb`'s gate accesses on sky130A, which kept one cut anyway, 19 µm² (198.5
  against 179.2 µm²). Each was found by drawing the block with the nets stated.
  *Proposal:* the lowering's report of the vias that it kept
  (`Layout._cuts_kept`) also says what the cuts that it doubled took, the cell
  drawn with and without them, which a probe or the sign-off table can show, so
  that a block's author sees where the strict default costs area.

- **A notch that asks to move an access's landing names nothing that moves it**
  (commit afbf3fa04). The StrongARM's latch head, 0.46 µm wide since 8c, faced
  its PMOS row's `outp` gate access's pad across 15 nm under m1's spacing, and
  the lowering refused it, "move the access's landing". The landing's x is its
  contact's, the picture-edit tool's edits keep what the picture says, and an
  empty line inserted below the access moved nothing (tried); what cleared it
  was the rows' gap, at least 1100 nm, found by drawing at 1000 and 1100.
  *Proposal:* the message names the gap between the two rows that would clear
  it, or the lowering widens an `auto` gap to clear a notch of one net as it
  widens one for spacing.

## Tooling and iteration time

- **No tool says what a change reruns, or what its actions cost** (commit
  7ae57b12e, commit 8bf00a53c, Commit 4042632f8, commit ea179842d, commit
  62b8bf346, commit 5e7a6a6ab, commit d9997a1c4, commit 333a32fbf). A merge
  request that says "this simulates nothing again" measures it by hand, each
  time with a script outside git. What the measurements taught:

  - Bazel's summary counts processes, not mnemonics. `--execution_log_json_file`
    gives each spawn's mnemonic as JSON that stock Python reads, but only when
    the command ends, and it is large: 1.6 GB for 98 tests, 12 GB for 14,345
    spawns. The compact log is a zstd stream of `ExecLogEntry` messages, which
    no tool here reads.
  - An action that the local action cache satisfies isn't in the log. So only a
    branch's first build of the targets, or a build in a fresh output base,
    shows what a merge reruns; and a head built with `--disk_cache=` after a
    base built from the disk cache runs every spawn again.
  - `aquery`'s `actionKey` is of an action's command line and its inputs' paths,
    not their contents, so a diff of two checkouts' keys says nothing of what
    reruns.
  - `cquery rdeps` over the blocks' packages gives the universe's closure (7,587
    targets) or crashes. `deps(<targets>) intersect <label>` says which targets
    depend on a label. Two `aquery` steps say which actions read a source:
    `inputs('<the sources>', deps(<universe>))` names the binaries whose
    runfiles hold them, and `inputs('<those binaries>(\.runfiles)?(/.*)?', ...)`
    the actions that run them.
  - A pool's results are named by their requests' hashes
    (`<pool>_simulations/results_<stage>/<hash>.binpb`), so two checkouts'
    result names say which solver requests are new without a log.
  - The log gives a spawn's wall time and peak memory, not its CPU time, and a
    cache hit carries the hit's time. A cached test's time is its first run's,
    at that run's load. Timing one action alone took its command line from
    `bazel aquery --output=jsonproto`, run by hand in the execution root.

  [Measuring a pool](../internal/simulations.md#measuring-a-pool) describes the
  logs and how to fetch a pool's cached requests. *Proposal:* one binary in
  tools/, `bazel run //tools:reruns -- <targets>`, that builds the targets with
  an execution log and prints, by mnemonic and target, the spawns that ran and
  those that a cache served, with their times; that compares two logs' spawns,
  or two output trees' pools, by digest; and that runs named actions again alone
  under `time`, for a merge request's "what reruns" to quote.

- **An edit to a PDK's descriptor reruns every block's layout checks** (commit
  2af4ac56d, Commit 333a32fbf). The descriptor, since commit 333a32fbf its
  compiled binary, is in the runfiles of each block's layout generator
  (`name_layout_generator` depends on `//ledare/pdk:<pdk>_descriptor`) and of
  the spec runners, and LVS's and the extraction's tools depend on both PDKs
  (`//ledare/signoff/lvs:lvs_program` and `:extract`), so a change to any field,
  or, until commit 333a32fbf, to a comment, draws every block's layout on the
  PDK again and reruns its spec checks, and every block's LVS and extraction on
  both PDKs, though nothing drawn changes. Commit 2af4ac56d changed both
  descriptors, and then sky130A's comment that cites its MIM plate's resistance;
  commit 29c77bf7b gave each MOSFET corner its passive corners, and so drew
  every layout and reran every DRC, LVS and extraction on both PDKs again,
  though no deck at typical passives changed; commit 81455b22c moved the tap
  distance and the electromigration limits into `signoff` and answered its other
  hazards; step 4 (commit 16f82bbb7) added Magic's antenna check to sky130A's
  `verification` and `MagicAntenna` to pdk.proto, and so drew all 49 layouts
  again and reran every check and pool's planning on both PDKs, though only DRC
  reads it; and each later step that answers a hazard (5 to 8) edits both
  descriptors again. *Proposal:* each tool reading the part of the descriptor
  that it needs, which a build step extracts from the compiled descriptor, as
  the estimates' readers do (decisions/pdks_and_tools.md, "A program reads the
  part of a PDK's file that it needs, ..."), and LVS's and the extraction's
  tools their process's alone; the descriptor keeps its form. The rows read the
  tap distance (`Tech.tap_distance`), so a layout's part holds it, and an edit
  to any other hazard of steps 4 to 8 would then draw no layout again. 6c
  (commit 18ce8ad1d) moved the answers that only checks and tests read into a
  sign-off file of each PDK's; since commit 333a32fbf programs load the
  descriptor compiled to a binary proto (decisions/pdks_and_tools.md, "A PDK's
  descriptor and sign-off file are compiled to binary protos, ..."), so that an
  edit of a comment reruns its compile alone; the rest stands for an edit of a
  value. Commit e5cfe60b5 added a resistor class to gf180mcuD's descriptor and a
  message to pdk.proto, which every program but the solver kernel imports: 6,980
  actions reran in a run of every test, 6.6 h of action time, 2.6 h of it the
  tests', every layout (67), DRC, LVS, extraction, layout check and planning on
  both PDKs and every Monte Carlo solver action on gf180mcuD (1,049, 0.52 h),
  whose copy of the models changed; no extracted part spares a program whose own
  code changed. Of a class's readers, all but DRC read the resistor classes (the
  layouts, LVS's netlister, the extraction's heads, planning, and the voltage,
  resistor current and matched cuts checks), so a DRC part, 0.059 h there, is
  what an edit of a class alone would spare.

  Two cases of it (commit 62b8bf346, commit 30a628178, commit 18ce8ad1d, commit
  333a32fbf). The voltage figures stay in the descriptor, though 6c moved the
  other sign-off answers out, as `Conditions.resolve` caps every supply that a
  test states by them (`supply_cap`) in every program that resolves a condition;
  so an edit of one reruns every layout and check on both PDKs. The descriptor
  could state each supply class's cap, which `DescriptorTest` holds to the least
  of the voltage figures that a supply bounds, and the figures move to the
  sign-off file. And `//ledare/signoff:report`, one program for every block,
  carries both PDKs' descriptors and sign-off files, so an edit of either reruns
  every layout's sign-off action on both: the PDK's files could be an input of
  the action rather than of its program.

- **The electromigration check's solve is most of a comparator's sweep and of
  its report action** (commit a80b076b3, commit 7a7faac7a, commit 859cfe878).
  With its sessions shared, a StrongARM variant whose layout alone changes took
  57 s of its 68 on sky130A at four workers: its 60 transients took 16 s of wall
  time, and solving each net's networks over every activity's period at the 75
  conditions about 50 s. The check takes each cross-section's current at every
  time of the period (`figures.over_periods`): the StrongARM's report action on
  sky130A takes 56 s (131 s before commit 1ac7d29a4) and the folded cascode's 68
  s (159 s), 31 of its 44.6 s in process the figures over the periods. A report
  action has no deadline, so nothing but Bazel's progress lines says that a
  check grew. The mesh adds to it: a cut's edges are grid lines across its whole
  piece, and `MESH_ASPECT` splits the slivers beside them, so the networks of
  every block's 57 layouts have 3,444,598 nodes against 714,862 before commit
  859cfe878, and the check's actions take 797 s over the 57 targets and up to
  553 MB. *Proposal:* cut the figures over the periods, weighing the times that
  a period takes against the figures' accuracy (at a 200th of a phase the folded
  cascode's were within 0.01); and measure the mesh without the split by aspect,
  which reverses the rule that the user decided on commit 2af4ac56d
  (proposals/done/electromigration.md, decision 12) and so is the user's to
  decide.

- **A tap row adds a resistor network to its net that carries next to no
  current** (commit 5f5f96911). Extraction gives every net between devices a
  resistor network ("Extraction keeps every resistor", signoff.md), a tap row's
  rail and contacts among them, though the contacts carry only the well's or the
  substrate's current, which the models leave at nothing, and a rail that no
  source straps to carries only what flows along it beside the rails that its
  columns also join. On sky130A the low-offset OTA's two new tap rows, 85 µm
  long, added 3,696 resistors between them, about 1,850 each: vdd's network grew
  by 43 % and vss's by 46 %, the netlist by 28 % (16,962 resistors against
  13,266), and its spec's 74 solves after layout took 1,780 CPU-s rather than
  1,180, the longest 128 s rather than 125 (as the disk cache recorded them, at
  other loads). A third tap row, above the bias transistor, would have added
  1,687 more for a margin of the tap distance, so it went. Each of step 5b's
  other merge requests adds tap rows as long as its rows, and pays the same.
  *Proposal:* extraction joins the contacts of a tap row that no source straps
  to into its rail at the nodes where its columns land, rather than giving each
  its resistors, as they carry no current of their own; or a figure of what a
  layout's extracted networks cost a solve, which its author sees beside its
  area.

- **A sweep's report names no commit** (commit 987d6c322). The mirror bank's
  qualification record said that its 7.2 µm point met its output range after
  layout, from a run on 2026-10-26; on main some days later it didn't, at ff and
  fs, -40 °C, 1.552 to 1.5838 V against at least 1.584 V. Nothing says which
  change moved it: the record gives a date and the sweep's report no commit, and
  each guess costs a worktree at a commit, a cold build there and a run.
  *Proposal:* a sweep's report and table name the commit that they ran at, and a
  record quotes it.

- **A `schematic_only` sweep fails every test of a variant whose layout doesn't
  draw** (commit ff33bfa9e). A spec that measures its layout (`test_area`) has
  the sweep draw it, and where it can't, every test of the variant fails at its
  preparation, its schematic's too: 8b-2's probe of the preamplifier at L = 0.56
  µm, whose picture can't draw it (two columns at one x) or whose rows the tap
  distance refuses, lost all 152 of its tests' conditions, which a second sweep
  that named the tests but the area's (`--tests`) measured. *Proposal:* a
  `schematic_only` sweep reports a layout that doesn't draw as the failure of
  the tests that measure it, and runs the others.
