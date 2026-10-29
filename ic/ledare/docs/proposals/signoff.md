# Proposal: what a foundry's sign-off would find

Status: a design that the user has decided ([Decisions](#decisions));
nothing is built. No probe has yet measured what its checks would find
in today's blocks; step 1 is that probe. Electromigration belongs to
[electromigration.md](done/electromigration.md), whose steps are all
built. This proposal builds on what that check built: the spec's hooks,
the pool that simulates their states, and the use's temperature and
supplies. It doesn't repeat them.

## Summary

A block can pass DRC, LVS and its post-layout spec and still fail a
foundry's sign-off, a shuttle's precheck, or a reviewer who reads the
design manual. Three reasons:

- GF180MCU's manual tabulates 54 entries that its decks don't code
  (drm_16, "Rules not coded").
- SkyWater flags rules NC, "not checked by DRC", and RC, "required rule
  at the IP level".
- Neither PDK's decks check what voltage a device sees, or whether a
  gate or a wire floats.

This proposal sorts what sign-off covers by three questions:

1. Can a block break it, or is it the chip's (pads, ESD, seal ring,
   fill)?
2. Does the PDK publish what a check needs: a rule's figure, or its
   code in a deck?
3. Does Ledare have the quantity: drawn shapes with their nets, the
   circuit, simulated voltages and currents?

It proposes checks for what all three answer yes. What a PDK doesn't
publish enough to check goes on a list of its own. What it proposes:

- **A catalogue of hazards that every PDK answers.** It is one message,
  `Pdk.signoff`, with a field for each hazard. A descriptor answers each
  hazard in one of three ways:
  - with a deck that it names and that deck's rules;
  - with the figures that Ledare's generic check reads, each with its
    source;
  - as unchecked, with the reason.

  A descriptor that leaves a hazard unanswered fails its test, so a new
  PDK answers all of them and a new hazard fails every PDK until each
  answers it. The checks' code, in `ic/ledare/layout/signoff/`, knows no
  PDK, and Ledare never chooses a figure that a PDK doesn't publish.
- **SKY130's antenna rules**, by Magic's `antennacheck`, which the
  pinned PDK has and Ledare doesn't run. GF180MCU's deck already checks
  antennas.
- **The latch-up tap distance by its context.** GF180MCU's LU.3 and
  LU.4 allow 15 µm, not the 20 µm that Ledare's rows check, wherever an
  NMOS diffusion is within 1 µm of an n-well, and Ledare's rules let
  its rows draw one 0.43 µm away. SKY130's 15 µm holds only where the
  chip marks the block low tap density; elsewhere SkyWater gives 6 µm,
  which sky130A holds blocks to if the probe finds them within it or
  close.
- **Safe operating voltages**: each device's terminal voltages against
  the PDK's figures. Before any simulation, the use's highest supply is
  checked against every device class that the block uses. Then the
  check reads the DC states and the activities' transients that the
  electromigration test's pool already simulates. GF180MCU's figures are
  reliability limits. SKY130's are its models' validity ranges, and the
  report says so. At 1.1 of the 1.8 V supply, SKY130's core devices see
  1.98 V, beyond the 1.95 V that their models cover. `pvt` simulates
  that supply, and every sky130A use states it for its lifetime; both
  come down to 1.95 V, or a use lists the shortfall.
- **Resistor current density**, which both PDKs bound per µm of width
  and the electromigration check doesn't cover.
- **Two of Ledare's invariants**, which need no figure from any PDK:
  - no floating conductor, as SKY130's x.22 requires of IP, checked in
    `Layout.finish`;
  - no floating gate, checked when the circuit is validated.
- **Guidelines with a figure**: GF180MCU's LU.7, SKY130's licon.12 and
  li.2, and others. Each is a hazard of the catalogue, marked as a
  guideline, and fails like a rule unless the block lists it.
- **A sign-off table per block and variant**, generated and checked as
  the qualification tables are, for a reader who doesn't know Ledare's
  checks. For each PDK it says, a line per check, what checked the block
  and what came of it ("Magic's full DRC deck and KLayout's: no
  violations"), not every rule. Detail follows only where there is more
  to say than that it passed: the worst ratio to a figure, what the
  block lists and why, what a check left out. A hazard that nothing
  checked has its line too, with the reason.
- **Columns in a sweep**, so that a search of sizes meets the figures
  as it goes. The voltages cost a sweep nothing more than `em` does:
  they come from the same simulations, which a sweep runs once for all
  its variants since step 10 of done/electromigration.md (!269).

## What Ledare checks today

| Sign-off covers | What checks it | GF180MCU | SKY130 |
|---|---|---|---|
| Width, space, enclosure, area, notch, wide metal, cuts, wells, implants, off-grid geometry, MIM and resistor rules | The PDK's decks (`:<block>_<pdk>_drc`) | KLayout's signoff deck, `decks=all,-density` | Magic's `drc(full)`; KLayout's `sky130A_mr.drc` with `feol`, `beol`, `offgrid` |
| Antenna | The decks | Yes: `antenna.rb`, ANT.1 to ANT.15, with ANT.16's diode credit | No: neither deck as run has antenna rules |
| Latch-up tap distance | The rows (`rows/taps.py`, against `max_tap_distance_nm`) and the decks | Rows at 20 µm. The deck's DF.13 and DF.14 (20 µm for 3.3 V devices, 15 µm for 5/6 V). LU.1 to LU.5 are in no deck | Rows, and Magic's LU.2, LU.2.1 and LU.3, at 15 µm |
| Slotting of metal wider than 30 µm | The deck | MSLOT.1 to .5 and .7 to .9 | None for SKY130's aluminium |
| Space that depends on potential, and voltage domains | The decks, by net | NW.2b, DN.2b, LPW.2b, NAT.6; DV.1 to DV.9, PL.9 | nwell.8 (Magic finds high-voltage wells by their devices), hvi, hvntm |
| Opens, shorts, and shorts through a well or the substrate | `Layout.finish` | | |
| The circuit as drawn: devices, sizes, connections, bodies | LVS (Magic and netgen). An untapped well's devices fail it, because their bodies' net differs from the schematic's | | |
| Matching and symmetry | The matching and symmetry tests, from intents | | |
| Performance at PVT, Monte Carlo, gradients, coupling | The spec after layout, `Spec.coupling` | | |
| Electromigration | `:<block>_<pdk>_electromigration` ([electromigration.md](done/electromigration.md), built) | The design manual's limits (14.2) | The standard cells' tech LEF, at 90 °C |
| Density | Nothing: a die's rules, left out ([What is the chip's](#what-is-the-chips)) | | |
| Voltages across devices, current in resistors, floating gates and conductors | Nothing | | |

## How the checks are built

What Ledare checks of a PDK is spread across three places today:

- the decks that its descriptor names (`Verification`);
- a layout rule that the rows check, `max_tap_distance_nm`, where 0
  means no limit, so a descriptor that leaves it out gets no latch-up
  check without a word (`taps_test.py`, "a PDK without a latch-up
  distance allows any");
- the electromigration check's limits, `Pdk.electromigration`.

A third PDK would have to find each of these. Only the electromigration
limits can't be left out: `tech_test.py` requires them, and the check
fails without them. They also list the layers that no source limits
(`unlimited`), which the check reports as unchecked. The tap distance
can be left out without anything failing, and a hazard that no deck
codes has no place in a descriptor at all. So this proposal extends what
the electromigration check does to every hazard, and moves the
electromigration limits into the catalogue as one of them (decision 2).
It sets out the catalogue and the generic checks first; the checks
themselves follow in [The checks](#the-checks).

### A catalogue of hazards

A hazard is something that sign-off checks and that a block's own
layout or circuit can break. Ledare names each as a field of
`Pdk.signoff`. Every descriptor answers every hazard in one of three
ways, in this order of preference:

1. **The PDK's own deck**, where one checks the hazard: `deck`, naming
   one of the descriptor's decks and the rules that report the hazard
   (`ANT.1`, ...). Ledare runs the deck with its generic runner, as it
   runs DRC today. Only the conformance test reads the rules
   ([Conformance](#conformance)).
2. **Ledare's generic check**, where no deck checks the hazard and the
   PDK publishes its figures. The answer is the hazard's own message of
   figures, with a field, `source`, that names the document they come
   from, which the sign-off table quotes, and a comment beside each
   figure that names its rule, as the layout rules' comments do. A
   check in `ic/ledare/layout/signoff/` reads it.
3. **Unchecked**, with the reason: what the PDK doesn't publish
   ("SkyWater's latch-up rules are under NDA"), or why the hazard
   doesn't apply ("no slotting rule for SKY130's aluminium").

So the rule, for decisions.md, as a change anywhere in Ledare could go
wrong without it:

> **Every PDK answers every hazard of `Pdk.signoff`: by a deck and its
> rules, by the figures that Ledare's generic check reads, each with its
> source, or as unchecked with a reason. Ledare never chooses a figure
> that a PDK doesn't publish.**

The last sentence matches the electromigration check, which fails a use
hotter than every column of limits rather than extrapolate
(`ElectromigrationRules`).

`DescriptorTest` (ic/ledare/layout/tech_test.py) fails a descriptor
that leaves a field of `Signoff` unset, or a hazard's `answer` oneof
empty. It finds the fields by reflection, not by a list of names, as
`requirements.lifetime` finds the use's lifetime requirement by its
type. So a new hazard fails every PDK until each answers it.

```proto
message Pdk {
  ...
  // Was `ElectromigrationRules electromigration`, now
  // `signoff.electromigration`.
  reserved 12;
  // What sign-off checks that a block can break: one field a hazard,
  // each answered.
  Signoff signoff = 13;
}

message Signoff {
  Antenna antenna = 1;
  TapDistance tap_distance = 2;
  WellBias well_bias = 3;
  Voltages voltages = 4;
  ResistorCurrents resistor_currents = 5;
  HighVoltageWells high_voltage_wells = 6;
  // Its figures are `ElectromigrationRules`, as `Pdk.electromigration`
  // holds them today.
  Electromigration electromigration = 7;
  // Guidelines (below): tap contacts, contact coverage, redundant cuts.
  ...
}

// A hazard that one of the descriptor's decks checks.
message DeckRules {
  enum Deck {
    DECK_UNSPECIFIED = 0;
    MAGIC_DRC = 1;
    KLAYOUT_DRC = 2;
    MAGIC_ANTENNA = 3;
  }
  Deck deck = 1;
  // The rules that report the hazard, as the deck names them.
  repeated string rules = 2;
}

message Unchecked {
  string reason = 1;
}

// Each hazard is a message of this shape: a oneof `answer`, whose
// figures are the hazard's own.
message TapDistance {
  oneof answer {
    TapDistances limits = 1;
    DeckRules deck = 2;
    Unchecked unchecked = 3;
  }
  // Marks an answer whose source states it as a guideline, not a rule.
  bool guideline = 4;
  // Where `limits` come from, which the sign-off table quotes
  // ("GF180MCU design manual, 14.3.1"); required with them.
  string source = 5;
}
```

Every figure that a hazard's message holds has a limit or a reason.
None is an optional field whose absence means "unchecked". Some hazards
need no figure from a PDK: a floating gate, a floating conductor. These
aren't hazards of the catalogue but Ledare's invariants on every PDK,
as shorts and opens are; the check cites its sources
([Floating conductors](#floating-conductors),
[Floating gates](#floating-gates)).

*Rejected:*
- The figures in `LayoutRules`, as `max_tap_distance_nm` is. The rows
  draw to the tap distance, but the check is what it serves, and a
  hazard's figures would be split between `layout` and their own
  message.
- The figures in `DeviceClass`. A class states what generators and
  netlists ask for; the figures would grow it with what none of them
  reads, and the catalogue couldn't be checked in one place.
- An optional field per hazard, left unset for unchecked. That is the
  silent default that `max_tap_distance_nm`'s 0 is.
- A deck of Ledare's own per PDK, in KLayout's language, for the rules
  that the PDK's decks don't code. It would write the same rule once per
  PDK, and each new PDK would write it again. It would also rebuild from
  the GDS the nets that Ledare's cells and circuits already have.
  verification.md rejected checking implant rules in Python as "Ledare's
  reading of the rules", but those are rules that a deck checks; no deck
  checks the rules here.

### The generic checks

`ic/ledare/layout/signoff/`, beside the electromigration check's
package, has a module for each hazard. Each is a pure function of what
Ledare already has:

| It reads | Hazards |
|---|---|
| The drawn cell (`Cell.flat`: every shape with its net, layer and rectangle; `fingers.fingers` for the transistors) | Tap distance, guidelines on contacts and cuts, floating conductors |
| The circuit, with its ports' roles | Well bias, floating gates |
| Each device's terminal voltages and currents at the spec's DC states and over its activities, from the electromigration test's pool | Voltages, resistor current, high-voltage wells (with the cell) |

Each check returns findings. A finding gives:
- the hazard;
- where it is: net, device, terminal pair or layer, and the place in
  the cell in µm;
- the worst value, the limit and their ratio;
- the state and condition, where simulated;
- the source and whether it is a guideline.

A `SignoffReport` (verification.proto) collects them, and lists every
hazard that is unchecked with the descriptor's reason. The rows' tap
check (`rows/taps.py`) calls the tap distance's module, so that drawing
and checking hold to one rule. The tests are built as the
electromigration test is: a rule in ledare.bzl writes their arguments
from LedareBlockInfo and LedareLayoutInfo, and the report goes to
Bazel's undeclared outputs.

### Conformance

A deck's answer is a claim: that the rules it names catch the hazard.
For each hazard, a fixture is drawn with Ledare's API from a PDK's
rules (`Tech`), so that one fixture serves every PDK. Examples:
- a least gate on a long `m1` wire, for the antenna;
- an NMOS finger beyond the tap distance, beside an n-well;
- a well on a net above the high-voltage threshold, without its marker.

`ic/ledare/layout/signoff/conformance_test.py` runs each fixture on
every PDK, with the tools that the layout tests get:
- a hazard that a deck answers must make the deck report one of the
  rules that the answer names;
- one that Ledare's check answers must give a finding;
- an unchecked one must be reported as unchecked.

A PDK update that renames a deck's rule, or a deck option that drops it
(as `-density` drops the density rules), then fails a test, as "a test
checks that narrow implants fail on both PDKs" does today
(verification.md). This extends the PDK conformance suite
(pdks_and_tools.md, "Every PDK passes a conformance suite") from
simulation to sign-off.

### What a block author meets

- **Nothing to write for most checks.** They read the drawn cell, the
  circuit, and the DC states and activities that the spec already
  declares (`@operating_point`, `@activity`; specs.md, "Hooks, DC
  states and activities").
- **Invariants fail where the mistake is made**, with no list of
  exceptions: a floating gate when the circuit is validated, a floating
  conductor in `Layout.finish`.
- **Tests per block and PDK**, which `_layout_checks` makes beside the
  matching and electromigration tests:
  - `:<block>_<pdk>_signoff` runs the checks that need no simulation,
    on the cell and the circuit that the layout action wrote
    (`LedareLayoutInfo`), in seconds.
  - `:<block>_<pdk>_voltages` runs the checks that read simulations,
    from the electromigration test's pool.
  - A hazard that a deck answers runs in `:<block>_<pdk>_drc`, which
    runs every deck that the descriptor names; SKY130's antenna check
    joins it.
- **A shortfall fails the test unless the block's BUILD.bazel lists
  it**, in `known_violations`, and a check with nothing to read fails
  unless `unchecked` names it. These two attributes serve every check,
  the existing ones too, whose own attributes they replace ([Exceptions
  and opt-outs](#exceptions-and-opt-outs), decision 1).
- **The use's supplies**, which the voltage check reads, are those that
  the use already states for its lifetime, in `ledare.Lifetime`, as
  decision 2 renames `ledare.Electromigration`.
- **The sign-off table**, `<name>_signoff.md`, which `bazel run
  :<name>_signoff_table -- --update` writes and the README links to
  ([The sign-off table](#the-sign-off-table)).
- **Columns in a sweep** ([sweeps.md](../sweeps.md)), beside `em`:
  each variant's shortfalls, counted with those that the block lists,
  as `em` counts its own (a sweep reads no lists). A variant's sizes and
  bias are what move a device's voltages and a resistor's current, so a
  sweep of them meets the figures as it searches.
  - The voltages come from the electromigration check's benches, whose
    results depend on the schematic and the use alone, not on the
    layout. So done/electromigration.md's step 10 (!269) shares them
    across a sweep's variants with `em`'s, and they cost a sweep
    nothing more than `em` does.
  - The checks that need no simulation read each variant's cell and
    circuit, in seconds.
  - A hazard that a deck answers counts in `DRC`, as the DRC test runs
    it.

  There are two columns, as there are two tests: `signoff` for the
  checks that read the cell and the circuit, and `volts` for those that
  read simulations. A `schematic_only` sweep, which draws no layout,
  runs what needs none: `volts` all but the high-voltage wells, which
  read the drawn marker, and `signoff` the well bias. So a screening
  sweep of sizes and bias meets the voltage figures before any layout
  (decision 8).

### Exceptions and opt-outs

A block author tells the checks two things, in two attributes of
`ledare_block` and `ledare_variant`, which every check reads in the
same form (`layout_matching_test`, for a layout that a package keeps,
takes `known_violations` too):

```starlark
ledare_block(
    name = "comparator",
    ...
    # What a check finds that the block accepts, by PDK, check and item.
    known_violations = {
        "sky130A": {
            "matching": {"M1/M2: dummies": {"why": "..."}},
            "electromigration": {"vdd: m3": {"at_most": 1.3, "why": "..."}},
        },
    },
    # The checks that have nothing to read in the block, on every PDK.
    unchecked = {
        "drops": "clocked: its spec refuses DC states",
    },
)
```

- **A check is named by one key**, which its line of the sign-off
  table also shows: `drc`, `matching`, `symmetry`, `drops`,
  `electromigration`, `postlayout` (the spec after layout), and each
  hazard of the catalogue by its field (`antenna`, `tap_distance`,
  `voltages`, ...). A hazard that a deck answers has its own key,
  though the DRC test runs it. LVS and the invariants take no entries
  (below).
- **An item is the shortfall as the check's failure names it**, so that
  an author copies it from the failure:
  - for `drc` and a hazard that a deck answers, a rule, as the DRC
    test prints it;
  - for `matching` and `symmetry`, a matched group and a rule,
    `M1/M2: dummies`, `M1/M2: same coupling`, the group by its members
    in any order, as `known_mismatches` names it today (`X1:M1/M2` for
    a group of a block placed as `X1`); or, for `symmetry`, a parasitic
    that `ParasiticSymmetry` compares with its mirror image, as the
    report names it, `capacitance between M1.d and vss`;
  - for `drops`, a group, `M1/M2`;
  - for `electromigration`, a net and a layer, `vdd: m3`;
  - for a hazard, what its check measures: a device and a quantity,
    `M3: V_GS`; a device's diffusion, for `tap_distance`; a net and a
    layer, for `redundant_cuts`;
  - for `postlayout`, a test of the spec and an expectation, `delay:
    energy`, over all its conditions, as the qualification table names
    its rows. `known_postlayout_failures` named a PDK alone.
- **An entry is `why`, and `at_most` where the check holds a PDK's
  figure**: the worst ratio to the figure that the block accepts, above
  1, as `known_overcurrents` states it today. The checks that hold one
  are `electromigration`, `tap_distance`, `voltages`,
  `resistor_currents` and the guidelines with a figure; `drc`, the
  hazards that a deck answers, `matching`, `symmetry`, `drops`,
  `postlayout`, `well_bias` and `high_voltage_wells` check rules, or
  tolerances of Ledare's own. The
  BUILD file fails to load on an entry without a reason, on `at_most`
  where the check holds no figure or its absence where it does, and on
  a check that Ledare doesn't have.
- **Every check is strict both ways, and keeps running.** It fails on a
  shortfall that isn't listed, on a listed one that no longer falls
  short or exceeds its `at_most`, and on an entry that names nothing
  that it measures. A listing tags no test manual, so the block's other
  items stay checked: verification.md rejected `known_asymmetries`'
  form, by PDK with the test manual, for the matching and symmetry
  tests for this reason, and the same reason holds for every check.
- **`unchecked` names a check that has nothing to read**, the same on
  every PDK, as `no_electromigration_check` does today: the check
  requires it there, refuses it where it has something to read, so that
  it can't go stale, and reports "unchecked: <why>". A check has
  nothing to read where what it reads is missing: `electromigration`
  and `voltages` where nothing declares a DC state or an activity (a
  spec that refuses both, or no spec), and then the use states no
  lifetime; `drops` where the spec declares no DC state. The symmetry
  test's drops are a check of their own, `drops`, as they alone read a
  DC state: a block whose spec refuses DC states names it once, for
  every group, where the StrongARM and the double tail list
  `same drops` today for each group and PDK, in `known_mismatches`.
- **No failing check stops the others**, so that work on a block can
  go on until it passes. Each check reads what the layout action drew,
  or simulations of its own, and none waits for another's verdict, but
  one: the post-layout spec simulates the extracted netlist only with a
  passing LVS report, as a netlist that doesn't match its schematic
  simulates a circuit that doesn't exist (verification.md, "Post-layout
  results need a layout that passes LVS"). A short, an open or a
  floating conductor stops the layout in `finish`, before any check, as
  a short or an open does today, naming where it is.
- **A listing either accepts a trade-off or marks the block
  unfinished.** A shortfall of `drc`, of a hazard that a deck answers,
  or of `postlayout` is one that a foundry or the block's use rejects
  (decision 10). Listing one
  keeps `bazel test //...` green and the block's other checks running,
  so that the block can be worked on in main, but marks it unfinished:
  `name` and `name_<pdk>_gds` fail to build, printing the entries, so
  that no parent and no chip uses it, as
  `known_postlayout_failures` does today (verification.md, "A block
  with a known post-layout failure can't be used by other blocks"). Its
  post-layout tests pass when exactly the listed expectations fall
  short, rather than being tagged manual, so that its other
  requirements stay checked, and its tables' checks run in `bazel test
  //...`. A listed shortfall of any other check is a trade-off that a
  finished block accepts, with why.
- **A DRC violation's `why` says whose it is** (decision 10). With the
  rows and the pictures, Ledare's rules should draw what the decks
  accept, so a violation is a gap in them, which the entry names and
  framework_feedback.md records. With the lower-level APIs, the
  author's geometry can be the cause: authored routing models clearance
  conservatively and is "not a complete DRC engine" (routing.md). An
  antenna is often the block's: its wiring makes it, and Ledare draws
  no diode to protect it.
- **LVS and the invariants take no entries.** A layout that doesn't
  match its schematic is Ledare's error whatever API drew it, a gap in
  what `finish` or a check before LVS catches, closed there
  (verification.md, "A generated layout that fails LVS fails the
  build"): the post-layout spec fails to build, and the block's other
  checks still run. The invariants fail where the mistake is made,
  whoever made it, as an open does.

What moves:
- in the blocks: `known_mismatches` in nine blocks' BUILD files and
  `no_electromigration_check` in three; no block lists
  `known_overcurrents`, `known_asymmetries` or
  `known_postlayout_failures` today;
- in Ledare: the macros and providers that carry the five (ledare.bzl,
  block_info.bzl), the protos that hold them (parameters.proto,
  verification.proto, sweep.proto), the code that reads them
  (layout/check.py, matching.py, mirror.py, the electromigration
  package, spec.py, child.py, children.py, requirements.py, the
  sweep), and the fixtures of Ledare's own tests that use them
  (`known_failure_test`, `variant_test`, `layout_size_test`,
  `block_info_test.bzl`);
- in the docs: the decisions that state the old forms
  (verification.md's "Shortfalls are listed by PDK, group and rule",
  "Shortfalls are listed by PDK, net and layer", "The symmetry test
  reads the parasitic rules of `known_mismatches`", "A known
  post-layout failure is a manual test, not a red one" and "A block
  with a known post-layout failure can't be used by other blocks"; the
  entries of specs.md, blocks.md, rows.md and schematics.md that name
  them; done/electromigration.md's decisions 2, 6, 10, 11, 14 and 17), and
  the guides that show them (writing_a_block.md, layout.md, sweeps.md,
  intents.md).

So the second rule, for decisions.md:

> **A check's accepted shortfalls are entries of `known_violations`,
> and its opt-out a key of `unchecked`; no check adds an attribute of
> its own.**

### The sign-off table

Its reader doesn't know what Ledare checks: a reviewer, a designer who
uses the block, an agent comparing blocks. The table tells them, for
each PDK, every check that ran on the block, what ran it and what came
of it, so that what a pass covers, and what it doesn't, needs no
knowledge of Ledare's features. It is abbreviated: a line per check,
not per rule, and a check that passed says so in a few words. Detail
follows only where there is more to say:
- the worst value against a figure, as a ratio, and where;
- what the block lists, with why and the bound that it accepts, and
  that the block is unfinished, where it lists a shortfall that marks it
  so;
- what a check left out, and why: a deck's options, the layers that a
  source doesn't limit, a hook that the spec refuses;
- the kind of figure where it isn't a rule: model validity, a
  guideline.

A hazard that nothing checked has its line too, with the descriptor's
reason, as do those that the PDKs don't publish enough to check. A last
line names what is the chip's ([What is the chip's](#what-is-the-chips)),
and a block without a layout says that its layout's checks don't apply.

For the resistor-load preamplifier on sky130A, abridged, with the lines
of checks that aren't built yet in their form, without figures:

| Check | What checked it | Result |
|---|---|---|
| DRC | Magic's `drc(full)`; KLayout's `sky130A_mr.drc` with `feol`, `beol` and `offgrid` | No violations. Density isn't checked: its rules are a die's |
| LVS | netgen, against the schematic | Devices, sizes, connections and bodies match |
| Antenna | Magic's `antennacheck` | …. Magic models no antenna diodes, and the block draws none |
| Matching | The intents of `M1` and `M2` (precise) and of `R1` and `R2` (moderate) | Every rule met |
| Symmetry | The mirrored parasitics that `ParasiticSymmetry` asks for, and the matched groups' wiring drops at the typical DC state | Every rule met |
| Electromigration | SKY130's limits, from the standard cells' tech LEF at 90 °C, at the spec's 3 DC states, every MOSFET and passive corner and the use's supplies | Worst 0.88 of its limit, the straps' `via2`. `li`, `contact` and `capm` unchecked: the LEF doesn't limit them. No activity: "biased at DC: ...", as the spec says |
| Tap distance | SkyWater's 6 µm, outside areaid.ld | Worst …, and where |
| Voltages | SKY130's model validity ranges, not limits for a device's life | Worst …, and where |
| Well bias | | Unchecked: SkyWater's latch-up rules are under NDA |
| Spec | Its requirements, before and after layout, at their conditions | All pass |
| The chip's | | Pads, ESD, the seal ring, fill and density: no block's check settles them |

**How it is made.** Every block and variant has one, `<name>_signoff.md`
beside its BUILD.bazel, not only those with a qualification table
(three of the 17 blocks have one today). `bazel run
:<name>_signoff_table -- --update` writes it from the checks' reports,
and `:<name>_signoff_table_check`, which `bazel test //...` runs, fails
if the file isn't what they say, as the qualification table's check
does (specs.md, "Current qualification tables are rendered from
reports, which are build outputs"). It runs for every block, a block
whose post-layout spec falls short too, since its post-layout tests are
no longer manual ([Exceptions and opt-outs](#exceptions-and-opt-outs)).

**The reports are build outputs.** DRC, matching, symmetry and
electromigration are tests today, which write their reports to the
tests' undeclared outputs, where no build action can read them. Each
becomes a report action, which writes its report whether or not the
block passes, and a test that reads it, as LVS
(`name_<pdk>_lvs_report`) and the spec's checks are already. No check
runs twice, and no test's verdict changes.

**Its words are the reports' and the descriptor's**, never the block
author's: each report says what ran (a deck and its options, figures
and their source), what it found, what the block lists and why, and
what it left out and why. So each hazard's figures carry their source
as a field, which `DescriptorTest` requires. A ratio has two
significant figures, so that a change that moves one by less than that
leaves the file as it was.

### Adding a PDK, adding a hazard

- **A new PDK**: answer every field of `signoff`, each figure with its
  source. `DescriptorTest` names what is unanswered, and the
  conformance fixtures show whether the named decks' rules catch what
  the descriptor says they do.
- **A new hazard**: add a field of `Signoff`, its check in
  `ic/ledare/layout/signoff/` and its fixture. Every descriptor fails
  until it answers the hazard, possibly as unchecked with a reason,
  which the sign-off table then shows.

## The checks

Each subsection says what the PDKs publish, how the check reads it, and
each PDK's answer.

### SKY130's antenna rules

SkyWater publishes its antenna rules (rules/antenna.html):
- ratios of a node's conductor area to its gates' area, per layer: poly
  50, li 75, metals 400, contacts 3, vias 6;
- for the sidewall area, each layer's thickness;
- a diode's credit: K times its area, and a bonus.

Magic codes them in its extraction style
(`sky130A/libs.tech/magic/sky130A.tech`, lines 5074 to 5087), and its
`antennacheck` command checks an extracted cell. The pinned PDK's own
script runs `load`, `select top cell`, `expand`, `extract do local`,
`extract no all`, `extract all`, `antennacheck`
(`libs.tech/magic/check_antenna.py`, lines 84 to 93). Neither of
SKY130's decks, as Ledare runs them, checks antennas (`eda.py` has no
`antennacheck`). GF180MCU's KLayout deck checks
antennas already: `antenna.rb`, which `decks=all,-density` keeps, the
ratios of drm_08 with the diode credit of ANT.16.

The check: a third deck kind, `Verification.magic_antenna`, which
`eda.py` runs after extraction in the DRC test, as `pdk_drc` runs the
others. It counts Magic's feedback entries by gate, as Magic's DRC is
counted by error area. Its answers:
- sky130A: `deck { MAGIC_ANTENNA }`;
- gf180mcuD: `deck { KLAYOUT_DRC, rules: ANT.1 ... ANT.15 }`.

The probe establishes the report's format.

What its descriptors' comments record:
- **Magic's figures are no looser than SkyWater's.** Its `via` ratio is
  3, with K 18, against SkyWater's via.1, 6 with K 36. Its thicknesses
  are its own `height` lines: `m1` 0.36 µm against SkyWater's 0.35,
  `m3` and `m4` 0.845 against 0.8, `m5` 1.26 against 1.2.
- **Magic models no diodes**: "checks w/diode diffusion are not
  modeled". Ledare draws no antenna diodes, so this costs nothing today
  ([layout_coverage.md](../layout_coverage.md), "Antenna protection").
  Once it does, a gate that a diode protects still fails on SKY130,
  until the diode is listed.
- **GF180MCU's deck credits n-well area as diode area** (`antenna.rb`,
  line 25), which drm_08 doesn't. Only a gate whose node reaches an
  n-well tap gains from it.

A block's pins reach its gates, and a parent's wires add to their
antennas. A parent's DRC checks its layout flat, so it checks the
antennas that its wiring makes. The chip's wiring is beyond Ledare;
reporting each pin's gate and diode area for the chip (as a LEF's
`ANTENNAGATEAREA` does) is later work, for when Ledare writes abstracts.

*Rejected:* an antenna check of Ledare's own, from figures in the
descriptor. It would be a second reading of SkyWater's tables where the
PDK ships one, and GF180MCU's deck already codes them; it would only
pay where Magic misses a diode, and Ledare draws none.

### Latch-up: the tap distance by its context

**GF180MCU.** LU.1 to LU.4 (drm_14_3_1;
`tables_clear/55_Latch-up_152.csv`) bound the distance from a tap to
every point of the boundary of the diffusion that it guards. Outside
deep n-well:
- LU.3: from a substrate tap to NCOMP outside an n-well;
- LU.4: from an n-well tap to PCOMP inside the n-well.

The bound depends on y, "Minimum NWELL to (NCOMP outside Nwell)
space", within 50 µm:

| y | 3.3 V devices | 5/6 V devices |
|---|---|---|
| ≥ 2 µm | 50 µm | 15 µm |
| ≥ 1 µm and < 2 µm | 30 µm | 15 µm |
| < 1 µm | 15 µm | 15 µm |

They are rules, not among drm_16's uncoded guidelines (LU.7 to LU.10),
yet the pinned deck has no LU output. The deck codes DF.13 and DF.14 (20
µm for 3.3 V devices, 15 µm for 5/6 V), and Ledare's descriptor states
their 20 µm for every device class.

But Ledare's descriptor lets its rows draw NCOMP as close as DF.16's
0.43 µm to an n-well (gf180mcuD.textproto, `nwell` and `diff`). Wherever
an NMOS row is that close to a PMOS row's well, y < 1 µm, and LU.3 and
LU.4 allow 15 µm where the rows allow 20. 5/6 V devices would also be
held to 20 µm rather than 15, though no block uses them yet. The probe
measures which blocks have a diffusion between 15 and 20 µm from its
tap.

**SKY130.** The descriptor's 15 µm is what Magic checks: LU.2, LU.2.1
and LU.3, in `drc(full)`. But Magic draws its LOWTAPDENSITY marker over
the top cell, shrunk by 250 µm, under the comment "check 15um distance
to taps (otherwise 6um is used)". SkyWater's layer table says of
areaid.ld, 81:14:
- "Low tap density (15um between taps) area. Must be at least 50um from
  padframe";
- its "6um tap to diff rule will not be checked in this region", which
  "can only be used if there is low risk for latchup";
- it "will be reviewed during PDQC".

So 15 µm holds for a block only where its chip draws areaid.ld over it,
50 µm or more from the pad frame; elsewhere the limit is 6 µm. The rest
of SkyWater's latch-up rules are under NDA (known_issues, "Latchup and
soft design rules"). sky130A holds a block to 6 µm, what SkyWater
publishes for an area that the chip doesn't mark, if the probe finds
today's blocks within it or close (decision 4).

**The check.** `Signoff.tap_distance` gives, for each device class, the
rules that bound a diffusion's distance to its tap. Each rule is a table
of steps: from a least well space, a greatest distance. A rule with a
flat limit is one step. The check takes the least distance that any of
the rules allows.

| | Rules |
|---|---|
| gf180mcuD, `core` | DF.13 and DF.14, one step (20 µm); LU.3 and LU.4, three steps (15, 30 and 50 µm) |
| gf180mcuD, `thick_oxide` | DF.13_MV, DF.14_MV and LU.3, LU.4 for MV: 15 µm |
| sky130A | 6 µm, one step, outside areaid.ld (decision 4) |

For each transistor diffusion, the check measures:
- its distance to the nearest tap contacts of its body, around wells as
  `rows/taps.py` measures it today;
- y, from the cell's n-wells and NCOMP within 50 µm.

The rows call the same module, so a picture's rows get taps by the
limit that the check holds them to. The check covers the whole cell,
including resistors' taps and `substrate_tap`, in the signoff test.
`LayoutRules.max_tap_distance_nm` goes.

LU.5 asks for a guard ring around native NMOS. The descriptors have no
native devices, so the descriptor's comment notes it for the day one
comes. LU.7 is a guideline ([Guidelines](#guidelines-with-a-figure)).

*Rejected:* a flat 15 µm on GF180MCU. It is simpler, and holds
anywhere, but it is stricter than the rule wherever wells are 1 µm or
more away, and another PDK's rule may have steps that no flat value
states.

### Well bias

GF180MCU's LU.9 and LU.10, among its uncoded guidelines, connect n-well
taps to the highest potential and the substrate to the lowest. Ledare
can check them statically, from the circuit and its ports' roles. It
draws no isolated p-wells, so:
- every PMOS body is an n-well, and must be on a net of a `SUPPLY`
  port;
- every NMOS body is the substrate, and must be on a net of a `GROUND`
  port.

The check flattens a parent's children, so it sees a child's body as
the parent connects it. A source-tied PMOS, in a well of its own, breaks
LU.9's letter on purpose (layout_coverage.md, "Separate wells"), and its
block lists it with why. SKY130 answers unchecked: SkyWater's latch-up
rules are under NDA. The guidelines are checked in this static form,
not left unchecked as words (decision 6).

### Safe operating voltages

**What the PDKs publish.**

GF180MCU (drm_14_1) states reliability figures:
- the gate to any other node of the FET, DC: "3.63V (for thin oxide),
  6.5V/6V for 5V/6V process thick gate". Which of the two applies to
  `nfet_06v0` used at 5 V, the descriptor's thick-oxide class, is
  resolved when its figures are written.
- the supplies' 10 % overshoot tolerance, Vddmax = 1.1 × VDD;
- for hot carriers, keep Vds at or below Vddmax;
- the 2 fF/µm² MIM's maximum operating voltage, 6.6 V
  (`docs/analog/spice/elec_specs`, `6_Passive_Elements*.csv`).

A gate may exceed its DC maximum periodically, at a duty cycle set by
"TDDB lifetime at that duty cycle", for which the manual gives no
figure.

SKY130's device details give each device's "Operating Voltages where
SPICE models are valid":

| Device | Range |
|---|---|
| `nfet_01v8` | V_DS 0 to 1.95 V, V_GS 0 to 1.95 V, V_BS +0.3 to −1.95 V |
| `pfet_01v8` | V_DS 0 to −1.95 V, V_GS 0 to −1.95 V, V_BS −0.1 to +1.95 V |
| `nfet_g5v0d10v5` | V_DS to 11.0 V, V_GS to 5.5 V, V_BS to −5.5 V; `pfet_g5v0d10v5` mirrored |
| MIM | 0 to 5.0 V across its plates |
| `res_high_po` | 0 to 5.0 V across it |

These aren't limits for the device's life. SkyWater states none for its
1.8 V and 5 V devices. Its high-voltage devices' failure points (hv.rst:
gate oxide 7.3 V for NMOS and 8.1 V for PMOS, junction 11 V) are "not
operating voltages". But outside the ranges, a simulation is outside
what its models were fitted to, and a spec's result there means
nothing. So a range is a figure that Ledare can hold a block to, and the
report labels it model validity. sky130A is held to them, so labelled
(decision 3).

Neither PDK's models carry ngspice's safe-operating-area parameters
(`vgs_max`, `vds_max` and the like) for these devices. Only SKY130's
20 V devices have `.param` values by those names, which nothing reads.
SKY130's CVC files give `Vgs=1.8 Vds=1.8` for its 1.8 V devices and
nothing for `g5v0d10v5`; GF180MCU has none. So the figures go into the
descriptors, from the documents.

**The check.** `Signoff.voltages` gives each class's figures, and its
`kind`: `RELIABILITY` or `MODEL_VALIDITY`. Each figure is a limit or a
reason:
- for a device class: the gate (|V_GS|, |V_GD|, |V_GB|), drain to
  source (|V_DS|), and each body junction's forward bias;
- for a capacitor or resistor class: across its terminals.

It holds magnitudes, and the body's forward bias, the one part of a
range whose sign matters. SKY130's ranges are written for a device in
its usual polarity, with V_GS from 0. An NMOS switch whose gate is below
its source, or a MOSFET whose drain and source swap, is outside
"0 to 1.95", but its models still hold. *Rejected:* holding the signed
ranges.

**In three parts, cheapest first:**

1. **The use's supplies against each class.** At DC, no node of a
   circuit of MOSFETs, resistors and capacitors rises above its highest
   voltage source or falls below its lowest, since every element's
   current flows from its higher terminal to its lower. So the span of
   the use's supplies bounds every DC terminal voltage of a block whose
   bench drives it from them; a current source in the bench is the
   exception, which part 2 sees. This needs no simulation: only the
   use's `supply_scales` (`ledare.Lifetime`, decision 2), the
   descriptor and the classes that the circuit's devices name.
   - On gf180mcuD, 1.1 × 3.3 V is 3.63 V, exactly the limit.
   - On sky130A, 1.1 × 1.8 V is 1.98 V, beyond the 1.95 V of every
     1.8 V device's models. Every sky130A use that states its lifetime
     states `supply_scales: [0.9, 1.0, 1.1]` today, in its requirements
     file or in the SAR ADC's shared constant
     (`cdac/requirements/sar_adc.bzl`). So each of them fails, and every
     sky130A spec that runs `pvt` simulates its core devices outside
     their models at 1.1. Each use comes down to at most 1.95 / 1.8 =
     1.083 of nominal, or lists the shortfall, and so does `pvt`
     (decision 3, step 6).

   A target with no DC state or activity to check states no supplies,
   and names `voltages` in `unchecked`, as it does `electromigration`
   (the CDAC, the DAC comparator and the RC low-pass, which list
   `no_electromigration_check` today).
2. **The DC states**, which the electromigration test's pool already
   simulates at the use's temperature and supplies, at every MOSFET
   corner with every passive corner: the operating point, then each
   device held at its terminals' voltages. Its benches keep only the
   currents. They would also keep each device's terminal voltages from
   the operating point, which they already read to hold the devices
   (`operating_point.held_devices`), so nothing is simulated again.
   The states add what part 1 can't bound: the bodies' forward bias, a
   block with two supply classes, and a bench that drives an input
   beyond the supplies. They also give SKY130's figures each device's
   measured value.
3. **The activities' transients**, which the pool also simulates, with
   each terminal of each device through a 0 V source
   (`operating_point.metered`). Its bench keeps the currents over the
   period that the transient ends with; it would keep the terminals'
   voltages there too, at every time point. This is where a node
   leaves its supplies: a comparator's kickback, a node coupled through
   a capacitor. On GF180MCU, at 1.1 of the supply, any excursion above
   the rail across a gate exceeds 3.63 V. The manual allows such
   excursions only at a duty cycle that it doesn't quantify, so the
   check holds every time point to the DC figure, and a block that
   exceeds it lists the excursion with why (decision 7).

**The schematic's voltages, not the layout's.** The pool simulates the
schematic under test (ic/ledare/layout/electromigration/__init__.py):
its results depend on the schematic and the use alone, which is what
lets a sweep simulate them once for all its variants
(done/electromigration.md, step 10). At DC this loses little: part 1's
bound holds whatever the wiring, whose resistances are passive too, and
the wiring moves a node only by its drop. In a transient, the schematic
has the devices' own capacitances and the drawn capacitors, but not the
wiring's. So a node that the wiring's coupling pushes past a figure
passes. Simulating the extracted layout's activities would be simulations
of its own, at every condition and for every variant of a sweep, as their
results would depend on the layout. They wait for a block whose wiring
couples a node near a figure, as done/electromigration.md leaves the
current that charges the wiring's capacitance for later.

**Power-up and power-down.** A ramp of the supplies is a transient
like an activity, and the figures are the same. A hook for it, declared
or refused as `@activity` is, waits for a block that needs it; the
power switch's `sleep`, which switches its `vvdd`, would be the first.

**SKY130's high-voltage wells.** SKY130 also asks that "all nwell
connected to voltages greater than 1.8V must be enclosed by hvi"
(periphery.csv, lines 1240 to 1246). Magic approximates it by geometry:
an n-well that holds 5 V diffusion. `Signoff.high_voltage_wells` gives
a well layer, a voltage and a marker layer. Its check reads each
n-well's net's highest simulated voltage and the drawn marker. GF180MCU
answers unchecked: it marks 5/6 V wells by their devices (DV.1 to DV.9,
which its deck checks) and states no rule by a well's voltage.

**Cost.** Nothing that the electromigration test's pool doesn't
simulate already, and in a sweep, nothing that `em` doesn't, since
done/electromigration.md's step 10 shares its simulations across variants.
Reading the voltages is negligible, and part 1 costs nothing.

*Rejected:*
- ngspice's own check (`.option warn` with the models' `vgs_max` and
  others). The models would have to be patched with figures that only
  the descriptors hold, and its warnings are lines in a log, not a
  report.
- CVC, which the SKY130 PDK's LibreLane setup uses. It is a new pinned
  tool whose limits are its own files, which give SKY130's 1.8 V
  devices 1.8 V and its 5 V devices none, and which don't exist for
  GF180MCU. Its static propagation is also coarser than the
  simulations that Ledare's specs already declare.
- Every simulation of the spec. Each test chooses its stimulus for what
  it measures, not for the use's operating range, which is why the
  electromigration check takes the use's supplies and not the spec's.
- A temperature dimension of its own. Temperature moves no DC terminal
  voltage past the supplies' bound.

### Resistor current density

Both PDKs bound a poly resistor's current per µm of width:
- GF180MCU's HRES.11, 1 mA per µm for the high-resistance poly that the
  descriptor's `poly_high` draws. It is uncoded (drm_16), with PRES.8,
  LRES.8 and Poly2's PL.10.
- SKY130's `res_high_po`: "Currents up to 500 µA/µm of width (preferred
  use ≤ 100 µA/µm)", model validity.

The electromigration check's limits are for metals and cuts, and its
network makes poly a node where current enters, not a wire
(`NODE_LAYERS`), so it doesn't check a resistor's body.

`Signoff.resistor_currents` gives a figure per resistor class, with its
`kind`. The check divides each resistor's current at each DC state,
which the pool's currents give, by its width. The pool simulates every
passive corner, which matters here: the voltage divider draws 1.24
times as much at low resistances (done/electromigration.md, step 8).
SKY130's preferred 100 µA per µm is a guideline. In transients, neither
source says whether its figure is an average, an RMS or a peak, so the
check reports their values as unchecked.

### Floating conductors

SKY130's x.22, flagged RC ("Recommended rule at the chip level,
required rule at the IP level"), forbids floating poly, li1, met1 to
met5 and capm: "interconnects with no path to poly, difftap or metal
pins". Labels `*_float` exempt a shape that floats on purpose, and
`*_tie` one that a parent connects. SKY130's KLayout deck has a
`floating_met` option for met1 to met5, which Ledare doesn't set.

`Layout.finish` already reports a net that is in more than one piece.
It doesn't report a piece that reaches no device terminal and no pin:
- a device terminal is a gate, a source or drain, a resistor's head, a
  capacitor's plate or a tap.

That is the floating conductor, and finish reports it, naming where it
is. The check needs no figure. It holds on every PDK as an invariant: a
floating conductor collects charge in processing on any process, and
the only shapes meant to float are fill, which Ledare doesn't draw.

*Rejected:* the deck's `floating_met`. It covers met1 to met5 only, and
judges by vias rather than nets, so a metal joined by a via to another
floating piece passes.

### Floating gates

A gate whose net reaches no port of its module through MOSFET channels
and resistors has no DC potential; only capacitors, if anything, set
it. Electrical rule checkers (Calibre PERC, the open-source CVC) report
it, and GF180MCU's ANT.16 calls a failing antenna node with no
connection to COMP an error. Neither PDK's decks check the circuit.

`validate` (ic/ledare/circuit/validate.py) checks it for manufacturable
modules:
- In a graph of the module's nets, each MOSFET's drain and source and
  each resistor's ends are edges, and the module's ports are driven.
- A net with a gate in a component without a port is floating.
- It flattens instances, so a parent finds a child's input that only a
  capacitor feeds.

A switch that is off is still an edge: a node sampled through it is
defined when the switch conducts. An intended floating node, such as a
floating-gate device or a capacitively coupled input with no reset,
would need an intent, `Floating(net, why)`, once a block has one.

### Guidelines with a figure

Some uncoded entries are guidelines whose figure a block can meet:

| Guideline | Figure | Check |
|---|---|---|
| GF180MCU LU.7 | Tap contact area over 3 % of the channel area | `tap_contacts`, from the cell, over the area that the table's figure gives |
| SKY130 licon.12 (NC) | Source or drain no wider than 5.7 µm without a contact | `contact_coverage`, from the cell |
| SKY130 li.2 (NC) | li1 without licon or mcon, its length at most 10 times its width | `contact_coverage` |
| SKY130 x.18 (RR, "recommended at any IP level") | Redundant mcon, via, via2 to via4 | `redundant_cuts`: a connection by one cut where two fit |
| GF180MCU CO.6iii, Vn.3iii, Vn.4iii | Metal over contacts and vias by 0.12 µm on every side | `redundant_cuts`' message, or a hazard of its own |
| SKY130 `res_high_po` | 100 µA per µm preferred | `resistor_currents`, marked a guideline |
| GF180MCU G.MIM | No sensitive matched circuitry under a MIM | A rule of the matching test, for matched groups from moderate up |

Each one that is a hazard is answered on both PDKs, by the guideline's
figure or as unchecked. G.MIM, which needs no figure, joins the matching
test's rules, which are Ledare's own on every PDK. Of the matched-pair
guidelines MP.1 to MP.13, the matching test's rules already cover most:
orientation, centroid, dummies and well distance. MP.12, an identical DC
bias, is the symmetry test's drops in part. MP.3, MP.6, MP.7 and MP.8
have no threshold, and MP.9 (L and W 2 to 3 times the least) gives a
range rather than a figure. A guideline with a figure fails like a
rule unless the block lists it, and the sign-off table marks it as a
guideline (decision 5).

## What the PDKs don't publish enough to check

Ledare's checks can't check these, because a PDK's figure or model is
missing. Each is still a hazard of the catalogue, with no check or
fixture, which both descriptors answer as unchecked with what is
missing, so that the sign-off table shows it. A PDK that publishes a
figure can answer it once a check exists.

| Hazard | What is missing |
|---|---|
| A gate's transient excursions (TDDB) | GF180MCU allows periodic excursions above its DC maximum, at a duty cycle set by TDDB lifetime, and gives no figure for it (drm_14_1). SKY130 gives nothing |
| Hot carriers, BTI, TDDB lifetime, aging | GF180MCU gives qualitative advice and cites R-QR-MI-008, which isn't published. SKY130 gives nothing. Neither PDK's models age |
| SKY130's limits for a device's life | Only the models' validity ranges, and the high-voltage devices' failure points |
| A junction's forward bias on GF180MCU, and the n-well-to-substrate junction on both | No figure. GF180MCU's LU.9 and LU.10 say it in words ([Well bias](#well-bias)). The well-to-substrate junction is no device of the circuit, so no model's range covers it |
| SKY130's latch-up rules beyond the tap distance | Under NDA: "Latchup and soft design rules" (known_issues) |
| Breakdown of drains and junctions | GF180MCU's BVDSS, BVox and n-well-to-substrate figures (≥ 10 V) are characterisation minimums, not limits, and lie far above any supply |
| Transient current in resistors | Neither source says whether its figure is an average, an RMS or a peak |
| Stress migration | Neither PDK publishes rules |
| Density gradients | Neither PDK has a rule |
| Self-heating and junction temperature | No thermal resistances. GF180MCU states a design range of −40 to 125 °C |
| Matched-pair guidelines MP.3, MP.6, MP.7, MP.8 | No threshold |
| SKY130's generic resistors (diffusion, well, li, metal) | No voltage or current |
| Injection into the substrate | No data in either |

## What is the chip's

These are the chip's, and no block's check can settle them:
- pads, and what lies under them (CUP.\*);
- the seal ring, scribe and frame (GR.\*, x.12, x.27);
- ESD devices and protection (LVESD.\*, HVNESD.\*, HVPESD.\*, §14.4,
  and §14.5's TLP data);
- I/O latch-up (IO.0 to IO.4, Latchup_MK);
- fill and density (DCF.\*, DPF.\*, DM.\*, Mn.4, MT.3, DCF.1d; SKY130's
  m1.pd.1 to m4.pd.1 and m\*.X.1, in 700 µm windows that are larger than
  a block);
- die corners (drm_14_6_2).

SKY130's areaid.ld is the chip's to draw, but it decides a block's tap
distance (decision 4). A block can still make the chip's job harder,
and the checks above catch what of it the PDKs state. GF180MCU's IO.0
asks that a diffusion that can be forward-biased be marked and ringed
(IO.1 to IO.4), which Ledare can't draw (layout_coverage.md, "Guard
rings"). The manual gives no figure for forward bias, so no check
bounds it in a transient; the well bias check keeps every body on an
extreme supply, which rules it out at DC.

## Steps

1. **A probe**, in `scratch/`, on today's blocks on both PDKs. It
   measures:
   - SKY130's `antennacheck` on each layout;
   - each transistor diffusion's tap distance and its y, against LU.3
     and LU.4 on gf180mcuD, and against 6 µm on sky130A;
   - floating gates in every circuit, floating conductors in every
     cell;
   - each device's terminal voltages, at the DC states and over the
     activities that the electromigration test's pool simulates, at the
     uses' supplies;
   - each resistor's current per µm.

   It measures what decisions 3 and 7 cost today's blocks, decides
   whether decision 4's 6 µm holds (if today's blocks are far beyond
   it, the choice goes back to the user), and decides the order of the
   steps after the next.
2. **The catalogue.** `Pdk.signoff`, `DeckRules`, `Unchecked` and
   `SignoffReport`, with every hazard answered on both PDKs. A hazard
   whose check isn't built yet answers "unchecked: not built
   (signoff.md, step N)", which the table shows. This step also
   includes:
   - `DescriptorTest`'s completeness;
   - DRC's, matching's, symmetry's and electromigration's report
     actions, with their tests reading them;
   - the sign-off table of every block and variant, and its check
     (decision 9);
   - `max_tap_distance_nm` moved to `signoff.tap_distance`, as one step
     per class at today's values, with the rows reading it there;
   - `Pdk.electromigration` moved to `signoff.electromigration`, and
     `ledare.Electromigration` renamed `ledare.Lifetime`, in the two
     descriptors, the blocks' requirements messages and files, their
     readers and the docs that name them (decision 2);
   - `known_violations` and `unchecked`, which every check reads, in
     place of the five attributes of today's checks, wherever they move
     ([Exceptions and opt-outs](#exceptions-and-opt-outs)), with the
     symmetry test's drops a check of their own and the post-layout
     tests no longer manual (decision 1);
   - the decisions in pdks_and_tools.md and verification.md, and the
     two rules above in decisions.md.
3. **The invariants**: floating gates when the circuit is validated,
   floating conductors in `Layout.finish`, and whatever fixtures of
   Ledare's tests break them, fixed.
4. **SKY130's antenna rules**: Magic's `antennacheck` in the DRC test,
   and the conformance fixture on both PDKs.
5. **The tap distance by its context**: GF180MCU's LU.3 and LU.4 table,
   15 µm for its 5/6 V devices, and sky130A's 6 µm (decision 4),
   through the module that the rows call. Blocks whose rows exceed it
   get taps.
6. **Voltages at DC**:
   - both descriptors' figures;
   - the supplies against each class, then the DC states, whose benches
     in the pool keep the terminals' voltages;
   - every sky130A use's supplies, and `pvt`'s on sky130A, at most
     1.95 V (decision 3). `pvt` (ic/ledare/spec/conditions.py), which
     seven blocks' specs run, scales every PDK's supply by 1.1; its
     highest becomes the lower of 1.1 and the supply class's figure
     over its nominal, so 1.1 on gf180mcuD and 1.083 on sky130A. The
     sky130A qualification tables are refreshed, and the
     electromigration tests' figures on sky130A move with the supply:
     a listed shortfall that no longer falls short is removed;
   - resistor current density;
   - SKY130's high-voltage wells;
   - `:<block>_<pdk>_voltages`.
7. **Voltages in transients**: the pool's activity benches keep the
   terminals' voltages too.
8. **Well bias and the guidelines** (decisions 5 and 6).
9. **The sweep's columns**, `signoff` and `volts`, and what a
   `schematic_only` sweep checks (decision 8).

## Decisions

The user decided these on the proposal; each is recorded in decisions/
when its step is built.

1. **One attribute lists what any check finds that a block accepts,
   and one what a check has nothing to read in**:
   `known_violations = {"<pdk>": {"<check>": {"<item>": {"why": ...}}}}`,
   with `at_most` where the check holds a PDK's figure, and
   `unchecked = {"<check>": "why"}`, on `ledare_block` and
   `ledare_variant`, the first on `layout_matching_test` too. A listed
   shortfall of `postlayout` keeps the block's tests green but marks it
   unfinished, so that no parent and no chip uses it. They replace
   `known_mismatches`, `known_asymmetries`, `known_overcurrents`,
   `known_postlayout_failures` and `no_electromigration_check`, so that
   a block author learns one form, every check is strict both ways and
   keeps running, and a check added later adds no attribute. The user
   chose a self-consistent API over keeping the existing attributes.
   *Rejected:* an attribute per check, as today (five forms, two of
   which silence a whole test); the two attributes for the new checks
   alone, beside the existing ones (two forms for one thing)
   ([Exceptions and opt-outs](#exceptions-and-opt-outs)).
2. **Electromigration is a hazard of the catalogue, and its requirement
   is the use's lifetime**: `Pdk.electromigration` moves to
   `Pdk.signoff.electromigration`, answered as the other hazards are,
   its `ElectromigrationRules` as the figures; and
   `ledare.Electromigration`, which 14 of the blocks' requirements
   messages hold, is renamed `ledare.Lifetime`, the name that
   `requirements.lifetime` and its errors already use: the temperature
   and the supplies at which the use's chip runs for its life, which
   both checks read. The electromigration check's decisions otherwise
   stand, and the change is mechanical. *Rejected:* keeping both names,
   so that the voltage check reads `supply_scales` from a requirement
   named for another check ([A catalogue of
   hazards](#a-catalogue-of-hazards)).
3. **sky130A is held to its models' validity ranges, labelled as
   such**, since a result outside them is outside what the spec can
   claim. Every sky130A use, each of which states 1.1 today, states at
   most 1.95 / 1.8 = 1.083 of nominal or lists the shortfall, and
   `pvt`'s highest supply on sky130A comes down to 1.95 V too (step 6).
   *Rejected:* leaving sky130A's voltages unchecked, since SkyWater
   publishes no limit for a device's life ([Safe operating
   voltages](#safe-operating-voltages)).
4. **sky130A's tap distance is 6 µm**, what SkyWater publishes for an
   area that the chip doesn't mark, if the probe finds today's blocks
   within it, or close; if they are far beyond it, the choice goes back
   to the user. *Rejected:* 15 µm, as Magic checks, which holds only if
   each use states that its chip marks the block low tap density, 50 µm
   or more from the pad frame ([Latch-up: the tap distance by its
   context](#latch-up-the-tap-distance-by-its-context)).
5. **A guideline with a figure fails like a rule**, unless the block
   lists it, and the sign-off table marks it as a guideline. A
   guideline that a block meets costs nothing, and one that it misses is
   what a reviewer raises. *Rejected:* reporting guidelines only
   ([Guidelines with a figure](#guidelines-with-a-figure)).
6. **GF180MCU's LU.9 and LU.10 are checked in their static form**:
   every n-well on a supply port's net and the substrate on a ground
   port's, with source-tied wells listed. *Rejected:* leaving them
   unchecked, as guidelines in words ([Well bias](#well-bias)).
7. **GF180MCU's transient excursions are held to the DC maximum**, the
   only figure that the manual gives, with excursions listed and why.
   *Rejected:* reporting them as unchecked, since the manual allows them
   at a duty cycle that it doesn't quantify ([Safe operating
   voltages](#safe-operating-voltages)).
8. **A sweep has two sign-off columns, as there are two tests**:
   `signoff` for the checks that read the cell and the circuit, and
   `volts` for those that read simulations, each counting a variant's
   shortfalls with those that the block lists. A `schematic_only`
   sweep, which draws no layout, runs what needs none: `volts` all but
   the high-voltage wells, which read the drawn marker, and `signoff`
   the well bias. *Rejected:* one column for both, a verdict a variant,
   which doesn't say whether a shortfall is drawn or simulated; leaving
   the cell's checks out of a sweep, which would save a variant seconds
   ([What a block author meets](#what-a-block-author-meets)).
9. **The sign-off table tells a reader who doesn't know Ledare's checks
   what was checked**: a line per check that ran, in words, rather than
   every rule ("Magic's full DRC deck: no violations"), with detail only
   where there is more to say than that it passed, and a line for each
   hazard that nothing checked, with the reason. *Rejected:* listing
   every rule that each deck checks, which that reader can't weigh
   either ([The sign-off table](#the-sign-off-table)).
10. **A block may list a DRC violation, which marks it unfinished**,
    or one of a hazard that a deck answers: its tests stay green
    and its other checks keep running, so that it can be worked on in
    main, but nothing uses it until it passes, as with a listed
    `postlayout` shortfall. The entry's `why` says whose the violation
    is: with the rows and the pictures, a gap in Ledare's rules, which
    framework_feedback.md records; with the lower-level APIs, the
    author's geometry can be the cause, as authored routing is "not a
    complete DRC engine" (routing.md), and an antenna is the wiring's.
    LVS takes no entries: a mismatch is Ledare's error whatever drew the
    layout, which `finish` or a check before LVS should catch
    (verification.md, "A generated layout that fails LVS fails the
    build"). *Rejected:* no entries for DRC, as a framework bug (a block
    whose own geometry breaks a rule couldn't be worked on in main);
    entries for LVS (its post-layout results would be of a circuit that
    doesn't exist) ([Exceptions and
    opt-outs](#exceptions-and-opt-outs)).
