<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: Ledare's estimates of what the PDKs don't publish

Status: decided by the user on 2026-10-31, every decision taken, and decision
9's uses changed on 2026-11-02 ([Decisions](#decisions)), and built: steps 1a,
the estimate and its names (commit a333586f9), 1b, declines and overrides
(commit 9b1205e30), 2, the voltage divider's Monte Carlo test of its ratio
(commit bb5bacd3c), 3, sky130A's check figures (commit e63b4af53), 4,
gf180mcuD's check figures (commit 180a69aa2), 5, sky130A's electromigration
above 90 °C and of licon, with the inverter's use at 125 °C (commit 9e5cdc518),
and 6, GF's own matching for its unsalicided p+ poly resistor (commit
e5cfe60b5). Each decision is recorded in decisions/. Its [Steps](#steps) were an
order of merge requests, not of priority. Decision 9's forward bias of
gf180mcuD, SKY130's ranges class for class, was replaced by the user on
2026-12-05 with 0.3 V for every class and polarity
([decisions/pdks_and_tools.md](../../internal/decisions/pdks_and_tools.md),
"gf180mcuD's forward bias is 0.3 V for every class and polarity, ..."); the text
below keeps what was decided then.

The user decided on 2026-10-31, or agreed to in direction, six things, which
this proposal takes as given ([Summary](#summary)):

1. Ledare's estimates are kept apart from the PDK's data.
2. They are on by default.
3. A block declines them one at a time, with a reason.
4. Every result that rests on an estimate names it.
5. The PDK's own figure always wins.
6. This is a proposal of its own, not cleanup after the sign-off proposal.

Two more were proposed to the user with them; the user agreed to their
direction, and then decided them with the rest:

- the principle restated, "Ledare never presents a figure that it chose as the
  PDK's", in place of "Ledare never chooses a figure that a PDK doesn't
  publish";
- two kinds of gap, a check's figure and a model's data.

The user answered three of the first draft's decisions on 2026-10-31, each
recorded, in the user's words, where it belongs:

- the MIM capacitor's matching figure, Ledare's reading of GF's, stays the PDK's
  answer, and the results that rest on it name it
  ([The principle, restated](#the-principle-restated));
- a named rough estimate is admitted, so that every gap with any basis gets an
  estimate ([1. What to check](#1-what-to-check)); that this holds for a check's
  figure as for a model's data is the coordinator's call after the user's
  direction, which the user then decided with the rest, marked there;
- no order of priority: the proposal answers the user's four questions, what to
  check, how to check it, how to tell block writers how trustworthy it is, and
  how a block overrides an estimate or opts out of it, the override being new
  ([1. What to check](#1-what-to-check) to
  [4. How to override or opt out](#4-how-to-override-or-opt-out)).

Everything else was proposed, and the user decided it on 2026-10-31 by taking
every recommendation of [Decisions](#decisions): "For the open decisions in
Commit ade3100fa, please mark the recommendations as decided". That includes
that an estimate loosens nothing and never changes what a layout draws, the
file's path and form, one binary per estimate, the attributes by which a block
declines or overrides one, every step, and the coordinator's call that a check's
figure needs no measured basis.

It builds on [signoff.md](signoff.md)'s catalogue of hazards, and on the compile
of the PDKs' files that commit 333a32fbf built: each descriptor and sign-off
file compiled to a binary proto that programs load, and the sign-off file's
messages in a proto of their own, signoff.proto, apart from pdk.proto
([What reruns](#what-reruns)).

## Summary

The user develops Ledare for autonomous, agent-driven analog design, and said on
2026-10-31: "in a framework like Ledare designed for autonomous agent driven
design, it seems important to incorporate all important aspects of block design
in the closed loop that the framework provides, otherwise the optimizer is
somewhat likely to find things that Ledare says are good but that "cheat" in
reality".

The open PDKs leave gaps of two kinds: figures that a check needs, and data that
a model needs. decisions.md records "Ledare never chooses a figure that a PDK
doesn't publish", so today each gap is unchecked:

- a hazard that a PDK answers unchecked has no line in a block's sign-off table,
  which neither lists nor counts it (decisions/signoff.md, "A line of the
  sign-off table is rated OK, Not OK, Unchecked or Unsupported, ...");
- an effect that a PDK's models lack is in no simulation, so no spec's margin
  includes it. gf180mcuD's Monte Carlo samples vary no resistor: a statistic of
  resistors alone is refused, and one of MOSFETs and resistors together
  under-reports its spread without a word
  ([framework_feedback.md](../framework_feedback.md), "GF180's resistors have no
  mismatch", commit 22a235d3c).

So on gf180mcuD a matched resistor's area buys nothing in any statistic, and a
search that shrinks it pays nothing for it.

The user decided on 2026-10-31:

- "Ledare shouldn't make up PDK numbers to go along with actual PDK data, but
  Ledare could provide the tooling for the missing PDK data, and then allow
  blocks to explicitly opt in to using them. There could even be guesstimated
  data that Ledare provides for these things" (then opt-out, by the next point).
- Every result that rests on an estimate says so, for example "OK, against
  Ledare's estimate", "then nobody mistakes it for foundry sign-off". With that,
  "it can make sense to make it opt-out and enabled by default".
- It is a proposal of its own, not cleanup after the sign-off proposal.

And, answering the first draft: "I think a named rough estimate beats a silent
zero", and "For cases where Ledare uses unverified numbers we probably want to
let block writers override them, so that they can make the call about how
conservative they want to be".

What it decides:

- **Two sources, kept apart.** A PDK's descriptor and sign-off file hold the
  PDK's data alone. Ledare's estimates are in a file of Ledare's per PDK,
  `<pdk>_estimates.txtpb`, beside them, and each names its basis, its kind and
  how firm it is. A PDK's own figure always wins, and an estimate is retired
  when the PDK publishes one.
- **The principle, restated**: "Ledare never presents a figure that it chose as
  the PDK's".
- **Two kinds of gap.** A check's figure is a pass/fail line of the sign-off
  table. A model's data moves what simulation reports, and so what an optimizer
  optimizes against, Monte Carlo above all; so the spec reports, the
  qualification tables and the sweeps name it too: "with Ledare's estimated
  resistor mismatch".
- **Every gap with any basis gets an estimate, rough ones named so.** Only a gap
  with nothing at all to base a number on stays unchecked, with that reason.
- **One opt-out per estimate, with a reason**, in an attribute of its own,
  `declined_estimates`, and **the block's own figure in place of an estimate,
  with a reason**, in `estimate_overrides`.
- **An estimate loosens no figure that Ledare holds**: it never stands in for a
  figure that the PDK gives, nor loosens a reading that Ledare holds where the
  PDK gives none.
- **An estimate never changes what a layout draws**, so that no layout depends
  on a decline or an override.
- **Every result names the estimates that it rests on, how firm each is, and
  what the block declines or overrides**, as the spec's reports name the supply
  cap today.
- **Each estimate is compiled to a binary of its own**, which a program names to
  load, so that an edit of one reruns only its readers.

## The design

### Two sources, kept apart

A PDK's files hold what the PDK publishes and nothing else: its descriptor,
`<pdk>.txtpb`, and its sign-off file, `<pdk>_signoff.txtpb`, answer each figure
with its source, or as unchecked with a reason. Ledare's estimates are in a file
of Ledare's per PDK, `ledare/pdk/<pdk>_estimates.txtpb`, beside them and apart
([How an estimate is written](#how-an-estimate-is-written)). So a reader of a
descriptor reads the PDK, and a reader of the estimates reads Ledare, and a
check or a model that reads an estimate reads it from a file that says whose it
is.

A PDK's own figure always wins. An estimate fills only what the PDK leaves out:
a hazard, or a figure of one, that the PDK answers unchecked, or data that its
models lack. A test fails on an estimate of what the PDK gives, rather than
choosing between them, so that the change that brings a PDK's figure in retires
the estimate ([Retiring an estimate](#retiring-an-estimate)).

*Rejected:*

- each estimate in the descriptor or the sign-off file, beside the PDK's
  figures, marked as Ledare's: the user's "Ledare shouldn't make up PDK numbers
  to go along with actual PDK data"; and a mark is easier for a reader or a
  program to miss than a file of its own;
- estimates in `blocks`, as `blocks/process.py` states the gradients that every
  spec assumes: Ledare's checks and its copy of the models read an estimate, and
  ledare never depends on blocks; and the gradients are a budget of the design,
  where an estimate is of the PDK;
- one file of estimates for every PDK: an estimate fills one PDK's gap, which
  that PDK's update retires.

### The principle, restated

decisions.md's entry "Every PDK answers every hazard of `Signoff`: ..." ends
"Ledare never chooses a figure that a PDK doesn't publish." This proposal
restates it, as the user decided:

> **Ledare never presents a figure that it chose as the PDK's.**

It adds an entry to decisions.md, as a change anywhere in Ledare could go wrong
without it, a figure added to a descriptor, a check that reads one, a report
that drops its mark:

> **What a PDK doesn't publish, Ledare estimates where anything gives a basis,
> in a file of its own per PDK, each estimate with its basis and how firm it is:
> on by default, declined or overridden by a block one at a time with a reason,
> and named in every result that rests on one. A PDK's own figure always wins;
> an estimate loosens no figure that Ledare holds, and never changes what a
> layout draws.**

Ledare already chooses some figures, each said to be what it is where it is
stated:

- **The matching test's tolerances** (ledare/signoff/matching/matching.py):
  members joined within 20 µm, centroids within 10 nm, diffusion lengths within
  2 %, and others. gf180mcuD's sign-off file says that MP.3, MP.7 and MP.8
  "state no threshold" and are held "to tolerances of Ledare's own", and its
  comment on MP.3 adds "as it states none". They are rules of Ledare's checks of
  geometric intent, the same on every PDK, from proposals/done/matching.md's
  measurements of arrangements that do and don't do what each rule is for, not a
  PDK's quantity. They stay the matching test's, and they are the precedent for
  the form: a figure of Ledare's, said to be Ledare's on the line that it
  decides.
- **The gradients that every spec assumes**, 10 mV/mm of threshold and 1 %/mm of
  current factor on both PDKs, in `blocks/process.py`, "What the blocks' specs
  assume about the process beyond what its PDK publishes". They are a budget,
  ten times the 1 mV/mm that proposals/done/gradient.md took as large, chosen so
  that a picture that cancels gradients only by a small one's grace doesn't
  pass: a requirement of the design, not Ledare's best figure for the process
  (decisions/specs.md, "Every spec assumes the gradients that
  `blocks/process.py` states, ..."). They stay where they are.
- **The MIM capacitor's added mismatch on gf180mcuD**, 5.27 % µm, Ledare's
  reading of GF's "at most 1 %" for adjacent 1 pF capacitors as 3 sigma of their
  difference, in the descriptor, the reading in its comment
  (decisions/netlists_and_simulation.md, "A cell whose models draw no mismatch
  gets one from the PDK's documented matching").
- **SKY130's electromigration limits**, from its standard cells' tech LEF, whose
  figures' origin is undocumented, read per cut where the LEF format reads per
  µm² (decisions/signoff.md, "SKY130's limits are its standard cells' tech
  LEF's, ...").

The last two are readings of figures that a PDK's files publish, which Ledare
chose among readings. The user decided on 2026-10-31 that they stay the PDK's
answers, and that the results that rest on the MIM's name it: "The MIM matching
figure is one we kind of made up because of the ambiguity of the PDK, but IIRC
the most conservative reading results in a matching figure that's much worse
than other examples we found, so it makes sense to keep the actual number". The
other reading, as one sigma, would be 16 % µm, about three times. So the MIM's
figure stays in the descriptor, and a statistic that rests on it says so, as one
that rests on an estimate does: "with the MIM mismatch that Ledare reads from
GF's matching figure"
([Spec reports and qualification tables](#spec-reports-and-qualification-tables));
gf180mcuD's CDAC's 3-sigma DNL and INL rest on it entirely, as GF's models vary
its capacitors with the die alone, and no report says so today. SKY130's
electromigration limits are a check's figures, whose source the sign-off table
already quotes. A block declines or overrides neither, as each is the PDK's
answer.

What changes in the decisions, as the steps that build them land:

- **decisions.md**:
  - the last sentence of "Every PDK answers every hazard of `Signoff`: ...", as
    above, and the new entry, linking to decisions/pdks_and_tools.md;
  - "A check's reports are build outputs, ...", whose "What a block lists
    reaches the test and the table, never the action" gains its one exception:
    the names of the estimates of a model's data, or of a figure that planning
    reads, that a block declines, and the values that it gives in their place,
    which reach the planning action, as what it simulates changes, and without
    their reasons, so that an edit of a reason reruns no planning
    ([A model's data](#a-models-data));
  - "A check's accepted shortfalls are entries of `known_violations`, and its
    opt-out a key of `unchecked`; ...", which says where `declined_estimates`
    and `estimate_overrides` differ: they are no check's attributes, and each is
    refused where nothing in the block rests on the estimate, where `unchecked`
    is refused where the check has something to read
    ([4. How to override or opt out](#4-how-to-override-or-opt-out)); and that
    `CHECKS` (ledare/listing.bzl) has a sibling, `ESTIMATES`, by which a BUILD
    file's declines and overrides are checked when it loads.
- **decisions/pdks_and_tools.md**, "Sign-off": the same sentence in its entry,
  whose note that it "matches the electromigration check, which fails a use
  hotter than every column of limits rather than extrapolate" becomes the reason
  that no PDK's answer extrapolates; and "A row of proposals/done/signoff.md's
  ..." says that a row which the PDK answers unchecked is estimated where
  anything gives a basis. A new section, "Estimates", holds the entries of
  [The design](#the-design),
  [How an estimate is written](#how-an-estimate-is-written) and
  [What reruns](#what-reruns).
- **decisions/signoff.md**:
  - "A check's action measures, and its test judges by what the block lists":
    the same exception, and why;
  - "Reports and their tests": a report says whose each figure is, and what it
    measured against each estimate or dealt by it;
  - "The sign-off table": a hazard that the PDK answers unchecked and Ledare
    estimates is listed, rated by its check against the estimate
    ([The sign-off table](#the-sign-off-table)); and the rejected
    "Unimplemented", whose reason quotes the old sentence, is reworded.
- **decisions/netlists_and_simulation.md**: "A cell whose models draw no
  mismatch gets one from the PDK's documented matching" adds "or, where it
  documents none, from Ledare's estimate", whose coefficient a sample's netlist
  writes ([A model's data](#a-models-data)), and that the MIM's figure stays the
  PDK's, named in the results. Its rejected "a coefficient from other processes'
  MIM capacitors (not this PDK's)" stays a reason for the descriptor, and is an
  estimate's basis.
- **decisions/specs.md**: beside "A supply that a test states is capped ...",
  the reports, the qualification tables and the sweeps name the estimates that a
  result rests on, how firm each is, and what the block declines or overrides;
  "Sweeps run the block's own spec, through layout" with the block's declines
  and overrides.
- **decisions/blocks.md**, "All blocks": a block declines an estimate in
  `declined_estimates`, or gives its own figure in `estimate_overrides`, each
  with why.
- **concepts.md**, "PDKs": a sentence on the idea, that what a PDK doesn't
  publish Ledare estimates, apart, named in every result that rests on it.
- The comment of signoff.proto's `Signoff`, "Ledare never chooses a figure that
  a PDK doesn't publish.", and the descriptors' and sign-off files' opening
  comments.

Of the electromigration check's rejected alternatives for SKY130
(decisions/signoff.md, "SKY130's limits are its standard cells' tech LEF's, ..."
and "A current that reverses is held as the PDK's source holds it, ..."), only a
column above 90 °C "derived with GF180's Ea and n" is a basis of an estimate
([The inventory](#the-inventory)):

- a bidirectional figure "derived from GF180MCU's ratio" would loosen what the
  check holds today, each direction's average to the steady limit;
- the figures that electromigration.md calls Tim Edwards' estimates give `met1`
  to `met5` alone, which the tech LEF already limits, with no vias, no `licon`
  and no temperature, so they fill none of the gaps; the public sheet that holds
  them names no author, so the attribution is unconfirmed.

### Two kinds of gap

- **A check's figure**: a hazard that a PDK answers unchecked, or a figure of
  one, as gf180mcuD's junction bias and sky130A's |V_GB|. It changes no
  simulation, only what a check holds: a block passes or falls short against the
  estimate, as against a PDK's figure, a line of the sign-off table and a count
  in a sweep's `signoff` or `volts` column.
- **A model's data**: what a PDK's models lack, as a mismatch, a stress
  coefficient or a thermal resistance. It changes what simulation reports, the
  spec's measurements before and after layout, and so the margins by which a
  sweep or an optimizer ranks variants, Monte Carlo above all. So it is named
  where those results are: the spec reports, the qualification tables, the
  sweeps, and the spec's line of the sign-off table.

Both steer a search, in different measure. A check's figure that is too strict
lists a shortfall that the foundry wouldn't flag, and one too loose passes what
it would; a search meets it as a count in a sweep's `signoff` or `volts` column,
which it can drive to zero. A model's figure that is wrong moves every margin
that a search ranks by.

### An estimate loosens no figure that Ledare holds

An estimate supplies what is missing; it never stands in for a figure that the
PDK gives, and never loosens a reading that Ledare holds where the PDK gives
none. GF180MCU lets a gate's transients exceed its DC maximum, and says only
"Maximum allowable duty cycle will depend upon TDDB lifetime at that duty cycle"
(design manual, drm_14_1), so the voltage check holds every time point to the DC
maximum: an estimate of that duty cycle would loosen it, and so is not one of
these estimates. Nor is a bidirectional figure for SKY130's electromigration,
which the check holds each way to the steady limit. A block that wants a looser
figure than Ledare's estimate gives its own, with a reason
([4. How to override or opt out](#4-how-to-override-or-opt-out)); a looser
figure than the PDK's, or than Ledare's reading where the PDK gives none, it
lists as a shortfall, as today.

An estimate may turn a refusal into a verdict against Ledare's estimate. A use
above 90 °C on sky130A fails today ("no source covers sky130A at 125 °C"), and
with a column derived for it would be checked; a statistic of resistors alone on
gf180mcuD is refused today, and with the estimated mismatch would be measured.
Such a verdict is named as against Ledare's estimate, as every other.

### An estimate never changes what a layout draws

The rows draw by figures of the descriptor: the tap distance, and since step 8c
of signoff.md the matched cuts' enclosure (`Tech.tap_distance`,
`Tech.matched_enclosure`). An estimate of such a figure, GF180MCU's CO.6iii for
sky130A's matched cuts, say, would either make drawing read an estimate, or have
the check fail every matched group that the rows draw by the PDK's own rules. So
no estimate fills a figure that drawing reads. A layout must not depend on a
decline or an override: either would change a block's cells, its golden hashes
and every check of its layout, and a child's cell would differ by its parent's
listing, where "a child's layout never depends on its parent" (decisions.md).
Such a gap stays the PDK's, unchecked, or a technique that a block states and a
check of Ledare's holds on every PDK, as the matching test's rules are.

## The inventory

One row per gap, from the PDKs' sign-off files and descriptors (every hazard and
figure that they answer unchecked), layout_coverage.md's model gaps and
proposals/done/matching.md's "Not yet at all". "Kind" is a check's figure or a
model's data. The bases are candidates, not choices: each is cited in the notes
below the table, the resistors' in
[Resistor mismatch on gf180mcuD](#resistor-mismatch-on-gf180mcud), which also
say what couldn't be confirmed. Sections 1 to 4 below take the rows through the
user's four questions, and [Decisions](#decisions) 9 and 10 record what the user
decided of them.

| Gap | gf180mcuD | sky130A | Kind | How a search could exploit it | What an estimate could rest on |
| -- | -- | -- | -- | -- | -- |
| Resistor mismatch | `poly_high`, ppolyf_u_1k: none; GF's model document gives it no local statistical model, and its models draw none | Published: res_high_po's body and ends vary | Model data | Shrink matched resistors, a divider's units or a resistor-load amplifier's loads, at no cost in any statistic; a statistic of resistors alone is refused, one with MOSFETs reports theirs alone | GF's ppolyf_u, 1.48 % µm, and npolyf_u, 4.11 % µm (the same PDK's figures for other devices); SKY130's res_high_po and res_xhigh_po, 3.47 % µm each, and their ends (another PDK's figures); IHP's rhigh, 5.0 % µm by its models or about 3.4 by its process spec (another PDK's figures); a lecture's "typical 180nm" 3 % µm, read as a pair's (a rule of thumb). They span 1.48 to 5.0 % µm a device ([below](#resistor-mismatch-on-gf180mcud)) |
| Aging: hot carriers, BTI, TDDB lifetime | GF gives qualitative advice and cites R-QR-MI-008 (14.1.1), which we couldn't find published; its supply's 10 % tolerance (14.1.2) covers the drain and the gate alike; its models don't age | Nothing; its models don't age | Check figure and model data | Spend at time zero every margin that a device's drift over its life would take, as a pair's or a mirror's threshold under bias stress | None found: no open PDK publishes a lifetime criterion or a drift, or ships an aging model (IHP's, SKY130's and GF's model trees), and ngspice has no aging model. IHP's process spec bounds V_GS at 125 °C without saying what the bound is for |
| A gate's transient excursions | Allowed above the DC maximum at a duty cycle that TDDB lifetime sets, which GF doesn't give; Ledare holds every time point to the DC maximum | Nothing | Check figure | None: Ledare's reading is the strictest | A paper on oxides of about 2 nm finds lifetime under unipolar pulses "similar to that under DC conditions" (a measurement, of thinner oxides). An estimate would loosen what Ledare holds, so none is proposed |
| Self-heating and thermal coupling | No thermal resistances; a design range of −40 to 125 °C; models without self-heating (BSIM4) | No thermal resistances; the same | Model data, and a check's temperature | Put high power density in a small device, or a hot device beside a matched pair: every simulation is at the use's one temperature, so neither the heating nor the gradient across the pair costs anything, and electromigration is held at the use's temperature, not the wire's | Silicon's conductivity, 148 W/(K·m) at 300 K in one model, 130 W/(K·m) in another table (published figures); IHP's HBT models' thermal resistances (another PDK's, another device); BSIM-BULK's `RTH0` and `SHMOD`, a model with self-heating that neither PDK's cards use. Each needs a thermal model in simulation first (decision 10) |
| Stress from the diffusion's length (LOD) | `ku0`, `kvth0` and `kvsat` 0 in every card | In the models (`kvth0`, `ku0` against `saref`, `sbref`), which read each finger's SA and SB in its extracted netlist ([diffusion_stress.md](diffusion_stress.md)) | Model data | Short diffusions and unequal ones in an unmatched ratio, at no cost in simulation; the matching test holds equal diffusion lengths only in a group from moderate up | On sky130A the PDK's own model, which the extracted netlists now feed, moving the current mirror's ratio after layout by −5.8 % at tt, as matching.md's probe did: it was Ledare's gap, not an estimate's. On gf180mcuD, Ledare's rough estimate, SKY130's coefficients of the class of the same role (another PDK's figures, of another node's isolation) against GF's own `saref`, applied to each finger's SA and SB after layout, a source at its gate and its multiplier, which moves the current mirror's mean ratio after layout by −6.1 % at tt ([diffusion_stress.md](diffusion_stress.md), "gf180mcuD's stress, by Ledare's estimate") |
| Well proximity (WPE) | Its parameters 0 (`wpemod` 0) | None in the models | Model data | Matched or ratioed devices near a well's edge; the matching test holds equal well edges only in a precise group | None found: IHP's models leave it out too, and the paper that would give a figure (Hook and others, IEEE TED, 2003) couldn't be confirmed |
| Substrate injection | No data | No data | Model data, and a check's figure | Place a switching block, or a junction that its transients forward-bias, beside a sensitive one: the spec sees the wiring's coupling (`Spec.coupling`), no path through the substrate | No figure of injection found. IHP's process spec gives its substrate's resistivity, an input to a substrate model, and GF's I/O latch-up rules give guard rings for a forward-biased diffusion, a rule's form. What a block injects into depends on what stands beside it, the chip's |
| Wire mismatch | Monte Carlo varies devices only; extraction's resistances are nominal, its corners global | The same | Model data | Let a matched path's wiring carry current, as a degeneration of wire or a divider's chain through vias, with equal nominal drops: their spread costs nothing. Vias in the divider's chain once moved its ratio by 0.14 % on gf180mcuD, nominally (framework_feedback.md) | No local figure for metal found. Each PDK's own spread between its typical and high resistances (the descriptors' `resistances`, from Magic's tech file's variants), and IHP's (another PDK's), are global: they say nothing of how a wire differs from its neighbour, so neither is a basis for a local figure, and the gap stays unchecked (decision 10) |
| Latch-up beyond the tap distance | Checked: LU.7's 3 % and LU.9 and LU.10's well bias, guidelines | Under NDA ("Latchup and soft design rules", known_issues); well bias and tap contacts unchecked | Check figure | Tie a well to a source, for its body effect, or leave a tap few contacts, with no check on sky130A, where gf180mcuD lists or fails it | GF180MCU's LU.9 and LU.10, n-wells on the highest potential and the substrate on the lowest, a guideline without a figure; its LU.7, 3 %, "a guideline only" (another PDK's rules) |
| Stress migration | No rules | No rules | Check figure | Little: a single via under wide metal, which the redundant cuts' guideline already holds on both PDKs | None found in IHP's rules or GF's |
| Density gradients | No rule | No rule | Check figure | Little: a block is smaller than a density window | None found: IHP's density rules are per 800 × 800 µm² window, with no gradient. Mostly the die's |
| A junction's bias, forward in a transient | No figure for a junction's forward or reverse bias; at DC the well bias keeps bodies on the rails | Model validity: V_BS +0.3 V for nfet_01v8, −0.1 V for pfet_01v8, 0 V for the 5 V devices | Check figure | Overshoot that forward-biases a body junction, which signoff.md's probe found on gf180mcuD up to 0.29 V in the double tail's PMOS and 0.19 V in the inverter's NMOS: sharper edges or less decoupling raise it without a check | SKY130's validity ranges (another PDK's model range, not a limit for a device's life); or the current that each PDK's own diode model gives at the excursion (the same PDK's model) |
| \|V_GB\| | Held: the gate's DC maximum "between the gate and any other FET node" | SkyWater's ranges give none | Check figure | A switch's gate at one rail and its body at the other, in transients | GF180MCU's rule of the gate's maximum to any node, and IHP's low-voltage models' `VGB_MAX = 1.6`, as their `VGS_MAX` (other PDKs' rules): both hold V_GB to the gate's figure |
| A poly resistor's voltage | 1 kΩ/sq poly: no voltage in GF's electrical specification | res_high_po: 5.0 V across its terminals, its models' validity | Check figure | Little: a resistor across a supply above 5 V | SKY130's 5.0 V (another PDK's model range, another resistor) |
| Electromigration's gaps | MIM top plate (`capm`) unlimited | `li`, `contact` and `capm` unlimited; one column, 90 °C, so uses state 90 °C, a cooler life than the 125 °C at which their specs check that they work | Check figure, which the pool's planning reads | Narrow an `li` strap, or leave a `licon` single, with no limit; a life held at 90 °C | For a column above 90 °C, GF180MCU's derating formula with its "assumed" Ea of 0.7 eV and n of 2, valid below 110 °C (another PDK's formula, beyond its range). For `licon`, GF180MCU's contact figures (another PDK's figures). For `li` and `capm`, none found: IHP's limits, at 105 °C, have no local interconnect, and no source gives a MIM plate's |
| Distributed gate resistance | `rgatemod` 0 in every card | `rgatemod` 0 | Model data | Wide fingers contacted on one side, whose gate resistance costs speed and noise that no simulation sees | The PDK's own sheet resistance of its gate poly, through BSIM4's gate resistance model: Ledare's gap, not an estimate's, as the PDKs give both the setting and the figure ([What it leaves out](#what-it-leaves-out)) |
| Orientation and lithography | Neither modelled | Neither modelled | Model data | Matched devices of different orientations or neighbours; the matching test holds gate direction and a gate neighbour on each side within a group | None found for these processes. The matching test's intent holds them |
| Matched devices' size | Held: MP.9, twice the least | SkyWater publishes no matched-pair size guideline | Check figure | Matched pairs at the least size, whose edges' variation beyond Pelgrom's law nothing models | GF180MCU's MP.9, "2 or 3X" the least (another PDK's rule) |
| Metal over a matched device's contacts | Held: CO.6iii, 0.12 µm | SkyWater recommends no enclosure beyond DRC's | Check figure, which drawing reads | Least enclosure over matched contacts, whose resistance's variation nothing models | GF180MCU's CO.6iii (another PDK's rule); out of scope, as the rows draw by it ([An estimate never changes what a layout draws](#an-estimate-never-changes-what-a-layout-draws)) |
| Matched-pair guidelines with no threshold | MP.3, MP.7 and MP.8, and MP.6 and MP.10 in part | None published | Check figure | None beyond the matching test's: it holds them | Already held, to tolerances of Ledare's own: the precedent ([The principle, restated](#the-principle-restated)) |

The sign-off files' other unchecked answers are no gaps: gf180mcuD's preferred
resistor current and high-voltage wells, which GF180MCU states no rule of, as
its deck holds its 5/6 V wells by their devices. Its contact coverage is one,
though its contact rules, CO.1 to CO.11, bound no diffusion that a contact
doesn't cover: section 5's DMF.4 and DFM.10 ask a column of contacts across a
source or drain region, without a figure, as [pdk_rules.md](pdk_rules.md) found,
whose G20 fills it with an estimate in this proposal's form (its decision 7,
decided on 2026-11-02). Nor is the kind of sky130A's voltage figures, its
models' validity ranges, for want of limits for a device's life: a life's figure
is aging's, of which none was found.

Nor is a resistor's current in a transient, which neither PDK's figure says is
an average, an RMS or a peak, so that the check reports it unchecked: holding
the transient's peak to the DC figure is a stricter reading of the PDK's own
figure, which needs no estimate. It belongs to the resistor current check
(decisions/signoff.md, "The resistor current check"), as a reading of a PDK's
figure, of the MIM's kind, and to framework_feedback.md until it is built.

### Notes on the bases

Each as read on 2026-10-31; a figure as its source gives it.

- **Aging.** IHP's process spec (IHP-Open-PDK, ihp-sg13g2/libs.doc/doc, Rev.
  1.2, §2.1 and §2.2) heads its low-voltage MOSFETs "VGS ≤ 1,65 V @ 125°C"; its
  models carry voltage limits checked only where the switch `SWSOA` is on
  (`sg13g2_moslv_parm.lib`, lines 186 and 187: "VGS_MAX = 1.6 VGD_MAX = 1.6
  VGB_MAX = 1.6"). Neither says what lifetime they give. No aging model (agemos,
  MOSRA, OMI) is in IHP's, SKY130's or GF180MCU's model trees, and the ngspice
  manual (version 47) has none. GF180MCU's design manual cites R-QR-MI-008 in
  14.1.1; we couldn't find it published.
- **Transients.** GF180MCU's design manual, drm_14_1: "Maximum allowable duty
  cycle will depend upon TDDB lifetime at that duty cycle." Wang, Suehle, Vogel
  and Bernstein, IEEE Electron Device Letters 22(5), 2001: "Oxide lifetime under
  unipolar pulsed bias is similar to that under DC conditions", of oxides about
  2.0 nm thick.
- **Self-heating.** Palankovski's dissertation (TU Wien, §3.2.3) takes silicon's
  conductivity at 300 K as 148 W/(K·m) in its model, falling as T to the −1.3,
  and cites Sze (with Ng) for the reported 150; the Ioffe Institute's table
  gives "1.3 W cm-1 °C-1", 130 W/(K·m). IHP's HBT models give
  `rth = '1*selft*3.26E+03*(4/Nx)**0.9'` for npn13G2, a VBIC model's thermal
  resistance (`sg13g2_hbt_mod.lib`, line 119). BSIM4 has no thermal resistance;
  BSIM-BULK 107 has `SHMOD` ("0: Self heating model OFF") and `RTH0` in m·K/W
  (lines 704 and 1558 of the copy in dwarning/VA-Models, `bsimbulk107.va`; lines
  689 and 1538 of the official 107.0.0 file).
- **LOD.** SKY130's nfet_01v8 cards: `saref = 1.04e-6`, `kvth0 = 9.8e-9`,
  `ku0 = -2.7e-8`, `saref` from 1.04 to 3.0 µm by bin; its pfet_01v8's
  `lod.spice`: `kvth0_diff = 3.29e-8`, `ku0_diff = 4.5e-8`. GF180MCU's
  `sm141064.ngspice`: `ku0`, `kvth0` 0 in every card, `rgatemod=0` in 196 cards,
  `wpemod=0` where it is set.
- **Latch-up.** GF180MCU's design manual, 14.3.1 (LU.7, LU.9 and LU.10), as
  gf180mcuD_signoff.txtpb quotes them: each a guideline, LU.7 "This is a
  guideline only". IHP's layout rules (Rev. 0.4, §7.2.2) give LU.a and LU.b, a
  tap's greatest space, 20.00 µm, and LU.c to LU.d1 at 6.00 µm; §7.2's
  introduction says "Latch-up rules are not checked by default".
- **Junctions.** SkyWater's device details, nfet_01v8 and pfet_01v8: "V\_{BS} =
  +0.3 to -1.95V" and "V\_{BS} = -0.1 to +1.95V", where the SPICE models are
  valid. IHP's models check `VSB_MAX = 1.6` as |V_SB|, no forward bias apart.
  Narendra and others (IEEE JSSC 38(5), 2003) apply 450 mV of forward body bias
  at 110 °C in 130 nm, by design: an operating point, not a limit.
- **Electromigration.** GF180MCU's design manual, drm_14_2: "I = I0
  [e^{Ea/k(1/T-1/T0)}]^{1/n}", Ea "an assumed value of 0.7eV", n = 2, "below 110
  deg C", T0 = 110 °C; electromigration.md found it to give a 125 °C column of
  0.374 of the 90 °C one. Shine and d'Heurle (IBM J. Res. Dev. 15(5), 1971)
  report 0.6 eV for Al and Al-Cu between 100 and 200 °C, by the paper's
  abstract. IHP's process spec, §2.15, "(11 years @105°C)": Metal1 1 mA/µm,
  Metal2 to Metal5 2 mA/µm, a contact 0.3 mA, Via1 to Via4 0.4 mA each.
- **Wire mismatch.** IHP's process spec, §2.13: RSMET2-5 73, 88 and 103 mΩ a
  square, DWMET2 −56, −16 and 24 nm, as minimum, typical and maximum. The
  descriptors' `resistances` give each layer's typical, high and low resistance,
  from the pinned Magic tech files' variants: each PDK's own global spread.
- **Substrate.** IHP's process spec, §2.13: RSBLK 37.5, 50 and 62.5 Ω·cm.
  GF180MCU's design manual, drm_14_3: a junction that may be forward-biased
  "must be marked by the “Latchup_MK” layer ... and follow the I/O latchup
  rules".

Not confirmed, so not used as bases: JEDEC's JESD28, JESD90, JESD92, JEP122 and
JEP139; and the paper of IEDM 1998 that the resistor research cites for
high-resistance poly matching worse, whose resistor data couldn't be found.

### Resistor mismatch on gf180mcuD

Ledare's one GF180MCU resistor class, `poly_high`, is ppolyf_u_1k, the 1 kΩ a
square high-resistance P+ poly (1000 Ω in the models' typical section,
`rsh_ppolyf_u_1k`). GF publishes no mismatch for it:

- GF's model document marks "Local Statistical" N for ppolyf_u_1k, 2k and 3k,
  the 6 V, salicided, n-well and metal resistors, and Y for nplus_u, pplus_u,
  npolyf_u and ppolyf_u (table 1.4.4). Its revision history (`00_rev.csv`, which
  readthedocs doesn't render) says at line 174, revision 9, "Added mismatch
  model for pplus_u/npolyf_u/ppolyf_u/nplus_u", and at line 36, revision 1A,
  that models, the MIM's among them, "leverage from YI-150-SM051-Rev.1A", a
  document that isn't public.
- Its ngspice definition draws nothing and declares no `mis_r`
  (`sm141064.ngspice`, lines 38782 to 38812). gf180mcuD.txtpb says "a resistor's
  `mis_r` is a parameter of its subcircuit, 0 unless an instance sets it", as
  framework_feedback.md does: true of the four classes above in the ngspice
  models, not of ppolyf_u_1k.

What GF publishes for its other classes, in its Xyce models
(`gf180mcuD/libs.tech/xyce/sm141064.xyce`, lines 38280, 38295, 38355 and 38370),
is `par_r`, a pair's coefficient, from which each draws its body's mismatch:

```
par_r=0.021 par_sqrtarea='sqrt(par*(r_l)*(r_w))'
var_r='0.7071*par_r*1e-06/par_sqrtarea' mis_r='agauss(0,var_r,1)'
rb 11 21 ppolyf_u_body ... r='(...)*(1+mis_r*sw_stat_mismatch)'
```

| GF class | `par_r` (a pair's, in fraction·µm) | A device's, in Ledare's `coefficient_percent_um` | Typical sheet resistance |
| -- | -- | -- | -- |
| nplus_u | 0.012608 | 0.89 | 60 Ω a square |
| pplus_u | 0.0126 | 0.89 | 185 Ω a square |
| npolyf_u | 0.05808 | 4.11 | 310 Ω a square |
| ppolyf_u | 0.021 | 1.48 | 350 Ω a square |

A device's is the model's own 0.7071 × `par_r`, in percent: no reading of
Ledare's. The ngspice models set `mis_r=0` in those four classes, as they have
since their first release (commit 92ec4b2e5e, 2022-07-20), the Xyce expressions
commented out without a reason; the comments were deleted in 1bbc075f8b
(2026-01-28). The document's ngspice section (4.4.1) reads "To be added". On
GitHub, issue #47 and pull request #48 of
fossi-foundation/globalfoundries-pdk-libs-gf180mcu_fd_pr, merged on 2026-10-11,
are about `par=@m` in the xschem symbols, and note in passing that `mis_r` is 0;
neither names ngspice, and the Xyce models do define `mis_r`. Whether those
figures count as GF's is decision 1.

The candidates for ppolyf_u_1k, a device's coefficient:

| Basis | A | Kind | Sheet resistance, against the 1k's 1000 Ω a square |
| -- | -- | -- | -- |
| GF's ppolyf_u | 1.48 % µm | Same PDK, another device | 350 Ω a square: the same process's P+ poly, unsalicided, without the 1k's implant |
| GF's npolyf_u | 4.11 % µm | Same PDK, another device | 310 Ω a square: the same process's N+ poly |
| SKY130's res_high_po_0p35 | 3.47 % µm of the body; the ends 8.5 % of their 590 Ω, over the square root of the units | Another open PDK | About 390 Ω a square (`rsheet = 1112.41` Ω per µm of a 0.35 µm strip): SkyWater's "P+ poly precision resistors" |
| SKY130's res_xhigh_po | 3.47 % µm of the body, as res_high_po's; its ends by width | Another open PDK | 2000 Ω a square (`rsheet = 2000.0`) |
| IHP SG13G2's rhigh | 5.0 % µm by its models; about 3.4 % µm by its process spec's pair figure | Another open PDK | 1360 Ω a square, the nearest to the 1k's |
| "Parameters for typical 180nm CMOS", Boser, EE240B, 2016, slide 7 | "AΔR/R (Poly resistor) 3 %-µm", ΔR/R read as a pair's difference, so about 2.1 a device | Rule of thumb | Poly of no stated kind |

Sources:

- SKY130's `sky130_fd_pr__res_high_po_0p35.model.spice`, in the pinned sky130A,
  lines 28, 29, 48 and 50: `body_pelgrom = 0.0347`, `rend_mm = 0.085`,
  `res_match = {(body_pelgrom/sqrt(w*l*mult))*...}`, with w and l in µm; and its
  `sky130_fd_pr__res_xhigh_po__base.model.spice`, lines 28, 34 and 43:
  `rsheet = 2000.0`, `body_pelgrom = 0.0347`, the same `res_match`.
- IHP's `cornerRES.lib` (IHP-Open-PDK at 5e6d592e): lines 65 to 67, "rsh_rsil_mm
  = 1.7 ; local %um of 1 Sigma", "rsh_rppd_mm = 2.0", "rsh_rhigh_mm = 5.0", used
  per device in `resistors_mod_mismatch.lib`; lines 20 to 22, rhigh's 1360 Ω a
  square. IHP's process spec (§2.7 to §2.9) defines its matching for resistor
  pairs, s(dR/R) = k/√A (condition A.ac), and gives "MATRHIGH 48" in nm: a
  pair's 4.8 % µm, about 3.4 % µm a device, against its models' 5.0.

So the candidates span 1.48 to 5.0 % µm a device, and none is of a 1 kΩ a square
poly in GF's process. The facts point both ways:

- **Higher.** IHP's rhigh, nearest the 1k in sheet resistance, matches 2.5 times
  worse than IHP's P+ poly by its models (5.0 against 2.0), or 1.7 times taking
  rhigh's 3.4 from the process spec; GF's own N+ poly, 4.11, is 2.8 times its P+
  poly.
- **Lower.** SKY130's res_xhigh_po, at 2000 Ω a square, matches as its
  res_high_po does at about 390, 3.47 % µm: no penalty for a higher sheet
  resistance there. GF's own P+ poly, ppolyf_u, is 1.48.

The user decided 3.47 % µm (decision 9).

## 1. What to check

The user, on 2026-10-31: "The important thing is to choose what to check, how to
check it, how to tell block writers about how trustworthy the checks are, and
how checks can be overridden or opted out from." So this section and the next
three answer those four questions, each with the inventory's rows.

On what to admit, the user: "I think a named rough estimate beats a silent zero.
It will be an agent who does design, which will apply some degree of judgment.
It's not a blind black-box optimizer we're guarding against. An agent will be
able to see the rough estimate and make a call about what to do. With a silent
zero the risk is that the agent just won't consider it at all, and I think that
adds more risk for making optimization calls a human wouldn't do."

So every gap with any basis gets an estimate, a model's data and a check's
figure alike, each named as firm as it is
([3. How far to trust it](#3-how-far-to-trust-it)); only a gap with nothing at
all to base a number on stays unchecked, with that reason.

*The coordinator's call, after the user's direction, which the user decided with
the rest:* the first draft held a check's figure to a measured basis. As a block
writer who finds a rough limit too strict gives the block's own figure in its
place ([4. How to override or opt out](#4-how-to-override-or-opt-out)), that bar
isn't needed, and a check's figure is admitted on any basis, as a model's data
is.

Every row of [The inventory](#the-inventory), by what it comes to:

| Gap | PDK | What it comes to | Why |
| -- | -- | -- | -- |
| Resistor mismatch | gf180mcuD | An estimate of ppolyf_u_1k's mismatch | Four PDKs' figures and a lecture's give a basis |
| Latch-up: the well bias | sky130A | An estimate, GF180MCU's LU.9 and LU.10 | Another PDK's rule |
| Latch-up: the tap contacts | sky130A | An estimate, GF180MCU's LU.7 | Another PDK's rule |
| \|V_GB\| | sky130A | An estimate, each class's V_GS figure | Two other PDKs' rules |
| A junction's forward bias | gf180mcuD | An estimate, SKY130's ranges | Another PDK's model range |
| A poly resistor's voltage | gf180mcuD | An estimate, SKY130's 5.0 V | Another PDK's model range |
| Matched devices' size | sky130A | An estimate, GF180MCU's MP.9 | Another PDK's rule |
| Electromigration above 90 °C | sky130A | An estimate, a column at 125 °C | Another PDK's formula |
| Electromigration of `licon` | sky130A | An estimate, GF180MCU's contact figures | Another PDK's figures |
| Self-heating and thermal coupling | Both | A basis, but no reader | A thermal model in simulation, which Ledare lacks (decision 10) |
| LOD | gf180mcuD | An estimate, SKY130's coefficients | Another PDK's figures, which a reader of its own applies to each finger's SA and SB after layout, as `delvto` is ignored (decision 10) |
| Wire mismatch | Both | Unchecked | No local figure found: each PDK's spread, and IHP's, is global (decision 10) |
| Aging: hot carriers, BTI, TDDB lifetime | Both | Unchecked | Nothing to base a number on: no lifetime criterion, drift or aging model found. GF180MCU's guidelines on hot carriers, 14.1.4.1 a, b and e, get rough figures of Ledare's for their check, [pdk_rules.md](pdk_rules.md)'s G21 (its decision 8) |
| Well proximity | Both | Unchecked | Nothing confirmed to base a number on |
| Substrate injection | Both | Unchecked | Nothing at a block's level: what it injects into is the chip's |
| Stress migration, density gradients | Both | Unchecked | No rule found; density is the die's |
| Orientation and lithography | Both | Unchecked | No figure found for these processes |
| Electromigration of `li` and the MIM top plate | sky130A; both | Unchecked | No figure found for either |
| A gate's transient excursions | gf180mcuD | No estimate | It would loosen what Ledare holds |
| Metal over matched contacts | sky130A | No estimate | Drawing reads it |
| Distributed gate resistance | Both | No estimate | Ledare's gap: the PDKs give the model and the figure. sky130A's LOD, its own model's, which each finger's SA and SB after layout now feed |
| A resistor's current in a transient | Both | No estimate | A stricter reading of the PDK's own figure |
| Matched-pair guidelines with no threshold | gf180mcuD | No estimate | Ledare's tolerances hold them already |

Decision 9 records the estimates' figures, as the user decided them.

## 2. How to check it

Each estimate is a check's figure or a model's data, and enters where the PDK's
own figure would:

| Estimate | Kind | Where it enters |
| -- | -- | -- |
| Resistor mismatch, gf180mcuD | Model data | The copy of the models, by the estimate's form, and the samples' netlists, which the spec checks' planning writes ([A model's data](#a-models-data)) |
| Well bias, tap contacts, sky130A | Check figures | The sign-off checks' action of the cell and the circuit, `//ledare/signoff:report`, through the loader ([A check's figure](#a-checks-figure)) |
| \|V_GB\|, sky130A; forward bias and a poly resistor's voltage, gf180mcuD | Check figures, of the descriptor's voltages | The voltage check alone, never the supply cap |
| Matched sizes, sky130A | Check figure | The matching test, which reads the sign-off file's `matching` |
| Electromigration above 90 °C, sky130A | Check figure that planning reads | The pool's planning and the electromigration check |
| Electromigration of `licon`, sky130A | Check figure | The electromigration check, the layer out of `unlimited` |

### How an estimate is written

Each PDK has a file of Ledare's estimates, `ledare/pdk/<pdk>_estimates.txtpb`, a
`ledare.Estimates`. Its messages are in `ledare/pdk/estimates.proto`, in the
package that owns the PDKs' files and their loaders (pdk.py and signoff.py),
which imports pdk.proto and signoff.proto, and which neither imports, so that a
change of its messages reruns only the programs that load estimates. As built
(step 3), the part of an estimate that programs read is a message of its own,
`EstimatePart` in estimate_part.proto, which imports pdk.proto alone, its fields
`PdkEstimate`'s but `signoff`, the descriptor's `DescriptorSignoff`: the
programs that load no sign-off file, a spec check's planner, the copy of the
models and the voltage check, read it so, and import nothing of signoff.proto,
as the user decided on 2026-10-30 and `name_signoff_imports_test` holds; the
enums and `MismatchEstimate` are estimate_part.proto's, which estimates.proto
imports. The message of one is `PdkEstimate`, as `spec.Estimate` is a
statistic's, and results always say "Ledare's estimate", never "the estimate": a
qualification table's legend already says that a statistic "gives its estimate".

```proto
// Ledare's estimates of what a PDK doesn't publish, in
// <pdk>_estimates.txtpb, apart from the PDK's descriptor and sign-off
// file, which hold the PDK's answers alone. Each fills a figure that the
// PDK answers unchecked, or data that its models lack, never one that it
// gives; a block declines one in `declined_estimates`, or gives its own
// figure in `estimate_overrides`, each with why.
message Estimates {
  repeated PdkEstimate estimates = 1;
}

message PdkEstimate {
  // `estimated_<what>`: the key by which a block declines or overrides
  // it, and by which the results that rest on it name it.
  string name = 1;
  // What the results say that it estimates, after "Ledare's estimated"
  // or "Ledare's roughly estimated": "resistor mismatch".
  string phrase = 2;
  // What the PDK publishes of it: "GF's model document gives
  // ppolyf_u_1k no local statistical model, and its models draw none".
  string missing = 3;
  // What it rests on, whose words the results quote.
  Basis basis = 4;
  // How far to trust it, which every result that rests on it says.
  Firmness firmness = 5;
  // The basis in a few words, which the tables quote after its kind's:
  // "SKY130's res_high_po", "GF180MCU's LU.9 and LU.10".
  string source = 6;
  // Where the basis is published, so that a reader finds the figure: a
  // document and its section, or a file, its line and its commit.
  repeated string citations = 7;
  // How the figure follows from the basis, and any conversion of units.
  string derivation = 8;
  // What the candidate bases span, and how like the PDK's device the
  // basis's is: "the candidates span 1.48 to 5.0 % um a device; none is of
  // a 1 kOhm a square poly in GF's process".
  string spread = 9;
  // Figures of the same PDK on which it rests, which the estimates' test
  // reads from the pinned PDK, so that an update that changes one fails.
  repeated PinnedFigure pins = 10;
  oneof fills {
    // A check's figures: hazards' answers, in their own messages, with
    // only the figures that the PDK leaves out. `EstimatePart`, the part
    // that a program which loads no sign-off file reads, has field 11 as
    // the descriptor's `DescriptorSignoff`, whose fields are the
    // catalogue's by name, number and message (step 3).
    Signoff signoff = 11;
    // A model's data: a mismatch that the PDK's models don't draw.
    MismatchEstimate mismatch = 12;
  }
}

// What an estimate rests on; the words that the results quote.
enum Basis {
  BASIS_UNSPECIFIED = 0;
  // "the same PDK's figure": for another device or condition, as GF's
  // matching of ppolyf_u for its ppolyf_u_1k, or a spread between the
  // PDK's own corners.
  SAME_PDK_FIGURE = 1;
  // "another PDK's figure": for a like device, as SKY130's res_high_po's
  // mismatch for GF's ppolyf_u_1k.
  OTHER_PDK_FIGURE = 2;
  // "another PDK's rule": a rule or a guideline that another PDK states
  // for its own case, as GF180MCU's LU.9 and LU.10 for sky130A.
  OTHER_PDK_RULE = 3;
  // "another PDK's model range": where another PDK's models are valid,
  // read as a limit.
  OTHER_PDK_MODEL_RANGE = 4;
  // "another PDK's formula": as GF180MCU's derating of its
  // electromigration limits with temperature.
  OTHER_PDK_FORMULA = 5;
  // "a published measurement": of a like process, in a paper or a book.
  MEASUREMENT = 6;
  // "a rule of thumb": practice, or physics, without a measurement of a
  // like process.
  RULE_OF_THUMB = 7;
}

// How far to trust an estimate (decision 8).
enum Firmness {
  FIRMNESS_UNSPECIFIED = 0;
  // "Ledare's estimate": a measured figure of a like device, the same
  // PDK's or another's, or a published measurement, used within the
  // range in which it was measured.
  MEASURED = 1;
  // "Ledare's rough estimate": anything else that gives a basis: a rule,
  // a model's range read as a limit, a formula beyond its range, a global
  // spread read as a local one, a rule of thumb.
  ROUGH = 2;
}

// A figure in a file of the pinned PDK, as it writes it.
message PinnedFigure {
  // From the PDK's root: "gf180mcuD/libs.tech/xyce/sm141064.xyce".
  string file = 1;
  // The definition and its parameter: "ppolyf_u" and "par_r".
  string cell = 2;
  string parameter = 3;
  // "0.021".
  string value = 4;
}

// How the copy of the models varies a cell whose models draw no
// mismatch, and by how much: its value times 1 + mm_<parameter> /
// sqrt(area n), where a Monte Carlo sample's netlist writes
// mm_<parameter> as the coefficient, in the netlists' unit, times the
// unit's dealt standard normal value, and n, the units, as `parallel`.
message MismatchEstimate {
  // As the netlists name it, "ppolyf_u_1k".
  string cell = 1;
  // The parameter of its definitions whose value varies, assigned once
  // on a .param line: "r_rsh0".
  string parameter = 2;
  // The parameters whose product is a unit's area, "r_l" and "r_w".
  repeated string area = 3;
  // The parameter that counts its units, which the definition declares
  // and doesn't use: "par".
  string parallel = 4;
  // A: a unit's relative standard deviation times the square root of
  // its area, in % um.
  double coefficient_percent_um = 5;
}
```

Each figure of an estimate has a name, which an override names
([Overriding](#overriding)): an estimate of one figure, as a mismatch's
coefficient, by the estimate's name alone; one of several, as a voltage figure
per class and polarity, by its key in its hazard's message, `core: pmos`; a
rule, as the well bias's, has none.

gf180mcuD's file, in step 1:

```textproto
# proto-file: ledare/pdk/estimates.proto
# proto-message: ledare.Estimates

# Ledare's estimates of what GF180MCU doesn't publish, which checks and
# simulations use unless a block declines or overrides one, and which
# every result that rests on one names
# (docs/proposals/done/estimates.md). They are not GF's.
estimates {
  name: "estimated_resistor_mismatch"
  phrase: "resistor mismatch"
  missing:
    "GF's model document gives ppolyf_u_1k no local statistical model "
    "(table 1.4.4), and its models draw no mismatch of it"
  # Decision 9.
  basis: OTHER_PDK_FIGURE
  firmness: MEASURED
  source: "SKY130's res_high_po and res_xhigh_po"
  citations:
    "sky130A/libs.ref/sky130_fd_pr/spice/"
    "sky130_fd_pr__res_high_po_0p35.model.spice, lines 28 and 48"
  citations:
    "sky130A/libs.ref/sky130_fd_pr/spice/"
    "sky130_fd_pr__res_xhigh_po__base.model.spice, lines 34 and 43"
  derivation:
    "body_pelgrom = 0.0347, with w and l in um, in both: 3.47 % um a "
    "device, of the body alone, as ppolyf_u_1k's heads aren't varied"
  spread:
    "the candidates span 1.48 to 5.0 % um a device; none is of a 1 kOhm "
    "a square poly in GF's process"
  # The same PDK's figures that the choice weighed.
  pins {
    file: "gf180mcuD/libs.tech/xyce/sm141064.xyce"
    cell: "ppolyf_u"
    parameter: "par_r"
    value: "0.021"
  }
  # The copy's form, decided here, as it is Ledare's choice: the body
  # varies, as GF's Xyce models vary their other classes', over the
  # effective area that they use, r_l times r_w.
  mismatch {
    cell: "ppolyf_u_1k"
    parameter: "r_rsh0"
    area: ["r_l", "r_w"]
    parallel: "par"
    coefficient_percent_um: 3.47
  }
}
```

A test of each PDK's estimates, beside `DescriptorTest`, fails:

- an estimate without its name, `phrase`, `missing`, a basis, a firmness,
  `source`, a citation, a derivation or its spread, or whose name isn't
  `estimated_<what>` or repeats;
- a firmness that its basis doesn't allow: "Ledare's estimate" only on the same
  PDK's figure, another PDK's figure or a published measurement;
- a figure of `signoff` that the PDK leaves in, so that a PDK's figure always
  wins. A figure is left out where:
  - the PDK answers its hazard `unchecked`, the whole hazard;
  - the figure's own answer is `unchecked`, as each of the voltages' quantities
    may be (`forward_bias { unchecked { ... } }`);
  - the electromigration limits name its layer `unlimited`, as sky130A's `li`,
    `contact` and `capm` and gf180mcuD's `capm`: an estimate may give that layer
    figures, which the merged answer then takes out of `unlimited`;
  - it is a column of the electromigration limits above the PDK's hottest one:
    an estimate may add one there, never at or below it, where it would stand in
    for the PDK's coolest column above a use's temperature, which holds that use
    more strictly;
- a figure that Ledare holds by a stricter reading where the PDK gives none, as
  sky130A's bidirectional figure (0), held each way to the steady limit, as an
  estimate there would loosen it;
- a figure that drawing reads, the tap distance's or the matched cuts';
- a `mismatch` of a cell that no class names, that `mismatch_cells` lists, or
  whose definitions draw a random number;
- a pinned figure that the pinned PDK's file no longer gives as the estimate
  states it, so that a PDK update that changes ppolyf_u's `par_r`, say, shows in
  the estimate that rests on it;
- names that aren't `ESTIMATES` in ledare/listing.bzl, each with the PDKs that
  have it and the names and units of its figures, so that a BUILD file's
  declines and overrides are checked when it loads.

### Loading an estimate

A program loads the estimates that it reads by their names, through a loader
beside `signoff.load` (ledare/pdk/signoff.py): `estimates.load(pdk, names)`.
Each name that it asks for and that `ESTIMATES` gives the PDK must be in the
program's runfiles, as its own library, `//ledare/pdk:<pdk>_<name>`, and the
loader fails, naming that library, where it isn't, as `signoff.load` fails
naming the sign-off file's; a name that the PDK has no estimate of loads
nothing. It never merges whatever estimates a target happens to have, the
pattern that decisions/pdks_and_tools.md rejected for the sign-off file
("`pdk.load` merging the file where a target has it": a program's answers would
depend on its dependencies, and a check without the file would read an empty
answer).

### A check's figure

A check's program loads the PDK's catalogue as now, and the estimates of its
hazards by name. A function beside the loader gives the catalogue with each
figure that the PDK leaves out filled from those estimates, as the estimates'
test defines left out, and says whose each figure is: the PDK's, with its
source, or Ledare's, with the estimate's name, phrase, basis, firmness and
source. It merges a repeated field by its key, a device class or a layer. A
check's code doesn't change, as it reads figures; its report says whose each one
is, beside `source`, and keeps each item's worst value of a quantity that an
estimate holds, not only those over its figure, so that a test can hold them to
a block's own figure ([Overriding](#overriding)).

The action measures against every estimate; whether the block declines or
overrides one is a listing, which reaches the test and the table alone
(decisions/signoff.md, "A check's action measures, and its test judges by what
the block lists"). So a decline or an override of a check's figure reruns no
check.

Three figures are read by programs that draw or plan, which the descriptor holds
(`IN_DESCRIPTOR`):

- **The voltage figures**, by which `Conditions.resolve` caps every supply that
  a test states (decisions/specs.md, "A supply that a test states is capped
  ..."). An estimate of one, gf180mcuD's junction bias or sky130A's |V_GB|, is
  read by the voltage check alone, never by the cap: the cap moves every spec
  result of the PDK, and its figures are the PDK's. The cap reads the descriptor
  alone, as now.
- **The electromigration limits**, which the pool's planner reads
  (`conditions_of`, which plans nothing for a use whose temperature they don't
  cover). An estimate of a column above 90 °C enters the pool's planning as a
  model's data does: the planner loads it by name, and a block's decline reaches
  the planner as its name alone ([A model's data](#a-models-data)); a declining
  block's use above 90 °C then fails as it does today.
- **The tap distance and the matched cuts**, by which the rows draw. No estimate
  fills them
  ([An estimate never changes what a layout draws](#an-estimate-never-changes-what-a-layout-draws)).

The conformance suite: a hazard that an estimate answers is Ledare's check's on
that PDK, so its fixture must give a finding there, as for a PDK's figures
(decisions/pdks_and_tools.md, "A deck's answer is checked on every PDK by a
fixture ...").

### A model's data

The precedent is the MIM capacitor's added mismatch on gf180mcuD
(`MismatchCell.added`; decisions/netlists_and_simulation.md, "A cell whose
models draw no mismatch gets one from the PDK's documented matching"). The
descriptor states a Pelgrom coefficient A, and the copy of the models multiplies
the cell's value by 1 + A / sqrt(area n) times `mm_<parameter>` in its
definitions, n being the definition's unused `par`, which only a Monte Carlo
sample's netlist writes, with `mm_<parameter>`, the unit's dealt standard normal
value.

Where it fits `ppolyf_u_1k` (gf180mcuD's `sm141064.ngspice`, lines 38782 to
38812):

- The definition assigns its body's sheet resistance once, on a `.param` line,
  `r_rsh0`, which the copy can multiply as it multiplies the MIM's `c_c0`. So
  the body, `rb`, varies and the heads, `rt1` and `rt2`, don't, as in GF's Xyce
  models of the four classes that GF gives a mismatch, which multiply `rb`'s
  value by `(1+mis_r*sw_stat_mismatch)`
  ([Resistor mismatch on gf180mcuD](#resistor-mismatch-on-gf180mcud)).
- It declares `par=1` and uses it nowhere (gf180mcuD.txtpb: "The model's `par`
  does nothing"), so a sample's netlist can set it to the units, as for the MIM.

Where it doesn't:

- **The area.** The MIM's is one parameter, `c_area`. GF's Xyce models take a
  resistor's as `par_sqrtarea='sqrt(par*(r_l)*(r_w))'`: the effective length and
  width, after `r_dl` and `r_dw`, a product of two parameters, which
  `AddedMismatch.area`, one name, can't state. So `MismatchEstimate.area` names
  both.
- **The heads.** SKY130's res_high_po varies its ends too (`rend`, among
  sky130A's `mismatch_cells`), but ppolyf_u_1k's heads are elements of a model
  of their own, `ppolyf_u_1k_t`, whose `rsh` is in a `.model` card, not on a
  `.param` line that the copy can multiply. An estimate that rests on SKY130's
  figures carries its body term alone, and says so. The heads are 170 Ω
  together, the descriptor's `end_resistance`, against 1029 Ω a square of body,
  a smaller share of a longer unit.
- **Where the coefficient is.** `added` writes its coefficient into the copy
  (`Added.scale`), on which every Monte Carlo solver action of the PDK depends,
  so an edit of it reruns them all. An estimate's copy multiplies by 1 +
  `mm_<parameter>` / sqrt(area n), and a sample's netlist writes
  `mm_<parameter>` as A, in the netlists' unit, times the unit's dealt value. So
  the coefficient reaches only the requests of circuits that have the cell; a
  block that declines the estimate writes none, its units at their nominal
  value, as a dummy's are, and one that overrides it writes its own A. The MIM's
  coefficient could move the same way; this proposal doesn't.
- **The source.** `AddedMismatch` has no field for it: the MIM's is in a comment
  of the descriptor. An estimate's basis and citations are fields, which the
  reports read.

The copy's form for the cell, which parameter varies over which area, is in the
estimates file, `MismatchEstimate`, as the example above has it: it is Ledare's
choice, which "kept apart" keeps out of the PDK's files, and the estimates' test
refuses a `mismatch` of a cell that `mismatch_cells` lists, as the user decided
(decision 7).

The planning of a spec check writes each sample's netlist (`sim/mismatch.py`'s
dealing): with the estimate, the cell's units' values too, by Ledare's
coefficient or the block's own, but where the block declines it; and it records,
of each test, the estimates that its samples dealt, by whose figure, and those
that a decline left at nominal, for its report. The conformance suite's
`test_dealt_mismatch_varies_as_the_models_do`, which holds that "resistors that
don't vary (GF180MCU's) vary neither way", holds `poly_high` on gf180mcuD to the
estimate's coefficient instead, as it holds the MIM's to the descriptor's.

**Names and values reach the planning, reasons never.** A block's decline or
override of an estimate of a model's data, or of a figure that planning reads,
changes what its spec or its pool simulates, so, unlike every other listing, it
reaches an action: the planning's arguments carry the declined estimates' names
and the overrides' values, never their reasons. So adding or removing a decline,
or changing an override's value, reruns the block's planning on that PDK, and
the simulations whose requests it changes; editing a reason reruns the tests and
the tables alone. decisions.md's "A check's reports are build outputs, ..." and
decisions/signoff.md's "A check's action measures, and its test judges by what
the block lists" would name this as their one exception, and why: the simulation
must change with the decline or the value, and nothing else about the listing
may reach an action.

*Rejected:* simulating every block with and without each estimate (twice the
Monte Carlo work for what few blocks decline); the decline in the block's
requirements, as a fact of its use (an estimate fills a PDK's gap, which a block
declines as it opts out of a check, where a requirement would decline it in one
use and not another of the same circuit); the reasons in the planning's
arguments (an edit of a reason would rerun every Monte Carlo sample whose plan
changed).

## 3. How far to trust it

The user asked "how to tell block writers about how trustworthy the checks are".
Each estimate says it in three ways: its firmness, a word that every result that
rests on it quotes; its basis, whose kind the results quote in parentheses with
its `source`; and its spread, the facts of what the candidates span, which its
file and the reports keep. The firmness is one of two levels (decision 8):

- **"Ledare's estimate"**: a measured figure of a like device, the same PDK's or
  another's, or a published measurement, used within the range in which it was
  measured;
- **"Ledare's rough estimate"**: anything else that gives a basis: a rule, a
  model's range read as a limit, a formula beyond its range, a global spread
  read as a local one, a rule of thumb.

So the range runs from a measured figure of the same PDK, "Ledare's estimate
(from the same PDK's figure: GF's ppolyf_u)", down to a rough estimate,
"Ledare's rough estimate (from another PDK's rule: GF180MCU's LU.9 and LU.10)".
The estimates, with the figures that decision 9 records:

| Estimate | Basis | Firmness |
| -- | -- | -- |
| Resistor mismatch, gf180mcuD | Another PDK's figure: SKY130's res_high_po | Estimate |
| Well bias, sky130A | Another PDK's rule: GF180MCU's LU.9 and LU.10 | Rough |
| Tap contacts, sky130A | Another PDK's rule: GF180MCU's LU.7 | Rough |
| \|V_GB\|, sky130A | Another PDK's rule: GF180MCU's 14.1.4.2, and IHP's models | Rough |
| Forward bias, gf180mcuD | Another PDK's model range: SKY130's | Rough |
| A poly resistor's voltage, gf180mcuD | Another PDK's model range: SKY130's res_high_po | Rough |
| Matched sizes, sky130A | Another PDK's rule: GF180MCU's MP.9 | Rough |
| Electromigration above 90 °C, sky130A | Another PDK's formula: GF180MCU's derating, beyond its range | Rough |
| Electromigration of `licon`, sky130A | Another PDK's figure: GF180MCU's contact, of another kind of contact | Rough |

### The sign-off table

A line whose check holds an estimate is rated as against a PDK's figure, with
"against Ledare's estimate" or "against Ledare's rough estimate" after its
rating; what checked it gives the same words, the basis's kind and the
estimate's `source`, and why the PDK has none, from its answer. A hazard that
the PDK answers unchecked is Unlisted today; one that Ledare estimates is listed
and rated by its check. Declined, a check's line is Unchecked, with the block's
reason, as an opt-out is; overridden, it is rated against the block's figure,
"against the block's own figure, in place of Ledare's estimate", with the figure
and the reason. The spec's line names the estimates that its tests rest on,
Ledare's reading of a PDK's figure that they rest on, as the MIM's, and what the
block declines or overrides, by their `phrase`. For example, on sky130A's well
bias (step 3), on gf180mcuD's forward bias (step 4), and on spec lines where a
Monte Carlo test rests on a resistor's estimate (step 2) or on the MIM's
reading:

| Check | Result | What checked it |
| -- | -- | -- |
| Well bias: OK, against Ledare's rough estimate | Every n-well on a supply port's net, the substrate on a ground port's | Ledare's rough estimate, from another PDK's rule, GF180MCU's LU.9 and LU.10, as SkyWater's latch-up rules are under NDA |
| Well bias: Unchecked | Ledare's estimate declined, as its BUILD.bazel lists: ... | Ledare's rough estimate, from GF180MCU's LU.9 and LU.10 |
| Voltages: OK, forward bias against the block's own figure | Worst ... Its BUILD.bazel gives 0.3 V for the core PMOS, in place of Ledare's rough estimate, 0.1 V: ... | GF180MCU's design manual, 14.1; forward bias, the block's own figure in place of Ledare's rough estimate, from another PDK's model range, SKY130's |
| Spec: OK, with Ledare's estimated resistor mismatch | All pass. Its Monte Carlo tests vary `poly_high` by Ledare's estimate, from another PDK's figure, SKY130's res_high_po, as GF publishes none: `test_ratio_spread` (step 2's, a name for the example) | Its requirements, before and after layout, at their conditions |
| Spec: OK, with the MIM mismatch that Ledare reads from GF's matching figure | All pass. Its Monte Carlo tests vary the MIM capacitors by Ledare's reading of GF's "at most 1 %": `test_mismatch` | Its requirements, before and after layout, at their conditions |
| Spec: OK, without Ledare's estimated resistor mismatch | All pass. Its BUILD.bazel declines the estimate: ...; its Monte Carlo tests vary no `poly_high` | Its requirements, before and after layout, at their conditions |

A line of which part holds an estimate says which: "Voltages: OK, forward bias
against Ledare's rough estimate". Each process's heading counts them within OK
and Not OK: "sky130A: 13 OK (2 against Ledare's estimates), 1 Not OK; 3
Unsupported". The table's introduction says that a line against Ledare's
estimate is held to a figure that the PDK doesn't publish, which Ledare chose,
and is not the foundry's sign-off.

### Spec reports and qualification tables

Each spec check's report names, in a field beside `supply_cap`, the estimates
that its measurements rest on, with each one's phrase, basis, firmness and
source; Ledare's readings of a PDK's figure that they rest on, as the MIM's; and
the estimates that the block declines or overrides, with the block's value. Each
names the tests that it reaches: for a mismatch, each Monte Carlo test whose
samples dealt a unit of its cell, or, declined, whose samples left one at
nominal. Today no report says what mismatch a statistic used:
`Measurement.sampled` holds the statistic's estimate, its samples and its
confidence, and which copy of the models it used, and that the copy adds the MIM
capacitors' mismatch, only the plans say (`PreparedSession.mismatch_models`).

Then a sentence, as `reading.describe_supply_cap` writes the cap's for the spec
test's summary, the qualification table (`datasheet.render`) and a sweep's
table. For example:

- "On gf180mcuD, the Monte Carlo tests' samples vary `poly_high` by Ledare's
  estimated resistor mismatch, A % µm (another PDK's figure: SKY130's
  res_high_po), as GF publishes none: `test_ratio_spread`."
- Overridden: "... vary `poly_high` by the block's own resistor mismatch, 2.5 %
  µm, in place of Ledare's estimate, as its BUILD.bazel gives: ...".
- Declined: "... leave `poly_high` at nominal, declining Ledare's estimated
  resistor mismatch, as its BUILD.bazel lists: ...".
- The MIM's: "On gf180mcuD, the Monte Carlo tests' samples vary the MIM
  capacitors by the mismatch that Ledare reads from GF's matching figure, 5.27 %
  µm: `test_mismatch`."

A qualification table marks each row that rests on an estimate, or would but for
a decline or an override, the sentence after the table its note (decision 3); no
cell carries a note today, and the cap's sentences are paragraphs after the
table. READMEs and records that quote a figure by hand say which rest on an
estimate, as they say "at the cap" today.

### Sweeps, and what an agent sees

- **The block's estimates.** A sweep runs the block's spec with every estimate,
  but with the block's declines and overrides, whose names and values ledare.bzl
  gives it (it gives a sweep no listing today, `_sweep_arguments_impl`), so that
  its spec results are the block's tests'. Its `signoff` and `volts` columns
  count shortfalls against estimates as against the PDK's figures, as they count
  listed shortfalls too.
- **What it says.** The legend gives the sentence above for each estimate that
  its results rest on, or that they decline or override, with its firmness, and
  the record (`SweepReport`, through each variant's `SpecReport` and check
  reports) names them, so that an agent that reads its margins knows which rest
  on one, and how far to trust it.
- **Exploring.** A sweep file may decline or override an estimate for its
  variants, to measure what it costs, which its legend and record say (decision
  2).

So the default is the safe path. A test, a table and a sweep each run with every
estimate; a search that shrinks a gf180mcuD resistor meets its mismatch in the
statistic that it ranks by; declining or overriding one takes a line in
BUILD.bazel with why, which review reads, and every result says what it rests
on, how firm it is, and what it declines or overrides.

## 4. How to override or opt out

The user: "For cases where Ledare uses unverified numbers we probably want to
let block writers override them, so that they can make the call about how
conservative they want to be". So a block may decline an estimate, or give its
own figure in its place, each with a reason, in two attributes of `ledare_block`
and `ledare_variant`:

```starlark
ledare_block(
    name = "...",
    ...
    # Ledare's estimates that the block declines, each with why, on every
    # PDK that has it.
    declined_estimates = {"estimated_well_bias": "why"},
    # Its own figures in place of Ledare's estimates, by PDK, each in the
    # estimate's unit, with why.
    estimate_overrides = {
        "gf180mcuD": {
            "estimated_resistor_mismatch": {"value": 2.5, "why": "..."},
            "estimated_forward_bias": {
                "value": {"core: pmos": 0.3},
                "why": "...",
            },
        },
    },
)
```

The user decided on two attributes (decision 5).

### Declining

- **The same on every PDK**, as `unchecked` is: the decline holds on each PDK
  that has the estimate. listing.bzl's `ESTIMATES` names each estimate with its
  PDKs, so the BUILD file fails to load on an estimate that none of the block's
  PDKs has, or on a decline without a reason, as on a check that isn't there.
- **Strict both ways.** A decline is refused where nothing in the block rests on
  the estimate: no unit of its cell in any Monte Carlo sample, for a model's
  data, or nothing that the check measured against it, for a check's figure, as
  the reports record. So it can't go stale, as `unchecked` can't: `unchecked` is
  refused where its check has something to read, a decline where its estimate
  has nothing.
- **What it reaches.** A declined estimate of a check's figure reaches the
  check's test and the sign-off table, never the action. A declined estimate of
  a model's data, or of a figure that planning reads, reaches the planning as
  its name alone ([A model's data](#a-models-data)).

### Overriding

- **By PDK**, as `known_violations` is, as a figure is one PDK's: an estimate's
  name may come to be on two PDKs, at two figures.
- **In the estimate's unit**, which `ESTIMATES` gives: a number for an estimate
  of one figure, or, for one of several, a number for each that it overrides, by
  the figure's name. An estimate of a rule, as the well bias's, takes no value:
  a block declines it, or lists what falls short.
- **Looser or stricter**, as the writer decides: the user's "so that they can
  make the call about how conservative they want to be". It loosens Ledare's
  estimate alone, never the PDK's figure, which a block lists a shortfall of, as
  today.
- **Strict both ways.** An override is refused where nothing in the block rests
  on the estimate on that PDK, as a decline is; where it gives the estimate's
  own figure; where it names a figure that the estimate doesn't have; and where
  the block also declines the estimate.
- **What it reaches.** An override of a check's figure reaches the test and the
  sign-off table alone: the report keeps each item's worst value of the
  quantity, so that the test holds it to the block's figure, and the action,
  which measured against Ledare's, runs no more. An override of a model's data,
  or of a figure that planning reads, reaches the planning by its value, never
  its reason ([A model's data](#a-models-data)).
- **A shortfall against the block's figure is a shortfall**, as against an
  estimate: the block fixes it or lists it.

Results name an override as the block's: "against the block's own figure, in
place of Ledare's estimate", and "with the block's own resistor mismatch, in
place of Ledare's estimate", with the figure and the reason
([3. How far to trust it](#3-how-far-to-trust-it)).

### Either way

- **A shortfall against an estimate is a shortfall**: the block fixes it, lists
  it in `known_violations`, with `at_most` where the check holds a figure,
  declines the estimate, or gives its own figure. A listed shortfall of a check
  that marks a block unfinished marks it so against an estimate too, as the
  default is the safe path, as the user decided (decision 4).
- **A parent follows its own.** A parent's spec simulates its children's devices
  flat, so a child's `poly_high` units in the parent's Monte Carlo samples are
  dealt by the parent's planning, which reads the parent's declines and
  overrides alone; the child's own tests read the child's. A parent whose child
  declines or overrides an estimate thus rests on Ledare's for that child's
  devices, unless the parent declines or overrides it too, with its own reason,
  as the user decided (decision 6).

*Rejected* (decision 5): the declines as keys of `unchecked`, which decisions.md
has as a block's one opt-out ("its opt-out a key of `unchecked`; no check adds
an attribute of its own"). `unchecked` names a check that has nothing to read in
the block, and is refused where the check has something, so that it can't go
stale; a decline is the opposite case, an estimate that has something to read
which the block refuses, and would need the opposite rule under the same key. A
reader of `unchecked` would then have to tell, by a key's prefix, which rule
holds. Also rejected: the overrides in `known_violations`' `at_most`, which
accepts a ratio to a figure that stays the estimate's (an override replaces the
figure, which the results then name as the block's, and a model's data has no
shortfall to list).

### What writing_a_block.md would say

After its paragraph "A listing either accepts a trade-off or marks the block
unfinished", in "BUILD":

> Ledare's estimates stand in for figures and model data that a PDK doesn't
> publish, in `ledare/pdk/<pdk>_estimates.txtpb`: gf180mcuD's `poly_high`
> mismatch, say. Every check and simulation uses them, and every result that
> rests on one says so, and how far to trust it: "OK, against Ledare's rough
> estimate (from another PDK's rule)"; "with Ledare's estimated resistor
> mismatch". A shortfall against one is a shortfall, which the block fixes or
> lists as any other. Where you judge an estimate too strict or too loose for
> the block, give your own figure in its place, with why, in
> `estimate_overrides`, by PDK; or decline it, with why, in
> `declined_estimates`, so that the block's results don't rest on it. Either
> says so in every result that it moves. The BUILD file fails to load on an
> estimate that none of the block's PDKs has, or on a figure that it doesn't
> have, and a test fails on a decline or an override of an estimate that nothing
> in the block rests on.

"Sign-off tables" would add that a line against an estimate, or against the
block's own figure, says so, and "Qualification tables" that a row that rests on
one is marked.

## Retiring an estimate

An estimate is retired when its PDK publishes what it fills: in an update of the
pinned PDK, or in a document of the PDK's that Ledare comes to read. The change
that brings the PDK's figure into its descriptor or its sign-off file removes
the estimate in the same change:

- the estimates' test fails while both stand, as an estimate may fill only what
  the PDK leaves out;
- for a model's data, the copy of the models already fails to build where the
  models come to draw a mismatch of a cell that the descriptor doesn't list
  (mismatch_models.py), so an update that gave ppolyf_u_1k a mismatch would fail
  until the descriptor lists it and the estimate goes;
- a block's decline or override of an estimate that no PDK of the block has any
  more fails to load, so it goes too: a block that wants a figure other than the
  PDK's lists its shortfalls, as for any PDK figure.

What reruns is what an edit of the PDK's answers reruns: for a check's figure,
the check's actions and tests on that PDK, and the sign-off tables' checks,
which fail until each line loses "against Ledare's estimate" and is rated
against the PDK's figure; for a model's data, the copy of the models, whose form
for the cell is then the PDK's, so every Monte Carlo solver action of the PDK,
and the qualification tables and sweeps that read them. A README or a record
that quotes a figure by hand follows decisions/specs.md's "A change that moves
some figures of a record or a README ...": the change reruns what it can move
and says what it moved.

A firmer basis replaces an estimate rather than retiring it: an edit of its
figure, its basis, its firmness and its citations, which reruns its readers
alone ([What reruns](#what-reruns)). A pinned figure that a PDK update changes
fails the estimates' test, so that the estimate's figure is chosen again from
the PDK's new one.

## What reruns

Commit 333a32fbf made a PDK's descriptor and sign-off file binary protos that
programs load, written deterministically, so that an edit that changes no
answer, a comment's, reruns the compile alone (decisions/pdks_and_tools.md, "A
PDK's descriptor and sign-off file are compiled to binary protos, ..."). An edit
of a sign-off answer reruns the actions and tests of the checks that read it ("A
sign-off answer is in a file that only its readers load, ..."); an edit of a
descriptor's answer reruns every layout and check of both PDKs, as every block's
generator loads both descriptors.

Estimates load the same way, one binary each:

- **The compile.** `<pdk>_estimates.txtpb` is compiled by `binary_proto` into
  one binary proto per estimate, its outputs declared from `ESTIMATES` in
  listing.bzl, and the compile fails where the file's names differ from them. Of
  each binary a build step extracts the part that programs read, its figure and
  the words that results quote, a library of its own, which a program names to
  load ([Loading an estimate](#loading-an-estimate)), so that an edit of its
  citations, its derivation, its spread or its pins reruns that step alone,
  whose output stays the same (commit a333586f9).
- **A check's figure.** Its readers are the check's program, its test, the
  sign-off tables' checks and the sweep, as a sign-off answer's. An edit reruns
  those actions on that PDK, the tests that read their reports, and the tables'
  checks.
- **A model's data, or a figure that planning reads.** Its readers are the
  planning on that PDK, the spec checks' for a mismatch and the pool's for an
  electromigration column, and the sweep. Every block's planning on the PDK
  depends on it, as which circuits have the cell, or which uses state a hotter
  temperature, isn't known when the build is analysed; planning takes seconds,
  and its requests change only where the estimate reaches, so only those
  simulations rerun. The copy of the models changes only where an estimate's
  form for a cell is added or removed, which reruns every Monte Carlo solver
  action of the PDK, as an edit of `added` does today; it reads the form alone,
  which a build step extracts, so an edit of the coefficient or the words reruns
  no copy (commit a333586f9).
- **A decline or an override.** Adding or removing a decline of a model's data,
  or changing an override's value, reruns the block's planning on that PDK and
  the simulations that it changes, and the tests and tables; of a check's
  figure, the tests and tables alone; editing a reason, the tests and tables
  alone.
- **Its messages.** Neither pdk.proto nor signoff.proto imports estimates.proto,
  so a change of its messages reruns the estimates' compile and their readers
  alone.
- **A new estimate** adds a binary and its readers' dependency on it, and
  changes `ESTIMATES`' listing of its kind, which a build step extracts for the
  programs that read that kind (commit a333586f9): one of a model's data reruns
  every planning action that deals the kind, on both PDKs, one of a check's
  figure none. It changes every sign-off table of its PDK, where a line that was
  Unlisted is rated, or every table whose rows rest on it, whose checks fail
  until they are updated (decisions.md, "A check's reports are build outputs,
  ..."). So the change that adds an estimate updates them, and fixes, lists,
  declines or overrides every shortfall that it finds, as each step of
  signoff.md did.

*Rejected:*

- the estimates in the descriptor: an edit of one would rerun every program of
  both PDKs (framework_feedback.md, "An edit to a PDK's descriptor reruns every
  block's layout checks");
- in the sign-off file: the spec's planning would load it for a model's data, so
  that an edit of any answer reruns every planning action, as the split by kind
  that commit 62b8bf346 proposed would have (decisions/pdks_and_tools.md), and
  the file would hold Ledare's figures beside the PDK's;
- one binary per PDK: an edit of one estimate would rerun the readers of every
  one;
- a source file per estimate: one file per PDK is Ledare's list of its gaps,
  read in one place, and the compile splits it as finely.

## Steps

The proposal is to be implemented as a whole; these are the order of its merge
requests, not of priority. Each estimate's figure is decision 9's.

1. **The machinery, with gf180mcuD's `poly_high` mismatch**, in two merge
   requests, so that no result rests on an estimate unnamed:

   - **1a, the estimate and its names.**
     - estimates.proto; `gf180mcuD_estimates.txtpb` with one estimate,
       `estimated_resistor_mismatch`, of ppolyf_u_1k, with its form and its
       pinned figures; sky130A's file, with none, so that every PDK has one;
     - the compile into one binary per estimate, the loader by names,
       `ESTIMATES` in listing.bzl, and the estimates' test;
     - the copy's form for a resistor's body, its coefficient in a sample's
       netlist, the dealing, and the conformance test holding `poly_high`'s
       spread on gf180mcuD to the coefficient;
     - the spec report's field, which names the MIM's reading too, and its
       sentence in the test's summary, the qualification table, with its mark
       (decision 3), the sweep's table and record, and the sign-off table's spec
       line, each with the firmness's words;
     - a fixture of Ledare's own in ledare: a statistic of resistors alone on
       gf180mcuD, refused today as its samples don't spread, which then measures
       the estimate;
     - the descriptor's comment "a resistor's `mis_r` is a parameter of its
       subcircuit, 0 unless an instance sets it", which holds for the four
       classes that GF's ngspice models set to 0 but not for ppolyf_u_1k, whose
       definition has no `mis_r`; framework_feedback.md's entry, which the step
       removes; layout_coverage.md's "GF180MCU resistor mismatch is not varied";
     - the decisions of [The principle, restated](#the-principle-restated).
   - **1b, declines and overrides.** `declined_estimates` and
     `estimate_overrides` on `ledare_block` and `ledare_variant` (decision 5),
     their checks when a BUILD file loads, their refusal where nothing rests on
     the estimate, the declined names and the overridden values reaching the
     spec's planning and the sweep (decision 6 for a parent), both in the
     reports and the tables, a sweep file's own (decision 2), and the fixture's
     twins, one that declines, refused again, and one that overrides.

   It moves little in the blocks. No gf180mcuD block has a Monte Carlo statistic
   that depends on a resistor today:

   - the resistor-load preamplifier supports sky130A alone;
   - the voltage divider holds its ratio within 0.1 % over corners and
     temperatures, with no Monte Carlo test on either PDK;
   - the RC low-pass has none;
   - the Miller OTA's offset is a DC operating point, where its nulling
     resistor, in series with its compensation capacitor, carries no current.
     That is a reading of its circuit, not a run: its offset will name the
     estimate, as its samples deal RZ's units, and the step says whether any
     verdict moved.

   The CDAC's results on gf180mcuD come to name the MIM's reading.

2. **A block that measures it.** The voltage divider is the natural one: nothing
   measures the random error of its ratio on either PDK today, though SKY130's
   models vary res_high_po. A Monte Carlo test of its ratio, on both PDKs, with
   a limit that its requirements state. By Pelgrom's law alone, one unit of 1 µm
   by 6 µm drawn, gf180mcuD's, of about 5.8 µm² after the models' `r_dw`,
   spreads by A / sqrt(area): 0.61 % to 2.1 % at one sigma over the candidates'
   1.48 to 5.0 % µm, 1.4 % at decision 9's 3.47. That is arithmetic, not a
   measurement, and of one unit, where the ratio averages over its three; the
   spec holds the ratio's error to 0.1 % over corners, so the step sets a limit
   of its spread in its requirements, from its use. A gf180mcuD variant of the
   resistor-load preamplifier would measure it too.

3. **sky130A's check figures**: the well bias, the tap contacts, |V_GB| and
   matched sizes. It builds the loading of a check's estimates, the reports'
   provenance and items' values, the sign-off table's words and heading's count,
   a declined and an overridden line, the conformance fixtures on sky130A, and
   every sky130A table, updated. What falls short is fixed, listed, declined or
   overridden:

   - **The well bias.** signoff.md's probe found one target whose wells weren't
     on a supply, the folded cascode's source-tied input pair, which supports
     gf180mcuD alone, so no sky130A block should fall short.
   - **The tap contacts.** No probe has measured sky130A's blocks against 3 %;
     the step does first.
   - **|V_GB|.** The probe found the current DAC's steering switches at 1.98 V
     from gate to body, the whole supply at the uses' 1.1 then. The uses' 1.083
     now gives 1.949 V by arithmetic (1.083 × 1.8 V, as the current DAC's
     sign-off table has it), at the figure that the estimate would hold; the
     probe didn't measure |V_GB| in transients.
   - **Matched sizes.** The resistor-load preamplifier's input pair, a precise
     group, is 64/0.15 µm, at sky130A's least length, so twice the least, 0.30
     µm, falls short.

4. **gf180mcuD's check figures**: a junction's forward bias and a poly
   resistor's voltage, and every gf180mcuD table. signoff.md's probe found the
   double tail's PMOS forward-biased by 0.29 V and the inverter's NMOS by 0.19 V
   in transients, against SKY130's 0.1 V and 0.3 V, so the switching blocks fix,
   list, decline or override; no probe has measured the poly resistors'
   voltages, which the step does first.

5. **sky130A's electromigration**: the column above 90 °C, through the pool's
   planning, and `licon`'s figures, with the uses' temperatures (decision 9). As
   built (commit 9e5cdc518): every check that reads the pool loads the column,
   as each finds its use's temperature covered by it, and a block's decline or
   override of it reaches them, its override the block's own derating, so that a
   decline can't pass on sky130A: at 90 °C nothing rests on the column, and at
   125 °C the use is then uncovered; `licon`'s figure holds every licon, on poly
   too, where GF180MCU holds its contact on poly lower, 0.21 mA at 110 °C and
   0.14 mA at 125 °C (the coordinator's call on commit 9e5cdc518); and, as
   decision 9 was decided, the inverter's use alone states 125 °C, where it
   carries at most 0.23 of the column, and every other sky130A use stays at 90
   °C, where no figure moved.

6. **GF's own matching for a resistor class of the four** (decision 1), under
   the rule as it stands, which needs no estimate: ppolyf_u, the unsalicided p+
   poly, as `poly_p` in gf180mcuD's descriptor, with `par_r` as GF's figure and
   the Xyce file and table 1.4.4 as its source, and drawn, through DRC, LVS and
   extraction, by a fixture of Ledare's own; the copy's third form,
   `MismatchCell.restored`, which replaces the ngspice definition's `mis_r=0`
   with the Xyce models' expression times `mm_mis_r`,
   `0.7071*par_r*1e-06/sqrt(par*(r_l)*(r_w))*mm_mis_r`, beside its form for a
   cell that the models deal (`agauss`) and its form for one that they don't
   (`added`); and the conformance test holding the class's spread to `par_r`
   (commit e5cfe60b5).

The readers that Ledare lacked, a thermal model and gf180mcuD's stress on each
finger's SA and SB, are each a proposal of its own, the second built
([diffusion_stress.md](diffusion_stress.md)); wire mismatch has no local figure
for one to read (decision 10).

## Decisions

The user decided every one on 2026-10-31. Three of the first draft's, in answers
that the design above records: the MIM's reading, rough estimates, and the four
questions in place of an order. Then these ten, renumbered, two of them new, 9
and 10, by taking each recommendation: "For the open decisions in commit
ade3100fa, please mark the recommendations as decided". Each keeps its options
and facts, as the record of what was weighed.

01. **Does a figure that is in GF's Xyce models and model document, but switched
    off in the ngspice port without a reason, count as published by the PDK?**
    - *Facts.* GF's Xyce models in the pinned PDK give nplus_u, pplus_u,
      npolyf_u and ppolyf_u a pair coefficient `par_r`, from which they draw
      each body's mismatch (`gf180mcuD/libs.tech/xyce/sm141064.xyce`, lines
      38280, 38295, 38355 and 38370); GF's model document marks their "Local
      Statistical" Y and ppolyf_u_1k's N (table 1.4.4), and its revision 9
      "Added mismatch model for pplus_u/npolyf_u/ppolyf_u/nplus_u". The ngspice
      models set `mis_r=0` in those four, as they have since their first
      release, without a reason; a GitHub issue and pull request about the
      xschem symbols note it in passing
      ([Resistor mismatch on gf180mcuD](#resistor-mismatch-on-gf180mcud)).
      Ledare already takes figures from GF's documents beyond the ngspice
      models: the MIM capacitor's matching from its electrical specification,
      and the voltage figures and electromigration limits from its design
      manual.
    - *Options.*
      - (a) It counts. Ledare can then add a class of one of the four to
        gf180mcuD's descriptor, as `ppolyf_u`, 350 Ω a square in the models'
        typical section, with GF's own matching as the PDK's, under the rule as
        it stands: its source the Xyce file and table 1.4.4, its comment noting
        the ngspice port's 0, and the copy of the models replacing `mis_r=0`
        with the Xyce models' expression times `mm_mis_r`, dealt as the MOSFETs'
        mismatch is (step 6). A block that needs matched resistors could choose
        it. ppolyf_u_1k still has none, which an estimate fills.
      - (b) It doesn't: what counts is what the models that Ledare simulates
        draw. The Xyce figures are then an estimate's basis, the same PDK's
        figure.
    - *Decided:* (a). The figure is GF's, in the PDK's own files and model
      document, for the devices that it names, and the port's zero has no stated
      reason. What (a) can't say is why the port left it out, which the
      descriptor's comment would say isn't known. For ppolyf_u_1k either way
      leaves an estimate to make (decision 9).
02. **May a sweep decline or override an estimate without a reason?**
    - *Facts.* A sweep reads no listing today and counts listed shortfalls too.
      Its result is a parameter file to copy, which carries no decline or
      override, so the block's tests run with the block's own whatever a sweep
      tried. What an estimate costs a block, in area or power, and how the block
      fares at another figure, take a run without it, or with another figure, to
      measure; the user wants writers "to make the call about how conservative
      they want to be".
    - *Options.*
      - (a) Only in BUILD.bazel, with why: a sweep runs as the block's tests do.
      - (b) A sweep file may also decline or override one, without a reason, for
        its variants, and its legend and record say so of every result.
      - (c) As (b), with a reason in the sweep file.
    - *Decided:* (b). Its results say what they decline or override, and nothing
      that it finds reaches the block without the BUILD file's decline or
      override and its reason, which review reads; a variant copied from it
      meets the block's own in its tests. (b) is an exception to the user's
      "declined one at a time, with a reason", for a run that changes no block;
      a reason in a scratch file would add little that its record doesn't say.
03. **How does a qualification table show a figure that rests on an estimate?**
    - *Facts.* A cell gives the worst value, its limit, its verdict and how many
      conditions; a Monte Carlo cell gives the statistic's estimate and its 95 %
      bound, of how many samples. No cell carries a note: the table's notes are
      paragraphs after it, as the supply cap's sentence per process. Three
      blocks name a table: the inverter, the Miller OTA and the StrongARM.
    - *Options.*
      - (a) A sentence per process after the table, as the cap's, naming the
        estimate, its firmness and its tests.
      - (b) (a), and a mark on each row whose measurement rests on one, or would
        but for a decline or an override, the sentence its note.
      - (c) A column of each figure without the estimate.
      - (d) The estimate's name in the row's test.
    - *Decided:* (b). A reader of one row sees it, which (a) alone doesn't
      promise; (c) doubles the Monte Carlo work and makes the table a
      comparison; (d) changes what a row names, which the listings' items copy.
04. **Does a shortfall against an estimate mark a block unfinished, where the
    same against a PDK's figure would?**
    - *Facts.* A listed shortfall of `drc`, a hazard that a deck answers,
      `tap_distance` or `postlayout` marks a block unfinished, as a foundry or
      its use rejects it, so that no parent and no chip uses it. An estimate's
      figure isn't the foundry's. In practice this concerns `postlayout` alone:
      `drc` and the antenna are the PDKs' decks, both PDKs answer
      `tap_distance`, and drawing's figures take no estimate, so of the checks
      whose shortfall marks a block unfinished only the spec's results can rest
      on one. A block may now give its own figure in place of an estimate, with
      a reason, as well as decline it.
    - *Options.*
      - (a) Yes, as against a PDK's figure.
      - (b) No: a trade-off that a finished block accepts, with why.
      - (c) By the firmness: yes against "Ledare's estimate", no against
        "Ledare's rough estimate".
    - *Decided:* (a). A block whose spec falls short after layout doesn't meet
      its use, whatever the figure's source, and on by default means that a
      result that rests on an estimate is held as any other; a writer who judges
      the estimate wrong for the block gives its own figure or declines it, with
      a reason, which its tables then show, and the block is finished.
05. **Where do a block's declines and overrides live?**
    - *Facts.* decisions.md: "A check's accepted shortfalls are entries of
      `known_violations`, and its opt-out a key of `unchecked`; no check adds an
      attribute of its own." `unchecked` names a check that has nothing to read
      in the block, and is refused where it has something, so that it can't go
      stale (decisions/signoff.md, "Reports and their tests"). A decline is of
      an estimate that has something to read in the block, which the block
      refuses; an override gives a figure, which is one PDK's. The user decided
      that a block declines estimates one at a time, with a reason, and asked
      that writers may override them; the design first put to the user said "as
      `unchecked` works today".
    - *Options.*
      - (a) Two attributes: `declined_estimates = {"<estimate>": "why"}`, the
        same on every PDK, and
        `estimate_overrides = {"<pdk>": {"<estimate>": {"value": ..., "why": ...}}}`,
        each refused where nothing in the block rests on the estimate.
      - (b) One attribute, by PDK, for both: an entry with a value overrides,
        one without declines.
      - (c) The declines as keys of `unchecked`, `estimated_<what>`, with the
        opposite staleness rule for those keys, and the overrides an attribute
        of their own.
      - (d) The declines by PDK too, as the overrides.
    - *Decided:* (a). Each works as `unchecked` does, a name and a reason,
      strict both ways, under its own rule, which a reader doesn't have to tell
      from `unchecked`'s by a key's prefix; a decline has no figure, so it
      needn't repeat itself per PDK, where an override's figure is one PDK's;
      and a BUILD file says plainly which it is, where in (b) a missing value
      would be the difference.
06. **Which target's declines and overrides govern a parent's simulation of its
    children's devices?**
    - *Facts.* A parent's spec simulates its children flat, schematic and
      extracted, so a child's `poly_high` units are in the parent's Monte Carlo
      samples, which the parent's planning deals. A child's decline or override
      is for the child's use; "every use of a block depends on a declared
      target" (decisions.md), whose own tests run at its use.
    - *Options.*
      - (a) The parent's own, for every device that its spec simulates; each
        child's tests follow the child's.
      - (b) Each child's follow its devices into the parent's simulation.
      - (c) A unit is left at nominal if either declines, and takes the child's
        figure where only the child overrides.
      - (d) A parent must decline or override what its children do, which the
        BUILD file checks.
    - *Decided:* (a). The parent's results are the parent's, which its reason
      must account for; a parent that doesn't decline or override rests on
      Ledare's estimate for its children's devices too, the safe direction. (b)
      and (c) would let a child's reason, given for its own use, change a
      parent's results unnamed by the parent; (d) would force a parent to repeat
      a call that may not apply to it.
07. **Where does the copy's form for a cell live: which parameter varies over
    which area?**
    - *Facts.* It is Ledare's choice: for ppolyf_u_1k, `r_rsh0`, the body alone,
      over `r_l` times `r_w`, as GF's Xyce models vary its other classes. The
      MIM's form is in the descriptor today, beside its coefficient
      (`AddedMismatch`). The estimates' test refuses a `mismatch` of a cell that
      `mismatch_cells` lists.
    - *Options.*
      - (a) In the estimates file, `MismatchEstimate`, as the design above has
        it.
      - (b) In the descriptor's `mismatch_cells`, the estimate holding the
        coefficient alone.
    - *Decided:* (a). "Kept apart" holds the PDK's files to the PDK's data, and
      the form is Ledare's; in (b) the descriptor would say how to vary a cell
      that its PDK doesn't vary.
08. **How many levels of firmness, and in what words?**
    - *Facts.* The user asked "how to tell block writers about how trustworthy
      the checks are"; the direction is a range "from a measured figure of the
      same PDK down to a rough estimate", as "OK, against Ledare's rough
      estimate (from another PDK's rule)". Every result quotes the level, and
      the basis's kind in parentheses, which already says "the same PDK's
      figure" where it is. A line of the sign-off table says what came of a
      check "in a few words". The voltage check now renders independently rated
      rows by quantity, each naming its own estimates, as
      [the sign-off table decision](../../internal/decisions/signoff.md#the-sign-off-table)
      specifies; the historical examples above show the former combined line.
    - *Options.*
      - (a) Two: "Ledare's estimate", a measured figure of a like device within
        its range, and "Ledare's rough estimate", anything else, with the
        basis's kind after it.
      - (b) Three: (a)'s, with "Ledare's estimate from the PDK's own figures"
        above them.
      - (c) No level: the basis's kind alone.
    - *Decided:* (a). The kind already says when a figure is the same PDK's, so
      a third word repeats it; and with no level a reader would have to know
      which kinds are measured. Two words also make the estimates' test's rule
      simple: "Ledare's estimate" only on a measured kind.
09. **What figure does each estimate take?** New in the second draft: the first
    left them to the steps.
    - *Facts.* The candidates and their firmness are in
      [The inventory](#the-inventory) and
      [3. How far to trust it](#3-how-far-to-trust-it). The user, of the MIM:
      "the most conservative reading results in a matching figure that's much
      worse than other examples we found, so it makes sense to keep the actual
      number". A writer who judges a figure wrong for the block overrides it.

    - *Options and the decision*, a row each:

      | Estimate | Decided | Alternatives |
      | -- | -- | -- |
      | Resistor mismatch, gf180mcuD's ppolyf_u_1k | 3.47 % µm a device, the body alone: SKY130's res_high_po and res_xhigh_po, at about 390 and 2000 Ω a square, which bracket the 1k's 1000, share it, and IHP's process spec's 3.4 agrees | 1.48, GF's ppolyf_u, a poly without the 1k's implant, the lowest; 4.11, GF's npolyf_u; 5.0, IHP's models, the highest |
      | Well bias, sky130A | Every n-well on a supply port's net, the substrate on a ground port's, as gf180mcuD's answer reads LU.9 and LU.10 | None |
      | Tap contacts, sky130A | More than 3 % of the channels' area in each region, LU.7's | None |
      | \|V_GB\|, sky130A | Each class's V_GS figure: 1.95 V for the core devices, 5.5 V for the 5 V ones | V_DS's figure, the same for the core devices and 11.0 V for the 5 V ones |
      | Forward bias, gf180mcuD | SKY130's, class for class: core NMOS 0.3 V, core PMOS 0.1 V, thick oxide 0 V | 0.3 V for both polarities; the current of GF's own diode model at the excursion, which would need a figure of current |
      | A poly resistor's voltage, gf180mcuD | 5.0 V across its terminals, res_high_po's | None |
      | Matched sizes, sky130A | Twice each class's least L and W, MP.9's least, as on gf180mcuD | Three times, MP.9's other end |
      | Electromigration above 90 °C, sky130A | A column at 125 °C, 0.374 of the 90 °C one, by GF180MCU's formula | IHP's figures at 105 °C; Shine and d'Heurle's 0.6 eV in GF's formula, a smaller derating |
      | Electromigration of `licon`, sky130A | GF180MCU's COMP contact, per contact, at its coolest column at or above the use's temperature: 0.28 mA for a use at 90 °C, 0.18 mA at 125 °C | None found |

      And whether sky130A's uses then state 125 °C, which their comments give no
      other reason to hold at 90 °C than that their source covers no hotter one.
      Decided by the user on 2026-11-02, on commit 9e5cdc518, once step 5 had
      measured it: the inverter's use alone states 125 °C, and every other
      sky130A use stays at 90 °C, SKY130's own limits. In the user's words:
      "Since the blocks are demos for the framework, I think it would be
      reasonable to let only one block be specified for 125 C for SKY130, and
      leave the rest at 90 C. The inverter could be an interesting candidate,
      because then the buffer, which uses it, should still pass at 90 C." So one
      block exercises the column, and a parent at 90 °C places a child whose own
      use states 125 °C. *Rejected:* every sky130A use at 125 °C, so that a
      use's life is checked where its spec checks that it works (measured on
      step 5: five targets in three packages fell short, the buffer and its
      second stage, both double tails and the resistor-load preamplifier, each
      to be fixed, listed or overridden); none (the column exercised by Ledare's
      fixtures alone).
10. **The estimates whose reader Ledare lacks: build the reader here, or in a
    proposal of its own?** New in the second draft.
    - *Facts.* Two gaps have a basis but nothing in Ledare that would read an
      estimate of them:

      - self-heating and thermal coupling: a thermal model, each device's
        temperature from its power, which the pool simulates, its footprint and
        its neighbours' heat, in simulation;
      - gf180mcuD's LOD: each finger's SA and SB in the netlists, as
        matching.md's probe gave them in scratch, and SKY130's coefficients
        applied to them. The SA and SB are built, on each finger of an extracted
        netlist, which SKY130's own models read, moving the current mirror's
        ratio by −5.8 % at tt as that probe did; a schematic's netlist gives
        none ([diffusion_stress.md](diffusion_stress.md)). GF180MCU's estimate
        is built on them too, Ledare's rough estimate, which each extracted
        finger takes as a source at its gate and its multiplier, as `delvto` is
        ignored, moving the current mirror's mean ratio by −6.1 % at tt (the
        same proposal).

      Wire mismatch, each extracted wire's resistance varied in a sample, has no
      basis: each PDK's spread, and IHP's, is global, and says nothing of how a
      wire or a cut differs from its neighbour. So it stays unchecked, and
      [pdk_rules.md](pdk_rules.md)'s index answers the outcomes that would rest
      on it, the extracted cuts' and wires' variation, "No".

    - *Options.*

      - (a) Build each here, as steps of this proposal.
      - (b) Each a proposal of its own, which adds its estimate when it builds
        its reader; the inventory records the basis meanwhile.
      - (c) Leave them unchecked.

    - *Decided:* (b). Each is a model, not a figure, with design questions of
      its own that this proposal doesn't settle, and SA and SB move every SKY130
      result with a ratioed device, which is Ledare's gap whether or not
      GF180MCU's estimate comes; (c) would leave a silent zero where the user
      prefers a named rough estimate.

## What it leaves out

- **What is the chip's**, as signoff.md's "What is the chip's" lists it: pads,
  ESD, I/O latch-up, the seal ring, fill and density, and die corners; and with
  them the stress across a die from its package and edges, the heat of other
  blocks, and the substrate between blocks. An estimate of these would be of a
  chip that no block knows.
- **What drawing reads**: the tap distance and the matched cuts, which no
  estimate fills
  ([An estimate never changes what a layout draws](#an-estimate-never-changes-what-a-layout-draws)).
- **What has nothing to base a number on**, which stays unchecked with that
  reason:
  - aging, hot carriers, BTI and TDDB: no open PDK publishes a lifetime
    criterion, a drift or an aging model, and a lifetime rests on a foundry's
    qualification of its process, GF180MCU's in R-QR-MI-008, which we couldn't
    find published; 14.1.4.1 a, b and e's guidelines on hot carriers get a check
    against rough figures of Ledare's, as [pdk_rules.md](pdk_rules.md)'s
    decision 8 decided (G21);
  - well proximity, whose one candidate paper couldn't be confirmed;
  - wire mismatch: each PDK's spread, and IHP's, is global, and no source gives
    a local one (decision 10);
  - stress migration and density gradients: no rule of any open PDK found, and
    density is a die's;
  - substrate injection's effect, which depends on the chip's substrate, its
    guard rings and what stands beside the block, none of which a block knows;
  - orientation and lithography, and the electromigration of SKY130's `li` and
    of both PDKs' MIM top plates: no published figure for these was found.
- **What would loosen what Ledare holds**: the duty cycle of a gate's excursions
  ([An estimate loosens no figure that Ledare holds](#an-estimate-loosens-no-figure-that-ledare-holds)).
- **Ledare's own gaps, which the PDKs' figures and settings already cover**,
  features for layout_coverage.md, not estimates:
  - SKY130's stress from the diffusion's length, whose coefficients its models
    have, which each finger's SA and SB in its extracted netlist now feed
    (decision 10; [diffusion_stress.md](diffusion_stress.md));
  - distributed gate resistance, which both PDKs' models set off (`rgatemod` 0)
    and whose gate poly's sheet resistance both publish: turning it on is
    Ledare's choice of model, as passing SA and SB is.
- **A reading of a PDK's figure**: a resistor's current in a transient, its peak
  held to the DC figure, the resistor current check's, which needs no estimate
  ([The inventory](#the-inventory)).
- **The readers that Ledare lacked**, a thermal model and gf180mcuD's stress on
  each finger's SA and SB, each a proposal of its own (decision 10); the second
  is built ([diffusion_stress.md](diffusion_stress.md)).
