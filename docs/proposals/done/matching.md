<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: declaring how well devices must match, and checking layouts against it

The implemented schematic declaration API is now [intents](../../intents.md).
Matching presets expand into separate geometric and electrical requirements;
structural symmetry no longer implicitly requests parasitic equality. Earlier
API sketches and measurements below remain design history. This migration does
not introduce fitted coupling budgets, behavioral contracts or diagnostics.

Status: steps 1 to 6 are implemented. Matched groups declare explicit geometric
and electrical requirements through `intents=` and matching presets, which
validation checks; `ledare/layout/fingers.py` recognises a cell's transistor
fingers from its shapes; `ledare/signoff/matching/matching.py` measures the
geometric rules of each group from them, in a test per block and PDK,
`:<block>_<pdk>_matching`, with a sweep column; every block whose transistors
must match declares its groups, says in its README why each has its level and
what its layout meets, and lists what the layout falls short of; and the
symmetry test compares the members of groups of MOSFETs by the parasitic rules,
at the operating point that the spec names. `known_mismatches` lists the rules
of either kind that a block's groups fall short of. A plan states dummy fingers
at a row's ends (`Transistors.dummies`, `row(..., dummies=1)`), which the
library draws tied to the row's bulk and the layout reports in its cell, for
LVS, the names check and the fingers; the mirror bank chooses them in place of
its schematic dummy MD, and the other blocks' `known_mismatches` say what they
would cost them ([Step 6 as built](#step-6-as-built)). Their decisions are in
[decisions/](../../internal/decisions): in schematics.md, "Matched groups say
which parts must match, and how well, by a level" and the two after it; in
verification.md, "A cell's transistor fingers are recognised from its shapes",
"A layout's matched groups are measured by a test per block and PDK, from the
drawn cell" and the two after it, "The symmetry test compares the members of
matched groups, by their wiring at the block's operating point" and "The
symmetry test reads the parasitic rules of `known_mismatches`, and the matching
test the others"; in specs.md, "A spec names its block's operating point"; in
rows.md, "A row's dummies are a statement of its declaration"; and in blocks.md,
"Blocks declare their groups at the levels their targets ask for, and list what
their layouts fall short of, each with why" and "The mirror bank's dummies are
the rows'". Step 7, gates clear of columns, isn't built and won't be: the
keep-out is groups.md's step 10, a group whose columns are clear, which is built
(commit 13ce59872), so that there is one keep-out, on a group. The rest is a
proposal; [Steps](#steps) says where the implementation differs from it.

It builds on [layout_coverage.md](../../layout_coverage.md) (commit 608ac3853)
and on the rows plan of [rows_scaffolding.md](rows_scaffolding.md) (commit
d8808d15f), whose steps 1a and 1b are merged (commit a47703430, commit
d424bbe74) and whose step 1c, plans that blocks can edit, is to come. When a
step below is merged, its decision goes into
[decisions/](../../internal/decisions) and this file is updated. The
measurements are of `main` at 7d00ab1 and of the folded cascode of the open
commit e3aa89cb5, made by scratch probes that the
[appendix](#appendix-the-probes) describes. The code that the Summary and the
Background describe as today's is `main` at 7d00ab1, before step 1: since step
1, groups have a level that validation checks, and `netlist.match` needs it;
since step 5, the symmetry test compares the members of groups of MOSFETs by
their parasitics.

## Summary

A schematic says today which parts are each other's mirror image (`symmetric=`,
`mirrored=`), and the symmetry test checks that the layout gives the mirror
images of nets the same parasitics. Nothing says which devices must match beyond
that, or how well, and nothing checks what matching asks of a layout.
layout_coverage.md finds that 8 of the 17 matching techniques have no check at
all, that `netlist.match` records a `MatchGroup` that nothing in the layout or
the checks reads, and that nothing in Ledare tells a common-centroid layout from
a plain pair. The stress-test blocks say the same in their findings: the engine
and the checks aren't told how well pairs must match, or against what (commit
e50b94e83, Commit 519cf51f0, commit e3aa89cb5), or which nets are sensitive
(commit 7d00ab13a).

This proposal adds:

- **Matched groups with a level.** `matching={("M1", "M2"): "precise"}` in
  `@schematic`, or `netlist.match("M1", "M2", level="precise")`: two or more
  devices that must match, built of one unit (one finger width and length, so
  that their ratio is their numbers of fingers), at one of three levels named as
  Hastings names his grades of matching: minimal, moderate or precise. Here a
  level is a set of layout techniques, not a mismatch. `MatchGroup` gets the
  level; variants that share a schematic but not a target (the OTA's) set theirs
  through their parameters. Symmetric and mirrored pairs stay as they are: they
  say what is whose mirror image, which the symmetry test needs, and a group
  says how well its members must match, however they are arranged.
- **The rules each level switches on**, sorted by how Ledare can check them:
  from the drawn cell's geometry against the schematic, which a new test checks
  in seconds without extraction; from the extracted parasitics, which the
  symmetry test gains for what it can't compare today (members that aren't each
  other's mirror image, and the nets that mirrored pairs give no mirror image);
  and effects that no simulation here shows (gradients across the die, STI
  stress, well proximity), for which the geometric rules stand in, and for
  linear gradients now a spec's offset per unit of gradient too (gradient.md).
- **A test per block and PDK**, `:<block>_<pdk>_matching`, beside `_symmetry`.
  It recognises every finger of every MOSFET in the cell from its shapes,
  measures each group's rules, and those rules of its placed blocks' groups that
  its own shapes can change, and reports each rule's value and limit. A block
  lists the rules that it falls short of on purpose, group by group. A sweep
  shows it as a column.
- **Then the rows engine:** options of the plan (commit d8808d15f) for dummies
  at a row's ends and for keeping columns off matched gates, each first chosen
  by a block through its parameters, as commit d8808d15f's first options are;
  and the groups as intent for a solver.

On the eight blocks whose layouts have transistors that must match (29 groups,
at the levels their designers would likely declare, 48 cases over the PDKs):

- Every minimal group meets its level's rules, and no moderate or precise group
  meets its own. Only the mirror bank's unit outputs (M1 and M2), whose dummies
  are schematic devices, reach moderate, on both PDKs; the bank as a whole meets
  minimal, as its end units' diffusion lengths are 30 % from its centre units'.
- What falls short is the same few things: no dummies at the ends of the matched
  rows (in every block but the mirror bank); other nets' metal over the gates in
  15 of the 16 precise cases, 1.7 to 28 % of the gate area, as the rows ran
  columns, and every port's pin, across every row, when these were measured
  (before commit 2a727628a let pins stop at an edge); no common centroid for the
  plain pairs that the StrongARM and the double tail draw instead of quads (4.6
  and 3.9 µm apart on SKY130); opposite current directions in mirrored pairs of
  single fingers; and unequal diffusion lengths in the ratioed mirrors (the
  current mirror's members 68 % apart on SKY130, the bank's 30 %).
- The check tells the low-offset OTA's quads (centroids 0 nm apart) from the
  plain pair at its sizes (20.2 µm apart on GF180MCU, 84.5 µm on SKY130), which
  its spec, Monte Carlo and the symmetry test pass alike on GF180MCU (commit
  519cf51f0).
- SKY130's models have the length-of-diffusion (LOD) terms of STI stress, but no
  netlist gives a transistor its SA and SB. Given those the rows draw, the
  models would move the current mirror's ratio by −5.8 % at tt (its limit is ±10
  %), and still by −1.5 % with a dummy at each end of its row; and the mirror
  bank's end-unit outputs by −1880 ppm against the reference, about six times
  the most that its wiring moves an output post-layout on SKY130 (+304 ppm,
  Commit e50b94e83).
- The wiring's drops in the mirrors, at their currents, are at most 28 % of the
  drops rule's limit, a tenth of the random spread of the members' gate voltages
  (the mirror bank's sources on SKY130: 21.4 µV against 76.3 µV, as step 5
  measures them).

## Background

### What a schematic declares today

Three intents (`Intent` in `ledare/circuit/circuit.proto`), "intent that layout
and lints act on":

- **Symmetric pairs** (`symmetric=`, `Netlist.symmetric`, `SymmetryPair`): parts
  that are each other's mirror image in a symmetry of the circuit, which
  validation checks (`ledare/circuit/symmetry.py`).
- **Mirrored pairs** (`mirrored=`, `Netlist.mirrored`, `MirroredPair`): two
  alike parts that a layout mirrors to match them in a circuit that isn't
  symmetric about them, such as an OTA's current-mirror load, whose diode is on
  one side. They give mirror images only to the nets that they map to one net
  (`symmetry.partial`).
- **Match groups** (`Netlist.match`, `MatchGroup`): "devices or instances that
  must be matched", two or more. Validation checks only that there are two and
  that they exist (`validate.py`); canonicalisation sorts them (`canonical.py`);
  nothing else reads them. The capacitor array (`blocks/cdac/cdac.py`) and the
  voltage divider (`blocks/voltage_divider/voltage_divider.py`) declare one
  each.

decisions/schematics.md gives the groups their meaning in its entry on mirrored
pairs, where it rejects a `MatchGroup` of two as a mirrored pair: a group "still
says only that parts must be matched, arranged however the layout likes". None
of the three says how well.

### What the checks see

The checks that bear on matching (layout_coverage.md, "Reading the table"): DRC
and LVS, which compare connections and sizes (netgen drops the junctions' areas
and perimeters and takes a MOSFET's source and drain as interchangeable); the
symmetry test, which compares each capacitance and resistance of a net with its
mirror image's, within 0.01 fF plus 1 % and 1 Ω plus 2 %, for the nets that the
pairs give an image; the spec on the extracted netlist, which sees a parasitic
only through what it measures; and Monte Carlo, random mismatch per device (per
finger after extraction), without gradients. A rows picture with an axis must
mirror the declared pairs (`Layout._check_pairs`). The only test of a
placement's geometry is the capacitor array's
(`blocks/cdac/cdac_placement_test.py`), and it checks the placement's grid of
names, not the drawn cell.

So a group's members that aren't each other's mirror image are compared by
nothing: the mirror bank's `outc` and `outd` units, each its own mirror image
(commit e50b94e83); nor are the nets that mirrored pairs give no mirror image,
such as the OTA load's gate net `x`; and a pair drawn side by side passes
everything a quad passes.

### What the stress-test blocks found

| Finding | Block | What it says |
| -- | -- | -- |
| commit 09d0bf6fe | StrongARM | A picture can't say dummies; the mirrored latch's single fingers conduct in opposite directions |
| commit e50b94e83 | Mirror bank | `outc`'s and `outd`'s units' sources are 46.6 and 48.2 µV apart, the reference's 10.4 µV above those two's mean, and `outd`'s gates 6.0 µV above the reference's (GF180MCU), from the wiring |
| commit e50b94e83 | Mirror bank | `outd`'s columns run beside `ibias`'s, the gate of every unit, over 31 µm |
| commit e50b94e83 | Mirror bank | Nothing checks the matching: the centroids are at the middle because the picture happens to make the rows' heights symmetric; end units have 9.0 µm of diffusion beyond their outer gates, centre units 26.0 µm |
| commit 7d00ab13a | Double tail | The symmetry test can't see one net coupling unequally to a pair's two nets |
| commit 7d00ab13a, commit 519cf51f0, commit e3aa89cb5 | Double tail, OTAs, folded cascode | No dummies; what they are for can't be simulated |
| commit 7d00ab13a | Double tail | Mirroring reverses a single finger's current, and the rows don't warn of odd finger counts in mirrored pairs |
| commit 519cf51f0 | Low-offset OTA | No check sees whether a picture matches as the target needs: the plain pair passes the spec, Monte Carlo and the symmetry test as the quads do |
| commit e3aa89cb5 | Folded cascode | A mirrored pair is a common centroid in one mirrored row only as ABBA BAAB, and nothing says so |

The findings are those of the blocks' READMEs on `main` at 7d00ab1
(`blocks/<block>/README.md`), and commit e3aa89cb5's of its README at
`t3code/folded-cascode` 7f417dd.

## Goals and non-goals

Goals:

- **Intent in the schematic, in designers' terms.** Which devices must match, in
  what ratio and how well, said once beside the circuit, as symmetry is.
- **Checked as a test.** Every rule a level switches on is measured, with its
  value and limit, on every PDK, by a test that runs in seconds.
- **Grounded in the layout as drawn.** The geometric rules read the cell's
  shapes, flattened, so they check any layout: rows, raw shapes, blocks of
  blocks, and what a parent draws over or beside its blocks' groups.
- **Nothing drawn changes until a block chooses it.** Declaring a group draws
  nothing differently; options in the rows engine come unused first.

Non-goals:

- **Sensitive nets and aggressors.** The findings ask for that intent too
  (commit 09d0bf6fe, commit e50b94e83, commit 7d00ab13a): which nets swing,
  which must stay quiet. It has the same shape (a declaration in the schematic,
  checks, then the generator), and is left to a proposal of its own,
  [coupling.md](../coupling.md).
- **Choosing the picture.** Whether a pair is a quad stays the designer's
  choice; the test says whether the choice meets the level.
- **Matching targets in millivolts or percent.** The spec states those and Monte
  Carlo checks the random part; see [Rejected](#rejected).
- **The chip's part:** stress across the die, heat from other blocks, where on
  the die a block goes.

## Declaring what must match

### Matched groups

A **matched group** is two or more parts of one module that must match: MOSFETs,
resistors or capacitors of one kind, or instances of one module. Its members are
**unit devices**: MOSFETs of one cell (device type), with one finger width and
one length; resistors or capacitors of one cell, width and length. A member is a
whole number of units (a MOSFET's fingers times its multiplier, a passive's
multiplier), so a group states a ratio as well as a match: the OTA's tail M5 is
`tail_ratio` units of the bias diode M6, the mirror bank's M0 to M4 are 2 : 2 :
2 : 4 : 8. A part may be in more than one group, at different levels: the folded
cascode's sinks M3 and M4 match each other precisely, and their diode MB1
matches them moderately.

```python
@schematic(
    parameters=OtaParameters,
    ports=[...],
    drawing="""...""",
    mirrored=[("M1", "M2"), ("M3", "M4")],
    matching={
        ("M1", "M2"): "moderate",  # the input pair
        ("M3", "M4"): "moderate",  # the load
        ("M6", "M5"): "minimal",  # the tail mirror, 1 : tail_ratio
    },
)
```

and in code, `netlist.match("M1", "M2", level="precise")`. `mirrored=` and
`matching=` say different things and both stay: a mirrored pair is two parts
that the layout draws as each other's mirror image, which tells the symmetry
test which nets to compare; a group says how well its members must match,
however they are arranged. A group of two needn't be mirrored (the current
mirror's `M2 M1 M2`), and a mirrored pair needn't be in a group.

Variants that share a schematic generator but not a target need levels of their
own. The OTA's `ota`, `ota_fast` and `ota_low_offset` all use `ota:ota`, and the
low-offset one's input pair and load are to be precise where the others' are
moderate: a low offset is its target (commit 519cf51f0). So `matching=` may also
be a function of the parameters, as `@generator`'s `ports=` may be, and such a
family states its levels in its parameters: for the OTA, a level for the pair
and one for the load in `OtaParameters`, set to precise in
`parameters/ota_low_offset/`. Levels in the parameters are part of the module's
content, as its sizes are. Giving them beside the spec in `ledare_block` instead
was rejected with step 1 (decisions/schematics.md, "Matched groups say which
parts must match, and how well, by a level"), and step 4 made the OTA's fields
of `ledare.MatchGroup.Level` (decisions/schematics.md, "A family's levels are
fields of its parameters").

### Levels

Hastings (*The Art of Analog Layout*) grades matching as minimal, moderate or
precise by the mismatch that each achieves, in percent or millivolts, and gives
the layout techniques that achieve it; other texts give the same techniques by
degree. Here a level is the set of techniques, not the mismatch: a layout can be
checked for the techniques it uses, but not against a mismatch without a model
of what the layout does to it (see [Rejected](#rejected)). Which techniques each
level asks for is Ledare's own list, from those of layout_coverage.md, and its
tolerances are Ledare's, from the measurements below, not a book's. Each level
asks for everything the one below it does.

| Level | For | Asks of the layout |
| -- | -- | -- |
| minimal | Devices whose mismatch is a small part of the block's error: bias and tail mirrors, cascodes, switches | Unit devices drawn alike, gates in one direction, next to each other |
| moderate | Mirrors that set ratios, loads, latches, switches whose mismatch is a fair part of an offset | Also: interdigitated or common centroid, the same current direction, dummies at the ends, the same diffusion lengths, the same metal over each member |
| precise | Input pairs of comparators and low-offset amplifiers, references, a DAC's current sources and capacitors | Also: a common centroid whose members have equal second moments (a quad, or ABBA BAAB in one row; a one-row ABBA is moderate's), a compact array, the same well edges, no unrelated metal over the gates |

Which level a group gets is the designer's judgement of how much its mismatch
matters, and the "For" column gives the usual answers; the spec's Monte Carlo
tests stay the measure of the random part of it. Most rules are geometric
because nothing here can simulate what they are for (see
[Not yet at all](#not-yet-at-all)). Each rule has a tolerance, given with it
below, chosen from the measurements so that the arrangements that do what the
rule is for pass and those that don't fail, and stated in the rule's own terms
(micrometres, a fraction of the gate area), not in terms of an offset that the
rule can't predict. The drops are an offset at the block's current, which their
rule can compute, so their limit is in volts.

### Validation

`validate.py` checks, beside what it checks today (two members or more, each a
part of the module):

- the level is set to minimal, moderate or precise; unknown numeric enum values
  are rejected too;
- the members are of one kind: all MOSFETs, all PDK resistors, all PDK
  capacitors, or instances of one module;
- MOSFET members have one polarity, cell, finger width and length; passive
  members one cell, width and length;
- no two groups have the same members.

Members of a group needn't be in a pair, or the same size: a ratio is what makes
a mirror a mirror. The checks scale per unit (below).

### What to do with `netlist.match`

Keep it, give it a level, and make the checks read it:
`Netlist.match(*members: str, level: Level)`, the level keyword-only and
required, `Level = Literal["minimal", "moderate", "precise"]` as commit
d8808d15f's plan types are literals, and in `circuit.proto`:

```proto
// Devices or instances that must match, at a level (see
// docs/proposals/done/matching.md): two or more parts of one kind, each
// a whole number of one unit.
message MatchGroup {
  // Sorted.
  repeated string members = 1;
  Level level = 2;

  enum Level {
    // Invalid: a group says how well its members must match.
    LEVEL_UNSPECIFIED = 0;
    MINIMAL = 1;
    MODERATE = 2;
    PRECISE = 3;
  }
}
```

`MatchGroup` already means what a matched group is, and decisions/schematics.md
has recorded that meaning; a new message beside it would leave two ways to say
that parts match. The level is required because a group without one says nothing
that a check can act on. The two blocks that declare a group get theirs in the
same MR: the capacitor array's units precise (a common-centroid array whose
ratios set the DAC's linearity), the divider's resistors moderate. So do the
tests that build groups without one: `layout_test.py`'s
`test_match_groups_are_no_mirrored_pairs`, `schematic_test.py`'s
`test_match_groups_are_no_pairs`, and the `MatchGroup` of `circuit_test.py`,
which would otherwise be a "no level" problem.

Intents are part of a module's content hash, so a block that declares or changes
a group gets a new module name. Its cells are named after it, so its golden
entries' hashes change, while their numbers of shapes, pins and cells and their
bounding boxes stay as they are (layout.md, "Changing what layout code draws").

## The rules

### From the drawn cell's geometry

**Fingers from the cell.** The check reads the cell as the layout generator drew
it, flattened with its instances (`Cell.flat`), not the rows engine's own
account of what it drew. `cell.proto` already says how a transistor is drawn:
diffusion under a gate has no net. So a **finger** is a `diff` shape without a
net; its gate is the net of the `poly` shape that crosses it, past the diffusion
on two opposite sides, which gives the gate's direction; its source and drain
are the nets of the `diff` shapes that abut it on the other two sides; and its
device is the schematic MOSFET with that gate and those two nets, or a dummy
that the layout reports, as it reports the rows' own since step 6 (see
[the rows engine](#the-rows-engines-generator-and-plans)). Two parallel devices
on the same three nets can't be told apart (LVS merges those of one cell and
length too), and the check says so rather than guess. The probe found every
finger of every block and alternative picture below, as many per device as the
layout drew, in at most 7 ms per layout (the folded cascode's 178 fingers among
5300 shapes).

From the fingers: a member's **centroid** is the mean of its fingers' centres,
weighted by their gate area; its **diffusion** is the run of diffusion its
finger is in, and SA and SB are the distances from the gate to the run's ends;
its **well edges** are the edges of the `nwell` shapes near it, whether it is in
the well or beside it. The group's **array** is the bounding box of its members'
channels. Rules compare members per unit, so a ratioed group is compared finger
for finger.

| Rule | Level | What it measures | Limit, and why |
| -- | -- | -- | -- |
| Unit devices | minimal | Every finger of every member is drawn with one channel width and length | Exact. LVS adds up the widths of parallel fingers (`parallel {w add}` in both PDKs' netgen setups), so it passes fingers drawn unequal |
| Gate direction | minimal | Every member's gates run one way | Exact. Rows draw every gate along y, and a block placed a quarter turned turns all of a group's gates alike, so this is for raw shapes |
| Distance | minimal | The members are joined: linking every two members whose nearest fingers are within the limit of each other links them all | 20 µm between nearest fingers. Not derived from a gradient, which nothing here models: a default that catches members drawn apart by mistake, whatever their size. Members drawn side by side pass however wide they are: the low-offset OTA's plain pair, its centroids 20.2 µm apart on GF180MCU, has its nearest fingers 0.52 µm apart. The minimal groups measured have theirs 0.28 to 5.0 µm apart |
| Current direction | moderate | Every member has the same fraction of its fingers with its source on one side (left, for gates along y) | Exact. Source and drain sides differ in a real process (an angled implant's shadow), which no model here has |
| Interdigitation | moderate | The members' centroids are within 0.4 of the group's extent (between its outermost fingers' centres) of each other, along x and along y | 0.4, clear of both what interdigitating gives and what side by side does, so that no picture's verdict turns on rounding. With k fingers a place at one pitch, ABAB's centroids are k pitches apart over an extent of 4k − 1: a third for one finger a place, 2/7 for two, towards a quarter. A break in the diffusion between neighbours that can't share it, or an axis, makes it less (0.26 to 0.29 measured). Side by side, with N fingers each, N/(2N − 1): half or more (0.52 or more measured) |
| Dummies | moderate | Every finger of every member has a gate beside it on both sides, in the same diffusion | None at a diffusion's end. A dummy, or another device's finger, serves |
| Same diffusion lengths | moderate | Each member's mean, over its fingers, of 1/(SA + L/2) + 1/(SB + L/2), the quantity by which BSIM4's stress model shifts threshold and mobility | Within 2 % of each other. The current mirror's members are 68 % apart on SKY130, which its models turn into −5.8 % of the ratio; with a dummy at each end of the row, 30 % and −1.5 %; with two, 18 % and −0.65 % ([below](#sti-stress-lod-on-sky130)) |
| Same metal | moderate | For each metal layer, the fraction of each member's gate area under metal of any net | Within 1 % of the gate area of each other |
| Common centroid | precise | The members' centroids coincide, along x and along y | 10 nm, two steps of both PDKs' 5 nm grid: the rows draw common centroids exactly (every quad, ABBA BAAB and the mirror bank's array measured below 0.5 nm) |
| Dispersion | precise | For each member, M_xx and M_yy: the mean over its fingers of (x − x̄)² and of (y − ȳ)², about the group's centroid (x̄, ȳ) | Within 5 % of the group's mean squared distance from its centroid. A gradient's quadratic terms a·x² + b·y² change each member by a·M_xx + b·M_yy, so members with equal moments see the same. In a one-row ABBA of one finger a place, M1's M_xx is 2.25 pitch² and M2's 0.25, against the group's 1.25: 160 % apart (as measured). In ABBA BAAB both are 5.25 |
| Compactness | precise | Nothing but the group in its array: no finger of another device in it, other than dummies and the members of the groups that share a member with this one (the mirror bank's other units, around its unit outputs); and no empty gap wider than the limit between neighbouring fingers of the array in a row, or between its neighbouring rows | 5 µm. The arrays measured have their rows at most 4.03 µm apart (a channel of tracks between them) and their fingers at most 1.18 µm. The low-offset OTA's input quad with the tail's row between its halves has the tail in its array and its rows 9.07 µm apart |
| Same well edges | precise | For every member, in a well or beside one, the mean over its fingers of a sum over the n-well's edges within 20 µm of (1 µm / d)², d the distance from a point of the finger's channel to the edge, averaged over the channel: an edge weighted as BSIM4's well-proximity model weights it (its SCA, with a reference distance of 1 µm) | Within 0.01 (one edge 10 µm away) plus 2 % of the larger |
| No unrelated metal | precise | The fraction of any member's gate area under metal of nets other than its own terminals' | 1 % of the gate area |

Notes on the rules:

- **A second measured ratioed array.** The
  [current-steering DAC's findings 1 to 3](../../../blocks/current_dac/README.md#layout-findings)
  separate first moments, second moments and diffusion edges: its initial
  common-centroid picture had internal diffusion breaks beyond the end dummies'
  reach; the corrected picture meets the dummies rule but still has unequal
  second moments and diffusion lengths. Its precise intent and individual
  shortfalls stay explicit. The measured linear-gradient benefit does not
  establish quadratic rejection or a stress benefit.
  [Groups steps 6 to 8](../groups.md#dac-requirements-for-steps-6-to-8) carry
  these examples into claim/helper requirements; the DAC README keeps their
  measurements and alternatives.
- **Current direction** fails a mirrored pair of single fingers, whose halves
  face opposite ways (commit 09d0bf6fe, commit 7d00ab13a), and a mirrored row
  with an odd number of fingers in a place: the OTA's `M1 M2 | M1 M2` with three
  fingers a place has a third of M1's sources on the left and two thirds of
  M2's.
- **Interdigitation** is the moderate form of common centroid. A side-by-side
  pair (`M1 | M2`) has its centroids half the group's extent apart or more, so a
  gradient along the row reaches it whole; interdigitated over two places or
  more, a third of it or less; in ABBA order, none. Along y the same limit asks
  that each member have its share of fingers in each of the group's rows: the
  folded cascode's sink diode MB1, all in one of the sinks' two rows, has its
  centroid 3.7 µm from the sinks' in y.
- **Dispersion** here means equal second moments, a narrower sense than
  Hastings's (each member's segments spread through the array). What it adds to
  common centroid is the quadratic term. A one-row ABBA (`M1 M2 M2 M1`) and the
  current mirror's ratioed `M2 M1 M2` (137 % apart) are common centroids that
  leave it, so they meet moderate's interdigitation but not precise; a precise
  pair is a quad, or ABBA BAAB in one row (commit e3aa89cb5). A single row is a
  common centroid along y trivially, so it is dispersion, not "along x and along
  y", that tells ABBA from ABBA BAAB. Dispersion leaves out the cross term c·xy.
  A cross-coupled quad puts each member on one diagonal, so the term changes the
  two members in opposite directions, and no quad of two rows cancels it; every
  quad measured has equal M_xx and M_yy and opposite M_xy. Whether precise
  should ask for it is an open question.
- **Compactness** is Hastings's fourth rule beside coincidence, symmetry and
  dispersion: the array as compact as possible, ideally nearly square, as
  higher-order gradients and stress grow with its extent. The rule asks that
  nothing else be in the array, which is what spreads an array beyond what its
  fingers need: a quad whose halves are far apart, or a row with other devices
  or empty space between its members. It doesn't ask for a square. Each member
  of a cross-coupled quad has a finger at every x of the quad and half its
  fingers in each row, so a gradient along x alone or y alone, of any order,
  changes the members alike however long the quad is; elongation leaves the
  cross terms, which grow with the array's area, not its shape. A one-row ABBA
  BAAB differs: its members' mean third moments along the row are −6 and +6
  pitch³, so a cubic gradient along the row is left, growing with its length;
  whether precise should fold long rows into quads is with the cross term's open
  question.
- **Same diffusion lengths** and **same well edges** come from the
  length-of-diffusion (LOD) effect of STI stress and the well-proximity effect
  (WPE). Neither PDK's netlists give the models what these depend on, so the
  rules stand in for a simulation (see [Not yet at all](#not-yet-at-all) for
  what SKY130's models would do with the diffusion lengths). Diffusion lengths
  are moderate's, beside the dummies, because they are the largest systematic
  effect measured, on a moderate mirror, and dummies alone don't make a ratioed
  mirror's equal. Well edges are precise's, as nothing models them. They count
  NMOS beside a well as they count PMOS in one: the p-well's implant is masked
  at the n-well's edge, so devices on both sides of it see the effect
  (layout_coverage.md's well-proximity row; the low-offset OTA's substrate tap
  row keeps its NMOS pair 1.94 µm from the load's well on GF180MCU, 1.43 µm on
  SKY130). The sum weights a near finger as the effect does, steeply: a member
  with fingers 1 and 9 µm from an edge differs from one with both at 5 µm,
  though their mean distances are equal, and two edges at a well's corner add
  up. Equal sums are what matching asks; they don't keep the shift itself small,
  as a minimum distance from the well's edge would (an open question).
- **Same metal** counts every net, the members' own too: metal over a channel
  changes its stress and the passivation of its interface, whatever the net.
  **No unrelated metal** counts the nets that aren't the member's own
  terminals', which also couple to its gate; how much they couple is the
  extracted rules' part.

### From the extracted parasitics

The symmetry test stays as it is for pairs. For groups, it gains two rules for
what it can't compare today: members that aren't each other's mirror image
(ratioed members, members each their own image), on the nets that they share;
and the nets that mirrored pairs give no mirror image, which it leaves out
today, and on which a group's members are compared even where they are a pair:
the gate net `x` of the OTAs' and the folded cascode's loads. It compares a
block's groups whether or not the block declares symmetric or mirrored pairs;
today `check.symmetry_report` compares nothing in a block without pairs, such as
the current mirror.

| Rule | Level | What it measures | Limit |
| -- | -- | -- | -- |
| The same drops | moderate | Each member's mean, over its fingers, of the potential at its terminal on each net that the members share, with every device's current at the block's operating point flowing in the net's resistors | Every two members' means within a tenth of the random σ of their gate voltages' difference |
| The same coupling | precise | Each member's drain's capacitance to each net that the members share (the gate, the source), per finger. A diode's drain is on the gate net, so a diode member is left out of the gate net's comparison | The symmetry test's for capacitances: 0.01 fF plus 1 % |

For the drops, an operating point of the block's schematic gives each MOSFET's
current: the spec names the bench and inputs of a typical point (the current
mirror's at 10 µA in, as its mismatch test runs), simulated at the nominal
condition. Each device's current flows into the net at the terminals that feed
it and out at those that draw from it, the rest at the net's pin. Gates draw
none, so a gate net carries only the diode's current, between the diode's drains
and the pin (the mirror bank's `ibias`) or the device on the other side (the
OTA's `x`, from the PMOS diode M3's drains to M1's). The devices outside the
group on the net carry their currents too. The pin, or on a net without one any
node, is at 0 V: the currents add up to zero, so the members' differences don't
depend on that node.

The limit is in volts, a fraction of the random mismatch that the spec's Monte
Carlo already covers: σ₁·√((1/n_a + 1/n_b)/2)/10 for members of n_a and n_b unit
fingers, σ₁ being the standard deviation of the difference of two units' gate
voltages at the current per finger, from a Monte Carlo of two units (100
samples). As the probe measured it, σ₁ is 5.2 and 4.8 mV (GF180MCU, SKY130) for
the current mirror's 2 × 1 µm unit at 5 µA, and 1.7 and 1.8 mV for the mirror
bank's 2 × 8 µm unit at 1.25 µA: both PDKs' core NMOS follow Pelgrom's law, at
about 7 mV·µm. An offset a tenth of the random one widens the offset's spread by
half a percent. A limit in ohms per ampere, as the symmetry test's for pairs (1
Ω plus 2 %, set from Magic's extraction asymmetry, not from an electrical
effect), would fail the current mirror's 11.1 Ω on SKY130, which at 5 µA a
finger is 55 µV, a fiftieth of its members' mismatch, and pass a group at 1 mA a
finger whose 1 Ω is 1 mV. A block whose groups have no DC operating point (the
clocked comparators) names none, and the report says that its groups' drops
weren't checked; their groups are pairs, which the symmetry test compares.

The probe's drops reproduce the mirror bank README's (see
[Measurements](#measurements)). The rules could go in a test of their own rather
than the symmetry test's; they go there because it has the extracted netlist,
the networks and their factorisation. Their shortfalls are listed with the
geometric rules' (`known_mismatches`, [below](#the-checks)), which the symmetry
test reads too.

### Not yet at all

- **Gradients** across the die (oxide thickness, doping, temperature): neither
  PDK's models have them, and simulations are at one temperature. The centroid
  and dispersion rules stand in for them. The later direction is a gradient
  model: each finger's threshold offset in proportion to its place, from the
  same fingers, as a source in series with its gate (SKY130's subcircuits take
  only `l`, `w`, `nf`, `ad`, `as`, `pd`, `ps`, `nrd`, `nrs`, `sa`, `sb`, `sd`
  and `mult`, so an instance parameter such as `delvto` wouldn't reach their
  models). A spec could then run its offset tests under gradients of a few
  directions as conditions, and say what a quad gains. The extracted netlist's
  devices carry no positions (`X0 vss.t11 iin.t7 iout.t3 ...`), so that step
  must either match extracted fingers to recognised ones or apply the offsets to
  the schematic's netlist, finger by finger. [gradient.md](gradient.md) proposes
  the model, with a spike that does both; its steps 2 to 5 built it, for linear
  gradients of threshold and current factor, with both: a spec measures its
  offset per unit of gradient (`Gradients`), and the specs of the blocks that
  its step 5 lists bound it.
- **STI stress (the LOD effect).** GF180MCU's models have it set to zero.
  SKY130's have it (`kvth0` = 9.8e-9 V·m and `ku0` = −2.7e-8 m in every bin of
  `nfet_01v8`, relative to `saref` and `sbref` of 1.04 to 3.0 µm), but no
  netlist gives a transistor its SA and SB, so no simulation shows it. The probe
  shows what it would do (below); giving each finger its SA and SB, from the
  same recognised fingers, would move LOD on SKY130 into what post-layout
  simulation sees. The diffusion-length rule stands in.
- **Well proximity**: neither PDK's models have it (SKY130's have no WPE
  parameters, GF180MCU's set `wpemod` to 0). The well-edge rule stands in.
- **Die stress and heat**: the chip's, out of scope.

## Measurements

### The groups of today's blocks

Each group at the level a designer would likely declare for its role (the levels
that the blocks chose in step 4, but for the differences that [Steps](#steps)
lists), on both PDKs where the block has parameters. "Meets" is the highest
level whose every rule passes: the geometric rules of every group, and the
parasitic ones where they were measured, on the two mirrors and on the OTAs'
load gate net `x` ([below](#the-same-drops-and-coupling)). There they pass, but
for the mirror bank's coupling at precise. The folded cascode was measured as a
scratch copy, before it was a block, without extraction; the other blocks'
moderate and precise groups are pairs whose nets the symmetry test compares.
Centroids apart are the larger of the x and y distances between members'
centroids, on GF180MCU / SKY130.

| Block | Group | Role | Level | Centroids apart, µm | Meets | Falls short on |
| -- | -- | -- | -- | -- | -- | -- |
| current mirror | M1, M2 (1 : 2) | the mirror, `M2 M1 M2` | moderate | 0 / 0 | minimal | dummies, diffusion lengths (67 / 68 %); same metal on SKY130 (3.8 against 1.9 % of the gate area) |
| OTA | M1, M2 | input pair | moderate | 15.1 / 13.7 | minimal | interdigitation, dummies |
| OTA | M3, M4 | load | moderate | 10.1 / 9.1 | minimal | interdigitation, dummies |
| OTA | M6, M5 (1 : 2) | tail mirror | minimal | 0 / 0 | minimal |  |
| preamplifier | M1, M2 | input pair, quad | precise | 0 / – | minimal | dummies, unrelated metal (9.1 %) |
| preamplifier | M3, M4 | loads | moderate | 1.6 / – | minimal | interdigitation, dummies |
| preamplifier | M5, M0 | tail mirror | minimal | 0 / – | minimal |  |
| StrongARM | M1, M2 | input pair | precise | 6.1 / 4.6 | minimal | interdigitation and common centroid, dummies, unrelated metal (1.7 / 16.7 %) |
| StrongARM | M3, M4 | NMOS latch | moderate | 1.5 / 1.0 | minimal | current direction, interdigitation, dummies |
| StrongARM | M5, M6 | PMOS latch | moderate | 0.8 / 0.5 | minimal | current direction, interdigitation; dummies on GF180MCU |
| StrongARM | M7, M8 and M9, M10 | reset switches | minimal | 3.7 and 5.3 / 1.6 and 2.5 | minimal |  |
| mirror bank | M0 to M4 (2 : 2 : 2 : 4 : 8) | the bank | precise | 0 / 0 | minimal | diffusion lengths (30 %), dispersion, the same coupling, unrelated metal (3.5 / 4.1 %); same metal on SKY130 (3.6 to 4.8 %) |
| mirror bank | M1, M2 | the unit outputs | precise | 0 / 0 | moderate | unrelated metal (2.6 / 3.3 %) |
| double tail (commit 7d00ab13a) | M1, M2 | input pair | precise | 7.0 / 3.9 | minimal | interdigitation and common centroid, dummies, compactness (the tail M0 in its array); unrelated metal on GF180MCU (28 %) |
| double tail | M5, M6 | switches | moderate | 1.6 / 0.5 | minimal | interdigitation; current direction and dummies on SKY130 |
| double tail | M7, M8 | NMOS latch | moderate | 4.0 / 2.4 | minimal | current direction, interdigitation, dummies |
| double tail | M9, M10 | PMOS latch | moderate | 1.6 / 0.9 | minimal | interdigitation |
| double tail | M3, M4 | precharge switches | minimal | 0.8 / 0.4 | minimal |  |
| low-offset OTA (commit 519cf51f0) | M1, M2 | input pair, quad | precise | 0 / 0 | minimal | dummies, unrelated metal (8.3 / 2.1 %) |
| low-offset OTA | M3, M4 | load, quad | precise | 0 / 0 | minimal | dummies, unrelated metal (9.3 / 2.3 %) |
| low-offset OTA | M6, M5 (1 : 2) | tail mirror | minimal | 0 / 0 | minimal |  |
| folded cascode (commit e3aa89cb5) | M1, M2 | input pair, quad | precise | 0 / – | minimal | dummies, unrelated metal (14.7 %) |
| folded cascode | M3, M4 | sinks, quad | precise | 0 / – | minimal | dummies, unrelated metal (8.5 %) |
| folded cascode | M9, M10 | mirror, ABBA BAAB | precise | 0 / – | minimal | dummies, unrelated metal (7.3 %) |
| folded cascode | MB1, M3, M4 | the sinks with their diode | moderate | 3.7 in y / – | minimal | interdigitation, dummies, diffusion lengths (174 %), same metal |
| folded cascode | M5, M6; M7, M8; MB3, M0 | cascodes, tail mirror | minimal | 4.7, 8.8, 0 / – | minimal |  |

The probe's centroids agree with what the StrongARM's README measured by hand:
its pair's halves 4.6 µm apart on SKY130 in the drawn picture (6.1 µm on
GF180MCU), and 7.1 µm in `M0 M1 M3 | M4 M2 M0`.

Of the 48 cases: the 14 minimal ones all pass. Of the 18 moderate ones, none
passes: interdigitation fails in 16 (all but the current mirror's `M2 M1 M2`),
dummies in 14, current direction in 7, diffusion lengths in 3 (the current
mirror on both PDKs, and the folded cascode's sinks with their diode), same
metal in 2. Of the 16 precise ones, none passes: unrelated metal fails in 15
(all but the double tail's pair on SKY130, which has only its own gates' columns
over it), dummies in 12 (all but the mirror bank's), interdigitation and common
centroid in 4 (the StrongARM's and the double tail's plain pairs, on both PDKs),
compactness in 2 (the double tail's pair), diffusion lengths, dispersion and the
same coupling in 2 (the mirror bank's bank, whose reference is centre units only
and whose unit outputs end units only, commit e50b94e83), same metal in 1 (the
bank on SKY130). Two cases reach moderate, the mirror bank's unit outputs on
both PDKs.

So what keeps the blocks below the levels they would ask for is mostly not the
pictures: every quad and the ABBA BAAB row meet common centroid, dispersion,
compactness and the well edges. It was two things that a picture couldn't say
and the rows didn't do when this was measured: dummies, which a row states since
step 6, and gates clear of other nets' columns, which a group whose columns are
clear keeps since groups.md's step 10 (commit 13ce59872); and, in the ratioed
mirrors, diffusion lengths, which dummies bring closer but don't make equal.
Some of the nets over the precise pairs' gates are those that
layout_coverage.md's "Aggressors away from sensitive nets" row worries about:
the clock's column on the StrongARM's input pair (`clk`, with `outn`, `outp` and
`vdd`, on SKY130), the latch clock `clkb` on the double tail's (GF180MCU), and
`out`, the folded cascode's aggressor, on its input pair's.

### Pictures compared

The same schematics in other pictures (scratch layout generators of the pictures
that the READMEs compare, and of the one-row arrangements that the rules tell
apart):

| Block | Picture | Pair's centroids apart, µm (GF180MCU / SKY130) | Pair meets |
| -- | -- | -- | -- |
| StrongARM | drawn, `M1 \| M2` | 6.1 / 4.6 | minimal |
| StrongARM | `M1 M2 \| M1 M2` | 3.1 / 2.3 | minimal: interdigitation passes; on GF180MCU, with three fingers a place, a third of M1's sources are on the left and two thirds of M2's |
| StrongARM | `M0 M1 M3 \| M4 M2 M0` | 9.7 / 7.1 | minimal; compactness fails too, the latch M3, M4 in the pair's array |
| StrongARM | the quad wanted | – / 0 | minimal: dummies and unrelated metal only. On GF180MCU the pair's 6 fingers can't be split between 4 places |
| low-offset OTA | its quads | 0 / 0 | minimal: dummies and unrelated metal only |
| low-offset OTA | its input quad with the tail's row between its halves | 0 / 0 | minimal: compactness fails too, the tail in the quad's array and its rows 9.07 / 7.26 µm apart |
| low-offset OTA | the base OTA's picture, `M3 \| M4` over `M1 \| M2`, at its sizes | 20.2 / 84.5 | minimal: interdigitation and common centroid, dummies; unrelated metal on GF180MCU |
| OTA | `M1 M2 \| M1 M2` | 7.6 / 6.8 | minimal: current direction (three fingers a place), dummies |
| current mirror | `M1 M2` | 4.6 / 3.8 | minimal: interdigitation, dummies, diffusion lengths (29 %); same metal on SKY130 (3.8 % of M2's gate area, none of M1's) |
| a pair of one size | `M1 M2 M1 M2`, a finger a place | 1.5 / 1.3 | minimal: interdigitation passes (0.29 of the extent), common centroid and current direction fail |
| a pair of one size | `M1 M2 M1 M2`, two fingers a place | 3.0 / 2.6 | minimal: interdigitation passes (0.29), common centroid fails |
| a pair of one size | `M1 M2 M2 M1` (ABBA) | 0 / 0 | minimal: common centroid passes; dispersion (160 %) and diffusion lengths (62 / 64 %) fail |
| a pair of one size | `M1 M2 M2 M1 M2 M1 M1 M2` (ABBA BAAB) | 0 / 0 | minimal: common centroid, dispersion and diffusion lengths pass |

The low-offset OTA's quads and its plain pair are commit 519cf51f0's comparison:
on GF180MCU its spec, Monte Carlo and the symmetry test passed the plain pair
(53.38 × 17.25 µm there, as the probe draws it too) as well as the quads, and
the matching test tells them apart by 20 µm or more. The pair of one size is the
current mirror at a ratio of 1, declared precise: 2 fingers a member, and 4 for
ABAB with two fingers a place and for ABBA BAAB. All four fall short on dummies,
and all but the first, and ABBA BAAB on GF180MCU, on the same metal. ABBA, M1's
fingers at the row's ends, is the textbook common-centroid pair, and what it
leaves, the quadratic term and the ends' stress, is what dispersion and
diffusion lengths see.

### STI stress (LOD) on SKY130

Each finger of a mirror as a device of its own, with the SA and SB that the
probe measures in the cell, and the mirror's ratio simulated with SKY130's
models at its operating point, with every finger's SA and SB and without them
(sa = sb = 0, which turns BSIM4's stress model off); the move is the ratio of
the two, so the outputs' higher drain voltage, which both have, cancels.

| Mirror | SA and SB | Ratio moved, tt / ss / ff | Limit |
| -- | -- | -- | -- |
| current mirror, M2 against M1 | M2's outer fingers 0.27 µm from the diffusion's end, M1's 2.83 µm or more | −5.8 / −5.6 / −6.0 % | ±10 % |
| OTA, the tail M5 against M6 | as the current mirror (the same sizes and arrangement) | −5.8 % at tt |  |
| mirror bank, `outa`, `outb` and `outc` against the reference | the end units' outer fingers 8.54 µm, the reference's centre units 25.11 µm or more | −1880 / −1795 / −1960 ppm | ±2 % |
| mirror bank, `outd` (half end units, half centre units) |  | −922 / −878 / −956 ppm | ±2 % |
| current mirror, with a dummy at each end of its row | every finger's SA and SB one gate pitch (1.28 µm) longer: M2's outer fingers 1.55 µm from the diffusion's end | −1.5 / −1.4 / −1.6 % | ±10 % |
| current mirror, with two | two gate pitches longer | −0.65 / −0.62 / −0.67 % | ±10 % |

These are what dummies and the diffusion-length rule are for. They don't fail
these specs, but the current mirror's move takes more than half its limit, and
the mirror bank's is about six times the most that its wiring moves an output
post-layout on SKY130 (+304 ppm over the spec's conditions, commit e50b94e83; on
GF180MCU, whose models leave LOD out, the wiring moves an output by at most +165
ppm). A dummy at each end of the current mirror's row leaves a quarter of its
move, two a ninth: in a ratioed mirror, dummies alone don't make the diffusion
lengths equal, which is why that rule is moderate's beside them. A spread of 2 %
in the rule's sum, its limit, is a small part of the moves above (68 % gives
−5.8 %, 18 % gives −0.65 %). On GF180MCU the moves would be zero.

### The same drops and coupling

The parasitic rules measured on the extracted netlists (built from
`:<block>_<pdk>_extraction`). For the mirrors, in ohms per ampere of a finger's
current, the sources above their net's pin and the gates below theirs, then at
the block's current per finger (5 µA in the current mirror, 1.25 µA in the
mirror bank, as its README measured them), and the limit for the two members
furthest apart, a tenth of their σ:

| Mirror | Net | Members' means | Apart | At the block's current | Limit |
| -- | -- | -- | -- | -- | -- |
| mirror bank, GF180MCU | `vss`, sources | M0 99.2, M1 and M2 99.0, M3 90.8, M4 90.9 Ω | 8.4 Ω, M0 and M3 | 10.5 µV: the reference's sources 10.4 µV above `outc`'s and `outd`'s mean, as commit e50b94e83 measured | 86 µV |
| mirror bank, GF180MCU | `ibias`, gates | M4 4.8 Ω above M0, M1 to M3 within 0.8 Ω of it | 4.8 Ω, M0 and M4 | 6.0 µV: `outd`'s gates above the reference's, as commit e50b94e83 measured | 75 µV |
| mirror bank, SKY130 | `vss`, sources | M0 136.4, M1 and M2 122.6, M3 119.1, M4 126.0 Ω | 17.3 Ω, M0 and M3 | 21.6 µV: the reference 13 to 22 µV above every output, as commit e50b94e83 measured | 88 µV |
| mirror bank, SKY130 | `ibias`, gates | M4 1.8 Ω above M0 | 1.8 Ω | 2.3 µV, as commit e50b94e83 measured | 76 µV |
| current mirror, GF180MCU | `vss`, sources | M1 61.6, M2 60.7 Ω | 0.9 Ω | 4.5 µV | 317 µV |
| current mirror, SKY130 | `vss`, sources | M1 124.8, M2 135.9 Ω | 11.1 Ω | 55 µV | 293 µV |

All pass, the closest at 28 % of its limit: the mirror bank's sources on SKY130,
21.4 µV against 76.3 µV as step 5 measures them (the limits above count M3's and
M4's fingers short; see [Steps](#steps)). The symmetry test's 1 Ω plus 2 % of
the larger would have failed all but the current mirror on GF180MCU. On the
OTAs' load gate net `x`, which the pairs give no mirror image, with the current
flowing from the diode M3's drains to M1's (10 µA a side), the load's gates are
within 0.001 µV of each other, in both OTAs on both PDKs.

The same-coupling rule: the mirror bank's outputs' capacitance to `ibias`, per
finger, is 0.282, 0.281, 0.317 and 0.391 fF for `outa` to `outd` on GF180MCU
(the 6.26 fF of commit e50b94e83 over 16 fingers), and 0.596, 0.595, 0.619 and
0.598 fF on SKY130 (M0, the diode, is left out); both fail. In the OTAs' load
the diode M3 is left out, which leaves M4 alone, and nothing to compare.

## How the declaration reaches the rest of Ledare

### The checks

**`:<block>_<pdk>_matching`**, a test that `ledare_block` makes for each PDK of
a block with a layout, beside `_symmetry`. It draws the layout in process, as
the golden test does (`LayoutGenerator.draw`), so it needs no PDK files and no
extraction and takes seconds; recognises the fingers in the flat cell; and
measures each group of the block's own module by its level. It also measures the
groups of the blocks placed in the cell, by the rules that what surrounds a
block can change: dummies, diffusion lengths, the same metal, compactness, the
well edges and no unrelated metal. A parent's `Layout.connect` runs `m4` wires
across its blocks (over the whole cell for a port), and both metal rules count
`m4`; a parent's well or diffusion can come beside a child's rows. A child's
group is named by its instance's path (`X1:M1/M2`, the path as `Cell.flat` gives
it), and reported where it falls short in the parent of a rule that it meets
alone; what it falls short of alone is its own block's test's. The symmetry
test's parent compares its children's nets flat in the same way (`flat_mirror`).
It writes a `MatchingReport` (in `verification.proto`) to its outputs, with each
rule's value, limit and verdict per group, and prints what falls short, for
example:

```text
Matching of strongarm_7fa143d97c7c on sky130A: 3 of 5 groups fall short of their level
  M1/M2 (precise): meets minimal; interdigitation: centroids 4.64 um apart
    along x, 0.53 of the group's extent there (8.7 um) (limit 0.4); dummies: at
    a diffusion's end: 1 of M1's 8 fingers and 1 of M2's 8 (limit 0); common
    centroid: centroids 4.64 um apart along x (limit 0.01 um); no unrelated
    metal: 16.7 % of M1's gate area under m3 of clk, outn and vdd, and 16.7 %
    of M2's under m3 of clk, outp and vdd (limit 1 %)
  ...
```

(as the implemented test prints it, with the StrongARM's groups at the levels
assumed below added to its module).

A block that falls short on purpose (the StrongARM draws a plain pair because
the quad decides in 880 ps and fails 5 of its 20 conditions on SKY130, its
README says) says so in its BUILD file, by PDK, group and rule:
`known_mismatches = {"sky130A": {"M1/M2": {"interdigitation": "why", "common centroid": "why", "dummies": "why", "no unrelated metal": "why"}}}`.
A group is named by its members joined by `/`, in any order (`M6/M5` is `M5/M6`;
`MB1/M3/M4`); no two groups have the same members, so that names one. The test
then passes if the rules that fall short are exactly those listed, and fails,
naming them, if another one does or a listed one no longer does. Listing rules
rather than groups keeps a group's other rules checked: the low-offset OTA lists
its quads for dummies and unrelated metal, and a change that drew its pair side
by side would still fail it, on common centroid. The symmetry test reads the
same entries for the parasitic rules (`"same coupling"` for the mirror bank's
bank). That differs from `known_asymmetries`, which tags the whole test manual
until the layout is fixed: a shortfall of matching is often a trade-off that
lasts, and the block's other groups and rules must stay checked meanwhile.
Groups of passives and of instances are listed as not checked until their rules
exist.

Sweeps get a column, `match`: `ok`, the number of rules that the groups fall
short of, counted over all groups, or `-` without groups; the `MatchingReport`
in `report.txtpb` has each rule's value. Until dummies and clear gates exist,
every picture's groups fall short of those, so the column tells pictures apart
only by the rules they gain: over the StrongARM's pictures on SKY130, it reads 9
for the drawn pair and 7 for the quad, and what the quad buys is in the report's
values (the pair's centroids 4.64 µm apart, against 0).

The parasitic rules join the symmetry test, which already has the extracted
netlist, the networks and their factorisation (`mirror.py`). Its report gets the
groups' comparisons beside the pairs', and it compares them in every block that
declares groups.

### The rows engine's generator, and plans

Today's rows draw what a picture says. A group's level changes nothing the rows
draw until a block chooses an option, in the order commit d8808d15f sets for new
choices: the option in the library's vocabulary, unused, with the golden hashes
unchanged; then a block that chooses it through its parameters, compared by a
sweep; and the generator choosing it by itself only by a decision of its own,
recorded with measurements across blocks, as that changes every block drawn from
such a picture.

The measurements point at two options of the plan (after commit d8808d15f's step
1c):

- **Dummies at a row's ends**: `Transistors(..., dummies=1)`, fingers of the
  row's width and length at each end of its diffusion (each half's outer end, in
  a mirrored row), sharing it. A dummy's inner source or drain is the end
  finger's outer region, so it is on that region's net; its outer one is on the
  same net, and its gate on the row's bulk net, which keeps it off, tied in
  place. The rows share diffusion only between regions on one net
  (`ledare/layout/devices/mos.py`), and a dummy on other nets would be an island
  of its own, beside the end finger but not changing its neighbours or its SA
  and SB. So a dummy's terminals are on two nets where a row ends on a net other
  than its bulk (an input pair's row ends on the tail or a drain), and on one
  only where it ends on the bulk, as the mirror bank's rows end on `vss`. A
  picture can't say them today, and the mirror bank's schematic dummies cost it
  a parameter that only the layout needs, a turning steered by their gates
  (commit e50b94e83) and a quarter of each row's diffusion (commit e50b94e83).
  Drawn this way they are devices that the schematic doesn't have, so every
  check that compares the layout's devices with the schematic's must know them:
  LVS; the extraction's names check (`names.check`), which reports an extracted
  device that is no schematic device as a naming error, with which the
  post-layout and symmetry tests fail (decisions/verification.md); and the
  fingers' recognition (step 2), which takes a channel that matches no device as
  an error. The layout reports its dummies, each with its nets, as
  `Layout.drawn` reports each device's fingers, and each of those checks takes a
  device that matches a reported dummy as one; the symmetry test's terminals
  (`names.matched`) already skip devices that aren't the schematic's. How LVS
  should take them is an open question.
- **Gates clear of columns**: a row whose gates no `m3` column crosses but its
  own nets' (the library placing crossing columns over its source and drain
  regions, or beside it). Not built: groups.md's step 10 took its place, a group
  whose columns are clear, built in commit 13ce59872 (the rows engine's decision
  "A group whose columns are clear keeps other nets' columns beside its rows",
  deleted with it in commit 6e86266a7). When this was written, every port's
  column spanned the cell as its pin, by a library rule that a parent's
  `Layout.connect` relied on. Since commit 2a727628a, how far a port's pin
  reaches is a plan statement (`Port(net, reach=)`), bounded by the edge that
  the schematic declares on the port, and `connect` joins pins where they
  overlap, so this option needs only the keep-out itself. All but one of the
  precise cases had 1.7 to 28 % of their gates under other nets' columns before
  commit 2a727628a; [groups.md](../groups.md) gives the figures since, and puts
  this keep-out on a group of rows instead (its step 10, `clear`), so that there
  is one keep-out; that is built, and step 7 below isn't.

The generator can also say more where it already refuses a picture: when a
mirrored pair is put at its own mirrored places (`M9 M10 | M10 M9`), its error
can name the one-row common centroid that works, ABBA BAAB, as commit e3aa89cb5
asks. What the generator doesn't do is change the picture to meet a level: the
arrangement is the designer's, and the test reports on it. `DrawnRows` needn't
carry fingers' positions for the test, which reads the cell.

### A solver

Commit d8808d15f's directions include enumerating a picture's plans and keeping
their Pareto front on a scorecard, and a solver that writes plans. Groups and
levels are part of what such a solver is told: a level's rules as constraints,
which a plan's drawing must pass, and the report's values (how far apart the
centroids are, how much of the gates is under metal) as terms of its score. They
don't depend on the engine, so they stay valid whatever produces the plan.

## Steps

Each step is an MR with its tests, and records any decision that it makes in
decisions/.

| MR | What | Changes what is drawn | Tests |
| -- | -- | -- | -- |
| 1 | Levels in the schematic: `MatchGroup.level`, `Netlist.match(*members, level=)`, `@schematic(matching=)`, a dict or a function of the parameters; validation of groups; the capacitor array's group precise, the divider's moderate, and a level in the tests that build groups without one; concepts.md, writing_a_block.md | No shapes. The capacitor array's and the divider's module names change with their intents, and with them their golden entries' hashes | `validate`: each problem (no level, members of two kinds, two finger widths, the same members twice) with its message; `schematic_test`: `matching=` as a dict and as a function of the parameters, ratioed members, a part in two groups; `layout_test`'s and `schematic_test`'s groups-aren't-pairs tests and `circuit_test`'s `MatchGroup`, with levels |
| 2 | Fingers from a cell (`ledare/layout/fingers.py`): each MOSFET finger of a cell, flat, with its device, gate direction, source side, diffusion and well edges; an error for a channel that matches no device or two (the rows' own dummies come with step 6) | no | On every picture of `rows/testing.py` and `rows_check_test`, and every block: the fingers per device are what `Layout.drawn` says, and their source sides what the rows' flips give; a transistor drawn with raw shapes; an instance mirrored, and one turned a quarter; two parallel devices; NMOS beside a well and PMOS in one |
| 3 | The matching test: the geometric rules and their tolerances (`ledare/signoff/matching/matching.py`), the groups of placed blocks by the rules their surroundings change, `MatchingReport`, `:<block>_<pdk>_matching`, `known_mismatches` by group and rule, the sweep's `match` column; layout.md's "Checks", writing_a_block.md, sweeps.md | no | For each rule, a picture that passes and one that fails it: a quad and a plain pair; in one row, ABBA (a common centroid that fails dispersion and diffusion lengths) and ABBA BAAB, and ABAB of one finger a place (interdigitation inside 0.4) and side by side; three fingers a place mirrored; a row with schematic dummies and without; a ratioed mirror's diffusion lengths; a quad with another row between its halves; another net's column over a gate and one beside it; a block placed under a parent's wire. The report's text; `known_mismatches` both ways, a listed group failing a rule not listed |
| 4 | Blocks declare their groups, one MR per block, each README saying which level and why, and what its layout meets; the OTA's levels in its parameters | Module names only | Each block's `_matching` passes, or lists the rules its groups are known to fall short of |
| 5 | The parasitic rules for groups, in the symmetry test: groups compared in blocks with no pairs, and on the nets that mirrored pairs give no mirror image; the operating point that each spec with groups names; σ of two units by Monte Carlo; `known_mismatches` read by the symmetry test; in the same MR, the shortfalls of the blocks that have declared their groups by then (the mirror bank's bank, the same coupling on both PDKs) | no | `mirror_test`: synthetic networks where a member's sources are farther from the pin, where a net without a pin feeds a diode, where a non-member's current flows, and where a drain couples more per finger, and a diode member left out; the mirror bank's and the current mirror's numbers above as cases |
| 6 | Dummies at a row's ends as a plan option, unused, which the layout reports; `names.check`, the fingers and LVS taking them; then the mirror bank choosing them in place of `MD`, through its parameters, with a sweep | no; then the mirror bank | `rows_check_test` cases through DRC and LVS on both PDKs, a row ending on its bulk and one ending on another net; `names.check` and the fingers with reported dummies and with a device that is no schematic device or dummy; the matching test on them |
| 7 | Gates clear of columns as a plan option, unused (the plan statement for how far pins reach came with commit 2a727628a); then a block with a precise pair choosing it. Not built: groups.md's step 10, a group whose columns are clear, took its place (commit 13ce59872) | no; then that block | as 6, and a parent connecting to a block's shorter pin |

1 comes first; 2 can go beside it; 3 needs both; 4 needs 3; 5 needs 1, and the
blocks that have declared groups by then list its shortfalls in its MR; 6 needs
2 and commit d8808d15f's step 1c; 7 needs commit d8808d15f's step 1c; and both
need 3 for their tests. Later, each when a block needs it: SA and SB per finger
in the netlists that SKY130's simulations use; rules for groups of resistors and
capacitors (the capacitor array's placement test becoming its matching test) and
of instances. The gradient model came with gradient.md's steps 2 to 5, for
linear gradients of MOSFETs.

Steps 1 and 2 were done in one MR. Step 1's validation also reports a member
named twice in a group, and an ideal element (a source, say) as a member, beside
what the Validation section lists. Step 2 differs from the table in two ways: a
device with other than its fingers times its multiplier in the cell is an error
too, so that no rule measures a member with fingers missing; and "every block"
is each block's golden test, which recognises the fingers of every layout it
draws, of the block's parameters and their variants, and checks their number per
device. It can't check their sources and runs of diffusion against the rows'
plan, as a `Layout` didn't keep the plans it drew then (it does since commit
13ce59872, `Layout.plans`); the rows engine's test pictures and
`rows_check_test`'s layouts check those.

Step 3's test gives the probe's verdicts (see the
[appendix](#appendix-the-probes)) on each of the 94 groups and PDKs that the
probe measures on today's blocks and pictures, and the numbers of the tables
above for the folded cascode, now a block, too, in 1 to 85 ms per layout, with
the groups added to a copy of each block's module (the blocks declared none
before step 4). Both find the current mirror drawn `M1 M2` short of the same
metal on SKY130 as well (3.75 % of M2's gate area under `m3`, none of M1's),
which the table of pictures left out and now has. It differs from the proposal
in these ways:

- **Names.** The rules are named as in the table, in lower case:
  `same diffusion lengths`, `same metal` and `same well edges`, and step 5's are
  `same drops` and `same coupling` rather than "the same coupling" as in
  [The checks](#the-checks). A group's members are joined in the order of their
  letters and numbers (`M9/M10`, not the proto's `M10/M9`), and
  `known_mismatches` may name them in any order.
- **No unrelated metal** counts other nets' metal on every layer at once, not
  layer by layer as the probe did: `m3` over half a gate and `m4` over the other
  half would otherwise pass. On today's blocks all of it is on `m3`, so the
  numbers above are the same. The metal is `li`, `m1` to `m5` and MIM
  capacitors' top plates (`capm`).
- **Dummies.** A dummy that compactness lets into a group's array is a MOSFET
  whose source and drain are one net and whose gate is on its bulk, as the
  mirror bank's `MD` was, or one that the layout reports, as the rows' own are
  since step 6.
- **Placed blocks.** A placed block's groups are measured by every rule of their
  levels, not only by those that a parent's shapes change: a parent places a
  block at sizes of its own (the buffer's second inverter is three times the
  inverter's), which the block's own test, drawing its parameters only, never
  sees, and at other sizes its picture can fall short of any rule. What a group
  falls short of by itself is its block's test's only where the cell placed is
  the one that that test draws, which `ledare_block` tells the test from the
  parameters of the blocks that the block depends on, and the parent's shapes
  add nothing to it: no layer's spread, member's share or other device in the
  array more than by itself. Otherwise the shortfall is the parent's. The
  comparison is with the cell of the parent's instance that holds the group, one
  level down, not with the group's own block's cell: a block between reports
  what it adds, and the blocks above it don't report that again.
- **The report** says, for each group, the highest level whose rules all pass
  (`meets`), and lists the entries of `known_mismatches` that name nothing
  measured or give no reason, which fail the test as a listed rule that passes
  does.
- **The sweep's column** counts the rules that fall short with those that
  `known_mismatches` lists, as a sweep doesn't read the BUILD file, and those
  that the placed blocks' own cells have, as it doesn't know which cells their
  tests draw; and reads `error` where the fingers can't be recognised.
- **Blocks of the framework's tests**, in `ledare/tests/known_failure_test`:
  `mismatched`, a precise pair drawn side by side, lists its four shortfalls in
  `known_mismatches`, one reason with `$`, `|` and `'`, and
  `known_mismatches_test` checks that the entries reach the test whole;
  `mismatched_parent` places it under a wire across its gates and lists only
  what the wire adds, so that `bazel test //...` checks the path end to end.

Step 5 came before step 4, so when it was done no block of `blocks` had declared
a group of MOSFETs, no spec named an operating point, and none listed a
parasitic rule as a shortfall: the capacitor array's and the divider's groups
are of capacitors and resistors, which aren't compared. The mirrors' step 4 was
to declare their groups, name their operating points and list the mirror bank's
bank for the same coupling (see below). With those groups added to their
circuits by a scratch probe, the symmetry test gave the measurements above on
both PDKs (decisions/verification.md has the numbers). Of the framework's test
blocks, `mismatched` lists the same coupling beside its geometric shortfalls,
and the same drops, which its spec, naming no operating point, leaves unchecked.
The symmetry test differs from the table in these ways:

- Two members are compared on a net where both have their gate, or both a source
  or drain, so that a cross-coupled pair's drain isn't compared with its
  partner's gate on the same net. The drops compare every two members, those
  that are each other's mirror image too ("Measurements" above has them as
  compared by the pairs): the net that they share is then its own image, whose
  pin the pairs leave out, so they never compare the members' drops to it. With
  the groups of pairs that the table assumes, the drops are far within their
  limits: the OTA's load's sources 0.06 and 1.6 µV apart on `vdd` (GF180MCU,
  SKY130; limits 170 and 215 µV), its input pair's 0.13 and 0.53 µV on the tail,
  and the low-offset OTA's, the preamplifier's, the folded cascode's and the
  mirror bank's unit outputs' at most 0.14 µV. The coupling leaves two members
  that are each other's mirror image to the pairs, which compare the same
  capacitances, unless the mirrored pairs give one of their drains' nets no
  image; there it finds the low-offset OTA's input pair short (its drains, `x`
  and `out`, 0.133 and 0.211 fF per finger to the tail on GF180MCU, 0.123 and
  0.594 fF on SKY130) and the folded cascode's load M9, M10 (0.520 and 0.252 fF
  per finger to `x`).
- The coupling leaves out a member whose drain is on any net that the members
  share, not only on the gates' net: a diode's drain is the gates' net, whose
  capacitance to the sources' net is every member's gate's (18.5 fF per finger
  in the mirror bank on GF180MCU). On `vss`, the bank's outputs fall short too,
  per finger 0.76 to 0.28 fF on GF180MCU, as `outd`'s 16 fingers have little
  more wiring than `outa`'s 4.
- The bank's limits for the drops are 74.6 µV (M0 against M3, 4 and 8 fingers)
  and 68.1 µV (M0 against M4, 16 fingers) on GF180MCU, 76.3 and 69.7 µV on
  SKY130. The table above has 86 and 75 µV, and 88 and 76 µV, which count M3 as
  4 fingers and M4 as 8. All pass either way.
- Each device's current comes from a copy of it held at its nets' voltages at
  the operating point, rather than from ngspice's own vectors of the devices
  inside the PDKs' subcircuits.
- A block whose spec names no operating point (a clocked comparator), or whose
  operating point leaves a group's members off, fails its symmetry test unless
  `known_mismatches` lists the drops of each such group with why, where the
  table has the report say only that they weren't checked: a spec that forgot to
  name one would pass. And `ledare_block` gives the symmetry test only the
  parasitic rules' entries, and the matching test of step 3 the others, which
  names a rule of neither test's.
- Sweeps count the rules that groups fall short of in their `sym` column
  (`1 short`), beside the parasitics that differ from their mirror images', and
  those that a block leaves unchecked (`1 unchecked`); the `match` column of
  step 3 counts the geometric rules.
- The symmetry test is medium rather than small: with groups, it simulates the
  operating point and a Monte Carlo of two units for each unit and current per
  finger, up to about 80 s on SKY130 for the mirrors.

Step 4 was done in one MR for every block, rather than one per block. The blocks
chose the levels of the table in [Measurements](#the-groups-of-todays-blocks),
but for the differences below. Each README has a section, "Matching", that says
why each group has its level and what the layout meets; every block's
`known_mismatches` lists what it falls short of, rule by rule, with why, and its
matching tests pass. As step 5 came first, step 4 also holds the groups to their
parasitic rules: the specs of the blocks with a DC operating point name the one
that their tests simulate (the current mirror's, the three OTAs', the
preamplifier's, the mirror bank's and the folded cascode's), at which every
group's drops are within their limits; the clocked comparators, which have none,
list their groups' drops as unchecked; and `known_mismatches` lists the same
coupling where step 5 found it short, the mirror bank's bank and the low-offset
OTA's pair on both PDKs and the folded cascode's mirror M9, M10, with the
measurements above. Every symmetry test passes. Nothing that a layout draws
changed; the blocks' module names did, and so their golden entries' hashes and
the module names in their pinned errors. Of the 57 groups and PDKs, the 17
minimal ones meet their level and none of the 24 moderate or 16 precise ones
does; all meet minimal, and the mirror bank's unit outputs moderate. On the
table's cases, at the table's levels, the verdicts and the rules that fall short
are the table's. It differs from the table in these ways:

- **The fast OTA** (`ota_fast`), which the table leaves out, has its pair and
  load moderate, as the base OTA has: its target is the bandwidth, but its spec
  limits the offset from mismatch too, which their mismatch makes (23.8 mV of
  the 30 mV allowed at 3 sigma on SKY130). Its plain pairs keep `x` and `out`
  each on one side of the axis, for the bandwidth, so it falls short of
  interdigitation and dummies, as the base OTA does.
- **The folded cascode's tail mirror**, MB3 and M0, is moderate, with MB1 and
  MB2, the tail's copy of the sinks' diode, a group the table leaves out: the
  tail's current, through both, is set against the sinks' as the sinks' is
  through MB1, M3 and M4, which the table makes moderate for it. The cascodes'
  bias mirrors, MB1 and MB6 and MB3 and MB4, are minimal groups the table leaves
  out too. MB1 and MB2 fall short of interdigitation, dummies, diffusion lengths
  (29.8 %) and same metal, MB2 being in the NMOS cascodes' row, above the sinks'
  rows; MB3 and M0 of dummies, diffusion lengths (139 %) and same metal.
- **Levels in the parameters** are fields of the circuit format's enum,
  `ledare.MatchGroup.Level` (the OTA's `input_matching` and `load_matching`),
  required, which `matching=` turns into levels with `schematic.level`
  (decisions/schematics.md, "A family's levels are fields of its parameters").
- **Dummies aren't only missing at the rows' ends.** Some of the fingers that
  the dummies rule finds at a diffusion's end are inside a row, where step 6's
  dummies at a row's ends wouldn't reach them: the StrongARM's NMOS latch, a
  finger each side, whose runs of diffusion also end at the axis, where the two
  sides' nets differ; the low-offset OTA's load on GF180MCU, one finger a place,
  whose half rows' runs end at the axis, where `x`'s drains face `out`'s; the
  double tail's input pair, whose runs end beside its tail M0, of narrower
  fingers; and fingers beside another device's of another width, with which the
  rows share no diffusion (`ledare/layout/devices/mos.py`): the StrongARM's PMOS
  latch on GF180MCU, the double tail's switches and NMOS latch on SKY130. Step 6
  is to say what a plan does about these, or leave them listed: it leaves them
  listed (below).

### Step 6 as built

A plan states dummies at a row's ends, `Transistors(..., dummies=n)`
(plan.proto's `uint32 dummies = 4`, 0 for none, so that a plan without them is
stored as it was), which a block writes as `row(..., dummies=1)` and an edit as
`plan.with_row(k, dummies=1)`; `row`, `with_row`, `to_proto` and validation
refuse dummies that aren't a whole number from 0, validation with the row's
line. The generator keeps them and adds none. Every golden hash held until the
mirror bank chose them (below), which changed its own. It differs from the
proposal in these ways:

- **Where a dummy's gate is tied.** The proposal ties every dummy's gate to the
  row's bulk "in place". The library ties it where it is only where the row ends
  on its bulk: then every terminal of the dummy is on the bulk, its gate joined
  to its outer region on `m1` round the row's end, and it needs nothing routed.
  Where the row ends on another net, nothing of the bulk is there to tie to, so
  the dummy's gate is a terminal on the bulk, routed as a gate is, to the bulk's
  rail or track; its regions are on the end region's net, joined to it on `m1`,
  as the proposal has them. A row with dummies is flipped to end on its bulk
  where it can, of the flips that share diffusion as often, which the proposal
  didn't need: without it, the mirror bank's rows ended on their outputs'
  drains, as the flips preferred a source at the axis.
- **How far a dummy is from the end finger.** Their gates are on different nets,
  so the region they share is as long as between any two neighbouring groups on
  different gates: the row's pitch where the heads allow it, as on gf180mcuD and
  for sky130A's gates of 300 nm and more, but at sky130A's 150 nm, where a head
  reaches 90 nm past a single gate, 300 nm beside an end group of two fingers or
  more and 390 nm beside one of a single finger, against the row's 280 nm.
- **How the layout reports them, and how LVS takes them**, the open question
  below: the cell reports its dummies (`Cell.dummies`, each a MOSFET of its nets
  and size, named `dummy1`, ...), so that a placed block's come with its cell,
  and LVS compares the layout with the schematic's netlist and each cell's
  dummies added to its module's subcircuit. netgen matches them as it matches
  any device: those whose terminals are all on one net (as MD's were) and those
  on two, in `rows_check_test`'s new cases, which pass DRC, LVS and the names
  check on both PDKs, and the mirrored ones the symmetry test. The names check
  takes an extracted device on a dummy's nets as that dummy; the fingers take a
  channel on a dummy's nets as a dummy finger, telling dummies of one set of
  nets apart by size; and `finish` checks from the drawn cell that each row has
  as many dummies at its ends as its plan states, none where it states none.
- **The diffusion ends inside rows** stay listed: dummies at a row's ends don't
  reach them, and a dummy beside an axis or between fingers of two widths would
  change the row's inner spacing, which no block has measured.
- **The mirror bank** chose the rows' dummies by a parameter, with each pair of
  rows turned to face each other by another, as MD's gates had turned them: a
  sweep after layout on both PDKs found the same ratios, within 1 ppm, the same
  spreads, drops, coupling and matching, in the same cell, while the rows turned
  by the engine, which the dummies no longer steer, were 3.4 to 3.9 % smaller
  and moved `outc` and `outd` 1.9 to 3.3 times as far, and with every row's
  sources turned to its tap row, as its picture wanted, 6.9 to 7.8 % smaller,
  but moved `outd` 1.8 times as far on sky130A, and less on gf180mcuD only
  through the extraction's tie of the tap rails through the substrate
  (decisions/blocks.md, "The mirror bank's dummies are the rows'"). MD stayed an
  option of its parameters, unused, so that the comparison could be repeated,
  until the bank's picture replaced the rows engine's layout and drew the pairs
  facing with the rows' dummies alone; git keeps the comparison.
- **The other blocks don't choose them yet.** With a dummy at each end of every
  row (a scratch probe on their parameters), the current mirror meets the
  dummies rule, and its diffusion lengths come from 67 and 68 % apart to 30 %,
  but its cell is 31 % larger, past its area limit; the OTAs', the Miller OTA's,
  the preamplifier's, the comparators' and the folded cascode's groups meet it
  but where a diffusion ends inside a row, and their rows end on tails, drains
  and bias nets, whose dummies' gates are routed, which turns rows otherwise in
  all but the low-offset OTA and the folded cascode, and the cells are 3.3 to 51
  % larger (the Miller OTA's 3.3 and 3.4 %, the others' 8 % or more). Each
  block's `known_mismatches` now says that, for a sweep after layout to weigh.

## Rejected

**A matching target per group, in millivolts or percent**, instead of a level. A
layout can't be checked against such a number without a model of what the layout
does to it, and the PDKs have none (no gradients; LOD only on SKY130, with no SA
and SB in any netlist; no WPE). The random part is already the spec's, by Monte
Carlo. With a gradient model, a spec can state a systematic offset under
gradients as it states the random one; the level still says which layout
techniques to use.

**Choosing rules one by one per group** (`common_centroid=True, dummies=True`),
as constraint-driven layout flows commonly do (a symmetry, common-centroid or
interdigitated pattern per group, and matched orientation). The rules are what
the levels are made of, but every block would restate the same combinations, and
a combination that leaves one out (a common centroid without dummies) is the
shortfall that the levels are there to report. Per-group tolerances, such as a
distance limit, stay possible (an open question).

**Levels on the pairs only** (`symmetric=[("M1", "M2", "precise")]`). Pairs
can't say a ratioed mirror, a bank or a group of three, and they say what is
whose mirror image, which isn't how well parts match: the current mirror's
`M2 M1 M2` matches a pair that no picture mirrors. It is the converse of
decisions/schematics.md's rejection of a `MatchGroup` of two as a mirrored pair.

**Inferring groups.** From the circuit (alike devices on one gate and source):
the StrongARM's reset switches M7 and M9 share `clk` and `vdd` without having to
match, and the level can't be inferred at all. From the picture: the picture is
what is checked, as decisions/schematics.md says when it rejects deriving the
symmetry map from the axis.

**Checking matching only through the post-layout spec and Monte Carlo.** They
see neither gradients nor the diffusion's and the well's edges, so a plain pair
passes as a quad does (commit 519cf51f0). They stay what checks the random part.

**Checking the rows engine's own account of what it drew** (`DrawnRows`) instead
of the cell. It would trust the code it checks, and miss raw shapes and blocks
placed in a cell. The cell format already says which diffusion is a channel.

**Failing `Layout.rows` for a picture that doesn't meet its groups' levels.** A
block that falls short on purpose could then not be drawn, measured or swept;
the StrongARM's plain pair is such a choice. A test with known shortfalls
records the choice where it is made.

**The numbers of one book.** The levels' names are Hastings's; what each asks
for is set out above, and its tolerances come from Ledare's measurements, as
decisions/verification.md's tolerances of the symmetry test do. A book's figures
depend on its process, and would tie the vocabulary to it.

**`known_asymmetries`' form for shortfalls** (by PDK only, the test tagged
manual). A block that accepts a plain pair would leave its other groups
unchecked for as long as it keeps the pair.

**`known_mismatches` by group only** (`{"sky130A": {"M1/M2": "why"}}`). A listed
group would have all its rules unchecked for as long as it is listed, and today
every moderate and precise group would be listed, for dummies or unrelated
metal: the low-offset OTA's quads, drawn as a plain pair, would still pass, the
regression of commit 519cf51f0 that the test is for.

**A limit in ohms for the drops**, the symmetry test's for pairs. A pair's
mirror images can be wired alike, so a difference beyond extraction's asymmetry
is a layout to fix; a ratioed group's members can't be, and what matters of
their difference is the offset at their current, against their mismatch.

**An aspect ratio for compactness.** A cross-coupled quad's members have the
same moments along x and along y, of every order, however long it is, and a
limit on its shape would fail the low-offset OTA's quads on SKY130 (84 × 15 µm)
for nothing that a gradient along either reaches.

## Open questions

- **Must every symmetric and mirrored pair of transistors be in a group?** A
  validation error would make every block state a level for every pair it
  mirrors; without it, a pair outside groups is checked for its parasitics only.
  Proposed: not required at first; reconsidered once the blocks have declared
  theirs (step 4). Since step 4, every symmetric and mirrored pair of
  transistors in the blocks is in a group, so requiring it would change no block
  today.
- **The pair declaration's name.** Resolved: `mirrored=` names the physical
  relationship, distinct from the groups and levels of `matching=`. The pair
  stays in the schematic as a structural requirement; its protobuf field numbers
  are preserved. See
  [decisions/schematics.md](../../internal/decisions/schematics.md), "Mirrored
  pairs keep their structural intent, with a name distinct from matching".
- **Where variants that share a schematic set their levels.** Decided with step
  1: in their parameters, with `matching=` a function of them
  (decisions/schematics.md, "Matched groups say which parts must match, and how
  well, by a level"), which rejects levels beside the spec in `ledare_block`
  (`matching = {"M1/M2": "precise"}`): they would say a group's level in two
  places, and leave the module without it. Step 4 made them fields of
  `ledare.MatchGroup.Level` (decisions/schematics.md, "A family's levels are
  fields of its parameters"); the OTA's three variants are the case.
- **The tolerances**: 0.4 of the extent, 10 nm, 5 % of the moments, 5 µm of
  empty gap, 2 % of the diffusion-length sum, 0.01 plus 2 % of the well sums, 1
  % of the gate area, 20 µm between nearest fingers, a tenth of σ for the drops.
  Should a group be able to override them (`distance=50 um` for a group spread
  over a large cell)?
- **A minimum distance from a precise group's gates to a well's edge**, as
  practitioners keep matched devices far from well edges as well as equally far
  (layout_coverage.md's well-proximity row). Equal well sums don't keep the
  shift itself small, nor its spread with the well mask's alignment: a quad
  beside a well passes as one away from it does, each member having half its
  fingers in the row nearer the edge. (The low-offset OTA's picture can't simply
  drop its substrate tap row: its pair would then be 23.2 µm from a substrate
  tap on GF180MCU, beyond the 20 µm of latch-up.) The rows draw a well's edge
  0.43 µm (GF180MCU) and 0.18 µm (SKY130) from the outer PMOS fingers in it, so
  such a rule would fail every precise PMOS group in a well (the folded
  cascode's input pair, the low-offset OTA's load) until the library leaves a
  margin.
- **Where the drops' operating point and σ come from.** Decided with step 5: a
  testbench of a typical operating point that each spec with groups of MOSFETs
  names (`Spec.operating_point`), and a Monte Carlo of two units in the symmetry
  test (decisions/specs.md, "A spec names its block's operating point", which
  rejects a bench and inputs named beside the spec in `ledare_block`, and
  decisions/verification.md, "The symmetry test compares the members of matched
  groups", which rejects a mismatch coefficient per device cell in the PDK
  descriptor, about 7 mV·µm for both PDKs' core NMOS as the probe measured it:
  the spread of a gate voltage depends on the bias as well as the device).
- **Dummies drawn by the rows and LVS.** Decided with step 6: the framework adds
  the layout's dummies, as its cells report them, to the netlist that LVS
  compares, and to nothing else; post-layout simulation has them from
  extraction, as devices that stay off and load the net of the region they share
  (decisions/rows.md, "A row's dummies are a statement of its declaration",
  which rejects telling the PDKs' netgen setups to ignore devices whose
  terminals are all on one net: a dummy's terminals are on one net only where
  its row ends on the bulk, and netgen matches the others when they are in the
  netlist that it compares).
- **Where a net's current leaves it.** Which node is at 0 V doesn't change the
  members' differences, but where the current that a net's terminals don't
  exchange among themselves leaves it does: at the block's pin when it is drawn
  alone, where a parent connects the net in the parent (commit e50b94e83
  measured both). Decided with step 5: the pin, which stands in for the parent's
  connection (decisions/verification.md, "The symmetry test compares the members
  of matched groups"); a parent's symmetry test doesn't compare its children's
  groups again with its own wiring, and rejects a `known_mismatches` entry for
  one (decisions/verification.md, "The symmetry test reads the parasitic rules
  of `known_mismatches`"). It could, as its matching test does their geometric
  rules, once a block places one with groups of MOSFETs.
- **The cross term of dispersion, and odd terms in one row.** No quad of two
  rows cancels a gradient's xy term, and a one-row ABBA BAAB leaves a cubic one
  along its row (its members' mean third moments −6 and +6 pitch³), which grows
  with the row's length; a level above precise, or a flag, could ask for a
  larger array, or a quad, that cancels them.
- **Groups of instances**: two preamplifiers matched in a parent. Their rules
  would be their cells' placements: the same orientation, a common centroid of
  the instances, the same surroundings.

## Appendix: the probes

Scratch code, not part of this MR (`scratch/` is git-ignored), run on `main` at
7d00ab1, with a copy of the folded cascode's proto, schematic, layout and
parameter files from `t3code/folded-cascode` (its imports moved into `scratch`).
The measurements were first made at 608ac38, with copies of the double tail's
and the low-offset OTA's files from their branches, and are the same on 7d00ab1,
where those blocks are merged and the rows engine is split into a generator and
a library (commit d424bbe74).

- `probe.py` recognises the fingers as
  [the rules](#from-the-drawn-cells-geometry) describe and measures every
  geometric rule of every group; it checks that it finds as many fingers per
  device as the layout drew. `layouts.py` has the alternative pictures, and the
  probe draws the pair of one size as the current mirror with `ratio: 1`.
- `lod.py` writes each finger of a mirror as a SKY130 device with its SA and SB
  (`sa`, `sb` and `sd=0` on `sky130_fd_pr__nfet_01v8`, one finger each, with the
  descriptor's model libraries), feeds the diode the block's reference current,
  holds the outputs at half the supply, and runs an operating point with and
  without the SA and SB. With `LOD_DUMMIES=n` it adds n gate pitches to every
  finger's SA and SB, as n dummies at each end of every run of diffusion would.
- `wiring.py` reads the extracted netlists, injects one ampere per finger as the
  mirror conducts into each shared net's resistor network (`mirror._networks`,
  `_terminals`) with the pin grounded, and averages the potentials per member;
  divides each member's drain's capacitance to the gate net by its fingers; and,
  on the OTAs' load gate net `x`, injects the current into the net at M3's
  drains and draws it out at M1's.
- `sigma.py` feeds two diode-connected unit fingers the mirrors' current per
  finger each, and takes the standard deviation of their gate voltages'
  difference over 100 Monte Carlo samples (mismatch only) at the nominal
  condition.

The MR's description has their code.
