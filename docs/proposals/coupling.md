<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: sensitive nets and aggressors, kept apart or shielded

Status: steps 1 to 4 are implemented. Step 1 uses the typed
[intents](../intents.md) API: `Sensitive(net)` and `Aggressor(net)` classify
nets, port roles supply defaults, and a spec's `layout().coupling` measures
extracted wiring into a sensitive signal. The mirror bank and double tail
declare their nets and check fixed regression ceilings.
[Step 1 as built](#step-1-as-built) records the measurements when step 1 landed
and the differences from the original sketch. Classifications select a measure
(and selected the rows engine's default column-placement priority); the ordinary
Spec supplies its limit and checks circuit behavior. Declaring a net does not
insert a shield or impose a numerical noise budget.

Step 2 implemented grounded/supply column shields through `Stack.shield`, with
tap-rail connections and checks from the drawn cell. The mirror bank offered
`ibias_shield` (its picture now states the shield);
[Step 2 as built](#step-2-as-built) records its sweep and matching tradeoffs.
Step 3 implemented column spacing through `Stack.spacing`, checked from the
drawn metal; [Step 3 as built](#step-3-as-built) records it. Step 4 used the
classifications to complete the column-placement order deterministically
([Step 4 as built](#step-4-as-built)). Commit 6e86266a7 deleted steps 2 to 4
with the rows engine (step 9 of [composition.md](done/composition.md)); stick
diagrams state shields and spacings as techniques, which `finish` checks in the
drawn cell ([stick_format.md](../stick_format.md#other-statements)). Step 5
remains a proposal. These statements extended a stack's local routing in the
`Plan`/`Stack` model, rather than the former flat `RowsPlan` or
`Layout.plan_rows` API (see [groups.md](groups.md)). Structural correspondence
(`Symmetric`, `Mirrored`), electrical equality (`ParasiticSymmetry` and matching
requirements), and these coupling classifications are independent. None cancels
another's requirements.

Step 3's evidence gate was met by the mirror bank's measured
[spacing-versus-shield trade-off](#column-spacing-evidence), reproduced through
the spacing API. Step 4 was a best-effort default ordering, with manual control
through the Plan API. It guaranteed neither physical separation nor improved
performance. Step 5 keeps its evidence gate.

Step 6's reusable mirror-bank bench and nominal transient regression check were
built ahead of a DAC; its application budget remains gated (see
[Step 6 as built](#step-6-as-built)). The merged
[standalone current-steering DAC](#the-standalone-dacs-coupling-evidence) adds
measured coupling and routing costs, but does not use the mirror bank or supply
that mapping. This work addresses what
[layout_coverage.md](../layout_coverage.md)'s gap summary counts among the gaps
that the stress-test findings hit most often, "Aggressors and sensitive nets
that the engine isn't told" (7 findings: commit 09d0bf6fe, commit e50b94e83,
commit 7d00ab13a, Commit 7d00ab13a, commit 7d00ab13a, and the StrongARM's commit
09d0bf6fe, which came after that count), and which
[matching.md](done/matching.md) and [groups.md](groups.md) leave to a proposal
of its own: how a block says which of its nets must stay quiet and which switch,
how the rows keep the two apart or put a grounded wire between them, and how
each is checked and measured. It builds on the plan of
[rows_scaffolding.md](done/rows_scaffolding.md) and its placing of columns
(layout.md, "What the library decides", deleted with the rows engine in commit
6e86266a7), on groups.md's keep-outs (its step 10, built by commit 13ce59872,
`columns="clear"` on a group, and its library's rule 5), and on the port roles
and edges that a schematic declares (commit 2a727628a). A scratch spike measured
what spacing and shielding buy and cost, on the mirror bank and the double tail,
on both PDKs, and on pairs of parallel wires, and what the techniques already
built, pins that reach only their edge (commit 2a727628a) and pairs that cross
next to their rows (commit 1edb49733), do for the same coupling. Its first
numbers are of the branch of commit 6ecfd8564 at 21fce8f, which `main` has
merged since (6ecfd85) with no change to the rows or to the two blocks' layouts;
the rest are of 6ecfd85, which gives the first ones again to the last digit. The
[appendix](#appendix-the-spike) records the original scratch probes; their
simulation APIs are historical. The retained block benches now declare solver
work and read prepared results ([simulations.md](../simulations.md)).

## Summary

The original spike used an order independent of coupling classifications. The
rows engine placed each net's `m3` column at the free x nearest its terminals,
and packed each channel's tracks by their overlaps. The original priority was
kind, reach and name. Step 4 then gave sensitive nets priority and placed
aggressors last, with the original order breaking ties. That priority does not
prescribe physical neighbours. The original measurements below explain why
explicit techniques still matter. Three cases measure what the original routing
cost:

- **The mirror bank** (`blocks/mirror_bank`, its README's finding 3 until commit
  815ed4e94). `ibias`, the gate of every unit, has its column on the axis, and
  `outd`, the output that a DAC would switch most, has its two a column pitch
  from it over the cell's height. A 1 V step on `outd` kicks `ibias` by 7.05 mV
  on GF180MCU, against 2.77 mV in the schematic, and every other output's
  current with it: `outa` takes 45 ns longer to settle within 1 %, and 50 ns
  longer within 0.2 % (the spike, which reproduces the README).
- **The double tail** (`blocks/double_tail`, findings 3, 4 and 6). In its wanted
  picture, the quad of its input pair, as the rows draw it with its pairs
  crossing above the rows and every pin over the cell's height, the clock's
  column on the axis couples 1.32 fF to each input on GF180MCU (1.43 fF in the
  README's finding 6, as the rows drew it then), and the outputs' columns couple
  1.38 fF to one input and 0.35 fF to the other. The symmetry test passes it:
  each capacitance has its mirror image's. The block draws a plain pair instead,
  for what the quad costs (its README, "Plain pair or quad"), but a search that
  tries the quad meets this.
- **The StrongARM** (`blocks/strongarm`, finding 10). Its clock's column on the
  axis runs next to the outputs' crossing, whose middle tracks and steps aren't
  mirror images, and couples 0.88407 fF to `outn` and 0.87800 fF to `outp` on
  GF180MCU: 6.1 aF apart, 0.32 of the symmetry test's tolerance. The clock
  swings the supply as the outputs start to regenerate, and the difference is
  nearly all of the offset without mismatch after layout: 0.85 mV at tt, 27 °C
  and a common mode of 0.8, and −0.05 mV with the two couplings set to their
  mean.

The spike drew the first two with columns kept further apart, with a grounded
column between, and with the inputs flanked by grounded columns, by scratch
rules in the rows' column placing, and the double tail's quad with its ports'
edges declared, through DRC, LVS, extraction and simulation. It found:

- **Spacing** follows the extraction's sidewall coupling: beside a column one
  pitch away, 45.3 aF per µm on GF180MCU (52.9 on SKY130), 26.4 (27.8) two
  pitches away, 18.6 (18.9) three, 6.1 (5.8) ten. In the mirror bank, `outd` two
  pitches from `ibias` takes 1.12 fF (1.13 fF on SKY130) off their coupling, ten
  pitches 2.25 fF (2.13 fF).
- **A grounded column between** takes all the coupling of the columns beside
  each other, as Magic extracts it (0 aF per µm through it), at a pitch's width,
  and gives the victim to ground what the aggressor had at a pitch. In the
  mirror bank, `vss` a pitch from `ibias` and `outd` two takes their coupling
  from 6.26 to 3.39 fF (9.56 to 6.70 fF on SKY130), more than ten pitches of
  spacing, in no area: the columns stand inside the rows' width. The kick falls
  from 7.05 to 5.38 mV (6.16 to 5.27 mV), and `outa` settles within 1 % 17 ns
  sooner (11 ns): about two fifths of what layout adds to the kick and the
  settling on GF180MCU, a quarter to a third on SKY130.
- **What no column reaches.** The rest of `ibias`'s coupling to the outputs,
  3.39 fF on GF180MCU and 6.70 fF on SKY130 for `outd`, is mostly in the
  transistors, where each finger's drain strap runs beside its gate: 0.21 to
  0.32 fF a finger on GF180MCU and 0.42 to 0.62 fF on SKY130, roughly in
  proportion to each output's fingers. Only the picture changes it. The Miller
  OTA's `out` couples to its `ibias` in the same way, in its second stage's row
  (its finding 10).
- **What is built comes first.** In the double tail's quad, the outputs' unequal
  coupling to the inputs is in pins over the cell's height and in the inputs'
  columns climbing to their crossing above the rows. With the ports' edges
  declared and pins that reach only them (commit 2a727628a), and the quad's
  pairs crossing below it (commit 1edb49733), the outputs' columns don't overlap
  the inputs' in height, and couple nothing to them on either PDK. The kickback
  at the nominal condition is then 163 µV on GF180MCU and 289 µV on SKY130,
  against 249 and 545 µV as the quad was drawn and 186 and 417 µV with its
  outputs' columns two pitches from its inputs', in a cell 21 % (30 %) narrower;
  at its worst condition, 194 µV against 347 and 246 µV on GF180MCU, and 471 µV
  against 686 and 515 µV on SKY130. Spacing has nothing left to do there.
- **Spacing moves coupling as well as taking it away.** In the quad as drawn,
  the outputs' columns two pitches from the inputs' take the outputs' unequal
  coupling from 1.03 to 0.01 fF (0.02 fF on SKY130), but `fn`'s column takes the
  place that they leave, beside `inp`'s: the difference between `fn`'s and
  `fp`'s couplings to `inp` goes from −0.05 to +0.98 fF (+0.18 to +1.18 fF), and
  the unequal coupling that reaches `inp` from the outputs, `fn` and `fp`
  together hardly changes (0.98 to 0.97 fF, 1.20 to 1.19 fF). The kickback falls
  all the same, as the outputs part further than `fn` and `fp` before the latch
  commits: the spacing takes 63 of the 93 µV that the outputs' coupling costs at
  the nominal condition (128 of 270 µV), and the coupling that it gives `fn` and
  `fp` costs 18 µV (82 µV).
- **Nets that integrate swing too.** `fn` and `fp`, the input pair's drains,
  fall from the supply in each evaluation, and their wiring's unequal coupling
  to the inputs adds to the pair's own kickback. In the plain pair on SKY130,
  `fn`'s column runs beside `inp`'s gates: 0.97 fF from `fn` to `inp` and none
  from `fp`, which costs 59 of its 319 µV of kickback at the nominal condition.
  The double tail's integrating nodes are sensitive and aggressors at once, as a
  latch's outputs are.
- **A clock that is its own image** couples alike to a pair's two nets within
  the symmetry test's tolerance, which is harmless in one block and not in
  another. In the double tail's plain picture on GF180MCU, keeping `clkb`'s
  columns three pitches from the inputs' takes its coupling to each from 1.03 to
  0.07 fF and the inputs' common move at the rising clock edge from −5.57 to
  −3.77 mV (−3.45 mV in the schematic), and moves the kickback by 0.2 µV, the
  decision by 0.1 ps and the offset by 1.7 µV. In the quad above the rows, a
  clock kept from the inputs alone lands beside `fn` and `fp`, and the decisions
  take 3 % (GF180MCU) and 10 % (SKY130) longer and 10 % and 17 % more energy;
  kept from every net that the double tail declares sensitive, the outputs
  included, 2 % and 7 % longer and 8 % and 13 % more energy. With the edges
  declared and the crossing below the quad, a clock kept from the inputs, `fn`
  and `fp` but not the outputs takes the axis between the outputs (`clkb`'s
  coupling to each from 0.33 to 0.51 fF on GF180MCU, 0.40 to 0.73 fF on SKY130),
  which the bench doesn't see, as `clkb` falls while the outputs are held at
  ground; kept from all six, it moves the kickback by 3 % or less, but the cell
  is 5 % (GF180MCU) and 10 % (SKY130) wider and a decision takes 4 % and 5 %
  more energy, which at its worst condition on SKY130 is more than the spec
  allows. In the StrongARM, the clock's 6.1 aF of difference is the offset
  above: the symmetry test's tolerance is the same whatever swings across a
  capacitance.
- **Less coupling isn't always less kick.** On SKY130 the plain pair's outputs
  couple 0.28 fF more to one input than to the other, which cancels part of the
  pair's own kickback: 319 µV at the nominal condition, 372 µV without that
  coupling, 328 µV in the schematic. Moving the outputs two pitches out flips
  the difference, and the kickback is 446 µV; balancing it, with the clocks kept
  as far away, costs 44 % of the cell's width (12 % for the clocks alone) for
  323 µV.
- **Layers and planes.** A victim on `m2` beside an aggressor on `m3` a pitch
  away couples a third as much as on one layer on GF180MCU, half on SKY130. A
  grounded plane under two neighbours on one layer takes nothing of their
  coupling, as Magic extracts it, and adds 41 aF per µm (80 on SKY130) to the
  victim's capacitance to ground.

So this proposal:

- **Declares classifications in the schematic.** Which nets are sensitive
  (`Sensitive(net)`) and which are aggressors (`Aggressor(net)`), ports or
  internal nets; a net may be both, as a latch's outputs and an input stage's
  integrating nodes are. A `bias` port is sensitive and a `clock` port an
  aggressor without being named, which is read from the ports' roles rather than
  stored. Not a level: a level states techniques because mismatch can't be
  measured from a layout, and coupling can.
- **Measures it in the spec.** `layout().coupling["net"]` gives, aggressor by
  aggressor, the extracted wiring's capacitance that reaches a sensitive net's
  signal: all of it for a net that is its own image, and for a net of a mirrored
  pair, the difference between the aggressor's capacitance to it and to its
  image. Zero before layout. A spec weighs each by how far its benches swing the
  aggressor, and bounds the sum. For the two blocks here no bound from their
  budgets separates the spike's variants (numbers below), so the bound only
  catches a layout that gets worse, as an area's limit does, and what rewards a
  technique is a bench that sees its effect: the double tail's kickback, and the
  mirror bank's step test, now built with nominal regression limits ahead of a
  DAC's budget. The measure is the cheap part, which says where, aggressor by
  aggressor, in milliseconds.
- **States the shield in the plan.** `Shield("ibias", by="vss")` flanks a net's
  columns with grounded ones, by a rule in the placing of columns that sits
  beside the keep-outs' (rule 5), checked from the drawn cell by `finish`, in
  milliseconds; the mirror bank chose it through its parameters, and a sweep
  compared it. `Spacing` between nets' columns is designed with it. The mirror
  bank supplied a qualifying trade-off: spacing preserved a geometric matching
  requirement that the tested shields lost, while improving its measured
  transient. In the double tail's quad, pins at their edges and crossings below
  it still do more than spacing.

What comes now and what waits:

|  | Steps | Evidence | Measure, or what it waits for |
| -- | -- | -- | -- |
| Built | 1. Typed net classifications, the coupling measure that a spec reads as `layout().coupling`, the mirror bank and the double tail declaring theirs and bounding the weighted sum against regressions | the 7 findings and commit 09d0bf6fe; the spike's extraction gives each aggressor's coupling, such as `outd`'s 6.26 and 9.56 fF to `ibias`, and in the double tail the outputs', `fn`'s and `fp`'s unequal couplings to the inputs, which the symmetry test can't see | the extraction; the double tail's kickback |
| Built | 2. `Shield` of columns, its rule and its check from the cell; the mirror bank chose it, and its picture states it | the spike: the shield takes 46 % (GF180MCU) and 30 % (SKY130) of `ibias`'s coupling to `outd` in no area, and 39 % and 30 % of what layout adds to the kick | `layout().coupling`, which ranks it and fails no layout; the mirror bank's step test (step 6) |
| Built | 3. `Spacing` of columns | the mirror bank's ten pitches preserve `same metal` at 0.875 % on GF180MCU, versus 4.375 % with a shield, while reducing the bias kick from 7.115 to 5.800 mV with unchanged area | `finish` checks the metal gap; the bank's replay selected it until commit 815ed4e94 removed it; production adoption remains a separate sweep choice |
| Built | 4. Deterministic column-placement priority from the classifications | sensitive units first, unclassified units next, aggressors last; the existing kind/reach/name order breaks ties | an ordinary completed Plan, editable through `with_columns`; shields and spacing remain explicit choices |
| Gated | 5. Spacing and shields of tracks | a block where tracks carry a share of the coupling that a bench sees (the double tail's tracks on SKY130 carry about a fifth of `fn`'s coupling to `clkb`, alike on both sides) | raw shapes, as the capacitor array draws them |
| Built in part | 6. The mirror bank's step bench and nominal regression check; the application limit remains gated | the bank README's finding 3 (until commit 815ed4e94); the standalone DAC now supplies separate array evidence | the bank still needs a use that maps its voltage steps, receiver load, source impedance and sampling-error allocation into its step test; the DAC opens groups proposal's steps 6 to 8, but does not instantiate the bank |

Planes under sensitive wiring, and moving a net's columns to another layer, are
rejected for now: nothing measures what a plane buys, and the rows' layers are
fixed ([Rejected](#rejected)).

## Background

The findings and spike measurements in this section describe their stated
baseline commits. See
[Later framework and StrongARM changes](#later-framework-and-strongarm-changes)
for the current electrical-contract and simulation APIs, and
[Step 1 as built](#step-1-as-built) for current coupling-query results.

### What the findings ask for

| Finding | Block | What couples | What it costs |
| -- | -- | -- | -- |
| commit 09d0bf6fe | StrongARM | inputs' pins over the cell, beside the outputs' columns | `inn` 0.303 fF to `outp` on SKY130; 0.010 fF since commit 2a727628a's pins |
| commit 09d0bf6fe | StrongARM | the clock's column on the axis, between the outputs' pins | 1.20 fF to each output on SKY130, nothing measurable there and 7 ps (1 %) on GF180MCU |
| commit 09d0bf6fe | StrongARM | the same column, next to the outputs' crossing's steps, which aren't mirror images | 6.1 aF more to `outn` than to `outp` on GF180MCU (0.32 of the symmetry test's tolerance), nearly all of the offset without mismatch after layout: 0.85 rather than −0.05 mV at tt, 0.95 rather than 0.05 mV at ss and 125 °C, and 19 ps (2.7 %) of the worst decision |
| commit e50b94e83 | mirror bank | `outd`'s columns a pitch from `ibias`'s, over 31 µm | a 1 V step on `outd` kicks `ibias` by 7.05 mV, against 2.77 mV in the schematic |
| commit 7d00ab13a | double tail | the pins of each stage passing the other | the inputs move 111 µV (GF180MCU) and 399 µV (SKY130) by half the supply, after the decision |
| commit 7d00ab13a | double tail | the outputs couple unequally to each input | the symmetry test can't see it |
| commit 7d00ab13a | double tail | the clocks' columns and tracks beside the inputs and `fn`, `fp` | 1.43 fF to each input in the wanted picture, 2.7 mV at each clock edge |
| commit 7d00ab13a | double tail | columns placed by kind, reach and name | which columns are neighbours is chance; "a picture can move a net's terminals ... but not ask for space between two columns, or for a shield" |

The READMEs classify them as *intent* (the engine isn't told which nets are
aggressors and which sensitive), as the engine's order of columns, and, for
Commit 09d0bf6fe, as the symmetry test's tolerance, "the same for every
capacitance, whatever swings across it": "A tolerance that weighs a coupling by
how far the other net swings would have shown it in any block." The mirror
bank's README notes that its schematic already says which nets are which:
`ibias` is a `bias` port, the outputs `out` ports, `vss` a `ground`, "but
nothing in the layout reads them".

Three more READMEs measure an aggressor's coupling, outside the gap's findings:

| README | Aggressor, victim | Coupling | What it costs, and what reaches it |
| -- | -- | -- | -- |
| Miller OTA, "Aggressors" and finding 10 | `out`, which steps by the full scale, to `ibias`, a `bias` port and so sensitive by its role | 6.72 fF (GF180MCU), 5.51 fF (SKY130) | the rising slew rate at its worst condition 2.1 % and 2.2 % lower, 48 % and 36 % of what layout takes off it, which the spec sees. It is M7's row's, whose gates are on `ibias` and drains on `out`: with `out`'s columns at the rows' ends, 5.72 and 5.51 fF, so columns carry at most a sixth of it on GF180MCU and none on SKY130. A capacitor from `ibias` to `vdd` reaches it, for its area. The README adds that the parent's wire from `out` to the feedback capacitor is the parent's to keep from the inputs |
| folded cascode, finding 4 | `out` to `inp`; its twin `x`, which "ends each step about where it started", to `inn` | 0.18 fF (0.28 fF) on GF180MCU, `vss`'s straps between their pins; 2.98 fF (3.05 fF) where the rows engine drew the pins side by side over the cell's height | a gain error that depends on how a parent drives the reference, which the bench's ideal source doesn't see. A supply's strap between the pins reaches it. An aggressor whose mirror image doesn't swing |
| low-offset OTA, "Layout" | `x` to `inp`, `out` to `inn` | 2.7 and 2.4 fF (GF180MCU), 15.4 and 9.6 fF (SKY130) | mostly beside each wide transistor's own gate wiring; the channel between the pair's rows adds at most 0.16 and 1.2 fF |

### What the rows engine did

- **Columns.** In the plan's order, each column takes the free x nearest the
  middle of its terminals, in steps of a column pitch (0.56 µm on GF180MCU, 0.63
  µm on SKY130) from where it would meet another (`routing.place_columns`). The
  generator first orders units as sensitive, unclassified, then aggressor.
  Mirror images and twins form one unit; either member's sensitivity takes
  precedence. Ties retain kind (paired first), reach (longest first) and segment
  name (`generating._columns`). A plan states the order, which says who goes
  first, not how far apart two columns stand.
- **Tracks.** Each channel's tracks are packed by their overlaps, in the plan's
  order; nothing keeps two nets' tracks off neighbouring indices.
- **Shields.** `Stack.shield(net, by=...)` adds grounded or supply column
  flanks, checked from the drawn metal and tap-rail vias. Track shields remain
  explicit shapes. Tap rows across a stack put a grounded rail between the
  channels above and below them, and decisions/rows.md gives that as one reason
  for them ("Taps are rows"). The capacitor array draws grounded tracks at the
  edges of every channel, which its script draws as segments on `vss`
  (`blocks/cdac/cdac.stk.star`): its DNL after layout was 0.005 LSB with them
  and 0.06 LSB without, on SKY130.
- **Pins and crossings.** A port whose schematic declares an edge can have pins
  that reach only that edge (commit 2a727628a), and a pair can cross in the
  channel that a `crossing(...)` item names (commit 1edb49733). Both shorten
  columns that run past other nets; the double tail declares no edges, and its
  quad crosses above the rows unless its parameters say otherwise.
- **Keep-outs**, built by commit 13ce59872 as groups.md's step 10: a group whose
  columns are `clear` keeps the columns of nets that aren't its own off its
  rows' span, a rule of `place_columns` (its rule 5). It serves matching.md's
  "no unrelated metal", other nets' metal over matched gates.

### What the checks see

- **The symmetry test** compares each capacitance with its mirror image's:
  `C(clk, inp)` with `C(clk, inn)`, `C(inp, outp)` with `C(inn, outn)`. So an
  aggressor that is its own image, such as a clock on the axis, couples to both
  nets of a pair within 0.01 fF and 1 %, or the test fails. That tolerance is
  the same for every capacitance, whatever swings across it: the StrongARM's
  clock passes at 0.32 of it, and is nearly all of that block's offset without
  mismatch (commit 09d0bf6fe). The test doesn't compare `C(inp, outp)` with
  `C(inp, outn)`, which mirror symmetry doesn't make equal and which the
  outputs' swing turns into a difference between the inputs (commit 7d00ab13a).
- **The same coupling**, which the symmetry test checks for a precise matched
  group since matching.md's step 5: each member's drain's capacitance to each
  net that the members share, per finger, within the same 0.01 fF and 1 %. In
  the mirror bank that is the outputs' coupling to `ibias` (and to `vss`): 0.28,
  0.28, 0.32 and 0.39 fF a finger on GF180MCU, 0.60, 0.60, 0.62 and 0.60 fF on
  SKY130. The bank falls short of it and lists it in `known_violations`
  (`_COUPLING`, its README's Matching). It asks that the members couple alike
  per finger, not that they couple little.
- **The spec after layout** sees coupling only where it measures what coupling
  does: the double tail's kickback and offset, which the outputs' and `fn`'s and
  `fp`'s unequal couplings move; the Miller OTA's slew rate. At the spike's base
  the mirror bank's spec was all DC (finding 3: "The spec has no DAC limit to
  hold this against"); its nominal step check now measures the kick and recovery
  against regression ceilings ([Step 6 as built](#step-6-as-built)).
- **The matching test**'s "no unrelated metal" counts other nets' metal over a
  precise group's gates, and so the gate area that an aggressor's column
  crosses: the double tail's latch clock `clkb` over its input pair on GF180MCU
  (28 %, matching.md). It doesn't see a column beside a wire.

### Port roles and explicit classifications

- **Port roles** (`Port.Role` in `circuit.proto`): a port is `inp` or `out` (a
  signal), `supply`, `ground`, `bias` or `clock`. A clock switches; a bias is
  held by a high impedance and must stay quiet; supplies and grounds are what
  shields tie to. Signals are either: the mirror bank's outputs switch in a DAC
  and not in a bias bank, the comparators' inputs are sensitive, and their
  outputs regenerate from a small difference and then swing. Internal nets have
  no role: the double tail's `fn` and `fp`, which integrate the input and fall
  from the supply as they do, the folded cascode's folding nodes.
- **Coupling classifications** now name those local internal nets or ports:
  `Sensitive(net)` and `Aggressor(net)` in `intents=`. Role defaults are read
  alongside them. They select what `layout().coupling` measures; they add
  neither a numerical guarantee nor a layout technique by themselves.
- **Edges** (commit 2a727628a): where a parent joins a port is intent, which the
  port declares (`out("outp", edge="top")`), and how far its pins reach is
  technique, which the plan states and validation keeps to the edge. The same
  split serves here: which nets are sensitive and which aggress is the
  circuit's, and is the schematic's; how far apart their columns stand, and what
  stands between, is the plan's.

## The spike

### How it measured

Scratch code (the [appendix](#appendix-the-spike)) draws each block with its own
layout generator, at the parameters of its file, with rules added to
`routing.place_columns` while it draws:

- **apart**: a column of one net at least k pitches from any column of another
  where their extents overlap;
- **force**: a net's columns at a given x (and -x);
- **shield**: each column of a net flanked by a column of `vss` a pitch to each
  side, joined to `vss`'s rails and tracks.

A plan states the columns' order, not how far apart they stand, so no edited
plan draws these variants; and columns drawn as raw shapes would need their vias
and their tracks' ends redrawn with them. So the spike changed the rule that
places them, as the library would. The rules change only where columns stand;
the rows, the column order and every other rule are the library's. For the
double tail it also drew both pictures with the edges where a SAR joins its
ports declared, in a scratch copy of the schematic (the inputs at the bottom,
from the DAC; the outputs and `clkb` at the top, to the logic; `clk`, which
drives the input stage, none), and each of those pins reaching only its edge
(`plan.port`). Each layout goes through DRC (0 violations, but for the quads
with shielded inputs, below), LVS and extraction (`verified.extract_verified`),
then:

- the extracted netlist's capacitance between each two nets, the wiring's alone
  (the transistors' own capacitances are in their models);
- the symmetry test (symmetry_program.py's `symmetry_report`);
- for the mirror bank, a 1 V step on `outd` in 1 ns, from 0.5 V below half the
  supply to 0.5 V above, the other outputs at half the supply and 5 µA into
  `ibias`, at tt, 27 °C and the nominal supply: the most that `ibias` moves,
  `outa`'s current against its value before the step, 20 ns after the step's
  ramp, and the last time after the ramp at which `outa` is more than 1 % and
  0.2 % from that value;
- for the double tail, the spec's bench (its DAC, 1.74 pF on GF180MCU and 640 fF
  on SKY130, and 5 fF on each output) at tt, 27 °C, the nominal supply and half
  the supply's common mode, over cycles of +5, -5, -5, +5 and +5 mV: each
  input's move over each clock edge (the edge is 2 % of the period), their mean
  (the common move) and difference, the kickback until the latch commits, the
  decision time and the most energy that a decision takes, as the spec measures
  them; and the offset from where the regeneration starts, at 0.6 of the supply,
  the gradient test's measure, which resolves a systematic offset to microvolts;
- for the double tail, the same again with the coupling between two groups of
  nets (the outputs and the inputs; `fn`, `fp` and the inputs; the clocks and
  the inputs, `fn` and `fp`) replaced in the extracted netlist by capacitance of
  the same value from each end to `vss`, which keeps each net's total: what that
  coupling costs;
- and for some, the spec's decision and systematic-offset tests at all their
  conditions.

A second probe extracts pairs of parallel `m3` wires, 20 µm long and as wide as
the rows' columns, alone and with a third wire or a plane, and pairs of the
rows' `m2` tracks, to give the extraction's coupling per µm of run.

### Two wires

As Magic extracts them, in aF per µm of run (victim V, aggressor A, grounded
wire or plane G; a pitch is the rows' column pitch):

| Wires | GF180MCU: C(V, A) | C(V, G) | C(V, substrate) | SKY130: C(V, A) | C(V, G) | C(V, substrate) |
| -- | -- | -- | -- | -- | -- | -- |
| V alone on `m3` |  |  | 63.7 |  |  | 87.4 |
| A a pitch away | 45.3 |  | 34.8 | 52.9 |  | 48.4 |
| two pitches | 26.4 |  | 36.9 | 27.8 |  | 52.3 |
| three | 18.6 |  | 39.0 | 18.9 |  | 56.0 |
| four | 14.4 |  | 40.9 | 14.3 |  | 59.4 |
| six | 9.9 |  | 44.3 | 9.6 |  | 64.9 |
| ten | 6.1 |  | 49.4 | 5.8 |  | 71.9 |
| G a pitch away, between, A two pitches | 0.0 | 45.3 | 34.8 | 0.0 | 52.9 | 48.4 |
| G on `m2` under both, A a pitch away | 45.3 | 48.0 | 28.2 | 52.9 | 91.5 | 37.3 |
| V on `m2`, A on `m3` a pitch away | 14.4 |  | 71.7 | 25.4 |  | 82.5 |
| V on `m2` under A on `m3` | 16.5 |  | 71.7 | 28.4 |  | 82.5 |
| V on `m1`, A on `m3` a pitch away | 3.8 |  | 88.2 | 10.7 |  | 91.0 |
| A on `m4` a pitch beside V on `m3` | 14.8 |  | 63.7 | 25.0 |  | 87.4 |
| V and A `m2` tracks on neighbouring indices of a channel | 40.3 |  | 40.5 | 52.1 |  | 45.2 |
| two indices apart | 19.6 |  | 44.3 | 26.6 |  | 49.0 |

- Coupling falls a little slower than one over the distance: two pitches take 42
  % (GF180MCU) and 47 % (SKY130) off one pitch's, three 59 % and 64 %, ten 87 %
  and 89 %.
- Magic counts sidewall coupling between nearest neighbours only: a wire between
  two others takes all their coupling. A field solver would leave some fringe
  over the shield; nothing here measures how much.
- A grounded wire between gives the victim what the aggressor gave it at a
  pitch: its total capacitance is the same, 80.1 aF per µm on GF180MCU, and 27 %
  more than with the aggressor two pitches away and nothing between (63.3).
- A plane under two neighbours on one layer leaves their sidewall coupling as it
  was, and adds 41 aF per µm (80 on SKY130) to the victim's capacitance to
  ground: as Magic extracts it, it buys nothing against a neighbour.
- Across layers, a wire a pitch away couples a third (GF180MCU) or half (SKY130)
  as much as on one layer.

These per-µm figures give the columns' part of a block's coupling: in the mirror
bank, two of `outd`'s columns beside `ibias`'s over the cell's height (62.8 µm
of run on GF180MCU, 53.7 µm on SKY130) predict 2.84 fF taken off by a shield,
against 2.87 and 2.86 fF measured, and 1.19 and 1.35 fF by a second pitch of
spacing, against 1.12 and 1.13 fF: within 6 % on GF180MCU and 19 % on SKY130.

### The mirror bank

As drawn, `ibias` has its column on the axis, `outd` a pair a pitch either side,
`outc` and the unit outputs at ±16.5 to ±17.6 µm, and `vss` at ±8.52 µm (±8.28
µm on SKY130). The variants move `outd`'s columns (d2 to d10), put `vss`'s a
pitch from `ibias` with `outd` two pitches away (shield), or put `vss`'s there
and `outd`'s ten pitches away (swap; the README's scratch copy had `outd` at
±8.52 µm, and 3.87 rather than 3.86 fF, and the same 5.65 mV). No variant
changes the cell, 68.98 × 31.41 µm on GF180MCU and 66.74 × 26.84 µm on SKY130:
the columns stand inside the rows' width. Capacitances in fF; differences in the
text are of the unrounded values:

| GF180MCU | `outd` at | C(`ibias`, `outd`) | C(`ibias`, `vss`) | C(`outd`, `vss`) | `outd`'s wiring | Kick on `ibias` | `outa` 20 ns after | Within 1 % after | Within 0.2 % after |
| -- | -- | -- | -- | -- | -- | -- | -- | -- | -- |
| Schematic |  |  |  |  |  | 2.77 mV | +1.26 % | 32 ns | 116 ns |
| As drawn | 1 pitch | 6.26 | 74.1 | 4.56 | 14.6 | 7.05 mV | +2.83 % | 77 ns | 166 ns |
| d2 | 2 pitches | 5.14 | 74.2 | 4.65 | 13.6 | 6.39 mV | +2.54 % | 71 ns | 160 ns |
| d3 | 3 | 4.71 | 74.2 | 4.72 | 13.2 | 6.14 mV | +2.43 % | 68 ns | 158 ns |
| d5 | 5 | 4.36 | 74.3 | 4.85 | 13.0 | 5.94 mV | +2.34 % | 66 ns | 156 ns |
| d10 | 10 | 4.01 | 74.2 | 5.20 | 13.0 | 5.74 mV | +2.25 % | 64 ns | 153 ns |
| Shield | 2, `vss` at 1 | 3.39 | 75.9 | 7.80 | 14.9 | 5.38 mV | +2.08 % | 60 ns | 150 ns |
| Swap | 10, `vss` at 1 | 3.86 | 76.4 | 5.86 | 13.6 | 5.65 mV | +2.21 % | 63 ns | 153 ns |

| SKY130 | `outd` at | C(`ibias`, `outd`) | C(`ibias`, `vss`) | C(`outd`, `vss`) | `outd`'s wiring | Kick on `ibias` | `outa` 20 ns after | Within 1 % after | Within 0.2 % after |
| -- | -- | -- | -- | -- | -- | -- | -- | -- | -- |
| Schematic |  |  |  |  |  | 3.23 mV | +2.32 % | 75 ns | 182 ns |
| As drawn | 1 pitch | 9.56 | 91.9 | 5.95 | 20.4 | 6.16 mV | +4.42 % | 122 ns | 232 ns |
| d2 | 2 pitches | 8.43 | 91.9 | 6.09 | 19.4 | 5.81 mV | +4.17 % | 118 ns | 228 ns |
| d3 | 3 | 8.13 | 91.9 | 6.19 | 19.3 | 5.71 mV | +4.10 % | 117 ns | 227 ns |
| d5 | 5 | 7.96 | 91.9 | 6.34 | 19.3 | 5.66 mV | +4.06 % | 116 ns | 226 ns |
| d10 | 10 | 7.43 | 91.2 | 6.91 | 19.3 | 5.50 mV | +3.94 % | 114 ns | 224 ns |
| Shield | 2, `vss` at 1 | 6.70 | 91.9 | 9.23 | 20.8 | 5.27 mV | +3.78 % | 111 ns | 221 ns |
| Swap | 10, `vss` at 1 | 7.98 | 93.3 | 7.37 | 20.3 | 5.67 mV | +4.07 % | 116 ns | 226 ns |

- **What layout costs.** As drawn on GF180MCU, the kick is 2.5 times the
  schematic's, and `outa` takes 45 ns longer to come within 1 % and 50 ns longer
  within 0.2 %: the README's 7.05 mV and "43 to 50 ns longer". On SKY130, whose
  transistors couple more of their own, 1.9 times, 46 and 50 ns.
- **Spacing** buys little, and less with each pitch: two pitches take 18 %
  (GF180MCU) and 12 % (SKY130) off the coupling, ten 36 % and 22 %.
- **The shield** buys more than ten pitches of spacing: 46 % and 30 % of the
  coupling, 39 % and 30 % of what layout adds to the kick (7.05 to 5.38 mV, 6.16
  to 5.27 mV), and 17 and 11 ns of `outa`'s settling within 1 %. Its cost is
  capacitance to ground: `outd` gains 3.2 fF (3.3 fF) to `vss`, the substrate's
  included, and as its coupling to `ibias` goes, its wiring grows by 0.36 fF (2
  %); `ibias`'s capacitance to `vss` grows by 1.8 fF on GF180MCU, beside its
  wiring's 84 fF and its gates' 1.7 pF, and not at all on SKY130, as the shield
  takes what the substrate gave. Moving `outd` further behind the shield doesn't
  help: ten pitches away (swap) it has 0.47 fF (1.28 fF) more than two pitches
  away. Within 0.3 µm of each other the two nets' shapes are the same in both,
  so the difference is in coupling over longer distances, which the spike didn't
  trace.
- **Where the rest is.** With the shield, `outd` still has 3.39 fF (6.70 fF) to
  `ibias`, and the other outputs, whose columns are 16 µm away, have 1.13 fF
  (`outa`, 4 fingers) and 2.54 fF (`outc`, 8) on GF180MCU, 2.38 and 4.98 fF on
  SKY130: roughly in proportion to their fingers, 0.21 to 0.32 fF a finger on
  GF180MCU and 0.42 to 0.62 fF on SKY130, `outd`'s 16 included. In the drawn
  cell, `outd`'s drain straps run beside the gates' poly, within 0.3 µm, for
  65.7 µm on GF180MCU (`outc`'s 32.8, `outa`'s 16.4), and on SKY130 72.4 µm on
  `m1` and 33.8 µm on `li`. That coupling is mostly the transistors' wiring,
  which no column or track reaches, and what stays with the shield is over half
  of the drawn coupling: 54 % on GF180MCU, 70 % on SKY130. Fewer, wider fingers
  or a strap that leaves the gate sooner would change it, which is the picture's
  and the device's, not this proposal's.
- **What sees it.** The symmetry test's pairs compare nothing between these
  nets, as `outd` and `ibias` are each their own mirror image. Its same coupling
  compares the outputs' drains per finger, which the bank falls short of in
  every variant and lists in `known_violations`. With the shield, `outd`'s
  drains couple 0.21 fF a finger to `ibias` on GF180MCU, against 0.28 to 0.32 fF
  for the other outputs' (0.39 fF as drawn), and 0.42 fF on SKY130, against 0.59
  to 0.62 fF (0.60 fF as drawn): as far from alike as drawn on GF180MCU, eight
  times as far on SKY130: less coupling to one member needn't be more alike. To
  `vss`, `outd`'s drains then couple 0.49 and 0.58 fF a finger rather than 0.28
  and 0.37 fF, nearer the other outputs' (0.52 to 0.76 fF and 0.65 to 1.00 fF).
  The spec's DC tests see none of it: with the shield, its ratios at their worst
  conditions are the drawn layout's to four digits on both PDKs (1.008, 1.008,
  2.016 and 4.032 on GF180MCU).

### The double tail

Its picture used has a plain input pair at the ends of its row; its wanted
picture has the pair as a cross-coupled quad below its tail
(`input_pair: CROSS_COUPLED_QUAD`), whose pairs cross above the rows, as the
rows engine crossed every pair (the README's `p1` as the rows drew it then), or
below the quad (`quad_crossings: BELOW_QUAD`). Each is drawn as the schematic
declares its ports, with no edge, and with the edges where a SAR joins them
declared and each pin reaching only its edge (edges). The variants keep the
clocks' columns two or three pitches from the inputs' (c2, c3), three pitches
from the inputs', `fn`'s and `fp`'s (cs3), or three pitches from those and the
outputs' (cs6, every net that the double tail declares sensitive, below), the
outputs' (o2, o3) or all four aggressors' (a2, a3) two or three pitches from the
inputs', or flank each input column with `vss` columns (shielded; `guard` in the
spike's code). On GF180MCU, where a2 and a3 draw c2's and c3's layouts in the
plain picture, as the outputs' columns are far from the inputs' already:

| Picture | Variant | Cell (µm) | C(clock, each input) | C(`outn`, `inp`) − C(`outp`, `inp`) | C(`fn`, `inp`) − C(`fp`, `inp`) | Each input's wiring | Common move at the rising edge | Kickback | Decision | Offset from the regeneration |
| -- | -- | -- | -- | -- | -- | -- | -- | -- | -- | -- |
|  | Schematic |  |  |  |  |  | −3.45 mV | 159 µV | 303 ps | 0.0 µV |
| plain | as drawn | 12.34 × 21.93 | `clkb` 1.03 fF | −0.09 fF | +0.67 fF | 3.35 fF | −5.57 mV | 152 µV | 387 ps | 70 µV |
| plain | c2 | 13.46 × 21.93 | 0.64 | −0.09 | +0.68 | 3.00 | −4.86 | 152 | 387 | 70 |
| plain | c3 | 13.46 × 21.93 | 0.07 | −0.09 | +0.67 | 3.06 | −3.77 | 152 | 387 | 72 |
| plain | shielded | 14.58 × 21.93 | 0.04 | +0.01 | +0.35 | 3.85 | −3.79 | 149 | 388 | 68 |
| plain | edges | 12.26 × 21.93 | `clk` 0.03 | 0.00 | +0.36 | 1.80 | −3.57 | 149 | 373 | 70 |
| quad above the rows | as drawn | 16.18 × 39.12 | `clk` 1.32 | +1.03 | −0.05 | 8.73 | −1.15 | 249 | 452 | 141 |
| quad above the rows | c2, c3 | 17.30 × 39.73 | 0.13 | +1.05 | −0.03 | 8.89 | −2.90 | 256 | 466 | 63 |
| quad above the rows | cs3, cs6 | 17.30 × 39.73 | 0.13 | +1.05 | −0.03 | 8.89 | −3.19 | 255 | 459 | 65 |
| quad above the rows | o2 | 16.18 × 39.12 | 1.32 | −0.01 | +0.98 | 8.71 | −1.31 | 186 | 454 | 120 |
| quad above the rows | o3 | 17.30 × 39.12 | 1.32 | −0.01 | +0.98 | 8.69 | −1.32 | 180 | 451 | 119 |
| quad above the rows | a3 | 18.42 × 39.73 | 0.13 | −0.01 | +1.01 | 8.85 | −2.99 | 189 | 463 | 61 |
| quad above the rows | shielded | 21.78 × 39.73 | 0.10 | +0.03 | +0.05 | 10.92 | −3.00 | 166 | 485 | 122 |
| quad above the rows | edges | 14.58 × 39.12 | 1.24 | +0.28 | −0.01 | 8.39 | −1.38 | 168 | 428 | 130 |
| quad above the rows | edges, o2 | 14.58 × 39.12 | 1.24 | +0.04 | +0.98 | 8.47 | −1.40 | 181 | 428 | 112 |
| quad below it | as drawn | 15.06 × 39.12 | 1.33 | +0.70 | −0.02 | 8.28 | −1.07 | 218 | 430 | 124 |
| quad below it | o2 | 15.06 × 39.12 | 1.33 | +0.32 | +0.16 | 8.12 | −1.14 | 184 | 433 | 119 |
| quad below it | edges | 12.82 × 39.12 | 0.61 | 0.00 | +0.37 | 6.18 | −2.27 | 163 | 402 | 111 |
| quad below it | edges, cs3 | 12.34 × 39.73 | 0.08 | 0.00 | +0.37 | 6.01 | −3.32 | 159 | 401 | 72 |
| quad below it | edges, cs6 | 13.46 × 39.73 | 0.08 | 0.00 | +0.38 | 6.21 | −3.17 | 163 | 405 | 94 |

On SKY130:

| Picture | Variant | Cell (µm) | C(clock, each input) | C(`outn`, `inp`) − C(`outp`, `inp`) | C(`fn`, `inp`) − C(`fp`, `inp`) | Each input's wiring | Common move at the rising edge | Kickback | Decision | Offset from the regeneration |
| -- | -- | -- | -- | -- | -- | -- | -- | -- | -- | -- |
|  | Schematic |  |  |  |  |  | −0.26 mV | 328 µV | 215 ps | 0.0 µV |
| plain | as drawn, c2 | 10.77 × 20.69 | `clkb` 0.24 fF | −0.28 fF | +0.97 fF | 3.40 fF | −1.04 mV | 319 µV | 332 ps | −23 µV |
| plain | c3 | 12.03 × 20.69 | 0.20 | −0.28 | +0.97 | 3.38 | −0.66 | 327 | 334 | −24 |
| plain | a2 | 13.29 × 20.69 | 0.12 | +0.28 | +0.98 | 3.38 | −0.25 | 446 | 332 | −23 |
| plain | a3 | 15.47 × 21.15 | 0.11 | −0.04 | +0.35 | 3.76 | +0.24 | 323 | 358 | −24 |
| plain | shielded | 14.55 × 20.69 | 0.08 | −0.13 | +0.43 | 4.05 | −0.72 | 296 | 332 | −21 |
| plain | edges | 10.77 × 20.69 | `clk` 0.12 | −0.01 | +0.47 | 1.46 | +0.40 | 336 | 320 | −26 |
| quad above the rows | as drawn | 17.07 × 35.42 | `clk` 1.89 | +1.02 | +0.18 | 10.77 | +4.41 | 545 | 415 | 14 |
| quad above the rows | c2, c3 | 17.07 × 35.88 | 0.19 | +1.04 | +0.16 | 10.96 | +1.42 | 583 | 457 | 2 |
| quad above the rows | cs3, cs6 | 16.73 × 35.88 | 0.19 | +1.04 | +0.16 | 10.96 | +1.20 | 567 | 443 | 2 |
| quad above the rows | o2 | 17.07 × 35.42 | 1.89 | +0.02 | +1.18 | 10.75 | +4.46 | 417 | 416 | 9 |
| quad above the rows | o3 | 18.33 × 35.42 | 1.89 | +0.02 | +1.18 | 10.74 | +4.45 | 385 | 416 | 18 |
| quad above the rows | a3 | 18.33 × 35.88 | 0.19 | +0.02 | +1.17 | 10.93 | +1.46 | 422 | 455 | 8 |
| quad above the rows | shielded | 22.11 × 35.88 | 0.18 | +0.08 | +0.27 | 12.70 | +1.35 | 333 | 482 | 3 |
| quad above the rows | edges | 15.81 × 35.42 | 1.80 | +0.19 | +0.25 | 10.38 | +4.55 | 311 | 395 | 6 |
| quad above the rows | edges, o2 | 15.81 × 35.42 | 1.80 | +0.06 | +1.18 | 10.48 | +4.59 | 382 | 392 | 19 |
| quad below it | as drawn | 15.81 × 35.42 | 1.90 | +0.83 | +0.10 | 10.02 | +4.77 | 536 | 389 | 3 |
| quad below it | o2 | 15.81 × 35.42 | 1.90 | +0.37 | +0.28 | 9.88 | +4.84 | 417 | 399 | 12 |
| quad below it | edges | 12.03 × 35.42 | 0.90 | 0.00 | +0.46 | 7.31 | +2.78 | 289 | 375 | 7 |
| quad below it | edges, cs3 | 12.03 × 35.88 | 0.12 | 0.00 | +0.45 | 7.04 | +0.66 | 299 | 374 | 4 |
| quad below it | edges, cs6 | 13.29 × 35.88 | 0.11 | 0.00 | +0.44 | 7.35 | +1.07 | 298 | 379 | 6 |

(The quads with shielded inputs have 2 and 8 DRC violations: the scratch rule
joins the shields to `vss`'s tracks, whose ends meet at the axis closer than
`m2`'s space. They are one net's, and don't change the coupling.)

What each coupling costs, from the kickback at the nominal condition with it
replaced by capacitance to `vss` of the same value, in µV (a dash: not
measured):

| Picture, variant | GF180MCU: as extracted | without the outputs' coupling to the inputs | without `fn`'s and `fp`'s | without the clocks' to the inputs, `fn` and `fp` | SKY130: as extracted | without the outputs' | without `fn`'s and `fp`'s | without the clocks' |
| -- | -- | -- | -- | -- | -- | -- | -- | -- |
| plain, as drawn | 152 | 155 | 144 | – | 319 | 372 | 260 | – |
| plain, c3 |  |  |  |  | 327 | 379 | 266 | 343 |
| plain, a2 |  |  |  |  | 446 | 371 | 384 | 456 |
| plain, a3 |  |  |  |  | 323 | 332 | 300 | 323 |
| plain, edges | 149 | 149 | 145 | 149 | 336 | 338 | 306 | 340 |
| quad above the rows, as drawn | 249 | 156 | 242 | – | 545 | 275 | 538 | – |
| quad above the rows, c2, c3 | 256 | 161 | 249 | 254 | 583 | 309 | 576 | 563 |
| quad above the rows, cs3, cs6 | 255 | 160 | 248 | 254 | 567 | 293 | 561 | 563 |
| quad above the rows, o2 | 186 | 185 | 168 | – | 417 | 414 | 335 | – |
| quad above the rows, edges | 168 | 154 | 162 | 169 | 311 | 262 | 301 | 315 |
| quad above the rows, edges, o2 | 181 | 177 | 165 | 185 | 382 | 368 | 311 | 386 |
| quad below it, as drawn | 218 | 170 | 212 | 215 | 536 | 314 | 532 | 549 |
| quad below it, o2 | 184 | 168 | 177 | 184 | 417 | 317 | 401 | 427 |
| quad below it, edges | 163 | 163 | 154 | – | 289 | 289 | 267 | – |
| quad below it, edges, cs3 | 159 | 159 | 157 | 161 | 299 | 299 | 276 | 294 |
| quad below it, edges, cs6 | 163 | 163 | 156 | 159 | 298 | 298 | 275 | 290 |

The spec's decision and systematic-offset tests, at all their 60 and 2
conditions, on GF180MCU:

|  | Cell (µm) | Decision (limit 1.5 ns) | Kickback (limit 1 mV) | Systematic offset (limit 1 mV) | Energy |
| -- | -- | -- | -- | -- | -- |
| plain, as drawn (README) | 12.34 × 21.93 | 628 ps | 181 µV |  |  |
| plain, edges | 12.26 × 21.93 | 608 ps | 178 µV | 171 µV | 2.85 pJ |
| quad above the rows | 16.18 × 39.12 | 730 ps | 347 µV | 137 µV | 3.42 pJ |
| quad above the rows, o2 | 16.18 × 39.12 | 735 ps | 246 µV | 128 µV | 3.51 pJ |
| quad above the rows, o3 | 17.30 × 39.12 | 730 ps | 228 µV | 131 µV | 3.47 pJ |
| quad crossing below it (README) | 15.06 × 39.12 | 698 ps | 308 µV |  |  |
| quad, edges, below | 12.82 × 39.12 | 658 ps | 194 µV | 151 µV | 3.11 pJ |
| quad, edges, below, cs3 | 12.34 × 39.73 | 656 ps | 190 µV | 152 µV | 3.16 pJ |
| quad, edges, below, cs6 | 13.46 × 39.73 | 661 ps | 189 µV | 153 µV | 3.20 pJ |

The quad above the rows is the README's (730 ps, 347 µV). On SKY130, where the
quad above the rows decides wrongly or not at all at some of the 60 conditions,
with its outputs two pitches from its inputs as without (the plain pair is too
slow at 6 of them, the block's known failure after layout), the worst kickback
falls from 686 to 515 µV (o2; 496 µV three pitches away), and the systematic
offset from 158 to −46 µV. With the edges declared and its pairs crossing below
the quad, it still decides wrongly or not at all at some conditions, but kicks
back 471 µV at its worst, its systematic offset is 9 µV, and a decision takes at
most 1.228 pJ, within the 1.2625 pJ that the spec allows (1.25 × 1.01 pJ); with
the clocks kept from the inputs, `fn` and `fp` too (cs3), 481 µV, −12 µV and
1.255 pJ; from the outputs as well (cs6), 484 µV, −6 µV and 1.278 pJ, over the
limit.

- **The clocks.** In the plain picture on GF180MCU, `clkb`'s pins are the
  inputs' neighbours, 1.03 fF to each (the README's finding 6), and the inputs
  move together 2.1 mV more than the schematic's at the rising clock edge, 1.7
  mV more at the falling one. Two and three pitches take its coupling to 0.64
  and 0.07 fF and the common move to −4.86 and −3.77 mV (−3.45 mV in the
  schematic), and move the kickback by 0.2 µV, the decision time by 0.2 ps at
  most and the offset by 1.7 µV at most; at three pitches `vdd`'s column lands
  between, a shield by chance. In the quad above the rows, `clk` on the axis
  between the inputs' columns (1.32 fF, 1.89 fF on SKY130) moves them up at its
  rising edge: against the transistors' own move on GF180MCU (−1.15 rather than
  −3.45 mV), by 4.4 mV on SKY130's smaller DAC. Kept from the inputs alone (c2,
  c3), it lands beside `fn` and `fp` (`C(clk, fn)` 1.32 rather than 0.15 fF on
  GF180MCU, 2.02 rather than 0.29 fF on SKY130), and the decisions take 3 %
  (GF180MCU) and 10 % (SKY130) longer and 10 % and 17 % more energy (2622
  against 2380 fJ, 944 against 807 fJ), and the kickback is 3 % and 7 % more.
  Kept from the inputs, `fn` and `fp` too (cs3), it moves to the cell's edges
  and `vdd`'s column takes the axis (`C(clk, fn)` 0.45 fF on GF180MCU, 0.71 fF
  on SKY130): the decisions take 1.6 % and 6.6 % longer than as drawn and 7.8 %
  and 12.6 % more energy (2566 and 908 fJ), and the kickback is 2 % and 4 %
  more, in a cell 7 % wider on GF180MCU and 2 % narrower on SKY130. Kept from
  the outputs as well (cs6), from every net that the double tail declares
  sensitive, as a rule that reads the declaration would, it draws the same
  layout: at the cell's edges the clocks are three pitches from the outputs
  already. With the edges declared and the crossing below the quad, the two
  rules differ. Both take the clock's coupling to each input from 0.61 to 0.08
  fF on GF180MCU (0.90 to 0.12 and 0.11 fF on SKY130). Kept from the inputs,
  `fn` and `fp` alone (cs3), `clkb`'s column takes the axis, between the
  outputs' columns, which the declaration names sensitive too: its coupling to
  each output goes from 0.33 to 0.51 fF on GF180MCU (0.40 to 0.73 fF on SKY130),
  one sensitive net traded for another. Here the bench sees nothing of it, as
  `clkb` falls while the switches M5 and M6 still hold the outputs at ground,
  and rises after the decision: without the clocks' coupling to the outputs in
  the extracted netlist, the kickback and the decision are the same to 0.1 µV
  and 0.1 ps at the nominal condition on both PDKs, and the offset from the
  regeneration moves by 0.9 µV at most. So cs3 costs little either way: on
  GF180MCU the kickback is 2 % less (159 against 163 µV; 190 against 194 µV at
  the worst condition) and the offset from the regeneration 72 rather than 111
  µV, in a cell 4 % narrower; on SKY130 the kickback is 3 % more (299 against
  289 µV; 481 against 471 µV at the worst condition), in a cell as wide; the
  decisions are as fast, and take 2.5 % (GF180MCU) and 3.0 % (SKY130) more
  energy at the nominal condition (2244 against 2190 fJ, 773 against 750 fJ); at
  the spec's worst condition on SKY130, 1.255 pJ, within the 1.2625 pJ that it
  allows. Kept from all six (cs6), `clkb` stays off the axis (0.30 fF to each
  output on GF180MCU, 0.37 fF on SKY130) and `vdd`'s column takes it, which
  costs width and energy: the cell is 5 % wider on GF180MCU (13.46 against 12.82
  µm) and 10 % on SKY130 (13.29 against 12.03 µm), and a decision takes 3.8 %
  more energy at the nominal condition on GF180MCU (2275 against 2190 fJ) and
  4.9 % more on SKY130 (787 against 750 fJ). At the spec's worst condition on
  SKY130 that is 1.278 pJ, over the 1.2625 pJ that the spec allows, which the
  layout without the rule (1.228 pJ) and cs3 meet. The kickback is as without
  the rule on GF180MCU (163 µV; 189 against 194 µV at the worst condition) and 3
  % more on SKY130 (298 against 289 µV; 484 against 471 µV at the worst
  condition), the decisions 0.6 % and 0.9 % slower, and the offset from the
  regeneration 94 rather than 111 µV on GF180MCU. The offset from the
  regeneration moves by tens of microvolts in every variant (141 to 63 and 65 µV
  on GF180MCU in the quad above the rows), against the 1 mV that the spec allows
  without mismatch, and the difference between the inputs at the rising edge is
  within 0.5 µV where the clocks are kept from the inputs, as the symmetry test
  makes the couplings equal (with `clk` on the axis between them below the quad,
  its 2.1 aF more to `inp` than to `inn` part them by 4.0 µV, and 1.5 aF by 4.7
  µV on SKY130, until the falling edge). Here a clock's common move returns at
  its next edge, and a SAR's two arrays turn it into a difference only by their
  mismatch: 1 % of 2 mV is 20 µV. The StrongARM's clock shows that equal within
  the tolerance isn't always enough (commit 09d0bf6fe).
- **The outputs couple unequally, and the kickback sees it.** In the quad above
  the rows, each input's columns stand beside the other side's output:
  `C(outn, inp)` is 1.38 fF and `C(outp, inp)` 0.35 fF (1.44 and 0.42 fF on
  SKY130), which the symmetry test passes, as each has its mirror image's. As
  the outputs part before the latch commits, the difference moves the inputs
  apart: 93 µV of the 249 µV of kickback at the nominal condition on GF180MCU,
  270 of 545 µV on SKY130. Two pitches (o2) leave 0.01 fF (0.02 fF), with no
  area on either PDK, and the kickback falls by a quarter at the nominal
  condition (249 to 186 µV, 545 to 417 µV) and by 29 % and 25 % at the worst
  (347 to 246 µV and 686 to 515 µV; three pitches, 228 and 496 µV, in a cell 7 %
  wider). The decisions are within 1 % as fast, and a decision takes 3 %
  (GF180MCU) and 5 % (SKY130) more energy.
- **Spacing them moves `fn` beside the inputs.** The rule pushes the outputs'
  columns out a slot, and `fn`'s column (`fp`'s on the right) takes the slot
  that they leave, beside `inp`'s: on GF180MCU from −3.69 to −2.57 µm, with
  `inp`'s at −1.86 µm, and on SKY130 from −3.825 to −2.565 µm, with `inp`'s at
  −1.645 µm. `C(fn, inp)` goes from 0.42 to 1.54 fF on GF180MCU, and
  `C(fn, inp) − C(fp, inp)` from −0.05 to +0.98 fF (+0.18 to +1.18 fF on
  SKY130), so the unequal coupling that reaches `inp` from the outputs, `fn` and
  `fp` together is 0.98 and 0.97 fF before and after (1.20 and 1.19 fF). The
  kickback falls all the same, as `fn` and `fp` part less than the outputs
  before the latch commits: the spacing takes 63 of the outputs' 93 µV on
  GF180MCU (128 of 270 µV), and `fn`'s and `fp`'s new coupling costs 18 µV (82
  µV). Keeping the clocks from the inputs (c2, c3, a3) moves them beside `fn`
  and `fp` in the same way.
- **What is built does more.** With the edges declared and the quad's pairs
  crossing below it, the outputs' pins reach the top edge from the latch, the
  inputs' the bottom edge from the quad, and no input's column climbs through
  the latch stage: the outputs' columns don't overlap the inputs' in height, and
  couple nothing to them, on both PDKs. The kickback at the nominal condition is
  163 µV on GF180MCU and 289 µV on SKY130, against 186 and 417 µV for the spaced
  quad above the rows; its worst 194 against 246 µV on GF180MCU and 471 against
  515 µV on SKY130, its decisions 10 to 11 % sooner at the nominal condition
  (402 against 452 ps on GF180MCU, 375 against 415 ps on SKY130) and 658 against
  730 ps at the worst condition on GF180MCU, in a cell 21 % (30 %) narrower than
  the quad above the rows. Spacing the outputs then draws the same layout (o2)
  or one 2.6 µV worse (o3). With the edges but the crossing above the rows, the
  inputs' columns still climb past the outputs' to their crossing: 0.28 fF of
  unequal coupling on GF180MCU (0.19 fF on SKY130), and spacing them moves `fn`
  beside `inp` again, from 168 to 181 µV (311 to 382 µV). What stays is `fn`'s
  and `fp`'s unequal coupling to the inputs, 0.37 fF (0.46 fF), which costs 9 µV
  (22 µV). The plain pair with the edges declared loses its outputs' coupling to
  the inputs too, and decides in 608 rather than 628 ps at the spec's worst
  condition on GF180MCU; on SKY130 it decides in 320 rather than 332 ps at the
  nominal condition, but kicks back 336 rather than 319 µV, as the outputs'
  coupling that cancelled part of the pair's own goes with the rest.
- **Shielded inputs cost width and capacitance.** Two columns of `vss` beside
  each input column take the cell from 12.34 to 14.58 µm wide (18 %) in the
  plain picture, from 16.18 to 21.78 µm (35 %) in the quad, and add 0.5 fF (15
  %) and 2.2 fF (25 %) to each input on GF180MCU, which the DAC's top plate
  sees. In the quad they also take the inputs' coupling to each other, beside
  each other in the quad's middle, from 2.7 to 0.8 fF, which lowers the kickback
  further (166 µV), but its decisions take 7 % longer (485 against 452 ps).
- **Less unequal isn't always less kick.** In the plain picture on SKY130,
  `C(outp, inp)` is 0.58 fF and `C(outn, inp)` 0.30 fF, and that difference
  pulls against the input pair's own kickback: 319 µV after layout, 372 µV
  without it, 328 µV in the schematic. Two pitches (a2) move the outputs'
  columns out past the inputs', the difference changes sign, and the kickback is
  446 µV; three (a3) balance it, and take `fn`'s from 0.97 to 0.35 fF, at 323
  µV, in a cell 44 % wider, 12 % of which keeping the clocks three pitches away
  alone costs (c3). Whether an unequal coupling helps or hurts depends on its
  sign and on when the aggressor moves; the spec's kickback says which.
- **`fn` and `fp`.** In the plain picture, `fn`'s column runs beside `inp`'s
  gate wiring, and `fp`'s nowhere near it: 0.67 fF on GF180MCU, which costs 8 µV
  of the 152 µV of kickback at the nominal condition, and 0.97 fF on SKY130,
  which costs 59 of 319 µV. So the plain picture on GF180MCU, with 0.09 fF of
  the outputs' unequal coupling, has more of `fn`'s, and on SKY130 the largest
  unequal coupling to the inputs is `fn`'s, not the outputs'.

### What the numbers say

These are the original spike's electrical comparisons. The later
[column-spacing evidence](#column-spacing-evidence) also measures metal coverage
and establishes a useful alternative to the adopted shield.

- Where a block's columns stand inside its rows' width, as in the mirror bank, a
  grounded column between costs nothing but a little capacitance to ground, and
  buys more than any spacing. Where columns set the width, as in the double
  tail, every column of spacing or shield is a pitch of width; there what is
  built did more than spacing, and narrowed the cell: pins that reach only their
  edge, and pairs that cross next to their rows.
- What counts is the coupling that reaches the victim's signal from every net
  that swings, the victim's neighbours that integrate included: all of it for a
  single net such as `ibias`; for a pair's net, the difference between an
  aggressor's coupling to it and to its image, times how far the aggressor
  swings while the victim matters. An aggressor that is its own image reaches
  the pair within the symmetry test's tolerance, which was harmless in the
  double tail and was most of the StrongARM's offset without mismatch: its
  swing, and when it swings, tell them apart.
- Moving one net's columns moves others into their places: spacing the outputs
  and moving the clocks put `fn` and `fp` beside the inputs, and keeping the
  clocks from the inputs, `fn` and `fp` but not the outputs put `clkb` between
  the outputs. A measure must count every net that swings, and a rule that sees
  only some can trade one coupling for another.
- The extraction measures coupling directly, and the two-wire figures predict
  the columns' share of it from the drawn cell within 6 % on GF180MCU and 19 %
  on SKY130. Neither says what coupling does to the circuit, which can be
  nothing (the double tail's clocks), a third to a half of the kickback (the
  quad's outputs), or a cancellation that a smaller coupling undoes (the plain
  pair on SKY130). The spec's benches say that.
- Column rules reach only the columns' share. In the mirror bank and the Miller
  OTA most of it is in the transistors.

## Goals and non-goals

Goals:

- **Intent apart from technique.** The schematic says which nets are sensitive
  and which aggress, as it says which parts are mirror images and where a parent
  joins a port; the plan says how far apart columns stand and what stands
  between, and validation and checks keep each to its role.
- **Measured, not asked for.** Coupling is measured from the extraction,
  aggressor by aggressor, and what it does by the spec's benches, in the
  circuit's terms, so that any technique that gains as much counts the same.
- **Every technique with its check from the cell.** A shield or a spacing that
  the plan states is checked from the drawn cell's shapes by `finish`, whoever
  wrote the plan.
- **Nothing drawn changes until a block chooses it.** The plan's new statements
  come unused, with the golden hashes unchanged; then a block chooses them
  through its parameters, and a sweep compares them.
- **One rule for where columns stand.** Shields and spacing extend
  `place_columns` beside the keep-outs of groups proposal's step 10, so that a
  column's free places are one computation.

Non-goals:

- **Substrate coupling.** Guard rings are groups proposal's step 9, gated on a
  measure of substrate coupling that nothing has: Magic's substrate is no model
  of it (commit e50b94e83). Wells only as wide as their rows are its steps 3 and
  4\. This proposal is about capacitance between wires.
- **Coupling inside the transistors.** The drain's strap beside its own gate is
  the device's wiring and the picture's (fingers), not a routing rule's.
- **A pair's own nets coupling to each other** (commit 7d00ab13a: 3.7 fF between
  `fn` and `fp` on a crossing's four tracks). Each is the other's image, so
  `layout().coupling` excludes their mutual capacitor. The crossing's style
  (rows_scaffolding.md's step 2, `TWO_TRACKS`) controls that capacitance;
  electrical matching requirements are declared separately (concepts.md).
- **The parent's wiring over a block.** A parent's `connect` runs on `m4`; which
  of its wires cross a block's sensitive nets is the parent's, which can declare
  the child's nets sensitive through its own ports when it has them.
- **Choosing shielding or extra spacing from intent.** Step 4 only completes
  column-placement order. Technique selection and performance optimization
  remain the author's or an external exploration tool's.

## Declaring sensitive nets and aggressors

### The declaration (implemented)

```python
from ledare.schematic.intents import (
    Aggressor, ParasiticSymmetry, Sensitive, Symmetric, precise_match,
)

@schematic(
    parameters=MirrorBankParameters,
    # The outputs switch when the bank is a DAC's unit sources, and every
    # step on one kicks ibias, the gate of every unit (README.md, finding 3).
    # ibias is sensitive as a bias port.
    intents=[
        Symmetric(("M1", "M2")),
        ParasiticSymmetry(),
        *precise_match(("M0", "M1", "M2", "M3", "M4")),
        *precise_match(("M1", "M2")),
        *(Aggressor(net) for net in ("outa", "outb", "outc", "outd")),
    ],
    ports=[bias("ibias"), out("outa"), ..., ground("vss")],
    ...
)
```

```python
@schematic(
    parameters=DoubleTailParameters,
    # The inputs are the DAC's top plates. fn and fp integrate their
    # difference, and fall from the supply as they do, beside the inputs'
    # gates. The outputs regenerate from a small difference, which the
    # clocks' edges must not move, and then swing from ground to the
    # supply. The clocks are aggressors as clock ports.
    intents=[
        # Its structural and matching declarations also remain here.
        *(Sensitive(net) for net in ("inp", "inn", "fn", "fp", "outp", "outn")),
        *(Aggressor(net) for net in ("fn", "fp", "outp", "outn")),
    ],
    ports=[inp("inp"), inp("inn"), clock("clk"), clock("clkb"), ...],
    ...
)
```

- `Sensitive(net)` names a signal whose capacitive disturbance matters:
  high-impedance nodes, inputs held by a capacitance, references, integrating
  nodes, a latch's outputs before they regenerate. `Aggressor(net)` names a net
  that switch: clocks, outputs that swing, a DAC's switched outputs, nodes that
  fall from a supply in each cycle. Either may name ports or internal nets, and
  a net may be in both. The StrongARM's outputs are aggressors of its inputs
  (commit 09d0bf6fe) and victims of its clock (commit 09d0bf6fe); the double
  tail's `fn` and `fp` integrate the input and kick it back. The StrongARM could
  add `Sensitive` for `inp`, `inn`, `outp` and `outn`, `Aggressor` for `outp`
  and `outn`, and its internal nodes in both, as the double tail's `fn` and
  `fp`.
- A `bias` port is sensitive and a `clock` port an aggressor without being
  named: their roles say so, and the mirror bank's README noted that nothing
  read them. A block whose bias port isn't sensitive has nothing to bound in its
  spec; one whose clock doesn't switch is no clock. These defaults are read from
  the ports where the declarations are read (`Block.sensitive`,
  `Block.aggressors`), not stored.
- Code generators use
  `netlist.add_intents(Sensitive("ibias"), Aggressor("out"))`. A
  parameter-dependent `intents=` function returns the same immutable values. The
  original `sensitive=` / `aggressors=` keywords and separate mutation methods
  are not added: all schematic declarations compose through one API.
- `circuit.proto`'s `Intent` has two added kinds, `Sensitive` and `Aggressor`,
  each naming one net, for the nets that the block names. Intents are where a
  module keeps its intent ("intent that layout and lints act on": matched
  groups, symmetric and mirrored pairs), and are part of its content, so a block
  that declares its nets gets a new module name and its golden entries new
  hashes with the same shapes (decisions/schematics.md, on groups). A block that
  declares nothing keeps its name, whatever its ports' roles.

`Block.intents` and `describe_intents()` expose these as coupling
classifications, including role defaults and their sources. Declarations
deduplicate independently of order and survive circuit protobuf round trips.
They classify local nets only; a parent's contract does not automatically
inherit its children's classifications.

These are classifications rather than quantitative acceptance requirements.
There is no mandatory coverage check that every sensitive net has a Spec bound.
The author writes any coupling expectation explicitly; numerical targets and
circuit-level behavior remain in the ordinary Spec. Existing structural,
geometric and electrical equality requirements continue to apply independently.

### Not a level

Matching presets expand to explicit geometric and electrical requirements. Their
geometric techniques stand in for mismatch effects that the models do not all
capture (see [matching.md](done/matching.md)). Wiring coupling has a direct
extracted measure: the extraction gives each capacitance between two nets, and
the two-wire figures give the columns' share of it from the drawn cell. A level
here would ask for techniques where the measure can say whether they are needed,
and the spike finds them unneeded where something built does it (the double
tail's quad, whose pins at their edges and crossings below it leave its outputs
nothing to couple to its inputs), not enough (the mirror bank's shield, which
leaves over half of the coupling in the transistors), partly undone (the quad
above the rows, where spacing the outputs cut the kickback by a quarter but
moved `fn` beside the inputs, whose new coupling cost 18 µV of it, 82 µV on
SKY130), or harmful (the plain pair on SKY130, where spacing turned a
cancellation into a kick). So the intent names the nets, and the extraction
measures what any technique does.

### The measure: `layout().coupling` (implemented)

The mirror bank's spec bounds the coupling into its bias from its outputs, which
step alike in a DAC, so their capacitances add
([mirror_bank.spec](../../blocks/mirror_bank/mirror_bank.spec)):

```python
"coupling": test(
    expect = [
        at_most(
            sum(abs(layout().coupling["ibias"])),
            r().max_ibias_coupling,
            label = "ibias_coupling",
        ),
    ],
    doc = "Wiring from outputs that may step together into the common bias.",
),
```

- `layout().coupling["net"]` gives the extracted wiring's capacitance between a
  sensitive net and each of the block's aggressors but the net itself and its
  mirror image, in farads, by aggressor. For a net that the schematic's
  structural pairs map to another net, `inp` to `inn`, each is the aggressor's
  capacitance to the net less its capacitance to the net's image, signed: what
  the aggressor puts on the pair's difference for each volt that it moves. An
  aggressor that is its own image, a clock on the axis, gives what its two
  couplings differ by, which the symmetry test keeps only within its tolerance.
- A spec weighs each by the aggressor's swing and bounds the sum: the charge
  that the wiring can put on the victim's signal, over the victim's capacitance,
  a kick in volts. Where the aggressors move alike, as the mirror bank's outputs
  in a DAC, the capacitances add, as above. The swing is the spec's, as it
  depends on the use and on when the victim matters: until the double tail's
  latch commits, its outputs part by a tenth of the supply, and `fn` and `fp` by
  less; its clocks swing the supply at their edges, the StrongARM's as its
  outputs begin to regenerate, which is why its 6.1 aF matter there.
- The symmetry test's tolerance, the same for every capacitance, can't tell
  those apart: it ranks the StrongARM's 6.1 aF below the outputs' unequal
  capacitances to `vdd` and `vss`, which don't swing. Weighted by the swing,
  `layout().coupling["outp"]` names the clock, and a sweep that ranks by it puts
  a layout without the difference ahead of the drawn one. Neither the bound nor
  the benches fail it: the bound is set from the adopted layout (below), so the
  StrongARM's drawn layout would set its own, and the benches see what the
  difference costs within their limits, on GF180MCU 0.25 mV of offset without
  mismatch at the offset test's common mode, half the supply, against the 5 mV
  that it allows the mean, and 19 ps (2.7 %) of the worst decision. For commit
  09d0bf6fe the measure points and ranks; it doesn't gate.
- Before layout it is zero, as the schematic has no wiring; after it, the
  extracted netlist's, which the post-layout block carries (`ExternalSpice`). So
  the expectation is the same before and after layout, as the area's is, and a
  sweep's table has it as a column.
- It uses the shared `parasitics.capacitances` query, in farads, grouping RC
  nodes by their known flat schematic nets. Intrinsic MOS capacitances remain in
  the models and are excluded. Verified extracted blocks retain their source
  schematic as metadata for these names, classifications and structural images;
  this does not add devices or intents to their simulated SPICE.
- This is a pure query and needs no declared solver session. Behavioral tests
  name their measurements in `measures`, as described in
  [simulations.md](../simulations.md). Checks consume prepared results; they do
  not run the original spike's immediate simulator calls.
- Unknown or non-sensitive query nets raise an error even before layout. A bare
  external SPICE block without source-schematic metadata cannot supply this
  query.

**The bound catches regressions.** For the two blocks here, a bound from the
budget, the kick that the use allows times the victim's capacitance over the
aggressors' swing, separates none of the spike's variants as their benches do.
In the double tail, `layout().coupling["inp"]` has the outputs' unequal coupling
`C(outn, inp) − C(outp, inp)` once from each output, and each output moves half
of their difference, so their term is that capacitance times the difference,
which the table bounds:

| Block, PDK | Budget | Swing | Bound | What fails it |
| -- | -- | -- | -- | -- |
| double tail, GF180MCU | the 1 mV kickback limit less the schematic's 190 µV, on the 1.74 pF DAC | the outputs part by a tenth of the supply, 0.33 V, until the latch commits | 4.27 fF of the outputs' unequal coupling to the inputs | nothing: the quad above the rows has 1.03 fF, and kicks back 347 µV at its worst |
|  |  | the supply, 3.3 V | 0.43 fF | the quad above the rows (1.03 fF, 1.05 fF with its clocks kept away) and the quad crossing below it without the edges (0.70 fF), whose kickback passes (347 and 308 µV at their worst). Not the quads with their outputs spaced (0.01 fF above the rows, 0.32 fF below) or their inputs shielded (0.03 fF), nor those with the edges declared (0.28 fF above the rows, none below), nor the plain pair (0.09 fF) |
| double tail, SKY130 | the limit less the schematic's 447 µV, on 640 fF | 0.18 V | 1.97 fF | nothing: the quad above the rows has 1.02 fF |
|  |  | 1.8 V | 0.20 fF | the quad above the rows (1.02 fF, 1.04 fF with its clocks kept away), whose kickback passes at 686 µV at its worst; the quad crossing below it without the edges (0.83 fF), and with its outputs spaced (0.37 fF); and the plain pair as drawn (0.28 fF), whose kickback passes at 436 µV, and as c2, c3 and a2 draw it. Not the quad above the rows with its outputs spaced (0.02 fF) or its inputs shielded (0.08 fF), nor the quads with the edges declared (0.19 fF above the rows, none below), nor the plain pair in a3, shielded or with the edges declared (0.04, 0.13 and 0.01 fF) |
| mirror bank, either | none: its spec has no DAC | its outputs' steps, alike | what the drawn layout takes, with a quarter more: 13.8 fF on GF180MCU (11.05 fF taken), 24.1 fF on SKY130 (19.28 fF) | nothing, the shield's layout included (8.17 and 16.44 fF). Set from the shielded layout once it is adopted, 10.2 and 20.6 fF, the drawn layout would fail on GF180MCU and pass on SKY130: an accident of the quarter, not a budget |

`fn`'s and `fp`'s terms are small beside these: by what their coupling cost in
the spike, they part by 20 to 45 mV while they kick the inputs. So a spec bounds
the weighted coupling as it bounds its area, from what its adopted layout takes,
with a quarter more, and its README says that the bound is no budget's.

**The reward is a bench.** What sees a technique's gain is a bench that measures
what the coupling does: the double tail's kickback (−29 % and −25 % at the
quad's worst condition for its outputs spaced, and more for its ports' edges),
the Miller OTA's slew rate, and for the mirror bank the step test of step 6,
whose nominal regression check is now built
([Step 6 as built](#step-6-as-built)). `coupling` is the cheap part, which a
search can read as soon as a variant is extracted, before simulating it, which
says which aggressor, and which ranks a sweep's variants without failing them.

### Validation

`validate.py` checks that each named net is the module's; that no supply or
ground is either, as those are what shields tie to; and that a sensitive net's
mirror image under the schematic's pairs is sensitive too, so that a pair's
difference is defined. An aggressor's image needn't be one: the folded cascode's
`x`, `out`'s twin, "ends each step about where it started" (its finding 4), so
it declares `out` alone, and `layout().coupling["inp"]` counts `out`'s
capacitance to `inp` less its capacitance to `inn`. A net may be both sensitive
and an aggressor.

## Shields and spacing in the plan

Built as steps 2 to 4, and deleted with the rows engine in commit 6e86266a7;
stick diagrams state shields and spacings instead
([stick_format.md](../stick_format.md#other-statements)).

### The statements

Shields and spacing are implemented stack-local routing choices, beside a
`Stack`'s columns, crossings, ports and channels. `Plan` owns the placement
graph and its object identities. Independent stacks compose through `Beside`,
each with its own local axis and routing order, as implemented in
[groups.md](groups.md). Shields follow exported columns to the composition's
envelope; packing reserves their extended reach and `finish` checks them in each
translated frame. Declared bounded exits reserve shield metal and via footprints
before placing their landings.

`Shield`/`Stack.shield` and `Spacing`/`Stack.spacing` are stored separately from
ordered row items: the position of a row, tap or `crossing` has spatial meaning;
the order of routing constraints does not. Build an uncompleted stack with
`stack(...)` to state these choices before the generator places columns.
`Layout.stack` completes routing when called; adding a shield afterwards may
conflict with columns it has already placed. `Layout.plan` completes the
constrained stack, and `Layout.rows` draws the stack or plan, replacing the
original sketch's `Layout.plan_rows`.

The mirror bank's rows as its rows-engine layout stated them, with `vss`'s
columns either side of `ibias`'s if its parameters asked for them:

```python
from ledare.layout.layout import stack

items: list[Item] = [tap("vss"), *rows[0:2], tap("vss"), *rows[2:4]]
items += [tap("vss"), *rows[4:6], tap("vss")]
core = stack("core", rows=tuple(items))
if p.ibias_shield:
    core = core.shield("ibias", by="vss")
layout.rows(core)
```

The double tail's quad above the rows, its outputs' columns two pitches from its
inputs', as the spike's o2 drew it (step 3; with its ports' edges declared and
its pairs crossing below the quad, it would change nothing):

```python
core = stack(
    "core",
    rows=(
        tap("vdd"),
        "M11 M9 | M10 M11",
        "M7 M5 | M6 M8",
        tap("vss"),
        "M0    | M0",
        "M1 M2 | M1 M2",
        "M2 M1 | M2 M1",
        tap("vss"),
        "M3 | M4",
        tap("vdd"),
    ),
)
core = core.spacing(("outp", "outn"), ("inp", "inn"), pitches=2)
layout.rows(core)
```

- `Shield(net, by=...)`, added by the immutable `core.shield(...)` editor: each
  column of `net` flanked by a column of `by`, a supply or ground with a tap
  row, one column pitch to each side, over the column's extent. A shield column
  between two shielded columns two pitches apart serves both.
- `Spacing(a, b, pitches=k)`, added by the immutable `core.spacing(...)` editor:
  no column of a net in `a` within `k` column pitches of a column of a net in
  `b`, where their extents overlap; `a` and `b` are each a net or a tuple of
  nets. It holds for the nets' mirror images too, so
  `spacing("outn", "inp", pitches=2)` keeps `outp` from `inn` as well, and
  `spacing(("outp", "outn"), ("inp", "inn"), pitches=2)`, which is its own
  image, keeps every output's columns from every input's, as the spike's o2 did.
  What a statement keeps apart doesn't depend on where the plan crosses its
  nets.
- `Stack.shields` and `Stack.spacings` are stored in its protobuf beside local
  routing, separately from `rows`. Their immutable editors preserve local
  row/tap/group references. For a retained plan, use
  `plan.with_placement(plan.placement.shield(...))`, preserving its ID history.
  Completion fills open choices; editing an already completed stack retains its
  explicit choices and validation reports conflicts. Storage, `describe` and the
  checks must preserve and inspect these statements. The old flat `RowsPlan`,
  global `constraints=` keyword and integer row-edit API are not compatibility
  requirements.
- A block that offers them declares a parameter, and its layout generator states
  them when it is set, as the StrongARM offered its pins' reach.

### The rules

To layout.md's "What the library decides" (deleted with the rows engine in
Commit 6e86266a7), beside groups proposal's rule 5:

- **The columns' x.** A column's free places are those at least a column pitch
  from every placed column whose extent overlaps its own, outside the spans that
  clear groups keep (rule 5), and at least `k` pitches from the placed columns
  of the nets that a spacing keeps it from. A shielded net's column takes an x
  whose neighbours a pitch to each side are free for its shield, or already its
  shield's, and its shield's columns are placed with it.
- **A shield's column** spans the shielded column's extent, and is joined to
  every rail of its net's tap rows that it crosses, by the via stack that joins
  a column to a rail. Validation requires at least one such rail in the extent,
  so that no shield floats; it is joined to no track, so that no channel's
  tracks change for it. (The spike joined its shields to `vss`'s tracks too,
  which stretched them, and in the quads brought two of them closer than `m2`'s
  space at the axis.)
- **Mirror images.** A shield or spacing holds for the images of its nets; one
  whose nets are their own images, as sets, is its own image, so a symmetric
  plan stays symmetric.

### With keep-outs and rings

- **Keep-outs** keep the columns of nets that aren't a group's off its rows'
  span, which matched gates need ("no unrelated metal"). Shields and spacing act
  between named nets' columns wherever they are, and a sensitive net's own
  column is in its group. They compose: a clear group around the double tail's
  input pair keeps `clkb` off its gates on GF180MCU, and a shield keeps a
  neighbour from the inputs' columns beside the group. All three are limits on
  where `place_columns` may put a column, so they are one search: this
  proposal's step 2 adds its limit to the search that groups proposal's step 10
  built in commit 13ce59872.
- **Rings** are about the substrate, which nothing here measures. A tap row
  across the cell is also a grounded rail between two channels, a capacitive
  shield too, which the extraction would see; an own extent narrows it to the
  island's width (groups.md, step 4), which leaves the channels' tracks beyond
  it unshielded. The spike didn't measure that shield; where a block's tracks
  couple (step 5 here), the extraction is the measure of what an own extent's
  narrower tap row costs.

### Not yet: tracks, layers and planes

- **Tracks.** A spacing or shield of tracks needs an empty index or a track of
  the shield's net between two nets' tracks in a channel, which the capacitor
  array draws with raw shapes. The two blocks' declared nets do share channels:
  in the double tail's latch's gate channel the tracks are
  `clkb | outn(L) outp(R) | fn fp` on GF180MCU and
  `outn(L) outp(R) | fn fp | clkb` on SKY130, and in the mirror bank's middle
  channel `outa(L) outb(R) | ibias outa(R) outb(L) | vss`, `ibias` on one index
  with two outputs and next to two more. What the tracks carry is small beside
  the rest. On SKY130, `fn`'s track runs within 0.3 µm of `clkb`'s for 4.1 µm
  and of `outn`'s for 2.5 µm: at the two-wire figure for neighbouring tracks,
  about 0.21 fF of `fn`'s 1.02 fF to `clkb`, which `fp` has too, and 0.13 fF of
  the 0.21 fF by which `outn` couples more than `outp` to `fn`. On GF180MCU, and
  in the mirror bank on both PDKs, as drawn, no stretch of a declared net's
  track runs within 0.3 µm of an aggressor's track (the probe's `--near-pairs`).
  Step 5 waits for a block where tracks carry a share of `coupling` that a bench
  sees.
- **Layers.** The rows draw straps on `m1`, tracks on `m2` and columns on `m3`,
  and `m4` is the parent's (layout.md); a sensitive net's column on another
  layer is no longer a column of the rows. Across one layer, coupling falls to a
  third or a half, which a block that draws its own wiring can use with raw
  shapes.
- **Planes.** As Magic extracts them, a grounded plane under two neighbours
  leaves their coupling as it was and adds capacitance to ground, so nothing
  would reward one.

## Checks and measures, from cheap to expensive

| Stage | Time | What it gives |
| -- | -- | -- |
| Plan validation | milliseconds | each shield's and spacing's nets have columns; a shield's net is a supply or ground with a rail in each shielded column's extent; images |
| `finish` (the crates `techniques` and `statements`), from the drawn cell | milliseconds | each column of a shielded net has `m3` of its shield a pitch to each side over its length; each spacing holds between the nets' `m3` shapes where they overlap in y |
| `layout().coupling` after extraction | milliseconds, after extraction | each sensitive net's coupling, aggressor by aggressor, and the spec's weighted bound against regressions |
| The spec's benches | minutes | the kickback (the double tail); a step's kick and settling (the mirror bank, step 6) |

The checks from the cell check what the plan states, whoever wrote it: the
generator, a block, an agent or a solver. They don't check the intent, which
only the extraction measures; a layout that keeps no spacing may need none, by
its picture or by what is built, as the double tail's quad with its pins at
their edges and its crossings below it.

What each technique has of concepts.md's four things, once its steps are done:

| Technique | When | Statement | Rule | Check from the cell | Reward |
| -- | -- | -- | -- | -- | -- |
| Shield columns | built (2) | `shield(...)` | the columns' x, the shield's columns | `m3` of the shield either side | the mirror bank's step test (6, now built with nominal regression ceilings; −39 % of what layout adds to the kick in the spike); a DAC's sampling budget remains gated |
| Spacing of columns | built (3) | `spacing(...)` | the columns' x | the nets' `m3` apart | the mirror bank: smaller kick and faster recovery without the shield's new `same metal` shortfall; the double tail's edge/crossing choices still do more there |
| Column priority from classifications | built (4) | the declaration and editable `Stack.columns` | deterministic completion; the existing column placer draws the result | existing validation and physical checks; priority adds no geometric guarantee | the ordinary Spec evaluates each layout |
| Spacing and shields of tracks | gated (5) |  |  |  |  |
| Another layer, a plane | rejected |  |  |  | none: a plane buys nothing as Magic extracts it |

## Steps

Each step is an MR with its tests, and records any decision that it makes in
decisions/. Explicit techniques come in unused; a block chooses them through its
parameters and a sweep compares them. Step 4 changes completion defaults, while
completed/authored plans retain their stored choices.

### Built

| MR | What | Evidence, and measure | Changes what is drawn |
| -- | -- | -- | -- |
| 1 (built) | The declaration: `Sensitive(net)` and `Aggressor(net)` in `intents=` or `Netlist.add_intents`, the `Sensitive` and `Aggressor` intents, `Block.sensitive` and `Block.aggressors` with the roles' defaults, validation; the coupling measure, which a spec reads as `layout().coupling`, and writing_a_block.md's section on specs. The mirror bank and the double tail declare their nets; their specs bound the weighted coupling against regressions, from what their layouts take, with a quarter more; their READMEs say why it is no budget's | the 7 findings and commit 09d0bf6fe. On the spike's extracted netlists, `layout().coupling["ibias"]` in the mirror bank gives `outa` 1.13, `outb` 1.12, `outc` 2.54 and `outd` 6.26 fF on GF180MCU (11.05 fF in all), and 2.39, 2.38, 4.96 and 9.56 fF on SKY130 (19.28 fF); `layout().coupling["inp"]` in the double tail's plain pair gives ±0.09 fF from the outputs and ±0.67 fF from `fn` and `fp` on GF180MCU, ±0.28 and ±0.97 fF on SKY130, and 0.00 fF from the clocks; in its quad above the rows on GF180MCU, +1.03 fF from `outn` and −1.02 fF from `outp`, and −0.05 and +0.04 fF from `fn` and `fp`. Measured by the extraction, and by the double tail's kickback | no shapes; the module names and golden hashes of the two blocks that declare, as declaring matched groups did, and no other block's |
| 2 (built) | `Shield`: the stack-local statement and immutable editor, storage within `Plan.placement`, the proto, validation, the rule in `place_columns` beside rule 5, the shields' columns joined to their rails, `describe` listing them, and the check from the cell in `techniques.py`, which `finish` runs. `rows_check_test` cases through DRC and LVS on both PDKs: a shield of a net on the axis and of a mirror pair, two shielded columns sharing a shield. Then the mirror bank chooses `shield("ibias", by="vss")`, by a parameter and a sweep; its README's Matching and the reason that `known_violations` gives for the same coupling (`_COUPLING`) change with it, as `outd`'s drains then couple 0.21 rather than 0.39 fF a finger to `ibias` on GF180MCU and 0.42 rather than 0.60 fF on SKY130, and 0.49 rather than 0.28 fF and 0.58 rather than 0.37 fF to `vss` | original spike (current sweep in Step 2 as built): −46 % (GF180MCU) and −30 % (SKY130) of `ibias`'s coupling to `outd`, the kick 7.05 to 5.38 mV and 6.16 to 5.27 mV, `outa` within 1 % 17 and 11 ns sooner, no area. Measured by `coupling`, which ranks it | the mirror bank chooses grounded ibias flanks; other layouts unchanged |
| 3 (built) | `Spacing`: the stack-local statement and editor, its rule beside the shield's in `place_columns`, and its check from the cell, as designed above | evidence gate met: the [mirror-bank comparison](#column-spacing-evidence) measures a useful transient/matching trade-off against shielding and existing routing choices | no by default; then a block may adopt it after its sweep |
| 4 (built) | Complete the existing `Stack.columns` order from `Sensitive` and `Aggressor`, including bias/clock role defaults. A mirror pair or twins are one unit; either member's sensitivity wins over aggression. Within each class retain kind, reach and segment order | deterministic completion, validation, manual override and Plan serialization; no coupling-benefit evidence gate | defaults may change; completed/authored plans keep their explicit order |

### Gated

| MR | What | Gated on | Until then |
| -- | -- | -- | -- |
| 5 | Spacing and shields of tracks: an empty index, or a track of the shield's net, between two nets' tracks in a channel | a block where tracks carry a share of `coupling` that a bench sees (on SKY130, the double tail's tracks carry about 0.21 fF of `fn`'s 1.02 fF to `clkb`, alike on `fp`'s side, and 0.13 fF of `outn`'s unequal coupling to `fn`; nothing within 0.3 µm in the mirror bank) | raw shapes, as the capacitor array draws them |
| 6, rest | The mirror bank's step test with limits from its application's sampling; its bench and nominal regression check are built already ([Step 6 as built](#step-6-as-built)) | a use of the bank with actual steps, loads, source impedance and sampling-error allocation; the standalone DAC does not provide that mapping | the nominal transient regression ceilings, from what the layout takes |

Dependencies: 2's coupling measure (`layout().coupling`) needs 1; its rule and
the mirror bank's transient bench do not. 2 adds its limit to where
`place_columns` puts a column, beside the keep-outs that groups proposal's step
10 built in commit 13ce59872. 3 adds its limit to the same search, now built. 4
reads 1's classifications; it adds no shields or spacing and needs neither a
scorecard nor a coupling estimator. 5 needs 2. Step 6's bench and nominal
regression check need neither step 1 nor a DAC; its application limits need the
DAC.

### Column spacing evidence

Step 3's gate asks for a useful trade-off over a shield and techniques already
built, not the smallest coupling in isolation. The mirror bank's rows-engine
layout supplied one on GF180MCU. With the nominal step bench, ten pitches of
spacing reduced the worst bias kick from 7.115 to 5.800 mV and 1 % recovery from
77.75 to 64.75 ns, with the same 2166.66 µm² area. The added shield reached
5.422 mV and 60.55 ns, but raised the bank's geometric `same metal` difference
from 0.875 to 4.375 % of gate area, beyond its unchanged 1 % limit. Moving the
existing ground columns instead of adding guards gave the same geometric
shortfall. The spacing variant kept the unshielded baseline's four geometric
shortfalls; the shield added a fifth, recorded when step 2 adopted it. This
comparison added no matching exception and changed no production default or
limit.

The existing clear group drew the baseline cell because all these column nets
belonged to the bank. Enumerating all 720 column orders gave 28 physical cells,
checked through the nominal sweep on GF180MCU. The fastest ordinary order gave a
6.692 mV kick and 74.15 ns recovery, equalizing metal coverage and improving
unrelated-metal coverage. Spacing kept metal coverage within the same 1 % limit
and improved the transient further; the comparison had several objectives. Ten
pitches traded some shield benefit for the original metal coverage and lower
wiring loads: `ibias`/`outd` had 83.087/13.041 fF, against the added shield's
85.539/14.656 fF. These were wiring capacitors, excluding intrinsic MOS C. All
these GF180MCU alternatives passed DRC, LVS and mirror-parasitic equality; the
existing per-unit coupling shortfall remained. The spacing and shield replays
also passed the ordinary spec's selected PVT ratios, output range, linear
gradients and nominal step tests.

The bank's README recorded the measurements, loads, rejected larger spacings and
reproduction commands until its picture replaced the rows engine's layout, which
removed the experiment (git keeps both). The experiment used the ordinary sweep
pipeline and the unchanged bank schematic and spec. The original study used
temporary exclusion bands; its spacing replays then used `Stack.spacing` and
reproduced its measurements. This is an explicit choice rather than automatic
placement. The study checks geometry directly and does not infer a numerical
mismatch penalty from coverage or from Monte Carlo sampling differences. The
step bench still has regression ceilings rather than an application's sampling
budget.

The selected SKY130 nominal replays pass physical and selected spec checks too:
ten pitches reduce the kick from 6.185 to 5.518 mV and 1 % recovery from 123.15
to 115.35 ns at unchanged area. The added shield reaches 5.258 mV and 111.95 ns,
but raises metal imbalance from the baseline's already-failed 1.1875 to 5.3125 %
at unchanged area with the production shield. GF180MCU supplies the case that
preserves a passing matching requirement.

This meets the evidence gate for offering explicit spacing alongside the built
shield. The spacing study does not select a new default, establish that spacing
always wins, or open step 5's track rules or step 6's application budget. Step
4's default ordering is a separate completion policy. Step 3 supplies the
statement, storage, validation, placement rule and independent check from drawn
shapes; the spacing study itself changes no production defaults.

### Step 1 as built

The declaration is `Sensitive(net)` or `Aggressor(net)` in `intents=`, or
`Netlist.add_intents`, following the current single authoring API. The circuit
proto stores one net per intent, with order-independent deduplication. Bias-port
and clock-port defaults are read, not materialized into intents, so blocks that
declare nothing keep their module identities. Validation checks net existence,
supply/ground exclusion and closure of sensitive nets under the structural
mirror map. Aggressors need not be mirror-closed.

The coupling measure, which ledare/spec/dut computes for `layout().coupling`,
reuses `parasitics.capacitances`, the same SI-unit aggregation as mirror checks
and retained DAC/StrongARM characterization. It measures local classified
victims against local aggressors, returns signed differences for mirrored
victims and zero for missing capacitors or schematic wiring, and excludes the
victim and its image. Extracted blocks keep source-schematic metadata without
changing their SPICE. Child classifications remain local; cross-hierarchy
coupling budgets and automatic routing remain deferred.

The unshielded parameter files at step 1's landing reproduce the spike's
extracted contributions on both PDKs, with passing LVS. The mirror bank's summed
output-to-bias coupling is 11.05026 fF on GF180MCU and 19.28045 fF on SKY130;
its fixed ceilings are 13.8 and 24.1 fF. The double tail's input contributions
are, in fF:

| PDK | `fn` | `fp` | `outp` | `outn` | `clk`, `clkb` |
| -- | -- | -- | -- | -- | -- |
| GF180MCU, `inp` | +0.66556 | −0.66556 | +0.09484 | −0.09484 | 0 |
| SKY130, `inp` | +0.97184 | −0.97184 | +0.27962 | −0.27962 | 0 |

`inn` has the opposite signed values. Its spec weights each output by half of
0.1 VDD, each integrating node by half of 45 mV, and clocks by VDD, summing
absolute injected charge. These are explicit regression-weight assumptions from
the spike, not a general waveform model. The nominal totals are 0.0612474 fC and
0.0940644 fC; fixed ceilings of 0.077 and 0.118 fC give a quarter more, rounded
outwards. The mirror bank's bound assumes outputs can step together; the double
tail bounds the input difference on each side.

Both specs record zero before layout and the extracted values afterwards in the
normal SpecReport and sweep columns. Neither ceiling is an application budget;
the existing transient, offset and settling checks remain required. The SKY130
double tail's full post-layout spec, its coupling ceiling with it, runs in
`bazel test //...`; a separate `double_tail_sky130A_coupling_test` runs its
coupling method against the verified extraction and holds the extracted coupling
above zero. The declarations draw no different shapes, while changing the two
blocks' module names and their layout golden hashes and pinned module names.
Tests cover canonical declaration composition, role defaults, validation,
internal and RC-node names, differential signs, missing contributions, source
metadata after extraction, and an expectation that rejects excessive coupling.

### Step 2 as built

`Shield(net, by=...)`, `Stack.shields` and the immutable `Stack.shield` editor
are implemented and stored inside `Plan.placement`. Completion preserves the
declarations; the column search reserves victim and shield columns together,
including routing images and twins, and composes with clear groups.
Supply/ground roles are checked for every expanded shield net, including an
image whose role differs from the authored `by`. Validation requires a column
and a tap rail within each shielded extent. Neighbours can share a shield.

The wiring follows the victim's actual `m3` extent, including its pin reach, and
joins each crossed tap rail with an `m1`–`m3` via stack, adding no tracks.
`techniques.unshielded` reads victim and shield metal and local via paths from
the drawn cell; `finish` runs it along with connectivity. Tests remove metal,
introduce gaps, change nets and omit individual rail vias. Axis, mirrored and
shared shields pass DRC and LVS on both PDKs; unit cases cover twins, crossings,
clear groups and plan storage. Unshielded layouts retain their goldens.

The mirror bank offered `ibias_shield` and both parameter files chose it. Its
`sweeps/*_shield.txtpb` inputs compared both settings through coupling, nominal
output-step and area specs and physical checks. The normal block tests check all
electrical specs on the adopted layouts. On GF180MCU, `outd`→`ibias` falls from
6.26036 to 3.37388 fF, the total from 11.05026 to 8.14833 fF, the worst nominal
step kick from 7.115 to 5.422 mV, and `outa`'s 1 % settling from 77.75 to 60.55
ns in the same 68.98 × 31.41 µm cell. On SKY130, the total falls from 19.28045
to 16.32657 fF (`outd` 9.56077 to 6.62093 fF), the worst nominal kick from 6.185
to 5.258 mV, and `outa`'s 1 % settling from 123.15 to 111.95 ns in the same
66.74 × 26.845 µm cell. Both paired sweeps reproduce the adopted layouts' normal
post-layout results.

Grounded flanks and displaced columns increase unequal gate-metal coverage: on
GF180MCU, 7 % over M0, 4.81 % over M4 and 2.62 % over M1/M2/M3. This adds a
`same metal` geometric shortfall, explicitly recorded in `known_violations` and
the README. It is a deliberate tradeoff for measured coupling and settling, not
a claim that electrical specs model metal-induced stress. Other matching
requirements and all numerical regression limits stay in force. The bank's
README recorded the measurements until its picture replaced the rows engine's
layout; the picture keeps the shield
([its README](../../blocks/mirror_bank/README.md#the-shield)).

### Step 3 as built

`Spacing(a, b, pitches=k)` and the immutable `Stack.spacing(...)` editor store
minimum column distances in `Stack.spacings`. Each side accepts a net or a
nonempty tuple of nets; sides must be disjoint and `k` a positive integer. Net
sets are canonicalized, identical edits are idempotent and overlapping bounds
combine by maximum. Storage and `describe()` preserve the statements, row
references and Plan IDs.

Each pair across the two sets is constrained, together with its simultaneous
routing image or twin pair. Images do not independently enlarge each set:
spacing `outn` from `inp` also spaces `outp` from `inn`, without adding the
other two combinations. Validation requires every effective net to have a column
in this stack and rejects a bound that contradicts a one-pitch shield. The
existing column search applies the bound wherever column extents overlap,
including pin reach, while reserving mirrored columns, shields and clear-group
keep-outs together. Disjoint extents can still reuse an x. Completed plans
retain their explicit column and track orders and validate them with spacing.

`finish` independently reads the actual `m3`, including landings and tiled
export extensions. It checks a metal gap of `k * column_pitch - column_width`
where y overlaps, equivalent to the stated centre distance for ordinary columns,
and catches widened or added metal too. In compositions it runs in each
translated stack's frame; same-net columns in another frame do not gain that
stack's constraint. Tests damage column positions, widths and exported metal,
and check scoped constraints with shared nets, unequal heights and both
alignments. Physical cases on both PDKs cover axis and mirror pairs, sets,
shields, clear groups, crossings and twins through DRC, LVS and extracted mirror
checks.

The bank's retained replay now states `spacing("outd", "ibias", pitches=k)`
instead of injecting exclusion bands. The ten-pitch GF180MCU and SKY130 replays
reproduce the evidence above. The GF180MCU ordinary-order and moved-ground
controls also reproduce their measurements. No production parameter, golden
cell, matching exception or electrical limit changes. That study left steps 4
and 5 gated. Step 4 is now the narrower completion policy below; step 5 and step
6's application budget remain gated.

### Step 4 as built

Step 4 is deterministic completion of the existing column-placement order. It
reads the module's `Sensitive` and `Aggressor` classifications, including bias
and clock role defaults, and passes them to each local stack's completion. It
does not inherit classifications from child modules.

A segment and its mirror image or twin are one placement unit. Units with any
sensitive net come first, units with no classifications next, and units with any
aggressor last. Sensitivity wins if a net or a unit has both roles. Within each
class, preserve the existing order: paired segments first, longer reach first
(ports rank as spanning every row), then segment name. The paired representative
and the remaining completion rules stay unchanged.

The chosen order is stored in `Stack.columns`, described and serialized through
the ordinary Plan API. A completed or authored plan is only validated; its
column order is never replaced by the default. The author can use
`with_columns(...)` to replace a generated order, or state explicit `shield` and
`spacing` constraints before completion. The existing placer still chooses the
nearest legal x. Ordering guarantees neither physical adjacency or separation
nor an improvement in circuit behavior.

This replaces the original step 4's automatic supply-neighbour and separation
policy and its evidence gate. Acceptance checks determinism, whole-pair
classification, role defaults, independent-stack integration, serialization,
manual overrides and the ordinary layout/circuit checks. No estimator,
scorecard, simulation-driven search or new plan format is introduced.

The StrongARM plain pair retained its characterized clock routing with explicit
column and selected track orders through the Plan editors, until its rows-engine
layout was removed. The new default altered its clock/load cancellation and
failed the retained GF180 numerical-refinement checks; the manual choice
preserved nominal geometry on both PDKs and crossing styles without changing any
limit or electrical intent. The double-tail plain pair also retained its nominal
characterized layout through explicit column and input-track orders, until its
rows-engine layout was removed. Quads and other open plans used the default.
Historical tables above retain the ordering used by each stated experiment.

### Step 6 as built

The transient measurement comes before a DAC gives it a sampling budget:
`MirrorBankBench.output_step` ramps any output either way, with the other
outputs held at half the supply and an ideal source feeding the reference
current. `OutputStep` retains the time, stepped voltage, bias voltage and all
output currents. It measures the peak bias kick, a signed current error at a
chosen time and recovery within a fractional band of the current before the
step. Recovery is infinite when the current is still outside the band at the end
of observation.

`MirrorBankSpec.test_output_step` runs the documented 1 V ramp in 1 ns on
`outd`, rising and falling, at tt, 27 C and the nominal supply, before and after
layout on both PDKs. It records the bias kick, each other output's error 20 ns
after the ramp, and recovery within 1 % and 0.2 %. The fixed ceilings come from
the unshielded baseline when set, with about a quarter more, and protect against
regressions; they are no DAC's budget. The
[block's README](../../blocks/mirror_bank/README.md#output-steps) gives the
baselines, limits and time-step check, and decisions/blocks.md records why the
measurement and these ceilings come before application limits. The stimulus,
loads, reference source and limit at a sampling time remain the DAC's to
specify. Nothing is drawn differently. Declarations and the cheap coupling query
are built in step 1; column shields are built in step 2.

### The standalone DAC's coupling evidence

The merged
[current-steering DAC](../../blocks/current_dac/README.md#6-keeping-digital-columns-outside-costs-area-and-drive-energy)
compared clear and inside digital columns on the same circuit while the rows
engine drew it; its picture keeps them outside. Keeping the six control columns
outside the source group cost 14.7 % area on GF180MCU and 17.9 % on SKY130, and
reduced their direct wiring coupling to `ibias` by factors of 161 and 170. At
nominal PVT, a 4→3 update with 100 Ω control drivers and a 100 Ω receiver cost
about 0.396 pJ and 0.091 pJ more driver energy, respectively. These were costs
of a manual use of the existing group keep-out, not a general routing rule.

An unverified diagnostic removed only the six extracted control-to-bias
capacitors in each PDK's inside layout. Its 20 ns current error fell by factors
of 103 on GF180MCU and 69 on SKY130, identifying that wiring coupling as the
main cause of the slow residual. Intrinsic MOS capacitances and all other wiring
remain. The
[characterization tool](../../framework_tests/private/block_studies/current_dac/characterize.py)
verifies the physical baseline against its GDS/LVS provenance, then renames the
diagnostic copy and removes that provenance. The intervention is causal
evidence, not a layout that passed physical checks.

The README retains the complete nominal tables and the Gear/20 ps measurement
conditions. Its 20 ns readout diagnoses the trade-off; the 500 ns allowance is
the standalone DAC's chosen coarse-trim example budget. The chosen layout passes
its full electrical acceptance, while the alternative routing's transient
characterization was nominal only; the physical sweeps select area and linear
gradients. The DAC does not instantiate `mirror_bank`, so its budget cannot
simply replace the bank's regression ceilings. That still needs an application
mapping of steps, receiver load, source impedance and error at sampling.

The DAC comparison supplies no additional case for step 3: the existing clear
group already reaches these digital columns. The separate mirror-bank study
above meets step 3's evidence gate. This comparison does not evaluate step 4's
later default ordering. Track spacing/shields remain gated (step 5). Substrate
rings remain gated on a substrate-coupling model; the DAC's return-network
diagnostic does not validate substrate isolation. Higher-order gradients and
edge/stress effects are likewise unmeasured, as the
[groups requirements](groups.md#dac-requirements-for-steps-6-to-8) explain. The
earlier spike's tables above retain their original conditions.

### Later framework and StrongARM changes

The original tables above describe their stated commits and stimuli, not every
block's current default. In particular, GF180 StrongARM's rows-engine layout,
the alternative to its picture until it was removed, selected two-track
crossings, and the block declares named output-to-supply capacitance exceptions
through `ParasiticSymmetry(exclude_capacitances=...)`. Those exceptions affect
only that declaration's selected comparisons; structural symmetry, other
electrical requirements and the ordinary behavior tests remain checked. They are
distinct from sensitive/aggressor classifications and do not establish a
coupling budget.

The retained
[StrongARM characterization](../../blocks/strongarm/README.md#systematic-offset-and-numerical-refinement)
uses resolved decision-threshold brackets, selected extracted numerical
refinements and explicit unverified capacitor interventions. It demonstrates
clock/supply cancellation and input-history effects that a scalar coupling score
cannot predict. DAC and StrongARM diagnostics share verified extraction
provenance and the same capacitance query; edited circuits do not inherit
physical acceptance. Their source, clock, load and sampling allocations remain
application-specific.

Bench simulation now uses the declared request/prepared-result protocol,
including bounded adaptive work, with solver sessions scheduled by Bazel before
checks. The cheap `layout().coupling` query requires no solver work. New shield
or spacing experiments should use those current benches and explicit stacks; the
original scratch commands below document historical evidence only.

## Rejected

**Shields and spacing among the positional row items.** Their place in the
sequence would mean nothing, where a row's or tap's place orders the picture and
a `crossing` item's place names a channel. Separate stack-local `shields` and
`spacings` fields make their scope explicit.

**Levels of coupling, as matching has**
(`Sensitive("ibias", level="shielded")`). See [Not a level](#not-a-level): the
extraction measures what a level would stand in for, and the spike finds the
techniques that a level would ask for unneeded, not enough, partly undone by
what they move, or harmful, case by case.

**A net either sensitive or an aggressor.** A latch's outputs are both (the
StrongARM's, commit 09d0bf6fe and commit 09d0bf6fe), and so are an input stage's
integrating nodes: declared sensitive only, the double tail's `fn` and `fp`
would be missing from `layout().coupling["inp"]`, which would then score the
spaced quad as rid of nearly all of the inputs' unequal coupling, where `fn`'s
and `fp`'s had taken the outputs' place and cost 18 µV (82 µV) of kickback.

**The roles' defaults stored with the declarations.** Every block with a `bias`
or `clock` port would get a new module name and new golden hashes with the first
step, though it declared nothing: the double tail, the folded cascode, the
Miller OTA, the mirror bank, the OTA, the preamplifier and the StrongARM, and
any parent that places them. The roles are in the ports already.

**Fields of `Netlist` rather than kinds of `Intent`.** The module's intent that
layout and lints act on is its intents (matched groups, symmetric and mirrored
pairs); a declaration of which nets aggress is of the same kind, and nothing
reads it otherwise.

**A bound at zero, or equal coupling to a pair's nets** (the symmetry test's
tolerance). The plain pair on SKY130 has 0.28 fF of unequal coupling from its
outputs that partly cancels its own kickback (53 µV of it); balancing it costs
44 % of the width for nothing, and spacing that overshoots adds 40 % to the
kickback.

**A bound from the budget as what rewards a technique.** For the double tail it
passes every variant if it takes the outputs' swing until the latch commits; if
it takes the supply, it fails layouts whose kickback passes, the quad above the
rows on both PDKs and the plain pair on SKY130 among them. The mirror bank has
no budget. The benches see what the techniques gain; the bound catches
regressions.

**Offering spacing with the double tail's quad now.** With its ports' edges
declared and its pairs crossing below the quad, the quad kicks back less (163
rather than 186 µV at the nominal condition on GF180MCU, 289 rather than 417 µV
on SKY130), decides sooner, in a narrower cell, with nothing for spacing to do;
spacing alone moved `fn` beside the inputs.

**Limits in the schematic** (`Sensitive("ibias", max_farads=4e-15)`). A limit is
a budget of the block's use and of the PDK, as the spec's limits are; the
schematic is the same on both PDKs, and its declarations change its module's
name.

**A test of its own**, `:<block>_<pdk>_coupling`, with limits in `BUILD.bazel`
as `known_violations` are. Limits there are no budget's, and the spec already
has the extracted netlist, shows its expectations before and after layout, and
is what a sweep ranks by.

**Inferring sensitive nets and aggressors** from the circuit (a gate with no
driver, a node between two clocked devices). Whether the mirror bank's outputs
switch depends on its use, a DAC or a bias bank, which the circuit doesn't say;
and an inference would be the picture's code checked against itself, as matching
proposal rejects for groups.

**A grounded plane under sensitive wiring.** Magic leaves the coupling between
two neighbours on one layer as it was over a plane, and adds 41 aF per µm (80 on
SKY130) to the victim's capacitance to ground: nothing would reward it.

**Shields drawn by each block with raw shapes**, as the capacitor array does.
They work, but as raw shapes they are neither a statement that a search can
choose, nor checked from the cell as the plan's are.

**Automatic technique selection or performance optimization.** The original
spike shows why moving an aggressor away from one sensitive net can worsen
another, and why minimum coupling need not give minimum kickback. Step 4
therefore supplies a deterministic, overridable starting order, not a technique
selector. Explicit shields and spacing retain their physical contracts.

**A cheap coupling estimator and a scorecard as prerequisites.** There is no
immediate consumer. Extraction and the ordinary behavioral benches already
evaluate layouts. A future exploration tool can establish its own need for an
estimate; the completion default does not depend on one.

## Open questions

- **Swing.** `coupling` gives capacitances, and the spec weighs them by the
  swings that its benches drive. The spike found them in effect from what each
  coupling cost: the double tail's outputs parted by about 0.16 V on GF180MCU
  and 0.17 V on SKY130 while they kicked the inputs, `fn` and `fp` by 20 to 45
  mV. Whether a bench should measure those swings itself, or a declaration give
  an aggressor's typical swing, is open.
- **The same coupling and the shield.** The matching test asks the mirror bank's
  outputs to couple alike per finger, and `coupling` asks them to couple little;
  the shield gives `outd` less, and so less alike on SKY130. The
  [new comparison](#column-spacing-evidence) also measures unequal metal
  coverage from shielding; spacing preserves the baseline coverage and gives a
  smaller transient improvement. The step bench measures that trade-off; the
  DAC's sampling budget (the rest of step 6) would say which matters to it.
- **Magic's shields are perfect.** Its sidewall coupling reaches nearest
  neighbours only, so a grounded column takes all of it, where a field solver
  would leave some fringe over the shield. Whether that matters at the spacings
  here, nothing in Ledare can say.
- **Shielding one side.** A shield toward the aggressors only would cost a pitch
  rather than two per column; it needs to know where the aggressors are. Step 4
  reads their classifications but does not select a shield or its side; this
  remains separate vocabulary work.
- **The shield's net.** `vss` serves an NMOS bias; a PMOS bias referred to `vdd`
  would want `vdd`. Validation allows any supply or ground; the author chooses
  the reference explicitly. Automatic reference selection is outside step 4.
- **The quad's inputs' coupling to each other.** Shielding the inputs took it
  from 2.7 to 0.8 fF and the kickback with it. It is a pair's nets coupling to
  each other, a non-goal above; whether `coupling` should count a pair's own
  nets as aggressors of each other is open.
- **A parent's coupling to a placed block's nets.** A block keeps its
  declarations in its module, so a parent can know which of a placed block's
  ports are sensitive; whether the parent's `coupling` counts its own wires over
  them, which it draws on `m4`, waits for a parent whose wires cross a sensitive
  port (the SAR's DAC and comparator, the Miller OTA's `out` to its feedback
  capacitor).

## Appendix: the spike

The historical scratch code ran at commits 21fce8f and 6ecfd8564. Its targets
were tagged `manual` and `no-typecheck`.

- `scratch/coupling/columns.py`: `routing.place_columns`, copied with three
  rules (apart, force, shield), patched into `routing` and `generating` while a
  variant draws.
- `scratch/coupling/double_tail_edges.py`: the double tail's schematic with its
  ports' edges declared.
- `scratch/coupling/variants.py`: the variants, each the block's own layout
  generator drawn with rules and, for the double tail's quads,
  `input_pair: CROSS_COUPLED_QUAD`; those with edges draw its rows as a plan
  with each port's reach (`plan.port`).
- `scratch/coupling/probe.py`:
  `bazel run //scratch/coupling:probe -- <block> <pdk> <variant>... [--schematic] [--spec tests] [--ground a,b:c,d]...`
  draws each variant, writes its GDS, runs DRC, LVS and extraction, and prints
  its columns, cell, couplings, symmetry and the measures above (the mirror
  bank's step bench, the double tail's edges with its spec's bench and
  `regeneration_offset`); `--ground` measures again with the coupling between
  two groups of nets replaced by capacitance to `vss`; `--spec` runs the named
  spec tests on the extracted netlist at all their conditions;
  `--near-pairs a-b,...` lists where two nets' shapes come within 0.3 µm, by
  layer.
- `scratch/coupling/wires.py`: `bazel run //scratch/coupling:wires -- <pdk>`
  draws the two-wire structures, extracts them with
  `extraction.extract_parasitics` and prints their capacitances.

The historical simulations ran two at a time (`LEDARE_WORKERS=2`). Current
benches use declared solver requests and prepared results; these commands are
not a supported interface to the migrated framework. The retained block specs
and characterization tools provide the current checks.
