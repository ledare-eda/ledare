<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: what a foundry's sign-off would find

Status: decided by the user ([Decisions](#decisions)) and built: every step of
[Steps](#steps), 1, the probe (commit cffc31f24), 2a (commit 81455b22c), 2b
(commit 6221dc3e5), 2c (commit 4042632f8), 2d-1 (commit 5e1222aae), 2d-2 (commit
ea179842d), 2d-3 (commit 912a971ca), 2e (commit e33974ea7), 3 (commit
8c1d24e53), 4 (commit 16f82bbb7), 4b (commit 63975aa22), 5a (commit 30a628178),
5a-2 (commit 6de508c71), 5b-1 (commit 5f5f96911), 5b-2 (commit 3b891e2f4), 5b-3
(commit 4f3691acc), 5b-4 (commit 45c93f246), 5b-5 (commit 4f51b3de7), 5c (commit
45887d106), 6a (commit 62b8bf346), 6b-1 (commit 0bfafa383), 6b-2 (commit
987d6c322), 6c (commit 18ce8ad1d), 6d (commit d5a1e6bc2), 7a (commit 5e7a6a6ab),
7b (commit a13a5a5ef), 7c (commit a2c0228e0), 8a (commit c7b1782e0), 8b-1
(commit 56136bbf9), 8b-2 (commit ff33bfa9e), 8b-3 (commit fb4d76562), 8b-4
(commit 37b5193d0), 8c (commit afbf3fa04) and 9 (commit 8172e1ee7), and beside
them the sign-off table's fourth rating, Unsupported, as the user asked (commit
d9997a1c4, decision 9), which since commit 78b1e0862 rates what Ledare can't
check yet alone, as what the PDK can't support isn't listed or counted, as the
user decided on 2026-10-31 (decision 9); with 8c, the StrongARM's ceiling on its
clock's coupling on gf180mcuD re-derived, as the user asked (2026-10-31,
[Steps](#steps), step 8); and after 8c the lowering step that draws as many cuts
as fit at a contact's via, which removed 8c's 14 listings of redundant cuts
(commit 8995a488c); and after it GF180MCU's Vn.3iii and Vn.4iii on the matched
devices' first via1s, as the user asked on 2026-10-31 (commit 5e67809eb); and
after it the redundant cuts' stricter reading, every connection two cuts by
default, the lowering and the rows' heads making room for the second, a block
stating the nets that keep single cuts, as the user decided on 2026-10-31
(decision 19, Commit 725557e22). The four questions that step 1's probe raised
are answered in decisions 3, 4, 7 and 11, and the decisions are recorded in
decisions.md, decisions/verification.md, decisions/pdks_and_tools.md,
decisions/specs.md, decisions/blocks.md, decisions/rows.md and
decisions/schematics.md. 8b-3's guideline is a hazard of its own,
`preferred_resistor_currents`, rather than a second figure of
`resistor_currents`, as commit fb4d76562 proposed and the user approved with it
(2026-10-31). Left over, as the user answered on 2026-10-31 ([Steps](#steps),
step 8):

- the qualification records' gf180mcuD sweeps are still to rerun, after 8c and
  Commit 5e67809eb.

A matched strap's first via1, left out of the device's cuts with 8c and a
follow-up to measure first, is built (commit 5e67809eb): Vn.3iii and Vn.4iii
hold every via1 on the Metal1 that joins a matched device's contacts, as the
user decided on 2026-10-31, measured first ([Steps](#steps), step 8).

What a `schematic_only` sweep costs for `volts` (step 9, decision 8), which was
put to the user as a question, the user approved with commit 8172e1ee7
(2026-10-31), as Commit fb4d76562's guideline; it could be revisited. What the
steps leave for a block that needs it, such as the extracted layout's activities
and a power-up hook ([Safe operating voltages](#safe-operating-voltages)), stays
in its text, and what building it taught in
[framework_feedback.md](../framework_feedback.md). Electromigration belongs to
[electromigration.md](electromigration.md), whose steps are all built. This
proposal builds on what that check built: the spec's hooks, the pool that
simulates their states, and the use's temperature and supplies. It doesn't
repeat them.

## Summary

A block can pass DRC, LVS and its post-layout spec and still fail a foundry's
sign-off, a shuttle's precheck, or a reviewer who reads the design manual. Three
reasons:

- GF180MCU's manual tabulates 54 entries that its decks don't code (drm_16,
  "Rules not coded").
- SkyWater flags rules NC, "not checked by DRC", and RC, "required rule at the
  IP level".
- Neither PDK's decks check what voltage a device sees, or whether a gate or a
  wire floats.

This proposal sorts what sign-off covers by three questions:

1. Can a block break it, or is it the chip's (pads, ESD, seal ring, fill)?
2. Does the PDK publish what a check needs: a rule's figure, or its code in a
   deck?
3. Does Ledare have the quantity: drawn shapes with their nets, the circuit,
   simulated voltages and currents?

It proposes checks for what all three answer yes. What a PDK doesn't publish
enough to check goes on a list of its own. What it proposes:

- **A catalogue of hazards that every PDK answers.** It is one message,
  `Pdk.signoff`, with a field for each hazard. A descriptor answers each hazard
  in one of three ways:

  - with a deck that it names and that deck's rules;
  - with the figures that Ledare's generic check reads, each with its source;
  - as unchecked, with the reason.

  A descriptor that leaves a hazard unanswered fails its test, so a new PDK
  answers all of them and a new hazard fails every PDK until each answers it.
  The checks' code, in `ledare/signoff/`, knows no PDK, and Ledare never chooses
  a figure that a PDK doesn't publish. Since step 6c the answers are in two
  files by their readers: the descriptor holds those that a program which draws
  or simulates reads, and the PDK's sign-off file, `<pdk>_signoff.txtpb`, every
  other, which only the checks and tests that read them load, so that an edit of
  one reruns them alone (decisions/pdks_and_tools.md, "A sign-off answer is in a
  file that only its readers load, ...").

- **SKY130's antenna rules**, by Magic's `antennacheck`, which the pinned PDK
  has, a deck of DRC's action since step 4. GF180MCU's deck already checks
  antennas.

- **The latch-up tap distance by its context.** GF180MCU's LU.3 and LU.4 allow
  15 µm, not the 20 µm that Ledare's rows check, wherever an NMOS diffusion is
  within 1 µm of an n-well, and Ledare's rules let its rows draw one 0.43 µm
  away. SKY130's 15 µm holds only where the chip marks the block low tap
  density; elsewhere SkyWater gives 6 µm, which sky130A holds blocks to
  (decision 4). 7 of today's 20 are beyond it, by up to 1.78, and step 5 adds
  their taps.

- **Safe operating voltages**: each device's terminal voltages against the PDK's
  figures. Before any simulation, the use's highest supply is checked against
  every device class that the block uses. Then the check reads the DC states and
  the activities' transients that the electromigration test's pool already
  simulates. GF180MCU's figures are reliability limits. SKY130's are its models'
  validity ranges, and the report says so. At 1.1 of the 1.8 V supply, SKY130's
  core devices see 1.98 V, beyond the 1.95 V that their models cover. `pvt`
  simulates that supply, and every sky130A use states it for its lifetime; both
  come down to 1.95 V, or a use lists the shortfall; every supply scale that a
  spec states is capped as `pvt`'s is. SKY130's transients, which exceed the
  ranges at 1.95 V too, list their excursions, as GF180MCU's do (decisions 3 and
  7).

- **Resistor current density**, which both PDKs bound per µm of width and the
  electromigration check doesn't cover.

- **Two of Ledare's invariants**, which need no figure from any PDK:

  - no floating conductor, as SKY130's x.22 requires of IP, checked in
    `Layout.finish`;
  - no floating gate, checked when the circuit is validated.

- **Guidelines with a figure**: GF180MCU's LU.7, SKY130's licon.12 and li.2, and
  others. Each is a hazard of the catalogue, marked as a guideline. The current
  decision is in verification.md, "Each process has separate Rules and
  Guidelines parts".

- **A sign-off table per block and variant**, generated and checked as the
  qualification tables are, for a reader who doesn't know Ledare's checks. For
  each PDK it says, a line per check, what checked the block and what came of it
  ("Magic's full DRC deck and KLayout's: no violations"), not every rule. Detail
  follows only where there is more to say than that it passed: the worst ratio
  to a figure, what the block lists and why, what a check left out. A hazard
  that the block leaves unchecked has its line too, with the reason, as has what
  Ledare can't check yet in the block; one that the PDK can't support in the
  block has none (decision 9).

- **Columns in a sweep**, so that a search of sizes meets the figures as it
  goes. In a sweep with a layout, the voltages simulate nothing more than `em`
  does: they come from the same simulations, which a sweep runs once for all its
  variants since step 10 of electromigration.md (commit a80b076b3). A
  `schematic_only` sweep, which runs no `em`, simulates them for the voltages
  (step 9).

## What Ledare checks today

| Sign-off covers | What checks it | GF180MCU | SKY130 |
| -- | -- | -- | -- |
| Width, space, enclosure, area, notch, wide metal, cuts, wells, implants, off-grid geometry, MIM and resistor rules | The PDK's decks (`:<block>_<pdk>_drc`) | KLayout's signoff deck, `decks=all,-density` | Magic's `drc(full)`; KLayout's `sky130A_mr.drc` with `feol`, `beol`, `offgrid` |
| Antenna | The decks | Yes: `antenna.rb`, drm_08's ANT.1 to ANT.15, with ANT.16's diode credit, in 24 categories of its own | Magic's `antennacheck`, a deck of DRC's action since step 4: neither DRC deck as run has antenna rules |
| Latch-up tap distance | The rows and the sign-off test (`:<block>_<pdk>_signoff`) since step 5a, by one module (ledare/signoff/taps/taps.py): each point of a diffusion to its taps' contacts, around wells; and the decks | The rows and the test: DF.13 and DF.14's 20 µm, and LU.3 and LU.4's 15 µm where an n-well is within 1 µm of n-diffusion. The deck's DF.13 and DF.14 (20 µm for 3.3 V devices, 15 µm for 5/6 V), to a diffusion's nearest point. LU.1 to LU.5 are in no deck | The rows and the test, at SkyWater's 6 µm outside areaid.ld, since step 5c. Magic's `drc(full)` holds LU.2, LU.2.1 and LU.3 at 15 µm, as Magic writes the marker only over the GDS that it outputs. KLayout's deck checks neither |
| Well bias: n-wells on the highest potential, the substrate on the lowest | The sign-off test since step 8a, from the circuit and its ports' roles (ledare/signoff/well_bias/well_bias.py) | LU.9 and LU.10, guidelines that no deck codes: every n-well on a `SUPPLY` port's net, the substrate on a `GROUND` port's | Unchecked: SkyWater's latch-up rules are under NDA |
| Tap contacts against the channels | The sign-off test since step 8b-1, from the cell (ledare/signoff/tap_contacts/tap_contacts.py) | LU.7, a guideline that no deck codes: each n-well's and the substrate's tap contacts more than 3 % of its channels' area | Unchecked: SkyWater's latch-up rules are under NDA |
| Diffusion and local interconnect without a contact | The sign-off test since step 8b-1, from the cell (ledare/signoff/contact_coverage/contact_coverage.py) | Unchecked: no such rule, and no local interconnect | licon.12 and li.2, guidelines that DRC doesn't check (NC): 5.7 µm of source or drain, and 10 squares of li |
| Redundant cuts | The sign-off test since step 8b-2, from the cell (ledare/signoff/redundant_cuts/redundant_cuts.py): a connection by one cut where the shapes that it lands on have room for two, and since commit 725557e22 every connection by one cut, but on the nets that a block states keep single cuts | Notes on the contact and via pages (7.12 note 2, 7.14 note 3), guidelines without a rule ID: every contact and via (decision 19) | x.18, recommended (RR): mcon, via1 to via4 and capm_via |
| Metal over a matched device's cuts | The rows, the resistors and the lowering, and the sign-off test since step 8c, from the cell (ledare/signoff/matched_cuts/matched_cuts.py): each matched transistor's and resistor's contacts, and since commit 5e67809eb the first via1s on the Metal1 that joins them, against the metal around them on every side | CO.6iii, a guideline that no deck codes: 0.12 µm (decision 15); Vn.3iii and Vn.4iii, the same of a via, on the first via1s since commit 5e67809eb | Unchecked: SkyWater recommends no enclosure beyond what its decks check |
| Slotting of metal wider than 30 µm | The deck | MSLOT.1 to .5 and .7 to .9 | None for SKY130's aluminium |
| Space that depends on potential, and voltage domains | The decks, by net | NW.2b, DN.2b, LPW.2b, NAT.6; DV.1 to DV.9, PL.9 | nwell.8 (Magic finds high-voltage wells by their devices), hvi, hvntm |
| Opens, shorts, shorts through a well or the substrate, and floating conductors | `Layout.finish` |  |  |
| Floating gates | The circuit's validation |  |  |
| The circuit as drawn: devices, sizes, connections, bodies | LVS (Magic and netgen). An untapped well's devices fail it, because their bodies' net differs from the schematic's |  |  |
| Matching and symmetry | The matching and symmetry tests, from intents, with G.MIM's and G.MIMTM's no MIM over a matched group's gates since step 8b-1 | MP.3, MP.7 and MP.8 held to tolerances of Ledare's own, as they state none; MP.6 and MP.10 in part; MP.9, non-minimum size, from moderate up, at twice the least since step 8b-4 (decision 20) | Non-minimum size unchecked: SkyWater publishes no matched-pair size guideline |
| Performance at PVT, Monte Carlo, gradients, coupling | The spec after layout, `Spec.coupling` |  |  |
| Electromigration | `:<block>_<pdk>_electromigration` ([electromigration.md](electromigration.md), built) | The design manual's limits (14.2) | The standard cells' tech LEF, at 90 °C; at 125 °C and of licon, Ledare's rough estimates since [estimates.md](estimates.md)'s step 5 |
| Density | Nothing: a die's rules, left out ([What is the chip's](#what-is-the-chips)) |  |  |
| Voltages across devices, at DC | `:<block>_<pdk>_voltages`, since step 6a: the use's highest supply against each class, then the DC states, from the electromigration test's pool | The design manual's 14.1, for a device's life | Its models' validity ranges |
| Voltages in transients | `:<block>_<pdk>_voltages`, since step 7a: every time of the activities' periods, from the same pool, judged since step 7b, the switching blocks listing their excursions | As at DC | As at DC |
| Current in resistors | `:<block>_<pdk>_resistor_currents`, since step 6c: each resistor's current per µm of its width at the DC states, from the electromigration test's pool; and `:<block>_<pdk>_preferred_resistor_currents`, since step 8b-3, against the current that a PDK prefers | HRES.11's 1 mA per µm, a limit for its life; it prefers none | `res_high_po`'s 500 µA per µm, where its models are valid, and its preferred 100 µA per µm, a guideline |
| Wells on a net above a voltage, and their marker | `:<block>_<pdk>_high_voltage_wells`, since step 6c: each well's net at the DC states and over the activities' periods, at the supply that the PDK's rule states, and the drawn marker | Unchecked: it marks 5/6 V wells by their devices, which its deck checks | The note on hvnwell: an n-well above 1.8 V under hvi |

## How the checks are built

What Ledare checks of a PDK is spread across three places today:

- the decks that its descriptor names (`Verification`);
- a layout rule that the rows check, `max_tap_distance_nm`, where 0 means no
  limit, so a descriptor that leaves it out gets no latch-up check without a
  word (`taps_test.py`, "a PDK without a latch-up distance allows any");
- the electromigration check's limits, `Pdk.electromigration`.

A third PDK would have to find each of these. Only the electromigration limits
can't be left out: `tech_test.py` requires them, and the check fails without
them. They also list the layers that no source limits (`unlimited`), which the
check reports as unchecked. The tap distance can be left out without anything
failing, and a hazard that no deck codes has no place in a descriptor at all. So
this proposal extends what the electromigration check does to every hazard, and
moves the electromigration limits into the catalogue as one of them (decision
2). It sets out the catalogue and the generic checks first; the checks
themselves follow in [The checks](#the-checks).

### A catalogue of hazards

A hazard is something that sign-off checks and that a block's own layout or
circuit can break. Ledare names each as a field of `Pdk.signoff`. Every
descriptor answers every hazard in one of three ways, in this order of
preference:

1. **The PDK's own deck**, where one checks the hazard: `deck`, naming one of
   the descriptor's decks and the rules that report the hazard (`ANT.1`, ...).
   Ledare runs the deck with its generic runner, as it runs DRC today. Only
   tests read the rules: the conformance test ([Conformance](#conformance)),
   and, since step 2d-3, a block's DRC test, which judges a rule that the answer
   claims under the hazard's key
   ([Exceptions and opt-outs](#exceptions-and-opt-outs)).
2. **Ledare's generic check**, where no deck checks the hazard and the PDK
   publishes its figures. The answer is the hazard's own message of figures,
   with a field, `source`, that names the document they come from, which the
   sign-off table quotes, and a comment beside each figure that names its rule,
   as the layout rules' comments do. A check in `ledare/signoff/` reads it.
3. **Unchecked**, with the reason: what the PDK doesn't publish ("SkyWater's
   latch-up rules are under NDA"), or why the hazard doesn't apply ("no slotting
   rule for SKY130's aluminium").

So the rule, for decisions.md, as a change anywhere in Ledare could go wrong
without it:

> **Every PDK answers every hazard of `Pdk.signoff`: by a deck and its rules, by
> the figures that Ledare's generic check reads, each with its source, or as
> unchecked with a reason. Ledare never chooses a figure that a PDK doesn't
> publish.**

The last sentence matches the electromigration check, which fails a use hotter
than every column of limits rather than extrapolate (`ElectromigrationRules`).

`DescriptorTest` (ledare/layout/tech_test.py) fails a descriptor that leaves a
field of `Signoff` unset, or a hazard's `answer` oneof empty. It finds the
fields by reflection, not by a list of names, as `requirements.lifetime` finds
the use's lifetime requirement by its type. So a new hazard fails every PDK
until each answers it.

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
  // A deck's, or unchecked: no check of Ledare's reads it (2a).
  Hazard antenna = 1;
  TapDistance tap_distance = 2;
  // From step 8, the rule that Ledare's check holds, LU.9 and LU.10, on
  // GF180MCU; `Hazard` until then (2a).
  WellBias well_bias = 3;
  Voltages voltages = 4;
  ResistorCurrents resistor_currents = 5;
  HighVoltageWells high_voltage_wells = 6;
  // Its figures are `ElectromigrationRules`, as `Pdk.electromigration`
  // held them.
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
    // With `Verification.magic_antenna`, in step 4.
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
// figures are the hazard's own. One that no check of Ledare's reads, as
// every hazard until its check is built, answers through `Hazard`, of
// this shape without `limits` (2a).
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

Every figure that a hazard's message holds has a limit or a reason. None is an
optional field whose absence means "unchecked". Some hazards need no figure from
a PDK: a floating gate, a floating conductor. These aren't hazards of the
catalogue but Ledare's invariants on every PDK, as shorts and opens are; the
check cites its sources ([Floating conductors](#floating-conductors),
[Floating gates](#floating-gates)).

*Rejected:*

- The figures in `LayoutRules`, as `max_tap_distance_nm` is. The rows draw to
  the tap distance, but the check is what it serves, and a hazard's figures
  would be split between `layout` and their own message.
- The figures in `DeviceClass`. A class states what generators and netlists ask
  for; the figures would grow it with what none of them reads, and the catalogue
  couldn't be checked in one place.
- An optional field per hazard, left unset for unchecked. That is the silent
  default that `max_tap_distance_nm`'s 0 is.
- A deck of Ledare's own per PDK, in KLayout's language, for the rules that the
  PDK's decks don't code. It would write the same rule once per PDK, and each
  new PDK would write it again. It would also rebuild from the GDS the nets that
  Ledare's cells and circuits already have. verification.md rejected checking
  implant rules in Python as "Ledare's reading of the rules", but those are
  rules that a deck checks; no deck checks the rules here.

### The generic checks

`ledare/signoff/`, beside the electromigration check's package, has a module for
each hazard. Each is a pure function of what Ledare already has:

| It reads | Hazards |
| -- | -- |
| The drawn cell (`Cell.flat`: every shape with its net, layer and rectangle; `fingers.fingers` for the transistors) | Tap distance, guidelines on contacts and cuts |
| The circuit, with its ports' roles | Well bias |
| Each device's terminal voltages and currents at the spec's DC states and over its activities, from the electromigration test's pool | Voltages, resistor current, high-voltage wells (with the cell) |

Ledare's invariants, which are no hazards of the catalogue, aren't among them:
floating conductors are `Layout.finish`'s (`ledare/layout/connectivity.py`), and
floating gates the circuit's validation's (`ledare/circuit/floating.py`).

Each check returns findings. A finding gives:

- the hazard;
- where it is: net, device, terminal pair or layer, and the place in the cell in
  µm;
- the worst value, the limit and their ratio;
- the state and condition, where simulated;
- the source and whether it is a guideline.

A `SignoffReport` (ledare/signoff/report.proto) collects those of the checks
that read the cell and the circuit alone, and lists every hazard that is
unchecked with the descriptor's reason. A check that reads the electromigration
check's simulations writes a report of its own, with every item that it measured
and what ran, as the voltage check's `VoltagesReport` does since step 6a
(decisions/verification.md, "A check that reads the electromigration check's
simulations writes a report of its own, ..."), which the table reads beside it.
The rows' tap check (`rows/taps.py`) calls the tap distance's module, so that
drawing and checking hold to one rule. The checks are built as the
electromigration check is since step 2c: rules in ledare.bzl make a report
action from LedareBlockInfo and LedareLayoutInfo, which writes the report
whether or not the block passes, without what the block lists, and its test's
arguments, the report and the block's entries, which the test judges it by.

### Conformance

A deck's answer is a claim: that the rules it names catch the hazard. For each
hazard, a fixture is drawn with Ledare's API from a PDK's rules (`Tech`), so
that one fixture serves every PDK. Examples:

- a least gate on a long `m1` wire, for the antenna;
- an NMOS finger beyond the tap distance, beside an n-well;
- a well on a net above the high-voltage threshold, without its marker.

`ledare/signoff/conformance_test.py` runs each fixture on every PDK, with the
tools that the layout tests get:

- a hazard that a deck answers must make the deck report one of the rules that
  the answer names;
- one that Ledare's check answers must give a finding;
- an unchecked one must be reported as unchecked.

A PDK update that renames a deck's rule, or a deck option that drops it (as
`-density` drops the density rules), then fails a test, as "a test checks that
narrow implants fail on both PDKs" does today (verification.md). This extends
the PDK conformance suite (pdks_and_tools.md, "Every PDK passes a conformance
suite") from simulation to sign-off.

### What a block author meets

- **Nothing to write for most checks.** They read the drawn cell, the circuit,
  and the DC states and activities that the spec already declares
  (`@operating_point`, `@activity`; specs.md, "Hooks, DC states and
  activities").

- **Invariants fail where the mistake is made**, with no list of exceptions: a
  floating gate when the circuit is validated, a floating conductor in
  `Layout.finish`.

- **Tests per block and PDK**, which `_layout_checks` makes beside the matching
  and electromigration tests, each, as every check's since step 2c, a report
  action, `<test>_report`, and a test that reads its report:

  - `:<block>_<pdk>_signoff` runs the checks that need no simulation, on the
    cell and the circuit that the layout action wrote (`LedareLayoutInfo`), in
    seconds.
  - `:<block>_<pdk>_voltages`, and since step 6c
    `:<block>_<pdk>_resistor_currents` and `:<block>_<pdk>_high_voltage_wells`,
    and since step 8b-3 `:<block>_<pdk>_preferred_resistor_currents`, each a
    test of its own, run the checks that read simulations, from the
    electromigration check's pool.
  - A hazard that a deck answers runs in DRC's action,
    `:<block>_<pdk>_drc_report`, which runs every deck that the descriptor
    names, and whose report `:<block>_<pdk>_drc` reads; SKY130's antenna check
    joins it.

- **A shortfall fails the test unless the block's BUILD.bazel lists it**, in
  `known_violations`, and a check with nothing to read fails unless `unchecked`
  names it. These two attributes serve every check, the existing ones too, whose
  own attributes they replace
  ([Exceptions and opt-outs](#exceptions-and-opt-outs), decision 1).

- **The use's supplies**, which the voltage check reads, are those that the use
  already states for its lifetime, in `ledare.Lifetime` (decision 2, commit
  6221dc3e5).

- **The sign-off table**, `<name>_signoff.md`, or `signoff/<name>.md` where a
  package has more than one, which `bazel run :<name>_signoff_table -- --update`
  writes and the README links to ([The sign-off table](#the-sign-off-table)).

- **Columns in a sweep** ([sweeps.md](../../sweeps.md)), beside `em`: each
  variant's shortfalls, counted with those that the block lists, as `em` counts
  its own (a sweep reads no lists). A variant's sizes and bias are what move a
  device's voltages and a resistor's current, so a sweep of them meets the
  figures as it searches.

  - The voltages come from the electromigration check's benches, whose results
    depend on the schematic and the use alone, not on the layout. So
    electromigration.md's step 10 (commit a80b076b3) shares them across a
    sweep's variants with `em`'s, and a sweep with a layout simulates nothing
    more for them than `em` does. A `schematic_only` sweep runs no `em`, so it
    simulates them for `volts`: for the inverter, 15 more sessions a variant,
    which took it from 0.3 to about 1.3 s a variant on gf180mcuD and from 2.3 s
    to between 7 and 9.5 s on sky130A, by the machine's load (step 9), a cost
    that the user approved with commit 8172e1ee7 (2026-10-31), which could be
    revisited.
  - The checks that need no simulation read each variant's cell and circuit, in
    seconds.
  - A hazard that a deck answers counts in `DRC`, as DRC's action runs it.

  There are two columns, as there are two tests: `signoff` for the checks that
  read the cell and the circuit, and `volts` for those that read simulations. A
  `schematic_only` sweep, which draws no layout, runs what needs none: `volts`
  all but the high-voltage wells, which read the drawn marker, and `signoff` the
  well bias. So a screening sweep of sizes and bias meets the voltage figures
  before any layout (decision 8).

### Exceptions and opt-outs

A block author tells the checks two things, in two attributes of `ledare_block`
and `ledare_variant`, which every check reads in the same form
(`layout_matching_test`, for a layout that a package keeps, takes
`known_violations` too):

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

- **A check is named by one key**, which its line of the sign-off table also
  shows: `drc`, `matching`, `symmetry`, `drops`, `electromigration`,
  `postlayout` (the spec after layout), and each hazard of the catalogue by its
  field (`antenna`, `tap_distance`, `voltages`, ...). A hazard that a deck
  answers has its own key, though DRC's action runs it. LVS and the invariants
  take no entries (below).
- **An item is the shortfall as the check's failure names it**, so that an
  author copies it from the failure:
  - for `drc` and a hazard that a deck answers, a rule, as the DRC test prints
    it;
  - for `matching` and `symmetry`, a matched group and a rule, `M1/M2: dummies`,
    `M1/M2: same coupling`, the group by its members in any order, as
    `known_mismatches` names it today (`X1:M1/M2` for a group of a block placed
    as `X1`); or, for `symmetry`, a parasitic that `ParasiticSymmetry` compares
    with its mirror image, as the report names it,
    `capacitance between M1.d and vss`;
  - for `drops`, a group, `M1/M2`;
  - for `electromigration`, a net and a layer, `vdd: m3`;
  - for a hazard, what its check measures: a device and a quantity, `M3: V_GS`,
    or, for `voltages`, the node that puts it over its figure and the cause,
    `fn: overshoot` (decided by the user on 2026-10-30, step 7c); a device by
    its path, for `tap_distance` and `well_bias`; a resistor, `R1`, for
    `resistor_currents` and `preferred_resistor_currents`; a net, `vdd`, for
    `high_voltage_wells`; a net and a layer, for `redundant_cuts`;
  - for `postlayout`, a test of the spec and an expectation, `delay: energy`,
    over all its conditions, as the qualification table names its rows.
    `known_postlayout_failures` named a PDK alone.
- **An entry is `why`, and `at_most` where the check holds a PDK's figure**: the
  worst ratio to the figure that the block accepts, above 1, as
  `known_overcurrents` states it today. The checks that hold one are
  `electromigration`, `tap_distance`, `voltages`, `resistor_currents` and the
  guidelines with a figure; `drc`, the hazards that a deck answers, `matching`,
  `symmetry`, `drops`, `postlayout`, `well_bias` and `high_voltage_wells` check
  rules, or tolerances of Ledare's own. The BUILD file fails to load on an entry
  without a reason, on `at_most` where the check holds no figure or its absence
  where it does, and on a check that Ledare doesn't have.
- **Every check is strict both ways, and keeps running.** It fails on a
  shortfall that isn't listed, on a listed one that no longer falls short or
  exceeds its `at_most`, and on an entry that names nothing that it measures. A
  listing tags no test manual, so the block's other items stay checked:
  verification.md rejected `known_asymmetries`' form, by PDK with the test
  manual, for the matching and symmetry tests for this reason, and the same
  reason holds for every check.
- **`unchecked` names a check that has nothing to read**, the same on every PDK,
  as `no_electromigration_check` does today: the check requires it there,
  refuses it where it has something to read, so that it can't go stale, and
  reports "unchecked: <why>". A check has nothing to read where what it reads is
  missing: `electromigration` and `voltages` where nothing declares a DC state
  or an activity (a spec that refuses both, or no spec), and then the use states
  no lifetime; `drops` where a matched group asks for the drops and the spec
  declares no DC state, or the block has no spec. The symmetry test's drops are
  a check of their own, `drops`, as they alone read a DC state: the test
  requires the opt-out there, once, for every group, and refuses it where the
  spec declares a DC state or where no group asks for the drops (as built in
  2d-2, commit ea179842d, where the StrongARM and the double tail name it in
  place of `same drops` for each group and PDK in `known_mismatches`).
- **No failing check stops the others**, so that work on a block can go on until
  it passes. Each check reads what the layout action drew, or simulations of its
  own, and none waits for another's verdict, but one: the post-layout spec
  simulates the extracted netlist only with a passing LVS report, as a netlist
  that doesn't match its schematic simulates a circuit that doesn't exist
  (verification.md, "Post-layout results need a layout that passes LVS"). A
  short, an open or a floating conductor stops the layout in `finish`, before
  any check, as a short or an open does today, naming where it is.
- **A listing either accepts a trade-off or marks the block unfinished.** A
  shortfall of `drc`, of a hazard that a deck answers, of `tap_distance` or of
  `postlayout` is one that a foundry or the block's use rejects (decisions 10
  and 12), the tap distance's though Ledare's check, not a deck, finds it.
  Listing one keeps `bazel test //...` green and the block's other checks
  running, so that the block can be worked on in main, but marks it unfinished:
  `name` and `name_<pdk>_gds` fail to build, printing the entries, so that no
  parent and no chip uses it, as `known_postlayout_failures` did until step 2d-3
  (verification.md, "A block that lists what a foundry or its use rejects is
  unfinished, ..."). Its post-layout tests pass when exactly the listed
  expectations fall short, rather than being tagged manual, so that its other
  requirements stay checked, and its tables' checks run in `bazel test //...`. A
  listed shortfall of any other check is a trade-off that a finished block
  accepts, with why.
- **A DRC violation's `why` says whose it is** (decision 10). With the rows and
  the pictures, Ledare's rules should draw what the decks accept, so a violation
  is a gap in them, which the entry names and framework_feedback.md records.
  With the lower-level APIs, the author's geometry can be the cause: authored
  routing models clearance conservatively and is "not a complete DRC engine"
  (lowering.md). An antenna is often the block's: its wiring makes it, and
  Ledare draws no diode to protect it.
- **LVS and the invariants take no entries.** A layout that doesn't match its
  schematic is Ledare's error whatever API drew it, a gap in what `finish` or a
  check before LVS catches, closed there (verification.md, "A generated layout
  that fails LVS fails the build"): the post-layout spec fails to build, and the
  block's other checks still run. The invariants fail where the mistake is made,
  whoever made it, as an open does.

What moves:

- in the blocks: `known_mismatches` in nine blocks' BUILD files and
  `no_electromigration_check` in three; no block lists `known_overcurrents`,
  `known_asymmetries` or `known_postlayout_failures` today;
- in Ledare: the macros and providers that carry the five (ledare.bzl,
  block_info.bzl), the protos that hold them (parameters.proto,
  verification.proto, sweep.proto), the code that reads them
  (signoff/symmetry/check.py, matching.py, mirror.py, the electromigration
  package, spec.py, child.py, children.py, requirements.py, the sweep), and the
  fixtures of Ledare's own tests that use them (`known_failure_test`,
  `variant_test`, `layout_size_test`, `block_info_test.bzl`);
- in the docs: the decisions that state the old forms (verification.md's
  "Shortfalls are listed by PDK, group and rule", "Shortfalls are listed by PDK,
  net and layer", "The symmetry test reads the parasitic rules of
  `known_mismatches`", "A known post-layout failure is a manual test, not a red
  one" and "A block with a known post-layout failure can't be used by other
  blocks"; the entries of specs.md, blocks.md, rows.md and schematics.md that
  name them; electromigration.md's decisions 2, 6, 10, 11, 14 and 17), and the
  guides that show them (writing_a_block.md, layout.md, sweeps.md, intents.md).

So the second rule, for decisions.md:

> **A check's accepted shortfalls are entries of `known_violations`, and its
> opt-out a key of `unchecked`; no check adds an attribute of its own.**

### The sign-off table

Its reader doesn't know what Ledare checks: a reviewer, a designer who uses the
block, an agent comparing blocks. The table tells them, for each PDK, every
check that sign-off asks of the block but those that the PDK can't support in
it, what came of it and what ran it, so that what a pass covers, and what it
doesn't, needs no knowledge of Ledare's features. Each line is rated OK, Not OK,
Unchecked or Unsupported, what Ledare can't check yet in the block; what the PDK
can't support in the block isn't listed; each PDK's heading counts the block's
three ratings and then, apart, the Unsupported lines; and a line's result comes
before what checked it (decision 9). It is abbreviated: a line per check, not
per rule, and a check that passed says so in a few words. Detail follows only
where there is more to say:

- the worst value against a figure, as a ratio, and where;
- what the block lists, with why and the bound that it accepts, and that the
  block is unfinished, where it lists a shortfall that marks it so;
- what a check left out, and why: a deck's options, the layers that a source
  doesn't limit, a hook that the spec refuses;
- the kind of figure where it isn't a rule: model validity, a guideline.

A hazard that the block leaves unchecked has its line too, with the block's
reason, as has a check that Ledare can't make yet in the block, Unsupported,
with Ledare's; one that the PDK answers unchecked, or doesn't publish enough to
check, has none, as the user decided on 2026-10-31 (decision 9); nor has what is
the chip's ([What is the chip's](#what-is-the-chips)), which the table's
introduction names. A block without a layout says that its layout's checks don't
apply.

For the resistor-load preamplifier on sky130A, abridged, with the lines of
checks that aren't built yet in their form, without figures, under its heading,
`## sky130A: 9 OK`, of the lines shown:

| Check | Result | What checked it |
| -- | -- | -- |
| DRC: OK | No violations. Density isn't checked: its rules are a die's | Magic's `drc(full)`; KLayout's `sky130A_mr.drc` with `feol`, `beol` and `offgrid` |
| LVS: OK | Devices, sizes, connections and bodies match | netgen, against the schematic |
| Antenna: OK | No violations, crediting the diffusion on a gate's net as SkyWater's tables credit a diode | Magic's `antennacheck` |
| Matching: OK | Every rule met | The intents of `M1` and `M2` (precise) and of `R1` and `R2` (moderate) |
| Symmetry: OK | Every rule met | The mirrored parasitics that `ParasiticSymmetry` asks for, and the matched groups' wiring drops at the typical DC state |
| Electromigration: OK | Worst 0.88 of its limit, the straps' `via2`. `li`, `contact` and `capm` unchecked: the LEF doesn't limit them. No activity: "biased at DC: ...", as the spec says | SKY130's limits, from the standard cells' tech LEF at 90 °C, at the spec's 3 DC states, every MOSFET and passive corner and the use's supplies |
| Tap distance: OK | Worst …, and where | SkyWater's 6 µm, outside areaid.ld |
| Voltages: OK | Worst …, and where | SKY130's model validity ranges, not limits for a device's life |
| Spec: OK | All pass | Its requirements, before and after layout, at their conditions |

The antenna's line gives no worst figure: its deck, as every deck, reports what
breaks its rules alone (decisions/verification.md, "SKY130's antenna rules are
Magic's `antennacheck`, ...").

**How it is made.** Every block and variant has one, `<name>_signoff.md`
(`signoff/<name>.md` in a package with more than one, decision 9) beside its
BUILD.bazel, not only those with a qualification table (three of the 17 blocks
have one today). `bazel run :<name>_signoff_table -- --update` writes it from
the checks' reports, and `:<name>_signoff_table_check`, which `bazel test //...`
runs, fails if the file isn't what they say, as the qualification table's check
does (specs.md, "Current qualification tables are rendered from reports, which
are build outputs"). It runs for every block, a block whose post-layout spec
falls short too, since its post-layout tests are no longer manual
([Exceptions and opt-outs](#exceptions-and-opt-outs)).

**The reports are build outputs.** DRC, matching, symmetry and electromigration
were tests, which wrote their reports to the tests' undeclared outputs, where no
build action can read them. Since step 2c (commit 4042632f8), each is a report
action, which writes its report whether or not the block passes, and a test that
reads it, as LVS (`name_<pdk>_lvs_report`) and the spec's checks are, so that
the table reads the reports that the tests read, and no check runs twice.

**Its words are the reports' and the descriptor's**, never the block author's:
each report says what ran (a deck and its options, figures and their source),
what it found, and what it left out and why; what the block lists and why, the
table reads from the block's LedareBlockInfo beside the reports, as the tests
do, since a report action measures without it (step 2c). So each hazard's
figures carry their source as a field, which `DescriptorTest` requires. A ratio
has two significant figures, so that a change that moves one by less than that
leaves the file as it was.

### Adding a PDK, adding a hazard

- **A new PDK**: answer every field of `Signoff`, each figure with its source,
  in its descriptor those of `IN_DESCRIPTOR` (pdk.py) and every other in its
  sign-off file. `DescriptorTest` names what is unanswered, and the conformance
  fixtures show whether the named decks' rules catch what the descriptor says
  they do.
- **A new hazard**: add a field of `Signoff`, with its message, in
  ledare/pdk/signoff.proto (commit 333a32fbf), its check in `ledare/signoff/`
  and its fixture. Every PDK fails until it answers the hazard, in its sign-off
  file, possibly as unchecked with a reason, which the sign-off table then
  shows; the check's program depends on the file (`//ledare/pdk:<pdk>_signoff`).
  A hazard that a program which draws or simulates reads is answered in the
  descriptor instead: its message is pdk.proto's, and `DescriptorSignoff` has a
  field of the same name, number and message as `Signoff`'s, which pdk_test
  holds equal.

## The checks

Each subsection says what the PDKs publish, how the check reads it, and each
PDK's answer.

### SKY130's antenna rules

SkyWater publishes its antenna rules (rules/antenna.html):

- ratios of a node's conductor area to its gates' area, per layer: poly 50, li
  75, metals 400, contacts 3, vias 6;
- for the sidewall area, each layer's thickness;
- a diode's credit: K times its area, and a bonus.

Magic codes them in its extraction style
(`sky130A/libs.tech/magic/sky130A.tech`, lines 5074 to 5087), and its
`antennacheck` command checks an extracted cell. The pinned PDK's own script
runs `load`, `select top cell`, `expand`, `extract do local`, `extract no all`,
`extract all`, `antennacheck` (`libs.tech/magic/check_antenna.py`, lines 84 to
93). Neither of SKY130's DRC decks, as Ledare runs them, checks antennas.
GF180MCU's KLayout deck checks antennas already: `antenna.rb`, which
`decks=all,-density` keeps, the ratios of drm_08 with the diode credit of
ANT.16.

The check: a third deck kind, `Verification.magic_antenna`, which `eda.py` runs
after extraction in DRC's action, as `pdk_drc` runs the others, a deck of the
DRC report's (`DrcDeck`, 2c). It counts the violations that `antennacheck debug`
prints, one block per piece of a gate's node and plane, not Magic's feedback
entries; Ledare's Magic checks each piece from one of its gates (step 4b). Its
answers:

- sky130A: `deck { MAGIC_ANTENNA }`;
- gf180mcuD: `deck { KLAYOUT_DRC, rules: ... }`, naming the 24 categories that
  the deck reports, not drm_08's ANT.1 to ANT.15. They are `ANT.1` and `ANT.8`;
  ANT.16's credited forms of the others, `ANT.16_i_ANT.2` to `.6` and `.9` to
  `.12`, and the same with `ANT.16_ii_`; and `ANT.16_iii_ANT.14_M4_MIMB`,
  `_M5_MIMB`, `ANT.16_iii_ANT.15_V3_MIMB` and `_V4_MIMB` (a gf180mcuD DRC test's
  `drc.lyrdb`).

The report's format, as the probe found it
([What it would find today](#what-it-would-find-today)):

- **The violations.** `antennacheck debug`, then `antennacheck`, prints for each
  gate and plane over its limit:

  - `Cell: <cell>`;
  - `Antenna violation detected at plane <plane>`, with ` contact` for a plane's
    cuts;
  - `Effective antenna ratio <R> > limit <L>`;
  - `Gate rect (...) to (...)` and `Antenna rect (...) to (...)`, in Magic's
    internal units, 5 nm on sky130A.

  R over L is the gate's figure against its limit.

- **The feedback entries** are what `antennacheck` alone leaves. They are
  "Antenna error at plane …" for every tile of the gate and of the antenna: 7
  for the probe's fixture's one gate. They are mixed with the extraction's own
  warnings: "device missing 1 terminal; connecting remainder to node vss" at
  each of the rows' 12 end dummies in the current DAC, the mirror bank and the
  resistor-load preamplifier, and "Label "vss" attached to more than one
  unconnected node" (and `vdd`'s) in the DAC comparator.

- **The time.** It takes 0.1 to 1.4 s a layout, and runs as the PDK's script
  does on Ledare's GDS, read with `eda._load_top_cell`.

What its descriptors' comments record:

- **Magic's figures are no looser than SkyWater's.** Its `via` ratio is 3, with
  K 18, against SkyWater's via.1, 6 with K 36. Its thicknesses are its own
  `height` lines: `m1` 0.36 µm against SkyWater's 0.35, `m3` and `m4` 0.845
  against 0.8, `m5` 1.26 against 1.2.

- **Magic credits diodes**, though its comment says "checks w/diode diffusion
  are not modeled":

  - What it credits: every diffusion that isn't a channel
    (`tiedown alldiffnonfet`) that the gate's node reaches, through the layers
    up to the one checked.
  - How: the limit rises to ratioGate + ratioDiffB + ratioDiffA × the
    diffusion's area in µm², as SkyWater's tables credit a diode.
  - The probe's fixture, a least nfet on a 300 µm `m1` wire: with a 1 µm² n+
    diffusion on its net, `m1`'s limit rose from 400 to 3000, and the gate's
    figure fell from 8.58 to 1.14.

  So a gate whose net reaches a drain is credited from the layer that joins
  them. A diode that Ledare draws one day
  ([layout_coverage.md](../../layout_coverage.md), "Antenna protection") will be
  credited too, not listed.

- **GF180MCU's deck credits n-well area as diode area** (`antenna.rb`, line 25),
  which drm_08 doesn't. Only a gate whose node reaches an n-well tap gains from
  it.

A block's pins reach its gates, and a parent's wires add to their antennas. A
parent's DRC checks its layout flat, so it checks the antennas that its wiring
makes. The chip's wiring is beyond Ledare; reporting each pin's gate and diode
area for the chip (as a LEF's `ANTENNAGATEAREA` does) is later work, for when
Ledare writes abstracts.

*Rejected:* an antenna check of Ledare's own, from figures in the descriptor. It
would be a second reading of SkyWater's tables where the PDK ships one, and
GF180MCU's deck already codes them; Magic credits diodes as the tables do.

### Latch-up: the tap distance by its context

**GF180MCU.** LU.1 to LU.4 (drm_14_3_1; `tables_clear/55_Latch-up_152.csv`)
bound the distance from a tap to every point of the boundary of the diffusion
that it guards. Outside deep n-well:

- LU.3: from a substrate tap to NCOMP outside an n-well;
- LU.4: from an n-well tap to PCOMP inside the n-well.

The bound depends on y, "Minimum NWELL to (NCOMP outside Nwell) space", within
50 µm:

| y | 3.3 V devices | 5/6 V devices |
| -- | -- | -- |
| ≥ 2 µm | 50 µm | 15 µm |
| ≥ 1 µm and < 2 µm | 30 µm | 15 µm |
| < 1 µm | 15 µm | 15 µm |

They are rules, not among drm_16's uncoded guidelines (LU.7 to LU.10), yet the
pinned deck has no LU output. The deck codes DF.13 and DF.14 (20 µm for 3.3 V
devices, 15 µm for 5/6 V), and Ledare's descriptor stated their 20 µm for every
device class, until 2a gave each class its own: 20 µm for 3.3 V devices and 15
µm for 5/6 V ones. As coded, they bound a diffusion's nearest point to a tap,
not its furthest: the deck keeps a diffusion that touches the taps grown by 20
µm (`not_interacting`, `sep`), so a long one with one end near a tap passes. The
probe found the preamplifier's M1/M2 run 11.0 µm from its tap at its nearest and
15.0 µm at its furthest. LU's "every point of the boundary" is the furthest,
which the check takes.

But Ledare's descriptor lets its rows draw NCOMP as close as DF.16's 0.43 µm to
an n-well (gf180mcuD.txtpb, `nwell` and `diff`). Wherever an NMOS row is that
close to a PMOS row's well, y < 1 µm, and LU.3 and LU.4 allow 15 µm where the
rows allow 20. 5/6 V devices were held to 20 µm rather than 15 too, though no
block uses them, until 2a. The probe found that this costs today's blocks
nothing:

- six gf180mcuD layouts have an NMOS run 0.73 to 0.80 µm from a well, and the
  furthest of them is 8.14 µm from its tap, 0.54 of 15 µm;
- the one run between 15 and 20 µm, the preamplifier's M1/M2 at 15.02 µm, has y
  = 1.30 µm, where 20 µm holds.

**SKY130.** Magic checks LU.2, LU.2.1 and LU.3 at 15 µm, in `drc(full)`. But
Magic draws its LOWTAPDENSITY marker over the top cell, shrunk by 250 µm, under
the comment "check 15um distance to taps (otherwise 6um is used)". SkyWater's
layer table says of areaid.ld, 81:14:

- "Low tap density (15um between taps) area. Must be at least 50um from
  padframe";
- its "6um tap to diff rule will not be checked in this region", which "can only
  be used if there is low risk for latchup";
- it "will be reviewed during PDQC".

So 15 µm holds for a block only where its chip draws areaid.ld over it, 50 µm or
more from the pad frame; elsewhere the limit is 6 µm. The rest of SkyWater's
latch-up rules are under NDA (known_issues, "Latchup and soft design rules").
Decision 4 held sky130A to 6 µm, what SkyWater publishes for an area that the
chip doesn't mark, if the probe found today's blocks within it or close. It
found 7 of the 20 sky130A layouts with transistors beyond it, by up to 1.78; the
choice went back to the user, who kept 6 µm, and step 5 adds the taps.

**The check.** `Signoff.tap_distance` gives, for each device class, the rules
that bound a diffusion's distance to its tap. Each rule is a table of steps:
from a least well space, a greatest distance. A rule with a flat limit is one
step. The check takes the least distance that any of the rules allows.

|  | Rules |
| -- | -- |
| gf180mcuD, `core` | DF.13 and DF.14, one step (20 µm); LU.3 and LU.4, three steps (15, 30 and 50 µm) |
| gf180mcuD, `thick_oxide` | DF.13_MV, DF.14_MV and LU.3, LU.4 for MV: 15 µm |
| sky130A | 6 µm, one step, outside areaid.ld (decision 4) |

For each transistor diffusion, the check measures:

- its distance to the nearest tap contacts of its body, from each point of the
  diffusion, around wells, as Magic grows its taps (`and-not nwell`) and as
  `rows/taps.py` takes only taps that no well separates;
- y, from the cell's n-wells and NCOMP within 50 µm.

That is Ledare's conservative reading, the same on every PDK:

- Euclidean distance from the contacts, where Magic grows its taps by squares
  (L∞);
- on GF180MCU, around wells, where DF.14 grows its taps through them, and DF.13
  and LU name the tap's space, not its contacts'.

`rows/taps.py` measures a row from one tap row's middle to the row's far edge.
Where taps stand on both sides that reads more than the furthest point's
distance to the nearer tap, which LU bounds. Of the runs that the probe found
beyond 6 µm, the two measures agree within 0.1 µm, but for the Miller OTA's
middle PMOS row, which reads 10.19 µm against 8.29. Elsewhere the rows' measure
reads up to 0.8 µm more. So the module that the rows call measures each point.

The rows call the same module, so a picture's rows get taps by the limit that
the check holds them to. The check covers the whole cell, including resistors'
taps and `substrate_tap`, in the signoff test. `LayoutRules.max_tap_distance_nm`
goes.

LU.5 asks for a guard ring around native NMOS. The descriptors have no native
devices, so the descriptor's comment notes it for the day one comes. LU.7 is a
guideline ([Guidelines](#guidelines-with-a-figure)).

*Rejected:* a flat 15 µm on GF180MCU. It is simpler, and holds anywhere, but it
is stricter than the rule wherever wells are 1 µm or more away, and another
PDK's rule may have steps that no flat value states.

### Well bias

GF180MCU's LU.9 and LU.10, among its uncoded guidelines, connect n-well taps to
the highest potential and the substrate to the lowest. Ledare can check them
statically, from the circuit and its ports' roles. It draws no isolated p-wells,
so:

- every PMOS body is an n-well, and must be on a net of a `SUPPLY` port;
- every NMOS body is the substrate, and must be on a net of a `GROUND` port.

The check flattens a parent's children, so it sees a child's body as the parent
connects it. A source-tied PMOS, in a well of its own, breaks LU.9's letter on
purpose (layout_coverage.md, "Separate wells"), and its block lists it with why.
SKY130 answers unchecked: SkyWater's latch-up rules are under NDA. The
guidelines are checked in this static form, not left unchecked as words
(decision 6).

### Safe operating voltages

**What the PDKs publish.**

GF180MCU (drm_14_1) states reliability figures:

- the gate to any other node of the FET, DC: "3.63V (for thin oxide), 6.5V/6V
  for 5V/6V process thick gate". 6a takes 6 V for `nfet_06v0` used at 5 V, the
  descriptor's thick-oxide class: the 6 V process's figure, and the lower of the
  two, which holds whichever the sentence means.
- the supplies' 10 % overshoot tolerance, Vddmax = 1.1 × VDD;
- for hot carriers, keep Vds at or below Vddmax;
- the 2 fF/µm² MIM's maximum operating voltage, 6.6 V
  (`docs/analog/spice/elec_specs`, `6_Passive_Elements*.csv`).

A gate may exceed its DC maximum periodically, at a duty cycle set by "TDDB
lifetime at that duty cycle", for which the manual gives no figure.

SKY130's device details give each device's "Operating Voltages where SPICE
models are valid":

| Device | Range |
| -- | -- |
| `nfet_01v8` | V_DS 0 to 1.95 V, V_GS 0 to 1.95 V, V_BS +0.3 to −1.95 V |
| `pfet_01v8` | V_DS 0 to −1.95 V, V_GS 0 to −1.95 V, V_BS −0.1 to +1.95 V |
| `nfet_g5v0d10v5` | V_DS to 11.0 V, V_GS to 5.5 V, V_BS to −5.5 V; `pfet_g5v0d10v5` mirrored |
| MIM | 0 to 5.0 V across its plates |
| `res_high_po` | 0 to 5.0 V across it |

These aren't limits for the device's life. SkyWater states none for its 1.8 V
and 5 V devices. Its high-voltage devices' failure points (hv.rst: gate oxide
7.3 V for NMOS and 8.1 V for PMOS, junction 11 V) are "not operating voltages".
But outside the ranges, a simulation is outside what its models were fitted to,
and a spec's result there means nothing. So a range is a figure that Ledare can
hold a block to, and the report labels it model validity. sky130A is held to
them, so labelled (decision 3).

Neither PDK's models carry ngspice's safe-operating-area parameters (`vgs_max`,
`vds_max` and the like) for these devices. Only SKY130's 20 V devices have
`.param` values by those names, which nothing reads. SKY130's CVC files give
`Vgs=1.8 Vds=1.8` for its 1.8 V devices and nothing for `g5v0d10v5`; GF180MCU
has none. So the figures go into the descriptors, from the documents.

**The check.** `Signoff.voltages` gives each class's figures, and its `kind`:
`RELIABILITY` or `MODEL_VALIDITY`. Each figure is a limit or a reason:

- for a device class: the gate (|V_GS|, |V_GD|, |V_GB|), drain to source
  (|V_DS|), and each body junction's forward bias and its reverse bias (|V_SB|,
  |V_DB|; decision 11);
- for a capacitor or resistor class: across its terminals.

Each is a figure that the source states, or unchecked with why:

- GF180MCU's gate figure is "the gate to any other node", so it holds |V_GB|
  too.
- SKY130's ranges give V_GS, V_DS and V_BS. They hold |V_GD| by the swap of
  drain and source (below), but give nothing for V_GB, which the ranges let
  reach 3.9 V. So sky130A answers |V_GB| unchecked: "SkyWater's ranges give
  none", by the first rule.

A figure that a supply meets exactly, as 3.63 V across a gate on GF180MCU does,
is met within the tolerance to which the simulation that gives the value
converges: for an operating point, its reltol of each of the two nodes' voltages
whose difference a quantity is, and its vntol for each (6a). At a 1.95 V supply
the probe's simulated gates came out just over it in transients, at their reltol
of 1e-3, below 1.95005 V.

It holds magnitudes, and the body's bias by its direction, forward and reverse,
the one part of a range whose sign matters: V_BS's +0.3 to −1.95 V on SKY130's
NMOS is a forward bias of at most 0.3 V and a reverse bias of at most 1.95 V,
each at the source and the drain. SKY130's ranges are written for a device in
its usual polarity, with V_GS from 0. An NMOS switch whose gate is below its
source, or a MOSFET whose drain and source swap, is outside "0 to 1.95", but its
models still hold. *Rejected:* holding the signed ranges.

**In three parts, cheapest first:**

1. **The use's supplies against each class.** At DC, no node of a circuit of
   MOSFETs, resistors and capacitors rises above its highest voltage source or
   falls below its lowest, since every element's current flows from its higher
   terminal to its lower. So the span of the use's supplies bounds every DC
   terminal voltage of a block whose bench drives it from them; a current source
   in the bench is the exception, which part 2 sees. This needs no simulation:
   only the use's `supply_scales` (`ledare.Lifetime`, decision 2), the
   descriptor and the classes that the circuit's devices name.

   - On gf180mcuD, 1.1 × 3.3 V is 3.63 V, exactly the limit.
   - On sky130A, 1.1 × 1.8 V is 1.98 V, beyond the 1.95 V of every 1.8 V
     device's models. Every sky130A use that states its lifetime stated
     `supply_scales: [0.9, 1.0, 1.1]` until step 6a: 21 targets, in their
     requirements files, in the buffer's BUILD constant (`_LIFETIME`, for the
     buffer and its inverter_x3), or in the SAR ADC's shared constant
     (`cdac/requirements/sar_adc.bzl`). So each of them fails, and every sky130A
     spec that runs `pvt` simulates its core devices outside their models at
     1.1. Each use comes down to at most 1.95 / 1.8 = 1.083 of nominal, or lists
     the shortfall, and so does `pvt` (decision 3, step 6). Four specs state
     `supplies(…, 1.1)` themselves; every stated scale is capped as `pvt`'s is,
     so theirs come down too.

   Part 1 is much stricter than part 2. It fails all 21 of those targets. Of the
   16 with DC states, the simulated states find 2 over, at exactly the supply: a
   gate, or a drain–body junction, across it.

   A target with no DC state or activity to check states no supplies, and names
   `voltages` in `unchecked`, as it does `electromigration` (the CDAC, the DAC
   comparator and the RC low-pass, which list `no_electromigration_check`
   today).

2. **The DC states**, which the electromigration test's pool already simulates
   at the use's temperature and supplies, at every MOSFET corner with every
   passive corner: the operating point, then each device held at its terminals'
   voltages. Its benches kept only the currents until step 6a, but their
   simulations already held every terminal's voltage. The last stage holds each
   device by a source on a net of its own, `n<k>_<terminal>`
   (`operating_point.held_devices`), whose voltage its operating point saves. So
   only the bench's reader changes, no simulation's request, and the pools'
   results stay cached; the probe read the voltages from them so. The states add
   what part 1 can't bound: the bodies' forward bias, a block with two supply
   classes, and a bench that drives an input beyond the supplies. They also give
   SKY130's figures each device's measured value.

3. **The activities' transients**, which the pool also simulates, with each
   terminal of each device through a 0 V source (`operating_point.metered`). Its
   bench keeps the currents over the period that the transient ends with. The
   transient already saves each terminal's net, `metered<k>_<terminal>`, at
   every time point, so here too only the reader changes. This is where a node
   leaves its supplies: a comparator's kickback, a node coupled through a
   capacitor. On GF180MCU, at 1.1 of the supply, any excursion above the rail
   across a gate exceeds 3.63 V. The manual allows such excursions only at a
   duty cycle that it doesn't quantify, so the check holds every time point to
   the DC figure, and a block that exceeds it lists the excursion with why
   (decision 7). On SKY130 the same excursions break the models' ranges, at 1.95
   V too, and are held and listed the same way (decision 7).

**The schematic's voltages, not the layout's.** The pool simulates the schematic
under test (ledare/signoff/electromigration/__init__.py): its results depend on
the schematic and the use alone, which is what lets a sweep simulate them once
for all its variants (electromigration.md, step 10). At DC this loses little:
part 1's bound holds whatever the wiring, whose resistances are passive too, and
the wiring moves a node only by its drop. In a transient, the schematic has the
devices' own capacitances and the drawn capacitors, but not the wiring's. So a
node that the wiring's coupling pushes past a figure passes. Simulating the
extracted layout's activities would be simulations of its own, at every
condition and for every variant of a sweep, as their results would depend on the
layout. They wait for a block whose wiring couples a node near a figure, as
electromigration.md leaves the current that charges the wiring's capacitance for
later.

**Power-up and power-down.** A ramp of the supplies is a transient like an
activity, and the figures are the same. A hook for it, declared or refused as
`@activity` is, waits for a block that needs it; the power switch's `sleep`,
which switches its `vvdd`, would be the first.

**SKY130's high-voltage wells.** SKY130 also asks that "all nwell connected to
voltages greater than 1.8V must be enclosed by hvi" (periphery.csv, lines 1240
to 1246). Magic approximates it by geometry: an n-well that holds 5 V diffusion.
`Signoff.high_voltage_wells` gives a well layer, a voltage, a marker layer and
the supply at which the voltage holds, as a scale of the use's nominal (decided
by the user, 2026-10-30: nominal, stated in the PDK). Its check reads each
n-well's net's highest simulated voltage at that supply and the drawn marker.
GF180MCU answers unchecked: it marks 5/6 V wells by their devices (DV.1 to DV.9,
which its deck checks) and states no rule by a well's voltage.

**Built** in step 6c (commit 18ce8ad1d), reading a well's net at the DC states
and over the activities' periods at sky130A's stated supply, its nominal: the
rule's 1.8 V names a supply's domain, whose wells the supplies' tolerance takes
to 1.95 V at 1.083 of the supply, where every sky130A block's n-wells would
otherwise fall short (decisions/verification.md, "A well on a net above the
PDK's voltage, ..."). A well's net is its taps', as `finish` ties a well to
them. No block falls short.

**Cost.** Nothing that the electromigration test's pool doesn't simulate
already, and in a sweep with a layout, nothing that `em` doesn't, since
electromigration.md's step 10 shares its simulations across variants; a
`schematic_only` sweep, which runs no `em`, simulates them for the voltages
(step 9). Reading the voltages is negligible, and part 1 costs nothing.

*Rejected:*

- ngspice's own check (`.option warn` with the models' `vgs_max` and others).
  The models would have to be patched with figures that only the descriptors
  hold, and its warnings are lines in a log, not a report.
- CVC, which the SKY130 PDK's LibreLane setup uses. It is a new pinned tool
  whose limits are its own files, which give SKY130's 1.8 V devices 1.8 V and
  its 5 V devices none, and which don't exist for GF180MCU. Its static
  propagation is also coarser than the simulations that Ledare's specs already
  declare.
- Every simulation of the spec. Each test chooses its stimulus for what it
  measures, not for the use's operating range, which is why the electromigration
  check takes the use's supplies and not the spec's.
- A temperature dimension of its own. Temperature moves no DC terminal voltage
  past the supplies' bound.

### Resistor current density

Both PDKs bound a poly resistor's current per µm of width:

- GF180MCU's HRES.11, 1 mA per µm for the high-resistance poly that the
  descriptor's `poly_high` draws. It is uncoded (drm_16), with PRES.8, LRES.8
  and Poly2's PL.10.
- SKY130's `res_high_po`: "Currents up to 500 µA/µm of width (preferred use ≤
  100 µA/µm)", model validity.

The electromigration check's limits are for metals and cuts, and its network
makes poly a node where current enters, not a wire (`NODE_LAYERS`), so it
doesn't check a resistor's body.

`Signoff.resistor_currents` gives a figure per resistor class, with its `kind`.
The check divides each resistor's current at each DC state, which the pool's
currents give, by its width. The pool simulates every passive corner, which
matters here: the voltage divider draws 1.24 times as much at low resistances
(electromigration.md, step 8). SKY130's preferred 100 µA per µm is a guideline.
In transients, neither source says whether its figure is an average, an RMS or a
peak, so the check reports their values as unchecked.

The probe found the resistor-load preamplifier's loads over SKY130's 500 µA per
µm at every supply, at 1.16 of it in its steered states: one load carries the
tail's 0.41 mA in its 0.70 µm of strips. So step 6 widens them, or the block
lists them. The voltage divider's are at 0.70, but 3.5 times the preferred 100
µA per µm.

**Built** in step 6c (commit 18ce8ad1d): a resistor's current is the larger of
its ends', its width each strip's times their number, and each resistor's peak
over the activities is reported unchecked (decisions/ verification.md, "A
block's resistors are held to the PDK's current figure per µm of their width
..."). The preamplifier's loads are three strips of 5.38 µm each, the same
resistance: 386 µA per µm, 0.77 of the figure, with every expectation of its
spec met. The voltage divider's are 0.69 of it at the use's 1.083 of the supply.

**Built** in step 8b-3 (commit fb4d76562): SKY130's preferred 100 µA per µm, a
hazard of its own, `preferred_resistor_currents`, as commit fb4d76562 proposed
and the user approved with it, of the same message, marked a guideline and of a
kind of its own, a preferred use, which the resistor current check's code holds
in an action and a test of their own, gf180mcuD answering it unchecked
(decisions/verification.md, "The current that a PDK prefers in a resistor is a
hazard of its own, ..."). The voltage dividers' sky130A units are 19 µm, and the
even chain's 14 µm, at 0.98 of it (decision 16); the preamplifier lists its
loads at 3.9 of it (decision 17).

### Floating conductors

SKY130's x.22, flagged RC ("Recommended rule at the chip level, required rule at
the IP level"), forbids floating poly, li1, met1 to met5 and capm:
"interconnects with no path to poly, difftap or metal pins". Labels `*_float`
exempt a shape that floats on purpose, and `*_tie` one that a parent connects.
SKY130's KLayout deck has a `floating_met` option for met1 to met5, which Ledare
doesn't set.

`Layout.finish` already reports a net that is in more than one piece. It doesn't
report a piece that reaches no device terminal and no pin:

- a device terminal is a gate, a source or drain, a resistor's head, a
  capacitor's plate or a tap.

That is the floating conductor, and finish reports it, naming where it is. The
check needs no figure. It holds on every PDK as an invariant: a floating
conductor collects charge in processing on any process, and the only shapes
meant to float are fill, which Ledare doesn't draw.

*Rejected:* the deck's `floating_met`. It covers met1 to met5 only, and judges
by vias rather than nets, so a metal joined by a via to another floating piece
passes.

**Built** in step 3 (commit 8c1d24e53), as `connectivity.floating`, which
`finish` runs with the shorts and opens, each cell with what it places, flat.
The pins that a piece may reach are the cell's own and those of the cells drawn
elsewhere that it places, which stand for what those cells hold; a child's own
pin isn't one in its parent, and the problem names it where a floating piece
holds one. A top plate is a terminal only over metal of its bottom plate's layer
(decisions/verification.md, "No conductor floats").

### Floating gates

A gate whose net reaches no port of its module through MOSFET channels and
resistors has no DC potential; only capacitors, if anything, set it. Electrical
rule checkers (Calibre PERC, the open-source CVC) report it, and GF180MCU's
ANT.16 calls a failing antenna node with no connection to COMP an error. Neither
PDK's decks check the circuit.

`validate` (ledare/circuit/validate.py) checks it for manufacturable modules:

- In a graph of the module's nets, each MOSFET's drain and source and each
  resistor's ends are edges, and the module's ports are driven.
- A net with a gate in a component without a port is floating.
- It flattens instances, so a parent finds a child's input that only a capacitor
  feeds.

A switch that is off is still an edge: a node sampled through it is defined when
the switch conducts. An intended floating node, such as a floating-gate device
or a capacitively coupled input with no reset, would need an intent,
`Floating(net, why)`, once a block has one.

**Built** in step 3 (commit 8c1d24e53), in ledare/circuit/floating.py, which
`validate` runs on every manufacturable module of a package once the rest of it
is valid. It flattens a child as the ports that its channels and resistors join,
with the gates on each group, so each module is read once. It can't see through
a module of SPICE text, which joins all of its ports, so a gate that only such a
child's port reaches passes wherever its supplies reach the parent's
(decisions/schematics.md, "A gate needs a path to a port through channels and
resistors").

### Guidelines with a figure

Some uncoded entries are guidelines whose figure a block can meet:

| Guideline | Figure | Check |
| -- | -- | -- |
| GF180MCU LU.7 | Tap contact area over 3 % of the channel area | `tap_contacts`, from the cell, in each n-well and in the substrate (decision 14) |
| SKY130 licon.12 (NC) | Source or drain no wider than 5.7 µm without a contact | `contact_coverage`, from the cell |
| SKY130 li.2 (NC) | li1 without licon or mcon, its length at most 10 times its width | `contact_coverage` |
| SKY130 x.18 (RR, "recommended at any IP level") | Redundant mcon, via, via2 to via4 | `redundant_cuts`: a connection by one cut where two fit |
| GF180MCU 7.12 note 2, 7.14 note 3 | Avoid single contacts and vias "on any layer" | `redundant_cuts`, as x.18 (decision 19) |
| GF180MCU CO.6iii, Vn.3iii, Vn.4iii | Metal over contacts and vias by 0.12 µm on every side | `matched_cuts`, a hazard of its own, held on the matched devices' cuts, which the rows, the resistors and the lowering draw at 0.12 µm there (decision 15, step 8c): their contacts, CO.6iii, under Metal1 straps, and since commit 5e67809eb every via1 on the Metal1 that joins those, Vn.3iii and Vn.4iii |
| SKY130 `res_high_po` | 100 µA per µm preferred | `resistor_currents`, marked a guideline; built in step 8b-3 as `preferred_resistor_currents`, a hazard of its own beside it, whose code holds it, as commit fb4d76562 proposed and the user approved with it (below) |
| GF180MCU G.MIM, G.MIMTM | No sensitive matched circuitry under a MIM | A rule of the matching test, "no MIM above", of a geometric intent of its own that the moderate and precise presets include (step 8b-1, decision 18) |
| GF180MCU MP.9 | Matched devices' L and W "2 or 3X" the least | A rule of the matching test, "non-minimum size", of a geometric intent of its own that the moderate and precise presets include, at twice each class's least on gf180mcuD (step 8b-4, decision 20) |

Each one that is a hazard is answered on both PDKs, by the guideline's figure or
as unchecked. G.MIM, which needs no figure, joins the matching test's rules,
which are Ledare's own on every PDK. Of the matched-pair guidelines MP.1 to
MP.13, the matching test's rules already cover most: orientation, centroid,
dummies and well distance. MP.12, an identical DC bias, is the symmetry test's
drops in part. MP.3, MP.6, MP.7 and MP.8 have no threshold, and MP.9 (L and W 2
to 3 times the least) gives a range, whose least, twice, gf180mcuD's answer
holds. The current on-by-default verdict and separate Guidelines part are in
verification.md, "Each process has separate Rules and Guidelines parts"
(revising decision 5).

**Built** in step 8b-1 (commit 56136bbf9): the tap contacts and the contact
coverage, each a hazard of its own with its conformance fixture, and G.MIM as
the matching test's "no MIM above", the rule of a geometric intent of its own
that the moderate and precise presets include, as the user decided (decision 18;
decisions/verification.md, "A matched group from moderate up asks for no MIM
above its gates, ..."). How far the matching rules hold the matched-pair
guidelines is said on the sign-off table's matching line, from gf180mcuD's
sign-off file (`left_out`). Step 8 gives 8b's probe and what the user decided on
it.

**Built** in step 8b-2 (commit ff33bfa9e): the redundant cuts, a hazard of its
own with its conformance fixture, SKY130's x.18 and GF180MCU's notes on single
cuts (decision 19) read as "a second cut fits": each connection by one cut where
the shapes that it lands on have room for two, the single one moved if need be,
Ledare's reading (decisions/verification.md, "The redundant cuts hold each
connection by one cut ..."); and the rows' tap strips, which hold as many mcons
as fit (decisions/rows.md, "A tap row's strips carry as many cuts between them
as fit, ...").

**Built** in step 8b-3 (commit fb4d76562): SKY130's preferred 100 µA per µm, a
hazard of its own, `preferred_resistor_currents`, rather than a second figure of
`resistor_currents`, as the table above has it, which commit fb4d76562 proposed
and the user approved with it: the catalogue marks a guideline by its answer, so
a second figure would need a guideline mark of its own, one line of the table
would be rated on two figures, and the listing would need a second `at_most` or
a second item form (`R1: preferred`). The resistor current check's code holds
it, in an action and a test of their own, and the sign-off table gives it a line
after the figure's. Step 8 gives what it moved.

**Built** in step 8b-4 (commit 37b5193d0): MP.9 as the matching test's
"non-minimum size", the rule of a geometric intent of its own, `NonMinimumSize`,
that the moderate and precise presets include, at twice each class's least L and
W from gf180mcuD's sign-off file, sky130A answering it unchecked (decision 20;
decisions/verification.md, "A matched group from moderate up asks for
non-minimum sizes, ..."); the sign-off table's matching line names its source on
gf180mcuD, a guideline, and on sky130A why it isn't checked.

**Built** in step 8c (commit afbf3fa04): the matched cuts, a hazard of its own
with its conformance fixture, GF180MCU's CO.6iii held on every contact of a
matched transistor, on its sources, drains and gates, and of a matched resistor,
on its heads, which the rows and the resistors draw at 0.12 µm there (decision
15; decisions/verification.md, "The matched cuts hold each matched device's
contacts ..."; decisions/rows.md, "A matched device's contacts are enclosed by
the PDK's figure on every side, ..."). Its Vn.3iii and Vn.4iii, the same of a
via, held no cut there with 8c, as the straps over a contact are Metal1; since
commit 5e67809eb they hold every via1 on the Metal1 that joins a matched
device's contacts, which the lowering draws at 0.12 µm (decisions/routing.md, "A
matched device's first vias, ..."). Step 8 gives what each cost.

## What the PDKs don't publish enough to check

Ledare's checks can't check these, because a PDK's figure or model is missing.
Each goes where the table's last column says, so that the sign-off table shows
it with what is missing. A PDK that publishes a figure can answer it once a
check exists.

This changed in 2a (commit 81455b22c). As decided, each row was "still a hazard
of the catalogue, with no check or fixture, which both descriptors answer as
unchecked". But several rows are one PDK's, or a figure of a hazard that a check
covers, so a field each would show "unchecked" in the sign-off table beside the
check that covers it. So a row is a hazard of its own only where no other check
covers it, and is otherwise part of what it qualifies
(decisions/pdks_and_tools.md, "A row of proposals/done/signoff.md's ...").

| Hazard | What is missing | Where it goes |
| -- | -- | -- |
| A gate's transient excursions (TDDB) | GF180MCU allows periodic excursions above its DC maximum, at a duty cycle set by TDDB lifetime, and gives no figure for it (drm_14_1). SKY130 gives nothing | `aging`'s reason; the voltages hold every time point to the DC figure (decision 7) |
| Hot carriers, BTI, TDDB lifetime, aging | GF180MCU gives qualitative advice and cites R-QR-MI-008, which isn't published. SKY130 gives nothing. Neither PDK's models age | `aging`, a hazard, unchecked |
| SKY130's limits for a device's life | Only the models' validity ranges, and the high-voltage devices' failure points | The voltages' kind, `MODEL_VALIDITY` (step 6) |
| A gate's voltage to the body on SKY130 | Its ranges give V_GS, V_DS and V_BS, and nothing for V_GB | sky130A's \|V_GB\| figure, unchecked with that reason (step 6) |
| A junction's forward and reverse bias on GF180MCU, and the n-well-to-substrate junction on both | No figure. GF180MCU's LU.9 and LU.10 say it in words ([Well bias](#well-bias)). The well-to-substrate junction is no device of the circuit, so no model's range covers it | gf180mcuD's junction figures, unchecked with that reason (step 6), its forward bias held since proposals/done/estimates.md's step 4 against Ledare's rough estimate, SKY130's ranges, class for class; the well-to-substrate junction, the well bias's, whose check keeps it reverse-biased at DC (step 8; on SKY130 by Ledare's rough estimate since estimates.md's step 3) |
| SKY130's latch-up rules beyond the tap distance | Under NDA: "Latchup and soft design rules" (known_issues) | sky130A's well bias's and tap contacts' reason |
| Breakdown of drains and junctions | GF180MCU's BVDSS, BVox and n-well-to-substrate figures (≥ 10 V) are characterisation minimums, not limits, and lie far above any supply | The voltages, whose figures lie below them; the descriptors' comments say so |
| Transient current in resistors | Neither source says whether its figure is an average, an RMS or a peak | The resistor current's, which reports a transient's as unchecked (step 6) |
| Stress migration | Neither PDK publishes rules | `stress_migration`, a hazard, unchecked |
| Density gradients | Neither PDK has a rule | `density_gradients`, a hazard, unchecked |
| Self-heating and junction temperature | No thermal resistances. GF180MCU states a design range of −40 to 125 °C | `self_heating`, a hazard, unchecked |
| Matched-pair guidelines MP.3, MP.6, MP.7, MP.8 | No threshold | The matching test's line of the table, as its rules cover the others |
| SKY130's generic resistors (diffusion, well, li, metal) | No voltage or current | Nowhere: they don't apply, as the descriptor has no class of them. A class of them would come with its figures or reasons |
| Injection into the substrate | No data in either | `substrate_injection`, a hazard, unchecked |

## What is the chip's

These are the chip's, and no block's check can settle them:

- pads, and what lies under them (CUP.\*);
- the seal ring, scribe and frame (GR.\*, x.12, x.27);
- ESD devices and protection (LVESD.\*, HVNESD.\*, HVPESD.\*, §14.4, and §14.5's
  TLP data);
- I/O latch-up (IO.0 to IO.4, Latchup_MK);
- fill and density (DCF.\*, DPF.\*, DM.\*, Mn.4, MT.3, DCF.1d; SKY130's m1.pd.1
  to m4.pd.1 and m\*.X.1, in 700 µm windows that are larger than a block);
- die corners (drm_14_6_2).

SKY130's areaid.ld is the chip's to draw, but it decides a block's tap distance
(decision 4). A block can still make the chip's job harder, and the checks above
catch what of it the PDKs state. GF180MCU's IO.0 asks that a diffusion that can
be forward-biased be marked and ringed (IO.1 to IO.4), which Ledare can't draw
(layout_coverage.md, "Guard rings"). The manual gives no figure for forward
bias, so no check bounded it in a transient until Ledare's rough estimate of it,
SKY130's ranges (proposals/done/estimates.md, step 4); the well bias check keeps
every body on an extreme supply, which rules it out at DC.

## What it would find today

Step 1's probe measured every block, variant and PDK that has a layout: 49
layouts, 25 on gf180mcuD and 24 on sky130A. It read them from their built
outputs:

- each layout's cells, circuit and GDS (`:<block>_<pdk>_layout`);
- the electromigration test's pool, from the test's runfiles
  (`:<block>_<pdk>_electromigration`).

It used main's DC states and activities (e600f3c7). Commit 7a7faac7a
(t3/em-steered) adds steered DC states to the preamplifiers, the comparators,
the folded cascode, the Miller OTA and the OTAs. Once it is on main, 6a's
readers measure those blocks again.

It was a scratch probe, outside git, which the checks replace: their readers and
reports give these figures from then on. Its parts:

| Part | What it measures | How |
| -- | -- | -- |
| `antenna` | SKY130's antennas | Magic's `antennacheck`, as the PDK's check_antenna.py runs it, with `debug`. A second run reads a copy of sky130A.tech with every ratio divided by 1000, so that every gate above a thousandth of its limit prints its figure. A positive control comes first: a least nfet on a 300 µm `m1` wire, at 8.58 of its limit |
| `taps` | Each transistor run's distance to its tap, and its y | A geodesic on a 0.1 µm raster of the flat cell, from the tap contacts of the run's own well, or of the substrate, around wells, to the run's furthest point; Dijkstra with 16 neighbours, which over-reads Euclidean distance by at most 2.75 %. With it, `rows/taps.py`'s measure |
| `floating` | Floating gates, floating conductors, and well bias in its static form (decision 6) | The flattened circuit and the flat cell, as [Floating conductors](#floating-conductors), [Floating gates](#floating-gates) and [Well bias](#well-bias) define them |
| `voltages` | Each device's terminal voltages, and each resistor's current per µm, at the uses' supplies | Read from the pools' results, the DC states' held stage (`n<k>_<terminal>`) and the activities' last periods (`metered<k>_<terminal>`): 75 conditions a target |
| `at-supply` | The same at 1.95 / 1.8 of nominal on sky130A, with the electromigration check's figures | The pool's catalogue at that supply, simulated in process |
| `em-supply` | The electromigration check's worst figures at each of the use's supplies alone | The pools' results |

`at-supply` took 2 min 45 s for the 21 sky130A targets; the other parts took
seconds.

**Antenna.** No violations anywhere:

- On sky130A, the worst figures are:
  - 0.205 in the DAC comparator, `m4` on a gate of its StrongARM, from the
    parent's wiring;
  - 0.050 to 0.053 in the buffer, the current DAC, the inverter, the double tail
    and the StrongARM;
  - at most 0.03 elsewhere.
- On gf180mcuD the deck's `antenna.rb` runs in every DRC test, all 25 of which
  pass.

**Tap distance.** The worst run of each target, against 6 µm on sky130A:

| sky130A | Worst | Of 6 µm |
| -- | -- | -- |
| Low-offset OTA | 10.69 µm, M1/M2 (four runs over: 10.69, 8.39, 7.69, 7.69) | 1.78 |
| Miller OTA | 8.29 µm, M5/M8, the middle PMOS row (10.19 by the rows' measure) | 1.38 |
| DAC comparator | 7.99 µm, its StrongARM's M3/M4 | 1.33 |
| StrongARM | 7.89 µm, M3/M4 | 1.31 |
| Power switch | 7.64 µm, MP | 1.27 |
| Buffer, inverter_x3 | 6.64 µm, the second inverter's MP | 1.11 |
| OTA, fast OTA | 5.59 µm | 0.93 |
| Resistor-load preamplifier | 4.89 µm | 0.81 |
| Double tail | 4.42 µm | 0.74 |
| Current DAC, mirror bank, current mirror and its variants, inverter | 2.54 to 3.49 µm | 0.42 to 0.58 |

The CDAC, the RC low-pass and the voltage divider have no transistors. Every
sky130A run is within Magic's 15 µm.

On gf180mcuD every run is within its limit:

- the worst is the preamplifier's M1/M2, 15.02 µm, with y = 1.30 µm, so 0.75 of
  20 µm;
- the folded cascode's is 13.82 µm;
- where y < 1 µm (the buffer, inverter_x3, the double tail, the inverter, the
  OTA and the fast OTA, 0.73 to 0.80 µm), the worst is 8.14 µm, 0.54 of 15 µm.

**Floating gates and conductors.** None in any of the 49 circuits and cells:
every net's shapes are one piece that reaches a terminal or a pin. Well bias in
its static form finds one target: the folded cascode's input pair, M1 and M2,
PMOS bodies on `tail`, which it ties to their sources on purpose.

**Voltages at DC.** No DC terminal voltage exceeds the highest supply, as part 1
takes:

- **gf180mcuD.** Nothing exceeds 3.63 V. The current DAC's switches (gate to
  body) and the power switch's gate meet it exactly, as the inverters' inputs do
  in transients.
- **sky130A, at the use's 1.98 V.** Of the 16 targets with DC states, two are
  over, at 1.015, where a device sees the whole supply:
  - the power switch's MP, its gate;
  - the resistor-load preamplifier's M1 and M2, drain to body, a reverse bias.
- **sky130A, at 1.95 V.** Both are at 1.000.
- **Elsewhere** the worst is 0.65, the Miller OTA's M1 source to body, a reverse
  bias.
- **The current DAC.** Its seven steering switches see 1.98 V from gate to body,
  which no published range bounds (above). Their V_GS is 1.01 V, 0.52.
- **The Miller OTA.** Its M1's 1.78 V from gate to body is unchecked the same
  way.

**Voltages in transients.** Every switching target exceeds its figures, from
overshoot above a rail and below the other:

| Target | gf180mcuD, at 3.63 V | sky130A, at 1.98 V | sky130A, at 1.95 V | sky130A, at 1.8 V |
| -- | -- | -- | -- | -- |
| Inverter | V_DS 3.90 V, 1.073 | 2.11 V, 1.081 | 2.08 V, 1.065 | PMOS forward bias only |
| Buffer | V_GS 3.88 V, 1.069 | 2.12 V, 1.086 | 2.09 V, 1.071 | PMOS forward bias only |
| Inverter_x3 | V_DS 3.75 V, 1.033 | 2.03 V, 1.041 | 2.00 V, 1.025 | within |
| StrongARM | V_GB 3.80 V, 1.046 | reverse body 2.24 V, 1.151 | 2.22 V, 1.136 | reverse body 2.05 V, 1.050 |
| Double tail | V_GS 3.90 V, 1.074 | 2.28 V, 1.170 | 2.25 V, 1.153 | 2.08 V, 1.069 |

On gf180mcuD none exceeds at 3.3 V.

On sky130A, the PMOS forward bias exceeds SKY130's range (V_BS ≥ −0.1 V) at
every supply, 1.62 V too, in four of the five switching targets:

- 0.13 V in the inverter, 0.14 V in the buffer;
- 0.27 V in the StrongARM;
- 0.33 V in the double tail.

inverter_x3's reaches 0.05 V.

The NMOS forward bias stays below 0.08 V, where 0.3 V is allowed. gf180mcuD
gives no figure for either. Its PMOS forward bias reaches 0.29 V (the double
tail), and its NMOS 0.19 V (the inverter's MN).

**The excursions depend largely on the activities' stimulus.** The inverter's
and the buffer's benches drive their input with ideal edges of 20 ps, and the
comparators' clocks switch in 2 % of a period. The buffer's two stages show it:

| Buffer's stage | Driven by | gf180mcuD | sky130A |
| -- | -- | -- | -- |
| The first (XX1, its output `mid`) | the ideal edge | 0.25 V beyond the rail | 0.138 V |
| The second (XX2, its output `y`) | the first stage, a real inverter | 0.047 V | 0.035 V |

The probe took these for a sign that a use whose driver is a real gate would see
much less. Step 7a measured that a gate's edge lowers the block's outputs'
excursions but raises its gates': an ideal source holds its node at the rails,
where a gate's output is kicked past them, and is kicked back by the gate that
it drives. The buffer's second stage's gates see its first stage's output, 3.73
V on gf180mcuD, where an ideal edge would hold them at 3.63 V; and the inverter
driven from copies of itself reaches 3.74 V from drain to source, not 3.90 V,
and 3.77 V at its gates, not 3.63 V ([Steps](#steps), step 7).

**Resistor current.** The worst DC current per µm of width:

| Target | Worst | Of the figure | At each supply |
| -- | -- | -- | -- |
| Resistor-load preamplifier, sky130A | 580 µA/µm, R1 and R2, steered, at fs and low resistance | 1.16 of 500 (5.8 of the preferred 100) | 573, 575, 580; 579 at 1.95 V |
| Voltage divider, sky130A | 350 µA/µm | 0.70 (3.5 of 100) | 286, 318, 350 |
| Its two-and-two variant, sky130A | 262 µA/µm | 0.53 (2.6 of 100) | 215, 239, 262 |
| Voltage divider, gf180mcuD | 256 µA/µm | 0.26 of HRES.11's 1000 | 210, 233, 256 |

The Miller OTA's nulling resistor carries none at DC.

**Electromigration at 1.95 V.** Where a sky130A target's worst electromigration
figure is at 1.98 V, simulated again at 1.95 V:

| Target | At 1.98 V | At 1.95 V |
| -- | -- | -- |
| Buffer | 0.440 | 0.430 |
| inverter_x3 | 0.459 | 0.449 |
| StrongARM | 0.267 | 0.261 |
| Voltage divider | 0.423 | 0.417 |
| Its two-and-two variant | 0.317 | 0.312 |
| Double tail | 0.600 | 0.597 |
| Inverter | 0.091 | 0.089 |

The others move by less than 0.002. Their currents are set by bias, or are worst
at 1.62 V: the resistor-load preamplifier's 0.878 and the power switch's 0.245.
None crosses 1.

**What decisions 3 and 7 cost.**

- **Decision 3, the uses.** It lowers all 21 sky130A targets that state a
  lifetime to 1.083 of nominal. Part 1 fails each of them today. Their lifetimes
  are stated in:

  - the requirements files of the current DAC, the current mirror (and its five
    variants), the inverter, the mirror bank, the OTA (and the fast OTA), the
    low-offset OTA and the voltage divider (and its variant);
  - the buffer's BUILD constant (the buffer, inverter_x3);
  - `SAR_ADC["sky130A"]` (the double tail, the Miller OTA, the power switch, the
    resistor-load preamplifier and the StrongARM).

- **Decision 3, the specs.** `pvt` reaches the current DAC, the mirror bank, the
  Miller OTA, the power switch and the resistor-load preamplifier on sky130A.
  Four more state `supplies(…, 1.1)` themselves: the inverter, the buffer (and
  inverter_x3), the double tail and the low-offset OTA. The cap on every stated
  scale reaches them too, with no spec edit.

- **Decision 3, the qualification tables.** Their sky130A columns move:

  - the Miller OTA's qualification.md and the mirror bank's sweep table, through
    `pvt`;
  - the inverter's qualification.md and the double tail's sweep table, which
    state their supplies themselves, through the same cap;
  - the voltage divider's sweep table, whose electromigration column is at the
    use's supplies, through the use's 1.083: 0.317 to 0.312 at two and two, and
    its 2 µm units' 0.95 moves too.

  The StrongARM's doesn't (its spec states no supply), nor does the current
  mirror's.

- **Decision 3, the READMEs.** Those that quote a sky130A figure at 1.1 of the
  supply go stale:

  - the voltage divider's (123 µA, 0.32);
  - the buffer's (0.44, 0.46) and the inverter's (0.46);
  - the double tail's, the current DAC's, the mirror bank's, the Miller OTA's
    and the resistor-load preamplifier's.

- **Decision 3, electromigration.** Its figures move as above, and none of its
  listings change, as no block lists an overcurrent.

- **Decision 7, on sky130A.** At 1.95 V the five switching sky130A targets still
  list excursions, and the double tail and the StrongARM would at 1.8 V too.

- **Decision 7, on gf180mcuD.** The five switching gf180mcuD targets list
  theirs: the inverter, the buffer, inverter_x3, the StrongARM and the double
  tail, 0.12 to 0.27 V beyond 3.63 V, at 1.1 of the supply only.

- **Decision 7, the entries.** In decision 1's form, a device and a quantity
  (`M3: V_GS`), with today's benches:

  |  | Inverter | Buffer | inverter_x3 | StrongARM | Double tail | All |
  | -- | -- | -- | -- | -- | -- | -- |
  | gf180mcuD, at 3.63 V | 2 | 10 | 2 | 14 | 26 | 54 |
  | sky130A, at 1.95 V | 5 | 13 | 4 | 36 | 35 | 93 |

  sky130A's count leaves out |V_GB|, which it answers unchecked; with it, 105.
  The probe took most of the entries to come from the benches' ideal edges
  (above), so step 7 first gives the benches realistic edges, then counts what
  remains: 7a found that the logic blocks' gates' edges add items, the gates'
  that the ideal edges held at the rails (step 7).

- **Resistors.** The resistor-load preamplifier's loads fall short of the
  resistor current density on sky130A at every supply.

## Steps

The numbers name the steps, which the docs cite. The probe set the order in
which they're built, below the list.

1. **A probe**, in `scratch/`, on today's blocks on both PDKs. It measures:

   - SKY130's `antennacheck` on each layout;
   - each transistor diffusion's tap distance and its y, against LU.3 and LU.4
     on gf180mcuD, and against 6 µm on sky130A;
   - floating gates in every circuit, floating conductors in every cell;
   - each device's terminal voltages, at the DC states and over the activities
     that the electromigration test's pool simulates, at the uses' supplies;
   - each resistor's current per µm.

   It measures what decisions 3 and 7 cost today's blocks, decides whether
   decision 4's 6 µm holds (if today's blocks are far beyond it, the choice goes
   back to the user), and decides the order of the steps after the next.
   **Built** (commit cffc31f24), as a scratch probe outside git, which the
   checks replace. [What it would find today](#what-it-would-find-today) gives
   its figures. The user answered the four questions that it raised (decisions
   3, 4, 7 and 11), and this proposal is corrected where it showed it wrong.

2. **The catalogue.** `Pdk.signoff`, `DeckRules`, `Unchecked` and
   `SignoffReport`, with every hazard answered on both PDKs. A hazard whose
   check isn't built yet answers "unchecked: not built (signoff.md, step N)",
   which the table shows. This step also includes:

   - `DescriptorTest`'s completeness;
   - DRC's, matching's, symmetry's and electromigration's report actions, with
     their tests reading them. **Built** (commit 4042632f8);
   - the sign-off table of every block and variant, and its check (decision 9).
     **Built** (commit e33974ea7): `name_signoff_table_check` and
     `name_signoff_table` for every target of `ledare_block` and
     `ledare_variant`, Ledare's fixtures' too, a test and a binary that run
     ledare/signoff/table.py on every check's report, the PDK's answers and what
     the target lists, judging each report with its test's verdict; no report
     gained a field, as what the lines say was in them, the PDK's answers or the
     LedareBlockInfo already (decisions/verification.md, "Every block and
     variant has a sign-off table, ..." and "A line of the sign-off table says
     in a few words ..."). The resistor-load preamplifier's, the example's
     block, is blocks/resistor_preamp/resistor_preamp_signoff.md;
   - `max_tap_distance_nm` moved to `signoff.tap_distance`, as one step per
     class at today's values, with the rows reading it there;
   - `Pdk.electromigration` moved to `signoff.electromigration`, and the use's
     requirement, then named `ledare.Electromigration`, renamed
     `ledare.Lifetime`, in the two descriptors, the blocks' requirements
     messages and files, their readers and the docs that name them (decision 2).
     The rename is **built** (commit 6221dc3e5), the blocks' fields of it named
     `lifetime` too, and 2a's `ElectromigrationHazard` renamed
     `Electromigration`;
   - `known_violations` and `unchecked`, which every check reads, in place of
     the five attributes of today's checks, wherever they move
     ([Exceptions and opt-outs](#exceptions-and-opt-outs)), with the symmetry
     test's drops a check of their own and the post-layout tests no longer
     manual (decision 1). **Built** for the electromigration check (commit
     5e1222aae, 2d-1): the two attributes, their checks when a BUILD file loads
     (`CHECKS` in ledare/listing.bzl, to which each check that moves adds its
     key) and the lines that a test reads (ledare/listing.py), with
     `known_overcurrents` and `no_electromigration_check` moved into them; and
     for the matching and symmetry checks and the drops (commit ea179842d,
     2d-2): `known_mismatches` and `known_asymmetries` moved into them, under
     `matching`, `symmetry` and `drops`, the drops a check of their own, which
     the StrongARM and the double tail name once in `unchecked`, by what the
     symmetry report records of the spec's DC states; and for DRC, the hazards
     that a deck answers and the post-layout spec (commit 912a971ca, 2d-3):
     `drc`, `antenna` and `postlayout` in `CHECKS`, the DRC test telling a
     hazard's rules from DRC's own by the PDK's answer, from the descriptor that
     it loads, `known_postlayout_failures` replaced by `postlayout`'s entries,
     the post-layout tests and the qualification tables' checks no longer
     manual, and a listed shortfall of any of the three marking the block
     unfinished, its `name` and its GDS on that PDK failing to build, printing
     the entries;
   - the decisions in pdks_and_tools.md and verification.md, and the two rules
     above in decisions.md, the second built in 2d-1.

   2a is **built** (commit 81455b22c): `Pdk.signoff` with its 15 hazards
   answered on both PDKs, `DescriptorTest`'s completeness, the tap distance and
   the electromigration limits moved into it, `SignoffReport` with its unchecked
   hazards (`ledare/signoff/report.py`), which the checks' findings join as they
   are built, and the decisions in pdks_and_tools.md, rows.md and
   verification.md, with decisions.md's first rule. It decided what the later
   steps meet:

   - The rows of
     [What the PDKs don't publish enough to check](#what-the-pdks-dont-publish-enough-to-check)
     that no other check covers are hazards: `aging` (with the duty cycle of a
     gate's excursions that TDDB would allow), `stress_migration`,
     `density_gradients`, `self_heating` and `substrate_injection`. The others
     go where that section's table says.
   - A hazard that no check of Ledare's reads, as every one whose check isn't
     built, answers through one message, `Hazard`. The step that builds a check
     gives its hazard a message of its own, with what the check reads as field 1
     of `answer`: its figures, or, of a rule that states no figure (gf180mcuD's
     well bias), a message that names the rule. The electromigration hazard's is
     `Electromigration`, which 2a named `ElectromigrationHazard` until 2b
     renamed the use's requirement.
   - The rows refuse a descriptor that gives no figure of the tap distance,
     whether it leaves the hazard unanswered or answers it by a deck or as
     unchecked, and hold a row to the least distance that any step of its
     class's rules allows until step 5 measures the space to a well.
   - `DeckRules.MAGIC_ANTENNA` comes with step 4's deck, so that every deck that
     an answer names is one that the descriptor runs.
   - gf180mcuD's `thick_oxide` has DF.13 and DF.14's 15 µm for 5/6 V devices,
     which no row draws, and `core` today's 20 µm; sky130A's classes have 15 µm,
     as Magic checks every diffusion.

3. **The invariants**: floating gates when the circuit is validated, floating
   conductors in `Layout.finish`, and whatever fixtures of Ledare's tests break
   them, fixed. **Built** (commit 8c1d24e53). Twelve of Ledare's test targets
   failed on fixtures with floating gates, modules of MOSFETs without ports or a
   gate on a net that nothing drives, which now have ports
   (framework_feedback.md); no fixture drew a floating conductor, nor did any
   block, as the probe found.

4. **SKY130's antenna rules**: Magic's `antennacheck` in DRC's action, whose
   report the DRC test reads, and the conformance fixture on both PDKs.
   **Built** (commit 16f82bbb7):

   - `Verification.magic_antenna`, which DRC's action runs as a third deck, its
     violations in the report with their figures and places
     (`AntennaViolation`); sky130A answers `deck { MAGIC_ANTENNA }`, which names
     no rules, as every violation of that deck is the hazard's, and
     `DescriptorTest` requires none of a deck of the hazard alone, and refuses
     an answer by Magic's DRC, whose rules have no names;
   - the conformance suite, `ledare/signoff/conformance_test.py`, which holds
     every rule that an answer names to the deck's, and whose antenna fixture
     both PDKs' answers catch, and nothing else: Magic's check at 8.6 of m1's
     limit on sky130A, `ANT.16_i_ANT.2` on gf180mcuD.

   No block's DRC falls short on either PDK. It adds about 0.2 s to most sky130A
   layouts' DRC action, 1.4 s to the current DAC's. 2e's antenna line gives no
   worst figure, as the deck reports violations alone.

   4b, **built** (commit 63975aa22): Magic's antenna check was patched to check
   each piece of a gate's node (the patch was retired in D10): at each plane,
   what that plane and those made before it join, through every kind of contact,
   stacked ones too, SKY130's MiM plates made before metal4 and metal5, from
   each of the node's gates that no check from another has reached there, each
   piece once, over all the gates in it. Step 4's review found that Magic
   checked each node once, from one of its gates, so that a piece that joins
   that gate only through a higher plane went unchecked at the lower ones, which
   GF180MCU's deck catches; 4b's review, that stacked contacts still joined the
   plane checked to those above (decisions/verification.md, "Magic is patched to
   check each piece of a gate's node ..."). The antenna fixture's least gate on
   its long `m1` wire is joined on `m3` alone, through stacked vias, to a gate
   eleven times its area in a cell of its own, which Magic visits first, so that
   a check from that gate alone, or of the node whole, misses it. No block's DRC
   report, LVS report or extracted netlist changes.

5. **The tap distance by its context**: GF180MCU's LU.3 and LU.4 table (its 5/6
   V devices have their 15 µm since 2a), and sky130A's 6 µm (decision 4),
   through the module that the rows call, with its conformance fixture. Blocks
   whose rows exceed it get tap rows, a block a merge request: the low-offset
   OTA, the Miller OTA, the StrongARM (and the DAC comparator with it), the
   power switch and the buffer (with inverter_x3). 5a is **built** (commit
   30a628178):

   - the module, ledare/signoff/taps/taps.py, a library of its own: each point
     of a diffusion to the nearest contact of a tap of its region, Euclidean,
     around wells, the furthest found by branch and bound within 5 nm (a grid
     step), and y as the least space from an n-well to n-diffusion within the
     rule's reach, 50 µm on gf180mcuD (decisions/verification.md, "The tap
     distance is the furthest point's, ..." and "y is the least space ...");
   - the rows calling it as they place their taps, and the lowering's reach by
     the tap rows that hold a row, alone or two together (decisions/rows.md);
   - the sign-off checks' action, `:<block>_<pdk>_signoff_report`, and its test,
     `:<block>_<pdk>_signoff`, with `tap_distance` in `CHECKS`, its item a
     device, "M3", or "XC:M3" of the block placed as XC;
   - gf180mcuD's LU.3 and LU.4 in its descriptor; sky130A stays at 15 µm;
   - the conformance fixture, an NMOS beyond the tap distance around an n-well
     within 1 µm of it, which both PDKs' answers catch: on gf180mcuD within
     DF.13 and DF.14's 20 µm, so that only LU.3's 15 µm does.

   No block's test falls short on either PDK, and no layout moves.

   5a-2 is **built** (commit 6de508c71), as 5b-1 found the low-offset OTA's
   routing, at sky130A's 6 µm, needing its tap rows further apart than 5a let
   them move. With L a row's tap distance, F its furthest point's distance from
   the two tap rows that hold it together, and S the greatest sum of a point's
   distances to each (the module's `widest_sum`), the two may move apart by the
   more of L − t − F and 2(L − t) − S, where 5a gave L − F alone. Each reach
   keeps the row's distance, measured again, within L − t, t being the module's
   tolerance. The rule is derived from the premise that a point's distance to a
   tap row grows by no more than the gaps between them widen, which the rows'
   wells keep and a test probes on random widenings (decisions/rows.md, "As a
   lowering spreads the rows, ..."). No layout moves.

   5b-1 is **built** (commit 5f5f96911): the low-offset OTA's picture has a tap
   row between each quad's rows, on both PDKs (decisions/blocks.md, "The
   low-offset OTA's picture has a tap row between each quad's rows, ..."). Its
   worst sky130A diffusion is 5.92 µm from its taps, 0.99 of 6 µm, where it was
   10.62 µm; gf180mcuD's cell is 3.5 % larger, and its worst 6.22 µm, 0.31 of 20
   µm. Its layout test, until 5c gave the descriptor 6 µm, drew the sky130A cell
   with a copy of the descriptor at 6 µm and found the same cell as at 15 µm,
   every diffusion within 6 µm, which 5a-2's reach let the lowering draw and
   5a's didn't.

   5b-2 is **built** (commit 3b891e2f4): the Miller OTA's sky130A core has a
   well tap between the tail and the pair (decisions/blocks.md, "The Miller
   OTA's sky130A core has a well tap between the tail and the pair, ..."), and
   its gf180mcuD picture, one of its own, none (decision 13). Its tail, the
   middle of the sky130A core's three PMOS rows, is 4.85 µm from its taps, where
   it was 8.18 µm, and its worst sky130A diffusion the driver's, 5.21 µm, 0.87
   of 6 µm, as before; its sky130A cell is 1.9 % larger. Its layout test
   measured the sky130A cell at 6 µm until 5c, as 5b-1's did.

   5b-3 is **built** (commit 4f3691acc): the StrongARM's picture has a substrate
   tap row between the latch and the pair, on both PDKs, as its one picture
   draws both (decision 13; decisions/blocks.md, "The StrongARM's picture has a
   tap row between the latch and the pair, ..."), joined to the ground's rail by
   two `m2` columns at the cell's sides. Its worst sky130A diffusion, the
   latch's, is 2.30 µm from its taps, 0.38 of 6 µm, where it was 7.85 µm; each
   PDK's cell is 3.1 % larger, gf180mcuD's 0.54 µm taller, its worst 2.50 µm,
   0.13 of 20 µm. The DAC comparator, which places it, moves with it. Its layout
   test measured both pictures' sky130A cells at 6 µm until 5c, as 5b-1's did.

   5b-5 is **built** (commit 4f51b3de7): the inverter has a second picture with
   a well tap between its rows, which a field of its parameters,
   `well_tap_between_rows`, chooses, and inverter_x3, the buffer's second stage,
   sets on sky130A alone (decision 13; decisions/blocks.md, "The inverter draws
   a well tap between its rows where its parameters ask, ..."). inverter_x3's
   PMOS, the worst diffusion of the buffer too, is 3.715 µm from its taps on
   sky130A, 0.62 of 6 µm, where it was 6.575 µm; both cells are 4.7 % larger
   there, 0.525 µm taller. gf180mcuD's cells, and the inverter's own on both
   PDKs, don't move: its worst is 2.38 µm on sky130A. The buffer's layout test
   measured the stages' sky130A cells and the buffer at 6 µm until 5c, as 5b-1's
   did.

   5b-4 is **built** (commit 45c93f246): the power switch's picture has a well
   tap beyond each row's gates, on both PDKs (decision 13), joined to the rail
   between the rows by a column of `vdd` of their own on `m4`, at its least,
   which commit 2b321a94c let the width leave out while the rail's other landing
   keeps its arrays (decisions/blocks.md, "The power switch has a well tap
   beyond each row's gates, ..."). Its rows, 7.48 µm from their taps on sky130A,
   are within 4.15 µm, 0.69 of 6 µm; its sky130A cell is 9.4 % larger,
   gf180mcuD's 10.1 %, its worst 4.13 µm, 0.21 of 20 µm. Its layout test
   measured the sky130A cell at 6 µm until 5c, as 5b-1's did.

   5c is **built** (commit 45887d106): sky130A's descriptor gives SkyWater's 6
   µm outside areaid.ld to both classes, "SkyWater's layer table, areaid.ld
   (81:14): 6 um outside it" in the sign-off tables
   (decisions/pdks_and_tools.md, "A PDK's tap distance is per device class,
   ..."), by which the rows place their taps, the lowering keeps them within
   reach, and the sign-off test holds every block's and variant's cell. Magic's
   `drc(full)` still holds LU.2, LU.2.1 and LU.3 at 15 µm, as it writes
   areaid.ld over the GDS that it outputs rather than reading it, and KLayout's
   deck checks neither. No block's layout moves: every golden of the block
   packages and of framework_tests passes, the kept layouts' too, and so do the
   24 sky130A sign-off tests, the worst the low-offset OTA's M1, 0.99 of 6 µm.
   The 25 sign-off tables with a sky130A tap distance line take the new source,
   and the 21 that state a worst, the blocks' and variants' and Ledare's
   unfinished fixture's, go from "of 15 µm" to "of 6 µm", none changing its
   rating. The five copies of 5b's layout test at 6 µm go. The inverter's stays,
   as it checks which picture its parameter chooses, and that the rows refuse
   the plain one at inverter_x3's widths on sky130A; and the StrongARM's
   measured the four tracks' cell, a layout that the block kept, which no
   sign-off test read, until the four tracks became a variant, whose sign-off
   test reads it (commit 509770f16). 6 µm refuses what 15 µm drew at sizes that
   no target declares:

   - the buffer's second stage at 5.15 times, beyond its stated range;
   - the resistor-load preamplifier's bias devices at 16/1 µm, the bias sweep's
     `replica_long_bias`, which no longer draws on sky130A;
   - fixtures of eight of Ledare's tests, which draw sky130A at Magic's 15 µm,
     case by case, through `fixture_pdk`, as their subject isn't the tap
     distance (decisions/rows.md, "A fixture of Ledare's whose subject isn't the
     tap distance draws sky130A at Magic's 15 um, ..."); the reaches' fixtures
     of rows/taps_test.py hold at 6 µm.

   As those tests draw at both figures, a layout generator caches its cells by
   the `Pdk` object rather than its name (decisions/layout_library.md, "A layout
   generator caches a cell by its parameters and the `Pdk` object that drew it,
   ..."). The descriptor and layout.py are in the programs of every layout,
   check and planning action, so the merge reruns those on both PDKs, about
   2,400 actions, and no simulation.

6. **Voltages at DC**:

   - both descriptors' figures, the reverse bias's on sky130A among them
     (decision 11), and sky130A's |V_GB| unchecked: "SkyWater's ranges give
     none";

   - the supplies against each class, then the DC states, whose benches in the
     pool keep the terminals' voltages;

   - every sky130A use's supplies at most 1.95 V, and every supply scale that a
     condition states capped (decision 3):

     - `pvt` (ledare/spec/conditions.py), which seven blocks' specs run, and a
       spec's own `supplies(…)` scale the supply by up to 1.1;
     - a stated scale's highest becomes the lower of the stated scale and the
       supply class's figure over its nominal, on any PDK, and the reports state
       the cap: so 1.1 on gf180mcuD and 1.083 on sky130A;
     - so the inverter's, the buffer's, inverter_x3's, the double tail's and the
       low-offset OTA's `supplies(…, 1.1)` come down to 1.083 on sky130A with no
       spec edit.

     The sky130A qualification tables are refreshed: the Miller OTA's and the
     inverter's, and the mirror bank's and the double tail's sweep tables. So
     are the READMEs that quote sky130A figures at 1.1 of the supply. The
     voltage divider's sweep table and its README's figures are 8b-3's, which
     lengthens its units and raises its use's area, and so redoes them at the
     capped supply. The electromigration tests' figures on sky130A move with the
     supply: a listed shortfall that no longer falls short is removed;

   - resistor current density, with the resistor-load preamplifier's loads
     widened or listed;

   - SKY130's high-voltage wells, with their conformance fixture;

   - `:<block>_<pdk>_voltages`.

   6a is **built** (commit 62b8bf346): both descriptors' figures,
   `Signoff.voltages` with `VoltageFigures` by class and polarity, of kind
   `RELIABILITY` on gf180mcuD and `MODEL_VALIDITY` on sky130A; the pool's DC
   bench keeping each terminal's voltage beside its current, its requests
   unchanged; parts 1 and 2 in `ledare/signoff/voltages/voltages.py`, whose
   action reads the pool through its library alone, with their report,
   voltages_report.proto, their verdict, voltages_reading.py, the test
   `:<block>_<pdk>_voltages` and the `voltages` key of `CHECKS`, which the three
   targets that opt out of the electromigration check opt out of too; a
   conformance fixture, devices and DC states beyond each figure that a
   descriptor gives, which the check must find every one of; and every sky130A
   use's supplies at 0.9, 1.0 and 1.083 of nominal, in its requirements files,
   the buffer's `_LIFETIME` and `SAR_ADC`. Nothing falls short on either PDK,
   commit 7a7faac7a's steered states among them: the worst items are exactly at
   a figure, gf180mcuD's current DAC's switches' gate to body and power switch's
   gate at 3.63 V, or just under it, sky130A's power switch's gate and
   resistor-load preamplifier's M1 drain to body, when steered, at 1.949 V,
   0.9997 of 1.95 V. No electromigration listing moves: none lists a shortfall
   on sky130A. The caps of the specs' stated supplies are 6b-1's.

   6b-1 is **built** (commit 0bfafa383): `Conditions.resolve` caps each supply
   that a test states above the least of the core class's figures that a supply
   bounds, which the descriptor gives (`supply_cap`, `SUPPLY_BOUNDED`, which the
   voltage check's part 1 reads too), at that figure, compared in volts, so that
   `pvt`'s 1.1 stays on gf180mcuD, where 3.63 V is the figure, and simulates at
   1.95 V on sky130A, as the inverter's, the buffer's, inverter_x3's, the double
   tail's and the low-offset OTA's own `supplies(…, 1.1)` do; no other spec
   states a scale above it. A spec check's report states the cap, with the
   figures' kind and source, and the tests whose supplies it lowers
   (`SpecReport.supply_cap`), and so do the spec test's summary, the
   qualification table and a sweep's table, in a sentence. The uses' supplies,
   which the electromigration and voltage checks simulate, are a dimension of
   their own, `use_supplies(…)`, which is never capped. The inverter's and the
   Miller OTA's tables are regenerated.

   6b-2 is **built** (commit 987d6c322):

   - the sweep tables, rerunning with the sweep's `--tests` only the tests that
     state the supply (decisions/specs.md, "A change that moves some figures of
     a record or a README that a sweep or a probe wrote reruns only the tests
     whose results it can move, ..."): the mirror bank's ratios and output range
     at its five sky130A points, which pass at the cap but the 7.2 µm length,
     whose `outc` after layout leaves its band at 1.552 V at fs and -40 °C,
     short of 0.8 of 1.95 V, as all four outputs were short of 0.8 of 1.98 V on
     main before the cap and before commit 4420cf9f5, though its record's run of
     2026-10-26 passed them; and the double tail's decisions, whose energy alone
     moves, 0.029 pJ less in each sky130A column, 1.180 to 1.151 pJ at the
     parameter files' sizes;
   - the READMEs' sky130A figures at 1.1 of the supply: those of the blocks as
     they are, from their reports at the cap (the current DAC's acceptance
     table, the mirror bank's ranges, the double tail's, the low-offset OTA's
     and the blocks' overview's energies and currents, the Miller OTA's
     slew-rate limit, and the electromigration figures that still said 1.1,
     which 6a moved to 1.083), and those of past layouts, sizes and probes as
     they were measured, with a clause where a reader could take one for the
     block's; and, as the user decided on 2026-10-30, the Miller OTA's
     "Results", its passive corners, overlap check and RZ/CC grid rerun on
     today's layout at the cap, as 5b-2 (commit 3b891e2f4) said, every one
     passing as before;
   - the voltage divider's record and README figures are 8b-3's, which lengthens
     its units and so redoes them at the cap.

   6c is **built** (commit 18ce8ad1d):

   - `Signoff.resistor_currents` (`ResistorCurrents`, `ResistorCurrentFigures`):
     each resistor class's most current per µm of its width, of the voltage
     figures' kind, GF180MCU's HRES.11, 1 mA, and SKY130's `res_high_po`, 500
     µA; and the check, `:<block>_<pdk>_resistor_currents`
     (resistor_currents.py, its report resistor_currents_report.proto), which
     divides each resistor's current, the larger of its ends', at each DC state
     and condition of the pool, every passive corner among them, by its strips'
     width, and reports each resistor's peak over the activities unchecked, as
     neither source says whether its figure is an average, an RMS or a peak;
   - the resistor-load preamplifier's loads three strips of 5.38 µm each, the
     same resistance, from two of 3.4 µm: 386 µA per µm, 0.77 of SKY130's
     figure, from 579, 1.16; every expectation of its spec still passes, its
     extracted bandwidth 779.4 MHz rather than 792.1. The voltage dividers are
     within their figures, 0.69 of it on sky130A and 0.26 on gf180mcuD, and no
     other block has a resistor that carries DC current;
   - `Signoff.high_voltage_wells` (`HighVoltageWells`, `HighVoltageWellRule`):
     sky130A's n-well on a net above 1.8 V under hvi, gf180mcuD's unchecked; and
     the check, `:<block>_<pdk>_high_voltage_wells`, which reads each well's net
     from its taps, its voltage at the DC states and over the activities'
     periods at the supply that the rule states, sky130A's nominal, as its 1.8 V
     names a supply's domain, which the supplies' tolerance takes to 1.95 V
     (decided by the user, 2026-10-30), and the drawn marker. No block falls
     short: every sky130A n-well is on `vdd`, at 1.8 V, the five switching
     blocks' over their activities' periods too;
   - a conformance fixture of each: resistors whose DC currents exceed each
     figure, a well drawn without the marker on a net above the voltage;
   - the three targets that opt out of the voltage check opt out of both;
   - and, as it reruns every program anyway, the answers that only checks and
     tests read in a file of the PDK's own, `<pdk>_signoff.txtpb`, which only
     those load (decided by the user, 2026-10-30; decisions/pdks_and_tools.md,
     "A sign-off answer is in a file that only its readers load, ..."). The
     descriptor keeps the tap distance, which the rows draw by, the
     electromigration limits, which the pool's planner reads, and the voltage
     figures, by which every program that resolves a condition caps a test's
     supplies (6b-1).

   6d is **built** (commit d5a1e6bc2): the four checks that read the
   electromigration check's pool share one pair of rules and one verdict on an
   opt-out, and the three that read it beside it one program's shape, with no
   report, verdict or action's key changed (decisions/verification.md, "The
   checks that read the electromigration check's pool, that check among them,
   share one pair of rules, ...").

7. **Voltages in transients**: the pool's activity benches keep the terminals'
   voltages too.

   - The benches first get realistic edges: a driver in the bench, where the use
     has one, as the buffer's second stage shows
     ([What it would find today](#what-it-would-find-today)).
   - Then the step counted what remained, which the probe had put at 54 entries
     on gf180mcuD and 93 on sky130A, and brought the count to the user before
     the switching blocks listed their excursions (decision 7).

   7a is **built** (commit 5e7a6a6ab):

   - the pool's activity bench keeps each terminal's voltage over the period
     beside its current (`_ActivityTerminals`,
     `operating_point.metered_voltages`);
   - part 3 holds every time of every activity's period to the DC figures, each
     time within the transient's tolerance, its reltol read strictly from
     `Tran`'s option (`TRANSIENT_RELTOL`), in the voltage report's `transients`,
     which the test reported and didn't judge (`TRANSIENTS_UNJUDGED` in
     voltages_reading.py, until 7b), so that 7b judged them by an edit of the
     test alone;
   - the conformance fixture's activities put each figure's quantity beyond it;
   - the logic blocks' activities are driven from gates, `COPIES` copies of the
     gate that the input drives (blocks/drivers.py), in place of the driver that
     no use states, the tests' benches keeping their ideal edges. No use states
     what drives the comparators' clocks either, and their use's SAR logic is no
     block, so they keep their ideal 2 % edges: the buffer as their clock's
     driver would be a child in their parameters, which is the user's choice.

   The count is what the probe found and then some, not less. A gate's edge
   kicks the gates that it drives past the supply, as an ideal source never
   does, and lowers the outputs' excursions:

   | Stimulus | gf180mcuD, at 1.1 of the supply | sky130A, at 1.083 of it |
   | -- | -- | -- |
   | The logic blocks, driven from gates | 32 (14 with their 20 ps edges) | 34 (22) |
   | The comparators, their clocks' ideal edges | 44 (the probe's 40, before commit 7a7faac7a's steered activities) | 79 (71) |
   | All | 76 | 113 (131 with the \|V_GB\| that it answers unchecked) |
   | All, were the buffer to drive the comparators' clocks (a probe) | 101 | 129 |

   On gf180mcuD every item is at 1.1 of the supply alone; on sky130A 47 are at
   1.8 V too and 10 at 1.62 V. Nothing falls short of electromigration: the
   logic blocks' worst figures move by at most 0.005 of their limits. 7b lists
   each excursion as decision 7 has it, as the user decides.

   7b is **built** (commit a13a5a5ef): each excursion listed, as the user then
   decided, one `known_violations` entry for `voltages` per device and quantity
   (per node since 7c), from a constant of the target's own (`_EXCURSIONS`) and
   a reason for each PDK and cause (`excursions` of blocks/voltages.bzl), on the
   five targets: the inverter, the buffer and inverter_x3, the StrongARM and the
   double tail, 76 entries on gf180mcuD and 113 on sky130A. Each entry's
   `at_most` is two of the item's tolerances above its worst ratio, rounded up
   to a hundredth: 0.083 to 0.094 above a forward bias and 0.006 to 0.016 above
   every other quantity. The comparators keep their ideal clock edges, and their
   entries say that they depend on them: driving the clocks from a gate waits
   for a use that states its driver. The test judges the activities' items as
   the DC states', an item by its worst at either, and its failure prints the
   entries that would accept what it finds, ready to paste.

   7c is **built** (commit a2c0228e0): the excursions listed per node, as the
   user decided on 2026-10-30 (decision 7). Each finding keeps every node that
   may put it where it is worst, at every time where it is as bad within the
   tolerances, each a terminal's net beyond the supplies, in the block's terms,
   with how far beyond its rail; the test lets a listed node cover an item where
   it is as far beyond as the furthest of them, so that mirror images, as far to
   a few picovolts, are either one, and nothing listed depends on the solver's
   noise. The test's summary groups the items over their figures by the nodes
   that cover them, and its failure prints a small cover. Each node bounds each
   of its causes apart, a forward bias or an overshoot, as the user decided too,
   an entry each, `fn: overshoot`, with its cause's reason. The 189 entries
   became 17 nodes on each PDK, 17 entries on gf180mcuD and 28 on sky130A: the
   inverter's 2 nodes (`a`, `y`), 2 and 3 entries; the buffer's 3 (`a`, `mid`,
   `y`), 3 and 4; inverter_x3's 2 (`a`, `y`), 2 and 2; the StrongARM's 5
   (`outp`, `outn`, `M1.d`, `M10.d`, `tail`), 5 and 9; and the double tail's 5
   (`outp`, `outn`, `tail2`, `fn`, `fp`), 5 and 10 (decisions/verification.md,
   "A switching block lists each node that its activities kick past a rail, ..."
   and "A finding keeps every node that may put it where it is worst, ...").

8. **Well bias and the guidelines** (decisions 5 and 6), each hazard with its
   conformance fixture. Of the guidelines, the probe measured only SKY130's 100
   µA per µm. A probe measures the others first, x.18's redundant cuts
   especially, which could fall short in many layouts. 8a, the well bias, is
   **built** (commit c7b1782e0):

   - `Signoff.well_bias` a message of its own, `WellBias`, whose rules,
     `WellBiasRules`, name the source's rule for the n-well and for the
     substrate: LU.9 and LU.10 on gf180mcuD, a guideline; sky130A unchecked
     (decisions/pdks_and_tools.md);
   - the check, ledare/signoff/well_bias/well_bias.py, in the sign-off checks'
     action, of the circuit alone, flat: each PMOS's body on a net of a `SUPPLY`
     port, each NMOS's and, beyond these words, each resistor's, the substrate,
     on a `GROUND` port's (decisions/verification.md, "The well bias is held on
     the circuit, ...");
   - `well_bias` in `CHECKS`, its item a device, as the tap distance's, without
     `at_most`, a trade-off where listed, as no foundry rejects an uncoded
     guideline;
   - `SignoffReport.checked`, the hazards whose check ran without error, so that
     the sign-off test says of a check of a rule that finds nothing that none
     falls short (2e's "whether a check of a rule that finds nothing passed or
     didn't run");
   - the folded cascode's input pair, M1 and M2, listed, its well on tail;
   - the conformance fixture, a source-tied PMOS on a signal port and an NMOS
     over the substrate on the supply, both found on gf180mcuD, unchecked on
     sky130A.

   No other block's body breaks the rule on either PDK.

   8b's probe measured each guideline of
   [Guidelines with a figure](#guidelines-with-a-figure) on the 49 layouts of
   today's blocks, from their built cells, circuits and resistor current
   reports, in a scratch program that the checks replace:

   | Guideline | Kind | Falls short |
   | -- | -- | -- |
   | GF180MCU LU.7, tap contacts over 3 % of the channels' area | Guideline (drm_16) | Per region, each n-well and the substrate: the Miller OTA's second stage, M7's well, 80 contacts against 144 µm² of channel, 2.69 %, 0.90 of the figure; the power switch's well 0.99 before commit 45c93f246's tap rows, 2.97 after. Over the whole cell, nothing (the Miller OTA 1.58) |
   | SKY130 licon.12, 5.7 µm of source or drain without a licon | NC, a guideline | Nothing: the rows contact every source and drain along its width, the worst stretch 0.225 µm, 0.04 |
   | SKY130 li.2, 10 squares of li without a licon or mcon | NC, a guideline | Nothing: li stands only over cuts, the worst 1.5 squares, 0.15 |
   | SKY130 x.18, redundant mcon and vias | RR, "recommended at any IP level" | 10 mcons whose li and m1 have room for two: the inverter's tap strips, 0.68 µm of li and m1 over one licon, which `tap_row` gives one mcon each, in the inverter (2) and inverter_x3 (3), and again in the buffer (5), which places both. 1,301 of 16,375 connections are a single cut, almost all at least-width crossings that no second cut fits |
   | GF180MCU CO.6iii, Vn.3iii and Vn.4iii, metal over cuts by 0.12 µm on every side | Guideline (drm_16) | Every layout: 12,422 of 12,758 contacts (the least enclosure 20 nm), all 5,081 on matched devices' sources and drains, 94 % of the vias' metal below and 59 % above. The descriptor's enclosures at 0.12 µm draw 17 of the 25 layouts, every cut meeting it, at 1.9 % to 16.8 % more area; 8 need a picture edit |
   | GF180MCU G.MIM, no matched circuitry under a MIM | Guideline, no figure | Nothing: no channel and no resistor under a MIM in any block |
   | SKY130 res_high_po, 100 µA per µm preferred | Guideline | The resistor-load preamplifier's loads, 386 µA/µm, 3.9 of it; the voltage divider's 345, 3.5; its two-and-two variant's 258, 2.6 |

   What fixing each would cost: the voltage divider's `unit_length` 5 → 19 µm,
   its current down to 29 µA, 79.6 µm² against its use's 68.4 (its sweep: DRC
   and LVS clean, the ratio met), and the two-and-two's 14 µm, 73.9 µm²; the
   preamplifier's loads twelve strips of 23.18 µm a load, the same 2.19 kΩ,
   which its picture can't draw, at a schematic bandwidth of 786 MHz against
   980, where layout has taken 980 to 779 and the limit is 732. The user decided
   on the probe (decisions 14 to 17): LU.7 per region, with a third well tap in
   the Miller OTA; CO.6iii and the vias' on matched devices only, step 8c; the
   dividers lengthened, their use's area to 80 µm²; the preamplifier listed.
   x.18 reads "a second cut fits", and `tap_row` puts as many mcons as fit, at
   no area. So 8b is four merge requests, 8b-4 split from 8b-2 on its probe, and
   8c a chain of its own:

   - 8b-1 is **built** (commit 56136bbf9): `Signoff.tap_contacts` and
     `Signoff.contact_coverage` messages of their own, `TapContacts`
     (`TapContactArea`, gf180mcuD's LU.7, 3 %, a guideline; sky130A unchecked)
     and `ContactCoverage` (`ContactCoverageRules`, sky130A's licon.12, 5.7 µm,
     and li.2, 10 squares of `li`, guidelines; gf180mcuD unchecked); their
     checks in the sign-off checks' action,
     ledare/signoff/tap_contacts/tap_contacts.py and contact_coverage.py, each
     region's contacts against its channels, a least
     (`SignoffFinding.at_least`), and each net's widest stretch of diffusion or
     li that no contact reaches (decisions/verification.md, "The tap contacts
     are held per region, ..." and "The contact coverage reads each net's runs
     without a cut, ..."); their keys in `CHECKS`, a listed shortfall a
     trade-off, as both are guidelines; their conformance fixtures, an NMOS of
     30 least widths and lengths over its tap, about 1 % of its channel, and a
     source run on 10 µm beyond its contacts with a stub of li 20 widths long;
     G.MIM, "no MIM above", a geometric intent of its own in the moderate and
     precise presets, which renamed every module with such a group and reran its
     simulations (decision 18; decisions/verification.md, "A matched group from
     moderate up asks for no MIM above its gates, ..."); the Miller OTA's third
     well tap on gf180mcuD, between M7's rows (decision 14); and the two lines
     of [The sign-off table](#the-sign-off-table) that 2e left unbuilt, from
     `Signoff.left_out`, what a check leaves out of a PDK's sources and why: the
     DRC line's density on both PDKs and, on gf180mcuD's matching line where a
     group was checked, how far its rules hold the matched-pair guidelines:
     MP.3, MP.7 and MP.8 to tolerances of Ledare's own, MP.6 and MP.10 in part,
     MP.9 not yet (decisions/pdks_and_tools.md, "What a check leaves out of a
     PDK's sources is the PDK's answer, ...").
   - 8b-2 is **built** (commit ff33bfa9e): `Signoff.redundant_cuts` a message of
     its own, `RedundantCuts` (`RedundantCutRules`, the cuts that it holds:
     sky130A's mcon, via1 to via4 and capm_via, x.18, a guideline; gf180mcuD's
     every contact and via, by its manual's notes on single cuts, a guideline,
     decision 19); the check in the sign-off checks' action,
     ledare/signoff/redundant_cuts/redundant_cuts.py, each connection by one cut
     where the shapes that it lands on have room for two, the single one moved
     if need be, an item a net and the cut's layer, a listed one a trade-off;
     its conformance fixture, a pad of m1 and m2 beyond a tap's end, joined by
     one via1 with room for three more, found on both PDKs; and `tap_row`, which
     puts as many mcons as fit along a tap's strips, at no area. The check finds
     on the layouts that main drew the probe's 10, the inverter's and
     inverter_x3's 5 tap strips, which the buffer places too, and on today's 49
     none. `tap_row` moved six sky130A layouts, as the user decided after commit
     ff33bfa9e's review (decision 19): the inverter's, inverter_x3's and the
     buffer's short taps, from one mcon to two, and current_mirror_ratio1's,
     ota_fast's and resistor_preamp's long ones, one or two more where their
     strips had room, with their post-layout simulations. Its probe of MP.9
     found 24 matched groups on gf180mcuD shorter than twice the least, all of
     them on L, which 8b-4 takes up.
   - 8b-3 is **built** (commit fb4d76562):
     `Signoff.preferred_resistor_currents`, a hazard of its own of the message
     that answers `resistor_currents`, `ResistorCurrents`, as commit fb4d76562
     proposed and the user approved with it, rather than a second figure of
     `resistor_currents` (decisions/verification.md, "The current that a PDK
     prefers in a resistor is a hazard of its own, ..."): sky130A's 100 µA per
     µm, res_high_po's "preferred use", `guideline` set, of a kind of its own,
     `PREFERRED_USE`, a preference that SkyWater states without a reason, within
     the range where its models are valid; and gf180mcuD's unchecked, as its
     manual states HRES.11's limit alone. Its check,
     `:<block>_<pdk>_preferred_resistor_currents`, is the resistor current
     check's program given its hazard (preferred_resistor_currents_main.py),
     whose report, `ResistorCurrentsReport`, says that it is a guideline, judged
     by that check's verdict under its own key, a listed shortfall a trade-off,
     with its line of the sign-off table after the figure's, which the targets
     that opt out of `resistor_currents` opt out of too; its conformance case is
     the resistor fixture at 1.2 of the guideline, 120 µA per µm on sky130A,
     which its 500 µA holds. The voltage dividers' sky130A units are 19 µm and
     the even chain's 14 µm (decision 16): 97.7 and 98.3 µA per µm, 0.98 of the
     guideline, at 1.083 of the supply, 90 °C and `ll`, their cells 79.65 and
     73.86 µm² under their use's 80 µm², 0.35 µm² (0.4 %) above the first, every
     test of both passing, with their sweep record and README refreshed at the
     capped supply. With 5 µm units the divider carried 123 µA at 1.1 of the
     supply, 1.98 V; with 19 µm units it carries 34.2 µA at 1.083 of it. The
     resistor-load preamplifier's loads are listed at 3.9 of the guideline, with
     decision 17's reason. No other block has a resistor over the guideline at a
     DC state: the Miller OTA's RZ, which carries none, peaks at 121.5 µA per µm
     while it slews (ff, passives hh, 1.949 V), which neither check holds, as
     neither source says whether its figure is an average, an RMS or a peak (its
     README, "Resistor current"). The new hazard is a field of `Signoff` in
     pdk.proto, which every program loads, so it reran every layout, check and
     planning, and no simulation but the dividers' sky130A ones, as their units
     moved.
   - 8b-4 is **built** (commit 37b5193d0), split from 8b-2: GF180MCU's MP.9 as
     the matching test's "non-minimum size", a geometric intent of its own,
     `NonMinimumSize`, in the moderate and precise presets, every finger's L and
     W at least twice its class's least, from gf180mcuD's sign-off file
     (`MatchingFigures.sizes`, 10.6.2 MP.9), sky130A answering it unchecked
     (decision 20; decisions/verification.md, "A matched group from moderate up
     asks for non-minimum sizes, ..."); its conformance fixture, a moderate pair
     of the least NMOS, found on gf180mcuD and unchecked on sky130A; gf180mcuD's
     MP.9 omission gone. Of the 15 short groups from moderate up, the Miller
     OTA's input pair and the folded cascode's pair, mirror and tail's group are
     lengthened to 0.56 µm, W kept, every expectation of their specs passing
     after layout, and the StrongARM's 3, the double tail's 4, the
     preamplifier's 2 and the fast OTA's 2 are listed, each for what its
     lengthening failed in 8b-2's probe, before layout, at 0.56 µm with W kept
     and with W/L kept: the StrongARM resolved no decision in its bench's
     threshold scan with W kept, and with W/L kept its energy (1.94 against 1.89
     pJ) and area (323 against 321 µm²) exceeded their budgets, its decision
     taking 905 ps rather than 526, within its 1.5 ns; the double tail decided
     wrongly at one condition and its precharge fell short at one with W kept,
     its decision taking 1.35 ns rather than 0.50, and with W/L kept its energy
     exceeded its budget at 11 conditions (4.16 pJ, from 2.48), its cell 291 µm²
     rather than 205; the preamplifier's picture couldn't draw it with W kept,
     two gate contacts at one x, and before layout its bandwidth fell short at 3
     conditions, its outputs' common mode at 15 and its recovery at 11, and with
     W/L kept its rows exceeded the tap distance and its recovery fell short at
     3; the fast OTA's unity-gain frequency fell short of its 194 MHz at one
     condition, 191 MHz with W kept and 190 with W/L, from 218. The Miller OTA
     and the folded cascode met their specs at 0.56 µm. The folded cascode lists
     its tail group's same metal, which its picture's bias columns met at 0.5 µm
     by coincidence (decisions/blocks.md). The intent renames every module with
     a moderate or a precise group, whose simulations rerun: 5,603, 5.08 h of
     action time, measured with the Miller OTA's lengthened pair and before the
     folded cascode's, whose gf180mcuD simulations reran once more.

   8c is **built** (commit afbf3fa04), its cost measured first, as the user
   asked: `Signoff.matched_cuts` a message of its own, `MatchedCuts`
   (`MatchedCutRules`, each cut's conductors and their figure: gf180mcuD's
   contact by m1, 0.12 µm, CO.6iii, a guideline, as no via is a matched device's
   cut there, its straps Metal1, so that Vn.3iii and Vn.4iii hold none: the user
   left a matched strap's first via out of the device's cuts on 2026-10-31,
   holding Vn.3iii and Vn.4iii there a follow-up to measure first, built since
   (commit 5e67809eb, below); sky130A unchecked, as SkyWater recommends no
   enclosure beyond what its decks check), in the descriptor, as the rows read
   it (`IN_DESCRIPTOR`); the rows draw a matched transistor's straps and heads'
   pads around their contacts by it, and the resistors a matched resistor's
   heads' (decisions/rows.md); the check in the sign-off checks' action,
   ledare/signoff/matched_cuts/matched_cuts.py, each matched device's cut layer
   against the least metal around its cuts, an item a device and a cut's layer,
   "M1: contact", a least that may equal its figure
   (`SignoffFinding.may_equal`), a listed one a trade-off
   (decisions/verification.md); its conformance fixture, a moderately matched
   pair drawn with the least metal, 20 nm, found on gf180mcuD, the same pair
   unmatched not held, unchecked on sky130A. On the layouts of main every
   matched transistor's contact had 20 nm on its narrowest side and the voltage
   divider's units' 60 nm; on 8c's none falls short. The first measure, every
   matched transistor's contact, drew 22 of the 25 gf180mcuD layouts: the
   preamplifier's rows, each matched one 0.165 µm taller, left its upper quad
   row beyond 15 µm of its tap, and the StrongARM's latch head, 0.46 µm wide,
   left a 15 nm notch under its PMOS row's `outp` gate access, which the DAC
   comparator follows. The user took the area for compliance (2026-10-30), so
   each got a placement bound, and the StrongARM another for its clock's
   coupling (decisions/blocks.md, their entries):

   | Layout, gf180mcuD | Area, µm² | Change |
   | -- | -- | -- |
   | ota | 321.0 → 339.8 | +5.8 % |
   | current_mirror_width3p6 | 37.1 → 39.2 | +5.6 % |
   | ota_fast | 212.2 → 223.8 | +5.5 % |
   | current_mirror, its length0p9, length1p1 and ratio1 | 38.6 → 40.2, and alike | +4.25 % |
   | ota_low_offset | 923.8 → 948.2 | +2.6 % |
   | double_tail | 205.3 → 210.4 | +2.5 % |
   | mirror_bank | 1554.5 → 1588.3 | +2.2 % |
   | preamp | 544.3 → 555.6 | +2.1 % |
   | current_mirror_width4p4 | 40.6 → 41.2 | +1.6 % |
   | current_dac | 3163.9 → 3183.2 | +0.6 % |
   | miller_ota | 2072.6 → 2079.7 | +0.3 % |
   | strongarm | 268.9 → 271.2 | +0.9 % |
   | folded_cascode | 3256.1 → 3264.7 | +0.3 % |
   | dac_comparator | 10133.1 → 10151.1 | +0.18 % |
   | voltage_divider, its units2_2 | unchanged | 0 |

   Each is within its use's `max_area`. The kept layouts move alike:
   double_tail_authored +2.7 %, strongarm_four_tracks +0.8 %; the buffer,
   inverter_x3, the inverter, the capacitor array, the power switch and the RC
   low-pass, which have no matched transistor, don't move, nor does any sky130A
   layout. The preamplifier's loads and quad are placed at least 590 nm apart,
   so that its upper quad row is held to DF.14's 20 µm, which the lowering keeps
   as it widens them to 1105 nm; its two framework size variants that failed
   draw with it. The StrongARM's gates' channel is at least 1100 nm, which
   clears the notch. The outputs' wider drain straps took the clock's coupling
   into each output to 531.3 aF at the jog's channel's 1200 nm, over its 520 aF
   ceiling, a regression limit halfway between the layout's coupling and the
   picture's without the clock kept from the outputs, re-derived on 2026-10-31,
   as the user asked: under 8c's rows those are 531.3 and 559.4 aF, so 540 aF.
   The jog's channel stays at least 1200 nm, 531.3 aF, 8.7 aF within the
   ceiling, at least the 1.8 aF that the block had before, so that 8c leaves it
   no nearer its ceiling, and 100 nm clear of a step: 1100 nm gave 534.8 aF and
   1095 nm 544.5 aF. sky130A's 670 aF doesn't move. Before the re-derivation,
   1900 nm kept main's margin under 520 aF, in 281.6 µm². Every layout passes
   DRC, LVS, the matching test, the sign-off test and its spec after layout. The
   matched heads' taller pads hold 25 gate accesses' via1s under their m2 tracks
   with room for a second, which the lowering drew as one cut: 14 items, a net
   and via1 each, the current DAC's 2, the folded cascode's 7, the mirror bank's
   1, the low-offset OTA's 2 and the preamplifier's 2, were listed under the
   redundant cuts, until the lowering drew as many cuts as fit at a contact's
   via, a follow-up to commit afbf3fa04 that the user asked for on 2026-10-31
   (commit 8995a488c), which removed the listings. The qualification records'
   gf180mcuD sweep figures, of the current mirror's finger counts, the double
   tail's authored construction, the mirror bank's sweep points and the voltage
   divider's, are of the layouts before 8c, which they say, until a sweep of
   each block, which no step runs, refreshes them. *Rejected,* measured: sources
   and drains alone, sparing the heads, which drew 24 of 25 layouts at most 1.6
   % larger and listed no redundant cut, but left the matched gates' contacts
   short of CO.6iii, and the StrongARM's clock coupled 528.5 aF.

   The first vias are **built** (commit 5e67809eb), their cost measured first,
   as the user asked on 2026-10-31 ("do the first via rule because I think it's
   valuable to have all of GF180's guidelines encoded"): gf180mcuD's answer
   gives Vn.3iii's and Vn.4iii's figures for Via1 again, Metal1 and Metal2 by
   0.12 µm (7.14); the check holds every via1 on the Metal1 that joins a matched
   device's contacts, its straps and heads, the routing's Metal1 that leaves
   them and the tap rails that the routing joins them to, as the user decided on
   2026-10-31 over the narrow reading, the via1s on the straps and heads alone
   (decisions/verification.md); the lowering draws those vias' pads, and the
   cuts that it fills there, by the figure, finding them in its graph before it
   solves (decisions/routing.md, "A matched device's first vias, ..."); the rows
   keep room for their pads beside a matched strap and at a mirrored row's axis,
   draw a matched resistor's head for two of them and a tap row's rail on a
   matched net 0.50 µm tall (decisions/rows.md); and the redundant cuts read the
   room for a second cut beside a matched device's cut at the figure, so that
   the 7 single cuts beside a track's end that the figure leaves no room to
   double, of the current DAC's `b`, the folded cascode's `bp`, `ibias`, `inn`
   and `inp` and the preamplifier's `inn` and `inp`, pass its rule, room within
   the drawn conductors; the queued redundant vias' stricter reading, every
   connection at least two cuts with a net's opt-out, is where they would be
   found (decisions/verification.md). Measured first, on the layouts of commit
   8995a488c, every one of the 616 via1s of 13 layouts that stand within 0.12 µm
   of a matched device's contact fell short, at worst none of Metal1 past a
   side, a cut flush with a strap's or a head's edge, and 10 nm of Metal2, a
   track's or a pad's side; the narrow reading held 634 on its own layouts, and
   left 410 that the broad reading holds short, which its check passed. Held so,
   every gf180mcuD layout draws, and its checks hold 1,188 first via1s in 29
   layouts and variants, 23 of which hold any, none short:

   | Layout, gf180mcuD | Area, µm² | Change |
   | -- | -- | -- |
   | current_dac | 3183.2 → 3393.9 | +6.62 % |
   | mirror_bank | 1588.3 → 1691.9 | +6.52 % |
   | current_mirror and its five variants | 40.2 → 42.0, and alike | +4.34 to +4.56 % |
   | ota_low_offset | 948.2 → 983.5 | +3.73 % |
   | folded_cascode | 3264.7 → 3375.5 | +3.39 % |
   | preamp | 555.6 → 571.8 | +2.92 % |
   | strongarm | 271.2 → 279.1 | +2.91 % |
   | strongarm_four_tracks | 279.5 → 287.4 | +2.82 % |
   | miller_ota | 2079.7 → 2134.3 | +2.63 % |
   | double_tail_authored | 216.2 → 221.6 | +2.47 % |
   | ota_fast | 223.8 → 229.0 | +2.32 % |
   | double_tail | 210.4 → 214.0 | +1.71 % |
   | ota | 339.8 → 343.5 | +1.11 % |
   | dac_comparator | 10151.1 → 10212.5 | +0.60 % |
   | voltage_divider, its units2_2 and their authored variants | unchanged area, though all four draw otherwise | 0 |

   Each is within its use's `max_area`; the current DAC and the mirror bank grow
   more than 8c's largest, the OTA's +5.8 %, as do no others. No sky130A layout
   moves. The StrongARM's clock columns stood over its input pair's gates, which
   its matching test failed, so the clock keeps three spacings from the tail's
   metal on gf180mcuD, which stands them over the drains; the outputs' own first
   vias' pads couple more of the clock into them, so its ceilings were
   re-derived by their rule, 570 aF for the three levels and 600 aF for the four
   tracks, which couple 562.8 and 596.5 aF at the jog's channel's 1200 nm, as
   before, 7.2 and 3.5 aF within them; its gates' channel, which the first vias'
   pads widen to 1410 nm, needs no bound (decisions/blocks.md). The folded
   cascode's `vss` first vias, on the tracks from its sinks' straps, kept two
   cuts each at the figure once a matched via's array may reach past its wire by
   the figure, where with one MB1's and MB2's drops had come 293 µV apart, past
   the symmetry test's 257 µV (decisions/routing.md). The Miller OTA's rails on
   matched nets are 1.02 µm tall where it states 0.9 µm, so that its rail vias
   keep the two rows of cuts that its current needs (decisions/rows.md). The
   divider's authored construction lands on heads that `Layout.resistors` draws
   wide enough for two first vias. The double tail draws at main's placement. Of
   the size variants, the StrongARM's and its four tracks' `reset fingers+1` and
   `reset fingers*2` on gf180mcuD, which draw on main, no longer draw, four
   regressions, 5 nm short: the rows' room widened their PMOS row past the
   column that the pair's `M10` drain holds. *Rejected,* measured: the narrow
   reading, above; the landings from a matched strap or head held, the routing's
   Metal1 and the rails not, which left 60 vias on tap rails short.

9. **The sweep's columns**, `signoff` and `volts`, and what a `schematic_only`
   sweep checks (decision 8). **Built** (commit 8172e1ee7):

   - `signoff` runs the sign-off checks' action's code on each variant's cell
     and circuit; `volts` runs the programs of the checks that read the
     electromigration check's pool beside it, as their actions run them (since
     Commit 54d10b8a7 by each one's function of what it measures from, which its
     command line calls too, rather than by its command line), given the
     variant's pool, which the variant simulates once and the electromigration
     check reads too. Each counts as `known_violations` keys the shortfalls,
     with those that the block lists: the voltages by the node and the cause, as
     a block lists them since step 7c, so the inverter's `volts` is 2 on
     gf180mcuD and 3 on sky130A, the entries that it lists, where 8 and 9 of its
     devices' quantities are over their figures.
   - The sweep names no check that reads the pool: ledare.bzl gives it each of
     `_POOL_CHECKS` but the electromigration check, each entry naming the
     function that gives its report's shortfalls (`shortfalls`,
     ledare/signoff/shortfalls.py), and the sweep's record has a field of each
     report, by the check's key, which a check that joins `_POOL_CHECKS` adds
     with its entry, as 8b-3's guideline did when the two were merged. `signoff`
     counts 8c's matched cuts from the sign-off checks' code with no change of
     its own.
   - Measured on two variants of the inverter, at its parameters and at 1.5
     times its widths, with `test_delay` and `test_area`, at
     `--jobs=1 --workers=4`: with a layout, 25 sessions a variant with the
     columns and without on both PDKs (5 of `test_delay`, the pool's 15 and 5
     after layout), and the checks 0.1 to 0.2 s of a variant's 6 s on gf180mcuD
     and 12.5 s on sky130A, about 2 %, within the machine's noise in the sweeps'
     wall times; `schematic_only`, 20 sessions a variant where there were 5, the
     pool's 15, from 0.3 to about 1.3 s a variant on gf180mcuD and from 2.3 s to
     between 7 and 9.5 s on sky130A, by the machine's load, as decision 8 has it
     simulate the pool for `volts`, a cost that the user approved with commit
     8172e1ee7 (2026-10-31), which could be revisited.

**The order, and the merge requests.** It follows what each step costs the
blocks ([What it would find today](#what-it-would-find-today)), what it reads,
and what else is in flight:

- Commit 7a7faac7a (t3/em-steered) rewrites the electromigration test's opt-out
  check and `_layout_checks`.
- Commit b69545f62 (t3/miller-m4-lane, the Miller OTA's `m4` lane), stacked on
  commit 7a7faac7a, touches the Miller OTA's gf180mcuD picture alone, and no
  taps.

| MR | Step | What it holds | Waits for |
| -- | -- | -- | -- |
| 2a (commit 81455b22c, built) | 2 | The catalogue: `Pdk.signoff`, `DeckRules`, `Unchecked` and `SignoffReport`; every hazard answered on both PDKs, "not built (step N)" where it isn't; `DescriptorTest`'s completeness; `max_tap_distance_nm` and `Pdk.electromigration` moved into it, the rows reading the first; pdks_and_tools.md's decision and decisions.md's first rule. No block changes | main |
| 2b (commit 6221dc3e5, built) | 2 | The use's requirement, then `ledare.Electromigration`, renamed `ledare.Lifetime`: parameters.proto, requirements.py, children.py, the 14 block protos, the docs; then 2a's `ElectromigrationHazard` renamed `Electromigration`, the name that this proposal gives it, with its comment's note of the clash dropped | main, beside 2a |
| 2c (commit 4042632f8, built) | 2 | DRC, matching, symmetry and electromigration as report actions, their tests reading the reports and judging them by what the block lists, which no action reads | commit 7a7faac7a merged |
| 2d-1 (commit 5e1222aae, built) | 2 | `known_violations` and `unchecked` in the macros and providers, with the electromigration check's `known_overcurrents` and `no_electromigration_check` (and commit 7a7faac7a's new check) moved; decisions.md's second rule; verification.md's "Shortfalls are listed by PDK, net and layer", specs.md's entries that name them, electromigration.md's decisions 2, 6, 10, 11, 14 and 17, and the guides' passages (writing_a_block.md, layout.md, sweeps.md) | 2c |
| 2d-2 (commit ea179842d, built) | 2 | Matching and symmetry: `known_mismatches` in nine blocks and the kept layouts' tests, `known_asymmetries`, and the drops a check of their own; verification.md's "Shortfalls are listed by PDK, group and rule" and "The symmetry test reads the parasitic rules of `known_mismatches`", the entries of schematics.md, rows.md, specs.md and blocks.md that name them, and the guides' passages (intents.md, layout.md, sweeps.md, writing_a_block.md); and the electromigration package's docstring (its `__init__.py`), which 2d-1 left naming `no_electromigration_check`, as 2d-2 reruns that check's programs anyway. It reruns no layout and no spec planning, so the other words that 2d-1 left go to 6a. And, as it reruns every check's actions anyway, each check's report in a file of its own and DRC's and LVS's programs without the symmetry check's code (verification.md, "A report is in a file that only its readers load"), so that a later step that changes one check's report reruns that check's actions alone | 2d-1 |
| 2d-3 (commit 912a971ca, built) | 2 | The post-layout spec and DRC: `known_postlayout_failures`, the post-layout tests no longer manual, a listed shortfall marking the block unfinished; Ledare's fixtures; verification.md's "A known post-layout failure is a manual test, not a red one" and "A block with a known post-layout failure can't be used by other blocks", and writing_a_block.md's passage | 2d-2 |
| 2e (commit e33974ea7, built) | 2 | The sign-off table of every block and variant, and its check. It reads each check's report (2c), which says what ran (DRC's decks with their options, `DrcDeck`; the electromigration check's conditions and the spec's refusals) and what it found, and what the block lists, and why, from its LedareBlockInfo, which no report carries. `SignoffReport` lacks what the table also says, each added where it first has something to say: whether a check of a rule that finds nothing passed or didn't run (added by 8a, commit c7b1782e0: `checked`, the hazards whose check ran without error); what a check left out, and why. The checks that read simulations have reports of their own, which say what ran and what they left out, the voltages' kind among it (`VoltagesReport`, since 6a). As built, no report gained a field: each says what its check left out already, and the electromigration line takes its limits' source from the PDK's answer, which the table loads | 2a, 2d-3 |
| 3 (commit 8c1d24e53, built) | 3 | The invariants. They cost no block anything, and read no catalogue | main, beside step 2 |
| 4 (commit 16f82bbb7, built) | 4 | Magic's antenna check in DRC's action, a deck of its report, parsing `antennacheck debug`; the conformance suite, with the antenna fixture on both PDKs. It costs no block anything | 2a, 2c |
| 4b (commit 63975aa22, built) | 4 | A patch of Magic's antenna check, which checks each piece of a node at each plane, through stacked contacts too, from each of its gates that no check from another has reached; the antenna fixture's gate joined on `m3` alone, through stacked vias, to a larger one, which Magic visits first. It costs no block anything | 4 |
| 6a (commit 62b8bf346, built) | 6 | Voltages at DC: both descriptors' figures (the reverse bias among them, sky130A's \|V_GB\| unchecked), the pool's readers keeping the voltages (no request changes), parts 1 and 2, `:<block>_<pdk>_voltages`; every sky130A use's supplies at 1.083 of nominal beside them, so that it merges green, with the electromigration figures that move; the re-measure of commit 7a7faac7a's steered states; `requirements.lifetime`'s errors and parameters.proto's comment on `Lifetime`, which name the electromigration check alone, naming the voltage check too; and, as 6a reruns the layouts and the spec planning that hold them anyway, the words that 2d-1 and 2d-2 left naming the old attributes: spec.py's `activity` and `operating_point` docstrings (`no_electromigration_check`, `known_mismatches`), `requirements.lifetime`'s error and child.py's comments (`no_electromigration_check`), extracted.py's docstring, which names `check.extract_verified`, `lvs_check.extract_verified` since 2d-2, and eda.py's `Antenna` docstring, which names verification.proto for `AntennaViolation`, drc_report.proto since 2d-2 | 2b, 2d-3 |
| 6b-1 (commit 0bfafa383, built) | 6 | Every stated supply scale capped as `pvt`'s is, and the qualification tables that the cap moves (the Miller OTA's and the inverter's), regenerated | 6a |
| 6b-2 (commit 987d6c322, built) | 6 | The sweep tables (the mirror bank's and the double tail's; the voltage divider's is 8b-3's, which redoes it with longer units) and the READMEs that quote sky130A figures at 1.1 of the supply, refreshed | 6b-1 |
| 6c (commit 18ce8ad1d, built) | 6 | Resistor current density, the resistor-load preamplifier's loads, SKY130's high-voltage wells, with their conformance fixture; and, decided by the user, as it changes the descriptors anyway, the answers that only checks read moved out of the descriptor that every program loads, into a file of their own, so that a figure's edit reruns those checks alone (framework_feedback.md, "A check's figure in the descriptor reruns every program") | 6b-1 |
| 6d (commit d5a1e6bc2, built) | 6 | The checks that read the electromigration check's pool consolidated, as the user asked: one pair of rules and one verdict on an opt-out for the four, one program's shape for the three that read it beside it; no report, verdict or action's key changes | 6c, 7c |
| 7a (commit 5e7a6a6ab, built) | 7 | Transients: the activity readers keeping the voltages, part 3 of the check, reported and not judged; the benches' realistic edges first (the logic blocks' inputs from gates), then the count of what remains, to the user | 6b-1 |
| 7b (commit a13a5a5ef, built) | 7 | The switching targets' excursions listed as the user decided, an entry per device and quantity, and the test judging the activities' items | 7a, the user's decision |
| 7c (commit a2c0228e0, built) | 7 | The excursions listed per node, with a bound for each cause, as the user decided on 2026-10-30: each finding keeps the nodes that may put it where it is worst, the test lets a listed node cover it within their tolerances, and the five targets' 189 entries become 17 nodes on each PDK, 17 entries on gf180mcuD and 28 on sky130A | 7b, the user's decision |
| 5a (commit 30a628178, built) | 5 | The tap-distance module, each point's distance around wells, by y; the signoff test; the rows calling it; GF180MCU's LU table, which costs nothing; the conformance fixture. sky130A stays at 15 µm | 2a, 2d-3 |
| 5a-2 (commit 6de508c71, built) | 5 | The reach of a row that two tap rows hold together, by the more of L − t − F and 2(L − t) − S, S the greatest sum of a point's distances to each (`widest_sum`), t the module's tolerance; the premise that it is derived from, and a test that probes it. No layout moves | 5a |
| 5b-1 (commit 5f5f96911, built) | 5 | Tap rows in the low-offset OTA, one between each quad's rows on both PDKs, with its goldens and post-layout tables; a layout test that draws its sky130A cell at 6 µm and measures it | 5a-2 |
| 5b-2 (commit 3b891e2f4, built) | 5 | Tap rows in the Miller OTA, a well tap between the tail and the pair on sky130A, whose picture is its own (decision 13), with its goldens and post-layout tables; a layout test that draws its sky130A cell at 6 µm and measures it | 5a-2, commit b69545f62 merged |
| 5b-3 (commit 4f3691acc, built) | 5 | A tap row in the StrongARM, between its latch and its pair on both PDKs, the DAC comparator following it, with their goldens and the post-layout table; a layout test that draws both pictures' sky130A cells at 6 µm and measures them | 5a-2 |
| 5b-4 (commit 45c93f246, built) | 5 | Tap rows in the power switch, a well tap beyond each row's gates on both PDKs, joined by a column of `vdd` on `m4` at its least (commit 2b321a94c), with its goldens, README's tables and sign-off table; a layout test that draws its sky130A cell at 6 µm and measures it | 5a-2, commit 2b321a94c |
| 5b-5 (commit 4f51b3de7, built) | 5 | A well tap between inverter_x3's rows on sky130A, in a second picture of the inverter's that a field of its parameters chooses (decision 13), the buffer following it, with their goldens, the README's tables and the sign-off tables that it moves; a layout test that draws the stages' sky130A cells at 6 µm and measures them and the buffer | 5a-2 |
| 5c (commit 45887d106, built) | 5 | sky130A's 6 µm in its descriptor, and the sign-off tables that it moves; the blocks' copies of the layout test that draws their sky130A cells at 6 µm go, as the sign-off test holds the cells to it from then. As built, with Ledare's fixtures that 6 µm refuses drawn at 15 µm through one test helper, the reaches' fixtures held to 6 µm, and the layout generators' cache keyed by the `Pdk`, not its name | 5b-1 to 5b-5 |
| 8a (commit c7b1782e0, built) | 8 | Well bias: the folded cascode lists its input pair; the conformance fixture | 5a |
| 8b-1 (commit 56136bbf9, built) | 8 | After a probe of the guidelines (step 8), decided by the user (decisions 14 to 18): the tap contacts (LU.7, per region) and the contact coverage (licon.12, li.2), each a hazard with its fixture; G.MIM in the matching test, a geometric intent of its own, which renames every module with a moderate or precise group (decision 18); the Miller OTA's third well tap on gf180mcuD; and the two lines of "The sign-off table" that 2e left unbuilt, as nothing that the table read stated them: the DRC line's reason that density isn't checked, and the matching line's matched-pair guidelines that its rules hold to tolerances of Ledare's own, in part or not at all, GF180MCU's MP.3, MP.7 and MP.8, MP.6 and MP.10, and MP.9, not yet, both in the PDKs' sign-off files (`left_out`); and the goldens, qualification and sign-off tables that they move | 5a, 6c |
| 8b-2 (commit ff33bfa9e, built) | 8 | The redundant cuts (SKY130's x.18, "a second cut fits", and GF180MCU's notes on single cuts, decision 19) with its fixture; `tap_row` putting as many mcons as fit, which moved six sky130A layouts, the inverter's, inverter_x3's, the buffer's, current_mirror_ratio1's, ota_fast's and resistor_preamp's, with their goldens and the tables that they move; MP.9 went to 8b-4 | 8b-1 |
| 8b-3 (commit fb4d76562, built) | 8 | SKY130's preferred 100 µA per µm in the resistor current check, a guideline: the voltage dividers lengthened and their use's area raised (decision 16), the resistor-load preamplifier listed (decision 17), and the tables that it moves; with them the divider's sky130A sweep table and README figures at the capped supply, which 6b-2 left to it | 8b-1, commit d5a1e6bc2 |
| 8b-4 (commit 37b5193d0, built) | 8 | GF180MCU's MP.9, matched devices' L and W against twice the least, in the matching test, a geometric intent of its own from moderate up, gf180mcuD's alone (decision 20): the Miller OTA's and the folded cascode's short groups lengthened, the folded cascode's tail group listing its same metal, the StrongARM's, the double tail's, the preamplifier's and the fast OTA's short groups listed; the renamed modules' goldens and every table that they move | 8b-2 |
| 8c (commit afbf3fa04, built) | 8 | GF180MCU's CO.6iii, a hazard of its own, held on the cuts of the matched devices, their contacts on gf180mcuD, which the rows and the resistors draw at 0.12 µm there, its cost measured first (decision 15): every matched transistor's and resistor's contacts; the preamplifier's and the StrongARM's placement bounds; 14 redundant cuts that the matched heads make room for listed; every moved layout's goldens and the tables that they move | 8b-1 |
| 9 (commit 8172e1ee7, built) | 9 | The sweep's `signoff` and `volts` columns, and what a `schematic_only` sweep checks: the well bias, and the checks that read the pool but the high-voltage wells, from the pool that it simulates for them | 5c, 6c, 7b, 8b-1, 8b-2 and 8b-4; built before 8b-3 (commit fb4d76562), whose guideline's field of the sweep's record and `shortfalls` were added when the two were merged |

So step 3 is built beside step 2, then 4, 6, 7, 5, 8 and 9. Step 6 comes before
step 5 because:

- it reaches every sky130A use and spec, a policy that the later steps' figures
  assume;
- step 5's taps change five blocks' layouts, a merge request each, the Miller
  OTA's after commit b69545f62 changes its pictures.

## Decisions

The user decided these on the proposal; each is recorded in decisions/ when its
step is built. Decisions 3, 4 and 7 were amended, and 11 added, when the user
answered the questions that step 1's probe raised
([What it would find today](#what-it-would-find-today)); 12 when the user
answered the question that step 5a's review raised; 7 again on 2026-10-30, when
the user saw step 7b's listing (step 7c); and 14 to 17 on 2026-10-30, when the
user saw step 8b's probe of the guidelines, 18 the same day, on commit
56136bbf9, 19 on commit ff33bfa9e's, and 20 the same day, on 8b-2's probe of the
matched groups.

01. **One attribute lists what any check finds that a block accepts, and one
    what a check has nothing to read in**:
    `known_violations = {"<pdk>": {"<check>": {"<item>": {"why": ...}}}}`, with
    `at_most` where the check holds a PDK's figure, and
    `unchecked = {"<check>": "why"}`, on `ledare_block` and `ledare_variant`,
    the first on `layout_matching_test` too. A listed shortfall of `postlayout`
    keeps the block's tests green but marks it unfinished, so that no parent and
    no chip uses it. They replace `known_mismatches`, `known_asymmetries`,
    `known_overcurrents`, `known_postlayout_failures` and
    `no_electromigration_check`, so that a block author learns one form, every
    check is strict both ways and keeps running, and a check added later adds no
    attribute. The user chose a self-consistent API over keeping the existing
    attributes. *Rejected:* an attribute per check, as today (five forms, two of
    which silence a whole test); the two attributes for the new checks alone,
    beside the existing ones (two forms for one thing)
    ([Exceptions and opt-outs](#exceptions-and-opt-outs)).

02. **Electromigration is a hazard of the catalogue, and its requirement is the
    use's lifetime**: `Pdk.electromigration` moves to
    `Pdk.signoff.electromigration`, answered as the other hazards are, its
    `ElectromigrationRules` as the figures; and the use's requirement, then
    named `ledare.Electromigration`, which 15 of the blocks' requirements
    messages hold (in 14 protos, the OTA's two), is renamed `ledare.Lifetime`,
    the name that `requirements.lifetime` and its errors already use: the
    temperature and the supplies at which the use's chip runs for its life,
    which both checks read. The electromigration check's decisions otherwise
    stand, and the change is mechanical. *Rejected:* keeping both names, so that
    the voltage check reads `supply_scales` from a requirement named for another
    check ([A catalogue of hazards](#a-catalogue-of-hazards)).

03. **sky130A is held to its models' validity ranges, labelled as such**, since
    a result outside them is outside what the spec can claim.

    - **The uses.** Every sky130A use, each of which states 1.1 today, states at
      most 1.95 / 1.8 = 1.083 of nominal or lists the shortfall.
    - **The specs.** Every supply scale that a condition states is capped as
      `pvt`'s is, on any PDK: `pvt`'s, and a spec's own `supplies(…)`. A stated
      scale's highest is the lower of the stated scale and the supply class's
      figure over its nominal, and the reports state the cap (step 6). So the
      inverter's, the buffer's, inverter_x3's, the double tail's and the
      low-offset OTA's `supplies(…, 1.1)` come down to 1.083 on sky130A with no
      spec edit, as `pvt`'s 1.1 does.

    *Rejected:*

    - leaving sky130A's voltages unchecked, since SkyWater publishes no limit
      for a device's life ([Safe operating voltages](#safe-operating-voltages));
    - capping `pvt` alone, which left those targets simulating their core
      devices at 1.98 V;
    - refusing a stated scale beyond the figure, which would make each of those
      specs state another PDK's tolerance, or its own cap.

04. **sky130A's tap distance is 6 µm**, what SkyWater publishes for an area that
    the chip doesn't mark, if the probe found today's blocks within it, or
    close; if they were far beyond it, the choice went back to the user. The
    probe found 7 of the 20 sky130A layouts with transistors beyond it, the
    worst at 1.78 (the low-offset OTA's 10.69 µm). The user kept 6 µm: step 5
    adds tap rows in the five blocks (the low-offset OTA, the Miller OTA, the
    StrongARM, the power switch and the buffer, with its inverter_x3), and the
    DAC comparator follows its StrongARM. *Rejected:* 15 µm, as Magic checks,
    which holds only if each use states that its chip marks the block low tap
    density, 50 µm or more from the pad frame
    ([Latch-up: the tap distance by its context](#latch-up-the-tap-distance-by-its-context)).

05. **Guidelines with figures follow the separate sign-off decision in
    verification.md.** The current rule for on-by-default findings, declines and
    the Guidelines part is there. This earlier decision established that
    reporting them alone was insufficient
    ([Guidelines with a figure](#guidelines-with-a-figure)).

06. **GF180MCU's LU.9 and LU.10 are checked in their static form**: every n-well
    on a supply port's net and the substrate on a ground port's, with
    source-tied wells listed. *Rejected:* leaving them unchecked, as guidelines
    in words ([Well bias](#well-bias)).

07. **A transient's excursions are held to the figures that hold DC, with
    excursions listed and why**:

    - GF180MCU's to its DC maximum, the only figure that the manual gives;
    - SKY130's to its models' validity ranges, as decision 3 holds its DC
      states, since a result outside them is outside what the spec can claim in
      a transient too.

    The probe found five switching targets on each PDK that list theirs:

    - gf180mcuD's at 3.63 V only;
    - sky130A's at 1.95 V too, the double tail and the StrongARM at 1.8 V, and
      four of them for the PMOS's forward bias at every supply.

    The entries are many with today's benches, 54 on gf180mcuD and 93 on
    sky130A, by the probe, which took them to come mostly from their ideal
    edges. So step 7 gives the benches realistic edges first, and brings the
    count that remains to the user before listing; 7a found that a gate's edge
    adds the gates' items, which the ideal edges held at the rails, and lowers
    the outputs' (step 7).

    An excursion is listed by the node that puts items over their figures, as
    the user decided on 2026-10-30, having seen 7b's listing of an entry per
    device and quantity: its 189 entries were too much data for saying that a
    block falls short, where 17 nodes on each PDK put them there. A node's entry
    covers the items that it puts there, or that it and its mirror image put as
    far, with a bound for each cause, a forward bias or an overshoot, as they
    are different hazards with different margins; an item that no node puts
    there is listed by its item (step 7c).

    *Rejected:*

    - an entry per device and quantity, as 7b listed them (189 entries for 17
      nodes on each PDK);
    - one bound per node, whatever its items' causes (an overshoot at 1.15 of
      its figure hidden under a forward bias at 3.28 of its);
    - reporting them as unchecked: on GF180MCU, since the manual allows them at
      a duty cycle that it doesn't quantify; on SKY130, since a result outside
      the models' ranges means nothing, at a time point as at DC
      ([Safe operating voltages](#safe-operating-voltages));
    - on SKY130, holding a transient to the gate's and the drain's figures
      alone, and a junction's forward bias at DC alone, since a model's range
      bounds what it can claim at every time point.

08. **A sweep has two sign-off columns, as there are two tests**: `signoff` for
    the checks that read the cell and the circuit, and `volts` for those that
    read simulations, each counting a variant's shortfalls with those that the
    block lists. A `schematic_only` sweep, which draws no layout, runs what
    needs none: `volts` all but the high-voltage wells, which read the drawn
    marker, and `signoff` the well bias. Step 9 measured what this costs a
    `schematic_only` sweep, which runs no `em` and so simulates the pool for
    `volts`: for the inverter, from 0.3 to about 1.3 s a variant on gf180mcuD
    and from 2.3 s to between 7 and 9.5 s on sky130A, by the machine's load,
    which the user approved with commit 8172e1ee7 (2026-10-31), though it could
    be revisited; a sweep with a layout simulates nothing more for it than `em`
    does. *Rejected:* one column for both, a verdict a variant, which doesn't
    say whether a shortfall is drawn or simulated; leaving the cell's checks out
    of a sweep, which would save a variant seconds
    ([What a block author meets](#what-a-block-author-meets)).

09. **The sign-off table tells a reader who doesn't know Ledare's checks what
    was checked**: a line per check that ran, with independently rated voltage
    rows by quantity under the same check key, as
    [the sign-off table decision](../../internal/decisions/verification.md#the-sign-off-table)
    specifies, in words, rather than every rule ("Magic's full DRC deck: no
    violations"), with detail only where there is more to say than that it
    passed, and a line for each hazard that nothing checked, with the reason
    (but what the PDK can't support in the block, as the user changed it on
    2026-10-31, below). *Rejected:* listing every rule that each deck checks,
    which that reader can't weigh either
    ([The sign-off table](#the-sign-off-table)). Decided by the user on
    reviewing 2e (commit e33974ea7), 2026-10-30:

    - **Each line is rated in its first column**, "DRC: OK", "DRC: Not OK",
      "Drops: Unchecked" or "Matching: Unsupported": OK where the check
      identified no issue; Not OK where it identified one, also one that the
      block's BUILD.bazel accepts (the result still says what it accepts and
      why) and one that leaves the block unfinished; Unchecked where the block
      leaves the line unchecked, as it could change (its BUILD.bazel's
      `unchecked`, a block without a spec or a layout); Unsupported where Ledare
      can't check it yet in what the block has (what it has no rules for yet: a
      matched group of capacitors, resistors or instances, a group whose members
      are in parallel, a hazard that its descriptor of the PDK doesn't answer).
      A line that the PDK doesn't support checking in what the block has (a
      hazard that the PDK answers unchecked, what no source gives a figure for)
      isn't listed, and what is the chip's has no line. Neither is Not OK. A
      line checked in part, as the voltages with |V_GB| unchecked, is rated on
      what was checked. Each PDK's heading counts the block's three ratings in
      the user's order, OK, Unchecked, Not OK, then the Unsupported lines after
      a semicolon, each only where a line is of it, "gf180mcuD: 11 OK, 1
      Unchecked, 2 Not OK", "sky130A: 12 OK; 3 Unsupported". Changed on
      2026-10-30, after 2e's tables: one Unchecked had said both that a block
      opted out of a check and that the PDK or Ledare doesn't check it, and the
      user asked to part them and count what isn't about the block after the
      rest: "it would be useful to be able to see OK/Unchecked/Not OK for things
      that are about the block, and then finally count things that aren't about
      the block". The word "Unsupported", the chip's line counted under it and
      the lines of a device that the block chose (the voltage divider's
      gf180mcuD poly resistor, the cdac's capacitor groups) were proposed with
      Commit d9997a1c4, and the user approved it with them. On commit d9997a1c4
      the user also asked that a count of 0 not be listed: "I would prefer if
      the ones with a count of zero would not be listed", where every heading
      had listed all three. Changed by the user on 2026-10-31 (commit
      78b1e0862): what the PDK doesn't support, which commit d9997a1c4 listed as
      Unsupported and counted after a semicolon, "gf180mcuD: 13 OK, 1 Not OK; 8
      Unsupported", is neither listed nor counted, as more sign-off checks, some
      of them PDK-specific, were added: "When I read the signoff checks document
      for a GF180MCU block, there is very little value in seeing that a check
      was not done because it can't be done because the PDK doesn't support it";
      and Ledare's gaps stay listed, Unsupported, and are kept in
      layout_coverage.md and framework_feedback.md too: "maybe it would be
      useful to list Ledare functionality gaps in the signoff docs too. That
      could be something that a block author wants to know about. Showing them
      as unsupported could be helpful". No line of the chip's, and the
      Unsupported lines counted after a semicolon, were proposed with commit
      78b1e0862, for the user to confirm (decisions/verification.md, "A line of
      the sign-off table is rated OK, Not OK, Unchecked or Unsupported, ...").
    - **The result comes before what checked it**, "Check | Result | What
      checked it", as it matters more.
    - **A package with more than one table puts each in `signoff/`**, by the
      optional `signoff_table` of `ledare_block` and `ledare_variant`, as
      `qualification_table` names a qualification table's path; one table stays
      `<name>_signoff.md` beside the BUILD.bazel.

10. **A block may list a DRC violation, which marks it unfinished**, or one of a
    hazard that a deck answers: its tests stay green and its other checks keep
    running, so that it can be worked on in main, but nothing uses it until it
    passes, as with a listed `postlayout` shortfall. The entry's `why` says
    whose the violation is: with the rows and the pictures, a gap in Ledare's
    rules, which framework_feedback.md records; with the lower-level APIs, the
    author's geometry can be the cause, as authored routing is "not a complete
    DRC engine" (lowering.md), and an antenna is the wiring's. LVS takes no
    entries: a mismatch is Ledare's error whatever drew the layout, which
    `finish` or a check before LVS should catch (verification.md, "A generated
    layout that fails LVS fails the build"). *Rejected:* no entries for DRC, as
    a framework bug (a block whose own geometry breaks a rule couldn't be worked
    on in main); entries for LVS (its post-layout results would be of a circuit
    that doesn't exist) ([Exceptions and opt-outs](#exceptions-and-opt-outs)).

11. **sky130A holds a body junction's reverse bias to its models' range**:
    |V_SB| and |V_DB| at most 1.95 V, as V_BS's range, +0.3 to −1.95 V, says. It
    sits beside V_GS's, V_GD's, V_DS's and the forward bias's figures. |V_GB|
    stays unchecked, as SkyWater's ranges give none. GF180MCU, which gives no
    figure for a junction, answers the reverse bias unchecked with that reason.

    - At DC, the probe found the resistor-load preamplifier's M1 and M2 across
      the whole supply from drain to body: 1.98 V at today's 1.1 of it, and 1.95
      V, within, once their use comes down to 1.083 of nominal (decision 3).
    - In transients, the StrongARM's reach 2.05 V at 1.8 V.

    *Rejected:* leaving reverse bias out as bounded by the supplies at DC (part
    1), since transients exceed it, and the range states it
    ([Safe operating voltages](#safe-operating-voltages)).

12. **A listed shortfall of the tap distance marks the block unfinished, as
    DRC's does**, decided on step 5a (commit 30a628178): GF180MCU's LU.3 and
    LU.4 are rules, not guidelines, which its deck doesn't code and a foundry
    rejects all the same, so a block that lists one is a block that a foundry
    would refuse, whichever check found it. *Rejected:* a trade-off that a
    finished block accepts, as the proposal listed it with the checks of
    Ledare's own ([Exceptions and opt-outs](#exceptions-and-opt-outs)).

13. **Where one picture draws a block on both PDKs, its tap rows go on both;
    where each PDK has a picture of its own, a tap row goes only on the PDK that
    needs it; and where a block needs a second picture for a tap row, a
    parameter chooses it on that PDK alone**, decided on 5b-1 (commit 5f5f96911)
    and 5b-2 (commit 3b891e2f4), and the last on 2026-10-30, on 5b-5 (commit
    4f51b3de7), where inverter_x3 alone needs the inverter's well tap between
    its rows, and on sky130A alone: the second picture is there either way, and
    on sky130A alone it saves gf180mcuD 8.9 % of inverter_x3's and the buffer's
    area. The parameter is stated rather than taken from the descriptor's tap
    distance, which the layout would have to ask the rows before placing them.
    The first was kept the same day for the power switch (5b-4, commit
    45c93f246), every size of which needs its tap rows on sky130A, so that a
    second picture would be there only to save gf180mcuD's area, 10 % once
    commit 2b321a94c let the column that joins them stay narrow, and its 300 µm
    alternative at least width
    ([decisions/blocks.md](../../internal/decisions/blocks.md), "Where one
    picture draws a block on both PDKs, its tap rows go on both, ..."). The user
    kept the parameter on 2026-10-30, after 5c's 6 µm took away its other
    reason, that sky130A's descriptor gave 15 µm.

14. **GF180MCU's LU.7 is held per region, each n-well's taps' contacts against
    its own channels and the substrate's against the rest, and the Miller OTA
    gets a third well tap row in its gf180mcuD picture**, decided on 2026-10-30,
    on step 8b's probe: per region, M7's well fell short, 80 contacts against
    144 µm² of channel, 2.69 %, 0.90 of the 3 %, where over the whole cell every
    block passed. The tap between M7's rows gives it 4.03 %, at 3.5 % of the
    cell's area. *Rejected:* the whole cell, as LU.7's "Total" may read (a
    well's taps don't collect the substrate's current); listing the Miller OTA's
    shortfall.

15. **GF180MCU's CO.6iii, Vn.3iii and Vn.4iii, metal over contacts and vias by
    0.12 µm on every side "for minimum contact resistance variation", are held
    on matched devices only: the check holds the cuts of devices with a matching
    intent, and the rows draw 0.12 µm there**, decided on 2026-10-30, on step
    8b's probe, which found every gf180mcuD layout short, 12,422 of its 12,758
    contacts and most vias; with the descriptor's enclosures at 0.12 µm, 17 of
    the 25 layouts drew at 1.9 % to 16.8 % more area, and 8 needed a picture
    edit. Its own chain, 8c, after 8b, with its cost measured first. *Rejected:*
    every cut, drawn so by the descriptor (the area and the 8 pictures, for what
    the guideline says is resistance variation); every gf180mcuD target listing
    it (one reason for every block, which is Ledare's); `redundant_cuts`'
    message, as this proposal first filed it (another PDK's guideline of another
    quantity). On gf180mcuD a matched device's cuts are its contacts, under
    Metal1 straps, so 8c holds CO.6iii alone; the user left a strap's first via
    out of a matched device's cuts on 2026-10-31, a follow-up to measure first,
    and asked for it the same day ("do the first via rule because I think it's
    valuable to have all of GF180's guidelines encoded"): since commit
    5e67809eb, Vn.3iii and Vn.4iii hold every via1 on the Metal1 that joins a
    matched device's contacts, the broad reading, which the user chose over the
    narrow one, the via1s on the strap or head alone, on 2026-10-31.

16. **The voltage dividers are lengthened for SKY130's preferred 100 µA per µm:
    `unit_length` 5 → 19 µm (voltage_divider) and 14 µm
    (voltage_divider_units2_2), and their use's `max_area` raised to 80 µm²**,
    decided on 2026-10-30, on step 8b's probe: at 345 and 258 µA per µm they are
    3.5 and 2.6 times the guideline. The longer units draw 29 µA where they drew
    about 100, at 79.6 and 73.9 µm², where the use allowed 68.4. Step 8b-3.
    *Rejected:* listing them; wider strips (the parameter is the PDK's least
    width, and the area grows as its square).

17. **The resistor-load preamplifier is listed for SKY130's preferred 100 µA per
    µm, with the reason: twelve strips a load, which its picture can't draw,
    would by estimate take its bandwidth below its 732 MHz limit**, decided on
    2026-10-30, on step 8b's probe: its loads carry 386 µA per µm, 3.9 of the
    guideline; twelve strips of 23.18 µm a load keep their 2.19 kΩ at 96 µA per
    µm, but their schematic bandwidth is 786 MHz, where layout has taken the
    three strips' 980 to 779, so after layout about 625 MHz, an estimate, as no
    layout of them could be drawn to extract. Step 8b-3.

18. **G.MIM is a geometric intent of its own, `NoMimAbove`, which the moderate
    and precise presets include, and the matching test holds it as its rule, "no
    MIM above"**, decided on 2026-10-30, on commit 56136bbf9, where 8b-1 had
    brought the rule with the same metal's intent. The user accepted the cost:
    every module with a moderate or a precise group is renamed, as intents are
    part of a module's content, and every simulation of those blocks reruns.
    *Rejected:* the rule brought by the same metal (it renamed and reran
    nothing, but made one intent carry two rules, which a group couldn't ask for
    apart).

19. **Both PDKs answer the redundant cuts by the check, which holds every
    connection to two cuts, gf180mcuD's every contact and via from its design
    manual's 7.12 note 2 and 7.14 note 3, guidelines without a rule ID, as
    SKY130's x.18; the lowering makes room for the second cut on every via that
    it draws and the rows' gate heads hold two, by default; a block states the
    nets that keep single cuts, with a reason (`single_cuts`), which the check
    takes as its answer and the sign-off table names; direct drawing draws one
    cut unless its call asks for two; and `tap_row` fills every tap's strips
    with as many cuts as fit**, decided on 2026-10-30, on commit ff33bfa9e,
    which confirmed the six sky130A layouts that the strips move, as "a second
    cut fits", and on 2026-10-31, after the stricter reading's measurement (the
    probe on t3/redundant-strict, 2,523 single cuts in the layouts' own cells on
    main, almost all at routing vias with no room), as two cuts by default, the
    user's words: "'trying to avoid single contacts' is likely to not actually
    happen if the framework happily lets you do a single via with no complaint
    anywhere. The framework can still allow single vias for space constrained
    blocks, if you use an opt-out and a suitable technique/routing annotation",
    and of direct drawing, "my expectation would be that you do it because you
    want full control. The API should make it easy to draw two cuts".
    *Rejected:* gf180mcuD unchecked, as the proposal first had it (its notes ask
    what x.18 asks); "a second cut fits", as from commit ff33bfa9e to commit
    5e67809eb (single vias wherever the routing left no room, with no
    complaint); "fits" redefined, the pads grown into free space, nothing moved
    (the same, wherever the neighbours leave none); direct drawing doubled by
    default (above); more cuts only where the stack put one (it moved three
    layouts, not six, but left long strips with fewer cuts than fit).

20. **GF180MCU's MP.9 is the matching test's "non-minimum size", a geometric
    intent of its own, `NonMinimumSize`, which the moderate and precise presets
    include; held on gf180mcuD at twice each class's least L and W, the multiple
    in its sign-off file, sky130A answering it unchecked, as SkyWater publishes
    no matched-pair size guideline; the Miller OTA's and the folded cascode's
    short groups lengthened to 0.56 µm, and the StrongARM's, the double tail's,
    the preamplifier's and the fast OTA's listed**, decided on 2026-10-30, on
    8b-2's probe of the matched groups: 24 short on gf180mcuD, all on L, 15 from
    moderate up, the lengthened blocks those whose schematic sweeps at 0.56 µm
    met their specs (step 8's text gives what the others failed). The DAC
    comparator, which places the StrongARM, lists nothing: its groups fall short
    in the StrongARM's own cell, which the StrongARM's test reports. The folded
    cascode lists its tail group's same metal at 0.56 µm, decided the same day,
    after its picture's edits and its tail's row reordered couldn't hold it
    (decisions/blocks.md). The intent renames every module with such a group,
    whose simulations rerun, as decision 18's did, a cost that the user
    accepted. *Rejected:* every group, minimal too (24 groups, the bias mirrors'
    and the current DAC's switches' among them, whose mismatch is a small part
    of their block's error, which minimal leaves them to); a rule within "unit
    devices" (one intent carrying two rules, which a group couldn't ask for
    apart); every PDK, twice sky130A's least too (a figure that SkyWater doesn't
    publish); listing every short group (two blocks lengthen with their specs
    met, the Miller OTA at 1.3 % more area and the folded cascode at none), or
    deciding each block apart (the probe's sweeps measured every one at once).
