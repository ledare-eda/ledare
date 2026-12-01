<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: an electromigration check

Status: decided by the user ([Decisions](#decisions)) and built: steps 1 (commit
f06fa416f), 2 (commit 2af4ac56d), 3 (commit c490339bd), 4 (commit 2d09b412b), 5
(commit c91ee027e), 6 (commit 81ad717a1), 8 (commit 29c77bf7b), 9 (commit
8bf00a53c) and 10 (commit a80b076b3), their decisions recorded in decisions.md,
decisions/specs.md, decisions/verification.md, decisions/pdks_and_tools.md,
decisions/netlists_and_simulation.md and decisions/routing.md, and step 7 for
each block that listed shortfalls, the voltage divider (commit 7cd391373), the
Miller OTA (commit b542cbaf7, on commit c6f0367c9's widths per layer) and the
resistor-load preamplifier (commit cc95d4e15), recorded in decisions/blocks.md.
Two follow-ups that building it found, crediting a child with a shortfall that
its own test finds and checking differential blocks in their steered states, are
in [framework_feedback.md](../framework_feedback.md); what it leaves for a block
that needs it, such as the current that charges a net's wiring capacitance
([Steps](#steps)), stays in its text. A probe in `scratch/` built the network
that it proposes and measured what the check would find, and steps 2 to 6's and
8's checks measured it again
([What it would find today](#what-it-would-find-today)). The use's requirement,
then named `ledare.Electromigration`, as it is here, has since been renamed
`ledare.Lifetime`, and the blocks' fields of it `lifetime`;
`ledare.Electromigration` now names the PDK's electromigration hazard
([signoff.md](signoff.md), decision 2, commit 6221dc3e5). The opt-out and the
listed shortfalls, `no_electromigration_check` and `known_overcurrents` as they
are here, have since become the `electromigration` key of `unchecked` and of
`known_violations`, in which a block lists for every check
(`unchecked = {"electromigration": "why"}`; an entry
`"vdd: m3": {"at_most": 2.8, "why": "..."}`), as decisions 2 and 6 say
([signoff.md](signoff.md), decision 1, commit 5e1222aae).

## Summary

Until step 2, nothing checked the current in a block's wires and vias against
the foundry's limits, so a width stated with `width(nets, nm)` had nothing that
rewarded it
([concepts.md](../../concepts.md#where-layout-is-going-techniques-stated-not-drawn)):
a search that narrowed a supply to save area met no check, and the folded
cascode's supplies were as wide as its parameter file's arithmetic said, which
nothing verified. Steps 2 to 6 and 8 check it on GF180MCU and SKY130, at every
MOSFET corner with every corner of the resistors and capacitors, and each supply
that the use states, at a block's DC states and over its activities, the
comparators', the inverter's and its variant's, and a block of blocks with its
children's cells, flat, the buffer's. This proposal adds:

- **Hooks that a spec declares, first**: a spec states facts about the circuit
  and answers two questions, `@operating_point` on any method that builds a DC
  state of the block, one of them typical, or `no_operating_point="why"` in its
  class statement, and from step 5 `@activity` or `no_activity="why"`; a spec
  that leaves either unanswered fails when its class is defined.
  `Spec.operating_point`, the one method that blocks override today, goes, and
  with it the silent default that a misnamed override falls back to.
- **An opt-out named for the check**: a target whose spec refuses both hooks
  lists `no_electromigration_check = "why"` in its BUILD.bazel, and no other
  target may.
- **The temperature and the supplies as requirements of each use**: the junction
  temperature at which its chip runs for its lifetime and the supplies that it
  runs at, in a `ledare.Electromigration` field of the block's requirements,
  which the check finds by its type and fails without. The check chooses only
  the corners: every one that the PDK's models define.
- **Limits in each PDK descriptor**, as the sources tabulate them: the average
  current per µm of drawn width of each metal and per cut of each contact and
  via, a column per temperature. A temperature that no column covers fails,
  never extrapolated. GF180MCU's come from its design manual (14.2), SKY130's
  from its standard cells' tech LEF, at 90 °C only.
- **Each wire's current** in every DC state that the spec declares, at the use's
  temperature and supplies and every MOSFET corner with every corner of the
  resistors and capacitors (from step 8), split over each net's drawn metal by a
  resistor network that Ledare builds from the cell's own shapes, at the
  descriptor's typical, high and low resistances; the current leaves at each pin
  alone, at either end or its middle, and at every pin joined.
- **A test per block and PDK**, `:<block>_<pdk>_electromigration`, beside the
  symmetry and matching tests, which fails on a shortfall that the block doesn't
  list in `known_overcurrents`, by PDK, net and layer, with the worst ratio it
  accepts and why.
- **Then switching blocks** (built in step 5), from a declared activity and a
  transient, each wire's averages and RMS over the activity's period held as
  each PDK's source holds a current that reverses; and blocks of blocks (built
  in step 6), measured flat, whose children's uses may state no cooler
  temperature than their parent's.
- **Then the resistors' corners, and the cost cut**: a dimension of conditions
  for the resistors' and capacitors' corners, which the check simulates with
  every MOSFET corner (step 8, built); one session for a corner's supplies, and
  for any requests that differ only in their sources' values (step 9, built),
  and a sweep's DC currents simulated once for all its variants (step 10,
  built).
- **Then every shortfall fixed**: a block that lists one changes its layout
  until it passes, and one that Ledare can't fix stays listed, with what Ledare
  would need recorded in framework_feedback.md.

## Hooks that a spec declares

The symmetry test's drops read the block's DC currents from
`Spec.operating_point`, a method of the base class that returns `None` unless a
spec overrides it (decisions/specs.md, "A spec names its block's operating
point"), and this check would read them too. A spec that misnames the method
(`operating_points`, `op`) defines a method that nothing calls: the drops then
go unchecked, failing the symmetry test only where a matched group asks for them
(`mirror.needs_operating_point`), and electromigration would report the block as
unchecked and pass. Nothing about the name says that a check depends on it. Step
1 records the rule that fixes this, as an entry of decisions/specs.md that
replaces that one, with a few lines in decisions.md, as a change anywhere in
Ledare could go wrong without it:

> **The hooks that a check reads are declared, never found by overriding a
> method or by a name, and a spec that answers neither way is an error; a block
> opts out of a check by naming the check, with a reason, in its BUILD.bazel.**

A spec states facts about the circuit, and answers two questions: whether it has
DC states, `@operating_point` (one or more, one typical) or
`no_operating_point="why"`, and, from step 5, whether it switches, `@activity`
or `no_activity="why"`. A hook is declared with a decorator on its method, as
tests are with `@spec`, and its refusal with a keyword of the spec's class
statement:

```python
class CurrentDacSpec(
    Spec[CurrentDacParameters, CurrentDacRequirements],
    no_activity="steered DC: nothing in it switches between code updates",
):
    @operating_point(typical=True)
    def midcode(self, condition: Condition) -> Block:
        """Code 4, both outputs at the middle of the receiver's range."""
        return self._bench(condition).testbench(4, self._middle(condition))

    @operating_point()
    def full_scale_outp(self, condition: Condition) -> Block:
        """Code 7: every unit's current through outp."""
        return self._bench(condition).testbench(7, self._middle(condition))

    # And code 0, every unit's current through outn, alike.


class StrongArmSpec(
    Spec[StrongArmParameters, StrongArmRequirements],
    no_operating_point=(
        "a clocked comparator: no DC state carries its current, which comes "
        "from its activity"
    ),
):
    ...  # From step 5, an @activity method: a period of its use's clock.
```

- The framework finds the methods by the decorator, whatever their names; a
  misspelt decorator fails at import, and ty checks a method's signature,
  `(self, condition: Condition) -> Block`, through the decorator's type.
- A refusal is a keyword of the class statement, which `Spec.__init_subclass__`
  takes as an argument, so that a misspelt one fails at import too and ty checks
  its name and type. It isn't a class decorator: Python applies a class's
  decorators after it calls `__init_subclass__`, which then can't see them
  without frame inspection.
- `Spec.__init_subclass__` fails for a spec that leaves either question
  unanswered, saying what to add; for one that both declares and refuses a hook;
  for one that doesn't mark exactly one state typical, a lone state too, as
  nothing else says where the symmetry test takes the drops; and for a hook
  declared on a base of the spec, as a spec's hooks are its own. Until step 5
  only the first question was asked.
- A spec derives from `Spec` directly, never from another spec, which
  `__init_subclass__` refuses (decisions/specs.md, "A spec derives from `Spec`
  directly, never from another spec"), so no hook is inherited and none needs a
  rule for what a subclass inherits, overrides or contradicts.
- The symmetry test's drops use the typical state, held against the random
  spread at it; electromigration takes, wire by wire, the worst of them all, as
  wear follows the largest current that a block sustains, not the typical: the
  current DAC's `outp` carries 4 LSBs at code 4 and 7 at full scale, 20 and 35
  µA, its worst `m3` 0.11 and 0.19 of its limit on gf180mcuD.
- A refusal is a fact of the circuit, not an excusal. Refusing an operating
  point leaves the drops nothing to read, which the symmetry test fails on, for
  groups that ask for them, unless `known_mismatches` lists them, as today;
  refusing both hooks leaves electromigration nothing to read, which its test
  fails on unless the target opts out (below). Both refusals stay, so that the
  author of a block that is biased and also switches hard, as a charge pump is,
  can't skip the activity question.
- `@activity` and `no_activity="why"` (step 5) are the same scheme for the
  period of activity that a switching block's currents come from, a decorator on
  the method and a keyword of the class statement, as `no_operating_point` is;
  `activity` is never a method of `Spec`.

Step 1 removes `Spec.operating_point` from the base class, so that nothing is
left to override, and its readers read the declared states: the symmetry test's
(`calibration.py`, `check.py`, `operating_point.measure`) and the children
test's (`children.benches`, which checks the blocks that a testbench places).
The ten specs that override it today (the current mirror's, the mirror bank's,
the OTA's and the low-offset OTA's, the Miller OTA's, the folded cascode's, the
preamplifier's and the resistor-load preamplifier's, the current DAC's and the
power switch's) take `@operating_point`, and the current DAC adds full scale
both ways, codes 0 and 7. Of the other seven, the voltage divider declares its
DC bench, through whose resistors current flows, and six refuse. As far as their
specs, benches and BUILD files on main show, today's blocks answer so:

| Specs | DC states | Activity (step 5) | `no_electromigration_check` |
| -- | -- | -- | -- |
| The ten above, voltage divider | `@operating_point` | `no_activity=`, each with its reason: biased at DC | none |
| StrongARM, double tail | `no_operating_point=`: a clocked comparator, no DC state carries its current | `@activity`: a period of its use's clock | in steps 2 to 4: "unchecked until step 5 declares its activity" |
| Inverter, buffer | `no_operating_point=`: CMOS logic, no current at rest but leakage | `@activity`: a rate in its requirements | the same, in steps 2 to 4 |
| CDAC | `no_operating_point=`: capacitors only, no DC current | `no_activity=`: its plates switch when its parent drives them | "capacitors only; the DAC comparator, its only parent, has no spec yet, so its switching current is unchecked" |
| RC low-pass | `no_operating_point=`: a resistor into an unloaded capacitor, no DC current | `no_activity=`: its current is its driver's signal | "no DC current, and no block places it, so its charging current is unchecked" |

Step 5 removes the comparators' and the logic blocks' entries, which their
`@activity` makes stale. Ledare's own specs, in its fixtures and tests, declare
or refuse too (the three tests that overrode `operating_point`, in
ledare/layout's `calibration_test.py`, `check_test.py` and
`operating_point_test.py`, declare), and so do the examples in concepts.md,
simulations.md and writing_a_block.md; from step 2, a fixture with a layout
whose spec refuses, as `known_failure_test`'s `mismatched`, lists the opt-out.

*Rejected:* the hook refusals in the block's BUILD file, in `ledare_block` (they
describe the circuit, which is the spec's; this doesn't hold for the check's
opt-out, a fact of the use, below); keeping the method with a check that some
spec overrides it (a misnamed override is still a new method); a default refusal
(the omission that the rule is for); inferring that a block switches from its
ports with the `CLOCK` role (a charge pump's `UP` and `DN`, and the inverter's
input, are signal ports, so it would miss the case that the activity question is
for).

### The opt-out

A target opts out of the check by naming it, with a reason, in its BUILD.bazel:
`no_electromigration_check = "why"`, an attribute of `ledare_block` and
`ledare_variant`. The double tail is the precedent: its spec refuses DC states,
a fact of the circuit, and its BUILD.bazel lists the drops that it leaves
unchecked in `known_mismatches` (`_CLOCKED`), the excusal.

- **A plain string, not keyed by PDK.** Whether the check has anything to read
  depends only on the spec's declarations, which are the same on every PDK. The
  `known_*` lists are keyed by PDK because they record a layout's shortfalls,
  and each PDK has its own layout; this entry records none.
- **The target's, not the spec's**, because excusing the check is a fact of the
  use: a capacitor array's wires carry what its parent drives, so whether
  anything checks them depends on where it is placed.
- **Strict both ways, without simulating.** The electromigration test fails if
  the spec refuses both hooks (until step 5, its operating point) and the target
  doesn't list the entry, and if the target lists it while the spec declares a
  hook, so that it can't go stale, as `known_mismatches` fails on a listed rule
  that no longer falls short. With the entry, the test reports "unchecked:
  <reason>". Refusing both hooks doesn't turn the check off by itself: nothing
  there says that it does.

*Rejected:* the two refusals alone as the opt-out (nothing at the refusal says
that the check is off); the opt-out alone, without the refusals (a spec that
declares an operating point but no activity would be checked at DC only, and
nothing would say that its block doesn't switch: a charge pump); an opt-out
keyed by PDK (it could only repeat one string, or disagree with itself); the
opt-out in the spec, a keyword `no_electromigration_check` of its class
statement (the spec can't tell one use from another).

## The temperature and the supplies

Electromigration is a lifetime at a junction temperature: GF180MCU's manual
gives each temperature's limit for the same lifetime (T0.1 > 100,000 hours).
Where a chip runs for its lifetime, and at what supply, are properties of its
use, which two uses of one block may state differently, and which neither the
framework nor the PDK should decide quietly. So both are requirements:

- **A shared message**, beside `NoRequirements` in ledare/parameters.proto, a
  field of each block's requirements message, which the check finds by its type
  (below), as the hooks are found by their declarations, not by a name.

  ```proto
  message Electromigration {
    // The junction temperature at which the use's chip runs for its
    // lifetime.
    Temperature temperature = 1;
    // The supplies that it runs at, as fractions of the nominal supply
    // of the spec's device class, as `supplies()` takes them.
    repeated double supply_scales = 2;
  }
  ```

- **Each use states both**, each with a comment that gives its source, as the
  requirements files' values do; a family of blocks shares them through a `.bzl`
  constant, as `SAR_ADC` shares the comparator's clock
  (proposals/done/block_instances.md, "A use's requirements are data").

- **The check fails if a use leaves either out**, naming the target, the process
  and the field. A use whose target lists `no_electromigration_check` states
  neither; every other use must.

- **The currents are simulated at the temperature and at each supply, at every
  corner that the PDK's models define**: the MOSFET corners, `corners()`, each
  with every corner of the resistors and capacitors, `passive_corners()` (from
  step 8; decisions/pdks_and_tools.md, "Corners vary MOSFETs only; ..."), which
  return `ALL_CORNERS` and `ALL_PASSIVE_CORNERS` and don't read the descriptor,
  but which pdk_test.py pins equal to every descriptor's lists; and the limits
  are taken at the temperature
  ([At the use's temperature](#at-the-uses-temperature)). The corners are all
  that the check chooses: a use can't choose its die's corner, and their list is
  the PDK's.

- **The check finds the requirement by its type.** It looks among the top-level
  fields of the use's requirements message for those whose
  `message_type.full_name` is `ledare.Electromigration`, never at a field's
  name, as `_stated_fields` in ledare/layout/layout.py finds a parameters
  message's `ledare.EdgePin` fields; a field nested inside another message isn't
  found. Each other case is an error, never a skip, that names the target, the
  PDK and the field: two such fields; none, on a target that doesn't list
  `no_electromigration_check`; and one that the use's file doesn't set
  (`HasField`, so that a stated 0 °C stays apart from none stated).

- **Today's uses**: no product here states its lifetime or its supply. Step 2
  gave them, with comments that say so, 125 °C on gf180mcuD, the hottest
  temperature that any block's spec checks, at which the folded cascode's
  parameter file reckons its widths, and step 4 gave them 90 °C on sky130A, the
  only temperature that its source covers; and on both, supplies of 0.9, 1.0 and
  1.1, the tolerance of `pvt`, at which eight of the ten blocks' specs check
  that they work. The SAR ADC's blocks take them from `SAR_ADC`.

*Rejected:* a fixed field name (a misspelt one would turn the check off without
a word); an `electromigration` attribute of `ledare_block` and `ledare_variant`,
by PDK (it would split a use's requirements between two places, away from the
requirements files whose comments give each value's source); a fixed 125 °C, the
hottest temperature that any block's spec checks (every use would be held as if
its chip ran there for life, and none could state another); `pvt`'s 0.9 to 1.1,
applied by the check (a framework constant that no one names, deciding a
parameter this important quietly); the union of the supplies at which the
block's spec tests (each test chooses its own for what it measures, some the
nominal only, which describe no operating range); the temperature in
`@operating_point` (it would tie the temperature to the spec rather than to the
use); a temperature per PDK in its descriptor (it is the use's, not the
process's).

## The limits

### What the sources give

**GF180MCU.** The design manual's section 14.2, "Electro-migration"
(google/gf180mcu-pdk, `docs/physical_verification/design_manual/drm_14_2.rst`
and its tables `tables_clear/54_Electro-migration1_150.csv` and `…2_151.csv`),
sets the limits for "electro-migration life time of T0.1 > 100K Hours at 85 deg
C junction temperature", T0.1 being the time to 0.1 % cumulative failures. Table
14.3, "Maximum Line Current Density per Drawn Width", in mA per µm,
unidirectional / bi-directional:

|  | 85 °C | 110 °C | 125 °C |
| -- | -- | -- | -- |
| Metal 1 to Top Metal − 1 (gf180mcuD's `m1` to `m4`) | 2.09 / 3.14 | 1 / 1.5 | 0.67 / 1 |
| MetalTop 11 kÅ (gf180mcuD's `m5`) | 4.5 / 7 | 2.2 / 3 | 1.5 / 2.2 |

Table 14.4, "Maximum Contact/Via Current", mA per contact or via: the COMP
contact and Via1 to Via5 0.58 / 0.87, 0.28 / 0.42 and 0.18 / 0.28 at the same
temperatures; the POLY2 contact 0.43 / 0.65, 0.21 / 0.3 and 0.14 / 0.21.
"Unidirectional current is defined as the steady value of direct current or the
time average value of current always pulsed in the same direction"; a
bi-directional current is "averaged over one direction with the higher peak
current", the other neglected. Both are averages: the manual gives no RMS and no
peak limit, and no correction of the drawn width. Section 14.2.2 gives a
formula, I = I0 [e^(Ea/k (1/T − 1/T0))]^(1/n), with I0 at T0 = 110 °C and an
"assumed" Ea = 0.7 eV and n = 2, "at any other temperatures below 110 deg C". It
gives thin metal's columns (1.0 mA per µm at 110 °C gives 2.10 at 85 °C and,
beyond its range, 0.671 at 125 °C), but not the others: a via's 0.28 at 110 °C
gives 0.188 at 125 °C against the table's 0.18, the POLY2 contact's
bi-directional 0.3 gives 0.201 against 0.21 and MetalTop's 3 gives 2.01 against
2.2, and within its range MetalTop's 85 °C column comes to 4.61 / 6.29 against
4.5 / 7. So the tables, not the formula, are the source.

**SKY130.** SkyWater publishes no electromigration rules. Its rule documentation
has one line on it, periphery rule x.4, "Electrical DR cover layout guidelines
for electromigration", flagged NC, a guideline that DRC doesn't check, with no
value (google/skywater-pdk, `docs/rules/periphery/p018-x_dotdash.csv`), and the
pinned PDK's Magic, KLayout, netgen and LibreLane files have none. Two sets of
figures exist:

| mA per µm, or per cut | `met1`, `met2` | `met3`, `met4` | `met5` | `mcon` | `via` | `via2`, `via3` | `via4` | `li1` | `licon` |
| -- | -- | -- | -- | -- | -- | -- | -- | -- | -- |
| Standard cells' tech LEF, Tj = 90 °C | 2.8 | 6.8 | 10.17 | 0.36 | 0.29 | 0.48 | 2.49 | none | none |
| Tim Edwards' estimates, no temperature | 0.65 | 1.5 | 2.3 | none | none | none | none | (unknown) | none |

The LEF figures are `DCCURRENTDENSITY AVERAGE`, commented "Iavg_max at Tj =
90oC", in `sky130_fd_sc_hd__nom.tlef`
(fossi-foundation/skywater-pdk-libs-sky130_fd_sc_hd, commit `9cb2d7cb`, which
the pinned PDK's `sky130A/.config/nodeinfo.json` names), the same in every
corner's file of every library (hd, hdll, hs, ms, ls, lp, hvl), with
`ACCURRENTDENSITY RMS` for the metals (6.1, 14.9, 22.34). They first appear in
Google's commit "Adding complete technology LEF file" (2020), which doesn't say
where they come from. Their cuts' unit is in conflict: the LEF format gives a
cut layer's `DCCURRENTDENSITY` in mA per µm² of cut area (LEF/DEF 5.7 Language
Reference, "Layer (Cut)"), and only the file's comments say "mA per via". Read
by the format, `mcon`'s 0.36 is 0.010 mA a 0.17 µm cut and `via`'s 0.29 is
0.0065 mA a 0.15 µm one: a sixtieth of the 0.39 mA that a least-width `met1` may
carry by the same file, and less than the 0.018 mA that each `via1` of the power
switch's `vvdd` carries from its drains. The per-via reading rests on the
comments, on that mismatch, and on GF180MCU's standard cells, whose tech LEF
writes its vias' `DCCURRENTDENSITY AVERAGE 0.18`, the manual's figure per via at
125 °C, not per µm²
(fossi-foundation/globalfoundries-pdk-libs-gf180mcu_fd_sc_mcu7t5v0, commit
`0ef8889a`, which the pinned gf180mcuD's nodeinfo.json names,
`tech/gf180mcu_5LM_1TM_11K_7t_tech.lef`). Edwards' figures are the open_pdks
maintainer's, labelled "Electromigration rules (estimated)" in his spreadsheet
of SKY130's layers. The LEF's are 4.3 times Edwards' for `met1` and `met2`, 4.5
for `met3` and `met4` and 4.4 for `met5`, the LEF's at 90 °C, Edwards' at none.
Per µm² of cross-section, `met1`'s 2.8 mA per µm in 0.35 µm is 2.5 times
GF180MCU's thin metal at the same 90 °C (1.79 mA per µm in 0.55 µm, by 14.2.2,
within its range).

### The quantities

- **Average current per µm of drawn width, for each metal; per cut, for each
  contact and via**, as both sources give them; the width is the wire's at the
  point. The cuts of a compact array share its current equally, as they are
  drawn alike, and a network of wires can't say how a pad crowds it.
- **Unidirectional** for a DC state. A switching block's wire whose current
  reverses (an output charged and discharged) is held, as GF180's manual says,
  to the bi-directional limit by the average over the direction with the higher
  peak; one whose current is pulsed always one way, to the unidirectional limit
  by its time average. On SKY130, whose LEF gives no bidirectional figure, each
  direction's average is held to the unidirectional figure, the conservative
  bound where there is no reversing figure (decision 18).
- **RMS** only where a source gives it, SKY130's LEF for its metals, and only
  for switching blocks (step 5). Neither source has a peak limit.
- **Thick and thin metal by layer**: the descriptor gives each layer its own
  figure (gf180mcuD's `m5` is MetalTop 11 kÅ, 2.2 times its other metals), and
  the POLY2 contact its own, as a contact on `poly`.
- **Layers that no source limits**: GF180MCU's `diff`, `tap`, `poly` and `capm`,
  and SKY130's those, `li` and its contacts. The network makes diffusion, taps
  and poly nodes, not wires (below), so the check reports the others' worst
  values as unchecked (decision 8). `capm_via` is drawn on the GDS layer of the
  via above the plate (41/0, `via4`, on gf180mcuD; 70/44, `via3`, on sky130A),
  so the descriptor gives it an entry of its own with that via's figures, whose
  comment says so; then `DescriptorTest` needs no exception, and `current_limit`
  no mapping by GDS layer.

### At the use's temperature

The descriptor holds each source's columns as it tabulates them. At a stated
temperature, the check takes the column of the coolest tabulated temperature at
or above it, as every column falls with temperature, so that a limit for a
hotter junction holds at a cooler one; above the hottest it fails ("no source
covers sky130A at 125 °C"). GF180MCU's columns cover uses up to 125 °C. SKY130's
LEF has one, at 90 °C, which covers a use at 90 °C or cooler and no hotter one:
no source of SKY130's says how its figures fall with temperature. *Rejected:*
14.2.2 between columns below 110 °C, where the manual allows it (it would only
loosen the limit of a use stated between 85 and 110 °C, by a rule that the
manual's own MetalTop columns don't follow); interpolating between columns (the
manual gives no rule for it).

### SKY130's source

**Decided: the standard cells' tech LEF, read per cut, at its 90 °C only.**
Neither set is the foundry's. The LEF's is the only one with vias, and vias are
where today's layouts come nearest their limits on sky130A (the resistor-load
preamplifier's and the Miller OTA's worst wires are vias, below). The LEF format
gives a cut's figure per µm² of cut area; the per-cut reading rests on the
file's comments, on the per-µm² values being a sixtieth of what a least-width
`met1` may carry, and on GF180MCU's own standard cells' LEF, which writes its
manual's per-via figure the same way
([What the sources give](#what-the-sources-give)). The descriptor's comments
record all three, and that the figures' origin is undocumented. A use on sky130A
states 90 °C, with a comment that it is the only temperature that SKY130's
source covers, a cooler life than the 125 °C at which its spec checks that it
works; a hotter use fails ("no source covers sky130A at 125 °C"). *Rejected:* a
125 °C column derived with GF180's Ea and n, × 0.374 (another process's assumed
constants, beyond the range that its own manual gives them for, below 110 °C: an
extrapolation); Edwards' estimates (conservative, but with no vias, so that the
check would leave SKY130's cuts unchecked or borrow figures, and with no
temperature, so that every stated temperature would be covered or none); no
SKY130 limits until SkyWater publishes some (every SKY130 block unchecked). The
LEF's metals are 4.3 to 4.5 times Edwards'; the derived column's would have been
1.6 to 1.7 times.

### In the descriptor

A message of its own, `Pdk.electromigration`, beside `layout`, as no layout
generator reads it; it is `ElectromigrationRules`, as the requirement's message
is `ledare.Electromigration`:

```proto
message ElectromigrationRules {
  // The limits at each temperature that a source tabulates.
  repeated CurrentLimits columns = 1;
  // Metals and cuts of the check's network that no source limits, which
  // it reports as unchecked: SKY130's li, contact and capm, GF180MCU's
  // capm.
  repeated string unlimited = 2;
  // Resistances, which split a net's current where its metal has loops.
  repeated LayerResistance resistances = 3;
}

message CurrentLimits {
  Temperature temperature = 1;
  repeated CurrentLimit limits = 2;
}

message CurrentLimit {
  string layer = 1;  // a metal (per um of drawn width) or a cut layer
  string below = 2;  // for a contact: "poly" (GF180's POLY2), or any
  double unidirectional_ma = 3;
  double bidirectional_ma = 4;
  double rms_ma = 5;  // 0 where the source gives none
}

message LayerResistance {
  string layer = 1;
  string below = 2;    // for a contact: "diff", "tap" or "poly", or any
  string implant = 3;  // for a contact on diffusion or a tap: "nplus",
                       // "pplus", or either
  // Per square of a conductor, per cut of a cut layer: typical, and at
  // the extraction's high and low corners; where a source gives no
  // bound, the typical, with a comment that says so.
  double typical_ohms = 4;
  double high_ohms = 5;
  double low_ohms = 6;
}
```

Each value's comment names its source and table, as the layout rules' name their
rules. The resistances are those of the pinned PDKs' Magic tech files (extract
style `ngspice`, its default variant and `(hrhc)`/`(hrlc)` and
`(lrhc)`/`(lrlc)`). Typical, high and low: on gf180mcuD, `m1` to `m4` 0.090,
0.104 and 0.076 Ω per square, `m5` 0.040, 0.049 and 0.031, a via 4.5, 15 and 4.5
Ω, a contact 6.3 Ω on n-diffusion, 5.2 on p-diffusion and 8.0 on poly, 15 at the
high corner and their typical at the low; on sky130A, `li` 12.8, 17.0 and 10.5 Ω
per square, `m1` and `m2` 0.125, 0.145 and 0.105, `m3` and `m4` 0.047, 0.056 and
0.038, an `mcon` 9.3, 23 and 1.6 Ω, a `via1` 4.5, 15 and 2.0, a `via2` 3.41, 8.0
and 0.5, a contact 185 Ω on n-diffusion, 585 on p-diffusion and 152 on poly at
typical. GF180MCU's low variants give every contact and via 0 Ω, which reads as
no lower bound given, while their metals, 76 mΩ per square against 90, look like
a real corner; so gf180mcuD's descriptor states each cut's `low_ohms` as its
typical value, with a comment that says what the tech file gives, what it means,
and that the typical stands in for it. The check takes the worst of the three
sets with no special case, and a PDK whose files give a low corner states it.
`Tech` gains `current_limit(layer, temperature_c, below=...)` and
`resistance(layer, corner, below=..., implant=...)`. ledare/layout/tech_test.py
checks the descriptors as it checks their layout rules: `DescriptorTest`, that a
descriptor with any limits has, in every column, one for every metal and cut
that isn't `unlimited`, and that every descriptor has every resistance (so
sky130A, which had no limits until step 4, passed with its resistances, and
every block on it was reported as unchecked); `PdkTest.test_rules`, values
pinned from the sources (GF180MCU's 0.67 and 1.5 mA per µm and 0.18 and 0.14 mA
a cut at 125 °C, 1.0 and 0.28 at 110 °C). *Rejected:* the limits in
`LayoutRules` (they are no rule that the layout code draws by, and generating a
layout reads only those); one figure per limit with Ea and n, derated by the
check (the formula gives only thin metal's columns, and holds only below 110
°C); only the 125 °C column (a use's temperature chooses a column, and the
others cost nothing); the resistances read from Magic's tech file when the check
runs (the test would need the PDK's files, which the layout's checks don't, and
the format is Magic's).

## The currents

### At the terminals

**In each DC state.** `operating_point.device_currents`
(ledare/signoff/symmetry/operating_point.py) already gives the current into each
terminal of each of the block's devices in a testbench, for the symmetry test's
drops: it simulates it, then holds a copy of each device at its terminals'
voltages, as ngspice reports currents only of voltage sources and both PDKs wrap
their MOSFETs in subcircuits. The check runs it for every state that the spec
declares, at the use's temperature, every MOSFET corner with every passive
corner, and every supply, and takes, wire by wire, the worst. On the folded
cascode at 125 °C, the worst corner and supply exceed tt and the nominal supply
by up to 4 % (the tail's 256 to 265 µA and `vss`'s 554 to 557 µA, at ff and 1.1
of the supply). Each device's current is shared equally by its fingers, which
`fingers.fingers` (ledare/layout/fingers.py) finds in the drawn cell with their
source and drain; a resistor's by its two ends, whose heads the descriptor's
`ResistorLayout` names. A capacitor carries none at DC.

**Over a period of activity (step 5).** ngspice reports a MOSFET terminal's
whole current only through a voltage source: `.option savecurrents` saves a
BSIM4 device's `id`, its channel current without its charge currents (`BSIM4_CD`
in ngspice-47's src/spicelib/devices/bsim4/b4.c), and `is`, `ig` and `ib` only
for level-1 MOSFETs (`inp_savecurrents` in src/frontend/inp.c; manual, 11.1.1),
of a device that each PDK's subcircuit names its own way; `.probe I(...)`
reaches only devices at the top level (manual, 11.6.5). So the check simulates a
copy of the declared activity's testbench in which the block's devices are
placed at the top level, each terminal through a 0 V source, whose currents the
simulator saves as it saves every source of a testbench (`_saved` in
ledare/sim/simulator.py). specs.md rejects ammeters in series with the block's
devices for the operating point (ideal elements in a manufacturable module, and
only the testbench's sources' currents are saved); flattened into a testbench,
the devices are in neither. The activity is the heaviest that the use sustains:
a comparator clocked without pause at its use's clock. *Rejected:*
`savecurrents` (above); replaying each device's terminal voltages as
piecewise-linear sources, the operating point's way extended (the charge
currents, C dV/dt, would follow the interpolation between time points, and the
deck would grow with them).

### Over a net's drawn metal

Where a net's metal is a tree from its terminals to its pin, Kirchhoff's current
law alone decides each wire's current; where it has loops, the split depends on
the wires' and cuts' resistances. The probe counted the loops of each net's
metal (arrays of cuts between touching shapes of a layer, less those regions,
plus the net's pieces): the power switch's `vdd` and `vvdd` are trees on both
PDKs, but the folded cascode's `vdd`, `vss` and `tail` have 3 loops each, its
two straps either side of the axis joined by rails at several heights. So:

- **A tree, by KCL alone: rejected.** It decides the power switch, but not the
  folded cascode, whose supplies a parent may join at either strap or both.
- **A mesh with resistances: yes, at each of the descriptor's sets of them.**
  Where loops share a current, the resistances' ratios decide its split. Magic's
  tech files give each layer a typical resistance and the extraction's high and
  low corners', which move cuts against metal far more than metal against metal:
  SKY130's `via1` from 4.5 Ω to 15 and 2.0, GF180MCU's cuts from 4.5 Ω to 15
  (and to 0, no bound, for which the descriptor states the typical), their
  metals by 16 to 28 %. On the folded cascode they move `vdd`'s `via1` where a
  strap lands on the bottom rail from 0.165 mA a cut (0.92 of the limit) to
  0.138 at the high set and 0.161 at the low (0.77 and 0.89), and the `m1` rail
  there from 0.49 mA per µm to 0.38 and 0.47 (0.73, 0.56 and 0.70). So the check
  solves each mesh at all three sets and takes the worst, so that no verdict
  rests on resistances that the process varies; in a tree they agree.
- **Built from Ledare's drawn shapes: yes.** Every shape of a cell has its net,
  layer and rectangle (`Cell.flat`), so the network is the cell's own. As
  proposed, each metal rectangle was a chain of resistors along its longer side,
  as wide as its shorter side, with a node wherever a cut, a pin or a touching
  shape of its net and layer meets it; as built (step 2, decision 12), the union
  of a net's shapes on each layer is a finite-volume mesh on the metal's own
  edges, and a wire is held to its limit at its cross-sections, as rectangles
  taken whole make overlapping shapes parallel wires; each compact array of cuts
  (within the width of the widest conductor that it joins) one resistor, of its
  cut's resistance over its cuts, whose current they share, and each other cut,
  as a finger's row of contacts, its own; each contact on a diffusion a node of
  its own, where an equal share of the diffusion's fingers' current enters, so
  that the diffusion joins nothing. A sparse LU factorization of each net's
  network, as the symmetry test's (`mirror._grounded`), gives every resistor's
  current. It needs no PDK files and no extraction, and names a wire by its
  layer, width and place in the cell, as the layout code draws it. Against
  Magic's extracted networks, with the same currents: from the power switch's
  pins, the mean drop to its fingers agrees within 26 % (1.09 and 0.67 mV
  against Magic's 0.96 and 0.90 on `vdd` and `vvdd`, gf180mcuD; 1.80 and 1.54
  against 1.80 and 1.74, sky130A). With the current out at one finger's terminal
  instead, which needs no pin (Magic puts a net's node where its label is, which
  for the folded cascode's two pins the probe can't place), the other fingers'
  potentials correlate at 0.998 to 1.000, and spread as far within 2 % on the
  folded cascode's supplies, tail and signal nets and the power switch's `vvdd`
  (the folded cascode's `vdd`: 0.965 against 0.973 mV, standard deviation), and
  up to 13 % less on the power switch's `vdd` (0.343 against 0.396 mV on
  sky130A) and the folded cascode's bias nets, where Magic's network adds the
  diffusion's resistance between a finger and its contacts, which the shapes'
  leaves out. The diffusion is no wire that the check holds to a limit; it moves
  how a finger's current splits between its contacts. For any block, building
  its networks and giving its fingers their currents at 16 conditions takes
  under 2 s (1.5 s for the folded cascode's 5,458 shapes), and solving them at
  every condition and exit under 5 s a set of resistances.
- **Magic's `extresist`: rejected.** Its resistors are two nodes and a value
  (`resist` records, `ResPrintExtRes` in Magic's resis/ResPrint.c;
  `R495 vss.n62 vss 1.1195` in the netlist), without widths, and it merges
  resistors in series and in parallel and turns triangles into Ys as it builds
  each network (`ResDoneWithNode`, `ResSeriesCheck`, `ResParallelCheck`,
  `ResTriangleCheck` in resis/ResMerge.c; the power switch's `vdd` is 114
  resistors there), so a resistor is no one wire. Its experimental `geometry`
  mode, the only one that skips the merging, draws centerlines into a layout
  window (`ResCreateCenterlines` in resis/ResPrint.c), which Magic run with
  `-dnull`, as `eda.run_magic` runs it, hasn't; its `fasthenry` mode writes
  widths, of the merged resistors (`ResPrintFHRects`). Mapping its nodes back to
  shapes would rely on Magic's undocumented node names again (verification.md,
  "A net that wire resistance splits has a node with its name"). Another
  extractor would be another pinned tool with the same mapping to make, for
  shapes whose nets and widths Ledare has.

### Where the current leaves

A pin stands in for where a parent connects a net, as in the symmetry test's
drops. But a parent may join a pin anywhere along it (the folded cascode's pins
are straps over the cell's height) and needn't join every pin of a net (its
parameter file assumes one strap). So the check takes, as decided, the worst of
each pin alone, at either end of its shape and its middle, and of all pins
joined at their middles; a net without a pin draws what it is fed. On the folded
cascode's `vss` straps: 0.27 mA per µm at most with both joined at their
middles, 0.52 with one alone joined at its middle, 0.62 with one alone joined at
an end (0.41, 0.77 and 0.92 of the limit). *Rejected:* the pin's middle only (a
parent joining at an end puts the whole current through the strap); every pin
joined (the folded cascode's arithmetic doesn't assume it); a place stated by
the block (a child doesn't know its parent; decisions.md, "A child's layout
never depends on its parent").

## The check

**Its place.** A layout check, made from the drawn cell as the matching test is,
with simulation as the symmetry test's, beside them:
`:<block>_<pdk>_electromigration`, which `_layout_checks` in ledare/ledare.bzl
makes for every block with a layout. It reads the drawn cell and the circuit
that the layout action wrote (`LedareLayoutInfo.cells` and `.circuit`), rather
than drawing the layout again as the matching test does (363 s for the folded
cascode), and its DC states are a pool of simulations, cached actions keyed by
their requests, as `symmetry_simulations` is (ledare/spec/simulation.bzl). It
isn't a case of the spec: it doesn't change what a spec measures, and a block
that fails it isn't a known post-layout failure.

**What it reports.** An `ElectromigrationReport` (verification.proto): for each
net that carries current, its largest current; for each layer of its metal and
each cut layer, the worst current per µm or per cut, the limit at the use's
temperature and their ratio, the wire's width, where it is in the cell (µm), and
the state, condition, set of resistances and exit at which it is worst; every
wire over its limit, listed or not; and the layers without a limit, with their
worst values. The test prints the shortfalls, and a sweep counts them in a
column, `em`, as `match` counts the matching test's.

**What it costs.** A DC state at one condition is two ngspice sessions: 0.1 s on
gf180mcuD, and on sky130A about 13 s when this was written, most of it loading
the models, so 15 conditions cost about 3 minutes of CPU per state there, in
parallel and cached until the block's schematic or bench changes; since commit
69ae9a662 a sky130A session loads its corner's sections alone, in about 1 s
(steps 3, 4 and 8 measured what they cost, step 8 at five times the conditions).
The networks and their solutions: under 20 s a block at the three sets of
resistances (the folded cascode's, in the probe). A switching block's transient
costs one simulation per corner and supply of a few periods.

**Blocks that switch.** As the network is linear, each wire's current over the
activity's period is the terminals' waveforms weighted by one solution per
terminal, so each wire's average in each direction and its RMS cost one
factorization per net, exit and set of resistances. From their READMEs' energies
at their use's clock (the requirements' `clock_period`, 5 ns on gf180mcuD and 2
ns on sky130A), divided by 1.1 of the supply, at which the double tail's is
worst, the comparators' supplies carry on average a sixth to a half of the
folded cascode's current, enough to fail a least-width wire on sky130A against
Edwards' figures or the LEF's derived to 125 °C:

| Block | Energy per cycle (worst) | Average supply current at its use's rate |
| -- | -- | -- |
| StrongARM | 1.51 pJ gf180mcuD, 0.41 pJ sky130A | 83 µA, 104 µA |
| Double tail | 2.95 pJ at 3.63 V, 1.01 pJ at 1.98 V | 163 µA, 255 µA (in 0.14 µm of `m1`, 0.65 of the LEF at 90 °C, 1.7 times its column derived to 125 °C, 2.8 times Edwards') |
| Inverter, buffer | the buffer's 1.58 pJ gf180mcuD | their requirements state a load but no rate, which their activity needs |
| Power switch's `sleep` | 4.43 pJ gf180mcuD, 1.34 pC | 13 µA at a cycle per conversion (10 MS/s): it needs no activity |
| CDAC | none of its own: its parent drives its plates | 1.74 pF × 3.3 V a conversion at 10 MS/s, 57 µA over every plate |

**Exceptions.**
`known_overcurrents = {"gf180mcuD": {"vss": {"via1": {"at_most": 2.2, "why": "..."}}}}`
in `ledare_block`, by PDK, net and layer, with the worst ratio accepted: the
test fails on a wire over its limit that no entry lists, on a listed net and
layer whose worst wire exceeds `at_most`, on one that no longer falls short, and
on an entry that names no net or layer; it isn't tagged manual, so the block's
other nets stay checked. A second wire of a listed net and layer that falls
short passes within the bound, and the report names it with its place. A target
that lists `no_electromigration_check` is reported as unchecked, with its reason
([The opt-out](#the-opt-out)).

**Blocks of blocks.** The check takes the flat cell (`Cell.flat`) with its
instances' nets, and the parent's currents through its children's wires; whose
shortfall one in a child's shapes is follows the matching test's rule
(verification.md, "A placed block's groups are measured in the parent, ..."):
the child's, only where its own test finds it, by as much. Of the blocks with a
spec, only the buffer places other blocks (step 6). As built, every shortfall
that the parent's test finds is the parent's, in a child's cell too, which the
parent lists: its test has no figure of the child's own to compare with, and
excusing what the child's target lists up to its `at_most` would let a listed
wire grow unseen, which decision 6 rejects. The report names the instance that
holds a wire, and the child whose own target lists it too. Crediting the child
by as much waits for the check's report to be a build output, which a parent's
test could read (verification.md, "A block of blocks is measured flat, ...";
framework_feedback.md).

**A child's temperature, decided.** A child's use states a temperature
(`temperature.celsius`) at least its parent's, and the parent's children test
(`<name>_<pdk>_children`) fails otherwise, naming both targets and both
temperatures. A die has one temperature, so a child can't run cooler than the
block that places it, and every use of a block is a target whose suite qualifies
it at that use's requirements (decisions.md, "Every use of a block depends on a
declared target, ..."): a child target stated cooler would be qualified for a
longer life than it gets. The remedy is a variant of the child for that use. The
test checks and doesn't inherit: each use still states its own. A child whose
target lists `no_electromigration_check` states no `ledare.Electromigration` and
is exempt, and so is every child of a parent whose target lists it; the test
reads the entry from the child's LedareBlockInfo, which `_children_of` already
reads, not from the child's spec. Supplies are checked only where a child's
`SUPPLY` port joins one of the parent's `SUPPLY` ports' nets directly, and there
the child's `supply_scales` must cover the parent's range, from its lowest to
its highest; a child on another domain, as on the power switch's switched
`vvdd`, needn't share its parent's range. Where the logic lives:

- `cooler(parent, children)` in ledare/children.py, which `main` runs beside
  `misplaced`, its problems failing the test as those do;
- `--child` extended to
  `<field>|<target>|<module:function>|<path>|<spec>|<requirements path>`;
- `Child` (ledare/child.py) gains the child's requirements, read through its
  spec's requirements type;
- `_children_of` in ledare/ledare.bzl takes each child's `spec`,
  `requirements_files` and `no_electromigration_check` from its LedareBlockInfo,
  which gains the last, and `_child_arguments` writes the spec and the
  requirements file for the PDK, which it puts in the test's runfiles, or an
  empty requirements path for a child that lists the entry, which `cooler` takes
  as exempt. As built (step 6), so does a use without a layout, which has no
  check to opt out of, a child's and a parent's alike (decisions/specs.md, "A
  child's use runs no cooler than its parent's, ...").

The first pair that it checks is the buffer and its inverters, once step 5 gives
them activities and their entries go; the DAC comparator, which places the CDAC,
has no spec. The same idea could later hold a child's spec to conditions as hot
as its parent's, a child whose spec tests at a lower maximum temperature than
its parent's, which this proposal doesn't design. *Rejected:* no check (a parent
at 125 °C could place a child target checked for 85 °C); the parent's
temperature inherited by its children (a child target's requirement would no
longer say what its own suite checks, against the explicit statements above);
the check in the parent's electromigration test (it reads the drawn cell, where
the children test already reads every child target, and which targets a parent
may use is that test's question); supplies checked between every child and
parent (a child on another domain needn't share its parent's range).

## What it would find today

The probe (in `scratch/`, outside git) built the network above from the drawn
cells of the ten blocks whose specs declare a DC state, took the currents in it
at the temperatures and supplies that steps 2 and 4 would state, 125 °C on
gf180mcuD, at every MOSFET corner and at 0.9, 1.0 and 1.1 of the supply, and 90
°C on sky130A, at tt, ff and ss at the supply's ends (the current DAC at code 4
and at full scale on either output), and solved every net at every exit and at
the three sets of resistances, GF180MCU's low one with its cuts at their typical
values. GF180MCU is held to its manual's unidirectional 125 °C column, SKY130 to
the LEF at 90 °C, with in brackets the LEF's column derived to 125 °C, with the
currents at 125 °C, and Edwards' (metals only); a value over 1 is a shortfall.

| Worst, of its limit | gf180mcuD, 125 °C | sky130A, 90 °C [derived 125 °C; Edwards] |
| -- | -- | -- |
| Current mirror, OTA, low-offset OTA, mirror bank, current DAC | 0.16 to 0.24 | 0.03 to 0.06 [0.07 to 0.17; 0.08 to 0.28] |
| Preamplifier | 0.94: `vss`'s one `via1`, 0.169 mA; 0.90 its `m3` strap, 0.28 µm |  |
| Miller OTA (rows engine, before commit 1104ded4f) | 2.78: `vdd`'s `m3` strap, 0.28 µm, 1.86 mA/µm, joined at an end; 2.32 `vdd`'s `via1`, 0.417 mA; 2.10 with every pin joined: `vss`'s `via1` and `via2` and `out`'s `via2`, 0.377 mA a cut | 0.58: `vss`'s `via1`, 0.168 mA \[1.56; 0.81, `vss`'s `m1`, 0.32 µm\] |
| Resistor-load preamplifier (rows engine) |  | 1.44: `vdd`'s `via1`, 0.417 mA, one pin joined at an end; 0.89 with every pin joined \[3.83; 2.29, `vdd`'s `m1`, 0.14 µm, 1.49 mA/µm\] |
| Miller OTA on its pictures, by step 2's check (tt, nominal supply) | 2.74: `vdd`'s `m3` strap, 0.28 µm, 1.83 mA/µm, joined at an end; 2.63 `vss`'s; 2.35 `vdd`'s `via1` and `via2`, 0.422 mA; 2.07 `vss`'s and `out`'s vias; 1.98 the `m2` tracks and `out`'s strap; 1.60 and 1.46 the `m1` rails | 0.60 by step 4's check: `vss`'s `via1`, 0.175 mA, at sf and 1.1 of the supply |
| Voltage divider, by step 2's check | 1.45: the `m1` from each resistor's head, 0.23 µm, 0.974 mA/µm (0.224 mA); 1.24 `vin`'s and `vss`'s `via1` and `via2`; 1.19 their `m3` straps | 0.36 by step 4's: `vin`'s and `vss`'s `via1`, 0.104 mA, at 1.1 of the supply |

Step 2's check measured today's blocks again on gf180mcuD at 125 °C, at the
typical corner and the nominal supply only, the Miller OTA on the pictures that
draw it since commit 1104ded4f: the current mirror, the OTAs, the mirror bank
and the current DAC at 0.07 to 0.23 of their limits, the power switch at 0.80,
the folded cascode at 0.92 and the preamplifier at 0.93, as above. The Miller
OTA's pictures fall short as the rows engine's layout did, as they draw the same
wires at their least widths: 2.74, `vdd`'s `m3` strap, 0.28 µm, 1.83 mA/µm,
joined at an end; 2.63 `vss`'s; 2.35 `vdd`'s `via1` and `via2` where a strap
lands on the top rail, 0.422 mA; 2.07 `vss`'s and `out`'s vias; 1.98 the
supplies' `m2` tracks and `out`'s strap; 1.60 and 1.46 the supplies' `m1` rails,
0.38 µm. The probe counted the tracks' `m2` at 0.99, as it took shapes that
overlap, a strip over its pads, for parallel wires, which the check's mesh
counts once. And the voltage divider, which the probe didn't measure, falls
short too: across the supply it carries 0.224 mA at 125 °C, where its 14.7 kΩ is
lowest, in `m1` from each resistor's head at its least width, 0.23 µm, 1.45 of
its limit, and a strap at `m3`'s least width with one `via1` and `via2` where it
lands, 1.19 and 1.24; its two-and-two variant, 0.168 mA, at 1.09. Both list
theirs in `known_overcurrents` until their pictures state widths (step 7).

Step 3's check measured them again at every MOSFET corner, with resistors and
capacitors typical, and at 0.9, 1.0 and 1.1 of the supply, at 125 °C. The
supplies carry the most at ff and 1.1 of the supply, the folded cascode's signal
nets at ss and 0.9 of it, and a resistor's current grows with the supply alone,
the same at every MOSFET corner; the power switch's load is a fixed current, the
same everywhere. Each block's worst, of its limit:

| Block | Step 2: tt, nominal supply | Step 3: every MOSFET corner and supply, and where |
| -- | -- | -- |
| Current mirror and its five variants, OTA, fast OTA, low-offset OTA, mirror bank, current DAC | 0.066 to 0.225 | 0.066 to 0.226, at ff and 1.1 of the supply |
| Power switch | 0.797 | 0.797, the same at every condition |
| Folded cascode | 0.918, `vss`'s strap | 0.924, ff and 1.1 (its tail's current 3.9 % more, 256 to 265 µA, as the probe found) |
| Preamplifier | 0.930, `vss`'s `via1` and `via2` | 0.938, ff and 1.1 |
| Miller OTA | 2.737, `vdd`'s `m3` strap | 2.778, ff and 1.1, every listed figure 1.5 % more; `out`'s `m2` track, 0.992, now over at 1.006 |
| Voltage divider | 1.454, `m1` from each head | 1.599, at 1.1 of the supply, every MOSFET corner alike, 0.246 mA, its resistors typical |
| Its two-and-two variant | 1.090 | 1.200; `vin`'s and `vss`'s `via1` and `via2`, 0.934, now over at 1.027 |

The Miller OTA's and the divider's bounds rise where their figures passed them,
and they list the new shortfalls, until step 7 fixes them (decision 17). The
resistors' own corners, which the check doesn't simulate, move the divider
further: a probe of it at GF180MCU's `res_ff`, its MOSFETs at tt, at 125 °C and
1.1 of the supply, found 306.3 µA against 246.5 µA with typical resistors, 1.243
times as much, its `m1` at 1.99 of its limit rather than 1.60, and wires and
cuts that pass at typical resistors falling short: the contacts on the
resistors' heads at 1.09, and the two-and-two variant's `m3` straps at 1.22,
0.98 at typical resistors; and at `res_ss`, which draws less, the two-and-two
variant's `m1` still at 1.003. Step 8 added these corners, and its check found
the same (below).

Step 4's check measured every block on sky130A at 90 °C, at every MOSFET corner,
with resistors and capacitors typical, and 0.9, 1.0 and 1.1 of the supply,
against the standard cells' tech LEF, its cuts per cut. The wires carry the most
at fs and 1.1 of the supply in the mirrors, the OTAs and the current DAC, at sf
in the Miller OTA, and a resistor's current or a fixed one alike at every MOSFET
corner:

| Block | Worst, of its limit, and where |
| -- | -- |
| Current mirror and its four variants at its ratio; at a ratio of 1 | 0.06, `vss`'s `m1`, at fs and 1.1 of the supply; 0.03 |
| OTA, fast OTA, low-offset OTA | 0.06, 0.07 and 0.06, `vss`'s `m1`, at fs and 1.1 of the supply |
| Mirror bank, current DAC | 0.03, `vss`'s `m2`; 0.05, `xc`'s `m2`, at full scale on `outn` |
| Power switch | 0.25: `vdd`'s 3 × 3 `via2` arrays, 0.118 mA a cut, as the probe found |
| Voltage divider, its two-and-two variant | 0.36 and 0.27: `vin`'s and `vss`'s `via1` where their straps land, 0.104 and 0.078 mA, at 1.1 of the supply |
| Miller OTA | 0.60: `vss`'s `via1` where a strap lands on the bottom rail, 0.175 mA, at sf and 1.1 of the supply, low resistances |
| Resistor-load preamplifier | 1.44: `vdd`'s `via1` where the loads' `m1` run lands on a strap that a parent joins alone, 0.417 mA; 1.06 that run, 0.14 µm, 2.98 mA/µm |

As the probe found, only the resistor-load preamplifier falls short. Its picture
draws `vdd` from the loads to its straps on one `m1` run, which a `width`
doesn't size: a width sizes wires from `m2` up, and a via that an `m1` segment
meets stays one cut at that layer (lowering.md, "Wire widths"), so with
`width("vdd", 600)` its straps are 0.6 µm wide and the run and its `via1` carry
what they did. It lists both in `known_overcurrents` until step 7 (decision 17).
`li` and the contacts, which the LEF doesn't limit, carry at most 0.021 mA per
µm (the Miller OTA's `vss`) and 0.104 mA a cut (the resistors' heads of the
preamplifier and the divider), which the reports give as unchecked (decision 8).

Step 5's check measured the switching blocks over their activities, on both
PDKs, at every MOSFET corner and 0.9, 1.0 and 1.1 of the supply: the comparators
clocked at their use's clock, a run of the smallest input's decision of either
sign at either end of their input range, and the inverter and its three-times
variant cycling at 200 MHz on gf180mcuD and 500 MHz on sky130A into their loads.
Each block's worst, of its limit, and which figure of its current (decision 18);
every one at 1.1 of the supply:

| Block | gf180mcuD, 125 °C | sky130A, 90 °C |
| -- | -- | -- |
| StrongARM | 0.50: the tail's `m1` source stub, 0.23 µm, where it meets `vss`'s 0.38 µm rail, carrying the whole tail current, 0.334 mA/µm on average, all its pins joined, at ff, deciding negative at 0.8 of the supply; 0.43 the tail's one `via2` | 0.27: the same stub, 0.14 µm, 1.63 mA/µm RMS, at ff, negative at 0.8 of the supply |
| Double tail | 0.42: `vss`'s `m1` strap, 0.23 µm, 0.282 mA/µm, at sf, negative at half the supply; 0.39 an `m1` stub where it meets `vdd`'s rail, at ff, at 0.8 of it | 0.60: `vdd`'s `via1` where its `m2` track lands on its strap, 0.174 mA a cut in one direction, at sf, negative at half the supply, low resistances; 0.58 that track, 0.14 µm, 3.53 mA/µm RMS; 0.57 `vss`'s `m1` strap |
| Inverter, 10 fF | 0.07: the sources' `m1` straps to the supplies' rails, at ss | 0.09: the same, RMS, at fs and sf |
| Its variant `inverter_x3`, the buffer's second stage, 100 fF | 0.55: the sources' `m1` straps to the supplies' rails, 0.23 µm, 0.372 mA/µm, at ss; 0.47 their one `via1` and `via2` | 0.46: `vdd`'s `m1`, 0.14 µm, 2.80 mA/µm RMS, at ff |
| Buffer | unchecked, a block of blocks, until step 6 (below): 0.56 | the same: 0.44 |

So no switching block falls short, and none lists `known_overcurrents`. The
supplies carry the most, one way, on gf180mcuD held by their average to the
steady limit; a current that reverses, as the clocks', the inputs' and the
inverter's input's, is held to the bidirectional limit there, at 0.07 of it at
most. On sky130A the metals' RMS figure is the nearest its limit, as the
comparators' supply current comes in pulses. Both ends of the input range and
both signs are needed: the StrongARM's worst is at 0.8 of the supply on both
PDKs, the double tail's at half of it on sky130A and either on gf180mcuD, and
each sign is the worst for one side's nets. The slow corner is the inverter's
worst, its edges' current through both transistors the longest.
[The check](#the-check) estimated the comparators' supply currents from their
energies at 83 to 255 µA; their transients average 47 to 73 µA (the StrongARM)
and 86 to 145 µA (the double tail) at the typical corner and the nominal supply,
at either end of the input range, and the double tail's 222 µA at sf and 1.1 of
the supply on sky130A.

Step 8's check measured every block again on both PDKs, at every MOSFET corner
with every passive corner, at the same temperatures and supplies, 75 conditions
a DC state or an activity. A transistor's current is the same at every passive
corner, to the bit, so every block whose currents no resistor carries keeps its
figures and the conditions that name them, the switching blocks' over their
activities too (the Miller OTA's compensation resistor carries none at DC; only
femtoamperes through it moved). A resistor's current is the most at the low
resistances, `ll` and `lh`, whose resistors are alike (GF180MCU's `res_ff`,
SKY130's poly resistors at the low end of their spread), and `ll`, the first, is
named. The figures that moved, of their limits:

| Block | Steps 3 and 4: every MOSFET corner, typical passives | Step 8: with every passive corner, and where |
| -- | -- | -- |
| Voltage divider, gf180mcuD (0.246 to 0.306 mA, 1.243 times) | `m1` from each head 1.599; `vin`'s and `vss`'s `via1` and `via2` 1.369, their `m3` straps 1.314; the heads' contacts 0.880 | 1.988; 1.702, 1.633; 1.094, now short; at tt, passives ll, 125 °C and 1.1 of the supply |
| Its two-and-two variant (0.185 to 0.230 mA) | `m1` 1.200; the vias 1.027; the `m3` straps 0.985; the heads' contacts 0.660 | 1.491; 1.276; 1.225, now short; 0.821; there too |
| Voltage divider, sky130A (0.104 to 0.123 mA, 1.181 times) | `vin`'s and `vss`'s `via1` 0.358 | 0.423, at tt, passives ll, 90 °C and 1.1 of the supply |
| Its two-and-two variant | 0.268 | 0.317, there too |
| Resistor-load preamplifier, sky130A (0.417 to 0.422 mA) | `vdd`'s `via1` 1.438, its `m1` run 1.064 | 1.454 and 1.076, at ss, passives ll, 90 °C and 0.9 of the supply |

So the divider's figures are what the probe found at `res_ff`, 1.99 and 1.09,
and the variant's `m3` straps 1.22; its and its variant's bounds rise where the
figures passed them, and they list the heads' contacts and the variant's straps,
until step 7 fixes them (decision 17). The resistor-load preamplifier's tail
current moves 1.1 % with its loads' resistance, and its `via1`'s bound rises
from 1.45 to 1.5. Every other block is where steps 3 and 4 left it: on gf180mcuD
the folded cascode at 0.924, the preamplifier at 0.938, the power switch at
0.797 and the Miller OTA's listed figures at 2.778; on sky130A the Miller OTA at
0.605 and the power switch at 0.245.

Step 6's check measured the buffer, a block of blocks, with its stages' cells,
flat, over its activity, its wires and theirs carrying what its input's cycling
puts through them, at every MOSFET corner with every passive corner and 0.9, 1.0
and 1.1 of the supply. Without the PDK's passives, it draws the same at every
passive corner, and its figures name the typical one: on gf180mcuD at 125 °C, at
worst 0.56 of its limit, the second stage's sources' `m1` straps to the
supplies' rails, 0.23 µm, 0.375 mA/µm on average, at ff and 1.1 of the supply,
where the stage alone (`inverter_x3`, its input a 20 ps edge) carries 0.372 at
ss; 0.54 the buffer's own `m4` supply wires, 0.28 µm, 0.364 mA/µm, joined at an
end; 0.48 the stage's one `via1` and `via2` and the buffer's `via3` where each
supply lands, 0.086 mA. On sky130A at 90 °C, 0.44, the second stage's `vdd`
`m1`, 0.14 µm, 2.68 mA/µm RMS at ff, where alone it carries 2.80; 0.39 its
`via1`, 0.113 mA in one direction at ss; the buffer's own `via3` 0.23 and `m4`
0.08. So it doesn't fall short, and lists no `known_overcurrents`. Every other
block's figures are as step 8 left them, but for the Miller OTA's, within 2e-13
of themselves: its nulling resistor, in series with its compensation capacitor,
carries femtoamperes at DC, which step 6 no longer lets in, as a passive that
draws less than 1 pA draws none, and where wires of `y` carry the same within
that, its report names another of them.

The two blocks whose widths are stated, in detail, the folded cascode at typical
/ high / low resistances where they differ:

|  | Its widths | At least widths |
| -- | -- | -- |
| **Power switch, gf180mcuD** (0.80 mA) | 1.5 µm |  |
| `vdd`'s and `vvdd`'s `m3` columns | 0.534 mA/µm, 0.80 | 2.86, 4.27 |
| `vdd`'s rail, `m1` | 0.278, 0.41 | 1.10, 1.64 |
| `vvdd`'s tracks, `m2` | 0.256, 0.38 | 1.37, 2.05 |
| `vdd`'s landing, `via1` and `via2`, a cut | 0.089 mA, 0.49 (9 cuts) | 0.801, 4.45 (one) |
| `vvdd`'s `via2` where the column meets a track | 0.044, 0.25 | 0.400, 2.22 |
| **Power switch, sky130A** (1.06 mA) | 1.5 µm |  |
| `vdd`'s `m3` column | 0.707, 0.10 [0.28; 0.47] | 3.53, 0.52 [1.39; 2.36] |
| `vdd`'s rail, `m1` | 0.365, 0.13 [0.35; 0.56] | 1.71, 0.61 [1.63; 2.63] |
| `vvdd`'s tracks, `m2` | 0.342, 0.12 [0.33; 0.53] | 3.66, 1.31 [3.49; 5.63] |
| `vdd`'s landing, `via1` / `via2` | 0.066 / 0.118, 0.23 / 0.25 [0.61 / 0.66] | 1.06 / 1.06, 3.66 / 2.21 [9.77 / 5.90] |
| **Folded cascode, gf180mcuD** (557 µA) | 0.90 µm | 0.28 µm |
| `vss`'s strap, `m3`, one alone | 0.619, 0.92 | 1.99, 2.97 |
| `vdd`'s strap, `m3` | 0.495 / 0.524 / 0.501, 0.74 / 0.78 / 0.75 | 1.92, 2.86 |
| `vdd`'s bottom rail, `m1` (0.38 µm, not widened) | 0.492 / 0.378 / 0.470, 0.73 / 0.56 / 0.70 | 0.523 / 0.382 / 0.502, 0.78 / 0.57 / 0.75 |
| `vdd`'s `via1` where a strap lands on that rail | 0.165 / 0.138 / 0.161 mA, 0.92 / 0.77 / 0.89 (2 cuts) | 0.342 / 0.289 / 0.334, 1.90 / 1.60 / 1.86 (one) |
| `tail`'s `m3` column (0.28 µm, not widened) | 0.474, 0.71 |  |
| `tail`'s `via2` | 0.133 mA, 0.74 |  |
| `f1`, `f2` (`m3`); `p1`, `p2`, `x`, `out` (`via2`) | 0.63; 0.62 |  |

So both blocks pass at their widths, at every set of resistances: the folded
cascode at 0.92 at worst, its `vss` strap joined at one end and its `vdd`
landing at typical resistances, the power switch at 0.80 on gf180mcuD and 0.25
on sky130A. At least widths both fail by the factors that their READMEs'
arithmetic gives, which the probe confirms but for two vias: the folded
cascode's, 0.165 mA a cut at typical resistances where its parameter file
estimates about 280 µA over two cuts (0.14 each); and the power switch's `vvdd`
at least width, where each track meets the column on one cut carrying that
track's half, 0.40 mA, where its README reads the column's 0.80 mA through one
cut. The folded cascode's `tail`, at its least width, carries 0.71 of its limit,
which its parameters don't state. On sky130A at 90 °C, only the resistor-load
preamplifier falls short; with the column derived to 125 °C, the Miller OTA too.

## Steps

The numbers name the steps, which the docs and BUILD files cite; the order in
which they're built is their own: step 8 is built before step 7's fixes, and
steps 9 and 10 whenever they're ready.

01. **Declared hooks**, a small MR of its own, as it changes the existing
    symmetry test: `@operating_point` (one typical) and
    `no_operating_point="why"`, `Spec.__init_subclass__`'s errors,
    `Spec.operating_point` removed and its readers changed, every spec of blocks
    and ledare declaring or refusing (above), the current DAC's full-scale
    states, the symmetry test's drops at the typical state; the rule quoted
    above recorded in decisions/specs.md, replacing "A spec names its block's
    operating point", with a few lines in decisions.md. **Built** (commit
    f06fa416f): the hooks are in ledare/spec/spec.py (`dc_states`,
    `typical_state`), the current DAC's states `midcode`, `full_scale_outp` and
    `full_scale_outn`, and every symmetry test's result is unchanged. A refusal
    is a keyword of the class statement, not a class decorator, which
    `__init_subclass__` runs before; step 5's `no_activity` takes the same form.
    Exactly one state is marked typical, a lone one too. A spec derives from
    `Spec` directly and its hooks are its own, so none is inherited: the Miller
    OTA's passive-corner spec, which derived from its spec, is gone, its
    endpoint phase margins checked by the spec itself, and so is the framework
    tests' derived inverter spec.
02. **The DC check on GF180MCU, at one condition**: each state at tt and the
    nominal supply, the least that finds today's shortfalls (the other corners
    and supplies add at most 4 % on the folded cascode, its tail's 256 to 265
    µA), and at the use's temperature, so not the symmetry test's nominal
    operating point at 27 °C, as the limits are taken at the use's temperature
    and a block's currents change with it. `Pdk.electromigration` with
    GF180MCU's tabulated limits and both PDKs' resistances, and `tech_test.py`'s
    checks; `ledare.Electromigration` in the requirements of every block that
    declares an operating point, at 125 °C and supplies of 0.9, 1.0 and 1.1 on
    gf180mcuD, through `SAR_ADC` for the SAR ADC's blocks; the network, currents
    and report (`ledare/signoff/electromigration`), MOSFETs and resistors, at
    the three sets of resistances; `:<block>_<pdk>_electromigration` with its
    pool, `known_overcurrents` and `no_electromigration_check`, which the
    StrongARM's, the double tail's, the inverter's and the buffer's targets list
    until step 5, the DAC comparator's until it has a spec (decision 14), and
    the CDAC's and the RC low-pass's for good (the table above); the Miller
    OTA's shortfalls listed, as the rows engine, which drew it, had no `width`,
    until its port to a picture (commit 1104ded4f); SKY130 reported as
    unchecked; the decisions in verification.md and specs.md, with a few lines
    in decisions.md, among them that a check finds its requirement by its type,
    beside step 1's rule for hooks; and decisions/routing.md's rejection of a
    width derived from a current, whose reason "the pinned PDKs carry none" it
    makes stale. **Built** (commit 2af4ac56d): the check is
    ledare/signoff/electromigration (one module then, a package of them since),
    the limits and resistances `Pdk.electromigration`, read through
    `Tech.limit_column`, `current_limit` and `resistance`. The Miller OTA's
    pictures (commit 1104ded4f) fall short as its rows engine's layout did, and
    list their shortfalls, which step 7 fixes with `width`; the voltage divider,
    which the probe didn't measure, falls short too and lists its own
    ([What it would find today](#what-it-would-find-today)). Where the design
    left it open, or didn't work as written, the user decided on commit
    2af4ac56d (decisions 12 to 16): a mesh of each net's metal, held to the
    limits at its cross-sections; poly joins nothing; a block without a spec
    lists the opt-out; the 0.1 % to which the currents into what nothing leads
    out of must balance is a numerical check; and sky130A's MIM plate, which its
    Magic tech file gives no resistance, has SkyWater's RSCAPM. With the mesh's
    bounds halved, no worst figure at 0.1 of its limit or more moves by more
    than 0.66 % (the folded cascode's rails), most by nothing; the mesh takes
    1.4 to 3.7 times the time of the chains of resistors that it replaced, at
    most 1.4 s a block (the folded cascode's 83,000 cells), a third of it
    building the mesh. Two shapes that overlap only at a corner, narrowly, fail
    the test, as no layout draws one (decision 12). A cell that places others is
    reported as unchecked until step 6, as SKY130 was until step 4, and its
    target's opt-out stays as strict as any other's.
03. **Every corner and the use's supplies**, and the sweep's `em` column.
    **Built** (commit c490339bd): the check simulates each state at the use's
    temperature and each of its `supply_scales`, at every MOSFET corner, with
    resistors and capacitors typical: `corners()`, the typical first
    (`conditions_of` and `catalog`, now in
    ledare/signoff/electromigration/simulation.py, a bench of the pool a
    condition, `preparation.Catalog.for_bench` of several benches). It takes,
    wire by wire, the worst of them all, each figure with its state, condition,
    set of resistances and exit, the earliest in the order that it takes them
    where several are alike within rounding: the sets of resistances, the exits,
    the conditions, the states. A use whose supplies repeat one or state one not
    above 0 fails. One factorization solves every state at every condition for a
    set of resistances and an exit, and where each device's current enters is
    found once (`Inlets`), so the test takes 1 to 4 s, as step 2's did. A sweep
    holds each variant's layout to the limits as the test does, in process, and
    counts in `em` the nets' layers over them, without the block's
    `known_overcurrents` or its target's opt-out (decisions/specs.md, "Sweeps
    run the block's own spec, through layout"). It found
    ([What it would find today](#what-it-would-find-today)) the Miller OTA's
    `out` short on `m2` and the voltage divider's two-and-two variant's vias,
    which they now list, the Miller OTA's listed figures 1.5 % higher, at ff and
    1.1 of the supply, and the divider's 10 %, at 1.1 of it, whose bounds rise
    where the figures passed them; every other block stays within its limits,
    the folded cascode at 0.92 and the preamplifier at 0.94. Its pool simulates
    two sessions a state at each condition, 30 a state on gf180mcuD, each a
    cached action of about 0.2 s run alone and 0.8 s on a busy machine, most of
    it the solver kernel's start, 0.16 s, rather than ngspice's 0.04 s: 6 to 25
    s of action time a state, where [The check](#the-check) estimated 1.5 s; on
    sky130A, whose sessions take about 7.7 s of CPU (step 4), the start is
    negligible. Not built: the resistors' and capacitors' corners, which the
    conditions had no dimension for, though both PDKs' models define them
    (GF180MCU's `res_ff` and `res_ss`, SKY130's `ll`, `hh`, `hl` and `lh`), and
    at which a resistor's current moves: the divider's 1.243 times as much at
    `res_ff`, its worst wire at 1.99 of its limit, and new shortfalls, its
    two-and-two variant's `m3` straps at 1.22
    ([What it would find today](#what-it-would-find-today)). Step 8 added them.
04. **SKY130's limits**: the LEF's, read per cut, at 90 °C; the sky130A uses at
    90 °C; and the resistor-load preamplifier measured again on its picture,
    which draws it since commit 64b0fff25 and can state a `width` (pictures.md),
    its shortfall fixed with one where a width reaches the wire that falls
    short, listed where none does until step 7. **Built** (commit 2d09b412b):
    sky130A's `Pdk.electromigration` has the LEF's figures in one column, 90 °C,
    each metal's average and RMS current per µm and each cut's per cut, the MIM
    vias via3's, and no bidirectional figure, which the LEF doesn't give (0,
    which pdk.proto and `DescriptorTest` now allow where a source gives none);
    `li`, its contacts and `capm` are unlimited. tech_test.py pins them, and
    that a use at 125 °C fails, "no source covers sky130A at 125 °C". Every
    sky130A use states 90 °C and supplies of 0.9, 1.0 and 1.1, the SAR ADC's
    blocks through `SAR_ADC`, so every block with a layout and a DC state is
    checked there, at every MOSFET corner, with resistors and capacitors
    typical, which step 8 then varied. Only the resistor-load preamplifier falls
    short, `vdd`'s `m1` run from the loads to a strap and its `via1`, 1.06 and
    1.44 of their limits, which no `width` reaches, and lists them until step 7
    ([What it would find today](#what-it-would-find-today)). A descriptor
    without limits now fails the check, naming the PDK, rather than leaving its
    blocks unchecked, and `DescriptorTest` requires every descriptor to give
    them, each column's bidirectional and RMS figures given by every metal's
    limit or by none, and by every cut's or none. The check's pool simulates 30
    sessions a state, as on gf180mcuD, each a cached action: with 30 at once on
    32 cores, 7.7 s of CPU and 7.3 to 8.6 s of wall time; for the current DAC's
    90 on the full machine, 11.0 s of CPU on average and 7.6 to 17.2 s of wall
    time. Most of it is loading the models, 6.5 s, and a session that simulates
    the operating point at three supplies takes as long as one at one. That is
    3.9 minutes of CPU a state, where [The check](#the-check) estimated about 3,
    and about 20 s of wall time for a pool's two stages; 75 minutes of CPU for
    the 16 targets' 18 states. A sweep's variant simulates them in process: at
    its 4 workers, 54 s and 3.3 minutes of CPU for a block of one state, 2.8 and
    10 minutes for the current DAC's three. Since commit 69ae9a662 a deck loads
    a corner's sections alone, and the current mirror's pool's 30 sessions take
    29 s of CPU rather than 196 s. Step 9 cut it to 10 sessions a state, a
    session for a corner's supplies (commit 8bf00a53c), and step 10 a sweep's
    currents, simulated once for its variants (commit a80b076b3). The test takes
    1 to 4 s, the current DAC's 11 s.
05. **Blocks that switch**: `@activity` and `no_activity="why"`, a keyword of
    the class statement as `no_operating_point` is, which every spec then
    declares or refuses, the comparators' and the logic blocks' `@activity` and
    the others' `no_activity` (the table above); the comparators' and the logic
    blocks' `no_electromigration_check` removed, which their activities make
    stale; the 0 V sources, each wire's average in each direction and RMS over
    the period; the comparators' activities from their clocks; a rate in the
    inverter's and the buffer's requirements. A reader of a reversing current's
    figure, bidirectional or RMS, goes through a `Tech` accessor that raises
    where the descriptor gives none (0, as sky130A's bidirectional figures are),
    as `current_limit` does for an unlimited layer, so that a missing figure
    can't pass silently. **Built** (commit c91ee027e): the hooks are in
    ledare/spec/spec.py (`activity`, `Activity`, `activities`,
    `no_activity_reason`), an activity a testbench, its transient and its
    period, the transient's last; the check simulates a copy of the testbench
    with the block's devices placed in it, each terminal through a 0 V source
    (`operating_point.metered`), and holds each wire's current over the period,
    from one solution per region where current enters, exact for currents linear
    between the transient's times (`figures.over_period`). The user decided, on
    this step, how a current that reverses is held (decision 18): on GF180MCU by
    the average over the direction with the higher peak to the bidirectional
    limit, a current pulsed one way by its time average to the unidirectional
    limit; on SKY130 each direction's average to the unidirectional limit and
    the RMS to the RMS limit; the rule is the descriptor's figures
    (`Tech.gives`, `Tech.reversing_limit`), not a case for a PDK. Decided here,
    for the user to confirm on commit c91ee027e: a current that reverses is held
    by its time average to the unidirectional limit too, so that a little
    reversal doesn't loosen a one-way current to the bidirectional limit, which
    is stricter than the manual's rule read literally by up to the limits'
    ratio, 1.5, for a current mostly one way (1.68 of a limit against 1.25 in a
    test's case); a device's gate and bulk currents are placed, as an activity's
    charge currents flow through them (the gate's at its poly, the bulk's at the
    nearest tap of its net), which a latch's internal nets need to balance; the
    period measured is the transient's last, of two, the first from the initial
    operating point, the second periodic within 0.004 % (0.14 % for the double
    tail at ss and 0.9 of the supply on sky130A); the comparators' four
    activities each, a run of one decision of the smallest input of either sign
    at either end of their input range; and the inverter's and the buffer's
    rate, no product here stating one, the fastest clock of any block here, the
    SAR ADC's comparator's, 200 MHz on gf180mcuD and 500 MHz on sky130A, which
    their requirements state, the buffer's and its second stage's through
    `_SHARED` in its BUILD.bazel, with their lifetime, a copy of the clock that
    its comments say is one; the logic blocks' figures scale with it,
    `inverter_x3`'s 0.55 on gf180mcuD linearly, and on sky130A the RMS that
    binds with the input's 20 ps edges too, which no use states either. Every
    spec answers: the blocks biased at DC, the CDAC and the RC low-pass refuse,
    each with its reason, and Ledare's fixtures too. The comparators', the
    inverter's and `inverter_x3`'s targets are checked on both PDKs, within
    their limits, at 0.60 of them at worst
    ([What it would find today](#what-it-would-find-today)); the buffer's is
    unchecked until step 6. The transients cost, on sky130A before commit
    69ae9a662, 60 sessions a comparator, 12.5 and 12.8 s of CPU each, and 15 a
    logic target, 8.0 to 8.4 s each, most of it loading the models: 29.4 minutes
    of CPU for the four targets, each pool's sessions done within 27 to 31 s of
    wall time for a comparator and 8 to 11 s for an inverter, at a load of up to
    15 on 32 cores; on gf180mcuD 0.27 to 0.44 s a session, 1.0 minute of CPU in
    all. The test reads them and takes 4 to 7 s for a comparator.
06. **Blocks of blocks**: the buffer, whose wires carry its stages' currents;
    and the children test's `cooler`, which checks each child's temperature, and
    its supplies where they join its parent's. Step 5 refuses a capacitor that
    draws current, which will stop the DAC comparator and its CDAC once it has a
    spec; the general fix is to let a capacitor's current in at its plates'
    contacts, as a resistor's enters at its heads. **Built** (commit 81ad717a1):
    the check measures a cell that places others with the cells that it places,
    flat (`Flat`, now in ledare/signoff/electromigration/shapes.py): every shape
    where it is in the cell, on its net as the cell names it (`cell.Nets`, which
    the matching test names them by too), a child's other nets by their path,
    "X1/mid", its own pins, and its devices at every level by their flat names,
    "XX1.M1", so that the parent's states and activities drive the whole; every
    wire or cut over its limit is the parent's, in a child's cell too, and the
    report names the instance that holds it whole and, where the child's own
    target lists its net and layer too, the child (`mark_inner`), from what the
    test gets from the parent's LedareBlockInfo (`--child`, `--known-child`).
    Its pool plans from the circuit alone, which the cells were read for only to
    plan nothing for a block of blocks. `cooler` in ledare/children.py, which
    the children test's `main` runs beside `misplaced`, holds each child's
    `ledare.Electromigration` to its parent's, read by `requirements.lifetime`,
    where `find_use` moved so that the children test needn't depend on the
    check; `Child` (ledare/child.py) has the child's spec and requirements from
    the children test's arguments alone (`--child-use`). A capacitor's current
    enters its plates where they face each other, by area, each top plate's face
    of the bottom plate its own (`plates`), in place of step 5's refusal, and a
    resistor or a capacitor that draws less than 1 pA draws none. A test,
    blocks/buffer:rate_test, checks that the inverter's, the buffer's and its
    second stage's `rate` is `SAR_ADC`'s comparator clock, which they copy.
    Decided here, for the user to confirm on commit 81ad717a1: every shortfall
    the parent's, the strict reading of "by as much" under decision 6, as the
    parent's test has no figure of the child's own, which waits for reports as
    build outputs (the child's currents are its own pool's cached outputs and
    measuring its cell takes 1 to 4 s, but its report reaches no other test);
    the 1 pA floor for passives, as a capacitor's rounding at DC differs at each
    of its corners and named a passive corner for the Miller OTA's `out` on
    sky130A; a capacitor's current spread over the plates' facing area, as the
    CDAC's units, `capacitor_unit`, reach their bottom plates with no cut, so
    that "its plates' contacts" don't exist there; a use without a layout exempt
    from `cooler`, a child's or a parent's, beside one that opts out; supplies
    joined through modules of the parent's own code, a port's role `SUPPLY` and
    not `GROUND`; and the pool planned from the circuit alone. The buffer passes
    on both PDKs, at 0.56 and 0.44 of its limits
    ([What it would find today](#what-it-would-find-today)), and lists no
    shortfall; its stages state its lifetime. Its pool simulates 15 transients a
    PDK, as a circuit without the PDK's passives takes the typical passive
    corner at all five (step 8): before commit 69ae9a662 loaded a corner's
    sections alone, on sky130A 7.9 s of CPU each, 7.7 to 8.2 s of wall time, and
    on gf180mcuD 0.40 s each, 2.1 minutes of CPU in all on a quiet machine;
    since, on sky130A 2.3 to 3.2 s of wall time each, 30 s of CPU for both PDKs'
    30 at a load of 40 to 50. Its test takes 7 to 10 s at the 75 conditions. The
    DAC comparator, which has no spec, stays unchecked by its opt-out (decision
    14).
07. **Every shortfall fixed**: each block that lists `known_overcurrents`
    changes its layout until its wires and cuts are within their limits and the
    entry goes, with the means that its layout has, such as a `width` on its
    picture's nets, which lands more cuts where the wider wire meets another,
    and its spec's tests, its qualification table and its README's area follow
    the wider layout. A block is an MR of its own, once the steps that check it
    are built, so that its layout changes once: the Miller OTA and the voltage
    divider after steps 3, 4 and 8 have checked them at every MOSFET corner and
    supply, on sky130A and at the resistors' corners, a block that steps 5 and 6
    find short after those. A shortfall that nothing the block can state reaches
    stays listed, its `why` citing an entry in framework_feedback.md that names
    the block, the net and layer, its worst ratio, and what Ledare would need to
    fix it. Then `known_overcurrents` lists only those (decision 17). **Built
    for the voltage divider** (commit 7cd391373): on gf180mcuD each resistor
    head is left by two landings, a cut of `via1` each, one each side of its
    label, and the chain runs on `m2`, its wires from `m2` up 0.46 µm wide
    (`wire_width`); an overlay joins each head's landings over its label on
    `m2`, and a second the chain's end heads' on `m3`, which took the picture
    edit check's composing several overlays (commit 4e3c7ca0e). Its units are 6
    µm rather than 5, as a head's contacts are one row across its strip, and a
    wider strip draws as much more current as it holds contacts. Its worst wire
    or cut is 0.92 of its limit (the heads' contacts), from 1.99 (the `m1` from
    each head), and its two-and-two variant's 0.69, from 1.49; it lists none.
    Its cells are 48.9 and 61.3 µm², from 45.8 and 56.8, within the 67 µm² of
    its requirements, and it draws 187 µA rather than 224. sky130A keeps its
    pictures, at 0.42 of its limits. **Built for the Miller OTA** (commit
    b542cbaf7): on gf180mcuD its supplies' wires from `m2` up, and `out`'s on
    `m2` and `m3`, are 0.9 µm wide (`wire_width`), and its tap rows' rails as
    tall (`rail_width`), so that each landing is 2 x 2 cuts. `out`'s run onto
    CC's bottom plate is `m5` within the plate's 0.44 µm window, which a
    whole-net width would widen past, so its width names its layers, which
    commit c6f0367c9 added (`width(nets, nm, layers=...)`). Its worst wire is
    0.86 of its limit, a `vdd` strap joined at one end, from 2.78; it lists
    none. Its cell was 2226 µm², from 1934 (2021 µm² since commit 18d176680
    aligned its frames at their bottom rails, 1977 µm² since commit b69545f62
    drew `out`'s lane to CC on `m4`), within the 3500 µm² of its requirements,
    and every requirement passes, the figures after layout a little nearer the
    schematic's. sky130A is unchanged, at 0.60 of its limits. **Built for the
    resistor-load preamplifier** (commit cc95d4e15): its spec declares the large
    input held either way as DC states too, which steer the whole tail through
    one load, as a SAR holds its inputs apart while its residue is large. On
    sky130A each of the loads' terminals is left on `m2` rather than `m1` by two
    cuts of `via1`, one each side of its label: `vdd`'s run, 0.3 µm wide
    (`vdd_width`, which the layout requires), through its upper terminals'
    landings, which an overlay joins over each label, as the divider's heads;
    each output's two runs to its column, one from each landing. Its worst wire
    or cut is the straps' `via2`, one cut, at 0.88 of its limit, as before;
    `vdd`'s run is at 0.50, from 1.08 on `m1`, and its landings at 0.71, from
    the strap's one `via1` at 1.45; steered, each output's runs at 0.56, from
    1.04, and its landings at 0.75, from 1.40. It lists none. Its cell, 625.98
    µm², is unchanged.
08. **The resistors' corners**, after step 4 and before step 7's fixes: the
    separate dimension of conditions that decisions/pdks_and_tools.md promises
    ("Corners vary MOSFETs only"), on both PDKs, from their models' own
    sections: GF180MCU's `res_typical`, `res_ff` and `res_ss` in
    sm141064.ngspice, and SKY130's files in `r+c/`, which its `ll`, `hh`, `hl`
    and `lh` sections pair with its tt MOSFETs; its corners named alike on both
    PDKs, as the MOSFET corners are. The check simulates every combination of a
    MOSFET corner and a resistor corner at each supply. Capacitors carry no
    current at DC, so their corners matter only for step 5's transients. It is
    sizable, a change of the framework's conditions, descriptors and simulator
    that may take more than one MR. Open for whoever builds it: how SKY130's
    sections, each of which couples a resistor corner with a capacitor corner
    (`res_low__cap_high`, ...), map onto the dimension; and whether and how
    specs' tests use it, as each test chooses its own conditions. What it would
    add, measured ([What it would find today](#what-it-would-find-today)): the
    voltage divider at `res_ff`, its MOSFETs at tt, at 125 °C and 1.1 of the
    supply, draws 306.3 µA against 246.5 µA, its `m1` at 1.99 of its limit
    rather than 1.60, and the contacts on its resistors' heads at 1.09; at
    `res_ss` its two-and-two variant's `m1` is still at 1.003. **Built** (commit
    29c77bf7b): the passive corners are a dimension of conditions,
    `passive_corners()` and a `Condition`'s `passive_corner`
    (ledare/spec/conditions.py), "tt", "ll", "hh", "hl" and "lh", the
    resistance's letter first, as SKY130's library pairs them. Each descriptor
    gives each MOSFET corner its sections and then each of its passive corners'
    (`Corner.passive_corners` in pdk.proto), which a deck includes in that
    order: SKY130's own section of the two ("ff_hl"), as its library has no
    section of either alone, and GF180MCU's MOSFET corner's section with a
    resistors' section and a capacitors' ("res_ss" and "mimcap_ff"). The open
    questions, decided here (decisions/pdks_and_tools.md, "Corners vary MOSFETs
    only; ...", and decisions/specs.md, "A test names the passive corners at
    which it measures, ..."): SKY130's coupled sections are the dimension,
    resistors and capacitors together, as none of its files gives a resistors'
    corner with typical capacitors; and a test names the passive corners at
    which it measures, typical where it names none, which no spec does yet. A
    deck at typical passives is the one that its MOSFET corner alone was, byte
    for byte, so no spec's or check's result moved and their simulations stayed
    cached: ten spec reports rebuilt here, before and after layout, are the
    same, and every pool's sessions at typical passives hit the cache. The check
    simulates every MOSFET corner with every passive corner at each supply, 75
    conditions at three supplies, 150 sessions a state, the full product, as
    which corners count is the PDK's. A circuit without the PDK's resistors and
    capacitors simulates at the typical passive corner whichever its condition
    names, as no MOSFET's model reads their parameters, which a conformance case
    checks on each PDK (decisions/netlists_and_simulation.md, "A circuit without
    the PDK's resistors and capacitors ..."), so that a block without them, 30
    of the 37 DC states, simulates 30 sessions a state, as before, and so do the
    switching blocks' activities (step 5), whose benches load them with ideal
    elements: their transients at the 25 corner pairs are the 300 sessions that
    they were at the MOSFET corners; and the check solves a state at a condition
    whose currents into a net repeat an earlier one's once, so that its test
    takes what it took (the current DAC's 11 s on sky130A, which timed out at 60
    s on a loaded machine without either). It found
    ([What it would find today](#what-it-would-find-today)) the divider's `m1`
    at 1.99, the contacts on its resistors' heads at 1.09 and its two-and-two
    variant's `m3` straps at 1.22, which they now list, their bounds risen where
    the figures passed them; the resistor-load preamplifier's `via1` at 1.45,
    its bound 1.5; every other block where steps 3 and 4 left it; and every
    switching block where step 5 left it, each figure at the condition that
    named it, as its transients are the same at every passive corner. The Miller
    OTA's compensation capacitor, whose current step 5 refuses at 1 pA, draws
    less at every corner pair. Its pools, measured from the build's event
    protocol with each pool's actions run again, 32 at once on the 32 logical
    CPUs of a machine that others loaded too (load averages of 10 to 38), cost
    1,950 sessions rather than 1,110, 47 minutes of CPU rather than 27, where
    all 5,550 of the full product took 2.0 hours: on gf180mcuD, 19 states, 930
    sessions rather than 570, 350 s of CPU rather than 212, 492 s with planning
    and merging rather than 353; on sky130A, 18 states, 1,020 sessions rather
    than 540, 2,215 s rather than 1,156, 2,349 s with planning and merging
    rather than 1,287, about 2.2 s a session on that machine where a quiet one
    takes 1 s (commit 69ae9a662). A state of a block with the PDK's resistors or
    capacitors costs five times what it did, 150 sessions, 5.4 minutes on
    sky130A; one without, what it did. sky130A's pools took 79 s of wall time
    rather than 42. Step 9 cut their sessions to a third (commit 8bf00a53c), and
    step 10 a sweep's to those of its first variant (commit a80b076b3).
09. **One session for a corner's supplies**: one simulator session runs a DC
    state at every supply of one corner, reporting each, where each condition is
    a session of its own today. It is general in the pool
    (ledare/spec/simulation.bzl, preparation.py), so every sky130A pool gains,
    the spec's and the symmetry test's too, not only this check's. A sky130A
    session is almost all loading the models: the author of step 4 (commit
    2d09b412b) measured one session that ran the operating point at three
    supplies, which took as long as one at one supply, so a state would need 10
    sessions rather than 30, and with step 8's passive corners, where a block
    has the PDK's resistors or capacitors, 50 rather than 150. The trade it
    makes: a result is cached for a corner rather than for a condition, a step
    away from step 3's one condition a bench, and a change at one supply
    simulates the corner's others again. Its gain is to be measured: since
    commit 69ae9a662 a deck includes a corner's library sections alone, rather
    than `.lib sky130.lib.spice tt`, which read all 51 sections, and a sky130A
    session's loading takes about 1 s of CPU rather than 6.5 s, still most of a
    session of operating points. **Built** (commit 8bf00a53c): a deck of
    operating points and AC analyses alone, without Monte Carlo seeds, writes
    its testbench's own sources at 0 and sets their values by `alter` after what
    it saves, so that the decks of testbenches that differ only in those values
    share every line up to there, and merging simulates a stage's requests that
    share them in one session, from which each request's result is read
    (decisions/netlists_and_simulation.md, "Requests that differ only in their
    testbenches' own sources' DC values ..."). The user decided, on the design:
    any requests that differ only in those values, not a corner's supplies
    alone, as the current DAC's codes at a corner are most of the gain; every
    such deck setting them by `alter`, alone or not, so that no figure depends
    on what shares its session; and the lines that they share stated by the
    simulator, not found in their text. On sky130A a session at three supplies
    takes 1.14 s of CPU and one at one 1.17 s; on gf180mcuD 0.175 and 0.169 s;
    Bazel adds 0.33 s an action. A DC state simulates 10 sessions rather than
    30, and 50 rather than 150 for a block with the PDK's resistors or
    capacitors. Over the blocks' 192 pools, as main had them before Commit
    b542cbaf7 and commit cc95d4e15, 6,912 sessions of operating points and AC
    analyses become 2,152, their CPU 2,250 s rather than 7,560 (a third of them
    timed, at a load of 12; the electromigration check's on sky130A 403 s rather
    than 1,282, the spec checks' after layout 1,069 rather than 4,007); with
    Bazel's 0.33 s an action, a cold suite's pools and spec reports take 6.3
    hours of action time rather than 8.2, the other sessions, which simulate
    alone, timed from a sample of 4 %. Transients, DC sweeps and Monte Carlo
    samples simulate alone, so the symmetry test, whose calibration is the
    nominal condition and samples, gains nothing, nor the comparators' and the
    logic blocks' activities, nor the OTA's spec, whose tests vary no supply. Of
    the 94 spec checks' 54,644 measurements, 9,115 moved, in 32 reports, by what
    their analyses' tolerances allow (the OTA's DC gain on gf180mcuD by 0.01 dB;
    the low-offset OTA's offset per threshold gradient, at the solvers' noise,
    from 0.074 to 0.091 µm), none between passing and failing, and the three
    qualification tables are as they were.
10. **A sweep's DC currents simulated once**: a DC state's terminal currents
    depend on the schematic and the use, not on the layout, so a sweep can share
    one cache of session results across its variants, keyed by each request's
    digest, and a sweep of widths, which `em` exists for, simulates them once
    rather than at every variant. The symmetry column, whose calibration
    simulates the typical state, gains too. It is the alternative to a flag that
    leaves `em` out of a sweep, which it rejects: the flag would leave unchecked
    the search that narrows a supply, which the check exists for. An activity's
    currents depend only on the schematic and the use too, so the same cache
    covers its transients, a comparator variant's 60, about 12.5 minutes of CPU
    on sky130A before commit 69ae9a662 (step 5). Its gain was to be measured,
    now that Ledare loads a corner's sections alone (commit 69ae9a662) and
    simulates a corner's supplies in one session (step 9). **Built** (commit
    a80b076b3): a sweep's variants share their sessions' results through a
    directory of the run's own in its output, each under its request and its
    models, which `preparation.local` and `_Simulator` read
    (ledare/sim/session_cache.py, outside the kernel's closure); variants
    checked at once take their requests from different places and read each
    other's; and the spec after layout simulates alone (decisions/specs.md, "A
    sweep's variants share their sessions' results within a run, ..."). Decided
    on its design: a cache of the sweep's own, not its sessions as Bazel
    actions, through a nested build (the server lock would serialize the
    variants, the requests would have to be written into the workspace, and its
    results still wouldn't reach the suite's pools); one a run, not kept across
    runs, its directory the run's alone, with a lock on the output that refuses
    a second run into it; bounded and best-effort, so that it never fails a run,
    which needs no flag to turn it off as its results are the same bytes; the
    spec after layout left out, at its call; and turned on by the sweep for each
    variant, never by an environment variable that could reach an action. On
    sky130A with step 9, at four workers, against step 9 alone: the power
    switch's three wire widths, every test, 34 s rather than 43 at the default
    `--jobs` (3) and 90 s rather than 117 at `--jobs=1`; the current DAC's three
    `vss` widths, `--tests=test_area`, 23 s rather than 37 and 56 s rather than
    98, its DC states and its calibration's Monte Carlo read; at `--jobs=1`, the
    StrongARM's two places of its inputs' pins, `--tests=test_area`, 131 s
    rather than 140, its 60 transients read but its networks over their periods,
    which a variant's layout changes, solved again; each report the same bytes.
    Variants checked at once walked one order of requests at first, which made
    them wait in lockstep: the DAC's sweep took 5 % less at `--jobs=3`, which
    taking them from each variant's own place made 38 %. Before step 9, as a
    prototype measured them at `--jobs=1`, the same sweeps took 257, 168 and 139
    s, and 189, 81 and 128 s with a shared cache.

Later, if a block needs it: the current that charges each net's wiring
capacitance in a transient, spread over its metal by area (the schematic's
devices don't draw it).

## Decisions

The user decided these on the proposal; each is recorded in decisions/ when its
step is built.

01. **A spec answers two questions about its circuit**: `@operating_point` (one
    or more, one typical) or `no_operating_point="why"`, and from step 5
    `@activity` or `no_activity="why"`; one that leaves either unanswered fails
    when its class is defined. The hooks are declared, a hook with a decorator
    on its method and a refusal with a keyword of the class statement, never
    found by overriding a method or by a name, and as a spec derives from `Spec`
    directly, none is inherited. Both refusals stay, so that a block that is
    biased and also switches hard, as a charge pump is, can't skip the activity
    question. *Rejected:* overriding `Spec.operating_point` (a misnamed override
    is a new method that nothing calls); the hook refusals in BUILD.bazel (they
    describe the circuit); dropping the refusals for an opt-out alone (a block
    checked at DC only, with nothing saying that it doesn't switch); inferring
    switching from `CLOCK` ports (a charge pump's `UP` and `DN` are signal
    ports); the refusal as a class decorator, `@no_operating_point("why")`
    (Python applies it after `__init_subclass__`, which then needs frame
    inspection to see it; commit f06fa416f first built it so, and the user chose
    the keyword) ([Hooks that a spec declares](#hooks-that-a-spec-declares)).
02. **A target opts out of the check by naming it, with a reason, in
    BUILD.bazel**: `no_electromigration_check = "why"` on `ledare_block` and
    `ledare_variant`, a plain string, which the test requires where the spec
    refuses both hooks and refuses where it declares one, reporting "unchecked:
    <reason>". Excusing the check is a fact of the use, and whether the check
    has anything to read is the same on every PDK. *Rejected:* the two refusals
    alone as the opt-out (nothing there says that the check is off); an opt-out
    keyed by PDK (one string repeated, or inconsistent); the opt-out in the
    spec, `no_electromigration_check` in its class statement (the spec can't
    tell one use from another) ([The opt-out](#the-opt-out)). *Its form
    replaced* by signoff.md's decision 1 (commit 5e1222aae):
    `unchecked = {"electromigration": "why"}`, a key of the attribute in which a
    target names every check that has nothing to read; the rest stands.
03. **SKY130's source: the standard cells' tech LEF, read per cut, at its 90 °C
    only**, the only set with vias, recorded as of undocumented origin, with the
    LEF format's per µm² and what the per-cut reading rests on. A use on sky130A
    states 90 °C, its comment saying that it is the only temperature that
    SKY130's source covers, and a hotter use fails ("no source covers ...").
    *Rejected:* a column derived to 125 °C with GF180's Ea and n (an
    extrapolation); Edwards' estimates (no vias, no temperature)
    ([SKY130's source](#sky130s-source)).
04. **The temperature is a requirement of each use**, a
    `ledare.Electromigration` field of each block's requirements, found by its
    type, which a family of blocks shares through a `.bzl` constant; today's
    uses state 125 °C on gf180mcuD and 90 °C on sky130A. It is where the use's
    chip runs for its lifetime. *Rejected:* a fixed 125 °C in the check; the
    temperature in the descriptor or in `@operating_point` (it is the use's).
05. **The supplies are the use's too**, in the same message, as fractions of the
    nominal supply as `supplies()` takes them, with a comment giving their
    source, shared like the temperature; a missing range fails, as a missing
    temperature does. The corners are all that the check chooses: every corner
    that the PDK's models define, as a use can't choose its die's. *Rejected:*
    `pvt`'s 0.9 to 1.1 applied by the check (a framework constant that no one
    names); the union of the supplies at which the spec tests (chosen per test
    for what each measures, and no operating range)
    ([The temperature and the supplies](#the-temperature-and-the-supplies)).
06. **A shortfall fails the block**, unless the block lists it with why and an
    `at_most`, as the matching test treats its rules: a wire that wears out is a
    design error, as the folded cascode's README calls its least-width straps,
    and a report alone rewards no width. Step 2 lists the Miller OTA's.
    *Rejected:* a report that fails nothing; entries without a bound (a listed
    shortfall could grow unseen) ([The check](#the-check)). *Its form replaced*
    by signoff.md's decision 1 (commit 5e1222aae): an entry of
    `known_violations`,
    `{"gf180mcuD": {"electromigration": {"vdd: m3": {"at_most": 2.8, "why": "..."}}}}`,
    where it was `known_overcurrents`, by net, then layer.
07. **The current leaves at each pin alone, at its ends and middle, and at all
    pins joined**, as a parent may join a strap anywhere and the folded
    cascode's arithmetic assumes one strap (its `vss` straps: 0.62 mA per µm,
    against 0.52 at a pin's middle and 0.27 with both joined). *Rejected:* each
    pin's middle only; every pin joined; a place stated by the block
    ([Where the current leaves](#where-the-current-leaves)).
08. **The metals and cuts that no source limits are reported as unchecked**,
    with their worst values: SKY130's `li`, its contacts and `capm`, GF180MCU's
    `capm`. *Rejected:* borrowing a neighbour's limit
    ([The quantities](#the-quantities)).
09. **The check takes the worst of the descriptor's typical, high and low
    resistances**, and a corner that a source doesn't bound is data in the
    descriptor, not a case in the check's code: GF180MCU's tech file gives every
    cut 0 Ω at its low corner, which reads as no bound, so gf180mcuD's
    descriptor states each cut's typical value there, with a comment saying so,
    and a PDK with a real low corner states it. Within those sets the folded
    cascode's `vdd` landing moves from 0.77 to 0.92 of its limit. *Rejected:*
    the typical set alone (a split that the process varies, SKY130's `via1` from
    2.0 to 15 Ω); the tech file's 0 Ω (no bound, and the folded cascode's
    landing at 1.15 of its limit for it); a special case in the check
    ([Over a net's drawn metal](#over-a-nets-drawn-metal),
    [In the descriptor](#in-the-descriptor)).
10. **The check finds `ledare.Electromigration` by its type**, among the
    top-level fields of the use's requirements message, never by a field's name;
    two such fields, none on a target that doesn't opt out (decision 2), and one
    that the use's file doesn't set (`HasField`) are errors that name the
    target, the PDK and the field. *Rejected:* a fixed field name (a misspelling
    would turn the check off); an `electromigration` attribute of `ledare_block`
    and `ledare_variant`, by PDK (a use's requirements in two places, away from
    the files that comment each value's source)
    ([The temperature and the supplies](#the-temperature-and-the-supplies)).
11. **A child's use states at least its parent's temperature**, which the
    parent's children test checks (`cooler`, beside `misplaced`), naming both
    targets; a child whose target opts out (decision 2) is exempt, and so is
    every child of a parent whose target does; supplies are checked where a
    child's supply port joins its parent's supply net directly, the child's
    range covering the parent's. *Rejected:* no check; inheriting the parent's
    temperature; checking supplies between every child and parent
    ([The check](#the-check), "A child's temperature, decided").
12. **Each net's metal is a finite-volume mesh, and a wire is held to its limit
    at its cross-sections** (decided on commit 2af4ac56d, step 2). The limits
    are average current per µm of drawn width, linear in the width, so the check
    compares the current through a whole cross-section of a net's metal on a
    layer, a maximal span of its union along a grid line from edge to edge, over
    the span's length: for a straight wire, I/W. The union is meshed on the
    metal's own edges, refined within bounds of size and aspect, each cell a
    node, neighbours joined by the sheet resistance times their distance over
    their shared edge. A cut or a contact joins the cells that it overlaps, a
    contact on diffusion, a tap or poly being a node of its own where the
    current enters, and a pin the cells that hold its middle and either end, not
    every cell under it, which would short a strap that it covers; cuts are held
    to their limit per cut. Two shapes that overlap only at a corner, staggered
    along both axes, fail where the diagonal across their overlap is narrower
    than either: the metal narrows to it, between the union's two concave
    corners, and no cross-section crosses it; the check would measure the
    diagonal once a block needs one. *Rejected:* each rectangle whole (overlaps
    become parallel wires and halve the current, hiding the Miller OTA's 1.98
    behind 0.99); cutting a shape under wider ones (it misses offset overlaps);
    slabs along a fixed axis (orientation- dependent: 17.5 % and 11.4 % off on
    the power switch's `vdd` `m1` and the Miller OTA's `x` `m1`); the axis per
    region (it chops regions with wide wires both ways); a hybrid of the two
    (two special rules for two failure modes); the density at a point (it peaks
    at corners with the mesh, which the rules don't mean); measuring a corner
    overlap's diagonal now (no layout draws one)
    ([Over a net's drawn metal](#over-a-nets-drawn-metal)).
13. **Poly joins nothing**, as diffusion and taps don't: a contact on it is a
    node of its own, as no DC current flows through a gate. *Rejected:* the
    probe's contacts on a poly shape joined (it could short two pieces of metal
    through a gate at 0 Ω).
14. **A block without a spec opts out of the check** (decision 2), as the rule
    is that an opt-out names the check, with a reason, wherever it has nothing
    to read (the DAC comparator).
15. **The currents into what no pin or contact leads out of balance within 0.1 %
    of their sizes**, at each state the sum of the sizes of the devices'
    currents into it at that state, or the test fails: a numerical check that
    the simulated currents balance, not a design limit.
16. **sky130A's MIM top plate has SkyWater's RSCAPM**, 5.8 Ω a square, 4.8 to
    6.8, of its device details, which its Magic tech file doesn't give, cited
    where the descriptor sets it.
17. **A listed shortfall is fixed in its block, or recorded as a gap in Ledare**
    (decided on commit 2af4ac56d): the block's listing holds a shortfall until
    step 7 changes the block's layout to fix it, as a wire that wears out is a
    design error (decision 6), and keeps one only where nothing the block can
    state fixes it, which framework_feedback.md then records. *Rejected:* an
    entry kept for good within its bound (a block that ships a wire that wears
    out).
18. **A current that reverses is held as the PDK's source holds it** (decided on
    step 5, commit c91ee027e): on GF180MCU, as its manual says, to the
    bidirectional limit by the average over the direction with the higher peak,
    and a current pulsed always in one direction to the unidirectional limit by
    its time average; GF180MCU gives no RMS figure. On SKY130, whose LEF gives
    no bidirectional figure, each direction's average to the steady
    (unidirectional) figure, and the RMS to the LEF's RMS figure: there is no
    reversing figure, so the steady one is the conservative bound, and the LEF
    does give an RMS figure. *Rejected:* a SKY130 bidirectional figure derived
    from another source's ratio (no source gives one); the RMS alone on SKY130
    (its average limit holds a current that reverses rarely)
    ([The quantities](#the-quantities)).
